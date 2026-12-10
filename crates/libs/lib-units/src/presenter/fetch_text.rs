//! How a fetch's times read (#1387, #1871): the Last fetch fact and when a backed-off fetch is
//! tried again, rendered at each redraw from the times [`UnitPricing`](crate::UnitPricing) hands
//! over. Why a fetch failed comes already rendered, from `lib-prices`, which renders the same for
//! its own Price Sources table.

use lib_core::Timestamp;
use lib_locale::format::ago;

use crate::{LastFetched, msg};

/// The Last fetch fact at `now`: `Fetched 4 minutes ago`, or `Failed 4 minutes ago · Not found:
/// Yahoo Finance has no BHP.AX in AUD · tries again in 11 minutes`.
pub fn last_fetch_text(last: &LastFetched, now: Timestamp) -> String {
    match last {
        LastFetched::Fetched { at } => msg::units_last_fetch_fetched(&ago(now.since(*at))),
        LastFetched::Failed {
            at,
            reason,
            retry_at,
        } => {
            msg::units_last_fetch_failed(&ago(now.since(*at)), reason, &retry_text(*retry_at, now))
        }
    }
}

/// When a backed-off fetch is tried again: `tries again in 11 minutes`, rounded up.
pub fn retry_text(retry_at: Timestamp, now: Timestamp) -> String {
    let seconds = retry_at.since(now).seconds();
    if seconds <= 0 {
        return msg::units_retry_next_check();
    }
    let minutes = (seconds + 59) / 60;
    if minutes < 60 {
        msg::units_retry_minutes(minutes)
    } else {
        msg::units_retry_hours((minutes + 59) / 60)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::presenter::test_support::{locale, now};

    #[test]
    fn the_last_fetch_reads_its_age_and_a_failure_its_reason_and_retry() {
        locale();
        let at = now() - Duration::from_mins(4);
        assert_eq!(
            last_fetch_text(&LastFetched::Fetched { at }, now()),
            "Fetched 4 minutes ago"
        );
        let failed = LastFetched::Failed {
            at,
            reason: "Not found: Yahoo Finance has no BHP.AX in AUD".to_string(),
            retry_at: now() + Duration::from_mins(11),
        };
        assert_eq!(
            last_fetch_text(&failed, now()),
            "Failed 4 minutes ago · Not found: Yahoo Finance has no BHP.AX in AUD · tries again in 11 minutes"
        );
    }

    #[test]
    fn a_retry_due_reads_the_next_check_and_a_long_one_in_hours() {
        locale();
        assert_eq!(retry_text(now(), now()), "tries again at the next check");
        assert_eq!(
            retry_text(now() + Duration::from_mins(90), now()),
            "tries again in 2 hours"
        );
    }
}
