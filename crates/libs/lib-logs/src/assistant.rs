//! The device log's Assistant Tool (ADR-0069, ADR-0079): `read_log`, the newest entries of the
//! capture at a level or more serious, over the [`TracingLog`] read port. A device tool: it reads
//! no Ledger, so it answers with none open and is gated by the Assistant's Log Access, never by a
//! Ledger's Assistant Permission. Transport-free: the types derive `serde` and `schemars` and the
//! descriptor is `lib-viper`'s, so a Client binds it to its capture and `lib-mcp` serves it
//! without this crate knowing either.

use std::collections::BTreeMap;
use std::sync::Arc;

use lib_core::Clock;
use lib_viper::assistant::{AssistantTool, ToolContext};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::log::{LogLevel, LogLine, LogsLevel};
use crate::protocols::TracingLog;

/// The key of the device setting that gates the log's tools: an Assistant's Log Access (ADR-0079).
pub const DOMAIN: &str = lib_viper::assistant::LOG_DOMAIN;

/// How many entries `read_log` returns when the call names no `limit`.
pub const DEFAULT_LIMIT: u32 = 200;

/// The most entries `read_log` returns, however many are asked for: the capture's own size.
pub const MAX_LIMIT: u32 = 1000;

const READ_LOG: &str = "read_log";

const READ_LOG_DESCRIPTION: &str = "Reads Personal Ledger's log on this device, to help \
     diagnose a failure: the newest `limit` entries (default 200, at most 1000) at `level` \
     (default `info`) or more serious, oldest first. Each entry has its local time (ISO 8601), \
     level, target (the Rust module that logged it), message and structured fields. Answers \
     whether or not a Ledger is open.";

/// What `read_log` reads: the device's log capture, and the Clock its entries' local times are
/// read through. Two values the port doesn't hand out together, so the tool's own holder.
pub struct LogReads {
    pub log: Arc<dyn TracingLog>,
    pub clock: Clock,
}

/// The log's tools, over the capture and the Clock.
pub fn tools() -> Vec<AssistantTool<LogReads>> {
    vec![AssistantTool::read(
        READ_LOG,
        READ_LOG_DESCRIPTION,
        DOMAIN,
        read_log,
    )]
}

/// The least severe level an entry may have to be read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ReadLevel {
    Error,
    Warn,
    #[default]
    Info,
    Debug,
}

impl From<ReadLevel> for LogsLevel {
    fn from(level: ReadLevel) -> Self {
        match level {
            ReadLevel::Error => Self::Error,
            ReadLevel::Warn => Self::Warn,
            ReadLevel::Info => Self::Info,
            ReadLevel::Debug => Self::Debug,
        }
    }
}

/// `read_log`'s arguments.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReadLogArguments {
    /// The least severe level to read: `error`, `warn`, `info` or `debug`. Default `info`.
    #[serde(default)]
    pub level: ReadLevel,
    /// How many of the newest entries to read. Default 200; more than 1000 reads 1000.
    #[serde(default)]
    pub limit: Option<u32>,
}

/// The entries read, oldest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct LogEntries {
    pub entries: Vec<LogEntry>,
}

/// How severe an entry was.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum EntryLevel {
    Error,
    Warn,
    Info,
    Debug,
    Trace,
}

impl From<LogLevel> for EntryLevel {
    fn from(level: LogLevel) -> Self {
        match level {
            LogLevel::Error => Self::Error,
            LogLevel::Warn => Self::Warn,
            LogLevel::Info => Self::Info,
            LogLevel::Debug => Self::Debug,
            LogLevel::Trace => Self::Trace,
        }
    }
}

/// One entry of the log as an Assistant reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct LogEntry {
    /// When it was logged, in the device's local time, as `YYYY-MM-DDTHH:MM:SS`.
    pub time: String,
    pub level: EntryLevel,
    /// The Rust module that logged it, such as `bin_desktop::shell`.
    pub target: String,
    pub message: String,
    /// Its structured fields other than the message, by name.
    pub fields: BTreeMap<String, String>,
}

impl LogEntry {
    fn of(line: &LogLine, clock: &Clock) -> Self {
        let local = clock.local_time(line.time);
        Self {
            time: format!("{}T{}", local.date(), local.time()),
            level: line.level.into(),
            target: line.target.clone(),
            message: line.message.clone(),
            fields: line.fields.iter().cloned().collect(),
        }
    }
}

