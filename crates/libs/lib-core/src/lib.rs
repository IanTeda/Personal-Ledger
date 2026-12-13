//! # Domain Types Module
//!
//! This module contains the core domain types and business logic abstractions
//! for the Personal Ledger backend. Domain types represent the fundamental
//! business concepts and enforce invariants at the type level.
//!
//! The domain layer is independent of external frameworks and focuses on
//! expressing business rules clearly and safely using Rust's type system.
//!
//! ## Available Types
//!
//! - [`CategoryTypes`] - Classification types for financial transactions
//! - [`RowID`] - Time-ordered UUID v7 identifiers for database rows
//! - [`UrlSlug`] - URL-safe identifiers for web-friendly resource names
//! - [`HexColor`] - Validated hexadecimal RGB colour representation
//!
//! ## Design Principles
//!
//! - **Type Safety**: Use newtypes to prevent mixing of different ID types
//! - **Validation**: Enforce business rules at construction time
//! - **Immutability**: Domain objects are immutable after creation
//! - **Serialisation**: All types support JSON serialisation for API responses
//!
//! ## Note
//!
//! This domain layer is designed for SQLite-backed persistence and does not reference Postgres or other database engines. All type mappings and invariants are implemented for SQLite compatibility.

/// Unified error and result types for the domain layer.
mod error;
pub use error::{Error, Result};

/// Database row identifier type using time-ordered UUID v7.
///
/// [`RowID`] provides unique, sortable identifiers that maintain chronological
/// ordering while ensuring global uniqueness across distributed systems.
/// RowIDs are naturally ordered by creation time and prevent accidental
/// mixing with other identifier types.
mod row_id;
pub use row_id::{RowID, RowIDError};

/// The Ledger's ids (ADR-0040): a [`RowID`] newtype per kind of row, so one domain's id can't be
/// passed where another's is wanted.
mod ids;
pub use ids::{
    AccountId, AreaId, BillPlanId, BillScheduleEntryId, BudgetId, CategoryId, DocumentId,
    DocumentTypeId, InstitutionId, ItemId, LocationId, PayeeId, PriceSourceId, TagId,
    TransactionId, UnitId,
};

/// The shared read values (`…Ref`): a row of one domain as the modules that don't own it read it.
mod account_ref;
pub use account_ref::AccountRef;
mod category_ref;
mod payee_ref;
mod unit_ref;
pub use category_ref::CategoryRef;
pub use payee_ref::PayeeRef;
pub use unit_ref::UnitRef;

/// Tree order: the one walk every crate lists Categories by.
mod tree_order;
pub use tree_order::{TreeNode, tree_order, tree_order_indices};

/// Category types used for classifying financial transactions.
///
/// [`CategoryTypes`] represents the fundamental accounting categories
/// (assets, liabilities, income, expenses, equity) used to classify
/// and organise financial transactions in the personal ledger.
/// These categories follow the standard accounting equation and provide
/// type-safe classification for all financial operations.
mod category_types;
pub use category_types::{CategoryTypes, CategoryTypesError};

/// The fixed grouping a Unit carries (Currency, Crypto, Equity, Fixed Income, Commodity, Custom).
///
/// [`UnitKind`] groups Units and matches them to Price Sources; Personal Ledger does not convert
/// between Units in V1, so no kind is treated specially in any calculation.
mod unit_kind;
pub use unit_kind::{UnitKind, UnitKindError};

/// The fixed classification an Account carries (Cash, Bank, Credit Card, Investment, Loan).
mod account_type;
pub use account_type::{AccountType, AccountTypeError};

/// Exact-decimal money amounts (never `f64`), stored as text in SQLite -- `sqlx`'s own
/// `bigdecimal` feature only covers Postgres' native `NUMERIC` type.
mod money;
pub use money::{Money, MoneyError};

/// Where a Transaction sits in the reconciliation workflow (Open, Cleared, Reconciled).
mod transaction_status;
pub use transaction_status::{TransactionStatus, TransactionStatusError};

