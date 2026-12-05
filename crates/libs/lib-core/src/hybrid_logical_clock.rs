//! # Hybrid Logical Clock domain type
//!
//! This module defines [`HybridLogicalClock`], the timestamp type
//! [ADR-0009](../../../../docs/adr/0009-lww-sqlite-change-set-log.md) requires for Change
//! Set conflict resolution: physical time plus a monotonic logical counter, rather than a
//! bare wall-clock value that can collide or run backwards across independent Clients.
//!
//! [`HlcClock`] is the generator a Client or the Sync Server holds to mint
//! [`HybridLogicalClock`] values for its own events (`tick`) and to merge in a
//! timestamp observed on an incoming Change Set (`observe`), following the standard
//! Hybrid Logical Clock algorithm (Kulkarni et al., "Logical Physical Clocks").

/// A Hybrid Logical Clock timestamp: physical time plus a logical tie-breaking counter.
///
/// Two [`HybridLogicalClock`] values compare by physical time first, and by the logical
/// counter when the physical component is equal -- the ordering ADR-0009's per-field
/// last-write-wins rule needs. Client-ID tie-breaking on an exact match (same physical
/// *and* logical) is the caller's responsibility (see the Change Set's own `client_id`
/// field), since a bare `HybridLogicalClock` doesn't know which Client produced it.
#[derive(Debug, Copy, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HybridLogicalClock {
    physical: crate::Timestamp,
    logical: u32,
}

impl HybridLogicalClock {
    /// The physical-time component.
    pub fn physical(&self) -> crate::Timestamp {
        self.physical
    }

    /// The logical tie-breaking counter.
    pub fn logical(&self) -> u32 {
        self.logical
    }

    /// Create a mock `HybridLogicalClock` for testing.
    ///
    /// Not `#[cfg(test)]`-gated so downstream crates (e.g. `lib_database`'s own
    /// `ChangeSet::mock()`) can use it in their own test builds -- same convention as
    /// [`RowID::mock()`](../row_id/struct.RowID.html#method.mock).
    pub fn mock() -> Self {
        Self {
            physical: fixed_physical(),
            logical: 0,
        }
    }
}

/// The mock's instant: fixed, since nothing about a mock clock needs the real time.
fn fixed_physical() -> crate::Timestamp {
    crate::Timestamp::at(crate::Date::ymd(2026, 1, 1), crate::TimeOfDay::MIDNIGHT)
}

impl PartialOrd for HybridLogicalClock {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for HybridLogicalClock {
    /// Compare by physical time first, then by the logical counter.
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.physical
            .cmp(&other.physical)
            .then(self.logical.cmp(&other.logical))
    }
}

impl std::fmt::Display for HybridLogicalClock {
    /// Format as `<stored form>:<logical counter>`, e.g. `2026-12-05T01:02:03.456Z:7`, the
    /// canonical wire/storage form: the physical part is the seam's stored text (ADR-0066).
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.physical, self.logical)
    }
}

impl std::str::FromStr for HybridLogicalClock {
    type Err = HybridLogicalClockError;

    /// Parse a `HybridLogicalClock` from its `<stored form>:<logical counter>` form. The physical
    /// part reads as `Timestamp` does, so older `…+00:00` text still parses.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (physical_str, logical_str) = s
            .rsplit_once(':')
            .ok_or_else(|| HybridLogicalClockError::InvalidFormat(s.to_string()))?;

        let physical = physical_str
            .parse::<crate::Timestamp>()
            .map_err(|e| HybridLogicalClockError::InvalidTimestamp(e.to_string()))?;

        let logical = logical_str
            .parse::<u32>()
            .map_err(|e| HybridLogicalClockError::InvalidLogicalCounter(e.to_string()))?;

        Ok(Self { physical, logical })
    }
}

// SQLx implementations for HybridLogicalClock, stored as TEXT in SQLite via its Display form.
#[cfg(feature = "sqlx")]
impl sqlx::Type<sqlx::Sqlite> for HybridLogicalClock {
    fn type_info() -> sqlx::sqlite::SqliteTypeInfo {
        <String as sqlx::Type<sqlx::Sqlite>>::type_info()
    }
}

#[cfg(feature = "sqlx")]
impl<'q> sqlx::Encode<'q, sqlx::Sqlite> for HybridLogicalClock {
    fn encode_by_ref(
        &self,
        buf: &mut <sqlx::Sqlite as sqlx::Database>::ArgumentBuffer<'q>,
    ) -> Result<sqlx::encode::IsNull, sqlx::error::BoxDynError> {
        <String as sqlx::Encode<'q, sqlx::Sqlite>>::encode(self.to_string(), buf)
    }
}

