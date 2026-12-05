//! The Clock the TUI reads the moment now, local time and the calendar day from: `lib-core`'s
//! system Clock, the real time and the device's time zone read on each call, so a TUI left running
//! crosses midnight. Until the Shell takes its Clock from `main` (#1686), this is the TUI's
//! composition root for it.

use lib_core::Clock;

/// The real time and the device's zone, which an Open Ledger and its Units read.
#[expect(
    clippy::disallowed_methods,
    reason = "the TUI's composition root for its Clock until the Shell takes it from `main` (#1686, ADR-0066)"
)]
pub fn wall_clock() -> Clock {
    Clock::system()
}
