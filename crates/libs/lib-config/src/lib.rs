//! Top-level configuration module.
//!
//! This module organises all configuration-related submodules and re-exports the public
//! domain types used throughout the application: `LedgerConfig`, `SyncServerConfig`, the
//! shared `ConfigArgs` CLI argument group, and the `ConfigError` type used for configuration
//! loading and validation errors.
//!
//! ## Structure
//!
//! - [`error`] - Configuration error types
//! - [`assistant_sections`] - the device's AI Assistants, each an `[AI-Assistant-<slug>]` section
//!   of a configuration file, merged across file layers behind the ownership check (ADR-0076)
//! - [`price_source_sections`] - the device's Price Sources, each a `[Price-Source-<slug>]` section
//!   kept as an Assistant is (ADR-0043)
//! - [`ledger`] - Top-level application configuration, shared by all three consumers
//! - [`general`] - `[General]` section: Settings › General's keys (On start, Start view,
//!   Toasts, the Locale, the data dir and the Ledger file), ADR-0057
//! - [`display`] - `[Display]` section: Settings › Display's keys
//! - [`logs`] - `[Logs]` section: the log level and file, read by all three binaries
//! - [`secrets`] - `[Secrets]` section: the device's API key secret, never printed
//! - [`sync_server`] - Sync-Server-only configuration (bind address, database URI), not
//!   read by Clients
//! - [`theme`] - `[theme]`/`[theme.light]`/`[theme.dark]` Colour Role overrides, read by
//!   the TUI/Desktop Clients
//! - [`keys`] - The key catalogue's file side: every key parsed, and for each key Settings
//!   writes (`lib_core::configuration`), its environment variable and how its typed
//!   [`ConfigValue`] is spelt and read
//! - [`writer`] - Writes one key back to its section of the user's file, for Settings
//! - [`overrides`] - The overrides report: each key a source above the user's file sets
//! - [`keybindings`] - Keyboard shortcut configuration, read by the TUI/Desktop Clients
//! - [`cli`] - Shared `--config`/`-c`/`--data`/`-d`/`--file`/`-f`/`--log`/`-l`/`--locale` CLI
//!   arguments, flattened into each binary's own parser
//!
//! ## Client vs Sync Server
//!
//! Per ADR-0014, `bin-tui`/`bin-desktop` call [`LedgerConfig::parse`], which searches the
//! full defaults/system/user/executable-directory/working-directory/explicit-path/env chain.
//! `bin-sync-server` calls [`LedgerConfig::parse_for_sync_server`] instead, which only
//! applies defaults, an explicit path, and environment variables -- the system/user/
//! executable-directory/working-directory tiers don't correspond to anything meaningful
//! inside a Docker container.

mod ai_assistants;
mod assistant_sections;
mod cli;
mod display;
mod error;
mod general;
pub mod keybindings;
mod keys;
mod ledger;
mod logs;
mod overrides;
mod price_source_sections;
mod secrets;
mod sync_server;
mod theme;
mod writer;

/// Re-export settings [`Error`] type.
pub use error::{Error, Result};

/// The top-level application configuration type, shared by all three consumers.
pub use ledger::LedgerConfig as Config;

pub use ai_assistants::AiAssistantsConfig;
/// The `[General]`, `[Display]` and `[Logs]` sections, one per Settings page (ADR-0057).
pub use display::{
    DATE_STYLE_DEFAULT, DATE_STYLES, DisplayConfig, date_style_from_key, date_style_key,
};
pub use general::{
    DEFAULT_LOCALE, GeneralConfig, LocaleSource, ON_STARTS, on_start_from_key, on_start_key,
};
pub use logs::LogsConfig;

/// The `status_glyphs` and `row_density` values, `lib_core`'s so the Presenters draw with the same
/// type the file is read into.
pub use lib_core::{RowDensity, StatusGlyphs};

/// The key catalogue: each key Settings writes, its section and typed value, `lib-core`'s so
/// `lib-settings` names the same keys (ADR-0058); and here, each key's environment variable and
/// the value a parsed Configuration holds for it.
pub use keys::{env_var, read_value};
pub use lib_core::configuration::{ConfigKey, ConfigValue, Section};

/// Writes Configuration back to the user's `personal-ledger.conf`, for Settings.
pub use writer::ConfigWriter;

/// Each key a source above the user's file sets, recorded as the parse and the flags apply
/// precedence, and the source that does.
pub use overrides::{Overrides, Shadow};

/// `[Secrets]`: the device's API key secret, which encrypts the Ledger's Price Source API keys.
pub use secrets::SecretsConfig;

/// The device's AI Assistants as the configuration file layers give them, which `lib-mcp` answers
/// `lib-assistant`'s `AssistantsFile` port over (ADR-0076).
pub use assistant_sections::{ConfAssistant, ConfAssistants, ConfRefusal, ConfRefusalKind};

/// The device's Price Sources as the configuration file layers give them (ADR-0043).
pub use price_source_sections::{
    ConfBuiltIn, ConfCustomSource, ConfHistory, ConfHistoryShape, ConfKeyField, ConfKeyPlacement,
    ConfPriceSource, ConfPriceSources, ConfSourceId, ConfSourceKind, ConfUpdates,
};

/// Sync-Server-only configuration (bind address and database URI).
pub use sync_server::SyncServerConfig;

/// Shared `--config`/`-c` CLI argument, flattened into each binary's own `clap::Parser`.
pub use cli::ConfigArgs;

/// `[theme]` Colour Role overrides, read by the TUI/Desktop Clients.
pub use theme::{InvalidThemeEntry, ThemeConfig};