/// How often a Budget's limit recurs (Weekly, Monthly, Quarterly, Yearly), and how to
/// compute a period's calendar boundaries.
mod budget_period;
pub use budget_period::{BudgetPeriod, BudgetPeriodError};

/// URL-safe slug type for human-readable, SEO-friendly identifiers.
///
/// [`UrlSlug`] creates web-friendly identifiers from titles and names by
/// converting them to lowercase, alphanumeric strings with hyphens. Used
/// throughout the application for creating readable URLs and resource names
/// that are both user-friendly and search engine optimized.
mod url_slug;
pub use url_slug::{UrlSlug, UrlSlugError};

/// The key an AI Assistant's or a Custom Price Source's name is matched by, in the conf and the
/// Ledger alike (ADR-0076).
pub mod name_key;

/// Hexadecimal RGB colour type for validated colour values.
///
/// [`HexColor`] guarantees colours remain in canonical `#RRGGBB` format while
/// providing convenient access to individual RGB channels. Useful for
/// theming, categorisation, and any feature that requires precise colour
/// handling across the application.
mod hex_color;
pub use hex_color::{HexColor, HexColorError};

/// How a Client displays dates -- a nullable Preference (ADR-0021): a fixed set of styles
/// (short, medium, long, ISO) layered over the Locale's default, rather than a strftime string.
mod date_style;
pub use date_style::{DateStyle, DateStyleError};

/// Hybrid Logical Clock timestamp type used for Change Set conflict resolution.
///
/// [`HybridLogicalClock`] pairs physical time with a monotonic logical counter, and
/// [`HlcClock`] mints strictly increasing values of it for one Client or the Sync
/// Server -- see [ADR-0009](https://github.com/IanTeda/Personal-Ledger/blob/feasibility/docs/adr/0009-lww-sqlite-change-set-log.md).
mod hybrid_logical_clock;
pub use hybrid_logical_clock::{HlcClock, HybridLogicalClock, HybridLogicalClockError};

mod calendar_period;
pub use calendar_period::Period;

/// The Ledger's own Preferences (ADR-0061): its name, its Owner and its Financial year start.
mod ledger_preferences;
pub use ledger_preferences::{
    FinancialYearStart, FinancialYearStartError, LedgerName, LedgerNameError, Owner,
};

/// The app's date and time types, opaque newtypes over the date library (ADR-0066), so no other
/// crate names it.
pub mod time;
pub use time::{Date, Elapsed, LocalDateTime, TimeOfDay, TimeParseError, Timestamp};

/// Where a Client reads the calendar day from: the local date, or a test's settable day.
mod clock;
pub use clock::{Clock, SettableDay};

mod total;
pub use total::Total;

/// Which Ledger file a Client opens as it starts: the On start Preference, the Last Ledger and
/// its resolver.
mod on_start;
pub use on_start::{LastLedger, OnStart};

/// The View a Client lands on as it starts: the Start view setting and its resolver.
mod start_view;
pub use start_view::StartView;

/// How a table's rows are spaced and how a status is marked: Row density and Status glyphs,
/// Configuration both Clients read from the same `[Display]` keys (ADR-0057).
mod display;
pub use display::{RowDensity, StatusGlyphs};

/// Which Colour Variant to draw: the `colour_appearance` Configuration, re-exported by
/// `lib-colour-theme`.
mod colour_appearance;
pub use colour_appearance::ColourAppearance;

/// The tracing level Configuration sets, re-exported by `lib-tracing`.
mod levels;
pub use levels::{Levels, ParseLevelError};

/// The Configuration key catalogue Settings writes (ADR-0058): its keys, their sections and typed
/// values, shared by `lib-config` and `lib-settings`.
pub mod configuration;

/// The `[keybindings]` payload, re-exported from `configuration` (ADR-0058).
mod key_binding_config;
