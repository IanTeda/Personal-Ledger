//! The Accounts adapter: `lib-accounts`' repository port over the `accounts` table, and the reads
//! other modules make of the same rows: the Accounts half of `lib-units`' `UnitUsage` and its
//! holdings (through `AccountsStore`), `lib-bills`' `BillAccounts`, `lib-institutions`'
//! `InstitutionUsage`, `lib-transactions`' `TransactionAccounts` and `lib-transaction-import`'s
//! `ImportAccounts` (ADR-0046, #853, #925, #945).
//!
//! It loads every Account into memory, blocking, and serves the rows from there, in the order they
//! were added. A port write changes memory at once and joins the [`PendingWrites`] every adapter
//! shares, which the bin commits after each input. Every Account names a stored Institution, a
//! Cash Account usually the Personal Institution (ADR-0049), so `institution_id` is never NULL.
//!
//! Usage is other domains' rows, so `lib-accounts`' `AccountUsage` is answered by
//! [`StoredAccountReads`](crate::adapter::store::StoredAccountReads) from the Transactions and Budgets stores
//! (#993), which count in the file. The `transactions` and `bill_plans` foreign keys refuse
//! deleting an Account they name.

use lib_accounts::{Account, AccountRepository};
use lib_core::AccountRef;
use lib_core::{AccountId, AccountType, InstitutionId, Money, RowID, UnitId};

use lib_transaction_import::ImportAccount;
use lib_units::Holding;
use sqlx::SqliteConnection;

use super::ordered::{Ordered, PlaceRows, place_by};
use crate::Result;
use crate::commit::PendingWrites;
use crate::writer::{BoxFuture, Change, Domain, Writer};

/// One port write, saved in the order it was made.
#[derive(Debug, Clone)]
enum AccountsChange {
    Upsert(Account),
    Delete(AccountId),
}

/// The Accounts domain, held in memory and saved through the shared writer.
pub struct AccountsAdapter {
    accounts: StoredAccounts,
}

/// The rows, with the batch their writes join.
struct StoredAccounts {
    rows: Vec<Account>,
    pending: PendingWrites,
}

impl AccountsAdapter {
    /// Loads every Account through `pending`'s writer, blocking until they are read. The adapter's
    /// writes join `pending`. An empty database loads no rows.
    ///
    /// # Errors
    /// Returns the error of the read.
    #[tracing::instrument(name = "Load the Accounts", level = "debug", skip_all, err)]
    pub fn load(pending: PendingWrites) -> Result<Self> {
        let rows = pending.writer().run(|pool| async move {
            let mut conn = pool.acquire().await?;
            read(&mut conn).await
        })?;
        Ok(Self {
            accounts: StoredAccounts { rows, pending },
        })
    }

    /// Writes `accounts` in one transaction, blocking until it lands. Each is an upsert, so
    /// seeding again leaves the same rows. For after the Units and Institutions they name, and
    /// before the Transactions and Bill Plans that name them.
    ///
    /// # Errors
    /// Returns the error of the write; nothing is written then.
    #[tracing::instrument(name = "Seed the Accounts", level = "debug", skip_all, err)]
    pub fn seed(writer: &Writer, accounts: Vec<Account>) -> Result<()> {
        writer.run(move |pool| async move {
            let mut conn = pool.begin().await?;
            Self::seed_in(&mut conn, &accounts).await?;
            conn.commit().await?;
            Ok(())
        })
    }

    /// [`Self::seed`]'s writes on `conn`, so a seed of several domains commits them in one
    /// transaction (#886).
    ///
    /// # Errors
    /// Returns the error of a write.
    pub(crate) async fn seed_in(conn: &mut SqliteConnection, accounts: &[Account]) -> Result<()> {
        for account in accounts {
            upsert(conn, account).await?;
        }
        Ok(())
    }

    /// Drops the Accounts changes not yet committed and loads the rows again, blocking. For after
    /// a [`WriteFailure`](crate::writer::WriteFailure) names [`Domain::Accounts`], so memory
    /// matches the file again.
    ///
    /// # Errors
    /// Returns the error of the read; memory is left as it was then.
    #[tracing::instrument(name = "Reload the Accounts", level = "debug", skip_all, err)]
    pub fn reload(&mut self) -> Result<()> {
        let fresh = Self::load(self.accounts.pending.clone())?;
        self.accounts.rows = fresh.accounts.rows;
        self.accounts.pending.discard(Domain::Accounts);
        Ok(())
    }

    pub fn accounts(&self) -> &dyn AccountRepository {
        &self.accounts
    }

    pub fn accounts_mut(&mut self) -> &mut dyn AccountRepository {
        &mut self.accounts
    }
}

