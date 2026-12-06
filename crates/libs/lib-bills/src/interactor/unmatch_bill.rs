//! Unmatch: undoes Paid, clearing the Match and leaving the Transaction where it is.

use super::Rows;
use crate::protocols::BillsRepository;
use crate::{EntryId, Result, unmatch};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnmatchBill {
    pub entry: EntryId,
}

impl UnmatchBill {
    /// Writes the entry unresolved again.
    ///
    /// # Errors
    /// `EntryNotFound` for an entry that is gone and `NotPaid` for one that isn't Paid.
    pub fn run(self, bills: &mut dyn BillsRepository) -> Result<()> {
        let outcome = self.apply(bills);
        let (plan, due) = (self.entry.plan_id, self.entry.due);
        match &outcome {
            Ok(()) => tracing::info!(bill_plan_id = %plan, %due, "Unmatched a Bill"),
            Err(refusal) => {
                tracing::info!(bill_plan_id = %plan, %due, %refusal, "Refused to unmatch a Bill");
            }
        }
        outcome
    }

    fn apply(self, bills: &mut dyn BillsRepository) -> Result<()> {
        let mut rows = Rows::read(bills);
        unmatch(&mut rows.entries, self.entry)?;
        rows.write_back(bills);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;
    use crate::interactor::test_support::{entry_of, sample, today};
    use crate::{BillStatus, Resolution, entry, status};
    use lib_core::Date;

    #[test]
    fn unmatching_returns_the_entry_to_its_status_and_keeps_the_transaction() {
        let mut ports = sample();
        let streaming = entry_of(&ports, "Streaming Bundle", Date::ymd(2026, 9, 5));
        let Some(Resolution::Paid(split)) =
            entry(&ports.bills.entries, streaming).map(|e| e.resolution.clone())
        else {
            panic!("the sample pays Streaming Bundle this month");
        };
        let splits = ports.reads.splits.clone();

        UnmatchBill { entry: streaming }
            .run(&mut ports.bills)
            .expect("a Paid entry");

        let found = entry(&ports.bills.entries, streaming).expect("still stored");
        assert_eq!(status(found, today()), BillStatus::Overdue);
        assert_eq!(ports.reads.splits, splits);
        assert!(splits.iter().any(|s| s.split == split));
    }

    #[test]
    fn an_entry_that_isnt_paid_is_refused_and_nothing_is_written() {
        let mut ports = sample();
        let telstra = entry_of(&ports, "Telstra Internet", Date::ymd(2026, 9, 22));
        let before = ports.bills.clone();

        assert_eq!(
            UnmatchBill { entry: telstra }.run(&mut ports.bills),
            Err(Error::NotPaid)
        );
        assert_eq!(ports.bills, before);
    }
}
