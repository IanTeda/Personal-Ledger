//! What the TUI remembers for itself between runs, in `tui-state.json`: the Ledger open when it
//! last quit (ADR-0051) and the View showing then, for Start view's `last` (ADR-0053). Never a choice the person made: a device's settings are Configuration in
//! `personal-ledger.conf` (ADR-0053). The Desktop remembers its own in `desktop-state.json`.
//!
//! A small JSON file in the state directory, not `lib_config`'s INI: that is Configuration a
//! person edits by hand, and this is state the TUI writes for itself: the Ledger as it opens and
//! closes, and both at every quit. A file from a
//! release that kept Preferences here still loads; they are not migrated.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::Result;

/// Directory name under the platform's state directory, as the Desktop names its own.
const APPLICATION_NAME: &str = "personal-ledger";

const STATE_FILE_NAME: &str = "tui-state.json";

/// What survives a restart. `Default` is "nothing kept yet", every field defaults on its own and
/// an unknown one is ignored, so a file from an older release still loads.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TuiState {
    /// The Ledger file open last, which On start's Reopen last Ledger opens: written as a Ledger
    /// opens and cleared by `:close`, so `:close` then quit forgets it. A remembered file that
    /// failed to open at start stays. `None` when none is.
    pub last_ledger: Option<PathBuf>,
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

/// Loads from the state file at `path` (the TUI's is [`state_file_path`]), or nothing kept with
/// no `path`, a platform with no state directory.
pub fn load(path: Option<&Path>) -> TuiState {
    path.map(load_from).unwrap_or_default()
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

/// Saves to the state file at `path`; with no `path` there is nowhere to keep it, which isn't
/// worth failing the quit over.
pub fn save(path: Option<&Path>, state: &TuiState) -> Result<()> {
    match path {
        Some(path) => save_to(path, state),
        None => Ok(()),
    }
}

/// Writes `last_ledger` into the state file at `path`, keeping the View it holds, as a Ledger opens
/// or `:close` leaves none, so a crash or a kill still reopens the right Ledger (#1928). A no-op
/// with no `path`, as [`save`] is.
pub fn remember_ledger(path: Option<&Path>, last_ledger: Option<&Path>) -> Result<()> {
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
            last_ledger: Some(PathBuf::from("/ledgers/household.pldb")),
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
            load_from(&path).last_ledger,
            Some(PathBuf::from("/ledgers/a.pldb"))
        );
    }

    #[test]
    fn remembering_the_ledger_keeps_the_view() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join(STATE_FILE_NAME);
        std::fs::write(&path, r#"{ "last_view": "units" }"#).expect("write");

        remember_ledger(Some(&path), Some(Path::new("/ledgers/a.pldb"))).expect("written");
        assert_eq!(
            load_from(&path),
            TuiState {
                last_ledger: Some(PathBuf::from("/ledgers/a.pldb")),
                last_view: Some("units".into()),
            }
        );
        remember_ledger(Some(&path), None).expect("written");
        assert_eq!(load_from(&path).last_ledger, None);
        assert!(remember_ledger(None, None).is_ok(), "nowhere to keep it");
    }
}
