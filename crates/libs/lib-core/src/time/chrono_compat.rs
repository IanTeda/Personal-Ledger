//! The temporary `chrono` bridge, behind the `chrono-compat` feature: `From` both ways between each
//! seam type and its `chrono` twin, so a crate not yet moved onto the seam converts at its edges
//! while the move runs slice by slice. The last slice of the move off `chrono` (#1669) deletes
//! this module and the feature with it.
//!
//! `chrono` reaches about ±262,000 years and the seam ±9,999, so a `chrono` value past year 9999
//! panics coming in. No Ledger holds one.

use chrono::{Datelike, Timelike};

use super::{Date, Elapsed, LocalDateTime, TimeOfDay, Timestamp, Weekday};

impl From<chrono::NaiveDate> for Date {
    #[expect(
        clippy::expect_used,
        reason = "a Ledger's chrono days sit inside years -9999..=9999, which the seam holds"
    )]
    fn from(day: chrono::NaiveDate) -> Self {
        Date::new(day.year(), day.month() as u8, day.day() as u8)
            .expect("a chrono day inside years -9999..=9999 is a seam Date")
    }
}

impl From<Date> for chrono::NaiveDate {
    #[expect(
        clippy::expect_used,
        reason = "chrono's day range covers the seam's years -9999..=9999"
    )]
    fn from(day: Date) -> Self {
        chrono::NaiveDate::from_ymd_opt(day.year(), u32::from(day.month()), u32::from(day.day()))
            .expect("every seam Date is a chrono day")
    }
}

impl From<chrono::NaiveTime> for TimeOfDay {
    #[expect(
        clippy::expect_used,
        reason = "a chrono time's parts are in range once its leap second is folded into the second before"
    )]
    fn from(time: chrono::NaiveTime) -> Self {
        // chrono marks a leap second with a nanosecond past a billion; the seam has none, so it
        // reads as the last instant of the second before.
        let nanos = time.nanosecond().min(999_999_999);
        TimeOfDay(
            jiff::civil::Time::new(
                time.hour() as i8,
                time.minute() as i8,
                time.second() as i8,
                nanos as i32,
            )
            .expect("a chrono time without its leap second is a seam time"),
        )
    }
}

impl From<TimeOfDay> for chrono::NaiveTime {
    #[expect(
        clippy::expect_used,
        reason = "a seam time's parts are always a chrono time"
    )]
    fn from(time: TimeOfDay) -> Self {
        chrono::NaiveTime::from_hms_nano_opt(
            u32::from(time.hour()),
            u32::from(time.minute()),
            u32::from(time.second()),
            time.0.subsec_nanosecond().unsigned_abs(),
        )
        .expect("every seam time is a chrono time")
    }
}

impl From<chrono::NaiveDateTime> for LocalDateTime {
    fn from(at: chrono::NaiveDateTime) -> Self {
        LocalDateTime::new(at.date().into(), at.time().into())
    }
}

impl From<LocalDateTime> for chrono::NaiveDateTime {
    fn from(at: LocalDateTime) -> Self {
        chrono::NaiveDateTime::new(at.date().into(), at.time().into())
    }
}

impl From<chrono::DateTime<chrono::Utc>> for Timestamp {
    #[expect(
        clippy::expect_used,
        reason = "a Ledger's chrono instants sit inside years -9999..=9999, which the seam holds"
    )]
    fn from(at: chrono::DateTime<chrono::Utc>) -> Self {
        // chrono's nanosecond is never negative and may hold a leap second; jiff's carries the
        // second's sign, which `new` normalises from a positive one.
        let nanos = at.timestamp_subsec_nanos().min(999_999_999);
        Timestamp(
            jiff::Timestamp::new(at.timestamp(), nanos as i32)
                .expect("a chrono instant inside years -9999..=9999 is a seam Timestamp"),
        )
    }
}

impl From<Timestamp> for chrono::DateTime<chrono::Utc> {
    #[expect(
        clippy::expect_used,
        reason = "chrono's instant range covers the seam's years -9999..=9999"
    )]
    fn from(at: Timestamp) -> Self {
        let nanos = at.0.as_nanosecond();
        let seconds = nanos.div_euclid(1_000_000_000);
        let subsec = nanos.rem_euclid(1_000_000_000);
        chrono::DateTime::from_timestamp(seconds as i64, subsec as u32)
            .expect("every seam Timestamp is a chrono instant")
    }
}

impl From<chrono::Weekday> for Weekday {
    fn from(day: chrono::Weekday) -> Self {
        match day {
            chrono::Weekday::Mon => Weekday::Monday,
            chrono::Weekday::Tue => Weekday::Tuesday,
            chrono::Weekday::Wed => Weekday::Wednesday,
            chrono::Weekday::Thu => Weekday::Thursday,
            chrono::Weekday::Fri => Weekday::Friday,
            chrono::Weekday::Sat => Weekday::Saturday,
            chrono::Weekday::Sun => Weekday::Sunday,
        }
    }
}

