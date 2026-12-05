//! [`Date`]: a calendar day, with no time and no zone.

use std::fmt;
use std::str::FromStr;

use super::{TimeParseError, Weekday};

/// A calendar day: a Transaction's, a Bill's due day, a Budget period's bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date(pub(super) jiff::civil::Date);

impl Date {
    /// The day `year`-`month`-`day`, or `None` where it doesn't exist (Feb 30, month 13), so a
    /// person's typed date is refused rather than panicking.
    pub fn new(year: i32, month: u8, day: u8) -> Option<Self> {
        jiff::civil::Date::new(
            i16::try_from(year).ok()?,
            i8::try_from(month).ok()?,
            i8::try_from(day).ok()?,
        )
        .ok()
        .map(Self)
    }

    /// The day `year`-`month`-`day`, for a literal known to exist. Panics where it doesn't, which
    /// a `const` turns into a compile error.
    pub const fn ymd(year: i32, month: u8, day: u8) -> Self {
        assert!(year >= -9999 && year <= 9999, "year out of range");
        assert!(month >= 1 && month <= 12, "month out of range");
        assert!(day >= 1 && day <= 31, "day out of range");
        Self(jiff::civil::date(year as i16, month as i8, day as i8))
    }

    pub fn year(self) -> i32 {
        i32::from(self.0.year())
    }

    /// The month, 1 (January) to 12.
    pub fn month(self) -> u8 {
        self.0.month().unsigned_abs()
    }

    /// The day of the month, from 1.
    pub fn day(self) -> u8 {
        self.0.day().unsigned_abs()
    }

    pub fn weekday(self) -> Weekday {
        Weekday::from_jiff(self.0.weekday())
    }

    /// `days` days on (or back, if negative), held at the first or last day the seam can hold.
    pub fn add_days(self, days: i32) -> Self {
        Self(self.0.saturating_add(jiff::Span::new().days(days)))
    }

    /// `months` months on (or back), with the day clamped to the new month's last: Jan 31 plus a
    /// month is Feb 28, or Feb 29 in a leap year, as Bill due days have always moved.
    pub fn add_months(self, months: i32) -> Self {
        match jiff::Span::new().try_months(months) {
            Ok(span) => Self(self.0.saturating_add(span)),
            Err(_) if months < 0 => Self(jiff::civil::Date::MIN),
            Err(_) => Self(jiff::civil::Date::MAX),
        }
    }

    /// The days from this day to `other`, negative when `other` is earlier.
    pub fn days_until(self, other: Date) -> i32 {
        // Civil days are always 24 hours, so this is exact; the seam's range is under 7.4 million
        // days, well inside an `i32`.
        i32::try_from(self.0.duration_until(other.0).as_hours() / 24).unwrap_or_default()
    }

    pub fn first_of_month(self) -> Self {
        Self(self.0.first_of_month())
    }

    pub fn last_of_month(self) -> Self {
        Self(self.0.last_of_month())
    }

    /// The Monday starting this day's ISO week: a Weekly Budget period's and a Weekly Price's
    /// first day.
    pub fn start_of_week(self) -> Self {
        self.add_days(-i32::from(self.0.weekday().to_monday_zero_offset()))
    }

    /// This month's `day`, clamped to its last day, as a Bill due on the 31st falls in a shorter
    /// month.
    pub fn with_day_clamped(self, day: u8) -> Self {
        let last = self.0.last_of_month();
        let day = i8::try_from(day).unwrap_or(i8::MAX).clamp(1, last.day());
        Self(jiff::civil::date(last.year(), last.month(), day))
    }

    /// The next day.
    pub fn succ(self) -> Self {
        self.add_days(1)
    }

    /// The day before.
    pub fn pred(self) -> Self {
        self.add_days(-1)
    }
}

/// ISO `YYYY-MM-DD`, the one machine spelling of a day.
impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:04}-{:02}-{:02}",
            self.year(),
            self.month(),
            self.day()
        )
    }
}

/// Reads ISO `YYYY-MM-DD` only, not the longer forms the library would also take.
impl FromStr for Date {
    type Err = TimeParseError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let refuse = || TimeParseError::NotADate(text.to_owned());
        let bytes = text.as_bytes();
        let shaped = bytes.len() == 10
            && bytes[4] == b'-'
            && bytes[7] == b'-'
            && bytes
                .iter()
                .enumerate()
                .all(|(at, byte)| at == 4 || at == 7 || byte.is_ascii_digit());
        if !shaped {
            return Err(refuse());
        }
        jiff::civil::Date::from_str(text)
            .map(Self)
            .map_err(|_| refuse())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_builds_a_day_that_exists() {
        let day = Date::new(2024, 2, 29).unwrap();
        assert_eq!((day.year(), day.month(), day.day()), (2024, 2, 29));
    }

    #[test]
    fn new_refuses_feb_30_month_13_and_day_0() {
        assert_eq!(Date::new(2024, 2, 30), None);
        assert_eq!(Date::new(2023, 2, 29), None);
        assert_eq!(Date::new(2024, 13, 1), None);
        assert_eq!(Date::new(2024, 0, 1), None);
        assert_eq!(Date::new(2024, 1, 0), None);
        assert_eq!(Date::new(70_000, 1, 1), None);
    }

    #[test]
    fn ymd_is_const() {
        const DAY: Date = Date::ymd(2025, 7, 1);
        assert_eq!(DAY, Date::new(2025, 7, 1).unwrap());
    }

    #[test]
    #[should_panic]
    fn ymd_panics_on_a_day_that_does_not_exist() {
        let _ = Date::ymd(2025, 2, 30);
    }

