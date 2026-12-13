//! Restart persistence for the shell's `noun`, Settings page and window geometry --
//! everything else in `NavState` (and the window's own transient state) resets on every
//! launch, per `docs/ux/desktop-mockups/README.md`'s "Persistence" note. A small dedicated JSON file,
//! not `lib_config`'s layered INI config: that config is for static, user-editable settings,
//! this is transient UI state a user never hand-edits.
//!
//! It is also where the Desktop keeps the Ledger open when it last quit (ADR-0051), read before any
//! window opens. A device's settings (Toasts, the Colour Theme and Appearance, the date style and
//! On start) are not here: they are Configuration in the user's `personal-ledger.conf` (ADR-0053),
//! and a `preferences` object an older state file still holds is read and ignored, as is an
//! older `start_sidebar_minimised` (now `[Display]`'s key): that toggle is lost once.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::navigation::nav::Noun;
use lib_shell::ExplorerFilters;

/// Directory name under the platform's state directory, mirroring `lib_config`'s own
/// `APPLICATION_NAME` convention (`crates/libs/lib-config/src/ledger.rs`).
const APPLICATION_NAME: &str = "personal-ledger";

/// The state file's name in its directory.
pub const STATE_FILE_NAME: &str = "desktop-state.json";

/// A window's position and size, in logical pixels. Not `gpui::Bounds<Pixels>` directly --
/// that type isn't `serde`-serializable, and decoupling the persisted format from `gpui`'s
/// own types means a future `gpui` upgrade can't silently change what's on disk. `crate::main`
/// converts to/from `gpui::Bounds<Pixels>` where it actually opens the window.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindowGeometry {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// The subset of shell state that survives restart. `Default` (via `Noun`'s own default and
/// `window: None`) is "nothing persisted yet". The primary rail is not here: it follows the
/// Window Size, and a `b` override lasts only until the window crosses a Breakpoint (ADR-0042),
/// so an older state file's `primary_rail` is read and ignored.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PersistedState {
    pub noun: Noun,
    /// The Settings page last visited, as [`crate::settings::SettingsPage::id`]. A stale or
    /// unknown id loads as the default page.
    #[serde(default)]
    pub settings_page: Option<String>,
    /// The `:open` file explorer's two footer checkboxes.
    #[serde(default)]
    pub explorer_filters: ExplorerFilters,
    /// Documents: `inbox` or `library`. Anything else loads as the Library.
    #[serde(default)]
    pub documents_mode: Option<String>,
    /// Documents: the last Library scope's stable id (`all`, `type:receipts`, `fy:2025`...). A
    /// malformed or stale one loads as All documents.
    #[serde(default)]
    pub documents_scope: Option<String>,
    /// Documents: `newest` or `expiring`.
    #[serde(default)]
    pub documents_sort: Option<String>,
    pub window: Option<WindowGeometry>,
    /// The Ledger file open last, which On start's Reopen last Ledger opens: written as a Ledger
    /// opens and cleared as `:close` leaves none (#1928), and again at quit. A remembered file
    /// that failed to open at start stays. `None` when none is.
    #[serde(default)]
    pub last_ledger: Option<PathBuf>,
}

/// Where the state file lives on this platform: `dirs::state_dir()` (Linux's
/// `$XDG_STATE_HOME`) where that exists, else `dirs::data_local_dir()` (macOS/Windows, which
/// have no separate "state" concept) -- `None` only if the platform gives no usable directory
/// at all.
pub fn state_file_path() -> Option<PathBuf> {
    dirs::state_dir()
        .or_else(dirs::data_local_dir)
        .map(|dir| dir.join(APPLICATION_NAME).join(STATE_FILE_NAME))
}

/// Loads the persisted state from `path`. A missing, unreadable, or unparseable file is
/// treated the same as "nothing persisted yet" (`PersistedState::default()`) rather than a
/// startup error -- there's nothing a user could do to "fix" a corrupt transient-state file,
/// and refusing to launch over it would be worse than just resetting it.
pub fn load_from(path: &Path) -> PersistedState {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|contents| serde_json::from_str::<serde_json::Value>(&contents).ok())
        .map(migrate_removed_noun)
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default()
}

/// The `noun`s that left the primary rail for Settings pages (#420), with the page each became.
/// A state file written before then still names one of them.
const REMOVED_NOUNS: [(&str, &str); 4] = [
    ("Accounts", "accounts"),
    ("Categories", "categories"),
    ("Payees", "payees"),
    ("Tags", "tags"),
];

