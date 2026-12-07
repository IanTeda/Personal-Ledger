//! The ports Assistant Access reaches the device through (ADR-0071). Each Client answers them:
//! [`AssistantsFile`] as a thin shim over `lib-config`'s `assistants.conf`, [`TokenMint`] over the
//! OS random source.

use crate::Result;
use crate::entity::{Assistant, Token};

/// The device's Assistants, read and written whole. A read checks the folder and file are
/// restricted to the running user on Unix (ADR-0067) and refuses a garbled file; a write replaces
/// the file atomically, so a failed write leaves the Assistants as they were.
pub trait AssistantsFile {
    /// Every Assistant kept, in the file's order; none when there is no file yet.
    ///
    /// # Errors
    /// [`crate::Error::NotRestricted`] when the folder or file is open to another user,
    /// [`crate::Error::Unreadable`] when the file can't be read, and [`crate::Error::NoFile`] when
    /// the device has no folder for it.
    fn read(&self) -> Result<Vec<Assistant>>;

    /// Replaces the kept Assistants with `assistants`.
    ///
    /// # Errors
    /// As [`Self::read`], and [`crate::Error::WriteFailed`] when the file can't be written.
    fn write(&self, assistants: &[Assistant]) -> Result<()>;
}

/// Makes a new token, each one different (ADR-0067). The Client draws 32 bytes from the OS random
/// source and hands them to [`Token::from_bytes`]; a test mints a fixed one.
pub trait TokenMint {
    fn mint(&self) -> Token;
}
