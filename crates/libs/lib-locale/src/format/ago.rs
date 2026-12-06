//! How long ago something happened, in words: the one "N ago" every View reads.

use lib_core::Elapsed;

use crate::msg;

/// `elapsed` as the largest whole unit back from now: "just now" under a minute, then minutes,
/// hours, days, weeks under 30 days, 30-day months under 365 days, and 365-day years. A negative
/// `elapsed`, a clock that reads earlier than the moment, is "just now" rather than a time ahead.
pub fn ago(elapsed: Elapsed) -> String {
    let days = elapsed.days();
    if elapsed.minutes() < 1 {
        msg::ago_just_now()
    } else if elapsed.hours() < 1 {
        msg::ago_minutes(elapsed.minutes())
    } else if days < 1 {
        msg::ago_hours(elapsed.hours())
    } else if days < 7 {
        msg::ago_days(days)
    } else if days < 30 {
        msg::ago_weeks(days / 7)
    } else if days < 365 {
        msg::ago_months(days / 30)
    } else {
        msg::ago_years(days / 365)
    }
}

#[cfg(test)]
mod tests {
    use lib_core::Timestamp;

    use super::*;
    use crate::{Locale, with_locale};

    const MINUTE: i64 = 60;
    const HOUR: i64 = 60 * MINUTE;
    const DAY: i64 = 24 * HOUR;

    /// `seconds` back from a fixed instant, signed so a clock set back reads negative.
    fn back(seconds: i64) -> Elapsed {
        let now = Timestamp::from_unix_seconds(1_800_000_000).expect("a representable instant");
        let at =
            Timestamp::from_unix_seconds(1_800_000_000 - seconds).expect("a representable instant");
        now.since(at)
    }

    #[test]
    fn each_bucket_starts_at_its_edge() {
        let cases = [
            (59, "just now"),
            (MINUTE, "1 minute ago"),
            (59 * MINUTE, "59 minutes ago"),
            (HOUR, "1 hour ago"),
            (23 * HOUR, "23 hours ago"),
            (DAY, "1 day ago"),
            (6 * DAY, "6 days ago"),
            (7 * DAY, "1 week ago"),
            (29 * DAY, "4 weeks ago"),
            (30 * DAY, "1 month ago"),
            (364 * DAY, "12 months ago"),
            (365 * DAY, "1 year ago"),
        ];
        for (seconds, text) in cases {
            assert_eq!(
                with_locale(Locale::EnUs, || ago(back(seconds))),
                text,
                "{seconds} s"
            );
        }
    }

    #[test]
    fn a_clock_set_back_reads_just_now() {
        assert_eq!(
            with_locale(Locale::EnUs, || ago(back(-5 * MINUTE))),
            "just now"
        );
    }
}
