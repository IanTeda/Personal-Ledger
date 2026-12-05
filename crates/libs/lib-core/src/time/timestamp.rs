//! [`Timestamp`]: an instant, in UTC.

use std::fmt;
use std::ops::{Add, Sub};
use std::str::FromStr;
use std::time::Duration;

use super::{Date, Elapsed, LocalDateTime, TimeOfDay, TimeParseError};

/// An instant, in UTC: when a price was fetched, a row written, a Toast raised. It holds whole
/// milliseconds, the stored text's precision, so an instant reads back from a row, serde or the
/// HLC's wire text equal to the one written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp(pub(super) jiff::Timestamp);

/// `at` cut to the whole millisecond at or before it, toward the past for instants before 1970
/// too, so every way to build a `Timestamp` holds what the stored text can.
#[expect(
    clippy::expect_used,
    reason = "the whole milliseconds fit an i64 because the library's range is far narrower, and flooring to the millisecond stays in range because the library's first instant is on a whole second, so no instant floors past it"
)]
fn whole_millis(at: jiff::Timestamp) -> jiff::Timestamp {
    let millis = i64::try_from(at.as_nanosecond().div_euclid(1_000_000))
        .expect("an instant's whole milliseconds fit an i64: the library's range is far narrower");
    jiff::Timestamp::from_millisecond(millis)
        .expect("flooring to the millisecond stays in range: the library's first instant is on a whole second")
}

impl Timestamp {
    /// 1970-01-01T00:00:00Z, for a test's or a drawing's instant that nothing reads back.
    pub const UNIX_EPOCH: Self = Self(jiff::Timestamp::UNIX_EPOCH);

    /// `text` read as [`FromStr`] does, without building the error a caller would only drop:
    /// a price history tries every point this way, and most bare dates fail.
    pub fn parse(text: &str) -> Option<Self> {
        jiff::Timestamp::from_str(text).ok().map(Self::from_jiff)
    }

    /// The seam's one door from the library's instant, truncating to the millisecond.
    pub(super) fn from_jiff(at: jiff::Timestamp) -> Self {
        Self(whole_millis(at))
    }

    /// The real time now, for `Clock::system` alone (ADR-0066): everything else reads now from
    /// `Clock` or its caller, so no test reads the real time.
    pub(crate) fn now() -> Self {
        Self::from_jiff(jiff::Timestamp::now())
    }

    /// `time` on `date`, read as UTC, for a literal. Panics only on the seam's first and last
    /// days, which the library can't hold every offset of.
    #[expect(
        clippy::expect_used,
        reason = "a literal instant; only the first and last days of years -9999 and 9999 fall outside the library's range"
    )]
    pub fn at(date: Date, time: TimeOfDay) -> Self {
        Self::from_jiff(
            jiff::tz::Offset::UTC
                .to_timestamp(date.0.to_datetime(time.0))
                .expect("a literal day and time inside years -9998..=9998 is a timestamp"),
        )
    }

    /// The UTC calendar day this instant falls on.
    pub fn date_utc(self) -> Date {
        Date(jiff::tz::Offset::UTC.to_datetime(self.0).date())
    }

    /// The time from `earlier` to this instant, negative when `earlier` is in fact later.
    pub fn since(self, earlier: Timestamp) -> Elapsed {
        Elapsed(self.0.duration_since(earlier.0))
    }

    /// The instant `seconds` after 1970-01-01T00:00:00Z, or `None` outside the seam's range.
    pub fn from_unix_seconds(seconds: i64) -> Option<Self> {
        jiff::Timestamp::from_second(seconds)
            .ok()
            .map(Self::from_jiff)
    }

    /// An RFC 2822 date, such as an HTTP `Retry-After`'s `Wed, 21 Oct 2015 07:28:00 GMT`, or `None`
    /// where the text isn't one.
    pub fn from_rfc2822(text: &str) -> Option<Self> {
        jiff::fmt::rfc2822::DateTimeParser::new()
            .parse_timestamp(text)
            .ok()
            .map(Self::from_jiff)
    }

    /// Whole seconds since 1970-01-01T00:00:00Z, cut toward zero.
    pub fn unix_seconds(self) -> i64 {
        self.0.as_second()
    }

    /// Whole milliseconds since 1970-01-01T00:00:00Z.
    pub fn unix_millis(self) -> i64 {
        self.0.as_millisecond()
    }

    /// The nanoseconds past `unix_seconds`, for the stored-text tests.
    #[cfg(test)]
    pub(crate) fn subsec_nanos(self) -> i32 {
        self.0.subsec_nanosecond()
    }

    /// This instant on a wall clock `seconds` east of UTC (negative for west). An offset past the
    /// ±25:59:59 any zone could have is held at that bound.
    pub fn to_local_with_offset(self, seconds: i32) -> LocalDateTime {
        let seconds = seconds.clamp(
            jiff::tz::Offset::MIN.seconds(),
            jiff::tz::Offset::MAX.seconds(),
        );
        let offset = jiff::tz::Offset::from_seconds(seconds).unwrap_or(jiff::tz::Offset::UTC);
        LocalDateTime(offset.to_datetime(self.0))
    }
}

