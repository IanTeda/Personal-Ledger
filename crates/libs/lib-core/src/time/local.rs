//! [`LocalDateTime`] and [`TimeOfDay`]: the wall clock where the person is, with no zone.

use std::fmt;

use super::{Date, Timestamp};

/// A wall-clock time of day: a Toast's time, a log line's, a backup's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TimeOfDay(pub(super) jiff::civil::Time);

impl TimeOfDay {
    /// The first moment of a day, 00:00:00.
    pub const MIDNIGHT: Self = Self(jiff::civil::Time::midnight());

    /// `hour`:`minute`:`second`, for a literal known to be a time. Panics where it isn't, which a
    /// `const` turns into a compile error.
    pub const fn hms(hour: u8, minute: u8, second: u8) -> Self {
        assert!(hour < 24, "hour out of range");
        assert!(minute < 60, "minute out of range");
        assert!(second < 60, "second out of range");
        Self(jiff::civil::time(hour as i8, minute as i8, second as i8, 0))
    }

    /// The hour, 0 to 23.
    pub fn hour(self) -> u8 {
        self.0.hour().unsigned_abs()
    }

    pub fn minute(self) -> u8 {
        self.0.minute().unsigned_abs()
    }

    pub fn second(self) -> u8 {
        self.0.second().unsigned_abs()
    }
}

/// 24-hour `HH:MM:SS`, any fraction dropped: the fixed form a fallback or a log column shows, as
/// [`Date`]'s `Display` is ISO.
impl fmt::Display for TimeOfDay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:02}:{:02}:{:02}",
            self.hour(),
            self.minute(),
            self.second()
        )
    }
}

/// A wall-clock date and time where the person is: the hour a unit price is read in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LocalDateTime(pub(super) jiff::civil::DateTime);

impl LocalDateTime {
    pub fn new(date: Date, time: TimeOfDay) -> Self {
        Self(date.0.to_datetime(time.0))
    }

    /// `at` as the wall clock reads it in the machine's time zone, read afresh on each call so a
    /// daylight-saving change is followed. For `Clock::system`, the one reader of the device's
    /// zone; every other caller reads local time from a `Clock`.
    pub(crate) fn in_system_zone(at: Timestamp) -> Self {
        Self(jiff::tz::TimeZone::system().to_datetime(at.0))
    }

    pub fn date(self) -> Date {
        Date(self.0.date())
    }

    pub fn time(self) -> TimeOfDay {
        TimeOfDay(self.0.time())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hms_reads_back_its_parts() {
        let time = TimeOfDay::hms(23, 59, 7);
        assert_eq!((time.hour(), time.minute(), time.second()), (23, 59, 7));
    }

    #[test]
    fn midnight_is_the_start_of_the_day() {
        assert_eq!(TimeOfDay::MIDNIGHT, TimeOfDay::hms(0, 0, 0));
        assert!(TimeOfDay::MIDNIGHT < TimeOfDay::hms(0, 0, 1));
    }

    #[test]
    #[should_panic]
    fn hms_panics_on_hour_24() {
        let _ = TimeOfDay::hms(24, 0, 0);
    }

    #[test]
    fn local_date_time_is_its_date_and_time() {
        let at = LocalDateTime::new(Date::ymd(2024, 2, 29), TimeOfDay::hms(9, 30, 0));
        assert_eq!(at.date(), Date::ymd(2024, 2, 29));
        assert_eq!(at.time(), TimeOfDay::hms(9, 30, 0));
    }

    #[test]
    fn local_date_times_order_by_date_then_time() {
        let day = Date::ymd(2024, 2, 29);
        assert!(
            LocalDateTime::new(day, TimeOfDay::hms(23, 0, 0))
                < LocalDateTime::new(day.succ(), TimeOfDay::MIDNIGHT)
        );
    }
}
