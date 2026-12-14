//! The crate's error type. Nothing here is fallible yet (the capture is read and cleared through
//! an infallible port, and the level filter is a rule over values), so `Error` has no variants.

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Error {}

pub type Result<T, E = Error> = std::result::Result<T, E>;
