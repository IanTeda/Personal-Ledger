//! # Personal Ledger Database Library
//!
//! This crate provides the core database functionality for the Personal Ledger application,
//! offering a high-level, type-safe interface for SQLite database operations. It encapsulates
//! connection management, error handling, and data access patterns specific to financial
//! record keeping.
//!
//! ## Architecture Overview
//!
//! The library is structured around several key components:
//!
//! - **Connections** ([`DatabaseConnection`]): High-level connection pool management, built
//!   from a database URI -- a Client's `[General] file` or the Sync Server's
//!   `[Sync-Server] database_uri` (see `lib_config`); pool settings themselves are fixed
//!   (see `connection`'s `MAX_CONNECTIONS` etc)
//! - **Error Handling** ([`DatabaseError`], [`DatabaseResult`]): Domain-specific error types
//! - **Data Models**: Domain-specific types for financial entities ([`SyncUser`], [`ChangeSet`])
//!
//! ## Key Features
//!
//! - **SQLite Integration**: Built on SQLx for robust, async SQLite operations
//! - **Connection Pooling**: Fixed-size connection pool with automatic lifecycle management
//! - **Type Safety**: Strong typing for database operations and error handling
//! - **Async-First**: Non-blocking operations for high-performance applications
//! - **Health Monitoring**: Built-in connection health checks and validation

/// Currencies, cryptocurrencies, stocks, and other tradeable instruments Accounts and
/// Transactions are denominated in (CC-TUI-005).
pub mod units;
pub use units::Units;

/// What a per-entity totals report scopes its Transactions to: a Unit or an Account.
mod transaction_scope;
pub use transaction_scope::TransactionScope;

/// Who a Transaction's money moved to or from (CC-TUI-007), a first-class entity as of
/// ADR-0012.
pub mod payees;
pub use payees::Payees;

/// A Payee's former names, preserved by `Payees::rename` (ADR-0012).
pub mod payee_aliases;
pub use payee_aliases::PayeeAliases;

/// Point-in-time assertions of what an Account's Balance should be (FR.28-32, CC-TUI-013).
pub mod balance_checks;
pub use balance_checks::BalanceChecks;

/// The Sync Server's own auth user store (ADR-0010).
pub mod sync_users;
pub use sync_users::SyncUser;

/// The Sync Server's durable Change Set log (ADR-0009).
pub mod change_sets;
pub use change_sets::ChangeSet;

/// The per-domain adapters behind the VIPER modules' ports (ADR-0046).
pub mod adapter;
pub(crate) use adapter::account_deletion::AccountDeletionAdapter;
pub use adapter::accounts::AccountsAdapter;
pub use adapter::assistant_permissions::{
    AssistantPermissionsAdapter, InMemoryPermissionRows, StoredPermission,
};
pub(crate) use adapter::bill_payments::BillPaymentsAdapter;
pub use adapter::bills::BillsAdapter;
pub use adapter::budgets::BudgetsAdapter;
pub use adapter::categories::CategoriesAdapter;
pub(crate) use adapter::category_deletion::CategoryDeletionAdapter;
pub(crate) use adapter::category_rows::StoredCategoryRows;
pub use adapter::documents::DocumentsAdapter;
pub use adapter::fake_fails::{FailArm, FakeFails};
pub use adapter::institutions::InstitutionsAdapter;
pub use adapter::inventory::InventoryAdapter;
pub use adapter::ledger::{LedgerAdapter, LedgerRow};
// Public, unlike the Ledger-bound adapters: it runs before any Ledger is open, so a Client's
// composition root builds it rather than taking it from `LedgerPorts` (#1212).
pub use adapter::ledger_creation::{LedgerCreationAdapter, remove_ledger_files};
pub use adapter::payees::PayeesAdapter;
pub use adapter::price_source_keys::{
    ApiKeySecret, InMemorySealedKeys, PriceSourceKeysAdapter, PriceSourceKeysStore, SealedKey,
};
pub(crate) use adapter::settings::{ApiKeysAdapter, LedgerPreferencesAdapter, StoredSettingsReads};
pub use adapter::store::{
    AccountsStore, AssistantPermissionsStore, BillsStore, BudgetsStore, CategoriesStore,
    CountingCommit, DocumentsStore, FakeStores, InstitutionsStore, InventoryStore, LedgerStore,
    PayeesStore, Recorded, SharedAccountsStore, SharedAssistantPermissionsStore, SharedBillsStore,
    SharedBudgetsStore, SharedCategoriesStore, SharedDocumentsStore, SharedInstitutionsStore,
    SharedInventoryStore, SharedLedgerStore, SharedPayeesStore, SharedPriceSourceKeysStore,
    SharedStores, SharedTagsStore, SharedTransactionsStore, SharedUnitsStore, TagsStore,
    TransactionsStore, UnitsStore,
};
pub(crate) use adapter::tag_removal::TagRemovalAdapter;
pub use adapter::tags::TagsAdapter;
pub(crate) use adapter::transaction_import::TransactionImportAdapter;
pub use adapter::transactions::{TaggedSplit, TransactionsAdapter};
pub(crate) use adapter::unit_deletion::UnitDeletionAdapter;
pub use adapter::units::UnitsAdapter;