/// Saves each Account's place as well as memory's, for Undo and Redo of a delete (#1262).
impl Ordered for AccountsAdapter {
    fn ordered_domain(&self) -> Domain {
        Domain::Accounts
    }

    fn order(&self) -> Vec<RowID> {
        self.accounts
            .rows
            .iter()
            .map(|row| row.id.row_id())
            .collect()
    }

    fn place(&mut self, order: &[RowID]) {
        place_by(&mut self.accounts.rows, order, |row| row.id.row_id());
        let placed = PlaceRows::of(self, "accounts");
        self.accounts.pending.push(placed);
    }
}

impl AccountRepository for StoredAccounts {
    fn accounts(&self) -> Vec<Account> {
        self.rows.clone()
    }

    fn account_count(&self) -> usize {
        self.rows.len()
    }

    fn upsert_account(&mut self, account: Account) {
        match self.rows.iter_mut().find(|row| row.id == account.id) {
            Some(row) => *row = account.clone(),
            None => self.rows.push(account.clone()),
        }
        self.pending.push(AccountsChange::Upsert(account));
    }

    fn delete_account(&mut self, id: AccountId) {
        self.rows.retain(|row| row.id != id);
        self.pending.push(AccountsChange::Delete(id));
    }
}

/// Account `id` in `accounts` as an Import reads it, active when `lib-transactions`' rule says it
/// takes Transactions, or `None` when it is gone.
pub(crate) fn import_account(accounts: &[Account], id: AccountId) -> Option<ImportAccount> {
    accounts
        .iter()
        .find(|account| account.id == id)
        .map(|account| ImportAccount {
            id: account.id,
            is_active: lib_transactions::takes_transactions(&account.account_type),
        })
}

/// The Accounts in `accounts` whose Unit is `unit`, in order, as the Units page lists them, each
/// with the Transactions `transactions` says are booked to it.
pub(crate) fn holdings(
    accounts: &[Account],
    unit: UnitId,
    transactions: impl Fn(AccountId) -> usize,
) -> Vec<Holding> {
    accounts
        .iter()
        .filter(|account| account.unit == unit)
        .map(|account| Holding {
            name: account.name.clone(),
            kind: account.account_type.clone(),
            balance: account.balance.clone(),
            transactions: u32::try_from(transactions(account.id)).unwrap_or(u32::MAX),
        })
        .collect()
}

/// The earliest Opened date of the `accounts` that count in `unit`, `None` for none.
pub(crate) fn earliest_opened(accounts: &[Account], unit: UnitId) -> Option<lib_core::Date> {
    accounts
        .iter()
        .filter(|account| account.unit == unit)
        .map(|account| account.opened_at)
        .min()
}

/// How many of `accounts` count in `unit`.
pub(crate) fn unit_accounts(accounts: &[Account], unit: UnitId) -> usize {
    accounts
        .iter()
        .filter(|account| account.unit == unit)
        .count()
}

/// The names of the `accounts` that name `institution`, in order.
pub(crate) fn institution_accounts(
    accounts: &[Account],
    institution: InstitutionId,
) -> Vec<String> {
    accounts
        .iter()
        .filter(|account| account.institution == institution)
        .map(|account| account.name.clone())
        .collect()
}

/// `accounts` as every reading module sees them (Bills, Budgets, Transactions), each flagged by
/// `lib-transactions`' rule for whether it takes Transactions.
pub(crate) fn account_refs(accounts: &[Account]) -> Vec<AccountRef> {
    accounts
        .iter()
        .map(|account| AccountRef {
            id: account.id,
            name: account.name.clone(),
            unit: account.unit,
            takes_transactions: lib_transactions::takes_transactions(&account.account_type),
        })
        .collect()
}

/// `accounts` as `lib-documents`' `DocumentAccounts` reads them, each with its Institution's name
/// from `institutions`, or none when the Institution has gone.
pub(crate) fn document_accounts(
    accounts: &[Account],
    institutions: &[lib_institutions::Institution],
) -> Vec<lib_documents::DocumentAccount> {
    accounts
        .iter()
        .map(|account| lib_documents::DocumentAccount {
            id: account.id,
            name: account.name.clone(),
            institution: lib_institutions::get(institutions, account.institution)
                .map_or_else(String::new, |institution| institution.name.clone()),
        })
        .collect()
}

impl Change for AccountsChange {
    fn domain(&self) -> Domain {
        Domain::Accounts
    }

