//! Unskip: undoes Skipped, returning the entry to the status its due date gives it.

use super::Rows;
use crate::protocols::BillsRepository;
use crate::{EntryId, Result, unskip};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnskipBill {
    pub entry: EntryId,
}

impl UnskipBill {
    /// Writes the entry unresolved again.
    ///
    /// # Errors
    /// `EntryNotFound` for an entry that is gone and `NotSkipped` for one that isn't Skipped.
    pub fn run(self, bills: &mut dyn BillsRepository) -> Result<()> {
        let outcome = self.apply(bills);
        let (plan, due) = (self.entry.plan_id, self.entry.due);
        match &outcome {
            Ok(()) => tracing::info!(bill_plan_id = %plan, %due, "Unskipped a Bill"),
            Err(refusal) => {
                tracing::info!(bill_plan_id = %plan, %due, %refusal, "Refused to unskip a Bill");
            }
        }
        outcome
    }

    fn apply(self, bills: &mut dyn BillsRepository) -> Result<()> {
        let mut rows = Rows::read(bills);
        unskip(&mut rows.entries, self.entry)?;
        rows.write_back(bills);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;
    use crate::interactor::SkipBill;
    use crate::interactor::test_support::{entry_of, sample, today};
    use crate::{BillStatus, entry, status};
    use lib_core::Date;

    #[test]
    fn unskipping_returns_the_entry_to_its_status() {
        let mut ports = sample();
        let origin = entry_of(&ports, "Origin Energy", Date::ymd(2026, 9, 24));
        SkipBill { entry: origin }
            .run(&mut ports.bills)
            .expect("an open entry");

        UnskipBill { entry: origin }
            .run(&mut ports.bills)
            .expect("a Skipped entry");

        let found = entry(&ports.bills.entries, origin).expect("still stored");
        assert_eq!(status(found, today()), BillStatus::Due);
    }

    #[test]
    fn an_entry_that_isnt_skipped_is_refused_and_nothing_is_written() {
        let mut ports = sample();
        let origin = entry_of(&ports, "Origin Energy", Date::ymd(2026, 9, 24));
        let before = ports.bills.clone();

        assert_eq!(
            UnskipBill { entry: origin }.run(&mut ports.bills),
            Err(Error::NotSkipped)
        );
        assert_eq!(ports.bills, before);
    }
}