    #[test]
    fn weekday_reads_the_day_of_the_week() {
        assert_eq!(Date::ymd(2024, 1, 1).weekday(), Weekday::Monday);
        assert_eq!(Date::ymd(2026, 12, 4).weekday(), Weekday::Friday);
        assert_eq!(Date::ymd(2000, 1, 2).weekday(), Weekday::Sunday);
    }

    #[test]
    fn add_days_crosses_months_and_years_both_ways() {
        assert_eq!(Date::ymd(2024, 2, 28).add_days(1), Date::ymd(2024, 2, 29));
        assert_eq!(Date::ymd(2023, 12, 31).add_days(1), Date::ymd(2024, 1, 1));
        assert_eq!(Date::ymd(2024, 3, 1).add_days(-1), Date::ymd(2024, 2, 29));
        assert_eq!(Date::ymd(2024, 1, 1).add_days(366), Date::ymd(2025, 1, 1));
    }

    #[test]
    fn add_months_clamps_to_the_last_day_of_a_shorter_month() {
        assert_eq!(Date::ymd(2025, 1, 31).add_months(1), Date::ymd(2025, 2, 28));
        assert_eq!(Date::ymd(2024, 1, 31).add_months(1), Date::ymd(2024, 2, 29));
        assert_eq!(Date::ymd(2024, 3, 31).add_months(1), Date::ymd(2024, 4, 30));
        assert_eq!(
            Date::ymd(2024, 3, 31).add_months(-1),
            Date::ymd(2024, 2, 29)
        );
        assert_eq!(
            Date::ymd(2024, 2, 29).add_months(12),
            Date::ymd(2025, 2, 28)
        );
        assert_eq!(
            Date::ymd(2024, 8, 31).add_months(-6),
            Date::ymd(2024, 2, 29)
        );
        assert_eq!(Date::ymd(2024, 1, 15).add_months(0), Date::ymd(2024, 1, 15));
    }

    #[test]
    fn add_months_keeps_the_day_where_it_fits() {
        assert_eq!(
            Date::ymd(2024, 11, 30).add_months(2),
            Date::ymd(2025, 1, 30)
        );
    }

    #[test]
    fn days_until_counts_both_ways() {
        assert_eq!(Date::ymd(2024, 1, 1).days_until(Date::ymd(2024, 3, 1)), 60);
        assert_eq!(Date::ymd(2024, 3, 1).days_until(Date::ymd(2024, 1, 1)), -60);
        assert_eq!(Date::ymd(2024, 3, 1).days_until(Date::ymd(2024, 3, 1)), 0);
    }

    #[test]
    fn first_and_last_of_month() {
        let day = Date::ymd(2024, 2, 14);
        assert_eq!(day.first_of_month(), Date::ymd(2024, 2, 1));
        assert_eq!(day.last_of_month(), Date::ymd(2024, 2, 29));
        assert_eq!(
            Date::ymd(2023, 2, 14).last_of_month(),
            Date::ymd(2023, 2, 28)
        );
        assert_eq!(
            Date::ymd(2024, 12, 5).last_of_month(),
            Date::ymd(2024, 12, 31)
        );
    }

    #[test]
    fn start_of_week_is_the_monday_on_or_before() {
        assert_eq!(
            Date::ymd(2026, 12, 7).start_of_week(),
            Date::ymd(2026, 12, 7)
        );
        assert_eq!(
            Date::ymd(2026, 12, 6).start_of_week(),
            Date::ymd(2026, 11, 30)
        );
        assert_eq!(
            Date::ymd(2027, 1, 1).start_of_week(),
            Date::ymd(2026, 12, 28)
        );
    }

    #[test]
    fn with_day_clamped_holds_the_day_inside_the_month() {
        assert_eq!(
            Date::ymd(2026, 2, 10).with_day_clamped(31),
            Date::ymd(2026, 2, 28)
        );
        assert_eq!(
            Date::ymd(2028, 2, 10).with_day_clamped(31),
            Date::ymd(2028, 2, 29)
        );
        assert_eq!(
            Date::ymd(2026, 3, 10).with_day_clamped(15),
            Date::ymd(2026, 3, 15)
        );
        assert_eq!(
            Date::ymd(2026, 3, 10).with_day_clamped(0),
            Date::ymd(2026, 3, 1)
        );
    }

    #[test]
    fn succ_and_pred_cross_a_year() {
        assert_eq!(Date::ymd(2024, 12, 31).succ(), Date::ymd(2025, 1, 1));
        assert_eq!(Date::ymd(2025, 1, 1).pred(), Date::ymd(2024, 12, 31));
    }

    #[test]
    fn orders_by_day() {
        assert!(Date::ymd(2024, 1, 31) < Date::ymd(2024, 2, 1));
        assert!(Date::ymd(2025, 1, 1) > Date::ymd(2024, 12, 31));
    }

    #[test]
    fn displays_and_parses_iso() {
        assert_eq!(Date::ymd(2024, 3, 9).to_string(), "2024-03-09");
        assert_eq!("2024-03-09".parse::<Date>(), Ok(Date::ymd(2024, 3, 9)));
        let day = Date::ymd(1999, 12, 31);
        assert_eq!(day.to_string().parse::<Date>(), Ok(day));
    }

    #[test]
    fn from_str_refuses_other_forms_and_missing_days() {
        for text in [
            "2024-02-30",
            "2024-13-01",
            "2024-3-09",
            "2024-03-09T00:00:00",
            "20240309",
            " 2024-03-09",
            "",
        ] {
            assert_eq!(
                text.parse::<Date>(),
                Err(TimeParseError::NotADate(text.to_owned())),
                "{text:?}"
            );
        }
    }
}