    fn cascades_to(&self) -> &'static [Domain] {
        match self {
            Self::Delete(id) => crate::writer::Deleted::Account(*id).cascades_to(),
            Self::Upsert(_) => &[],
        }
    }

    fn apply<'c>(self: Box<Self>, conn: &'c mut SqliteConnection) -> BoxFuture<'c, Result<()>> {
        Box::pin(async move {
            match *self {
                Self::Upsert(account) => upsert(conn, &account).await,
                Self::Delete(id) => delete(conn, id).await,
            }
        })
    }
}

async fn upsert(conn: &mut SqliteConnection, account: &Account) -> Result<()> {
    sqlx::query!(
        "INSERT INTO accounts
             (id, name, institution_id, account_type, unit_id, balance, opened_at, account_number,
              position)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, (SELECT COALESCE(MAX(position) + 1, 0) FROM accounts))
         ON CONFLICT (id) DO UPDATE SET
             name = excluded.name,
             institution_id = excluded.institution_id,
             account_type = excluded.account_type,
             unit_id = excluded.unit_id,
             balance = excluded.balance,
             opened_at = excluded.opened_at,
             account_number = excluded.account_number",
        account.id,
        account.name,
        account.institution,
        account.account_type,
        account.unit,
        account.balance,
        account.opened_at,
        account.account_number,
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn delete(conn: &mut SqliteConnection, id: AccountId) -> Result<()> {
    sqlx::query!("DELETE FROM accounts WHERE id = ?", id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

pub(crate) async fn read(conn: &mut SqliteConnection) -> Result<Vec<Account>> {
    let rows = sqlx::query!(
        r#"SELECT
               id             AS "id!: AccountId",
               name,
               institution_id AS "institution_id!: InstitutionId",
               account_type   AS "account_type!: AccountType",
               unit_id        AS "unit_id!: UnitId",
               balance        AS "balance!: Money",
               opened_at      AS "opened_at!: lib_core::Date",
               account_number
           FROM accounts
           ORDER BY position"#
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|row| Account {
        id: row.id,
        name: row.name,
        institution: row.institution_id,
        account_type: row.account_type,
        unit: row.unit_id,
        balance: row.balance,
        account_number: row.account_number,
        opened_at: row.opened_at,
    })
    .collect();
    Ok(rows)
}

/// The ids of the `accounts` that count in `unit`, in order.
pub(crate) fn unit_account_ids(accounts: &[Account], unit: UnitId) -> Vec<AccountId> {
    accounts
        .iter()
        .filter(|account| account.unit == unit)
        .map(|account| account.id)
        .collect()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::mpsc;

    use bigdecimal::BigDecimal;
    use lib_accounts::contract::{self, PortsFactory, StoredPorts};
    use lib_accounts::{AccountUsage, AccountUse, sample_accounts};
    use lib_bills::{AmountKind, BillPlan, Recurrence};
    use lib_budgets::fake::InMemoryBudgets;
    use lib_core::{BillPlanId, CategoryId, TransactionId, TransactionStatus};
    use lib_transactions::{Split, Transaction};
    use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

    use super::*;
    use lib_accounts::AccountsPorts;

    use crate::adapter::store::{SharedTransactionsStore, StoredAccountReads, StoredAccountRefs};
    use crate::commit::Commit;
    use crate::ports::StoredAccountsPorts;
    use crate::test_support::TransactionReadsFactory;
    use crate::test_support::fixed_now;
    use crate::writer::WriteFailure;
    use crate::{BillsAdapter, InstitutionsAdapter, TransactionsAdapter, UnitsAdapter};

    /// The Client's [`StoredAccountsPorts`] over the adapter, with its usage read through
    /// [`StoredAccountReads`] over the Transactions adapter on the same file and a Budgets store
    /// kept beside it (#1776). The adapter and the Transactions store are kept to reach in.
    struct AdapterPorts {
        adapter: Rc<RefCell<AccountsAdapter>>,
        transactions: SharedTransactionsStore,
        ports: StoredAccountsPorts,
    }

    impl StoredPorts for AdapterPorts {
        fn accounts(&mut self) -> &mut dyn AccountRepository {
            self.ports.accounts_mut()
        }

        fn usage(&self) -> &dyn AccountUsage {
            self.ports.usage()
        }
    }

    /// The Holdings of `unit` as a Client reads them: the Accounts store's rows with the
    /// Transactions store's counts.
    fn holdings(ports: &AdapterPorts, unit: UnitId) -> Vec<Holding> {
        let counts = crate::adapter::transactions::account_transaction_counts(
            &ports.transactions.borrow().all_transactions(),
            &unit_account_ids(&ports.adapter.borrow().accounts.rows, unit),
        );
        super::holdings(&ports.adapter.borrow().accounts.rows, unit, |id| {
            counts.get(&id).copied().unwrap_or_default()
        })
    }

    /// The adapter on one test database, with its pending batch. The sample's Units,
    /// Institutions and Categories are stored first, which the sample Accounts and a test's Splits
    /// and Bill Plans name. A reload commits, loads
    /// afresh, and fails the check if the writer reported a failure, so a write SQLite refuses
    /// can't pass unseen.
    struct AdapterFactory {
        writer: Writer,
        pending: PendingWrites,
        failures: mpsc::Receiver<WriteFailure>,
        budgets: Rc<RefCell<InMemoryBudgets>>,
    }

    impl AdapterFactory {
        fn new(options: SqliteConnectOptions) -> Self {
            let (writer, failures) = Writer::spawn(options).expect("the test database opens");
            UnitsAdapter::seed_from(&writer, lib_units::fake::InMemoryPorts::sample(fixed_now()))
                .expect("the sample Units are written");
            InstitutionsAdapter::seed(&writer, crate::seed::sample_institutions())
                .expect("the sample Institutions are written");
            crate::CategoriesAdapter::seed(&writer, crate::seed::sample_categories())
                .expect("the sample Categories are written");
            crate::TagsAdapter::seed(&writer, crate::seed::sample_tags())
                .expect("the sample Tags are written");
            Self {
                pending: PendingWrites::new(writer.clone()),
                writer,
                failures,
                budgets: Rc::new(RefCell::new(InMemoryBudgets::default())),
            }
        }

        fn ports(&self) -> AdapterPorts {
            let adapter = Rc::new(RefCell::new(
                AccountsAdapter::load(self.pending.clone()).expect("the rows load"),
            ));
            let transactions: SharedTransactionsStore = Rc::new(RefCell::new(
                TransactionsAdapter::load(self.pending.clone()).expect("the Transactions load"),
            ));
            let mut others = crate::test_support::sample_shared_stores();
            others.institutions = Rc::new(RefCell::new(
                lib_institutions::fake::InMemoryInstitutions::sample(),
            ));
            others.units = Rc::new(RefCell::new(lib_units::fake::InMemoryPorts::sample(
                fixed_now(),
            )));
            let Ok(refs) = StoredAccountRefs::from_source(&others);
            AdapterPorts {
                ports: StoredAccountsPorts::new(adapter.clone(), refs, {
                    let mut source = others.clone();
                    source.transactions = transactions.clone();
                    source.budgets = self.budgets.clone();
                    let Ok(reads) = StoredAccountReads::from_source(&source);
                    reads
                }),
                adapter,
                transactions,
            }
        }

        /// Settles the writes sent so far and returns the failures reported since the last call.
        fn failures(&self) -> Vec<WriteFailure> {
            self.writer.flush().expect("the writer is running");
            self.failures.try_iter().collect()
        }
    }

    fn day() -> lib_core::Date {
        lib_core::Date::ymd(2026, 9, 19)
    }

    /// A Transaction of one Split booked to `account`.
    fn transaction_on(account: AccountId) -> Transaction {
        Transaction {
            id: TransactionId::new(),
            date: day(),
            account_id: account,
            status: TransactionStatus::Open,
            is_flagged: false,
            description: None,
            splits: vec![Split {
                amount: Money(BigDecimal::from(-10)),
                category_id: CategoryId::seed(7),
                payee_id: None,
                tag_ids: Vec::new(),
            }],
        }
    }

    /// A Budget counting `account`.
    fn budget_on(account: AccountId) -> lib_budgets::Budget {
        lib_budgets::Budget {
            id: lib_core::BudgetId::new(),
            name: "Budget".into(),
            method: lib_budgets::Method::Limits,
            unit: UnitId::SEED_AUD,
            account_ids: vec![account],
            is_default: false,
            archived_at: None,
            limits: Default::default(),
        }
    }

    fn plan_on(account: AccountId) -> BillPlan {
        BillPlan {
            id: BillPlanId::new(),
            name: "Plan".into(),
            category_id: CategoryId::seed(4),
            unit: UnitId::SEED_AUD,
            account_id: account,
            payee_id: None,
            planned_amount: Money(BigDecimal::from(10)),
            amount_kind: AmountKind::Fixed,
            recurrence: Recurrence::Monthly,
            first_due: day(),
            ends_on: None,
            attention_lead: None,
            is_active: true,
            generate_from: day(),
        }
    }

    impl PortsFactory for AdapterFactory {
        type Ports = AdapterPorts;

        fn create(&mut self, seed: Vec<Account>) -> AdapterPorts {
            AccountsAdapter::seed(&self.writer, seed).expect("the seed is written");
            self.ports()
        }

        fn reload(&mut self, _ports: AdapterPorts) -> AdapterPorts {
            self.pending.commit();
            let fresh = self.ports();
            if let Some(failure) = self.failures().first() {
                panic!("a write failed: {failure:?}");
            }
            fresh
        }

        fn commit(&mut self, _ports: &mut AdapterPorts) {
            self.pending.commit();
        }

        /// Writes the Transactions to the file, then reloads the Transactions store the reads count
        /// over, as a Client's would hold them.
        fn name_account(&mut self, ports: &mut AdapterPorts, id: AccountId, uses: AccountUse) {
            let transactions = (0..uses.transactions).map(|_| transaction_on(id)).collect();
            TransactionsAdapter::seed(&self.writer, transactions)
                .expect("the Transactions are written");
            ports
                .transactions
                .borrow_mut()
                .reload()
                .expect("the Transactions load");
            self.budgets
                .borrow_mut()
                .budgets
                .extend((0..uses.budgets).map(|_| budget_on(id)));
        }

        fn break_writes(&mut self, _ports: &mut AdapterPorts) {
            self.writer
                .run(|pool| async move {
                    sqlx::query(
                        "CREATE TRIGGER refuse_accounts BEFORE INSERT ON accounts
                         BEGIN SELECT RAISE(ABORT, 'writes are refused'); END",
                    )
                    .execute(&pool)
                    .await?;
                    Ok(())
                })
                .expect("the trigger is created");
        }

        fn recover(&mut self, ports: AdapterPorts) -> (AdapterPorts, usize) {
            let failures = self
                .failures()
                .iter()
                .filter(|failure| failure.domains == [Domain::Accounts])
                .count();
            ports.adapter.borrow_mut().reload().expect("the rows load");
            (ports, failures)
        }
    }

    #[sqlx::test(migrations = "migrations/client")]
    async fn an_added_account_reloads_the_same(
        _: SqlitePoolOptions,
        options: SqliteConnectOptions,
    ) {
        contract::an_added_account_reloads_the_same(&mut AdapterFactory::new(options));
    }

    #[sqlx::test(migrations = "migrations/client")]
    async fn an_edited_account_reloads_the_same(
        _: SqlitePoolOptions,
        options: SqliteConnectOptions,
    ) {
        contract::an_edited_account_reloads_the_same(&mut AdapterFactory::new(options));
    }

    #[sqlx::test(migrations = "migrations/client")]
    async fn a_deleted_account_stays_deleted(_: SqlitePoolOptions, options: SqliteConnectOptions) {
        contract::a_deleted_account_stays_deleted(&mut AdapterFactory::new(options));
    }

    #[sqlx::test(migrations = "migrations/client")]
    async fn accounts_list_in_the_order_added(_: SqlitePoolOptions, options: SqliteConnectOptions) {
        contract::accounts_list_in_the_order_added(&mut AdapterFactory::new(options));
    }

    #[sqlx::test(migrations = "migrations/client")]
    async fn usage_counts_the_rows_naming_an_account(
        _: SqlitePoolOptions,
        options: SqliteConnectOptions,
    ) {
        contract::usage_counts_the_rows_naming_an_account(&mut AdapterFactory::new(options));
    }

    #[sqlx::test(migrations = "migrations/client")]
    async fn a_failed_write_reloads_and_reports(
        _: SqlitePoolOptions,
        options: SqliteConnectOptions,
    ) {
        contract::a_failed_write_reloads_and_reports(&mut AdapterFactory::new(options));
    }

    /// A Cash Account names a stored Institution like any other, here the Personal Institution.
    #[sqlx::test(migrations = "migrations/client")]
    async fn a_cash_account_round_trips_its_institution(
        _: SqlitePoolOptions,
        options: SqliteConnectOptions,
    ) {
        let mut factory = AdapterFactory::new(options);
        factory.create(sample_accounts());
        let wallet = AccountId::seed(1);

        let reloaded = factory.ports().adapter.borrow().accounts().account(wallet);
        assert_eq!(
            reloaded.map(|a| (a.account_type, a.institution)),
            Some((AccountType::Cash, InstitutionId::SEED_PERSONAL))
        );
    }

    /// `institution_id` is `NOT NULL`: no Account, Cash included, is stored without an Institution.
    #[sqlx::test(migrations = "migrations/client")]
    async fn an_account_with_no_institution_is_refused(
        _: SqlitePoolOptions,
        options: SqliteConnectOptions,
    ) {
        let factory = AdapterFactory::new(options);

        let refused = factory.writer.run(|pool| async move {
            sqlx::query(
                "INSERT INTO accounts (id, name, institution_id, account_type, unit_id, balance, opened_at, position)
                 VALUES (?, 'Tin', NULL, 'cash', ?, '0', '2026-01-01', 0)",
            )
            .bind(AccountId::new())
            .bind(UnitId::SEED_AUD)
            .execute(&pool)
            .await?;
            Ok(())
        });
        assert!(refused.is_err());
    }

    /// The new foreign keys refuse an Account naming an Institution that isn't stored, and a
    /// Transaction or Bill Plan naming an Account that isn't.
    #[sqlx::test(migrations = "migrations/client")]
    async fn rows_naming_no_stored_account_or_institution_are_refused(
        _: SqlitePoolOptions,
        options: SqliteConnectOptions,
    ) {
        let mut factory = AdapterFactory::new(options);
        factory.create(sample_accounts());
        let missing = AccountId::new();
        let mut orphan = sample_accounts()[1].clone();
        orphan.id = AccountId::new();
        orphan.institution = InstitutionId::new();

        assert!(AccountsAdapter::seed(&factory.writer, vec![orphan]).is_err());
        assert!(TransactionsAdapter::seed(&factory.writer, vec![transaction_on(missing)]).is_err());
        assert!(BillsAdapter::seed(&factory.writer, vec![plan_on(missing)], Vec::new()).is_err());
        assert!(
            TransactionsAdapter::seed(&factory.writer, vec![transaction_on(AccountId::seed(2))])
                .is_ok(),
            "a stored Account takes a Transaction"
        );
    }

    /// Deleting an Account a Transaction or Bill Plan names fails in the file and the Account
    /// stays; its Balance Checks go with it when nothing else names it.
    #[sqlx::test(migrations = "migrations/client")]
    async fn the_file_refuses_deleting_a_named_account_and_cascades_balance_checks(
        _: SqlitePoolOptions,
        options: SqliteConnectOptions,
    ) {
        let mut factory = AdapterFactory::new(options);
        let ports = factory.create(sample_accounts());
        let (by_transaction, by_plan, checked) =
            (AccountId::seed(2), AccountId::seed(4), AccountId::seed(3));
        TransactionsAdapter::seed(&factory.writer, vec![transaction_on(by_transaction)])
            .expect("the Transaction is written");
        BillsAdapter::seed(&factory.writer, vec![plan_on(by_plan)], Vec::new())
            .expect("the Bill Plan is written");

        for id in [by_transaction, by_plan] {
            ports.adapter.borrow_mut().accounts_mut().delete_account(id);
            factory.pending.commit();
            let failures = factory.failures();
            assert_eq!(failures.len(), 1, "the delete of {id} is refused");
            assert_eq!(failures[0].domains, [Domain::Accounts]);
            ports.adapter.borrow_mut().reload().expect("the rows load");
            assert!(
                ports.adapter.borrow().accounts().account(id).is_some(),
                "{id} stays"
            );
        }

        let check_count = |writer: &Writer| {
            writer
                .run(move |pool| async move {
                    let count: i64 = sqlx::query_scalar(
                        "SELECT COUNT(*) FROM balance_checks WHERE account_id = ?",
                    )
                    .bind(checked)
                    .fetch_one(&pool)
                    .await?;
                    Ok(count)
                })
                .expect("the count reads")
        };
        factory
            .writer
            .run(move |pool| async move {
                sqlx::query(
                    "INSERT INTO balance_checks (id, account_id, date, asserted_balance)
                     VALUES (?, ?, '2026-09-01', '100')",
                )
                .bind(RowID::new())
                .bind(checked)
                .execute(&pool)
                .await?;
                Ok(())
            })
            .expect("the Balance Check is written");
        assert_eq!(check_count(&factory.writer), 1);

        ports
            .adapter
            .borrow_mut()
            .accounts_mut()
            .delete_account(checked);
        let ports = factory.reload(ports);

        assert!(ports.adapter.borrow().accounts().account(checked).is_none());
        assert_eq!(
            check_count(&factory.writer),
            0,
            "its Balance Check went with it"
        );
    }

    /// `lib-transactions`' read check: each Account is stored as a Cash Account at the Personal
    /// Institution, the sample's Units and Institutions stored first.
    #[sqlx::test(migrations = "migrations/client")]
    async fn transactions_read_the_accounts_rows(
        _: SqlitePoolOptions,
        options: SqliteConnectOptions,
    ) {
        fn store(writer: &Writer, rows: Vec<AccountRef>) {
            UnitsAdapter::seed_from(writer, lib_units::fake::InMemoryPorts::sample(fixed_now()))
                .expect("the sample Units are written");
            InstitutionsAdapter::seed(writer, crate::seed::sample_institutions())
                .expect("the sample Institutions are written");
            let template = sample_accounts()
                .into_iter()
                .next()
                .expect("the sample has an Account");
            let accounts = rows
                .into_iter()
                .map(|row| Account {
                    id: row.id,
                    name: row.name,
                    unit: row.unit,
                    institution: InstitutionId::SEED_PERSONAL,
                    account_type: AccountType::Cash,
                    ..template.clone()
                })
                .collect();
            AccountsAdapter::seed(writer, accounts).expect("the Accounts are written");
        }
        lib_transactions::contract::accounts_read_back(&mut TransactionReadsFactory::new(
            options,
            store,
            crate::test_support::transaction_reads,
        ));
    }

    #[sqlx::test(migrations = "migrations/client")]
    async fn units_and_bills_read_the_accounts_rows(
        _: SqlitePoolOptions,
        options: SqliteConnectOptions,
    ) {
        let mut factory = AdapterFactory::new(options);
        let mut ports = factory.create(sample_accounts());
        let everyday = AccountId::seed(2);
        factory.name_account(
            &mut ports,
            everyday,
            AccountUse {
                transactions: 2,
                budgets: 0,
            },
        );
        let adapter = ports.adapter.borrow();
        let holdings = holdings(&ports, UnitId::SEED_AUD);

        let aud: Vec<_> = sample_accounts()
            .into_iter()
            .filter(|account| account.unit == UnitId::SEED_AUD)
            .collect();
        assert_eq!(
            holdings.iter().map(|h| h.name.clone()).collect::<Vec<_>>(),
            aud.iter().map(|a| a.name.clone()).collect::<Vec<_>>()
        );
        let held = holdings
            .iter()
            .find(|holding| holding.name == "ANZ Everyday")
            .expect("ANZ Everyday counts in AUD");
        assert_eq!(held.transactions, 2);
        assert_eq!(
            unit_accounts(&adapter.accounts.rows, UnitId::SEED_AUD),
            aud.len()
        );
        assert_eq!(unit_accounts(&adapter.accounts.rows, UnitId::new()), 0);
        let bills = account_refs(&adapter.accounts.rows);
        assert_eq!(bills.len(), sample_accounts().len());
        assert_eq!(bills[1].id, everyday);
        assert!(bills[1].takes_transactions);
    }

    /// An Import reads the Account its statement names, active only when it takes Transactions.
    #[sqlx::test(migrations = "migrations/client")]
    async fn the_import_reads_the_statements_account(
        _: SqlitePoolOptions,
        options: SqliteConnectOptions,
    ) {
        let mut factory = AdapterFactory::new(options);
        let ports = factory.create(sample_accounts());
        let adapter = ports.adapter.borrow();

        let everyday = AccountId::seed(2);
        assert_eq!(
            import_account(&adapter.accounts.rows, everyday),
            Some(ImportAccount {
                id: everyday,
                is_active: true,
            })
        );
        let held = sample_accounts()
            .into_iter()
            .find(|account| !lib_transactions::takes_transactions(&account.account_type))
            .expect("a sample Account takes no Transactions");
        assert_eq!(
            import_account(&adapter.accounts.rows, held.id).map(|account| account.is_active),
            Some(false)
        );
        assert_eq!(
            import_account(&adapter.accounts.rows, AccountId::new()),
            None
        );
    }

    /// Another Unit's Transactions neither show in a Unit's holdings nor change its counts.
    #[sqlx::test(migrations = "migrations/client")]
    async fn holdings_count_only_the_units_own_accounts(
        _: SqlitePoolOptions,
        options: SqliteConnectOptions,
    ) {
        let mut factory = AdapterFactory::new(options);
        let mut ports = factory.create(sample_accounts());
        let accounts = sample_accounts();
        let aud = accounts
            .iter()
            .find(|account| account.unit == UnitId::SEED_AUD)
            .expect("the sample has an AUD Account");
        let other = accounts
            .iter()
            .find(|account| account.unit != UnitId::SEED_AUD)
            .expect("the sample has an Account in another Unit");
        let uses = |transactions| AccountUse {
            transactions,
            budgets: 0,
        };
        factory.name_account(&mut ports, aud.id, uses(2));
        factory.name_account(&mut ports, other.id, uses(3));
        let counted = |unit, name: &str| {
            holdings(&ports, unit)
                .into_iter()
                .find(|holding| holding.name == name)
                .map(|holding| holding.transactions)
        };
        assert_eq!(counted(UnitId::SEED_AUD, &aud.name), Some(2));
        assert_eq!(counted(other.unit, &other.name), Some(3));
        assert_eq!(counted(UnitId::SEED_AUD, &other.name), None);
        assert!(
            holdings(&ports, UnitId::SEED_AUD)
                .iter()
                .filter(|holding| holding.name != aud.name)
                .all(|holding| holding.transactions == 0),
            "an Account with no Transactions counts zero"
        );
        assert!(holdings(&ports, UnitId::new()).is_empty());
    }

    /// Usage is the names of the Accounts naming an Institution, in the Accounts' order.
    #[sqlx::test(migrations = "migrations/client")]
    async fn institution_usage_counts_the_accounts_that_name_it(
        _: SqlitePoolOptions,
        options: SqliteConnectOptions,
    ) {
        let mut factory = AdapterFactory::new(options);
        let ports = factory.create(sample_accounts());
        let adapter = ports.adapter.borrow();

        let named_by = |institution| -> Vec<String> {
            sample_accounts()
                .into_iter()
                .filter(|account| account.institution == institution)
                .map(|account| account.name)
                .collect()
        };
        let anz = named_by(InstitutionId::SEED_ANZ);
        assert!(anz.len() > 1, "the sample has more than one ANZ Account");
        assert_eq!(
            institution_accounts(&adapter.accounts.rows, InstitutionId::SEED_ANZ),
            anz
        );
        assert_eq!(
            institution_accounts(&adapter.accounts.rows, InstitutionId::SEED_PERSONAL),
            named_by(InstitutionId::SEED_PERSONAL)
        );
        assert_eq!(
            institution_accounts(&adapter.accounts.rows, InstitutionId::SEED_SUPER_FUND),
            Vec::<String>::new()
        );
        assert_eq!(
            institution_accounts(&adapter.accounts.rows, InstitutionId::new()),
            Vec::<String>::new()
        );
    }

    /// The `accounts` foreign key has no cascade: deleting an Institution an Account names fails in
    /// the file, naming the Institutions domain, and a reload brings it back.
    #[sqlx::test(migrations = "migrations/client")]
    async fn the_file_refuses_deleting_an_institution_an_account_names(
        _: SqlitePoolOptions,
        options: SqliteConnectOptions,
    ) {
        use lib_institutions::InstitutionRepository as _;

        let mut factory = AdapterFactory::new(options);
        factory.create(sample_accounts());
        let mut institutions =
            InstitutionsAdapter::load(factory.pending.clone()).expect("the Institutions load");

        institutions.delete_institution(InstitutionId::SEED_ANZ);
        institutions.delete_institution(InstitutionId::SEED_SUPER_FUND);
        factory.pending.commit();

        let failures = factory.failures();
        assert_eq!(
            failures.len(),
            1,
            "the delete of a named Institution is refused"
        );
        assert_eq!(failures[0].domains, [Domain::Institutions]);
        institutions.reload().expect("the rows load");
        let ids: Vec<_> = institutions
            .institutions()
            .iter()
            .map(|row| row.id)
            .collect();
        assert!(ids.contains(&InstitutionId::SEED_ANZ), "ANZ stays");
        assert!(
            ids.contains(&InstitutionId::SEED_SUPER_FUND),
            "reload brings every row back"
        );
    }

    #[sqlx::test(migrations = "migrations/client")]
    async fn an_empty_database_loads_no_accounts(
        _: SqlitePoolOptions,
        options: SqliteConnectOptions,
    ) {
        let (writer, _failures) = Writer::spawn(options).expect("the test database opens");
        let adapter = AccountsAdapter::load(PendingWrites::new(writer)).expect("it loads");
        assert!(adapter.accounts().accounts().is_empty());
    }

    /// The count is the rows' length after an upsert and a delete (#1365).
    #[sqlx::test(migrations = "migrations/client")]
    async fn the_account_count_follows_the_rows(
        _: SqlitePoolOptions,
        options: SqliteConnectOptions,
    ) {
        let mut factory = AdapterFactory::new(options);
        let mut ports = factory.create(sample_accounts());
        let held = ports.adapter.borrow().accounts().accounts().len();
        assert_eq!(ports.adapter.borrow().accounts().account_count(), held);
        let mut account = sample_accounts().remove(0);
        account.id = AccountId::new();
        let id = account.id;
        ports.accounts().upsert_account(account);
        assert_eq!(ports.adapter.borrow().accounts().account_count(), held + 1);
        assert_eq!(
            ports.adapter.borrow().accounts().account_count(),
            ports.adapter.borrow().accounts().accounts().len()
        );
        ports.accounts().delete_account(id);
        assert_eq!(ports.adapter.borrow().accounts().account_count(), held);
        assert_eq!(
            ports.adapter.borrow().accounts().account_count(),
            ports.adapter.borrow().accounts().accounts().len()
        );
    }
}
