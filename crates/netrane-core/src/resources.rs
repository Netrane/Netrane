use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Inner {
    limit: usize,
    active: AtomicUsize,
}

/// Shared nonblocking concurrency budget. A permit releases its slot on drop.
#[derive(Clone)]
pub struct Budget {
    inner: Arc<Inner>,
}

pub struct Permit {
    inner: Arc<Inner>,
}

impl Budget {
    pub fn new(limit: usize) -> Self {
        Self {
            inner: Arc::new(Inner {
                limit,
                active: AtomicUsize::new(0),
            }),
        }
    }

    pub fn limit(&self) -> usize {
        self.inner.limit
    }

    pub fn active(&self) -> usize {
        self.inner.active.load(Ordering::Acquire)
    }

    pub fn try_acquire(&self) -> Option<Permit> {
        let mut active = self.inner.active.load(Ordering::Acquire);
        loop {
            if active >= self.inner.limit {
                return None;
            }
            match self.inner.active.compare_exchange_weak(
                active,
                active + 1,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => break,
                Err(observed) => active = observed,
            }
        }
        Some(Permit {
            inner: Arc::clone(&self.inner),
        })
    }
}

impl Drop for Permit {
    fn drop(&mut self) {
        self.inner.active.fetch_sub(1, Ordering::AcqRel);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Barrier;

    #[test]
    fn permits_are_released_on_drop() {
        let budget = Budget::new(1);
        let permit = budget.try_acquire().unwrap();
        assert_eq!(budget.active(), 1);
        assert!(budget.try_acquire().is_none());
        drop(permit);
        assert_eq!(budget.active(), 0);
        assert!(budget.try_acquire().is_some());
    }

    #[test]
    fn zero_limit_disables_all_acquisitions() {
        let budget = Budget::new(0);
        assert_eq!(budget.limit(), 0);
        assert!(budget.try_acquire().is_none());
    }

    #[test]
    fn simultaneous_acquisitions_respect_limit() {
        let budget = Budget::new(2);
        let barrier = Arc::new(Barrier::new(8));
        let threads: Vec<_> = (0..8)
            .map(|_| {
                let budget = budget.clone();
                let barrier = Arc::clone(&barrier);
                std::thread::spawn(move || {
                    let permit = budget.try_acquire();
                    barrier.wait();
                    permit.is_some()
                })
            })
            .collect();
        let successes = threads
            .into_iter()
            .map(|thread| thread.join().unwrap())
            .filter(|success| *success)
            .count();
        assert_eq!(successes, 2);
        assert_eq!(budget.active(), 0);
    }
}