#[cfg(feature = "sqlx")]
impl<'r> sqlx::Decode<'r, sqlx::Sqlite> for HybridLogicalClock {
    fn decode(value: sqlx::sqlite::SqliteValueRef<'r>) -> Result<Self, sqlx::error::BoxDynError> {
        let s = <String as sqlx::Decode<sqlx::Sqlite>>::decode(value)?;
        Ok(s.parse()?)
    }
}

/// Errors that can occur parsing a [`HybridLogicalClock`] from its string form.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum HybridLogicalClockError {
    /// The string didn't contain the `<timestamp>:<logical>` separator.
    #[error("Invalid HybridLogicalClock format: {0}")]
    InvalidFormat(String),

    /// The timestamp portion wasn't an instant the seam's stored form, or an older form, reads.
    #[error("Invalid HybridLogicalClock timestamp: {0}")]
    InvalidTimestamp(String),

    /// The logical-counter portion wasn't a valid `u32`.
    #[error("Invalid HybridLogicalClock logical counter: {0}")]
    InvalidLogicalCounter(String),
}

/// A generator of monotonically increasing [`HybridLogicalClock`] values.
///
/// One `HlcClock` belongs to one Client (or the Sync Server), tracking the last
/// [`HybridLogicalClock`] it has produced or observed so that every subsequent value it
/// mints is strictly greater -- the property ADR-0009's last-write-wins rule relies on.
/// It reads physical time from the [`Clock`](crate::Clock) its composition root hands it,
/// so a test drives it across a clock step without the real time (ADR-0066).
#[derive(Debug)]
pub struct HlcClock {
    clock: crate::Clock,
    last: Option<HybridLogicalClock>,
}

impl HlcClock {
    /// Create a new `HlcClock` with no prior history, reading physical time from `clock`.
    pub fn new(clock: crate::Clock) -> Self {
        Self { clock, last: None }
    }

    /// Mint a [`HybridLogicalClock`] for a local event.
    ///
    /// If wall-clock time has moved on since the last tick/observe, the new value uses
    /// that physical time with logical reset to `0`. If wall-clock time hasn't advanced
    /// (or has gone backwards -- clock skew), the physical component is held at the last
    /// known value and the logical counter is incremented, guaranteeing strict ordering.
    pub fn tick(&mut self) -> HybridLogicalClock {
        let now = self.clock.now();
        let next = match self.last {
            Some(last) if now > last.physical => HybridLogicalClock {
                physical: now,
                logical: 0,
            },
            Some(last) => HybridLogicalClock {
                physical: last.physical,
                logical: last.logical + 1,
            },
            None => HybridLogicalClock {
                physical: now,
                logical: 0,
            },
        };
        self.last = Some(next);
        next
    }

