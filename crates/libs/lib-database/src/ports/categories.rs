//! `lib-categories`' ports answered over the stores: the Categories from the Categories store, what
//! names a Category and the handover of a leaf's rows from [`StoredCategoryRows`], and the Monthly
//! budget in the Personal spending Budget from the Budgets store (#858, #859, #1083).
//!
//! The Monthly budget and the type-change blockers are read as of the `today` each call is given,
//! so a Client left running past a month turn writes into the new month, never a closed one (#783).
//! The ports hold no day of their own: the Presenter or Interactor calling them supplies it.

use lib_budgets::{Budgets, Error, PERSONAL_SPENDING_ID};
use lib_categories::{
    Category, CategoryBudget, CategoryHandover, CategoryRepository, CategoryUsage, CategoryUse,
    Holdings, MonthlyBudget, ParentStop, TypeChangeBlockers,
};
use lib_core::{CategoryId, Date, Money};

use crate::StoredCategoryRows;
use crate::adapter::categories::category_refs;
use crate::adapter::store::{SharedBudgetsStore, SharedCategoriesStore, StoredBudgetReads};

/// The shared Categories store's Categories, borrowed for each call: the store's guard can't be
/// lent out of its `RefCell`. Built from the Categories store alone, so an Assistant's read loads
/// no other (#1776).
#[derive(Clone)]
pub(crate) struct StoredCategoryRepository(SharedCategoriesStore);

impl StoredCategoryRepository {
    pub(crate) fn new(categories: SharedCategoriesStore) -> Self {
        Self(categories)
    }

    /// The Categories over `source`'s The Categories store alone, which is all an Assistant's read of them loads.
    pub(crate) fn from_source<S: crate::StoreSource + ?Sized>(
        source: &S,
    ) -> Result<Self, S::Error> {
        Ok(Self::new(source.categories()?))
    }
}

impl CategoryRepository for StoredCategoryRepository {
    fn categories(&self) -> Vec<Category> {
        self.0.borrow().categories().categories()
    }

    fn upsert_category(&mut self, category: Category) {
        self.0
            .borrow_mut()
            .categories_mut()
            .upsert_category(category);
    }
}

/// [`lib_categories`]' repository, usage, budget and handover ports over the shared Categories and
/// Budgets stores and the rows naming a Category, each borrowed for one call. A write reaches the
/// store's recorder, so the commit names every domain it touched: a handover names the
/// Transactions, Bills and Payees too.
///
/// It is `Clone` so a Client can hold the repository the page shares and the save ports a Dialog
/// writes through as two values over the same stores, whose borrows never meet.
#[derive(Clone)]
pub(crate) struct StoredCategoriesPorts {
    categories: StoredCategoryRepository,
    budgets: SharedBudgetsStore,
    tree: StoredBudgetReads,
    rows: StoredCategoryRows,
}

impl StoredCategoriesPorts {
    pub fn new(
        categories: SharedCategoriesStore,
        budgets: SharedBudgetsStore,
        tree: StoredBudgetReads,
        rows: StoredCategoryRows,
    ) -> Self {
        Self {
            categories: StoredCategoryRepository::new(categories),
            budgets,
            tree,
            rows,
        }
    }

    /// The Categories' save ports over `source`'s stores: the Categories with the Budgets, the
    /// tree the Budgets rules read and the rows that name a Category. Over a source that loads on each
    /// ask, wrap it in [`LoadOnce`](crate::LoadOnce) so the parts share each store (#1783).
    pub(crate) fn from_source<S: crate::StoreSource + ?Sized>(
        source: &S,
    ) -> Result<Self, S::Error> {
        Ok(Self::new(
            source.categories()?,
            source.budgets()?,
            StoredBudgetReads::from_source(source)?,
            StoredCategoryRows {
                transactions: source.transactions()?,
                bills: source.bills()?,
                payees: source.payees()?,
            },
        ))
    }

