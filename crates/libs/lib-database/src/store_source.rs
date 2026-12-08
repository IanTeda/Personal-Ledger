//! [`StoreSource`]: where a `Stored*` bundle takes each store from, so each bundle's field list is
//! written once, in its `from_source`, and [`LedgerPorts`](crate::LedgerPorts) and the Assistant's
//! per-call loads build it alike (#1796).
//!
//! A Client's [`SharedStores`] hands out the stores it already holds and can't fail; a
//! [`PendingWrites`] loads each store from the file through its own adapter as it is asked, so a
//! bundle built over it loads only the stores its fields name, each once.

use std::cell::{OnceCell, RefCell};
use std::convert::Infallible;
use std::rc::Rc;

use crate::adapter::store::{
    SharedAccountsStore, SharedBillsStore, SharedBudgetsStore, SharedCategoriesStore,
    SharedDocumentsStore, SharedInstitutionsStore, SharedInventoryStore, SharedLedgerStore,
    SharedPayeesStore, SharedStores, SharedTagsStore, SharedTransactionsStore, SharedUnitsStore,
};
use crate::{
    AccountsAdapter, BillsAdapter, BudgetsAdapter, CategoriesAdapter, DocumentsAdapter,
    InstitutionsAdapter, InventoryAdapter, LedgerAdapter, PayeesAdapter, PendingWrites,
    TagsAdapter, TransactionsAdapter, UnitsAdapter,
};

/// Writes [`StoreSource`] and everything that answers it from one list, so adding a store is one
/// line here rather than the same line repeated across the trait, its three sources and the tests'
/// `Fallible` (#1817). Each entry names exactly three things: the store's method and field name,
/// its `Shared*Store` and the adapter that loads it from the file. For
/// `units: SharedUnitsStore, UnitsAdapter;` it writes the trait's
/// `fn units(&self) -> Result<SharedUnitsStore, Self::Error>`, [`LoadOnce`]'s `units` field (a
/// `OnceCell` holding the `SharedUnitsStore`, `OnceCell::new()` in `new`) and these bodies:
///
/// ```text
/// impl … for SharedStores    Ok(self.units.clone())
/// impl … for PendingWrites   Ok(Rc::new(RefCell::new(UnitsAdapter::load(self.clone())?)))
/// impl … for LoadOnce<S>     once(&self.units, || self.source.units())
/// impl … for Fallible        Ok(self.0.units.clone())
/// ```
macro_rules! stores {
    ($($name:ident: $store:ty, $adapter:ident;)+) => {
        /// Where a bundle's `from_source` takes each store from: the stores a Client holds, or each
        /// loaded from the Ledger file by its adapter. A bundle asks only for the stores it reads,
        /// so a store it never asks for is never loaded.
        pub(crate) trait StoreSource {
            /// Why a store couldn't be had: [`Infallible`] for stores already held.
            type Error;

            $(fn $name(&self) -> Result<$store, Self::Error>;)+
        }

        /// Each store loaded from the file by its own adapter, as a Client opening the Ledger loads
        /// it, on each ask. Over the Assistant's read-only pool a write that strays in fails in
        /// SQLite.
        impl StoreSource for PendingWrites {
            type Error = crate::Error;

            $(fn $name(&self) -> crate::Result<$store> {
                Ok(Rc::new(RefCell::new($adapter::load(self.clone())?)))
            })+
        }

        /// The stores a Client already holds, shared: a bundle over them never fails.
        impl StoreSource for SharedStores {
            type Error = Infallible;

            $(fn $name(&self) -> Result<$store, Infallible> {
                Ok(self.$name.clone())
            })+
        }

        /// A source that loads each store at most once, however many parts of a bundle ask for it,
        /// and hands every asker the one store: a write's dry run (ADR-0073) runs an Interactor
        /// that writes through one part and reads through another, so the parts must share the
        /// rows, as a Client's [`SharedStores`] share them (#1783).
        pub(crate) struct LoadOnce<S> {
            source: S,
            $($name: OnceCell<$store>,)+
        }

        impl<S: StoreSource> LoadOnce<S> {
            pub(crate) fn new(source: S) -> Self {
                Self {
                    source,
                    $($name: OnceCell::new(),)+
                }
            }
        }

        impl<S: StoreSource> StoreSource for LoadOnce<S> {
            type Error = S::Error;

            $(fn $name(&self) -> Result<$store, S::Error> {
                once(&self.$name, || self.source.$name())
            })+
        }

        /// Stores already held, as a source that can fail: the tests run a bound read tool over
        /// the in-memory Sample Ledger as it runs over the file, where a store may fail to load.
        #[cfg(test)]
        pub(crate) struct Fallible(pub(crate) SharedStores);

        #[cfg(test)]
        impl StoreSource for Fallible {
            type Error = crate::Error;

            $(fn $name(&self) -> crate::Result<$store> {
                Ok(self.0.$name.clone())
            })+
        }
    };
}

stores! {
    tags: SharedTagsStore, TagsAdapter;
    categories: SharedCategoriesStore, CategoriesAdapter;
    payees: SharedPayeesStore, PayeesAdapter;
    accounts: SharedAccountsStore, AccountsAdapter;
    institutions: SharedInstitutionsStore, InstitutionsAdapter;
    units: SharedUnitsStore, UnitsAdapter;
    transactions: SharedTransactionsStore, TransactionsAdapter;
    budgets: SharedBudgetsStore, BudgetsAdapter;
    bills: SharedBillsStore, BillsAdapter;
    ledger: SharedLedgerStore, LedgerAdapter;
    documents: SharedDocumentsStore, DocumentsAdapter;
    inventory: SharedInventoryStore, InventoryAdapter;
}

/// The store `cell` holds, loaded by `load` on the first ask.
fn once<T: Clone, E>(cell: &OnceCell<T>, load: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
    if let Some(store) = cell.get() {
        return Ok(store.clone());
    }
    let store = load()?;
    Ok(cell.get_or_init(|| store).clone())
}
