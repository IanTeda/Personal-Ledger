//! `lib-logs`' `TracingLog` port over the [`LogBuffer`] the app's tracing subscriber feeds from
//! any thread (ADR-0079): the adapter half of Settings › Logs, moved here from the Desktop so a
//! reader off the UI thread can share it.

use std::sync::Arc;

use lib_logs::{LogLevel, LogLine, TracingLog};
use tracing::Level;

use crate::capture::{LogBuffer, LogEntry};

/// The capture as the Logs module reads it.
#[derive(Debug, Clone)]
pub struct CaptureLog {
    buffer: LogBuffer,
}

impl CaptureLog {
    pub fn new(buffer: LogBuffer) -> Self {
        Self { buffer }
    }
}

impl TracingLog for CaptureLog {
    fn capacity(&self) -> usize {
        self.buffer.capacity()
    }

    fn since(&self, from: u64) -> Vec<Arc<LogLine>> {
        self.buffer
            .since(from)
            .iter()
            .map(|entry| Arc::new(line(entry)))
            .collect()
    }

    fn next_seq(&self) -> u64 {
        self.buffer.next_seq()
    }

    fn clear(&self) {
        self.buffer.clear();
    }
}

fn line(entry: &LogEntry) -> LogLine {
    LogLine {
        seq: entry.seq,
        time: entry.time,
        level: level(entry.level),
        target: entry.target.to_string(),
        message: entry.message.clone(),
        fields: entry.fields.clone(),
    }
}

fn level(level: Level) -> LogLevel {
    match level {
        Level::ERROR => LogLevel::Error,
        Level::WARN => LogLevel::Warn,
        Level::INFO => LogLevel::Info,
        Level::DEBUG => LogLevel::Debug,
        Level::TRACE => LogLevel::Trace,
    }
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use lib_core::{Date, TimeOfDay, Timestamp};
    use lib_logs::contract::{self, TracingLogFactory};

    use super::*;

    struct Captures;

    impl TracingLogFactory for Captures {
        type Log = CaptureLog;

        fn with_capacity(&mut self, capacity: usize) -> CaptureLog {
            CaptureLog::new(LogBuffer::new(capacity))
        }

        fn capture(&mut self, log: &CaptureLog, level: LogLevel, message: &str) {
            log.buffer.push(LogEntry {
                seq: 0,
                time: Timestamp::at(Date::ymd(1970, 1, 1), TimeOfDay::MIDNIGHT),
                level: match level {
                    LogLevel::Error => Level::ERROR,
                    LogLevel::Warn => Level::WARN,
                    LogLevel::Info => Level::INFO,
                    LogLevel::Debug => Level::DEBUG,
                    LogLevel::Trace => Level::TRACE,
                },
                target: Cow::Borrowed("bin_desktop::shell"),
                message: message.to_string(),
                fields: Vec::new(),
            });
        }
    }

    #[test]
    fn the_log_buffer_keeps_the_tracing_log_contract() {
        contract::run_all_tracing_log(&mut Captures);
    }

    #[test]
    fn a_captured_entry_carries_its_fields_across() {
        let buffer = LogBuffer::new(4);
        buffer.push(LogEntry {
            seq: 0,
            time: Timestamp::at(Date::ymd(1970, 1, 1), TimeOfDay::MIDNIGHT),
            level: Level::WARN,
            target: Cow::Borrowed("bin_desktop::sync"),
            message: "retrying push".to_string(),
            fields: vec![("attempt".to_string(), "2".to_string())],
        });

        let lines = CaptureLog::new(buffer).since(0);

        assert_eq!(lines[0].level, LogLevel::Warn);
        assert_eq!(lines[0].body(), "sync: retrying push attempt=2");
    }
}
