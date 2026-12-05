//! `lib_core::Period` as Budgets reads it: the month holding a day and a month's first and last
//! days, as seam [`Date`]s.

use lib_core::{Date, Period};

/// The calendar month holding `date`.
pub(crate) fn period_of(date: Date) -> Period {
    Period::of(date)
}

/// A [`Period`]'s days as seam [`Date`]s.
pub(crate) trait PeriodDates {
    /// The first day of the month.
    fn first(self) -> Date;
    /// The last day of the month.
    fn last(self) -> Date;
}

impl PeriodDates for Period {
    fn first(self) -> Date {
        self.first_day()
    }

    fn last(self) -> Date {
        self.last_day()
    }
}
