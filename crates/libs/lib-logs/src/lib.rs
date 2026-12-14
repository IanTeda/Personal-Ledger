//! The device's log as a VIPER module (ADR-0079): Settings › Logs's Presenter and its Clear logs
//! Dialog's, [`LogLine`] and the [`LogsLevel`] filter over it, the page's keymap, the
//! [`TracingLog`] read port and the Assistant Tool `read_log` over it (`assistant.rs`).
//! Toolkit-free and I/O-free, it depends on no feature crate, nor on `lib-tracing`, which answers
//! [`TracingLog`] over its capture ring. The Settings frame
//! (`lib-settings`) lists the page; the Desktop hosts it from here.

pub mod assistant;
#[cfg(any(test, feature = "contract-tests"))]
pub mod contract;
mod error;
pub mod fake;
pub mod keymap;
pub mod log;
pub mod msg;
pub mod presenter;
pub mod protocols;

pub use crate::error::{Error, Result};
pub use crate::log::{LogLevel, LogLine, LogsLevel};
pub use crate::presenter::{
    ClearLogsEvent, ClearLogsOutcome, ClearLogsPresenter, ClearLogsViewModel, LogChange,
    LogListChange, LogRow, LogScroll, LogsEvent, LogsPresenter, LogsSetup, LogsViewModel,
};
pub use crate::protocols::{LogsRouter, TracingLog};
