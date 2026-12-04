//! The Clock the TUI reads the moment now, local time and the calendar day from: the real time and
//! the device's time zone, read on each call, so a TUI left running crosses midnight. Built here,
//! not in `lib-core`, since reading the time and the zone is I/O.

use lib_core::{Clock, LocalDateTime, Timestamp};

/// The real time and the device's zone, which an Open Ledger and its Units read.
#[expect(
    clippy::disallowed_methods,
    reason = "the bin's one door to the real time: every View and module reads now from this Clock (ADR-0066)"
)]
pub fn wall_clock() -> Clock {
    Clock::new(Timestamp::now, LocalDateTime::in_system_zone)
}
