//! Bounded supervision for asynchronous I/O tasks.
use std::future::Future;
use std::io;
use std::time::Duration;
use tokio::task::{JoinError, JoinSet};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct TaskCounts {
    pub completed: u64,
    pub failed: u64,
    pub cancelled: u64,
    pub panicked: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShutdownReport {
    pub counts: TaskCounts,
    pub forced: bool,
    pub pending: usize,
}

pub struct TaskGroup {
    tasks: JoinSet<io::Result<()>>,
    token: CancellationToken,
    limit: usize,
    counts: TaskCounts,
    closing: bool,
}

impl TaskGroup {
    pub fn new(limit: usize) -> Self {
        Self {
            tasks: JoinSet::new(),
            token: CancellationToken::new(),
            limit,
            counts: TaskCounts::default(),
            closing: false,
        }
    }

    pub fn active(&self) -> usize {
        self.tasks.len()
    }

    pub fn counts(&self) -> TaskCounts {
        self.counts
    }

    pub fn reap(&mut self) {
        while let Some(result) = self.tasks.try_join_next() {
            self.record(result);
        }
    }

    pub fn spawn<F, Fut>(&mut self, task: F) -> io::Result<()>
    where
        F: FnOnce(CancellationToken) -> Fut + Send + 'static,
        Fut: Future<Output = io::Result<()>> + Send + 'static,
    {
        self.reap();
        if self.closing {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "group closing"));
        }
        if self.tasks.len() >= self.limit {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "task limit reached",
            ));
        }
        let token = self.token.child_token();
        self.tasks.spawn(async move { task(token).await });
        Ok(())
    }

    fn record(&mut self, result: Result<io::Result<()>, JoinError>) {
        let count = match result {
            Ok(Ok(())) => &mut self.counts.completed,
            Ok(Err(error)) if error.kind() == io::ErrorKind::Interrupted => {
                &mut self.counts.cancelled
            }
            Ok(Err(_)) => &mut self.counts.failed,
            Err(error) if error.is_cancelled() => &mut self.counts.cancelled,
            Err(_) => &mut self.counts.panicked,
        };
        *count = count.saturating_add(1);
    }

    async fn drain(&mut self) {
        while let Some(result) = self.tasks.join_next().await {
            self.record(result);
        }
    }

    /// Requests cancellation, then aborts remaining async tasks after the grace
    /// period. A second deadline bounds the wait for aborted tasks to finish.
    /// Tasks doing non-cooperative blocking work may remain pending.
    pub async fn shutdown(&mut self, grace: Duration, abort_wait: Duration) -> ShutdownReport {
        self.closing = true;
        self.token.cancel();
        let forced = tokio::time::timeout(grace, self.drain()).await.is_err();
        if forced {
            self.tasks.abort_all();
            let _ = tokio::time::timeout(abort_wait, self.drain()).await;
        }
        self.reap();
        ShutdownReport {
            counts: self.counts,
            forced,
            pending: self.tasks.len(),
        }
    }
}

impl Drop for TaskGroup {
    fn drop(&mut self) {
        self.token.cancel();
        self.tasks.abort_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::pending;

    #[tokio::test]
    async fn enforces_limit_and_rejects_new_tasks_after_shutdown() {
        let mut group = TaskGroup::new(1);
        group
            .spawn(|token| async move {
                token.cancelled().await;
                Ok(())
            })
            .unwrap();
        assert_eq!(
            group.spawn(|_| async { Ok(()) }).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        let report = group
            .shutdown(Duration::from_secs(1), Duration::from_secs(1))
            .await;
        assert_eq!(report.pending, 0);
        assert_eq!(report.counts.completed, 1);
        assert!(!report.forced);
        assert_eq!(
            group.spawn(|_| async { Ok(()) }).unwrap_err().kind(),
            io::ErrorKind::Interrupted
        );
    }

    #[tokio::test]
    async fn forces_abort_of_pending_async_task() {
        let mut group = TaskGroup::new(1);
        group.spawn(|_| pending::<io::Result<()>>()).unwrap();
        let report = group
            .shutdown(Duration::from_millis(10), Duration::from_secs(1))
            .await;
        assert!(report.forced);
        assert_eq!(report.pending, 0);
        assert_eq!(report.counts.cancelled, 1);
    }

    #[tokio::test]
    async fn distinguishes_errors_and_panics() {
        let mut group = TaskGroup::new(2);
        group
            .spawn(|_| async { Err(io::Error::other("test")) })
            .unwrap();
        group.spawn(|_| async { panic!("test panic") }).unwrap();
        let report = group
            .shutdown(Duration::from_secs(1), Duration::from_secs(1))
            .await;
        assert_eq!(report.pending, 0);
        assert_eq!(report.counts.failed, 1);
        assert_eq!(report.counts.panicked, 1);
    }

    #[tokio::test]
    async fn zero_limit_rejects_tasks() {
        let mut group = TaskGroup::new(0);
        assert!(group.spawn(|_| async { Ok(()) }).is_err());
    }
}
