//! An in-memory [`TracingLog`], for the Presenters' tests and a Client's UI-first work.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::log::{LogLevel, LogLine, LogsLevel};
use crate::protocols::TracingLog;

/// A log capture in memory: a ring of `capacity` lines whose `seq` keeps counting up past a clear.
#[derive(Debug)]
pub struct InMemoryTracingLog {
    capacity: usize,
    ring: Mutex<Ring>,
}

#[derive(Debug, Default)]
struct Ring {
    lines: VecDeque<Arc<LogLine>>,
    next_seq: u64,
}

impl InMemoryTracingLog {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            ring: Mutex::default(),
        }
    }

    /// A panic in another test thread holding the lock leaves the ring as it was, so it is read on.
    fn ring(&self) -> MutexGuard<'_, Ring> {
        self.ring.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Captures an event with no fields, evicting the oldest line when the ring is full.
    pub fn push(&self, level: LogLevel, target: &str, message: &str) {
        self.push_line(LogLine {
            seq: 0,
            time: lib_core::Timestamp::at(
                lib_core::Date::ymd(1970, 1, 1),
                lib_core::TimeOfDay::MIDNIGHT,
            ),
            level,
            target: target.to_string(),
            message: message.to_string(),
            fields: Vec::new(),
        });
    }

    /// Captures `line` as it is, its time and fields included, evicting the oldest line when the
    /// ring is full. Its `seq` is overwritten with the ring's next, as a capture numbers its own.
    pub fn push_line(&self, line: LogLine) {
        let mut ring = self.ring();
        if self.capacity == 0 {
            return;
        }
        if ring.lines.len() == self.capacity {
            ring.lines.pop_front();
        }
        let seq = ring.next_seq;
        ring.lines.push_back(Arc::new(LogLine { seq, ..line }));
        ring.next_seq += 1;
    }
}

impl TracingLog for InMemoryTracingLog {
    fn capacity(&self) -> usize {
        self.capacity
    }

    fn since(&self, from: u64) -> Vec<Arc<LogLine>> {
        self.ring()
            .lines
            .iter()
            .filter(|line| line.seq >= from)
            .cloned()
            .collect()
    }

    fn newest(&self, level: LogsLevel, limit: usize) -> Vec<Arc<LogLine>> {
        let mut newest: Vec<Arc<LogLine>> = self
            .ring()
            .lines
            .iter()
            .rev()
            .filter(|line| level.admits(line.level))
            .take(limit)
            .cloned()
            .collect();
        newest.reverse();
        newest
    }

    fn next_seq(&self) -> u64 {
        self.ring().next_seq
    }

    fn clear(&self) {
        self.ring().lines.clear();
    }
}
