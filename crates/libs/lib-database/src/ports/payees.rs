//! `lib-payees`' ports answered over the stores: the Payees from the Payees store, and what names a
//! Payee and the Categories it may default to from the Transactions, Bills and Categories stores
//! through [`StoredPayeeReads`] (#992, #1084), the Payees themselves through
//! [`StoredPayeeRepository`] (#1776).

use lib_core::PayeeId;
use lib_payees::{Payee, PayeeCategories, PayeeRepository, PayeeUsage, PayeesPorts, PortsMut};

use crate::adapter::store::{SharedPayeesStore, StoredPayeeReads};

/// The shared Payees store's Payees, borrowed for each call: the store's guard can't be lent out of
/// its `RefCell`. Built from the Payees store alone, so an Assistant's read loads no other (#1776).
pub(crate) struct StoredPayeeRepository(SharedPayeesStore);

impl StoredPayeeRepository {
    pub(crate) fn new(payees: SharedPayeesStore) -> Self {
        Self(payees)
    }

    /// The Payees over `source`'s The Payees store alone, which is all an Assistant's read of them loads.
    pub(crate) fn from_source<S: crate::StoreSource + ?Sized>(
        source: &S,
    ) -> Result<Self, S::Error> {
        Ok(Self::new(source.payees()?))
    }
}

impl PayeeRepository for StoredPayeeRepository {
    fn payees(&self) -> Vec<Payee> {
        self.0.borrow().payees().payees()
    }

    fn upsert_payee(&mut self, payee: Payee) {
        self.0.borrow_mut().payees_mut().upsert_payee(payee);
    }

    fn delete_payee(&mut self, id: PayeeId) {
        self.0.borrow_mut().payees_mut().delete_payee(id);
    }
}

/// [`lib_payees::PayeesPorts`] over the shared Payees store, and the reads over the Transactions,
/// Bills and Categories stores. A write reaches the store's recorder, so the commit names the
/// Payees in what the input wrote.
pub(crate) struct StoredPayeesPorts {
    payees: StoredPayeeRepository,
    reads: StoredPayeeReads,
}

impl StoredPayeesPorts {
    pub fn new(payees: SharedPayeesStore, reads: StoredPayeeReads) -> Self {
        Self {
            payees: StoredPayeeRepository::new(payees),
            reads,
        }
    }

    /// The Payees page's ports over `source`'s stores: the Payees with the Transactions, Bills and
    /// Categories that name one, and no other store, which is all an Assistant's dry run of a
    /// Payees write loads (#1783).
    pub(crate) fn from_source<S: crate::StoreSource + ?Sized>(
        source: &S,
    ) -> Result<Self, S::Error> {
        Ok(Self::new(
            source.payees()?,
            StoredPayeeReads {
                transactions: source.transactions()?,
                bills: source.bills()?,
                categories: source.categories()?,
            },
        ))
    }
}

impl PayeesPorts for StoredPayeesPorts {
    fn payees(&self) -> &dyn PayeeRepository {
        &self.payees
    }

    fn usage(&self) -> &dyn PayeeUsage {
        &self.reads
    }

    fn categories(&self) -> &dyn PayeeCategories {
        &self.reads
    }

    fn split_mut(&mut self) -> PortsMut<'_> {
        PortsMut {
            payees: &mut self.payees,
            usage: &self.reads,
        }
    }
}

#[cfg(test)]
mod tests {

    use crate::ports::test_support::{fakes, file};
    use crate::{Domain, LedgerPorts};

    #[test]
    fn a_payees_write_reports_the_payees_written_on_either() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        for ledger in [fakes(), file(dir.path())] {
            let LedgerPorts { payees, commit, .. } = ledger;
            let mut payee = payees
                .borrow()
                .payees()
                .payees()
                .into_iter()
                .next()
                .expect("a sample Payee");
            payee.name.push_str(" renamed");

            payees.borrow_mut().split_mut().payees.upsert_payee(payee);

            assert_eq!(commit.commit().wrote, [Domain::Payees]);
        }
    }

    /// On a Ledger file, a Split upserted through the ports earlier in the same input names the
    /// Payee before it is committed: the count is over the rows the stores hold, not the file's
    /// (#1123). So the delete is refused with the Split counted.
    #[test]
    fn payee_usage_counts_a_split_upserted_in_the_same_input_before_its_commit() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let LedgerPorts { stores, payees, .. } = file(dir.path());
        let payee = lib_core::PayeeId::seed(3);
        let before = payees.borrow().usage().payee_usage(payee);

        let mut booked = stores
            .transactions
            .borrow()
            .all_transactions()
            .into_iter()
            .next()
            .expect("a sample Transaction");
        booked.id = lib_core::TransactionId::new();
        booked.splits.truncate(1);
        booked.splits[0].payee_id = Some(payee);
        stores.transactions.borrow_mut().upsert_transaction(booked);

        let counted = payees.borrow().usage().payee_usage(payee);
        assert_eq!(
            counted.splits,
            before.splits + 1,
            "counted while still pending"
        );
        assert_eq!(counted.bill_plans, before.bill_plans);
        assert_eq!(
            lib_payees::interactor::DeletePayee(payee).run(payees.borrow_mut().split_mut()),
            Err(lib_payees::Error::InUse(counted))
        );
    }
}
