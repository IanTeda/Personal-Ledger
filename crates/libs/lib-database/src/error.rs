//! # Database Error Types
//!
//! This module defines the `DatabaseError` enum, which standardises error handling for
//! all database-related operations in the Personal Ledger backend. It wraps connection,
//! migration, SQLx, and other database errors, and provides variants for validation and
//! generic database failures.
//!
//! ## Error Variants
//!
//! - `CategoryBuilder`: Errors that occur during category building operations
//! - `Connection`: Database connection failures (invalid config, unreachable server, etc.)
//! - `Sqlx`: Errors from the `sqlx` crate (query, pool, etc.)
//! - `Migration`: Errors from running migrations
//! - `Validation`: Domain validation errors (constraint violations, etc.)
//! - `NotFound`: Resource not found errors
//! - `Generic`: Catch-all for miscellaneous DB errors
//!
//! ## Usage
//!
//! All database service functions should return `Result<T, DatabaseError>` for consistent error propagation.
//!
//! ## Integration
//!
//! Errors are convertible to `LedgerError` for unified error handling across the backend.
//!
//! ## Security
//!
//! Error messages do not include sensitive information such as passwords or personal data.
//! Ensure that when logging errors, sensitive details are redacted.
//!
//! ## Performance
//!
//! Error construction is lightweight, but avoid creating errors in hot paths. Use error variants
//! efficiently to minimise allocations.

/// Result alias for this crate's [`Error`].
pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(thiserror::Error, Debug)]
/// Errors produced during database operations.
///
/// This enum wraps errors from the underlying database operations and adds
/// domain-specific validation variants for database-related failures.
pub enum Error {
    /// Category Builder Error
    ///
    /// Occurs when constructing a category fails due to invalid input or missing required fields.
    /// This is typically used in builder patterns for category creation.
    #[error("Error building category: {0}")]
    CategoryBuilder(String),

    /// Change Set Builder Error
    ///
    /// Occurs when constructing a Change Set fails due to invalid input or missing
    /// required fields.
    #[error("Error building Change Set: {0}")]
    ChangeSetBuilder(String),

    /// SyncUser Builder Error
    ///
    /// Occurs when constructing a sync user fails due to invalid input or missing
    /// required fields.
    #[error("Error building sync user: {0}")]
    SyncUserBuilder(String),

    /// Units Builder Error
    ///
    /// Occurs when constructing a Unit fails due to invalid input or missing
    /// required fields.
    #[error("Error building Unit: {0}")]
    UnitsBuilder(String),

    /// Payees Builder Error
    ///
    /// Occurs when constructing a Payee fails due to invalid input or missing required
    /// fields.
    #[error("Error building Payee: {0}")]
    PayeesBuilder(String),

    /// Balance Checks Builder Error
    ///
    /// Occurs when constructing a Balance Check fails due to invalid input or missing
    /// required fields.
    #[error("Error building Balance Check: {0}")]
    BalanceChecksBuilder(String),

    /// Balance Check CSV Import Error
    ///
    /// Occurs when a Balance Check CSV import's header or a row can't be parsed (FR.33) —
    /// the whole import is aborted, never partially applied.
    #[error("CSV import failed: {0}")]
    CsvImport(String),

    /// Connection error
    ///
    /// Represents failures in establishing or maintaining database connections,
    /// such as invalid credentials, network issues, or server unavailability.
    #[error("Error connecting to the database: {0}")]
    Connection(String),

    /// Wrap underlying sqlx errors
    ///
    /// Encapsulates errors from the SQLx crate, including query failures, pool exhaustion,
    /// or type conversion issues.
    #[error("Database error: {0}")]
    Sqlx(#[from] sqlx::Error),

    /// Database migration error
    ///
    /// Occurs during database schema migrations, such as failed SQL execution or version conflicts.
    #[error("Database migration error: {0}")]
    Migration(#[from] sqlx::migrate::MigrateError),

    /// A Ledger file made under migrations since edited
    ///
    /// While the schema is in concept its migrations are edited in place, so a file made by an
    /// earlier build no longer matches them and has no upgrade path. Opening one stops here,
    /// rather than on whatever query first meets the old shape.
    #[error(
        "The Ledger file was made by an earlier version and can't be upgraded; \
         start a new Ledger file ({0})"
    )]
    LedgerOutOfDate(sqlx::migrate::MigrateError),

    /// A database that isn't a Ledger file
    ///
    /// The file holds tables but no record of a Ledger's migrations: another app's SQLite
    /// database. Opening it stops before migrating, so the file is left as it was.
    #[error("The file is a database, but not a Ledger file")]
    NotALedger,

