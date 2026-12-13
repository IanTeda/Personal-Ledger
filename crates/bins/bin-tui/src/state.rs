//! What the TUI remembers for itself between runs, in `tui-state.json`: the Ledger open when it
//! last quit (ADR-0051) and the View showing then, for Start view's `last` (ADR-0053). Never a choice the person made: a device's settings are Configuration in
//! `personal-ledger.conf` (ADR-0053). The Desktop remembers its own in `desktop-state.json`.
//!
//! A small JSON file in the state directory, not `lib_config`'s INI: that is Configuration a
//! person edits by hand, and this is state the TUI writes for itself: the Ledger as it opens and
//! closes, and both at every quit. A file from a
//! release that kept Preferences here still loads; they are not migrated.

use std::path::{Path, PathBuf};

use lib_core::LastLedger;
use serde::{Deserialize, Serialize};

use crate::Result;

/// Directory name under the platform's state directory, as the Desktop names its own.
const APPLICATION_NAME: &str = "personal-ledger";

/// The state file's name in its directory.
pub const STATE_FILE_NAME: &str = "tui-state.json";

/// What survives a restart. `Default` is "nothing kept yet", every field defaults on its own and
/// an unknown one is ignored, so a file from an older release still loads.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TuiState {
    /// The Ledger file open last, which On start's Reopen last Ledger opens: written as a Ledger
    /// opens and cleared by `:close`, so `:close` then quit forgets it. A remembered file that
    /// failed to open at start stays.
    pub last_ledger: LastLedger,
    /// The View showing when the TUI last quit, by the word `start_view` spells it, which Start
    /// view's `last` lands on. `None` when it was one Start view can't name.
    pub last_view: Option<String>,
}

/// Where the state file lives: `dirs::state_dir()` (Linux's `$XDG_STATE_HOME`), else
/// `dirs::data_local_dir()` on platforms with no separate state directory, as the Desktop's is.
pub fn state_file_path() -> Option<PathBuf> {
    dirs::state_dir()
        .or_else(dirs::data_local_dir)
        .map(|dir| dir.join(APPLICATION_NAME).join(STATE_FILE_NAME))
}

/// Loads the state from `path`. A missing, unreadable or unparseable file loads as nothing kept:
/// there is nothing a person could do to fix it, and refusing to start would be worse.
pub fn load_from(path: &Path) -> TuiState {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|contents| serde_json::from_str(&contents).ok())
        .unwrap_or_default()
}

/// Saves `state` to `path`, creating its directory if needed.
pub fn save_to(path: &Path, state: &TuiState) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let contents = serde_json::to_string_pretty(state)?;
    std::fs::write(path, contents)?;
    Ok(())
}

/// The TUI's state file: where it lives and what it holds, read once as the Shell is given it and
/// written from what it holds, never read again, as the Desktop's `StateFile` is (#1930). With no
/// location (a platform with no state directory) every write is a no-op.
#[derive(Debug, Clone, Default)]
pub struct StateFile {
    path: Option<PathBuf>,
    held: TuiState,
}

impl StateFile {
    /// Reads the state file at `path` (the TUI's is [`state_file_path`]), nothing kept when it is
    /// missing or unreadable, or with no `path`, which also means nowhere to save.
    pub fn load(path: Option<PathBuf>) -> Self {
        let held = path.as_deref().map(load_from).unwrap_or_default();
        Self { path, held }
    }

    /// The Last Ledger: the Open Ledger's file, else the one remembered at start (kept when it
    /// failed to open), `None` after `:close`.
    pub fn last_ledger(&self) -> &LastLedger {
        &self.held.last_ledger
    }

    /// The View showing at the last quit, which Start view's `last` lands on.
    pub fn last_view(&self) -> Option<&str> {
        self.held.last_view.as_deref()
    }

    /// A Ledger is now open at `path`, so it is the one On start reopens.
    pub fn ledger_opened(&mut self, path: &Path) {
        if self.held.last_ledger.opened(path) {
            self.remember_last_ledger();
        }
    }