impl From<Weekday> for chrono::Weekday {
    fn from(day: Weekday) -> Self {
        match day {
            Weekday::Monday => chrono::Weekday::Mon,
            Weekday::Tuesday => chrono::Weekday::Tue,
            Weekday::Wednesday => chrono::Weekday::Wed,
            Weekday::Thursday => chrono::Weekday::Thu,
            Weekday::Friday => chrono::Weekday::Fri,
            Weekday::Saturday => chrono::Weekday::Sat,
            Weekday::Sunday => chrono::Weekday::Sun,
        }
    }
}

impl From<chrono::TimeDelta> for Elapsed {
    fn from(delta: chrono::TimeDelta) -> Self {
        Elapsed(jiff::SignedDuration::new(
            delta.num_seconds(),
            delta.subsec_nanos(),
        ))
    }
}

impl From<Elapsed> for chrono::TimeDelta {
    #[expect(
        clippy::expect_used,
        reason = "an Elapsed between two seam instants is under 20,000 years, inside chrono's ±292 million"
    )]
    fn from(elapsed: Elapsed) -> Self {
        let nanos = elapsed.0.as_nanos();
        let seconds = nanos.div_euclid(1_000_000_000);
        let subsec = nanos.rem_euclid(1_000_000_000);
        chrono::TimeDelta::new(seconds as i64, subsec as u32)
            .expect("an Elapsed between seam instants is a chrono TimeDelta")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_convert_both_ways() {
        let theirs = chrono::NaiveDate::from_ymd_opt(2024, 2, 29).unwrap();
        let ours = Date::from(theirs);
        assert_eq!(ours, Date::ymd(2024, 2, 29));
        assert_eq!(chrono::NaiveDate::from(ours), theirs);
    }

    #[test]
    fn times_convert_both_ways() {
        let theirs = chrono::NaiveTime::from_hms_nano_opt(23, 59, 7, 123_456_789).unwrap();
        let ours = TimeOfDay::from(theirs);
        assert_eq!((ours.hour(), ours.minute(), ours.second()), (23, 59, 7));
        assert_eq!(chrono::NaiveTime::from(ours), theirs);
    }

    #[test]
    fn a_leap_second_reads_as_the_end_of_the_second_before() {
        let leap = chrono::NaiveTime::from_hms_nano_opt(23, 59, 59, 1_500_000_000).unwrap();
        let ours = TimeOfDay::from(leap);
        assert_eq!(ours.second(), 59);
        assert_eq!(
            chrono::NaiveTime::from(ours),
            chrono::NaiveTime::from_hms_nano_opt(23, 59, 59, 999_999_999).unwrap()
        );
    }

    #[test]
    fn local_date_times_convert_both_ways() {
        let theirs = chrono::NaiveDate::from_ymd_opt(2024, 2, 29)
            .unwrap()
            .and_hms_opt(6, 30, 0)
            .unwrap();
        let ours = LocalDateTime::from(theirs);
        assert_eq!(
            ours,
            LocalDateTime::new(Date::ymd(2024, 2, 29), TimeOfDay::hms(6, 30, 0))
        );
        assert_eq!(chrono::NaiveDateTime::from(ours), theirs);
    }

    #[test]
    fn timestamps_convert_both_ways_before_and_after_the_epoch() {
        for text in [
            "2024-03-09T01:02:03.123456789Z",
            "1969-12-31T23:59:59.250Z",
            "1900-01-01T00:00:00Z",
        ] {
            let theirs: chrono::DateTime<chrono::Utc> = text.parse().unwrap();
            let ours = Timestamp::from(theirs);
            assert_eq!(ours, text.parse::<Timestamp>().unwrap(), "{text}");
            assert_eq!(
                chrono::DateTime::<chrono::Utc>::from(ours),
                theirs,
                "{text}"
            );
        }
    }

    #[test]
    fn weekdays_convert_both_ways() {
        for (theirs, ours) in [
            (chrono::Weekday::Mon, Weekday::Monday),
            (chrono::Weekday::Tue, Weekday::Tuesday),
            (chrono::Weekday::Wed, Weekday::Wednesday),
            (chrono::Weekday::Thu, Weekday::Thursday),
            (chrono::Weekday::Fri, Weekday::Friday),
            (chrono::Weekday::Sat, Weekday::Saturday),
            (chrono::Weekday::Sun, Weekday::Sunday),
        ] {
            assert_eq!(Weekday::from(theirs), ours);
            assert_eq!(chrono::Weekday::from(ours), theirs);
        }
    }

    #[test]
    fn elapsed_converts_both_ways_including_negative() {
        for delta in [
            chrono::TimeDelta::milliseconds(-90_500),
            chrono::TimeDelta::seconds(3_600),
            chrono::TimeDelta::nanoseconds(-1),
        ] {
            let ours = Elapsed::from(delta);
            assert_eq!(ours.seconds(), delta.num_seconds());
            assert_eq!(chrono::TimeDelta::from(ours), delta);
        }
    }
}