/// A Client's Ledger file, opened at start-up with its adapters and the writer, and the
/// [`Stores`] its Shell is built on.
pub mod storage;
pub use storage::{SharedLedger, Storage, StoreParts, Stores, open_storage};

/// What a Client holds a Ledger by: [`LedgerPorts`], each domain's `Stored<Domain>Ports` and the
/// cross-domain adapters over the shared stores. Its module doc states the invariant that keeps
/// every `Rc` pointing down a layer, so no build order guards against a cycle.
pub mod ports;

/// Where a `Stored*` bundle takes its stores from: the stores a Client holds, or each loaded from
/// the file (#1796).
mod store_source;
#[cfg(test)]
pub(crate) use store_source::Fallible;
pub(crate) use store_source::{LoadOnce, StoreSource};

/// The `std::fs` adapter for `lib_shell`'s `LedgerFolders` port, shared by both Clients.
pub mod ledger_folders;
// Public for the same reason as `LedgerCreationAdapter`: the file explorer browses with no Ledger
// open (#1212).
pub use ledger_folders::FsLedgerFolders;
pub use ports::LedgerPorts;

/// Every domain's Assistant Tools, each bound to a per-call read-only load of its domain's stores, as
/// one list for the MCP server and the AI assistants page (ADR-0071).
pub mod assistant;
pub use assistant::AssistantTools;

/// The Sample Ledger, one fixed Ledger for development and tests, and the dev seed that writes it.
pub mod seed;

/// The writes every adapter makes in one Interactor call, committed together (ADR-0046).
pub mod commit;
pub use commit::{Commit, Committed, InMemoryCommit, PendingWrites, Written};

/// What undoes and redoes one input's Ledger change: the row images the stores record (#1247).
pub mod reversal;
pub use reversal::{Image, Journal, LedgerReversal, RowImage};

/// The one writer thread every adapter saves through (ADR-0046).
pub mod writer;
pub use writer::{Domain, WriteFailure, Writer};

/// Test-only rows for the readers that total Transactions, and the factory `lib-transactions`' read
/// checks run the adapters on.
#[cfg(test)]
mod test_support;

/// A Ledger file's cross-domain writes read back after a reopen.
#[cfg(test)]
mod restart_tests;

/// Crate error type for all database operations.
mod error;
pub use error::{Error, Result};

mod connection;
/// Database connection management and pool handling.
///
/// Provides high-level access to SQLite connection pools with automatic lifecycle
/// management, health monitoring, and resource safety. The `DatabaseConnection`
/// struct wraps SQLx's connection pool with domain-specific error handling and
/// configuration.
///
/// ## Key Features
///
/// - Connection pool creation with configurable settings
/// - Health check functionality for connection validation
/// - Safe access to underlying SQLx pools
/// - Ownership transfer capabilities
///
/// See [`connection`] module for detailed API documentation and unit tests.
pub use connection::DatabaseConnection;
