//! The one writer thread every domain adapter saves through (ADR-0046). It owns a current-thread
//! `tokio` runtime and a one-connection pool, so the Clients' synchronous ports never wait on
//! `sqlx` and writes from every domain land in the order they were sent.
//!
//! Every adapter's changes from one Interactor call are sent as one [`Batch`]
//! ([`PendingWrites`](crate::commit::PendingWrites) gathers them), run in one transaction with
//! foreign keys on. When a batch fails, the writer drops every write queued behind it, since each
//! was made on top of memory that no longer matches the file, and reports a [`WriteFailure`] on
//! the channel [`Writer::spawn`] returns. The bin listens there and has each named domain's
//! adapter reload.
//!
//! [`Writer::run`] also queues blocking work, such as an adapter's load, behind the writes already
//! sent, so a reload sees every write before it.
//!
//! A Client starts its writer with [`Writer::open_ledger`], which also brings the file's schema up
//! to date, and [`Writer::flush`]es it before exiting so the last writes aren't lost with the
//! thread.

use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::mpsc;
use std::thread;

use sqlx::migrate::{MigrateError, Migrator};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{SqliteConnection, SqlitePool};
use tokio::runtime::{Handle, Runtime};

use crate::{Error, Result};

/// The Client Ledger's schema, which [`Writer::open_ledger`] applies.
static CLIENT_MIGRATIONS: Migrator = sqlx::migrate!("./migrations/client");

/// A boxed future a [`Batch`] or a [`Writer::run`] job returns.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// A part of the Ledger a write can touch: what a change belongs to, so a failure can name the
/// adapters that must reload, and what a [`Committed`](crate::Committed) names, so a Client tells
/// the readers of each domain an input changed. The one `Domain` both Clients name domains by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Domain {
    Units,
    Institutions,
    Accounts,
    Categories,
    Tags,
    Payees,
    Transactions,
    Bills,
    Budgets,
    Inventory,
    Documents,
    /// The Document Types, kept in the Documents store but announced on their own, so the Document
    /// Types page hears only their writes.
    DocumentTypes,
    /// The Ledger's own Preferences, its name, Owner and Financial year start (ADR-0061). The
    /// base Unit beside them on the `ledger` row is the Units'.
    Ledger,
    /// The Ledger's Assistant Permissions (ADR-0076): what each Assistant, by name, may do with it.
    AssistantPermissions,
    /// The test-only second adapter, which proves one commit spans domains.
    #[cfg(test)]
    Test,
}

/// One port write, saved inside its batch's transaction.
pub trait Change: Send + 'static {
    /// The domain whose adapter holds the row in memory, so must reload if the write is lost.
    fn domain(&self) -> Domain;

    /// The domain whose rows the file's `ON DELETE CASCADE` changes when this write lands, so its
    /// adapter reloads after the commit (ADR-0046's 2026-11-02 amendment). Only a delete of a row
    /// another table cascades from has them.
    fn cascades_to(&self) -> &'static [Domain] {
        &[]
    }

    /// Runs the write on `conn`, which is inside the batch's transaction.
    fn apply<'c>(self: Box<Self>, conn: &'c mut SqliteConnection) -> BoxFuture<'c, Result<()>>;
}

/// A row whose delete the file's `ON DELETE CASCADE` carries into other domains' rows, by its id:
/// the one home of the rules "deleting an X takes rows in Y" (#1276). A [`Change::cascades_to`]
/// returns [`Deleted::cascades_to`], and the History recorder asks the store of each domain it
/// names what the delete takes there, so the commit reloads what the recorder recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Deleted {
    Transaction(lib_core::TransactionId),
    Account(lib_core::AccountId),
    Payee(lib_core::PayeeId),
    Item(lib_core::ItemId),
    /// A Location takes its Items, so it reaches what each Item's delete does. Its own delete has
    /// no Link: the Inventory's recorder takes each of its Items as an [`Deleted::Item`].
    Location(lib_core::LocationId),
}

