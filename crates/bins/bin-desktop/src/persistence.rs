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

use crate::documents::{DocumentsMode, LibraryScope, LibrarySort};
use crate::navigation::nav::Noun;
use crate::settings::SettingsPage;
use lib_core::LastLedger;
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

/// Saves `state` to `path`, creating its parent directory if needed.
pub fn save_to(path: &Path, state: &PersistedState) -> crate::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let contents = serde_json::to_string_pretty(state)?;
    std::fs::write(path, contents)?;
    Ok(())
}

/// What the Shell knows as the Desktop quits, which [`StateFile::save_at_quit`] folds into what the
/// state file held at start by the quit's fallback rules.
#[derive(Debug, Clone, PartialEq)]
pub struct AtQuit {
    /// Whether a Ledger is open.
    pub ledger_open: bool,
    /// The noun showing.
    pub noun: Noun,
    /// The Settings page showing.
    pub settings_page: SettingsPage,
    /// The Documents page's mode, Library scope and sort, `None` with no Documents page (no Ledger
    /// open).
    pub documents: Option<(DocumentsMode, LibraryScope, LibrarySort)>,
    /// The `:open` file explorer's footer checkboxes.
    pub explorer_filters: ExplorerFilters,
    /// The window's position and size.
    pub window: WindowGeometry,
}

/// The Desktop's state file: where it lives and what it holds, read once at start and written from
/// what it holds, never read again, so a run has one copy of what the Desktop remembers (#1930).
/// With no location (a platform with no state directory) every write is a no-op.
#[derive(Debug, Clone)]
pub struct StateFile {
    path: Option<PathBuf>,
    held: PersistedState,
    /// The Last Ledger rule, run on `held`'s `last_ledger`, which it keeps in step.
    last_ledger: LastLedger,
}

impl StateFile {
    /// Reads the state file at `path` (the app's is [`state_file_path`]), the default state when it
    /// is missing or unreadable, or with no `path`, which also means nowhere to save.
    pub fn load(path: Option<PathBuf>) -> Self {
        let held = path.as_deref().map(load_from).unwrap_or_default();
        let last_ledger = LastLedger::at_start(held.last_ledger.clone());
        Self {
            path,
            held,
            last_ledger,
        }
    }

    /// What the state file holds: start-up's read, with every change since written into it.
    pub fn held(&self) -> &PersistedState {
        &self.held
    }

    /// Where the state file lives, `None` for nowhere to save.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// The Ledger file On start reopens: the Open Ledger's, else the one remembered at start (kept
    /// when it failed to open), `None` after `:close`.
    pub fn last_ledger(&self) -> Option<&Path> {
        self.last_ledger.path()
    }

    /// A Ledger is now open at `path`, so it is the one On start reopens.
    pub fn ledger_opened(&mut self, path: &Path) {
        if self.last_ledger.opened(path) {
            self.remember_last_ledger();
        }
    }

    /// `:close` left no Ledger open, so the next run starts with none.
    pub fn ledger_closed(&mut self) {
        if self.last_ledger.closed() {
            self.remember_last_ledger();
        }
    }

    /// Writes the changed Last Ledger now, not only at quit, so a crash or a kill still reopens
    /// the right Ledger (#1928). A failed write is logged; the quit save tries again.
    fn remember_last_ledger(&mut self) {
        self.held.last_ledger = self.last_ledger.path().map(Path::to_path_buf);
        if let Err(error) = self.write() {
            tracing::warn!(%error, "Failed to remember the last Ledger in the state file");
        }
    }

    /// The quit save: folds `live` into what the file holds by the quit's fallback rules and writes
    /// it. A failure is logged.
    pub fn save_at_quit(&mut self, live: AtQuit) {
        self.held = at_quit(&self.held, live, self.last_ledger.path());
        if let Err(error) = self.write() {
            tracing::error!(%error, "Failed to save the Desktop's state at quit");
        }
    }

