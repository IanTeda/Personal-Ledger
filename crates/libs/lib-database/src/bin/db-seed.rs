//! `mise run db-seed`: adds the Sample Ledger (`seed::sample`: Units, then Institutions, then Accounts, then Categories, then Tags, then Payees, then Transactions and Bills, then Budgets, then the Inventory, then the Document Types and Documents), and generated Units, Transactions and Bill Plans on top, to the already-migrated dev database named by the
//! path in argument one. It never drops or migrates the database, and it is idempotent: running it again leaves the same rows.

use std::process::ExitCode;

use lib_core::Clock;
use lib_database::Writer;
use sqlx::sqlite::SqliteConnectOptions;

/// How many generated Units, and how many generated Transactions, go on top of the Sample Ledger's.
const FAKE_ROWS: u32 = 25;

fn main() -> ExitCode {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: db-seed <path-to-the-dev-database>");
        return ExitCode::FAILURE;
    };
    let result = Writer::spawn(SqliteConnectOptions::new().filename(&path)).and_then(
        |(writer, _failures)| {
            #[expect(
                clippy::disallowed_methods,
                reason = "the dev seed's composition root builds its one Clock and dates its rows from it (ADR-0066)"
            )]
            let clock = Clock::system();
            lib_database::seed::sample(&writer, &clock)?;
            lib_database::seed::fake(&writer, &clock, FAKE_ROWS)
        },
    );
    match result {
        Ok(()) => {
            println!(
                "Seeded {path} with the Sample Ledger (Institutions, Accounts, Categories, Tags, Payees, Budgets, Inventory and Documents included), {FAKE_ROWS} generated Units and Transactions, and generated Bill Plans"
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("Failed to seed {path}: {error}");
            ExitCode::FAILURE
        }
    }
}
