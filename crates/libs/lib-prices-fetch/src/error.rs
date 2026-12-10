//! What can stop the price feed starting, and what refuses a write to the device's Price Sources.
//! A request that fails once it is running isn't here: it comes back as a
//! `lib_prices::TransportOutcome`, as `lib-prices` reads it.

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The HTTP client couldn't be built: its TLS backend wouldn't start.
    #[error("the price feed's HTTP client couldn't be built: {0}")]
    Client(#[from] reqwest::Error),
    /// A write to the device's Price Sources was refused, as `lib-prices` names it.
    #[error(transparent)]
    Sources(#[from] lib_prices::Error),
}

/// What `lib-prices` reads a refused Price Sources write as: only [`Error::Sources`] comes of one.
impl From<Error> for lib_prices::Error {
    fn from(error: Error) -> Self {
        match error {
            Error::Sources(error) => error,
            Error::Client(_) => Self::SourcesNotWritten,
        }
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
