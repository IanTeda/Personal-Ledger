//! The Assistant Refusals: one variant per rule an Assistant write enforces, and the ways the
//! device's configuration file refuses to be written. The `#[error]` text is for logs; the
//! person sees a Presenter's `msg::` Message.

use std::path::PathBuf;

use crate::entity::RefusedFile;
use crate::server::Reason;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("an assistant needs a name")]
    NameRequired,
    /// No Assistant on this device has the name.
    #[error("no assistant has that name")]
    NotFound,
    /// Another Assistant on this device already has the name, matched trimmed and case-folded.
    #[error("another assistant has that name")]
    NameInUse,
    /// The Assistant comes from another configuration file than the user's, `file`, which
    /// Personal Ledger never writes, so it can't be rotated or revoked here (ADR-0076).
    #[error("the assistant is set by another configuration file")]
    Overridden { file: PathBuf },
    /// The device has no configuration file to keep Assistants in, as with no home folder.
    #[error("there is no configuration file to keep assistants in")]
    NoFile,
    /// A configuration file failed its check or its read, so nothing is written until it is fixed
    /// (ADR-0076).
    #[error("a configuration file was refused")]
    Refused(RefusedFile),
    #[error("the configuration file couldn't be written")]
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
    /// Set level was given a domain the Assistant tools don't have.
    #[error("no assistant tool has that domain")]
    UnknownDomain,
    /// Read & write was asked of a domain with no write tool (ADR-0070).
    #[error("that domain has no write tool")]
    NoWriteTool,
    /// Approve changes was set while no domain is on Read & write.
    #[error("approve changes needs a domain on read & write")]
    ApproveNeedsWrite,
    /// The server, on, couldn't bind `port`, so it stays on its old one.
    #[error("port {port} couldn't be bound: {reason:?}")]
    PortTaken { port: u16, reason: Reason },
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
