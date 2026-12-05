//! # Clock
//!
//! [`Clock`] is where a Client reads the moment now, the local time of a moment, and the calendar
//! day from. It has one source: the moment now and a conversion to local time. The day is the
//! local date of now, never read on its own, so a Clock can't report a day that disagrees with its
//! own `now` and `local_time`. [`Clock::system`] is the one reader of the real time and the
//! device's time zone, and `clippy.toml` bans calling it, so each composition root (each bin's
//! start, the Sync Server's `main`, `db-seed`) builds the one Clock under an `#[expect]` and hands
//! it on (ADR-0066). A test builds one on a moment and a zone it sets, so every View and module
//! dates its rows from one source, no module reads the machine's zone, and only the Shell notices
//! a new month. `Send + Sync`, so a Clock crosses into the writer, the fetcher and the Sync
//! Server's tasks.

use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use crate::time::{Date, LocalDateTime, TimeOfDay, Timestamp};

/// The moment now and where the person is, as a Client reads them, and the calendar day they
/// make. Cheap to clone: every clone reads the same source.
#[derive(Clone)]
pub struct Clock {
    now: Arc<dyn Fn() -> Timestamp + Send + Sync>,
    local: Arc<dyn Fn(Timestamp) -> LocalDateTime + Send + Sync>,
}

/// The handle [`Clock::settable`] returns: the day every clone of its Clock reads, moved by a
/// test to cross a day or a month.
#[derive(Clone, Debug)]
pub struct SettableDay(Arc<Mutex<Date>>);

impl SettableDay {
    /// Moves every clone of the Clock onto `day`.
    pub fn set(&self, day: Date) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = day;
    }

    /// The day the Clock reads now.
    pub fn get(&self) -> Date {
        // A `Date` is `Copy` and written whole, so a poisoned lock still holds a whole day.
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Clock {
    /// The real time and the device's time zone, read afresh on each call so a Client left
    /// running crosses midnight and follows a daylight-saving change. The one door to the real
    /// time: banned by `clippy.toml`, so only a composition root calls it, once, under an
    /// `#[expect]`, and hands the Clock on (ADR-0066).
    #[expect(
        clippy::disallowed_methods,
        reason = "the one door to the real time: every View and module reads now from the Clock this builds (ADR-0066)"
    )]
    pub fn system() -> Self {
        Self::new(Timestamp::now, LocalDateTime::in_system_zone)
    }

    /// A Clock reading now from `now` and a moment's local time through `local`, which a bin
    /// points at the real time and the device's time zone. A conversion rather than a zone, so
    /// the bin keeps the zone a daylight-saving change moves.
    pub fn new(
        now: impl Fn() -> Timestamp + Send + Sync + 'static,
        local: impl Fn(Timestamp) -> LocalDateTime + Send + Sync + 'static,
    ) -> Self {
        Self {
            now: Arc::new(now),
            local: Arc::new(local),
        }
    }

    /// A Clock reading midday UTC on the day the returned handle last set, in UTC, so a test can
    /// cross a month.
    pub fn settable(day: Date) -> (Self, SettableDay) {
        let set = SettableDay(Arc::new(Mutex::new(day)));
        let read = set.clone();
        (Self::east_of_utc(move || midday(read.get()), 0), set)
    }

    /// A Clock that always reads midday UTC on `day`, in UTC: the moment the Sample Ledger prices
    /// its Units at, so a test on a day reads the same ages and hours on every machine.
    pub fn fixed(day: Date) -> Self {
        Self::east_of_utc(move || midday(day), 0)
    }

    /// A Clock reading now from `now` and local time a fixed `hours` east of UTC (west if
    /// negative): a test's zone, with no daylight saving to move it.
    pub fn east_of_utc(now: impl Fn() -> Timestamp + Send + Sync + 'static, hours: i32) -> Self {
        Self::new(now, move |at| at.to_local_with_offset(hours * 3600))
    }

    /// The calendar day now: the local date of now, read once.
    pub fn today(&self) -> Date {
        self.local_time(self.now()).date()
    }

    /// The moment now, which a price's age is measured from.
    pub fn now(&self) -> Timestamp {
        (self.now)()
    }

    /// `at` as the wall-clock time where the person is, which an hour's price and a time of day
    /// are read in.
    pub fn local_time(&self, at: Timestamp) -> LocalDateTime {
        (self.local)(at)
    }
}

