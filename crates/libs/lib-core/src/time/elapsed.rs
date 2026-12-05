//! [`Elapsed`]: the signed time between two instants, which a price's age is measured in.

/// The time from one instant to another, negative when the second is the earlier. Its parts are
/// whole totals, each cut toward zero, so "under a minute" reads as `minutes() == 0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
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

    /// Whole seconds rounded up, zero when not positive: a wait shown as a countdown never reads
    /// 0 while time is still left.
    pub fn seconds_up(self) -> i64 {
        let millis = self.0.as_millis();
        if millis <= 0 {
            return 0;
        }
        i64::try_from((millis + 999) / 1_000).unwrap_or(i64::MAX)
    }

    /// As a `std` duration, zero when negative, for a timer or a test's measured span.
    pub fn to_std(self) -> std::time::Duration {
        std::time::Duration::try_from(self.0).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::Elapsed;

    fn millis(ms: i64) -> Elapsed {
        Elapsed(jiff::SignedDuration::from_millis(ms))
    }

    #[test]
    fn seconds_up_rounds_a_part_second_up_and_clamps_negatives() {
        assert_eq!(millis(1).seconds_up(), 1);
        assert_eq!(millis(1_000).seconds_up(), 1);
        assert_eq!(millis(1_001).seconds_up(), 2);
        assert_eq!(millis(0).seconds_up(), 0);
        assert_eq!(millis(-1_500).seconds_up(), 0);
    }

    #[test]
    fn to_std_is_zero_when_negative() {
        assert_eq!(
            millis(1_250).to_std(),
            std::time::Duration::from_millis(1_250)
        );
        assert_eq!(millis(-5).to_std(), std::time::Duration::ZERO);
    }
}
