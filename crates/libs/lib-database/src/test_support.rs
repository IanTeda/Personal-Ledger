//! Rows the legacy readers' tests total ([`crate::Payees::totals`]) and the Balance Checks name,
//! written straight to the tables since the Transactions, Accounts and Categories adapters take their domain crates'
//! ids. Also the factory `lib-transactions`' read checks run each adapter on.

use std::sync::mpsc;

use sqlx::SqlitePool;
use sqlx::sqlite::SqliteConnectOptions;

use crate::commit::{Commit, PendingWrites};
use crate::writer::{WriteFailure, Writer};

/// An adapter on one test database, as `lib-transactions`' read checks run it: `store` writes the
/// rows they hand over as their own domain's, with whatever those rows name, and `load` loads the
/// adapter that answers them. A reload commits, loads afresh, and fails the check if the writer
/// reported a failure, so a write SQLite refuses can't pass unseen.
pub(crate) struct TransactionReadsFactory<Row, Reads> {
    writer: Writer,
    pending: PendingWrites,
    failures: mpsc::Receiver<WriteFailure>,
    store: fn(&Writer, Vec<Row>),
    load: fn(PendingWrites) -> Reads,
}

impl<Row, Reads> TransactionReadsFactory<Row, Reads> {
    pub(crate) fn new(
        options: SqliteConnectOptions,
        store: fn(&Writer, Vec<Row>),
        load: fn(PendingWrites) -> Reads,
    ) -> Self {
        let (writer, failures) = Writer::spawn(options).expect("the test database opens");
        Self {
            pending: PendingWrites::new(writer.clone()),
            writer,
            failures,
            store,
            load,
        }
    }
}

impl<Row, Reads> lib_transactions::contract::ReadsFactory<Row>
    for TransactionReadsFactory<Row, Reads>
{
    type Reads = Reads;

    fn create(&mut self, rows: Vec<Row>) -> Reads {
        (self.store)(&self.writer, rows);
        (self.load)(self.pending.clone())
    }

    fn reload(&mut self, _reads: Reads) -> Reads {
        self.pending.commit();
        let fresh = (self.load)(self.pending.clone());
        self.writer.flush().expect("the writer is running");
        if let Some(failure) = self.failures.try_iter().next() {
            panic!("a write failed: {failure:?}");
        }
        fresh
    }
}

/// Stores the Sample Ledger's Units, Institutions, Accounts, Categories and Tags, which an adapter test's
/// Transactions, Bill Plans and Payees name by foreign key (#853, #858, #862).
pub(crate) fn store_sample_references(writer: &Writer) {
    crate::UnitsAdapter::seed_from(
        writer,
        lib_units::fake::InMemoryPorts::sample(chrono::Utc::now()),
    )
    .expect("the sample Units are written");
    crate::InstitutionsAdapter::seed(writer, crate::seed::sample_institutions())
        .expect("the sample Institutions are written");
    crate::AccountsAdapter::seed(writer, crate::seed::sample_accounts())
        .expect("the sample Accounts are written");
    crate::CategoriesAdapter::seed(writer, crate::seed::sample_categories())
        .expect("the sample Categories are written");
    crate::TagsAdapter::seed(writer, crate::seed::sample_tags())
        .expect("the sample Tags are written");
}

/// Stores the whole Sample Ledger as of `today` but the Documents, which a Documents adapter test
/// writes itself over the records its Links name (#963).
pub(crate) fn store_sample_but_documents(writer: &Writer, today: chrono::NaiveDate) {
    crate::seed::write_sample_rows(writer, today, false).expect("the sample is written");
}

/// The records a Link may name, read from the stores loaded on `pending`'s file as the Desktop's
/// Documents View reads them.
pub(crate) fn stored_link_records(pending: &PendingWrites) -> lib_documents::LinkRecords {
    use std::cell::RefCell;
    use std::rc::Rc;

    let reads = crate::adapter::store::StoredDocumentReads {
        transactions: Rc::new(RefCell::new(
            crate::TransactionsAdapter::load(pending.clone()).expect("the Transactions load"),
        )),
        payees: Rc::new(RefCell::new(
            crate::PayeesAdapter::load(pending.clone()).expect("the Payees load"),
        )),
        accounts: Rc::new(RefCell::new(
            crate::AccountsAdapter::load(pending.clone()).expect("the Accounts load"),
        )),
        institutions: Rc::new(RefCell::new(
            crate::InstitutionsAdapter::load(pending.clone()).expect("the Institutions load"),
        )),
        bills: Rc::new(RefCell::new(
            crate::BillsAdapter::load(pending.clone()).expect("the Bills load"),
        )),
        inventory: Rc::new(RefCell::new(
            crate::InventoryAdapter::load(pending.clone()).expect("the Inventory loads"),
        )),
        ledger: Rc::new(RefCell::new(
            crate::adapter::ledger::LedgerAdapter::load(pending.clone())
                .expect("the Ledger row loads"),
        )),
    };
    lib_documents::LinkRecords::read(&reads)
}