/// Rewrites a persisted removed `noun` to `Settings` on its matching page, so an old state file
/// still restores the rest of the session (window geometry) instead of resetting to
/// the default. A state that already names a Settings page keeps it.
fn migrate_removed_noun(mut state: serde_json::Value) -> serde_json::Value {
    let Some(object) = state.as_object_mut() else {
        return state;
    };
    let page = object
        .get("noun")
        .and_then(serde_json::Value::as_str)
        .and_then(|noun| REMOVED_NOUNS.iter().find(|(old, _)| *old == noun))
        .map(|(_, page)| *page);
    if let Some(page) = page {
        object.insert("noun".to_string(), "Settings".into());
        object.insert("settings_page".to_string(), page.into());
    }
    state
}

/// Loads from the state file at `path` (the app's is [`state_file_path`]), or the default state
/// when there is none: `None`, a platform with no usable directory.
pub fn load(path: Option<&Path>) -> PersistedState {
    path.map(load_from).unwrap_or_default()
}

/// Saves `state` to `path`, creating its parent directory if needed.
pub fn save_to(path: &Path, state: &PersistedState) -> crate::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let contents = serde_json::to_string_pretty(state)?;
    std::fs::write(path, contents)?;
    Ok(())
}

/// Saves to the state file at `path` (the app's is [`state_file_path`]). A no-op (not an error)
/// with no `path`, a platform with no usable directory -- there's nowhere to put it, and losing
/// restart persistence isn't worth failing shutdown over.
pub fn save(path: Option<&Path>, state: &PersistedState) -> crate::Result<()> {
    match path {
        Some(path) => save_to(path, state),
        None => Ok(()),
    }
}

