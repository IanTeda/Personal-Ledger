//! `lib-accounts`' ports answered over the stores: the Accounts from the Accounts store through
//! [`StoredAccountRepository`], the Units and Institutions an Account may name from their stores
//! through [`StoredAccountRefs`], and what names an Account from the Transactions and Budgets
//! stores through [`StoredAccountReads`] (#993, #1052, #1053, #1084, #1776).

use lib_account_deletion::DeletionReads;
use lib_accounts::{
    Account, AccountInstitutions, AccountRepository, AccountUnits, AccountUsage, AccountUse,
    AccountsPorts,
};
use lib_core::{AccountId, UnitId};

use crate::adapter::store::{SharedAccountsStore, StoredAccountReads, StoredAccountRefs};

/// The shared Accounts store's Accounts, borrowed for each call: the store's guard can't be lent
/// out of its `RefCell`. Built from the Accounts store alone, so an Assistant's read loads no other
/// (#1776).
pub(crate) struct StoredAccountRepository(SharedAccountsStore);

impl StoredAccountRepository {
    pub(crate) fn new(accounts: SharedAccountsStore) -> Self {
        Self(accounts)
    }

    /// The Accounts over `source`'s The Accounts store alone, which is all an Assistant's read of them loads.
    pub(crate) fn from_source<S: crate::StoreSource + ?Sized>(
        source: &S,
    ) -> Result<Self, S::Error> {
        Ok(Self::new(source.accounts()?))
    }
}

impl AccountRepository for StoredAccountRepository {
    fn accounts(&self) -> Vec<Account> {
        self.0.borrow().accounts().accounts()
    }

    fn account_count(&self) -> usize {
        self.0.borrow().accounts().account_count()
    }

    fn upsert_account(&mut self, account: Account) {
        self.0.borrow_mut().accounts_mut().upsert_account(account);
    }

    fn delete_account(&mut self, id: AccountId) {
        self.0.borrow_mut().accounts_mut().delete_account(id);
    }
}

/// [`lib_accounts::AccountsPorts`] over the shared Accounts store, the Units and Institutions an
/// Account names, and the reads over the stores of the domains naming an Account. A write reaches
/// the store's recorder, so the commit names the Accounts in what the input wrote.
///
/// It is also `lib-account-deletion`'s `DeletionReads`: the Delete account Dialog quotes the same
/// counts and the Unit's code.
pub(crate) struct StoredAccountsPorts {
    accounts: StoredAccountRepository,
    refs: StoredAccountRefs,
    reads: StoredAccountReads,
}

impl StoredAccountsPorts {
    pub fn new(
        accounts: SharedAccountsStore,
        refs: StoredAccountRefs,
        reads: StoredAccountReads,
    ) -> Self {
        Self {
            accounts: StoredAccountRepository::new(accounts),
            refs,
            reads,
        }
    }
}

impl AccountsPorts for StoredAccountsPorts {
    fn accounts(&self) -> &dyn AccountRepository {
        &self.accounts
    }

    fn accounts_mut(&mut self) -> &mut dyn AccountRepository {
        &mut self.accounts
    }

    fn usage(&self) -> &dyn AccountUsage {
        &self.reads
    }

    fn institutions(&self) -> &dyn AccountInstitutions {
        &self.refs
    }

    fn units(&self) -> &dyn AccountUnits {
        &self.refs
    }
}

impl AccountUsage for StoredAccountsPorts {
    fn account_usage(&self, id: AccountId) -> AccountUse {
        self.reads.account_usage(id)
    }
}

impl DeletionReads for StoredAccountsPorts {
    fn unit_code(&self, unit: UnitId) -> Option<String> {
        self.refs.unit_code(unit)
    }
}

#[cfg(test)]
mod tests {
    use lib_account_deletion::interactor::DeleteAccount;

    use crate::ports::test_support::{fakes, file};
    use crate::{Domain, LedgerPorts};

    #[test]
    fn an_accounts_write_reports_the_accounts_written_on_either() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        for ledger in [fakes(), file(dir.path())] {
            let LedgerPorts {
                accounts, commit, ..
            } = ledger;
            let mut account = accounts
                .borrow()
                .accounts()
                .accounts()
                .into_iter()
                .next()
                .expect("a sample Account");
            account.name.push_str(" renamed");

            accounts.borrow_mut().accounts_mut().upsert_account(account);

            assert_eq!(commit.commit().wrote, [Domain::Accounts]);
        }
    }

    #[test]
    fn an_account_delete_reports_the_accounts_and_its_transactions_on_either() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        for ledger in [fakes(), file(dir.path())] {
            let LedgerPorts {
                accounts,
                account_deletion,
                commit,
                ..
            } = ledger;
            let wallet = accounts
                .borrow()
                .accounts()
                .accounts()
                .into_iter()
                .find(|account| account.name == "Wallet")
                .expect("a sample Account")
                .id;

            DeleteAccount { id: wallet }
                .run(&mut *account_deletion.borrow_mut())
                .expect("nothing pays from the Wallet");

            let wrote = commit.commit().wrote;
            assert!(wrote.contains(&Domain::Accounts), "{wrote:?}");
            assert!(wrote.contains(&Domain::Transactions), "{wrote:?}");
            assert!(accounts.borrow().accounts().account(wallet).is_none());
        }
    }

    #[test]
    fn the_account_deletion_bundle_quotes_and_deletes_over_the_same_stores_on_either() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        for ledger in [fakes(), file(dir.path())] {
            let lib_account_deletion::DeletionPorts { deletion, reads } = ledger.account_deletion();
            let accounts = ledger.accounts();
            let wallet = accounts
                .borrow()
                .accounts()
                .accounts()
                .into_iter()
                .find(|account| account.name == "Wallet")
                .expect("a sample Account");
            assert!(
                reads.unit_code(wallet.unit).is_some(),
                "the Wallet's Unit is quoted"
            );

            DeleteAccount { id: wallet.id }
                .run(&mut *deletion.borrow_mut())
                .expect("nothing pays from the Wallet");

            let wrote = ledger.commit().commit().wrote;
            assert!(wrote.contains(&Domain::Accounts), "{wrote:?}");
            assert!(accounts.borrow().accounts().account(wallet.id).is_none());
        }
    }
}
