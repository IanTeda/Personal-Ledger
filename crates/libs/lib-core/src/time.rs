//! # Time
//!
//! The app's date and time types (ADR-0066): opaque newtypes over `jiff`, so no other crate names
//! the library and moving off it again touches only this module. Each type's field is private,
//! and the surface grows only from a caller's need, never by reaching past the seam.
//!
//! - [`Date`]: a calendar day.
//! - [`Timestamp`]: an instant, in UTC.
//! - [`LocalDateTime`]: a wall-clock date and time where the person is, with no zone.
//! - [`TimeOfDay`]: a wall-clock time.
//! - [`Weekday`]: a day of the week.
//! - [`Elapsed`]: the signed time between two instants.
//!
//! There is no zone type and no pattern `format`: local time comes from `Clock`, and every date a
//! person reads is drawn through `lib-locale`. The stored text, `serde`, `fake::Dummy` and the
//! temporary `chrono-compat` bridge live here too, so the library stays hidden behind them.

mod date;
mod elapsed;
mod local;
mod timestamp;
mod weekday;

#[cfg(feature = "chrono-compat")]
mod chrono_compat;
mod dummy;
mod serde_text;
#[cfg(feature = "sqlx")]
mod sqlite;

pub use date::Date;
pub use elapsed::Elapsed;
pub use local::{LocalDateTime, TimeOfDay};
pub use timestamp::Timestamp;
pub use weekday::Weekday;

pub(crate) use dummy::random_timestamp;

/// The ways a text fails to become one of the seam's values.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TimeParseError {
    /// The text wasn't an ISO `YYYY-MM-DD` day that exists.
    #[error("not an ISO date (YYYY-MM-DD): {0:?}")]
    NotADate(String),

    /// The text wasn't an RFC 3339 instant.
    #[error("not an RFC 3339 timestamp: {0:?}")]
    NotATimestamp(String),
}