    /// A Ledger file with no base Unit
    ///
    /// Every Ledger is created with its base Unit (ADR-0054), so a migrated file without one was
    /// cut short by a failed or interrupted create, or made by hand. Opening it stops here rather
    /// than completing it with a base Unit nobody chose.
    #[error("The file is not a complete Ledger: it has no base Unit")]
    IncompleteLedger,

    /// A Ledger file that couldn't be created
    ///
    /// `lib-ledger-creation`'s port wrote no file: one was already there, or it couldn't be
    /// written. Nothing is left at the path.
    #[error("The Ledger file couldn't be created: {0}")]
    LedgerCreation(#[from] lib_ledger_creation::Error),

    /// No Ledger open
    ///
    /// An Assistant called a tool while its Client has no Ledger open (ADR-0068): the server stays
    /// up and each call is refused with this, as an MCP tool error.
    #[error("No Ledger is open in Personal Ledger")]
    NoLedgerOpen,

    /// An Assistant Tool that isn't on the bound list
    ///
    /// Holds the name the Assistant asked for. The server answers it as an unknown tool, the same
    /// as a tool its Assistant's access hides (ADR-0070).
    #[error("There is no Assistant tool named {0:?}")]
    UnknownAssistantTool(String),

    /// An Assistant Tool's arguments or result
    ///
    /// The arguments don't match the tool's input schema, or its result couldn't be encoded.
    #[error("Assistant tool: {0}")]
    AssistantTool(#[from] lib_viper::Error),

    /// The read snapshot's blocking task
    ///
    /// The task an Assistant Tool runs in, over its read snapshot, panicked or was cancelled.
    #[error("The Assistant tool's read stopped: {0}")]
    SnapshotStopped(#[from] tokio::task::JoinError),

    /// Configuration error
    ///
    /// The configuration file couldn't be written: the API key secret a Client generated as a
    /// Ledger saved its first API key (ADR-0043).
    #[error("Configuration error: {0}")]
    Config(#[from] lib_config::Error),

    /// File system or thread error
    ///
    /// Occurs when the Ledger file's directory can't be made, or the writer's thread or runtime
    /// can't start.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// Writer Stopped Error
    ///
    /// The shared writer thread has stopped, so nothing more can be saved or loaded through it.
    #[error("The database writer has stopped")]
    WriterStopped,

    /// Validation errors originating from the DB layer (e.g. constraint violations)
    ///
    /// Used for domain validation failures, such as unique constraint violations or invalid data formats.
    #[error("Validation: {0}")]
    Validation(String),

    /// Resource not found errors
    ///
    /// Indicates that a requested database record does not exist.
    #[error("Not found: {0}")]
    NotFound(String),

    /// Generic catch-all for database related errors
    ///
    /// For miscellaneous database errors that don't fit other categories.
    #[error("Other database error: {0}")]
    Generic(String),
}

impl PartialEq for Error {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Error::CategoryBuilder(a), Error::CategoryBuilder(b)) => a == b,
            (Error::PayeesBuilder(a), Error::PayeesBuilder(b)) => a == b,
            (Error::BalanceChecksBuilder(a), Error::BalanceChecksBuilder(b)) => a == b,
            (Error::CsvImport(a), Error::CsvImport(b)) => a == b,
            (Error::Connection(a), Error::Connection(b)) => a == b,
            (Error::Sqlx(a), Error::Sqlx(b)) => format!("{:?}", a) == format!("{:?}", b),
            (Error::Migration(a), Error::Migration(b)) => format!("{:?}", a) == format!("{:?}", b),
            (Error::Validation(a), Error::Validation(b)) => a == b,
            (Error::NotFound(a), Error::NotFound(b)) => a == b,
            (Error::Generic(a), Error::Generic(b)) => a == b,
            (Error::Io(a), Error::Io(b)) => a.kind() == b.kind(),
            (Error::WriterStopped, Error::WriterStopped) => true,
            (Error::NotALedger, Error::NotALedger) => true,
            (Error::IncompleteLedger, Error::IncompleteLedger) => true,
            (Error::NoLedgerOpen, Error::NoLedgerOpen) => true,
            (Error::UnknownAssistantTool(a), Error::UnknownAssistantTool(b)) => a == b,
            (Error::LedgerCreation(a), Error::LedgerCreation(b)) => a == b,
            _ => false,
        }
    }
}

impl Eq for Error {}

impl Error {
    /// Whether this is a [`Error::LedgerOutOfDate`] for a file a newer build made: it applied a
    /// migration this build doesn't have, so a newer build opens it. Otherwise the file's
    /// migrations were edited since it was made, and nothing opens it.
    pub fn is_ledger_from_newer_build(&self) -> bool {
        matches!(
            self,
            Error::LedgerOutOfDate(sqlx::migrate::MigrateError::VersionMissing(_))
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fake::Fake;

    #[test]
    fn test_database_result_type_alias() {
        // Test that DatabaseResult<T> is equivalent to Result<T, DatabaseError>
        let ok_result: Result<i32> = Ok(42);
        assert_eq!(ok_result, Ok(42));

        let err_result: Result<i32> = Err(Error::Validation("test".to_string()));
        assert!(err_result.is_err());
        assert!(matches!(err_result, Err(Error::Validation(_))));

        let cb_result: Result<i32> = Err(Error::CategoryBuilder("test".to_string()));
        assert!(cb_result.is_err());
        assert!(matches!(cb_result, Err(Error::CategoryBuilder(_))));
    }

    #[test]
    fn test_database_error_variants() {
        // Test Connection variant
        let conn_msg: String = fake::faker::lorem::en::Sentence(3..10).fake();
        let conn_err = Error::Connection(conn_msg);
        assert!(matches!(conn_err, Error::Connection(_)));

        // Test CategoryBuilder variant
        let cb_msg: String = fake::faker::lorem::en::Sentence(3..10).fake();
        let cb_err = Error::CategoryBuilder(cb_msg);
        assert!(matches!(cb_err, Error::CategoryBuilder(_)));

        // Test Sqlx variant (via From)
        let sqlx_err = sqlx::Error::RowNotFound;
        let db_err: Error = sqlx_err.into();
        assert!(matches!(db_err, Error::Sqlx(_)));

        // Test Migration variant (via From)
        let migrate_err = sqlx::migrate::MigrateError::Execute(sqlx::Error::RowNotFound);
        let db_err: Error = migrate_err.into();
        assert!(matches!(db_err, Error::Migration(_)));

        // Test Validation variant
        let val_msg: String = fake::faker::lorem::en::Sentence(3..10).fake();
        let val_err = Error::Validation(val_msg);
        assert!(matches!(val_err, Error::Validation(_)));

        // Test NotFound variant
        let not_found_msg: String = fake::faker::lorem::en::Sentence(3..10).fake();
        let not_found_err = Error::NotFound(not_found_msg);
        assert!(matches!(not_found_err, Error::NotFound(_)));

        // Test Other variant
        let other_msg: String = fake::faker::lorem::en::Sentence(3..10).fake();
        let other_err = Error::Generic(other_msg);
        assert!(matches!(other_err, Error::Generic(_)));
    }

    #[test]
    fn test_database_error_display() {
        let conn_msg: String = fake::faker::lorem::en::Sentence(3..10).fake();
        let conn_err = Error::Connection(conn_msg.clone());
        assert_eq!(
            format!("{}", conn_err),
            format!("Error connecting to the database: {}", conn_msg)
        );

        let cb_msg: String = fake::faker::lorem::en::Sentence(3..10).fake();
        let cb_err = Error::CategoryBuilder(cb_msg.clone());
        assert_eq!(
            format!("{}", cb_err),
            format!("Error building category: {}", cb_msg)
        );

        let sqlx_err = Error::Sqlx(sqlx::Error::RowNotFound);
        assert!(format!("{}", sqlx_err).contains("Database error:"));

        let migrate_err = Error::Migration(sqlx::migrate::MigrateError::Execute(
            sqlx::Error::RowNotFound,
        ));
        assert!(format!("{}", migrate_err).contains("Database migration error:"));

        let val_msg: String = fake::faker::lorem::en::Sentence(3..10).fake();
        let val_err = Error::Validation(val_msg.clone());
        assert_eq!(format!("{}", val_err), format!("Validation: {}", val_msg));

        let not_found_msg: String = fake::faker::lorem::en::Sentence(3..10).fake();
        let not_found_err = Error::NotFound(not_found_msg.clone());
        assert_eq!(
            format!("{}", not_found_err),
            format!("Not found: {}", not_found_msg)
        );

        let other_msg: String = fake::faker::lorem::en::Sentence(3..10).fake();
        let other_err = Error::Generic(other_msg.clone());
        assert_eq!(
            format!("{}", other_err),
            format!("Other database error: {}", other_msg)
        );
    }

    #[test]
    fn test_database_error_debug() {
        let msg: String = fake::faker::lorem::en::Sentence(3..10).fake();
        let err = Error::CategoryBuilder(msg.clone());
        let debug_str = format!("{:?}", err);
        assert!(debug_str.contains("CategoryBuilder"));
        assert!(debug_str.contains(&msg));
    }

    #[test]
    fn test_database_error_from_conversions() {
        // Test From<sqlx::Error>
        let sqlx_err = sqlx::Error::RowNotFound;
        let db_err: Error = sqlx_err.into();
        assert!(matches!(db_err, Error::Sqlx(_)));

        // Test From<sqlx::migrate::MigrateError>
        let migrate_err = sqlx::migrate::MigrateError::Execute(sqlx::Error::RowNotFound);
        let db_err: Error = migrate_err.into();
        assert!(matches!(db_err, Error::Migration(_)));
    }

    #[test]
    fn test_database_error_partial_eq() {
        let msg1: String = fake::faker::lorem::en::Sentence(3..10).fake();
        let msg2: String = fake::faker::lorem::en::Sentence(3..10).fake();

        // Test equal Connection errors
        let err1 = Error::Connection(msg1.clone());
        let err2 = Error::Connection(msg1.clone());
        assert_eq!(err1, err2);

        // Test unequal Connection errors
        let err3 = Error::Connection(msg2.clone());
        assert_ne!(err1, err3);

        // Test equal CategoryBuilder errors
        let cb_err1 = Error::CategoryBuilder(msg1.clone());
        let cb_err2 = Error::CategoryBuilder(msg1.clone());
        assert_eq!(cb_err1, cb_err2);

        // Test unequal CategoryBuilder errors
        let cb_err3 = Error::CategoryBuilder(msg2.clone());
        assert_ne!(cb_err1, cb_err3);

        // Test different variants are not equal
        let val_err = Error::Validation(msg1.clone());
        assert_ne!(err1, val_err);

        // Test Sqlx errors (using same error)
        let sqlx_err1 = Error::Sqlx(sqlx::Error::RowNotFound);
        let sqlx_err2 = Error::Sqlx(sqlx::Error::RowNotFound);
        assert_eq!(sqlx_err1, sqlx_err2);

        // Test Migration errors
        let migrate_err1 = Error::Migration(sqlx::migrate::MigrateError::Execute(
            sqlx::Error::RowNotFound,
        ));
        let migrate_err2 = Error::Migration(sqlx::migrate::MigrateError::Execute(
            sqlx::Error::RowNotFound,
        ));
        assert_eq!(migrate_err1, migrate_err2);
    }

    #[test]
    fn test_database_error_std_error_trait() {
        // Test that DatabaseError implements std::error::Error
        let err = Error::CategoryBuilder("test message".to_string());
        let std_err: &dyn std::error::Error = &err;
        assert_eq!(std_err.to_string(), "Error building category: test message");
        // source() returns None for string-based errors
        assert!(std_err.source().is_none());
    }

    #[test]
    fn test_database_error_eq_trait() {
        // Test Eq trait (derived from PartialEq)
        let msg: String = fake::faker::lorem::en::Sentence(3..10).fake();
        let err1 = Error::CategoryBuilder(msg.clone());
        let err2 = Error::CategoryBuilder(msg.clone());
        assert_eq!(err1, err2);

        let err3 = Error::CategoryBuilder(fake::faker::lorem::en::Sentence(3..10).fake());
        assert_ne!(err1, err3);
    }

    #[test]
    fn test_database_error_property_based_randomization() {
        // Property-based test: Ensure errors handle varied fake data
        for _ in 0..20 {
            let msg: String = fake::faker::lorem::en::Sentence(3..10).fake();
            let err = Error::CategoryBuilder(msg.clone());
            assert_eq!(
                format!("{}", err),
                format!("Error building category: {}", msg)
            );
            assert!(matches!(err, Error::CategoryBuilder(_)));
        }
    }

    #[test]
    fn test_database_error_edge_cases() {
        // Test with empty string
        let empty_err = Error::NotFound("".to_string());
        assert_eq!(format!("{}", empty_err), "Not found: ");

        // Test with very long string
        let long_msg = "a".repeat(1000);
        let long_err = Error::Connection(long_msg.clone());
        assert_eq!(
            format!("{}", long_err),
            format!("Error connecting to the database: {}", long_msg)
        );

        // Test CategoryBuilder with empty string
        let cb_empty_err = Error::CategoryBuilder("".to_string());
        assert_eq!(format!("{}", cb_empty_err), "Error building category: ");

        // Test CategoryBuilder with very long string
        let cb_long_err = Error::CategoryBuilder(long_msg.clone());
        assert_eq!(
            format!("{}", cb_long_err),
            format!("Error building category: {}", long_msg)
        );
    }
}