impl Deleted {
    /// The domains whose rows the delete takes in the file.
    pub(crate) fn cascades_to(self) -> &'static [Domain] {
        match self {
            // The Document Links to the Account, and its place in the Budgets that count it.
            Self::Account(_) => &[Domain::Documents, Domain::Budgets],
            // The Document Links to the row, or, for a Location, to each of its Items.
            Self::Transaction(_) | Self::Payee(_) | Self::Item(_) | Self::Location(_) => {
                &[Domain::Documents]
            }
        }
    }

    /// The Document Link naming the deleted row, which every Document holding it loses; `None` for
    /// a Location, which no Document names.
    pub(crate) fn link(self) -> Option<lib_documents::DocumentLink> {
        use lib_documents::DocumentLink;
        Some(match self {
            Self::Transaction(id) => DocumentLink::Transaction(id),
            Self::Account(id) => DocumentLink::Account(id),
            Self::Payee(id) => DocumentLink::Payee(id),
            Self::Item(id) => DocumentLink::InventoryItem(id),
            Self::Location(_) => return None,
        })
    }

    /// The Account whose place in the Budgets that count it the delete takes.
    pub(crate) fn account(self) -> Option<lib_core::AccountId> {
        match self {
            Self::Account(id) => Some(id),
            Self::Transaction(_) | Self::Payee(_) | Self::Item(_) | Self::Location(_) => None,
        }
    }
}

/// One Interactor call's changes, from every adapter, applied in the order they were made in one
/// transaction: all of them land or none do.
pub struct Batch(Vec<Box<dyn Change>>);

impl Batch {
    pub fn new(changes: Vec<Box<dyn Change>>) -> Self {
        Self(changes)
    }

    /// Each domain the changes belong to, once, in the order first written.
    pub fn domains(&self) -> Vec<Domain> {
        let mut domains = Vec::new();
        self.add_domains_to(&mut domains);
        domains
    }

    /// Each domain a cascade of the batch's deletes changes, once, in the order first written.
    pub fn cascades(&self) -> Vec<Domain> {
        let mut domains = Vec::new();
        for &domain in self.0.iter().flat_map(|change| change.cascades_to()) {
            if !domains.contains(&domain) {
                domains.push(domain);
            }
        }
        domains
    }

    /// Adds each of the batch's domains not already in `domains`, keeping their order.
    fn add_domains_to(&self, domains: &mut Vec<Domain>) {
        for change in &self.0 {
            if !domains.contains(&change.domain()) {
                domains.push(change.domain());
            }
        }
    }
}

/// A failed batch, with every domain whose writes were lost: the failed batch's and those of
/// the batches dropped behind it. Each of their adapters holds memory the file doesn't.
#[derive(Debug)]
pub struct WriteFailure {
    pub domains: Vec<Domain>,
    pub error: Error,
}

/// Blocking work queued with [`Writer::run`], which sends its own result back.
type RunJob = Box<dyn FnOnce(&Runtime, &SqlitePool) + Send>;

enum Job {
    /// A batch and the span it was sent from, so a failure logs under the call that made it.
    Write(Batch, tracing::Span),
    Run(RunJob),
}

/// A handle on the writer thread, cloned into each adapter. The thread stops once every handle is
/// dropped.
#[derive(Clone)]
pub struct Writer {
    jobs: Jobs,
}

/// Where a [`Writer`]'s jobs run.
#[derive(Clone)]
enum Jobs {
    /// On the writer thread, in the order sent.
    Thread(mpsc::Sender<Job>),
    /// On the caller's own thread, through a pool another runtime owns: the Assistants' read-only
    /// snapshot (ADR-0068), which loads its stores on a blocking task, so a call costs no thread or
    /// runtime of its own.
    Pool { pool: SqlitePool, runtime: Handle },
}

