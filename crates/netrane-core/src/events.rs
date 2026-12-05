use std::collections::VecDeque;
use std::time::SystemTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    Registered,
    Starting,
    Started,
    StartFailed,
    Stopping,
    Stopped,
    StopFailed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub sequence: u64,
    pub timestamp: SystemTime,
    pub module: String,
    pub kind: EventKind,
}

/// Bounded local history. Does not include traffic or module error details.
pub struct EventLog {
    capacity: usize,
    next_sequence: u64,
    entries: VecDeque<Event>,
}

impl Default for EventLog {
    fn default() -> Self {
        Self::new(256)
    }
}

impl EventLog {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            next_sequence: 0,
            entries: VecDeque::new(),
        }
    }

    pub fn record(&mut self, module: &str, kind: EventKind) {
        let sequence = self.next_sequence;
        self.next_sequence = self.next_sequence.saturating_add(1);
        if self.capacity == 0 {
            return;
        }
        if self.entries.len() == self.capacity {
            self.entries.pop_front();
        }
        self.entries.push_back(Event {
            sequence,
            timestamp: SystemTime::now(),
            module: module.to_owned(),
            kind,
        });
    }

    pub fn iter(&self) -> impl Iterator<Item = &Event> {
        self.entries.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evicts_old_events_and_preserves_sequence() {
        let mut log = EventLog::new(2);
        log.record("a", EventKind::Registered);
        log.record("a", EventKind::Starting);
        log.record("a", EventKind::Started);
        let events: Vec<_> = log.iter().map(|event| event.sequence).collect();
        assert_eq!(events, [1, 2]);
    }

    #[test]
    fn zero_capacity_disables_history() {
        let mut log = EventLog::new(0);
        log.record("a", EventKind::Registered);
        assert_eq!(log.iter().count(), 0);
    }
}
