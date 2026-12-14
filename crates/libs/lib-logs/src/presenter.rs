//! The Logs module's Presenters: the page's and its Clear logs Dialog's.

mod clear_logs;
pub mod logs;

pub use clear_logs::{ClearLogsEvent, ClearLogsOutcome, ClearLogsPresenter, ClearLogsViewModel};
pub use logs::{
    LogChange, LogListChange, LogRow, LogScroll, LogsEvent, LogsPresenter, LogsSetup, LogsViewModel,
};