/// Midday UTC on `day`, the moment a Clock on a day alone reads as now.
fn midday(day: Date) -> Timestamp {
    Timestamp::at(day, TimeOfDay::hms(12, 0, 0))
}

impl fmt::Debug for Clock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Clock").field(&self.today()).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Brisbane's offset from UTC, in hours: no daylight saving, so every day reads the same.
    const BRISBANE: i32 = 10;

    fn at(date: Date, hour: u8, minute: u8) -> Timestamp {
        Timestamp::at(date, TimeOfDay::hms(hour, minute, 0))
    }

    #[test]
    fn a_settable_clock_reads_the_day_its_handle_last_set_in_every_clone() {
        let (clock, day) = Clock::settable(Date::ymd(2026, 9, 30));
        let other = clock.clone();
        assert_eq!(clock.today(), Date::ymd(2026, 9, 30));

        day.set(Date::ymd(2026, 10, 1));

        assert_eq!(clock.today(), Date::ymd(2026, 10, 1));
        assert_eq!(other.today(), Date::ymd(2026, 10, 1));
    }

    #[test]
    fn a_clock_is_read_on_another_thread() {
        let clock = Clock::fixed(Date::ymd(2026, 6, 15));

        let today = std::thread::spawn(move || clock.today())
            .join()
            .expect("the thread reading the Clock doesn't panic");

        assert_eq!(today, Date::ymd(2026, 6, 15));
    }

    #[test]
    #[expect(
        clippy::disallowed_methods,
        reason = "the system Clock's own test reads the real time"
    )]
    fn the_system_clock_reads_today_as_the_local_date_of_its_now() {
        let clock = Clock::system();
        let other = clock.clone();

        let before = clock.local_time(clock.now()).date();
        let today = std::thread::spawn(move || other.today())
            .join()
            .expect("the thread reading the Clock doesn't panic");
        let after = clock.local_time(clock.now()).date();

        assert!(before <= today && today <= after);
    }

    #[test]
    fn a_clock_on_a_day_alone_reads_midday_utc_on_that_day_as_now() {
        let (clock, day) = Clock::settable(Date::ymd(2026, 6, 15));
        assert_eq!(clock.now(), at(Date::ymd(2026, 6, 15), 12, 0));

        day.set(Date::ymd(2026, 7, 1));

        assert_eq!(clock.now(), at(Date::ymd(2026, 7, 1), 12, 0));
        assert_eq!(
            Clock::fixed(Date::ymd(2026, 6, 15)).now(),
            at(Date::ymd(2026, 6, 15), 12, 0)
        );
    }

    #[test]
    fn a_clock_reads_now_from_its_source() {
        let now = at(Date::ymd(2026, 6, 15), 8, 30);
        let clock = Clock::east_of_utc(move || now, 0);
        assert_eq!(clock.now(), now);
        assert_eq!(clock.today(), Date::ymd(2026, 6, 15));
    }

    #[test]
    fn a_clock_on_a_day_alone_reads_local_time_in_utc() {
        assert_eq!(
            Clock::fixed(Date::ymd(2026, 6, 15)).local_time(at(Date::ymd(2026, 6, 15), 23, 30)),
            LocalDateTime::new(Date::ymd(2026, 6, 15), TimeOfDay::hms(23, 30, 0))
        );
    }

    #[test]
    fn a_clock_reads_local_time_through_its_conversion() {
        let now = at(Date::ymd(2026, 6, 15), 23, 30);
        let clock = Clock::east_of_utc(move || now, BRISBANE);
        assert_eq!(
            clock.local_time(now),
            LocalDateTime::new(Date::ymd(2026, 6, 16), TimeOfDay::hms(9, 30, 0))
        );
    }

    #[test]
    fn a_fixed_clock_always_reads_its_day() {
        assert_eq!(
            Clock::fixed(Date::ymd(2026, 6, 15)).today(),
            Date::ymd(2026, 6, 15)
        );
    }

    #[test]
    fn today_is_the_local_date_of_now_across_midnight() {
        let now = at(Date::ymd(2026, 10, 21), 23, 30);
        let clock = Clock::east_of_utc(move || now, BRISBANE);
        assert_eq!(clock.today(), Date::ymd(2026, 10, 22));
    }
}
