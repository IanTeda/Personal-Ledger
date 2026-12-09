//! The `lib-database` adapters: each implements one VIPER module's ports over its tables,
//! holding the rows in memory and saving through the shared [`Writer`](crate::writer::Writer)
//! (ADR-0046).

pub mod account_deletion;
pub mod accounts;
pub mod assistant_permissions;
pub mod bill_payments;
pub mod bills;
pub mod budgets;
pub mod categories;
pub mod category_deletion;
pub mod category_rows;
pub mod documents;
pub mod fake_fails;
pub mod institutions;
pub mod inventory;
pub mod ledger;
pub mod ledger_creation;
pub mod ordered;
pub mod payees;
pub mod price_source_keys;
pub mod settings;
pub mod tag_removal;
pub mod tags;
pub mod transaction_import;
pub mod transactions;
pub mod unit_deletion;
pub mod units;

/// What the Clients hold each module's ports by: an adapter, or the module's in-memory fakes.
pub mod store;
