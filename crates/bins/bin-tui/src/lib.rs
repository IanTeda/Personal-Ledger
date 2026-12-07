//! Personal Ledger TUI, as a library so `tests/` can drive `Shell` the way `main` does
//! (ADR-0035). `main.rs` keeps only the CLI, config, tracing, locale and terminal-colour
//! detection, and hands the rest to this crate.

mod account;
pub mod assistant;
mod category;
pub mod colours;
mod error;
pub mod event;
mod fixture;
mod format;
mod keys;
pub mod link;
pub mod locale;
mod palette;
mod payee;
mod popup;
pub mod price_feed;
pub mod shell;
mod start_view;
pub mod state;
mod tag;
mod toast;
mod tui;
pub mod units;
mod view;

/// This bin's own Messages, generated at build time from `i18n/<locale>/*.ftl`.
mod msg {
    include!(concat!(env!("OUT_DIR"), "/msg.rs"));
}

pub use error::{Error, Result};

pub use shell::Shell;

use lib_core::configuration::KeyBindingConfig;

/// Builds the `Shell` the way `main` does, from the key bindings and the Colours already
/// resolved, with no Ledger open: `:open` and `:new` open a Ledger file, and a bare `:open` opens
/// `ledger_file`, the configured `file`. Takes only what the shell reads so tests can build one
/// without parsing the user's config, and never touches the locale or the terminal. `clock` is
/// the one the Shell reads now and today from: `main`'s system Clock, or a test's fixed one.
pub fn build_shell(
    keybindings: KeyBindingConfig,
    colours: colours::Colours,
    ledger_file: Option<&std::path::Path>,
    clock: lib_core::Clock,
) -> Shell {
    let shell = Shell::with_keybindings(keybindings, clock).with_colours(colours);
    match ledger_file {
        Some(path) => shell.with_ledger_file(path),
        None => shell,
    }
}
