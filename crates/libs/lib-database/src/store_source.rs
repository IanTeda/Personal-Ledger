//! [`StoreSource`]: where a `Stored*` bundle takes each store from, so each bundle's field list is
//! written once, in its `from_source`, and [`LedgerPorts`](crate::LedgerPorts) and the Assistant's
//! per-call loads build it alike (#1796).
//!
//! A Client's [`SharedStores`] hands out the stores it already holds and can't fail; a
//! [`PendingWrites`] loads each store from the file through its own adapter as it is asked, so a
//! bundle built over it loads only the stores its fields name, each once.

use std::cell::RefCell;
use std::convert::Infallible;
use std::rc::Rc;

use crate::adapter::store::{
    SharedAccountsStore, SharedBillsStore, SharedBudgetsStore, SharedCategoriesStore,
    SharedInstitutionsStore, SharedLedgerStore, SharedPayeesStore, SharedStores, SharedTagsStore,
    SharedTransactionsStore, SharedUnitsStore,
};
use crate::{
    AccountsAdapter, BillsAdapter, BudgetsAdapter, CategoriesAdapter, InstitutionsAdapter,
    LedgerAdapter, PayeesAdapter, PendingWrites, TagsAdapter, TransactionsAdapter, UnitsAdapter,
};

/// Where a bundle's `from_source` takes each store from: the stores a Client holds, or each loaded
/// from the Ledger file by its adapter. A bundle asks only for the stores it reads, so a store it
/// never asks for is never loaded.
pub(crate) trait StoreSource {
    /// Why a store couldn't be had: [`Infallible`] for stores already held.
    type Error;

    fn tags(&self) -> Result<SharedTagsStore, Self::Error>;
    fn categories(&self) -> Result<SharedCategoriesStore, Self::Error>;
    fn payees(&self) -> Result<SharedPayeesStore, Self::Error>;
    fn accounts(&self) -> Result<SharedAccountsStore, Self::Error>;
    fn institutions(&self) -> Result<SharedInstitutionsStore, Self::Error>;
    fn units(&self) -> Result<SharedUnitsStore, Self::Error>;
    fn transactions(&self) -> Result<SharedTransactionsStore, Self::Error>;
    fn budgets(&self) -> Result<SharedBudgetsStore, Self::Error>;
    fn bills(&self) -> Result<SharedBillsStore, Self::Error>;
    fn ledger(&self) -> Result<SharedLedgerStore, Self::Error>;
}

/// Each store loaded from the file by its own adapter, as a Client opening the Ledger loads it, on
/// each ask. Over the Assistant's read-only pool a write that strays in fails in SQLite.
impl StoreSource for PendingWrites {
    type Error = crate::Error;

    fn tags(&self) -> crate::Result<SharedTagsStore> {
        Ok(Rc::new(RefCell::new(TagsAdapter::load(self.clone())?)))
    }

    fn categories(&self) -> crate::Result<SharedCategoriesStore> {
        Ok(Rc::new(RefCell::new(CategoriesAdapter::load(
            self.clone(),
        )?)))
    }

    fn payees(&self) -> crate::Result<SharedPayeesStore> {
        Ok(Rc::new(RefCell::new(PayeesAdapter::load(self.clone())?)))
    }

    fn accounts(&self) -> crate::Result<SharedAccountsStore> {
        Ok(Rc::new(RefCell::new(AccountsAdapter::load(self.clone())?)))
    }

    fn institutions(&self) -> crate::Result<SharedInstitutionsStore> {
        Ok(Rc::new(RefCell::new(InstitutionsAdapter::load(
            self.clone(),
        )?)))
    }

    fn units(&self) -> crate::Result<SharedUnitsStore> {
        Ok(Rc::new(RefCell::new(UnitsAdapter::load(self.clone())?)))
    }

    fn transactions(&self) -> crate::Result<SharedTransactionsStore> {
        Ok(Rc::new(RefCell::new(TransactionsAdapter::load(
            self.clone(),
        )?)))
    }

    fn budgets(&self) -> crate::Result<SharedBudgetsStore> {
        Ok(Rc::new(RefCell::new(BudgetsAdapter::load(self.clone())?)))
    }

    fn bills(&self) -> crate::Result<SharedBillsStore> {
        Ok(Rc::new(RefCell::new(BillsAdapter::load(self.clone())?)))
    }

    fn ledger(&self) -> crate::Result<SharedLedgerStore> {
        Ok(Rc::new(RefCell::new(LedgerAdapter::load(self.clone())?)))
    }
}

/// The stores a Client already holds, shared: a bundle over them never fails.
impl StoreSource for SharedStores {
    type Error = Infallible;

    fn tags(&self) -> Result<SharedTagsStore, Infallible> {
        Ok(self.tags.clone())
    }

    fn categories(&self) -> Result<SharedCategoriesStore, Infallible> {
        Ok(self.categories.clone())
    }

    fn payees(&self) -> Result<SharedPayeesStore, Infallible> {
        Ok(self.payees.clone())
    }

    fn accounts(&self) -> Result<SharedAccountsStore, Infallible> {
        Ok(self.accounts.clone())
    }

    fn institutions(&self) -> Result<SharedInstitutionsStore, Infallible> {
        Ok(self.institutions.clone())
    }

    fn units(&self) -> Result<SharedUnitsStore, Infallible> {
        Ok(self.units.clone())
    }

    fn transactions(&self) -> Result<SharedTransactionsStore, Infallible> {
        Ok(self.transactions.clone())
    }

    fn budgets(&self) -> Result<SharedBudgetsStore, Infallible> {
        Ok(self.budgets.clone())
    }

    fn bills(&self) -> Result<SharedBillsStore, Infallible> {
        Ok(self.bills.clone())
    }

    fn ledger(&self) -> Result<SharedLedgerStore, Infallible> {
        Ok(self.ledger.clone())
    }
}
