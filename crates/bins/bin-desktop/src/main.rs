//! Personal Ledger desktop entry point: config, tracing, the Ledger file On start names, then a call
//! into the lib, where the window and `Root` setup live so integration tests can share them.

use bin_desktop::Result;
use clap::Parser;

/// Personal Ledger Desktop.
#[derive(Parser)]
struct Cli {
    #[command(flatten)]
    config: lib_config::ConfigArgs,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let mut config = lib_config::Config::parse(cli.config.path.as_deref())?;
    cli.config.apply_overrides(&mut config);
    let telemetry_level = Some(&config.logs_config().log());
    let log_file_path = config.logs_config().log_file_path();
    // Held for the lifetime of `main` -- dropping it stops the background worker that
    // flushes buffered log lines to `log_file_path` (when configured).
    // The Logs page's live view of this run's events.
    let logs = lib_tracing::LogBuffer::new(lib_tracing::LOG_CAPACITY);
    #[expect(
        clippy::disallowed_methods,
        reason = "the Desktop's composition root builds its one Clock and hands it on (ADR-0066)"
    )]
    let clock = lib_core::Clock::system();
    let _log_guard = lib_tracing::init(
        telemetry_level,
        log_file_path,
        Some(logs.clone()),
        clock.clone(),
    )?;
    // The Ledger On start names opens before any window; with none named, or one that won't open,
    // the Desktop starts with no Ledger open.
    // The one read of the state file this run; the Shell holds it from here and writes it.
    let state_file =
        bin_desktop::persistence::StateFile::load(bin_desktop::persistence::state_file_path());
    let started = bin_desktop::start(&config, &state_file, clock.clone());
    bin_desktop::run(&config, logs, started, state_file, clock);
    Ok(())
}
