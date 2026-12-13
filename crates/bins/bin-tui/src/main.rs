//! Personal Ledger TUI entry point. Boots into `Shell`, the status-line/single-view/command-
//! line/keybind-hint-bar chrome ADR-0013
//! (`docs/adr/0013-shell-view-replaces-breadcrumb-app-screen-nav.md`) introduces in place of
//! the breadcrumb `App`/`Screen` stack. That stack is now fully retired: `app`, `screen/` and
//! the `action::Action` message type they alone routed are deleted, so `Shell`/`view/` is the
//! only screen architecture in the crate. The domains whose real CRUD and report logic had
//! only ever lived in `screen/` (Transactions, Budgets, Balance Checks, Reports, CSV import)
//! are wireframe `view/` placeholders until each gets its own redesign pass; recover the old
//! implementation from Git history rather than from a dead module.

mod detect;

use bin_tui::{Result, build_shell, colours, locale, state};
use clap::Parser;

/// Personal Ledger TUI.
#[derive(Parser)]
struct Cli {
    #[command(flatten)]
    config: lib_config::ConfigArgs,
}

#[tokio::main]
async fn main() -> Result<()> {
    // The TUI's one Clock, which the log capture and the Shell, and through it every Open Ledger
    // and View, read now and today from (ADR-0066).
    #[expect(
        clippy::disallowed_methods,
        reason = "the TUI's composition root for its Clock: everything else reads the one built here (ADR-0066)"
    )]
    let clock = lib_core::Clock::system();
    let cli = Cli::parse();
    let mut config = lib_config::Config::parse(cli.config.path.as_deref())?;
    cli.config.apply_overrides(&mut config);
    let telemetry_level = Some(&config.logs_config().log());
    let log_file_path = config.logs_config().log_file_path();
    // Held for the lifetime of `main` -- dropping it stops the background worker that
    // flushes buffered log lines to `log_file_path` (when configured).
    // Settings › Logs reads this; the capture only fills the buffer, never the terminal the TUI
    // owns in raw mode.
    let logs = lib_tracing::LogBuffer::new(lib_tracing::LOG_CAPACITY);
    let _log_guard = lib_tracing::init(
        telemetry_level,
        log_file_path,
        Some(logs.clone()),
        clock.clone(),
    )?;
    config.theme_config().warn_invalid();

    // Resolved once, before the terminal enters raw mode; the Locale never changes at runtime.
    let (requested_locale, locale_source) = config.general_config().resolved_locale();
    locale::init(requested_locale, locale_source);

    // Detected once, before the terminal enters raw mode and crossterm starts reading input,
    // which would otherwise read the probe's reply as key presses.
    let terminal_colours = config.display_config().terminal_colours();
    let depth = detect::colour_depth_from_env();
    if depth == colours::ColourDepth::Ansi16 && !terminal_colours {
        tracing::warn!("16-colour terminal: drawing terminal colours instead of the Colour Theme");
    }
    // The fallback table ignores the Colour Variant, so don't make the terminal wait.
    let system = if terminal_colours || depth == colours::ColourDepth::Ansi16 {
        None
    } else {
        detect::system_variant_from_terminal()
    };
    let colours = colours::Colours::new(
        config.theme_config().overrides.clone(),
        terminal_colours,
        depth,
    )
    .with_system(system);
    // The Ledger file On start names opens before the first draw; one that won't open leaves
    // none open behind its Error Toast. Then the TUI lands on the View Start view names. The Shell
    // remembers the Ledger in the state file as it opens and closes, and as it quits flushes the
    // Open Ledger's writes and saves the View showing, a hang-up or termination included (#1928).
    let state_file = state::state_file_path();
    let kept = state::load(state_file.as_deref());
    let assistant_tools = std::sync::Arc::new(lib_database::AssistantTools::bound(clock.clone()));
    let mut shell = build_shell(
        config.keybindings_config().clone(),
        colours,
        config.general_config().file(),
        clock,
    )
    .with_configuration(&config, config.writer().clone())
    .with_state_file(state_file)
    .with_log_buffer(logs)
    .with_price_feeds(bin_tui::price_feed::http(tokio::runtime::Handle::current()))
    // The Assistants' loopback MCP server runs on this runtime, over every bound tool (ADR-0068).
    .with_assistants(
        lib_mcp::AssistantHosting::device(
            &config,
            Some(tokio::runtime::Handle::current()),
            assistant_tools.clone(),
        ),
        assistant_tools,
    );
    shell.open_on_start(kept.last_ledger.as_deref());
    shell.bring_up_assistants();
    shell.land_on_start(kept.last_view.as_deref());
    // `run` flushes the Open Ledger and saves the state file however its loop ended.
    let ran = shell.run().await;
    match ran {
        // With the terminal gone there is nowhere to show the error, so the log is where it goes.
        Err(error) if shell.hung_up() => {
            tracing::error!(%error, "The terminal went away as the TUI quit");
            Ok(())
        }
        ran => ran,
    }
}
