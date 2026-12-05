//! A generated instant for `RowID::mock`, over 2000-01-01..=2040-12-31, so generated data stays
//! deterministic from a seed without `fake`'s date features.

use fake::Rng;

use super::{Date, Timestamp};

const FIRST_DAY: Date = Date::ymd(2000, 1, 1);
const LAST_DAY: Date = Date::ymd(2040, 12, 31);

/// An instant in 2000-01-01..=2040-12-31, UTC, in whole milliseconds so it reads back from the
/// stored text unchanged.
pub(crate) fn random_timestamp<R: Rng + ?Sized>(rng: &mut R) -> Timestamp {
    let first = Timestamp::at(FIRST_DAY, super::TimeOfDay::MIDNIGHT).unix_millis();
    let after_last = Timestamp::at(LAST_DAY.succ(), super::TimeOfDay::MIDNIGHT).unix_millis();
    Timestamp(
        jiff::Timestamp::UNIX_EPOCH
            + jiff::SignedDuration::from_millis(rng.random_range(first..after_last)),
    )
}

#[cfg(test)]
mod tests {
    use fake::rand::SeedableRng;
    use fake::rand::rngs::StdRng;

    use super::*;

    #[test]
    fn timestamps_stay_in_range_and_repeat_from_a_seed() {
        let mut first = StdRng::seed_from_u64(7);
        let mut second = StdRng::seed_from_u64(7);
        let instants: Vec<Timestamp> = (0..500).map(|_| random_timestamp(&mut first)).collect();
        let again: Vec<Timestamp> = (0..500).map(|_| random_timestamp(&mut second)).collect();
        assert_eq!(instants, again);
        assert!(
            instants
                .iter()
                .all(|at| (FIRST_DAY..=LAST_DAY).contains(&at.date_utc()))
        );
        assert!(instants.windows(2).any(|pair| pair[0] != pair[1]));
    }
}
