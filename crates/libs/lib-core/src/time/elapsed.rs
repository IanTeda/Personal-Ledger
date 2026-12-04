//! [`Elapsed`]: the signed time between two instants, which a price's age is measured in.

/// The time from one instant to another, negative when the second is the earlier. Its parts are
/// whole totals, each cut toward zero, so "under a minute" reads as `minutes() == 0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Elapsed(pub(super) jiff::SignedDuration);

impl Elapsed {
    /// Whole days, cut toward zero.
    pub fn days(self) -> i64 {
        self.0.as_hours() / 24
    }

    /// Whole hours, cut toward zero.
    pub fn hours(self) -> i64 {
        self.0.as_hours()
    }

    /// Whole minutes, cut toward zero.
    pub fn minutes(self) -> i64 {
        self.0.as_mins()
    }

    /// Whole seconds, cut toward zero.
    pub fn seconds(self) -> i64 {
        self.0.as_secs()
    }

    /// Whether the second instant was the earlier one.
    pub fn is_negative(self) -> bool {
        self.0.is_negative()
    }
}