/// Writes `last_ledger` into the state file at `path`, keeping the rest of what it holds, as a
/// Ledger opens or `:close` leaves none: a crash or a kill then still reopens the right Ledger at
/// the next start. A no-op with no `path`, as [`save`] is.
pub fn remember_last_ledger(path: Option<&Path>, last_ledger: Option<&Path>) -> crate::Result<()> {
    let Some(path) = path else {
        return Ok(());
    };
    let mut state = load_from(path);
    if state.last_ledger.as_deref() == last_ledger {
        return Ok(());
    }
    state.last_ledger = last_ledger.map(Path::to_path_buf);
    save_to(path, &state)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_from_missing_file_returns_default() {
        let dir = tempfile::tempdir().expect("tempdir should be creatable");
        let path = dir.path().join("does-not-exist.json");

        let state = load_from(&path);

        assert_eq!(state, PersistedState::default());
    }

    #[test]
    fn load_from_corrupt_file_returns_default() {
        let dir = tempfile::tempdir().expect("tempdir should be creatable");
        let path = dir.path().join("desktop-state.json");
        std::fs::write(&path, "not valid json").expect("write should succeed");

        let state = load_from(&path);

        assert_eq!(state, PersistedState::default());
    }

    #[test]
    fn save_then_load_round_trips_through_a_nested_new_directory() {
        let dir = tempfile::tempdir().expect("tempdir should be creatable");
        let path = dir.path().join("nested").join(STATE_FILE_NAME);
        let state = PersistedState {
            noun: Noun::Cash,
            settings_page: Some("tags".to_string()),
            explorer_filters: ExplorerFilters {
                pldb_only: true,
                hide_hidden: false,
            },
            documents_mode: Some("inbox".to_string()),
            documents_scope: Some("type:receipts".to_string()),
            documents_sort: Some("expiring".to_string()),
            window: Some(WindowGeometry {
                x: 10.0,
                y: 20.0,
                width: 1280.0,
                height: 800.0,
            }),
            last_ledger: Some(PathBuf::from("/ledgers/household.pldb")),
        };

        save_to(&path, &state).expect("save should create the parent dir and write the file");
        let loaded = load_from(&path);

        assert_eq!(loaded, state);
    }

    #[test]
    fn a_state_file_still_holding_start_sidebar_minimised_loads_and_ignores_it() {
        let dir = tempfile::tempdir().expect("tempdir should be creatable");
        let path = dir.path().join(STATE_FILE_NAME);
        std::fs::write(
            &path,
            r#"{"noun":"Bills","start_sidebar_minimised":true,"window":null}"#,
        )
        .expect("write should succeed");

        let state = load_from(&path);

        assert_eq!(state.noun, Noun::Bills);
        let saved = serde_json::to_string(&state).expect("state should serialise");
        assert!(!saved.contains("start_sidebar_minimised"), "{saved}");
        assert_eq!(state.window, None);
    }

    #[test]
    fn save_then_load_round_trips_a_window_less_state() {
        let dir = tempfile::tempdir().expect("tempdir should be creatable");
        let path = dir.path().join(STATE_FILE_NAME);
        let state = PersistedState {
            noun: Noun::Settings,
            settings_page: None,
            explorer_filters: ExplorerFilters::default(),
            documents_mode: None,
            documents_scope: None,
            documents_sort: None,
            window: None,
            last_ledger: None,
        };

        save_to(&path, &state).expect("save should succeed");
        let loaded = load_from(&path);

        assert_eq!(loaded, state);
    }

    #[test]
    fn a_state_file_without_explorer_filters_loads_the_defaults() {
        let dir = tempfile::tempdir().expect("tempdir should be creatable");
        let path = dir.path().join(STATE_FILE_NAME);
        std::fs::write(
            &path,
            r#"{"noun":"Dashboard","primary_rail":"Expanded","window":null}"#,
        )
        .expect("write should succeed");

        let loaded = load_from(&path);

        assert!(loaded.explorer_filters.pldb_only);
        assert!(loaded.explorer_filters.hide_hidden);
    }

    #[test]
    fn a_state_file_still_holding_preferences_loads_the_rest_and_saves_none() {
        let dir = tempfile::tempdir().expect("tempdir should be creatable");
        let path = dir.path().join(STATE_FILE_NAME);
        std::fs::write(
            &path,
            r#"{"noun":"Bills","window":null,"last_ledger":"/x/last.pldb",
                "preferences":{"toasts_on":false,"colour_theme":"nord","on_start":"no_ledger"}}"#,
        )
        .expect("write should succeed");

        let loaded = load_from(&path);
        assert_eq!(loaded.noun, Noun::Bills);
        assert_eq!(
            loaded.last_ledger.as_deref(),
            Some(Path::new("/x/last.pldb"))
        );

        save_to(&path, &loaded).expect("save should succeed");
        let saved = std::fs::read_to_string(&path).expect("read should succeed");
        for setting in ["preferences", "toasts", "colour", "date_style", "on_start"] {
            assert!(!saved.contains(setting), "{setting} in {saved}");
        }
    }

    #[test]
    fn a_removed_noun_loads_as_its_settings_page_and_keeps_the_window() {
        let dir = tempfile::tempdir().expect("tempdir should be creatable");
        let path = dir.path().join(STATE_FILE_NAME);
        std::fs::write(
            &path,
            r#"{"noun":"Payees","primary_rail":"Collapsed","window":{"x":1.0,"y":2.0,"width":3.0,"height":4.0}}"#,
        )
        .expect("write should succeed");

        let loaded = load_from(&path);

        assert_eq!(loaded.noun, Noun::Settings);
        assert_eq!(loaded.settings_page.as_deref(), Some("payees"));
        assert!(loaded.window.is_some());
    }

    #[test]
    fn remembering_the_last_ledger_keeps_the_rest_of_the_state_file() {
        let dir = tempfile::tempdir().expect("tempdir should be creatable");
        let path = dir.path().join(STATE_FILE_NAME);
        std::fs::write(&path, r#"{"noun":"Bills","window":null}"#).expect("write should succeed");

        remember_last_ledger(Some(&path), Some(Path::new("/x/a.pldb"))).expect("written");
        let loaded = load_from(&path);
        assert_eq!(loaded.noun, Noun::Bills);
        assert_eq!(loaded.last_ledger.as_deref(), Some(Path::new("/x/a.pldb")));

        remember_last_ledger(Some(&path), None).expect("written");
        assert_eq!(load_from(&path).last_ledger, None);
        assert_eq!(load_from(&path).noun, Noun::Bills);
    }

    #[test]
    fn with_no_state_file_nothing_is_remembered_or_written() {
        assert!(remember_last_ledger(None, Some(Path::new("/x/a.pldb"))).is_ok());
        assert_eq!(load(None), PersistedState::default());
    }
}
