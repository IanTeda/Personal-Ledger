//! The crate's error type. Nothing here is fallible yet: the crate holds only the Balance checks
//! page's events and keymap, so there is no rule to refuse and `Error` has no variants.

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Error {}

pub type Result<T, E = Error> = std::result::Result<T, E>;
