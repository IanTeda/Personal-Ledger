//! The Assistant Refusals: one variant per rule an Assistant write enforces, and the ways the
//! device's `assistants.conf` refuses to be read or written. The `#[error]` text is for logs; the
//! person sees a Presenter's `msg::` Message.

use std::path::PathBuf;

use crate::entity::{AssistantId, Chmod};
use crate::server::Reason;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("an assistant needs a name")]
    NameRequired,
    #[error("assistant {0} not found")]
    NotFound(AssistantId),
    /// The device has no folder to keep Assistants in, as with no home folder.
    #[error("there is no folder to keep assistants in")]
    NoFile,
    /// The folder or file is open to someone other than the user running Personal Ledger, so it
    /// is neither read nor written (ADR-0067); `fix` is the `chmod` that restricts it.
    #[error("{} is not restricted to this user: run `chmod {} {}`", path.display(), fix.mode(), path.display())]
    NotRestricted { path: PathBuf, fix: Chmod },
    /// The file holds a line, key or value it can't read.
    #[error("the assistants file can't be read")]
    Unreadable,
    #[error("the assistants file couldn't be written")]
    WriteFailed,
    /// Change port was given a port outside 1024–65535, or no whole number at all.
    #[error("a port is a whole number from 1024 to 65535")]
    PortOutOfRange,
    /// Change port was given the port the server already has.
    #[error("the server already uses port {0}")]
    SamePort(u16),
    /// A flag or `PERSONAL_LEDGER_AI_ASSISTANTS__PORT` sets the port, so the file's is never read.
    #[error("the port is overridden, so it isn't written")]
    PortOverridden,
    /// The server, on, couldn't bind `port`, so it stays on its old one.
    #[error("port {port} couldn't be bound: {reason:?}")]
    PortTaken { port: u16, reason: Reason },
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