    /// Writes what the file holds; a no-op with nowhere to save, since losing restart persistence
    /// isn't worth failing over.
    fn write(&self) -> crate::Result<()> {
        match &self.path {
            Some(path) => save_to(path, &self.held),
            None => Ok(()),
        }
    }
}

/// The state the quit save writes: where the person is, and what the file `held` where the Shell
/// has nothing of its own (with no Ledger open there is no Documents page, so the Documents state
/// stays, and so does the noun unless Settings is showing, for Start view's `last`).
fn at_quit(held: &PersistedState, live: AtQuit, last_ledger: Option<&Path>) -> PersistedState {
    let (noun, documents_mode, documents_scope, documents_sort) = match live.documents {
        Some((mode, scope, sort)) => (
            live.noun,
            Some(mode.id().to_string()),
            Some(scope.id()),
            Some(sort.id().to_string()),
        ),
        None => (
            noun_at_quit(live.ledger_open, live.noun, held.noun),
            held.documents_mode.clone(),
            held.documents_scope.clone(),
            held.documents_sort.clone(),
        ),
    };
    PersistedState {
        noun,
        settings_page: Some(settings_page_at_quit(
            live.ledger_open,
            live.settings_page,
            held.settings_page.as_deref(),
        )),
        explorer_filters: live.explorer_filters,
        documents_mode,
        documents_scope,
        documents_sort,
        window: Some(live.window),
        last_ledger: last_ledger.map(Path::to_path_buf),
    }
}

/// The noun the state file remembers at quit, which `last` lands on next time: the one showing,
/// unless no Ledger is open, when the Shell can only show the Dashboard or Settings and a noun
/// remembered from a run with one open stays, unless Settings is showing.
fn noun_at_quit(ledger_open: bool, showing: Noun, remembered: Noun) -> Noun {
    if ledger_open || showing == Noun::Settings {
        showing
    } else {
        remembered
    }
}

