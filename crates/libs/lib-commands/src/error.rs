//! The crate's error type. Listing the Command set reads only keymaps, which can't fail, so there
//! is nothing to refuse yet and `Error` has no variants.

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Error {}

pub type Result<T, E = Error> = std::result::Result<T, E>;
