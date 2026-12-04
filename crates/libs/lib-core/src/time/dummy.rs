//! Generated days and instants for tests: `fake::Dummy` for [`Date`] and [`Timestamp`] behind the
//! `fake` feature, over 2000-01-01..=2040-12-31, so generated data stays deterministic from a seed
//! without `fake`'s `chrono` feature. [`random_timestamp`] is always built, for `RowID::mock`.

use fake::Rng;

use super::{Date, Timestamp};

const FIRST_DAY: Date = Date::ymd(2000, 1, 1);
const LAST_DAY: Date = Date::ymd(2040, 12, 31);

/// A day in 2000-01-01..=2040-12-31.
pub(super) fn random_date<R: Rng + ?Sized>(rng: &mut R) -> Date {
    FIRST_DAY.add_days(rng.random_range(0..=FIRST_DAY.days_until(LAST_DAY)))
}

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

#[cfg(feature = "fake")]
impl fake::Dummy<fake::Faker> for Date {
    fn dummy_with_rng<R: Rng + ?Sized>(_: &fake::Faker, rng: &mut R) -> Self {
        random_date(rng)
    }
}

#[cfg(feature = "fake")]
impl fake::Dummy<fake::Faker> for Timestamp {
    fn dummy_with_rng<R: Rng + ?Sized>(_: &fake::Faker, rng: &mut R) -> Self {
        random_timestamp(rng)
    }
}

#[cfg(all(test, feature = "fake"))]
mod tests {
    use fake::rand::SeedableRng;
    use fake::rand::rngs::StdRng;
    use fake::{Fake, Faker};

    use super::*;

    #[test]
    fn dates_stay_in_range_and_repeat_from_a_seed() {
        let mut first = StdRng::seed_from_u64(42);
        let mut second = StdRng::seed_from_u64(42);
        let days: Vec<Date> = (0..500).map(|_| Faker.fake_with_rng(&mut first)).collect();
        let again: Vec<Date> = (0..500).map(|_| Faker.fake_with_rng(&mut second)).collect();
        assert_eq!(days, again);
        assert!(days.iter().all(|day| (FIRST_DAY..=LAST_DAY).contains(day)));
        assert!(days.windows(2).any(|pair| pair[0] != pair[1]));
    }

    #[test]
    fn timestamps_stay_in_range_and_repeat_from_a_seed() {
        let mut first = StdRng::seed_from_u64(7);
        let mut second = StdRng::seed_from_u64(7);
        let instants: Vec<Timestamp> = (0..500).map(|_| Faker.fake_with_rng(&mut first)).collect();
        let again: Vec<Timestamp> = (0..500).map(|_| Faker.fake_with_rng(&mut second)).collect();
        assert_eq!(instants, again);
        assert!(
            instants
                .iter()
                .all(|at| (FIRST_DAY..=LAST_DAY).contains(&at.date_utc()))
        );
        assert!(instants.windows(2).any(|pair| pair[0] != pair[1]));
    }
}
