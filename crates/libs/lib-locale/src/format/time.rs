//! Locale-aware time-of-day formatting.

use std::thread::LocalKey;

use icu_datetime::NoCalendarFormatter;
use icu_datetime::fieldsets::T;
use icu_datetime::input::Time;
use lib_core::TimeOfDay;

use super::{Cache, cached, icu_locale};
use crate::error::{Error, Result};
use crate::locale::Locale;

thread_local! {
    static SECONDS: Cache<Locale, NoCalendarFormatter<T>> = Cache::default();
    static MINUTES: Cache<Locale, NoCalendarFormatter<T>> = Cache::default();
}

fn try_format(
    time: TimeOfDay,
    cache: &'static LocalKey<Cache<Locale, NoCalendarFormatter<T>>>,
    fields: fn() -> T,
) -> Result<String> {
    let locale = crate::locale();
    let formatter = cached(cache, locale, || {
        NoCalendarFormatter::try_new(icu_locale(locale)?.into(), fields())
            .map_err(|error| Error::Format(format!("time formatter for {locale}: {error}")))
    })?;
    // The formatter shows no fraction, so the sub-second part is dropped.
    let icu = Time::try_new(time.hour(), time.minute(), time.second(), 0).map_err(|error| {
        Error::Format(format!(
            "time {:02}:{:02}:{:02} is not representable: {error}",
            time.hour(),
            time.minute(),
            time.second()
        ))
    })?;
    Ok(formatter.format(&icu).to_string())
}

/// A time of day to the second in the Locale's own clock (`3:04:05 pm` in `en-AU`, `15:04:05` in
/// `en-GB`), e.g. when a Toast was last raised. Falls back to 24-hour `HH:MM:SS`.
pub fn format_time(time: TimeOfDay) -> String {
    try_format(time, &SECONDS, T::hms).unwrap_or_else(|error| {
        tracing::warn!(%error, "time formatting failed; using 24-hour");
        format!(
            "{:02}:{:02}:{:02}",
            time.hour(),
            time.minute(),
            time.second()
        )
    })
}

/// A time of day to the minute in the Locale's own clock (`3:04 pm` in `en-AU`, `15:04` in
/// `en-GB`), e.g. an ACTIVITY line. Falls back to 24-hour `HH:MM`.
pub fn format_time_minutes(time: TimeOfDay) -> String {
    try_format(time, &MINUTES, T::hm).unwrap_or_else(|error| {
        tracing::warn!(%error, "time formatting failed; using 24-hour");
        format!("{:02}:{:02}", time.hour(), time.minute())
    })
}

/// A time of day as a log line's fixed `HH:MM:SS` column, 24-hour in every Locale. A log line is
/// diagnostic output, not a Message (`docs/localisation-design.md`), so it reads the same whoever
/// sends it in a report and its column lines up; it is drawn here rather than through a pattern
/// so every time a person reads comes from this crate (ADR-0066).
pub fn format_log_time(time: TimeOfDay) -> String {
    format!(
        "{:02}:{:02}:{:02}",
        time.hour(),
        time.minute(),
        time.second()
    )
}