    /// Merge in a [`HybridLogicalClock`] observed on an incoming Change Set, and mint the
    /// local event's own timestamp from the merge -- the receive-side half of the HLC
    /// algorithm, ensuring a Client's own clock never falls behind one it has seen.
    pub fn observe(&mut self, remote: HybridLogicalClock) -> HybridLogicalClock {
        let now = self.clock.now();
        let last_physical = self.last.map(|l| l.physical);
        #[expect(
            clippy::expect_used,
            reason = "the candidate list always holds Some(now), so max() is never None"
        )]
        let max_physical = [Some(now), last_physical, Some(remote.physical)]
            .into_iter()
            .flatten()
            .max()
            .expect("at least one physical timestamp is always present");

        let logical = match (
            last_physical == Some(max_physical),
            remote.physical == max_physical,
        ) {
            (true, true) => {
                self.last
                    .map(|l| l.logical)
                    .unwrap_or(0)
                    .max(remote.logical)
                    + 1
            }
            (true, false) => self.last.map(|l| l.logical).unwrap_or(0) + 1,
            (false, true) => remote.logical + 1,
            (false, false) => 0,
        };

        let next = HybridLogicalClock {
            physical: max_physical,
            logical,
        };
        self.last = Some(next);
        next
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex, PoisonError};
    use std::time::Duration;

    use super::*;

    /// A Clock reading the instant its handle last set, in UTC, so a test steps physical time
    /// forwards, holds it or steps it back.
    fn movable_clock() -> (crate::Clock, Arc<Mutex<crate::Timestamp>>) {
        let instant = Arc::new(Mutex::new(fixed_physical()));
        let read = Arc::clone(&instant);
        let clock = crate::Clock::east_of_utc(
            move || *read.lock().unwrap_or_else(PoisonError::into_inner),
            0,
        );
        (clock, instant)
    }

    fn step(instant: &Mutex<crate::Timestamp>, by: Duration, forwards: bool) {
        let mut at = instant.lock().unwrap_or_else(PoisonError::into_inner);
        *at = if forwards { *at + by } else { *at - by };
    }

    #[test]
    fn tick_produces_strictly_increasing_values() {
        let (clock, instant) = movable_clock();
        let mut hlc = HlcClock::new(clock);
        let first = hlc.tick();
        step(&instant, Duration::from_secs(1), true);
        let second = hlc.tick();
        assert!(first < second);
        assert_eq!(second.logical(), 0);
    }

    #[test]
    fn tick_bumps_logical_when_physical_time_has_not_advanced() {
        let (clock, _instant) = movable_clock();
        let mut hlc = HlcClock::new(clock);
        let first = hlc.tick();
        let second = hlc.tick();
        assert_eq!(second.physical(), first.physical());
        assert_eq!(second.logical(), first.logical() + 1);
    }

    #[test]
    fn tick_and_observe_keep_their_order_across_a_backwards_clock_step() {
        let (clock, instant) = movable_clock();
        let mut hlc = HlcClock::new(clock);
        let before = hlc.tick();

        step(&instant, Duration::from_secs(60), false);
        let ticked = hlc.tick();
        let remote = HybridLogicalClock {
            physical: fixed_physical() - Duration::from_secs(120),
            logical: 7,
        };
        let observed = hlc.observe(remote);

        assert!(before < ticked);
        assert_eq!(ticked.physical(), before.physical());
        assert!(ticked < observed);
        assert!(remote < observed);
        assert_eq!(observed.physical(), before.physical());
    }

    #[test]
    fn observe_advances_past_a_remote_timestamp_ahead_of_local_clock() {
        let (clock, _instant) = movable_clock();
        let mut hlc = HlcClock::new(clock);
        let remote = HybridLogicalClock {
            physical: crate::Timestamp::at(
                crate::Date::ymd(2999, 1, 1),
                crate::TimeOfDay::MIDNIGHT,
            ),
            logical: 5,
        };
        let merged = hlc.observe(remote);
        assert!(merged > remote);
    }

    #[test]
    fn observe_advances_past_a_remote_timestamp_behind_local_clock() {
        let (clock, _instant) = movable_clock();
        let mut hlc = HlcClock::new(clock);
        let local = hlc.tick();
        let remote = HybridLogicalClock {
            physical: crate::Timestamp::at(
                crate::Date::ymd(2000, 1, 1),
                crate::TimeOfDay::MIDNIGHT,
            ),
            logical: 99,
        };
        let merged = hlc.observe(remote);
        assert!(merged > local);
        assert!(merged > remote);
    }

    #[test]
    fn display_and_from_str_round_trip() {
        let (clock, _instant) = movable_clock();
        let value = HlcClock::new(clock).tick();
        let parsed: HybridLogicalClock = value.to_string().parse().unwrap();
        assert_eq!(value, parsed);
    }

    #[test]
    fn writes_the_stored_form_and_reads_it_back() {
        let value = HybridLogicalClock {
            physical: "2026-12-05T01:02:03.456Z".parse().unwrap(),
            logical: 7,
        };
        assert_eq!(value.to_string(), "2026-12-05T01:02:03.456Z:7");
        assert_eq!("2026-12-05T01:02:03.456Z:7".parse(), Ok(value));
    }

    #[test]
    fn reads_an_older_offset_form() {
        let parsed: HybridLogicalClock = "2026-12-05T01:02:03.456789+00:00:3".parse().unwrap();
        assert_eq!(parsed.to_string(), "2026-12-05T01:02:03.456Z:3");
    }

    #[test]
    fn from_str_rejects_missing_separator() {
        let result: Result<HybridLogicalClock, _> = "not-a-clock".parse();
        assert!(matches!(
            result,
            Err(HybridLogicalClockError::InvalidFormat(_))
        ));
    }

    #[test]
    fn from_str_rejects_invalid_timestamp() {
        let result: Result<HybridLogicalClock, _> = "not-a-timestamp:0".parse();
        assert!(matches!(
            result,
            Err(HybridLogicalClockError::InvalidTimestamp(_))
        ));
    }

    #[test]
    fn from_str_rejects_invalid_logical_counter() {
        let result: Result<HybridLogicalClock, _> = "2026-01-01T00:00:00Z:not-a-number".parse();
        assert!(matches!(
            result,
            Err(HybridLogicalClockError::InvalidLogicalCounter(_))
        ));
    }

    #[test]
    fn ordering_compares_physical_then_logical() {
        let base = fixed_physical();
        let earlier = HybridLogicalClock {
            physical: base,
            logical: 5,
        };
        let later_logical = HybridLogicalClock {
            physical: base,
            logical: 6,
        };
        let later_physical = HybridLogicalClock {
            physical: base + Duration::from_secs(1),
            logical: 0,
        };
        assert!(earlier < later_logical);
        assert!(later_logical < later_physical);
    }
}
