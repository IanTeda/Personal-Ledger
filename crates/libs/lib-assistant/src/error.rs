//! The Assistant Refusals: one variant per rule an Assistant write enforces, and the ways the
//! device's `assistants.conf` refuses to be read or written. The `#[error]` text is for logs; the
//! person sees a Presenter's `msg::` Message.

use std::path::PathBuf;

use crate::entity::{AssistantId, Chmod};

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
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
