//! What the Logs module asks of the Shell and of the device, through ports each Client and adapter
//! implements. [`LogsRouter`] is the page's, lent to every `handle` call; [`TracingLog`] is the
//! capture, which `lib-tracing` answers over its ring (ADR-0079).

use std::sync::Arc;

use lib_toast::Notify;

use crate::log::{LogLine, LogsLevel};
use crate::presenter::{ClearLogsPresenter, LogListChange, LogScroll};

/// What only the Shell does for Settings › Logs: the log box's list is the Client's, and Clear
/// logs is a Dialog it hosts.
pub trait LogsRouter: Notify {
    /// Scrolls the log box.
    fn scroll(&mut self, scroll: LogScroll);

    /// The rows the log box shows changed, so the Client keeps its list in step.
    fn log_changed(&mut self, change: LogListChange);

    /// Opens the Clear logs Dialog, which `dialog` is the Presenter of.
    fn open_clear_logs(&mut self, dialog: ClearLogsPresenter);
}

/// The log capture Settings › Logs reads and Clear logs empties. `lib-tracing` answers it over its
/// capture ring, which fills from any thread; the Client signals the page
/// ([`LogsEvent::LogChanged`]) when entries arrive. `Send + Sync`, so a reader off the UI thread,
/// such as an Assistant tool, can share it.
///
/// [`LogsEvent::LogChanged`]: crate::LogsEvent::LogChanged
pub trait TracingLog: Send + Sync {
    /// How many entries the capture keeps before it evicts the oldest.
    fn capacity(&self) -> usize;

    /// The entries whose `seq` is `from` or later, oldest first: what arrived since a reader last
    /// saw [`Self::next_seq`].
    fn since(&self, from: u64) -> Vec<Arc<LogLine>>;

    /// The newest `limit` entries `level` admits, oldest first. An adapter walks back from the
    /// newest entry and builds only the lines it keeps, so a reader wanting a few of a full capture
    /// doesn't pay for all of it.
    fn newest(&self, level: LogsLevel, limit: usize) -> Vec<Arc<LogLine>>;

    /// The `seq` the next entry will get.
    fn next_seq(&self) -> u64;

    /// Empties the capture for every reader. Sequence numbers keep counting up.
    fn clear(&self);
}