/// The Settings page the state file remembers at quit: the one on show, unless no Ledger is open
/// and the remembered one is a This Ledger page, which start-up swapped for General and a later
/// start with a Ledger open should still restore.
fn settings_page_at_quit(
    ledger_open: bool,
    showing: SettingsPage,
    remembered: Option<&str>,
) -> String {
    match remembered {
        Some(id) if !ledger_open && SettingsPage::from_id(id).needs_ledger() => id.to_string(),
        _ => showing.id().to_string(),
    }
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
        let mut file = StateFile::load(Some(path.clone()));

        file.ledger_opened(Path::new("/x/a.pldb"));
        let loaded = load_from(&path);
        assert_eq!(loaded.noun, Noun::Bills);
        assert_eq!(loaded.last_ledger.as_deref(), Some(Path::new("/x/a.pldb")));

        file.ledger_closed();
        assert_eq!(load_from(&path).last_ledger, None);
        assert_eq!(load_from(&path).noun, Noun::Bills);
    }

    #[test]
    fn with_no_state_file_nothing_is_remembered_or_written() {
        let dir = tempfile::tempdir().expect("tempdir should be creatable");
        let mut file = StateFile::load(None);
        assert_eq!(file.held(), &PersistedState::default());
        assert_eq!(file.path(), None);

        file.ledger_opened(Path::new("/x/a.pldb"));
        file.save_at_quit(at_quit_on(Noun::Bills, None));
        file.ledger_closed();

        assert_eq!(
            std::fs::read_dir(dir.path()).expect("readable").count(),
            0,
            "nothing is written anywhere"
        );
    }

    #[test]
    fn a_state_file_that_is_missing_loads_the_default_state() {
        let dir = tempfile::tempdir().expect("tempdir should be creatable");
        let path = dir.path().join(STATE_FILE_NAME);

        let file = StateFile::load(Some(path.clone()));

        assert_eq!(file.held(), &PersistedState::default());
        assert_eq!(file.path(), Some(path.as_path()));
        assert_eq!(file.last_ledger(), None);
        assert!(!path.exists(), "loading writes nothing");
    }

    #[test]
    fn opening_a_ledger_writes_the_last_ledger_and_keeps_the_rest() {
        let dir = tempfile::tempdir().expect("tempdir should be creatable");
        let path = dir.path().join(STATE_FILE_NAME);
        std::fs::write(
            &path,
            r#"{"noun":"Bills","settings_page":"tags","window":{"x":1.0,"y":2.0,"width":3.0,"height":4.0}}"#,
        )
        .expect("write should succeed");
        let mut file = StateFile::load(Some(path.clone()));

        file.ledger_opened(Path::new("/x/a.pldb"));

        let loaded = load_from(&path);
        assert_eq!(loaded.last_ledger.as_deref(), Some(Path::new("/x/a.pldb")));
        assert_eq!(loaded.noun, Noun::Bills);
        assert_eq!(loaded.settings_page.as_deref(), Some("tags"));
        assert!(loaded.window.is_some());
        assert_eq!(file.last_ledger(), Some(Path::new("/x/a.pldb")));
    }

    #[test]
    fn opening_the_remembered_ledger_again_writes_nothing() {
        let dir = tempfile::tempdir().expect("tempdir should be creatable");
        let path = dir.path().join(STATE_FILE_NAME);
        std::fs::write(
            &path,
            r#"{"noun":"Bills","window":null,"last_ledger":"/x/a.pldb"}"#,
        )
        .expect("write should succeed");
        let before = std::fs::metadata(&path)
            .and_then(|metadata| metadata.modified())
            .expect("a modified time");
        let mut file = StateFile::load(Some(path.clone()));

        file.ledger_opened(Path::new("/x/a.pldb"));

        let after = std::fs::metadata(&path)
            .and_then(|metadata| metadata.modified())
            .expect("a modified time");
        assert_eq!(after, before, "the file is not written");
        assert_eq!(
            std::fs::read_to_string(&path).expect("readable"),
            r#"{"noun":"Bills","window":null,"last_ledger":"/x/a.pldb"}"#
        );
    }

    #[test]
    fn closing_the_ledger_clears_the_last_ledger() {
        let dir = tempfile::tempdir().expect("tempdir should be creatable");
        let path = dir.path().join(STATE_FILE_NAME);
        std::fs::write(
            &path,
            r#"{"noun":"Bills","window":null,"last_ledger":"/x/a.pldb"}"#,
        )
        .expect("write should succeed");
        let mut file = StateFile::load(Some(path.clone()));

        file.ledger_closed();

        assert_eq!(load_from(&path).last_ledger, None);
        assert_eq!(load_from(&path).noun, Noun::Bills);
        assert_eq!(file.last_ledger(), None);
    }

    fn window() -> WindowGeometry {
        WindowGeometry {
            x: 10.0,
            y: 20.0,
            width: 1280.0,
            height: 800.0,
        }
    }

    /// The Shell at quit showing `noun` on General, a Ledger open exactly when there is a
    /// Documents page, `documents`.
    fn at_quit_on(
        noun: Noun,
        documents: Option<(DocumentsMode, LibraryScope, LibrarySort)>,
    ) -> AtQuit {
        AtQuit {
            ledger_open: documents.is_some(),
            noun,
            settings_page: SettingsPage::General,
            documents,
            explorer_filters: ExplorerFilters::default(),
            window: window(),
        }
    }

    /// What the state file in `dir` holds after a quit from `live`, the file at start holding
    /// `held`.
    fn saved_at_quit(dir: &Path, held: &PersistedState, live: AtQuit) -> PersistedState {
        let path = dir.join(STATE_FILE_NAME);
        save_to(&path, held).expect("save should succeed");
        let mut file = StateFile::load(Some(path.clone()));
        file.save_at_quit(live);
        let saved = load_from(&path);
        assert_eq!(file.held(), &saved, "what it holds is what it wrote");
        saved
    }

    #[test]
    fn the_noun_at_quit_keeps_the_remembered_one_while_no_ledger_is_open() {
        let dir = tempfile::tempdir().expect("tempdir should be creatable");
        let held = PersistedState {
            noun: Noun::Bills,
            ..Default::default()
        };
        for (ledger_open, showing, saved) in [
            (true, Noun::Dashboard, Noun::Dashboard),
            (false, Noun::Dashboard, Noun::Bills),
            (false, Noun::Settings, Noun::Settings),
        ] {
            let live = AtQuit {
                ledger_open,
                ..at_quit_on(showing, None)
            };
            assert_eq!(saved_at_quit(dir.path(), &held, live).noun, saved);
        }
    }

    #[test]
    fn with_no_ledger_open_a_remembered_this_ledger_settings_page_is_kept_at_quit() {
        let dir = tempfile::tempdir().expect("tempdir should be creatable");
        for (ledger_open, showing, remembered, saved) in [
            (false, SettingsPage::General, "units", "units"),
            (false, SettingsPage::Display, "general", "display"),
            (true, SettingsPage::General, "units", "general"),
        ] {
            let held = PersistedState {
                settings_page: Some(remembered.to_string()),
                ..Default::default()
            };
            let live = AtQuit {
                ledger_open,
                settings_page: showing,
                ..at_quit_on(Noun::Settings, None)
            };
            assert_eq!(
                saved_at_quit(dir.path(), &held, live)
                    .settings_page
                    .as_deref(),
                Some(saved)
            );
        }
    }

    #[test]
    fn with_no_ledger_open_the_quit_keeps_the_held_documents_state() {
        let dir = tempfile::tempdir().expect("tempdir should be creatable");
        let held = PersistedState {
            documents_mode: Some("inbox".to_string()),
            documents_scope: Some("type:receipts".to_string()),
            documents_sort: Some("expiring".to_string()),
            ..Default::default()
        };

        let saved = saved_at_quit(dir.path(), &held, at_quit_on(Noun::Dashboard, None));

        assert_eq!(saved.documents_mode.as_deref(), Some("inbox"));
        assert_eq!(saved.documents_scope.as_deref(), Some("type:receipts"));
        assert_eq!(saved.documents_sort.as_deref(), Some("expiring"));
        assert_eq!(saved.window, Some(window()));
    }

    #[test]
    fn with_a_ledger_open_the_quit_writes_the_live_documents_state() {
        let dir = tempfile::tempdir().expect("tempdir should be creatable");
        let held = PersistedState {
            documents_mode: Some("inbox".to_string()),
            documents_scope: Some("type:receipts".to_string()),
            documents_sort: Some("expiring".to_string()),
            ..Default::default()
        };
        let live = at_quit_on(
            Noun::Documents,
            Some((
                DocumentsMode::Library,
                LibraryScope::All,
                LibrarySort::Newest,
            )),
        );

        let saved = saved_at_quit(dir.path(), &held, live);

        assert_eq!(saved.noun, Noun::Documents);
        assert_eq!(saved.documents_mode.as_deref(), Some("library"));
        assert_eq!(saved.documents_scope.as_deref(), Some("all"));
        assert_eq!(saved.documents_sort.as_deref(), Some("newest"));
    }

    #[test]
    fn the_quit_writes_the_last_ledger_it_holds() {
        let dir = tempfile::tempdir().expect("tempdir should be creatable");
        let path = dir.path().join(STATE_FILE_NAME);
        let mut file = StateFile::load(Some(path.clone()));
        file.ledger_opened(Path::new("/x/a.pldb"));

        file.save_at_quit(at_quit_on(Noun::Dashboard, None));

        assert_eq!(
            load_from(&path).last_ledger.as_deref(),
            Some(Path::new("/x/a.pldb"))
        );
    }
}
