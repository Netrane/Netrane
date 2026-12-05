//! Aggregate socket counters; no addresses, payloads, or credentials.
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Default)]
struct Counters {
    tcp_opened: AtomicU64,
    udp_opened: AtomicU64,
    bytes_read: AtomicU64,
    bytes_written: AtomicU64,
}

#[derive(Clone, Default)]
pub struct NetworkStats(Arc<Counters>);

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct NetworkSnapshot {
    pub tcp_opened: u64,
    pub udp_opened: u64,
    pub bytes_read: u64,
    pub bytes_written: u64,
}

impl NetworkStats {
    pub fn snapshot(&self) -> NetworkSnapshot {
        NetworkSnapshot {
            tcp_opened: self.0.tcp_opened.load(Ordering::Relaxed),
            udp_opened: self.0.udp_opened.load(Ordering::Relaxed),
            bytes_read: self.0.bytes_read.load(Ordering::Relaxed),
            bytes_written: self.0.bytes_written.load(Ordering::Relaxed),
        }
    }

    pub(crate) fn tcp_opened(&self) {
        self.0.tcp_opened.fetch_add(1, Ordering::Relaxed);
    }

    pub(crate) fn udp_opened(&self) {
        self.0.udp_opened.fetch_add(1, Ordering::Relaxed);
    }

    pub(crate) fn read(&self, bytes: usize) {
        self.0.bytes_read.fetch_add(bytes as u64, Ordering::Relaxed);
    }

    pub(crate) fn written(&self, bytes: usize) {
        self.0
            .bytes_written
            .fetch_add(bytes as u64, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clones_share_counters() {
        let stats = NetworkStats::default();
        let other = stats.clone();
        stats.tcp_opened();
        other.udp_opened();
        stats.read(4);
        other.written(5);
        assert_eq!(
            stats.snapshot(),
            NetworkSnapshot {
                tcp_opened: 1,
                udp_opened: 1,
                bytes_read: 4,
                bytes_written: 5,
            }
        );
    }
}
