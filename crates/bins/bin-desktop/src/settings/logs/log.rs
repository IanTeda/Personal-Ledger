//! The Desktop's half of Settings › Logs's capture: `lib_tracing`'s `CaptureLog` answers
//! `lib-logs`' `TracingLog` port over the ring the app's tracing subscriber feeds from any thread
//! (ADR-0079), [`LogFeed`] is what the page subscribes to for word that it gained entries, and
//! [`opening_level`] picks the radio the page opens on.

use gpui::{Context, EventEmitter};

use lib_logs::LogsLevel;

/// The capture gained entries.
#[derive(Debug, Clone, Copy)]
pub struct LogAppended;

/// Where the capture's wake reaches the gpui side: the capture feed (`shell/router/log_feed.rs`)
/// signals it on the main thread once a burst settles, and the Logs page subscribes to it as it
/// is built (`PageView::subscribe`), before the real capture is handed over.
pub struct LogFeed;

impl EventEmitter<LogAppended> for LogFeed {}

impl LogFeed {
    /// Tells the page the capture gained entries.
    pub fn signal(&mut self, cx: &mut Context<'_, Self>) {
        cx.emit(LogAppended);
    }
}

/// The radio the page opens on: the configured `log` level, clamped to the four offered, so the
/// page starts by showing what the console and log file show.
pub fn opening_level(configured: Option<lib_tracing::Levels>) -> LogsLevel {
    use lib_tracing::Levels;
    match configured {
        Some(Levels::OFF | Levels::ERROR) => LogsLevel::Error,
        Some(Levels::WARN) => LogsLevel::Warn,
        Some(Levels::INFO) | None => LogsLevel::Info,
        Some(Levels::DEBUG | Levels::TRACE) => LogsLevel::Debug,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_opens_on_the_configured_level_clamped() {
        use lib_tracing::Levels;
        let cases = [
            (Some(Levels::OFF), LogsLevel::Error),
            (Some(Levels::ERROR), LogsLevel::Error),
            (Some(Levels::WARN), LogsLevel::Warn),
            (Some(Levels::INFO), LogsLevel::Info),
            (None, LogsLevel::Info),
            (Some(Levels::DEBUG), LogsLevel::Debug),
            (Some(Levels::TRACE), LogsLevel::Debug),
        ];
        for (configured, expected) in cases {
            assert_eq!(opening_level(configured), expected);
        }
    }
}