    /// The Budgets as the Budgets store holds them.
    fn stored_budgets(&self) -> Budgets {
        Budgets::from_stored(self.budgets.borrow().budgets().budgets())
    }

    /// The Categories store's tree as the Budgets rules read it.
    fn tree(&self) -> StoredBudgetReads {
        self.tree.clone()
    }
}

impl CategoryRepository for StoredCategoriesPorts {
    fn categories(&self) -> Vec<Category> {
        self.categories.categories()
    }

    fn upsert_category(&mut self, category: Category) {
        self.categories.upsert_category(category);
    }
}

impl CategoryUsage for StoredCategoriesPorts {
    /// The Splits counted by the Transactions store (#926), and the Budgets holding a Category
    /// Limit for it by the Budgets store (#952).
    fn category_usage(&self, id: CategoryId) -> CategoryUse {
        CategoryUse {
            splits: self.rows.splits(id),
            budgets: self.budgets.borrow().category_budgets(id),
        }
    }

    /// The active Budgets using the subtree this month or later, and every Bill Plan naming it.
    fn type_change_blockers(&self, subtree: &[CategoryId], today: Date) -> TypeChangeBlockers {
        TypeChangeBlockers {
            budgets: self.stored_budgets().using(subtree, today),
            bill_plans: self.rows.bill_plans_naming(subtree),
        }
    }
}

/// What a refused Budget write means to the Categories Dialogs.
fn budget_refusal(error: Error) -> lib_categories::Error {
    match error {
        Error::NotAnExpenseLeaf => lib_categories::Error::NotAnExpenseLeaf,
        Error::Archived | Error::ClosedMonth => lib_categories::Error::BudgetReadOnly,
        Error::NotFound | Error::NegativeAmount => lib_categories::Error::BudgetUnavailable,
        error @ (Error::NameRequired
        | Error::NameTaken
        | Error::DefaultCannotBeArchived
        | Error::AccountNotFound
        | Error::AccountNotInUnit
        | Error::NotBudgeted
        | Error::InvalidAmount) => {
            debug_assert!(false, "a monthly limit write refused with {error:?}");
            tracing::error!(error = ?error, "a monthly limit write was refused with an error it never returns");
            lib_categories::Error::BudgetUnavailable
        }
    }
}

impl CategoryBudget for StoredCategoriesPorts {
    fn monthly_budget(
        &self,
        categories: &[Category],
        category: Option<CategoryId>,
        today: Date,
    ) -> MonthlyBudget {
        let budgets = self.stored_budgets();
        MonthlyBudget {
            amount: category.and_then(|id| {
                budgets.monthly_limit(PERSONAL_SPENDING_ID, &category_refs(categories), id, today)
            }),
            archived: budgets
                .get(PERSONAL_SPENDING_ID)
                .filter(|budget| budget.is_archived())
                .map(|budget| budget.name.clone()),
        }
    }

    /// Runs the save on a copy of the Budgets, so the check is the Budgets' own rules.
    fn check_monthly_budget(
        &self,
        categories: &[Category],
        category: CategoryId,
        amount: Option<&Money>,
        today: Date,
    ) -> lib_categories::Result<()> {
        let mut budgets = self.stored_budgets();
        budgets
            .set_monthly_limit(
                PERSONAL_SPENDING_ID,
                &category_refs(categories),
                category,
                amount.cloned(),
                today,
            )
            .map(|_| ())
            .map_err(budget_refusal)
    }

    /// Saves the amount to the Budgets store on the Categories store's tree, which holds the
    /// Category just written, as `lib-budgets`' `SetMonthlyLimit` Interactor writes it.
    fn set_monthly_budget(
        &mut self,
        category: CategoryId,
        amount: Option<Money>,
        today: Date,
    ) -> lib_categories::Result<()> {
        let tree = self.tree();
        let mut budgets = self.budgets.borrow_mut();
        lib_budgets::SetMonthlyLimit {
            id: PERSONAL_SPENDING_ID,
            category_id: category,
            amount,
            today,
        }
        .run(&tree, budgets.budgets_mut())
        .map(|_| ())
        .map_err(budget_refusal)
    }