/// The stored text (ADR-0066), the one text form an instant has in SQLite, serde and the HLC's
/// wire text: `YYYY-MM-DDTHH:MM:SS.sssZ`, in UTC with exactly three fraction digits, the
/// fixed-width form the schema's `strftime` defaults write, so rows sort as text.
impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let at = jiff::tz::Offset::UTC.to_datetime(self.0);
        write!(
            f,
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
            at.year(),
            at.month(),
            at.day(),
            at.hour(),
            at.minute(),
            at.second(),
            at.subsec_nanosecond() / 1_000_000,
        )
    }
}

/// Reads RFC 3339 with any offset, `Z` or `+00:00` included, and any fraction, truncating to the
/// millisecond, so rows and HLC text written in an older form still read.
impl FromStr for Timestamp {
    type Err = TimeParseError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        jiff::Timestamp::from_str(text)
            .map(Self::from_jiff)
            .map_err(|_| TimeParseError::NotATimestamp(text.to_owned()))
    }
}

/// A file's modified time or any other `SystemTime` as the seam's instant, so no crate rebuilds
/// one by hand. A time past the seam's range is held at its bound.
impl From<std::time::SystemTime> for Timestamp {
    fn from(at: std::time::SystemTime) -> Self {
        Self::from_jiff(
            jiff::Timestamp::try_from(at).unwrap_or(if at < std::time::UNIX_EPOCH {
                jiff::Timestamp::MIN
            } else {
                jiff::Timestamp::MAX
            }),
        )
    }
}

/// Moves the instant on. Panics past the seam's range, as `std::time::Instant` does.
impl Add<Duration> for Timestamp {
    type Output = Self;

    fn add(self, duration: Duration) -> Self {
        Self::from_jiff(self.0 + duration)
    }
}

/// Moves the instant back. Panics past the seam's range, as `std::time::Instant` does.
impl Sub<Duration> for Timestamp {
    type Output = Self;

