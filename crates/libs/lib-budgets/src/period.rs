//! `lib_core::Period` on the date seam. `Period` is shared with Bills, Transactions and the
//! Ledger preferences, which haven't moved off `chrono` yet (#1669), so Budgets reaches it
//! through these helpers and converts at this one door; they go when `Period` moves.

use lib_core::{Date, Period};

/// The calendar month holding `date`.
pub(crate) fn period_of(date: Date) -> Period {
    Period::of(date.into())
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
        self.first_day().into()
    }

    fn last(self) -> Date {
        self.last_day().into()
    }
}