/// Stores a top-level Category of `category_type`, returning its id.
pub(crate) async fn insert_category(
    pool: &SqlitePool,
    category_type: lib_core::CategoryTypes,
) -> lib_core::RowID {
    let id = lib_core::RowID::new();
    sqlx::query("INSERT INTO categories (id, name, category_type) VALUES (?, 'Test category', ?)")
        .bind(id)
        .bind(category_type)
        .execute(pool)
        .await
        .expect("the Category is written");
    id
}

/// Stores a Bank Account in Unit `unit_id` with the Personal Institution, which it stores first if
/// it isn't, returning its id.
pub(crate) async fn insert_account(pool: &SqlitePool, unit_id: lib_core::RowID) -> lib_core::RowID {
    let institution = lib_core::InstitutionId::SEED_PERSONAL;
    sqlx::query(
        "INSERT OR IGNORE INTO institutions (id, name, products, position)
         VALUES (?, 'Personal', 'cash', 0)",
    )
    .bind(institution)
    .execute(pool)
    .await
    .expect("the Institution is written");
    let id = lib_core::RowID::new();
    sqlx::query(
        "INSERT INTO accounts (id, name, institution_id, account_type, unit_id, balance, opened_at, position)
         VALUES (?, 'Test account', ?, 'bank', ?, '0', '2026-01-01', 0)",
    )
    .bind(id)
    .bind(institution)
    .bind(unit_id)
    .execute(pool)
    .await
    .expect("the Account is written");
    id
}

/// One stored Transaction with a single Split.
pub(crate) struct OneSplit {
    pub(crate) account_id: lib_core::RowID,
    pub(crate) category_id: lib_core::RowID,
    pub(crate) payee_id: Option<lib_core::RowID>,
    pub(crate) amount: &'static str,
    pub(crate) date: chrono::NaiveDate,
}

impl OneSplit {
    pub(crate) fn new(
        account_id: lib_core::RowID,
        category_id: lib_core::RowID,
        amount: &'static str,
        date: chrono::NaiveDate,
    ) -> Self {
        Self {
            account_id,
            category_id,
            payee_id: None,
            amount,
            date,
        }
    }

    pub(crate) async fn insert(self, pool: &SqlitePool) {
        let id = lib_core::RowID::new();
        sqlx::query("INSERT INTO transactions (id, date, account_id) VALUES (?, ?, ?)")
            .bind(id)
            .bind(self.date)
            .bind(self.account_id)
            .execute(pool)
            .await
            .expect("the Transaction is written");
        sqlx::query(
            "INSERT INTO splits (transaction_id, position, amount, category_id, payee_id)
             VALUES (?, 0, ?, ?, ?)",
        )
        .bind(id)
        .bind(self.amount)
        .bind(self.category_id)
        .bind(self.payee_id)
        .execute(pool)
        .await
        .expect("the Split is written");
    }
}

/// `lib-transactions`' read ports as the Desktop's Transactions page reads them: the Accounts,
/// Categories, Payees, Tags and Units adapters loaded on `pending`'s file, behind
/// [`crate::adapter::store::StoredTransactionReads`] (#998).
pub(crate) fn transaction_reads(
    pending: PendingWrites,
) -> crate::adapter::store::StoredTransactionReads {
    use std::cell::RefCell;
    use std::rc::Rc;

    crate::adapter::store::StoredTransactionReads {
        accounts: Rc::new(RefCell::new(
            crate::AccountsAdapter::load(pending.clone()).expect("the Accounts load"),
        )),
        categories: Rc::new(RefCell::new(
            crate::CategoriesAdapter::load(pending.clone()).expect("the Categories load"),
        )),
        payees: Rc::new(RefCell::new(
            crate::PayeesAdapter::load(pending.clone()).expect("the Payees load"),
        )),
        tags: Rc::new(RefCell::new(
            crate::TagsAdapter::load(pending.clone()).expect("the Tags load"),
        )),
        // The Units of a file with none stored are none, which only the Units check reads.
        units: match crate::UnitsAdapter::load(pending) {
            Ok(units) => Rc::new(RefCell::new(units)),
            Err(_) => Rc::new(RefCell::new(lib_units::fake::InMemoryPorts::sample(
                chrono::Utc::now(),
            ))),
        },
    }
}

/// The instant the tests stamp the sample Units with, fixed so no test reads the wall clock.
/// Units are not on the date seam yet (#1669), so it is a `chrono` value.
pub(crate) fn fixed_now() -> chrono::DateTime<chrono::Utc> {
    lib_core::Timestamp::at(
        lib_core::Date::ymd(2026, 9, 19),
        lib_core::TimeOfDay::MIDNIGHT,
    )
    .into()
}