    /// `:close` left no Ledger open, so the next start opens none.
    pub fn ledger_closed(&mut self) {
        if self.held.last_ledger.closed() {
            self.remember_last_ledger();
        }
    }

    /// Writes the changed Last Ledger now, not only at quit, so a crash or a kill still reopens
    /// the right Ledger (#1928). A failed write is logged; the quit save tries again.
    fn remember_last_ledger(&self) {
        if let Err(error) = self.write() {
            tracing::warn!(%error, "Failed to remember the last Ledger in the TUI's state file");
        }
    }

    /// The quit save: the View showing, `view`, beside the Last Ledger it holds. A failure is
    /// logged.
    pub fn save_at_quit(&mut self, view: Option<&str>) {
        self.held.last_view = view.map(str::to_string);
        if let Err(error) = self.write() {
            tracing::error!(%error, "Failed to save the TUI's state at quit");
        }
    }

    /// Writes what the file holds; a no-op with nowhere to save, which isn't worth failing over.
    fn write(&self) -> Result<()> {
        match &self.path {
            Some(path) => save_to(path, &self.held),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_or_corrupt_file_loads_as_nothing_kept() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join(STATE_FILE_NAME);
        assert_eq!(load_from(&path), TuiState::default());
        std::fs::write(&path, "not json").expect("write");
        assert_eq!(load_from(&path), TuiState::default());
    }

    #[test]
    fn saved_state_loads_back_through_a_new_directory() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join("nested").join(STATE_FILE_NAME);
        let state = TuiState {
            last_ledger: LastLedger::at_start(Some(PathBuf::from("/ledgers/household.pldb"))),
            last_view: Some("units".into()),
        };
        save_to(&path, &state).expect("save creates the directory");
        assert_eq!(load_from(&path), state);
        assert!(
            !std::fs::read_to_string(&path)
                .expect("saved")
                .contains("preferences"),
            "the state file holds no setting"
        );
    }

    #[test]
    fn a_file_that_kept_preferences_still_loads_its_last_ledger() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join(STATE_FILE_NAME);
        std::fs::write(
            &path,
            r#"{ "preferences": { "toasts_on": false }, "last_ledger": "/ledgers/a.pldb" }"#,
        )
        .expect("write");
        assert_eq!(
            load_from(&path).last_ledger.path(),
            Some(Path::new("/ledgers/a.pldb"))
        );
    }

    #[test]
    fn a_ledger_change_writes_the_last_ledger_and_keeps_the_view() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join(STATE_FILE_NAME);
        std::fs::write(&path, r#"{ "last_view": "units" }"#).expect("write");
        let mut file = StateFile::load(Some(path.clone()));

        file.ledger_opened(Path::new("/ledgers/a.pldb"));
        assert_eq!(
            load_from(&path),
            TuiState {
                last_ledger: LastLedger::at_start(Some(PathBuf::from("/ledgers/a.pldb"))),
                last_view: Some("units".into()),
            }
        );
        file.ledger_closed();
        assert_eq!(load_from(&path).last_ledger.path(), None);
        assert_eq!(load_from(&path).last_view.as_deref(), Some("units"));
    }

    #[test]
    fn the_quit_saves_the_view_beside_the_last_ledger() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join(STATE_FILE_NAME);
        let mut file = StateFile::load(Some(path.clone()));
        file.ledger_opened(Path::new("/ledgers/a.pldb"));

        file.save_at_quit(Some("payees"));

        let saved = load_from(&path);
        assert_eq!(saved.last_ledger.path(), Some(Path::new("/ledgers/a.pldb")));
        assert_eq!(saved.last_view.as_deref(), Some("payees"));
    }

    #[test]
    fn with_no_state_file_nothing_is_written() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let mut file = StateFile::load(None);
        file.ledger_opened(Path::new("/ledgers/a.pldb"));
        file.save_at_quit(Some("units"));
        file.ledger_closed();
        assert_eq!(
            std::fs::read_dir(dir.path()).expect("readable").count(),
            0,
            "nothing is written anywhere"
        );
    }
}