/// The newest `limit` entries at `level` or more serious, oldest first, `limit` held to
/// [`MAX_LIMIT`].
pub fn read_log(reads: &LogReads, arguments: ReadLogArguments, _: ToolContext) -> LogEntries {
    let level = LogsLevel::from(arguments.level);
    let limit = arguments.limit.unwrap_or(DEFAULT_LIMIT).min(MAX_LIMIT);
    let limit = usize::try_from(limit).unwrap_or(usize::MAX);
    let admitted: Vec<Arc<LogLine>> = reads
        .log
        .since(0)
        .into_iter()
        .filter(|line| level.admits(line.level))
        .collect();
    let skip = admitted.len().saturating_sub(limit);
    LogEntries {
        entries: admitted[skip..]
            .iter()
            .map(|line| LogEntry::of(line, &reads.clock))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use lib_core::{Date, TimeOfDay, Timestamp};
    use serde_json::json;

    use super::*;

    const DAY: ToolContext = ToolContext {
        today: Date::ymd(2026, 12, 14),
    };

    /// A capture holding exactly the lines handed in.
    struct Lines(Mutex<Vec<Arc<LogLine>>>);

    impl TracingLog for Lines {
        fn capacity(&self) -> usize {
            MAX_LIMIT as usize
        }

        fn since(&self, from: u64) -> Vec<Arc<LogLine>> {
            self.0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .iter()
                .filter(|line| line.seq >= from)
                .cloned()
                .collect()
        }

        fn next_seq(&self) -> u64 {
            0
        }

        fn clear(&self) {}
    }

    fn line(seq: u64, level: LogLevel) -> LogLine {
        LogLine {
            seq,
            time: Timestamp::at(Date::ymd(2026, 12, 14), TimeOfDay::hms(3, 4, 5)),
            level,
            target: "bin_desktop::shell".into(),
            message: format!("entry {seq}"),
            fields: Vec::new(),
        }
    }

    /// Brisbane, ten hours east of UTC, so a local time differs from the stored one.
    fn reads(lines: Vec<LogLine>) -> LogReads {
        LogReads {
            log: Arc::new(Lines(Mutex::new(lines.into_iter().map(Arc::new).collect()))),
            clock: Clock::east_of_utc(
                || Timestamp::at(Date::ymd(2026, 12, 14), TimeOfDay::MIDNIGHT),
                10,
            ),
        }
    }

    fn messages(entries: &LogEntries) -> Vec<&str> {
        entries
            .entries
            .iter()
            .map(|entry| entry.message.as_str())
            .collect()
    }

    fn call(reads: &LogReads, arguments: serde_json::Value) -> serde_json::Value {
        tools()[0]
            .call(reads, arguments, DAY)
            .expect("the arguments decode")
    }

    #[test]
    fn by_default_it_reads_info_and_more_serious_oldest_first() {
        let reads = reads(vec![
            line(0, LogLevel::Debug),
            line(1, LogLevel::Info),
            line(2, LogLevel::Error),
            line(3, LogLevel::Warn),
        ]);

        let read = read_log(&reads, ReadLogArguments::default(), DAY);

        assert_eq!(messages(&read), ["entry 1", "entry 2", "entry 3"]);
    }

    #[test]
    fn a_level_reads_that_level_and_anything_more_serious() {
        let reads = reads(vec![
            line(0, LogLevel::Debug),
            line(1, LogLevel::Info),
            line(2, LogLevel::Error),
            line(3, LogLevel::Warn),
        ]);
        let at = |level| read_log(&reads, ReadLogArguments { level, limit: None }, DAY);

        assert_eq!(messages(&at(ReadLevel::Error)), ["entry 2"]);
        assert_eq!(messages(&at(ReadLevel::Warn)), ["entry 2", "entry 3"]);
        assert_eq!(
            messages(&at(ReadLevel::Debug)),
            ["entry 0", "entry 1", "entry 2", "entry 3"]
        );
    }

    #[test]
    fn a_limit_keeps_the_newest_entries_still_oldest_first() {
        let reads = reads((0..5).map(|seq| line(seq, LogLevel::Info)).collect());

        let read = read_log(
            &reads,
            ReadLogArguments {
                level: ReadLevel::Info,
                limit: Some(2),
            },
            DAY,
        );

        assert_eq!(messages(&read), ["entry 3", "entry 4"]);
    }

    #[test]
    fn the_limit_defaults_to_200_and_is_held_to_1000() {
        let reads = reads((0..1500).map(|seq| line(seq, LogLevel::Info)).collect());
        let count = |limit| {
            read_log(
                &reads,
                ReadLogArguments {
                    level: ReadLevel::Info,
                    limit,
                },
                DAY,
            )
            .entries
            .len()
        };

        assert_eq!(count(None), 200);
        assert_eq!(count(Some(5000)), 1000);
        assert_eq!(count(Some(0)), 0);
    }

    #[test]
    fn an_entry_is_its_local_time_level_target_message_and_fields() {
        let reads = reads(vec![LogLine {
            fields: vec![
                ("attempt".into(), "2".into()),
                ("port".into(), "7421".into()),
            ],
            ..line(0, LogLevel::Warn)
        }]);

        let read = call(&reads, json!({}));

        assert_eq!(
            read,
            json!({ "entries": [{
                "time": "2026-12-14T13:04:05",
                "level": "warn",
                "target": "bin_desktop::shell",
                "message": "entry 0",
                "fields": { "attempt": "2", "port": "7421" },
            }] })
        );
    }

    #[test]
    fn the_tool_decodes_its_level_and_limit_and_refuses_anything_else() {
        let reads = reads(vec![line(0, LogLevel::Info), line(1, LogLevel::Error)]);

        let read = call(&reads, json!({ "level": "error", "limit": 10 }));

        assert_eq!(read["entries"].as_array().map(Vec::len), Some(1));
        assert!(
            tools()[0]
                .call(&reads, json!({ "level": "trace" }), DAY)
                .is_err(),
            "trace is never captured, so it isn't a level to read at"
        );
        assert!(tools()[0].call(&reads, json!({ "since": 3 }), DAY).is_err());
    }

    #[test]
    fn read_log_is_a_read_tool_of_the_logs() {
        let tools = tools();
        let descriptor = tools[0].descriptor();

        assert_eq!(descriptor.name, "read_log");
        assert_eq!(descriptor.domain, "logs");
        assert_eq!(descriptor.access, lib_viper::assistant::ToolAccess::Read);
        assert_eq!(
            descriptor.input_schema["$defs"]["ReadLevel"]["enum"],
            json!(["error", "warn", "info", "debug"])
        );
    }
}