impl Writer {
    /// Starts the writer on the database `options` names, blocking until it is connected.
    /// Migrations are the caller's: the writer only reads and writes rows.
    ///
    /// # Errors
    /// Returns [`Error::Io`] if the thread or its runtime can't start, [`Error::Sqlx`] if the
    /// database can't be opened, or [`Error::WriterStopped`] if the thread stops while opening.
    pub fn spawn(options: SqliteConnectOptions) -> Result<(Self, mpsc::Receiver<WriteFailure>)> {
        #[cfg(test)]
        spawns::record(options.get_filename());
        let (jobs, job_queue) = mpsc::channel();
        let (failures, failure_reports) = mpsc::channel();
        let (opened, open_result) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("ledger-writer".into())
            .spawn(move || {
                let started = open(options);
                let (runtime, pool) = match started {
                    Ok(started) => {
                        let _ = opened.send(Ok(()));
                        started
                    }
                    Err(error) => {
                        let _ = opened.send(Err(error));
                        return;
                    }
                };
                serve(&runtime, &pool, &job_queue, &failures);
                runtime.block_on(pool.close());
            })?;
        open_result.recv().map_err(|_| Error::WriterStopped)??;
        Ok((
            Self {
                jobs: Jobs::Thread(jobs),
            },
            failure_reports,
        ))
    }

    /// A writer that runs each job on the calling thread, through `pool` on `runtime`, which owns
    /// it. Call its methods only off `runtime`'s workers, such as in a blocking task, since each
    /// blocks on the job. Nothing orders its jobs: it is for reads, where a write that strays in
    /// lands at once, or fails in SQLite on a read-only pool, logged.
    pub(crate) fn over(pool: SqlitePool, runtime: Handle) -> Self {
        Self {
            jobs: Jobs::Pool { pool, runtime },
        }
    }

    /// Starts the writer on the Client Ledger file at `path`, creating the file and its directory
    /// if missing, and runs the Client migrations on it, blocking until both are done.
    ///
    /// # Errors
    /// Returns [`Error::Io`] if the directory can't be made, the errors of [`Self::spawn`] if the
    /// file can't be opened, or [`Error::Migration`] if the schema can't be brought up to date.
    #[tracing::instrument(name = "Open the Ledger", level = "debug", err)]
    pub fn open_ledger(path: &Path) -> Result<(Self, mpsc::Receiver<WriteFailure>)> {
        if let Some(directory) = path.parent() {
            std::fs::create_dir_all(directory)?;
        }
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true);
        let (writer, failures) = Self::spawn(options)?;
        writer.run(|pool| async move {
            // A Ledger file records its migrations; tables without that record are another app's
            // database, which migrating would change for good. A new, empty file has neither.
            let (tables, migrated): (i64, i64) = sqlx::query_as(
                "SELECT COUNT(*), COUNT(*) FILTER (WHERE name = '_sqlx_migrations') \
                 FROM sqlite_master WHERE type = 'table'",
            )
            .fetch_one(&pool)
            .await?;
            if tables > 0 && migrated == 0 {
                return Err(Error::NotALedger);
            }
            CLIENT_MIGRATIONS
                .run(&pool)
                .await
                .map_err(|error| match error {
                    // The file's applied migrations are not this build's: edited in place, or newer.
                    MigrateError::VersionMismatch(_) | MigrateError::VersionMissing(_) => {
                        Error::LedgerOutOfDate(error)
                    }
                    other => Error::Migration(other),
                })
        })?;
        Ok((writer, failures))
    }

    /// Blocks until every write already sent has landed or failed. The thread dies with the
    /// process, so a Client calls this before exiting.
    ///
    /// # Errors
    /// Returns [`Error::WriterStopped`] if the thread has stopped.
    pub fn flush(&self) -> Result<()> {
        self.run(|_| async { Ok(()) })
    }

    /// Closes the file's connection once every write already sent has landed, blocking until it
    /// is released, so the file can be removed or opened afresh with nothing of this writer left
    /// on it. Nothing more can be saved or loaded through this writer.
    ///
    /// # Errors
    /// Returns [`Error::WriterStopped`] if the thread has stopped.
    pub fn close(&self) -> Result<()> {
        self.run(|pool| async move {
            pool.close().await;
            Ok(())
        })
    }

    /// Queues `batch` behind every write already sent. Never waits: a failure is reported on the
    /// failure channel.
    pub fn write(&self, batch: Batch) {
        let domains = batch.domains();
        match &self.jobs {
            Jobs::Thread(jobs) => {
                if jobs
                    .send(Job::Write(batch, tracing::Span::current()))
                    .is_err()
                {
                    tracing::error!(?domains, "The writer thread has stopped; a write was lost");
                }
            }
            Jobs::Pool { pool, runtime } => {
                if let Err(error) = runtime.block_on(apply(pool, batch)) {
                    tracing::error!(?domains, %error, "A write failed");
                }
            }
        }
    }

    /// Runs `job` on the writer thread after every write already sent, blocking until it returns.
    /// Never call it from inside a batch or another job, which would wait on itself.
    ///
    /// # Errors
    /// Returns `job`'s error, or [`Error::WriterStopped`] if the thread has stopped.
    pub fn run<T, F, Fut>(&self, job: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(SqlitePool) -> Fut + Send + 'static,
        Fut: Future<Output = Result<T>>,
    {
        let jobs = match &self.jobs {
            Jobs::Thread(jobs) => jobs,
            Jobs::Pool { pool, runtime } => return runtime.block_on(job(pool.clone())),
        };
        let (reply, result) = mpsc::sync_channel(1);
        let job = Job::Run(Box::new(move |runtime, pool| {
            let _ = reply.send(runtime.block_on(job(pool.clone())));
        }));
        jobs.send(job).map_err(|_| Error::WriterStopped)?;
        result.recv().map_err(|_| Error::WriterStopped)?
    }
}