    fn parent_stop(&self, category: CategoryId, today: Date) -> Option<ParentStop> {
        let budgets = self.stored_budgets().budgeting(category, today);
        (budgets > 0).then_some(ParentStop {
            budgets,
            month: today.month(),
        })
    }

    /// Stops the parent in every active Budget in the Budgets store, in the input's one commit, as
    /// `lib-budgets`' `StopNewParent` Interactor writes it.
    fn stop_new_parent(&mut self, parent: CategoryId, today: Date) {
        lib_budgets::StopNewParent {
            category_id: parent,
            today,
        }
        .run(self.budgets.borrow_mut().budgets_mut());
    }
}

impl CategoryHandover for StoredCategoriesPorts {
    fn holdings(&self, category: CategoryId) -> Holdings {
        self.rows.holdings(category)
    }

    /// Re-points the rows in the Transactions, Bills and Payees stores, in the input's one commit.
    fn hand_over(&mut self, from: CategoryId, to: CategoryId) {
        self.rows.clone().hand_over(from, to);
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::rc::Rc;

    use lib_categories::CategorySavePorts;
    use lib_categories::Holdings;
    use lib_categories::contract::{self, SaveFactory, SavePorts};

    use super::*;
    use crate::commit::Commit;
    use crate::ports::test_support::{fakes, file};
    use crate::{Domain, LedgerPorts, Stores, Writer, open_storage, seed};

    /// The Sample Ledger as a file, opened as a Client opens it, with the ports a save writes
    /// through; the `stored_*` reads open the file afresh once the writer has settled.
    struct FileFactory {
        path: PathBuf,
        writer: Option<Writer>,
        commit: Option<Rc<dyn Commit>>,
        transactions: Option<crate::SharedTransactionsStore>,
    }

    struct FileSavePorts {
        repository: StoredCategoriesPorts,
        save: StoredCategoriesPorts,
    }

    impl SavePorts for FileSavePorts {
        fn parts(&mut self) -> (&mut dyn CategoryRepository, &mut dyn CategorySavePorts) {
            (&mut self.repository, &mut self.save)
        }
    }

    impl FileFactory {
        fn new(dir: &std::path::Path) -> Self {
            let path = dir.join("ledger.pldb");
            seed::sample_ledger(&path, today()).expect("the Sample Ledger is created");
            Self {
                path,
                writer: None,
                commit: None,
                transactions: None,
            }
        }

        /// The committed file's ports, read afresh.
        fn fresh(&self) -> StoredCategoriesPorts {
            self.writer
                .as_ref()
                .expect("create ran first")
                .flush()
                .expect("the writer is running");
            let storage = open_storage(&self.path).expect("the Ledger reopens");
            LedgerPorts::new(Stores::from(storage), crate::ports::test_support::secret())
                .0
                .category_save
        }
    }

    impl SaveFactory for FileFactory {
        type Ports = FileSavePorts;

        fn today(&self) -> Date {
            today()
        }

        fn create(&mut self) -> FileSavePorts {
            let storage = open_storage(&self.path).expect("the Ledger opens");
            self.writer = Some(storage.writer.clone());
            let (ledger, _) =
                LedgerPorts::new(Stores::from(storage), crate::ports::test_support::secret());
            self.commit = Some(ledger.commit());
            self.transactions = Some(ledger.stores.transactions.clone());
            FileSavePorts {
                repository: ledger.category_save.clone(),
                save: ledger.category_save,
            }
        }

        fn commit(&mut self, _ports: &mut FileSavePorts) {
            self.commit.as_ref().expect("create ran first").commit();
        }

        fn stored_categories(&mut self) -> Vec<Category> {
            self.fresh().categories()
        }

        fn stored_amount(&mut self, category: CategoryId) -> Option<Money> {
            let fresh = self.fresh();
            fresh
                .monthly_budget(&fresh.categories(), Some(category), today())
                .amount
        }

        fn stored_holdings(&mut self, category: CategoryId) -> Holdings {
            self.fresh().holdings(category)
        }

        fn file_split(&mut self, _ports: &mut FileSavePorts, category: CategoryId) {
            let transactions = self.transactions.as_ref().expect("create ran first");
            let mut filed = transactions
                .borrow()
                .all_transactions()
                .into_iter()
                .next()
                .expect("a sample Transaction");
            filed.id = lib_core::TransactionId::new();
            filed.splits.truncate(1);
            filed.splits[0].category_id = category;
            transactions.borrow_mut().upsert_transaction(filed);
        }
    }

    fn on_a_file(check: impl FnOnce(&mut FileFactory)) {
        let dir = tempfile::tempdir().expect("a temporary directory");
        check(&mut FileFactory::new(dir.path()));
    }

    #[test]
    fn sqlite_a_refused_monthly_budget_writes_nothing() {
        on_a_file(contract::a_refused_monthly_budget_writes_nothing);
    }

    #[test]
    fn sqlite_a_set_budget_lands_this_month() {
        on_a_file(contract::a_set_budget_lands_this_month_and_a_passing_check_means_the_set_passes);
    }

    #[test]
    fn sqlite_a_first_child_takes_the_leafs_rows() {
        on_a_file(contract::a_first_child_takes_the_leafs_rows);
    }

    #[test]
    fn sqlite_a_new_parents_budget_is_stopped() {
        on_a_file(contract::a_new_parents_budget_is_stopped_in_every_active_budget);
    }

    #[test]
    fn sqlite_usage_counts_the_splits_and_budgets_naming_a_category() {
        on_a_file(contract::usage_counts_the_splits_and_budgets_naming_a_category);
    }

    #[test]
    fn sqlite_the_save_writes_wait_for_the_one_commit() {
        on_a_file(contract::the_writes_wait_for_the_one_commit);
    }

    #[test]
    fn the_category_deletion_bundle_quotes_and_deletes_over_the_same_stores_on_either() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        for ledger in [fakes(), file(dir.path())] {
            let lib_category_deletion::CategoryDeletionPorts { deletion, reads } =
                ledger.category_deletion();
            let all = ledger.categories.borrow().categories();
            let leaf = all
                .iter()
                .find(|c| {
                    all.iter().all(|other| other.parent != Some(c.id))
                        && reads.category_in_use(c.id).is_some_and(|u| u.splits == 0)
                })
                .expect("a leaf Category with no Splits")
                .id;

            lib_category_deletion::interactor::DeleteCategory { id: leaf }
                .run(&mut *deletion.borrow_mut())
                .expect("an unused leaf deletes");

            let wrote = ledger.commit().commit().wrote;
            assert!(wrote.contains(&Domain::Categories), "{wrote:?}");
            assert!(reads.category_in_use(leaf).is_none());
        }
    }