    fn sub(self, duration: Duration) -> Self {
        Self::from_jiff(self.0 - duration)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_system_time_reads_either_side_of_the_epoch() {
        use std::time::UNIX_EPOCH;
        assert_eq!(
            Timestamp::from(UNIX_EPOCH + Duration::from_secs(86_400)).unix_seconds(),
            86_400
        );
        assert_eq!(
            Timestamp::from(UNIX_EPOCH + Duration::new(1_789_819_200, 123_456_789)).to_string(),
            "2026-09-19T12:00:00.123Z"
        );
        assert_eq!(
            Timestamp::from(UNIX_EPOCH - Duration::from_secs(60)).unix_seconds(),
            -60
        );
    }

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    #[test]
    fn at_reads_a_date_and_time_as_utc() {
        let instant = Timestamp::at(Date::ymd(2024, 2, 29), TimeOfDay::hms(12, 30, 5));
        assert_eq!(instant.to_string(), "2024-02-29T12:30:05.000Z");
        assert_eq!(instant.date_utc(), Date::ymd(2024, 2, 29));
    }

    #[test]
    fn unix_seconds_round_trip() {
        let instant = Timestamp::from_unix_seconds(1_700_000_000).unwrap();
        assert_eq!(instant.to_string(), "2023-11-14T22:13:20.000Z");
        assert_eq!(instant.unix_seconds(), 1_700_000_000);
        assert_eq!(instant.unix_millis(), 1_700_000_000_000);
        assert_eq!(Timestamp::from_unix_seconds(i64::MAX), None);
    }

    #[test]
    fn unix_millis_keeps_the_fraction() {
        assert_eq!(at("1970-01-01T00:00:01.250Z").unix_millis(), 1_250);
    }

    #[test]
    fn adds_and_subtracts_std_durations() {
        let noon = Timestamp::at(Date::ymd(2024, 12, 31), TimeOfDay::hms(12, 0, 0));
        assert_eq!(
            noon + Duration::from_secs(12 * 60 * 60),
            Timestamp::at(Date::ymd(2025, 1, 1), TimeOfDay::MIDNIGHT)
        );
        assert_eq!(
            noon - Duration::from_secs(90),
            Timestamp::at(Date::ymd(2024, 12, 31), TimeOfDay::hms(11, 58, 30))
        );
    }

    #[test]
    fn since_measures_days_hours_and_minutes() {
        let then = at("2024-01-01T00:00:00Z");
        let now = at("2024-01-03T05:07:30Z");
        let age = now.since(then);
        assert!(age.seconds() > 0);
        assert_eq!(age.days(), 2);
        assert_eq!(age.hours(), 53);
        assert_eq!(age.minutes(), 53 * 60 + 7);
        assert_eq!(age.seconds(), (53 * 60 + 7) * 60 + 30);
    }

    #[test]
    fn since_is_negative_when_the_other_instant_is_later() {
        let age = at("2024-01-01T00:00:00Z").since(at("2024-01-02T01:30:00Z"));
        assert!(age.seconds() < 0);
        assert_eq!(age.days(), -1);
        assert_eq!(age.hours(), -25);
        assert_eq!(age.minutes(), -(25 * 60 + 30));
    }

    #[test]
    fn under_a_minute_has_no_whole_minutes_either_way() {
        let a = at("2024-01-01T00:00:00Z");
        let b = at("2024-01-01T00:00:59Z");
        assert_eq!(b.since(a).minutes(), 0);
        assert_eq!(a.since(b).minutes(), 0);
        assert!(a.since(b).seconds() < 0);
    }

    #[test]
    fn to_local_with_offset_crosses_midnight_both_ways() {
        let late_utc = at("2024-02-28T20:30:00Z");
        let brisbane = late_utc.to_local_with_offset(10 * 60 * 60);
        assert_eq!(brisbane.date(), Date::ymd(2024, 2, 29));
        assert_eq!(brisbane.time(), TimeOfDay::hms(6, 30, 0));

        let early_utc = at("2024-03-01T03:00:00Z");
        let new_york = early_utc.to_local_with_offset(-5 * 60 * 60);
        assert_eq!(new_york.date(), Date::ymd(2024, 2, 29));
        assert_eq!(new_york.time(), TimeOfDay::hms(22, 0, 0));
    }

    #[test]
    fn to_local_with_offset_holds_an_impossible_offset_at_the_bound() {
        let instant = at("2024-01-01T00:00:00Z");
        assert_eq!(
            instant.to_local_with_offset(i32::MAX),
            instant.to_local_with_offset(25 * 60 * 60 + 59 * 60 + 59)
        );
    }

    #[test]
    fn displays_the_stored_form_with_exactly_three_fraction_digits() {
        assert_eq!(
            at("2024-03-09T01:02:03Z").to_string(),
            "2024-03-09T01:02:03.000Z"
        );
        assert_eq!(
            at("2024-03-09T01:02:03.5Z").to_string(),
            "2024-03-09T01:02:03.500Z"
        );
        assert_eq!(
            at("1969-12-31T23:59:59.250Z").to_string(),
            "1969-12-31T23:59:59.250Z"
        );
    }

    #[test]
    fn every_constructor_truncates_to_the_millisecond() {
        let sub_milli: Timestamp = "2024-03-09T01:02:03.123456789Z".parse().unwrap();
        assert_eq!(sub_milli.subsec_nanos(), 123_000_000);
        assert_eq!(sub_milli.to_string(), "2024-03-09T01:02:03.123Z");

        let before_1970: Timestamp = "1969-12-31T23:59:59.999999Z".parse().unwrap();
        assert_eq!(before_1970.unix_millis(), -1);
        assert_eq!(before_1970.to_string(), "1969-12-31T23:59:59.999Z");

        let noon = Timestamp::at(Date::ymd(2024, 12, 31), TimeOfDay::hms(12, 0, 0));
        assert_eq!(
            (noon + Duration::from_nanos(1_999_999)).to_string(),
            "2024-12-31T12:00:00.001Z"
        );
        assert_eq!(
            (noon - Duration::from_nanos(1)).to_string(),
            "2024-12-31T11:59:59.999Z"
        );

        assert_eq!(
            Timestamp::from(std::time::UNIX_EPOCH + Duration::new(1_789_819_200, 123_456_789))
                .subsec_nanos(),
            123_000_000
        );
        assert_eq!(
            Timestamp::from_unix_seconds(-1).unwrap().unix_millis(),
            -1_000
        );
        assert_eq!(
            Timestamp::from_rfc2822("Wed, 21 Oct 2015 07:28:00 GMT")
                .unwrap()
                .subsec_nanos(),
            0
        );
    }

    #[test]
    fn parses_any_offset_into_utc() {
        assert_eq!(at("2024-03-09T11:02:03+10:00"), at("2024-03-09T01:02:03Z"));
        assert_eq!(
            at("2024-03-09T01:02:03.123+00:00"),
            at("2024-03-09T01:02:03.123Z")
        );
    }

    #[test]
    fn display_round_trips() {
        let instant = at("2031-07-04T23:59:59.999Z");
        assert_eq!(instant.to_string().parse::<Timestamp>(), Ok(instant));
    }

    #[test]
    fn from_str_refuses_text_without_an_offset() {
        for text in ["2024-03-09T01:02:03", "2024-03-09", "yesterday", ""] {
            assert_eq!(
                text.parse::<Timestamp>(),
                Err(TimeParseError::NotATimestamp(text.to_owned())),
                "{text:?}"
            );
        }
    }

    #[test]
    fn reads_an_rfc_2822_date_and_refuses_other_text() {
        assert_eq!(
            Timestamp::from_rfc2822("Wed, 21 Oct 2015 07:28:00 GMT"),
            Some(at("2015-10-21T07:28:00Z"))
        );
        assert_eq!(
            Timestamp::from_rfc2822("Thu, 29 Feb 2024 05:34 -0500"),
            Some(at("2024-02-29T10:34:00Z"))
        );
        assert_eq!(Timestamp::from_rfc2822("soon"), None);
        assert_eq!(Timestamp::from_rfc2822("2015-10-21T07:28:00Z"), None);
    }

    #[test]
    fn orders_by_instant() {
        assert!(at("2024-03-09T11:00:00+10:00") < at("2024-03-09T01:00:01Z"));
    }

    #[test]
    fn display_writes_utc_whatever_offset_was_read() {
        assert_eq!(
            at("2024-03-09T11:02:03+10:00").to_string(),
            "2024-03-09T01:02:03.000Z"
        );
    }
}