fn open(options: SqliteConnectOptions) -> Result<(Runtime, SqlitePool)> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let pool = runtime.block_on(
        SqlitePoolOptions::new()
            // One connection, so one writer, and no idle timer to outlive the runtime.
            .max_connections(1)
            .idle_timeout(None)
            .max_lifetime(None)
            .connect_with(options.foreign_keys(true)),
    )?;
    Ok((runtime, pool))
}

fn serve(
    runtime: &Runtime,
    pool: &SqlitePool,
    jobs: &mpsc::Receiver<Job>,
    failures: &mpsc::Sender<WriteFailure>,
) {
    while let Ok(job) = jobs.recv() {
        let (batch, sender) = match job {
            Job::Run(job) => {
                job(runtime, pool);
                continue;
            }
            Job::Write(batch, sender) => (batch, sender),
        };
        let mut domains = batch.domains();
        let span = tracing::debug_span!(parent: &sender, "Apply a write", ?domains);
        let _entered = span.enter();
        let Err(error) = runtime.block_on(apply(pool, batch)) else {
            continue;
        };
        tracing::error!(?domains, %error, "A write failed; dropping the writes queued behind it");
        let mut waiting = Vec::new();
        while let Ok(job) = jobs.try_recv() {
            match job {
                Job::Run(job) => waiting.push(job),
                Job::Write(dropped, _) => dropped.add_domains_to(&mut domains),
            }
        }
        // Reported before the waiting jobs run, so whoever they answer can already see it.
        let _ = failures.send(WriteFailure { domains, error });
        // Waiting jobs still run: an adapter's reload may already be among them.
        for job in waiting {
            job(runtime, pool);
        }
    }
}

async fn apply(pool: &SqlitePool, batch: Batch) -> Result<()> {
    let mut transaction = pool.begin().await?;
    for change in batch.0 {
        change.apply(&mut transaction).await?;
    }
    transaction.commit().await?;
    Ok(())
}

/// Every file a writer thread was started on, so a test can tell how many threads a path cost
/// while other tests start their own.
#[cfg(test)]
pub(crate) mod spawns {
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, PoisonError};

    static SPAWNED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

    pub(super) fn record(path: &Path) {
        SPAWNED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(path.to_path_buf());
    }

    /// How many writer threads have started on the file at `path`.
    pub(crate) fn on(path: &Path) -> usize {
        SPAWNED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|spawned| spawned.as_path() == path)
            .count()
    }
}

/// A change that holds the writer until the test lets it go, so later writes queue behind it.
#[cfg(test)]
pub(crate) struct Gate(pub(crate) mpsc::Receiver<()>);