    #[test]
    fn the_budget_months_list_the_records_on_either() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        for ledger in [fakes(), file(dir.path())] {
            let save = ledger.category_save();
            contract::budget_months_list_the_records_oldest_first(
                &*ledger.category_budget_months(),
                &mut *save.borrow_mut(),
                lib_core::Period::of(today()),
                today(),
            );

            assert_eq!(ledger.commit().commit().wrote, [Domain::Budgets]);
        }
    }

    #[test]
    fn each_category_save_is_a_new_value_over_the_same_stores() {
        let ledger = fakes();
        let (first, second) = (ledger.category_save(), ledger.category_save());
        assert!(!Rc::ptr_eq(&first, &second), "a new value each call");
        let repository = ledger.categories();
        let categories = repository.borrow();
        let amount: Money = "612".parse().expect("an amount");

        first
            .borrow_mut()
            .set_monthly_budget(groceries(), Some(amount.clone()), today())
            .expect("a leaf Expense");

        assert_eq!(
            second
                .borrow()
                .monthly_budget(&categories.categories(), Some(groceries()), today())
                .amount,
            Some(amount),
            "written while the repository is borrowed, and read through the other value"
        );
    }

    fn today() -> Date {
        Date::ymd(2026, 9, 19)
    }

    fn groceries() -> CategoryId {
        let categories = lib_categories::sample_categories();
        lib_categories::find_by_name(&categories, "Groceries").expect("seeded")
    }

    #[test]
    fn a_category_write_reports_the_categories_written_on_either() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        for ledger in [fakes(), file(dir.path())] {
            let LedgerPorts {
                categories, commit, ..
            } = ledger;
            let mut category = categories
                .borrow()
                .categories()
                .into_iter()
                .next()
                .expect("a seeded Category");
            category.name.push_str(" renamed");

            categories.borrow_mut().upsert_category(category);

            assert_eq!(commit.commit().wrote, [Domain::Categories]);
        }
    }

    #[test]
    fn a_monthly_budget_write_reports_the_budgets_written_on_either() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        for ledger in [fakes(), file(dir.path())] {
            let LedgerPorts {
                category_save,
                commit,
                ..
            } = ledger;
            let mut ports = category_save;

            ports
                .set_monthly_budget(
                    groceries(),
                    Some("612".parse().expect("an amount")),
                    today(),
                )
                .expect("a leaf Expense");

            assert_eq!(commit.commit().wrote, [Domain::Budgets]);
        }
    }

    #[test]
    fn a_handover_reports_the_rows_it_re_pointed_on_either() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let child = {
            let categories = lib_categories::sample_categories();
            lib_categories::find_by_name(&categories, "Dining").expect("another seeded leaf")
        };
        for ledger in [fakes(), file(dir.path())] {
            let LedgerPorts {
                category_save,
                commit,
                ..
            } = ledger;
            let mut ports = category_save;
            assert!(
                ports.holdings(groceries()).splits > 0,
                "the sample buys groceries"
            );

            ports.hand_over(groceries(), child);

            let wrote = commit.commit().wrote;
            assert!(wrote.contains(&Domain::Transactions), "{wrote:?}");
            assert_eq!(ports.holdings(groceries()), Holdings::default());
        }
    }

    #[test]
    fn the_monthly_budget_reads_as_of_the_day_it_is_given() {
        let (ledger, _) = LedgerPorts::new(
            Stores::fake(crate::FakeStores::sample(today())).0,
            crate::ports::test_support::secret(),
        );
        let mut ports = ledger.category_save.clone();
        let categories = lib_categories::sample_categories();
        let october = Date::ymd(2026, 10, 2);
        let amount = |ports: &StoredCategoriesPorts, day| {
            ports
                .monthly_budget(&categories, Some(groceries()), day)
                .amount
        };
        let september = amount(&ports, today());
        let new: Money = "612".parse().expect("an amount");
        assert_ne!(
            september,
            Some(new.clone()),
            "the seed isn't the new amount"
        );

        ports
            .set_monthly_budget(groceries(), Some(new.clone()), october)
            .expect("a leaf Expense");

        assert_eq!(
            amount(&ports, october),
            Some(new.clone()),
            "the month it starts"
        );
        assert_eq!(
            amount(&ports, Date::ymd(2026, 11, 3)),
            Some(new),
            "the month after carries it on"
        );
        assert_eq!(
            amount(&ports, today()),
            september,
            "the month before keeps its own"
        );
    }

    #[test]
    fn a_new_parent_is_stopped_in_every_active_budget() {
        let ledger = fakes();
        let mut ports = ledger.category_save.clone();
        let categories = lib_categories::sample_categories();
        assert!(
            ports.parent_stop(groceries(), today()).is_some(),
            "budgeted in the seed"
        );

        ports.stop_new_parent(groceries(), today());

        assert_eq!(ports.parent_stop(groceries(), today()), None);
        assert_eq!(
            ports
                .monthly_budget(&categories, Some(groceries()), today())
                .amount,
            None
        );
    }
}
