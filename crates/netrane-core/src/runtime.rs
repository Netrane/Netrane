use crate::events::{Event, EventKind, EventLog};
use std::fmt;

/// Modules must support cleanup after a failed or partial start.
pub trait Module {
    fn name(&self) -> &str;
    fn start(&mut self) -> Result<(), String>;
    fn stop(&mut self) -> Result<(), String>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Stopped,
    Running,
    CleanupRequired,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub module: String,
    pub operation: &'static str,
    pub detail: String,
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}: {}", self.module, self.operation, self.detail)
    }
}

struct Entry {
    module: Box<dyn Module>,
    state: State,
}

#[derive(Default)]
pub struct Runtime {
    entries: Vec<Entry>,
    events: EventLog,
}

impl Runtime {
    pub fn register(&mut self, module: Box<dyn Module>) -> Result<(), String> {
        if self
            .entries
            .iter()
            .any(|entry| entry.state != State::Stopped)
        {
            return Err("stop all modules before registering another".into());
        }
        if module.name().is_empty()
            || self
                .entries
                .iter()
                .any(|entry| entry.module.name() == module.name())
        {
            return Err("module name is empty or already registered".into());
        }
        self.events.record(module.name(), EventKind::Registered);
        self.entries.push(Entry {
            module,
            state: State::Stopped,
        });
        Ok(())
    }

    pub fn events(&self) -> impl Iterator<Item = &Event> {
        self.events.iter()
    }

    pub fn states(&self) -> impl Iterator<Item = (&str, State)> {
        self.entries
            .iter()
            .map(|entry| (entry.module.name(), entry.state))
    }

    /// Starts modules in registration order. A failure rolls back only this attempt.
    pub fn start_all(&mut self) -> Result<(), Vec<Failure>> {
        if self
            .entries
            .iter()
            .any(|entry| entry.state == State::CleanupRequired)
        {
            return Err(vec![Failure {
                module: "runtime".into(),
                operation: "start",
                detail: "cleanup required before starting".into(),
            }]);
        }
        let mut started = Vec::new();
        for index in 0..self.entries.len() {
            let entry = &mut self.entries[index];
            if entry.state == State::Running {
                continue;
            }
            // Mark before invoking start so a partial initialization is cleaned up.
            entry.state = State::CleanupRequired;
            started.push(index);
            self.events.record(entry.module.name(), EventKind::Starting);
            if let Err(detail) = entry.module.start() {
                self.events
                    .record(entry.module.name(), EventKind::StartFailed);
                let mut failures = vec![Failure {
                    module: entry.module.name().to_owned(),
                    operation: "start",
                    detail,
                }];
                for index in started.into_iter().rev() {
                    if let Err(failure) = stop_entry(&mut self.entries[index], &mut self.events) {
                        failures.push(failure);
                    }
                }
                return Err(failures);
            }
            entry.state = State::Running;
            self.events.record(entry.module.name(), EventKind::Started);
        }
        Ok(())
    }

    /// Attempts cleanup of every active entry in reverse registration order.
    pub fn stop_all(&mut self) -> Result<(), Vec<Failure>> {
        let events = &mut self.events;
        let failures: Vec<_> = self
            .entries
            .iter_mut()
            .rev()
            .filter_map(|entry| stop_entry(entry, events).err())
            .collect();
        if failures.is_empty() {
            Ok(())
        } else {
            Err(failures)
        }
    }
}

fn stop_entry(entry: &mut Entry, events: &mut EventLog) -> Result<(), Failure> {
    if entry.state == State::Stopped {
        return Ok(());
    }
    entry.state = State::CleanupRequired;
    events.record(entry.module.name(), EventKind::Stopping);
    match entry.module.stop() {
        Ok(()) => {
            entry.state = State::Stopped;
            events.record(entry.module.name(), EventKind::Stopped);
            Ok(())
        }
        Err(detail) => {
            events.record(entry.module.name(), EventKind::StopFailed);
            Err(Failure {
                module: entry.module.name().to_owned(),
                operation: "stop",
                detail,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    struct Mock {
        name: &'static str,
        events: Rc<RefCell<Vec<String>>>,
        fail_start: bool,
        fail_stop_once: bool,
    }

    impl Module for Mock {
        fn name(&self) -> &str {
            self.name
        }

        fn start(&mut self) -> Result<(), String> {
            self.events
                .borrow_mut()
                .push(format!("start {}", self.name));
            if self.fail_start {
                Err("start failed".into())
            } else {
                Ok(())
            }
        }

        fn stop(&mut self) -> Result<(), String> {
            self.events.borrow_mut().push(format!("stop {}", self.name));
            if std::mem::take(&mut self.fail_stop_once) {
                Err("stop failed".into())
            } else {
                Ok(())
            }
        }
    }

    fn mock(
        name: &'static str,
        events: &Rc<RefCell<Vec<String>>>,
        fail_start: bool,
        fail_stop_once: bool,
    ) -> Box<dyn Module> {
        Box::new(Mock {
            name,
            events: Rc::clone(events),
            fail_start,
            fail_stop_once,
        })
    }

    #[test]
    fn start_and_stop_are_ordered_and_idempotent() {
        let events = Rc::new(RefCell::new(Vec::new()));
        let mut runtime = Runtime::default();
        runtime.register(mock("a", &events, false, false)).unwrap();
        runtime.register(mock("b", &events, false, false)).unwrap();
        runtime.start_all().unwrap();
        runtime.start_all().unwrap();
        runtime.stop_all().unwrap();
        runtime.stop_all().unwrap();
        assert_eq!(*events.borrow(), ["start a", "start b", "stop b", "stop a"]);
    }

    #[test]
    fn failed_start_cleans_up_in_reverse_order() {
        let events = Rc::new(RefCell::new(Vec::new()));
        let mut runtime = Runtime::default();
        runtime.register(mock("a", &events, false, false)).unwrap();
        runtime.register(mock("b", &events, true, false)).unwrap();
        let failures = runtime.start_all().unwrap_err();
        assert_eq!(failures[0].module, "b");
        assert!(
            runtime
                .events()
                .any(|event| event.kind == EventKind::StartFailed)
        );
        assert_eq!(runtime.events().last().unwrap().kind, EventKind::Stopped);
        assert_eq!(*events.borrow(), ["start a", "start b", "stop b", "stop a"]);
        assert!(runtime.states().all(|(_, state)| state == State::Stopped));
    }

    #[test]
    fn failed_cleanup_is_reported_and_can_be_retried() {
        let events = Rc::new(RefCell::new(Vec::new()));
        let mut runtime = Runtime::default();
        runtime.register(mock("a", &events, true, true)).unwrap();
        let failures = runtime.start_all().unwrap_err();
        assert_eq!(failures.len(), 2);
        assert_eq!(runtime.states().next(), Some(("a", State::CleanupRequired)));
        assert!(runtime.start_all().is_err());
        runtime.stop_all().unwrap();
        assert_eq!(runtime.states().next(), Some(("a", State::Stopped)));
    }

    #[test]
    fn rejects_duplicate_names_and_registration_while_running() {
        let events = Rc::new(RefCell::new(Vec::new()));
        let mut runtime = Runtime::default();
        runtime.register(mock("a", &events, false, false)).unwrap();
        assert!(runtime.register(mock("a", &events, false, false)).is_err());
        runtime.start_all().unwrap();
        assert!(runtime.register(mock("b", &events, false, false)).is_err());
        runtime.stop_all().unwrap();
    }
}