#[cfg(test)]
impl Gate {
    /// A batch of the gate alone, and the sender that lets it go.
    pub(crate) fn batch() -> (Batch, mpsc::Sender<()>) {
        let (release, gate) = mpsc::channel();
        (Batch::new(vec![Box::new(Self(gate))]), release)
    }
}

#[cfg(test)]
impl Change for Gate {
    fn domain(&self) -> Domain {
        Domain::Units
    }

    fn apply<'c>(self: Box<Self>, _conn: &'c mut SqliteConnection) -> BoxFuture<'c, Result<()>> {
        Box::pin(async move {
            let _ = self.0.recv();
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    /// A change that runs one SQL statement and records that it ran.
    struct Statement {
        sql: &'static str,
        ran: Arc<Mutex<Vec<&'static str>>>,
    }

    impl Statement {
        fn batch(sql: &'static str, ran: &Arc<Mutex<Vec<&'static str>>>) -> Batch {
            Batch::new(vec![Box::new(Self {
                sql,
                ran: ran.clone(),
            })])
        }
    }

    impl Change for Statement {
        fn domain(&self) -> Domain {
            Domain::Units
        }

        fn apply<'c>(self: Box<Self>, conn: &'c mut SqliteConnection) -> BoxFuture<'c, Result<()>> {
            Box::pin(async move {
                sqlx::query(self.sql).execute(&mut *conn).await?;
                self.ran.lock().expect("not poisoned").push(self.sql);
                Ok(())
            })
        }
    }

    #[sqlx::test(migrations = false)]
    async fn writes_land_in_order_and_a_run_sees_them(
        _: SqlitePoolOptions,
        options: SqliteConnectOptions,
    ) {
        let (writer, failures) = Writer::spawn(options).unwrap();
        let ran = Arc::new(Mutex::new(Vec::new()));
        for sql in [
            "CREATE TABLE notes (body TEXT NOT NULL)",
            "INSERT INTO notes VALUES ('first')",
            "INSERT INTO notes VALUES ('second')",
        ] {
            writer.write(Statement::batch(sql, &ran));
        }

        let bodies: Vec<String> = writer
            .run(|pool| async move {
                Ok(sqlx::query_scalar("SELECT body FROM notes ORDER BY rowid")
                    .fetch_all(&pool)
                    .await?)
            })
            .unwrap();

        assert_eq!(bodies, ["first", "second"]);
        assert_eq!(ran.lock().unwrap().len(), 3);
        assert!(failures.try_recv().is_err());
    }

    #[sqlx::test(migrations = false)]
    async fn a_failed_write_drops_the_writes_queued_behind_it_and_reports(
        _: SqlitePoolOptions,
        options: SqliteConnectOptions,
    ) {
        let (writer, failures) = Writer::spawn(options).unwrap();
        let ran = Arc::new(Mutex::new(Vec::new()));
        let write = |sql| writer.write(Statement::batch(sql, &ran));
        write("CREATE TABLE notes (body TEXT NOT NULL)");
        let (gate, release) = Gate::batch();
        writer.write(gate);
        write("INSERT INTO notes VALUES (NULL)");
        write("INSERT INTO notes VALUES ('queued')");
        release.send(()).unwrap();

        let failure = failures.recv().unwrap();
        write("INSERT INTO notes VALUES ('after')");
        let notes: i64 = writer
            .run(|pool| async move {
                Ok(sqlx::query_scalar("SELECT COUNT(*) FROM notes")
                    .fetch_one(&pool)
                    .await?)
            })
            .unwrap();

        assert_eq!(failure.domains, [Domain::Units]);
        assert!(matches!(failure.error, Error::Sqlx(_)));
        assert_eq!(notes, 1, "only the write after the failure");
        assert!(failures.try_recv().is_err());
    }

    #[sqlx::test(migrations = false)]
    async fn flush_returns_once_the_writes_already_sent_have_landed(
        _: SqlitePoolOptions,
        options: SqliteConnectOptions,
    ) {
        let (writer, _failures) = Writer::spawn(options).unwrap();
        let ran = Arc::new(Mutex::new(Vec::new()));
        let (gate, release) = Gate::batch();
        writer.write(gate);
        writer.write(Statement::batch(
            "CREATE TABLE notes (body TEXT NOT NULL)",
            &ran,
        ));
        release.send(()).unwrap();

        writer.flush().unwrap();

        assert_eq!(ran.lock().unwrap().len(), 1);
    }

    #[test]
    fn opening_a_file_whose_migrations_were_edited_says_it_is_out_of_date() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ledger.pldb");
        let (writer, _failures) = Writer::open_ledger(&path).unwrap();
        writer
            .run(|pool| async move {
                sqlx::query("UPDATE _sqlx_migrations SET checksum = x'00' WHERE version = (SELECT MIN(version) FROM _sqlx_migrations)")
                    .execute(&pool)
                    .await?;
                Ok(())
            })
            .unwrap();
        drop(writer);

        let error = Writer::open_ledger(&path).err().expect("the file is stale");

        assert!(matches!(error, Error::LedgerOutOfDate(_)), "{error:?}");
        assert!(error.to_string().contains("start a new Ledger file"));
        assert!(!error.is_ledger_from_newer_build());
    }

    #[test]
    fn opening_a_file_with_a_migration_this_build_lacks_says_a_newer_build_made_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ledger.pldb");
        let (writer, _failures) = Writer::open_ledger(&path).unwrap();
        writer
            .run(|pool| async move {
                sqlx::query(
                    "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time) \
                     VALUES (99999999999999, 'from a newer build', TRUE, x'00', 0)",
                )
                .execute(&pool)
                .await?;
                Ok(())
            })
            .unwrap();
        drop(writer);

        let error = Writer::open_ledger(&path)
            .err()
            .expect("a newer build made it");

        assert!(error.is_ledger_from_newer_build(), "{error:?}");
    }

    #[test]
    fn opening_another_apps_database_refuses_it_and_leaves_it_unmigrated() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("other.pldb");
        let options = SqliteConnectOptions::new()
            .filename(&path)
            .create_if_missing(true);
        let (writer, _failures) = Writer::spawn(options).unwrap();
        writer
            .run(|pool| async move {
                sqlx::query("CREATE TABLE notes (body TEXT NOT NULL)")
                    .execute(&pool)
                    .await?;
                Ok(())
            })
            .unwrap();
        drop(writer);

        let error = Writer::open_ledger(&path).err().expect("it isn't a Ledger");

        assert_eq!(error, Error::NotALedger);
        let options = SqliteConnectOptions::new().filename(&path);
        let (writer, _failures) = Writer::spawn(options).unwrap();
        let tables: i64 = writer
            .run(|pool| async move {
                Ok(
                    sqlx::query_scalar("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table'")
                        .fetch_one(&pool)
                        .await?,
                )
            })
            .unwrap();
        assert_eq!(tables, 1, "nothing was migrated into it");
    }

    #[test]
    fn opening_a_new_ledger_creates_the_file_and_migrates_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("ledger.pldb");

        let (writer, _failures) = Writer::open_ledger(&path).unwrap();
        let units: i64 = writer
            .run(|pool| async move {
                Ok(sqlx::query_scalar("SELECT COUNT(*) FROM units")
                    .fetch_one(&pool)
                    .await?)
            })
            .unwrap();

        assert!(path.is_file());
        assert_eq!(units, 0);
    }

    #[test]
    fn opening_a_ledger_whose_directory_is_a_file_is_an_error() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let path = file.path().join("ledger.pldb");

        assert!(matches!(
            Writer::open_ledger(&path).map(|_| ()),
            Err(Error::Io(_))
        ));
    }

    #[test]
    fn spawning_on_a_database_that_cannot_open_is_an_error() {
        let options = SqliteConnectOptions::new()
            .filename("/nonexistent-directory/ledger.db")
            .create_if_missing(false);
        assert!(matches!(
            Writer::spawn(options).map(|_| ()),
            Err(Error::Sqlx(_))
        ));
    }
}
