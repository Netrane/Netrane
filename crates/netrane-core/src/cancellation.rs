use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// Cooperative cancellation shared by independently owned tasks.
#[derive(Clone, Default)]
pub struct Cancellation {
    inner: Arc<(Mutex<bool>, Condvar)>,
}

impl Cancellation {
    pub fn cancel(&self) {
        let (state, changed) = &*self.inner;
        *state.lock().unwrap_or_else(|error| error.into_inner()) = true;
        changed.notify_all();
    }

    pub fn is_cancelled(&self) -> bool {
        *self
            .inner
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner())
    }

    /// Returns true if cancelled, false if the timeout expires first.
    pub fn wait(&self, timeout: Duration) -> bool {
        let (state, changed) = &*self.inner;
        let guard = state.lock().unwrap_or_else(|error| error.into_inner());
        let (guard, _) = changed
            .wait_timeout_while(guard, timeout, |cancelled| !*cancelled)
            .unwrap_or_else(|error| error.into_inner());
        *guard
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancellation_is_shared_and_idempotent() {
        let token = Cancellation::default();
        let other = token.clone();
        assert!(!other.is_cancelled());
        token.cancel();
        token.cancel();
        assert!(other.wait(Duration::ZERO));
    }

    #[test]
    fn wait_can_expire_without_cancelling() {
        let token = Cancellation::default();
        assert!(!token.wait(Duration::from_millis(1)));
        assert!(!token.is_cancelled());
    }

    #[test]
    fn cancellation_wakes_waiting_thread() {
        let token = Cancellation::default();
        let other = token.clone();
        let thread = std::thread::spawn(move || other.wait(Duration::from_secs(5)));
        token.cancel();
        assert!(thread.join().unwrap());
    }
}
