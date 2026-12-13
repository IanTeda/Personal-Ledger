//! # On start
//!
//! Which Ledger file, if any, a Client opens as it starts (#872, ADR-0051): the On start
//! Preference, the Last Ledger a Client remembers, and the one resolver both Clients ask at start.

use std::path::{Path, PathBuf};

/// The On start Preference: Client-scoped, so each device starts its own way.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OnStart {
    /// Reopen the Ledger open when the Client last quit, or none if none was.
    #[default]
    ReopenLastLedger,
    /// Start with no Ledger open, whatever was open at the last quit.
    NoLedger,
}

/// The Last Ledger: the Ledger file a Client remembers for On start. The Open Ledger's file, else
/// the one remembered at start (kept when it failed to open), `None` after `:close` (#1928).
///
/// Only the path: each Client keeps its own state file, writing it when [`Self::opened`] or
/// [`Self::closed`] says the value changed, so `lib-core` stays free of I/O. It serialises as the
/// bare path, or `null` for none, so a state file holds it as its one owner of the value.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(transparent)]
pub struct LastLedger(Option<PathBuf>);

impl LastLedger {
    /// What the state file held as the Client started. A remembered file that fails to open is
    /// never passed to [`Self::opened`], so it stays remembered for the next start.
    pub fn at_start(remembered: Option<PathBuf>) -> Self {
        Self(remembered)
    }

    /// A Ledger is now open at `path`. Whether the value changed, so the state file needs writing.
    pub fn opened(&mut self, path: &Path) -> bool {
        if self.0.as_deref() == Some(path) {
            return false;
        }
        self.0 = Some(path.to_path_buf());
        true
    }

    /// `:close` left no Ledger open. Whether the value changed, so the state file needs writing.
    pub fn closed(&mut self) -> bool {
        self.0.take().is_some()
    }

    /// The remembered Ledger file, `None` for none.
    pub fn path(&self) -> Option<&Path> {
        self.0.as_deref()
    }

    /// The Ledger file a Client opens as it starts, or `None` to start with no Ledger open.
    ///
    /// An explicit `file` (Configuration: `--file`, the environment or a config file) is the
    /// person asking for that file this run, so it outranks the Preference.
    pub fn to_open(&self, on_start: OnStart, file: Option<&Path>) -> Option<PathBuf> {
        match (file, on_start) {
            (Some(file), _) => Some(file.to_path_buf()),
            (None, OnStart::ReopenLastLedger) => self.0.clone(),
            (None, OnStart::NoLedger) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn remembering(path: &str) -> LastLedger {
        LastLedger::at_start(Some(PathBuf::from(path)))
    }

    #[test]
    fn an_explicit_file_wins_over_the_preference_and_the_remembered_ledger() {
        let file = Path::new("/ledgers/explicit.pldb");
        let last = remembering("/ledgers/last.pldb");
        for on_start in [OnStart::ReopenLastLedger, OnStart::NoLedger] {
            assert_eq!(
                last.to_open(on_start, Some(file)),
                Some(PathBuf::from("/ledgers/explicit.pldb"))
            );
        }
    }

    #[test]
    fn reopen_last_ledger_opens_the_remembered_ledger() {
        assert_eq!(
            remembering("/ledgers/last.pldb").to_open(OnStart::ReopenLastLedger, None),
            Some(PathBuf::from("/ledgers/last.pldb"))
        );
    }

    #[test]
    fn reopen_last_ledger_with_none_remembered_starts_with_no_ledger_open() {
        assert_eq!(
            LastLedger::at_start(None).to_open(OnStart::ReopenLastLedger, None),
            None
        );
    }

    #[test]
    fn start_with_no_ledger_open_ignores_the_remembered_ledger() {
        assert_eq!(
            remembering("/ledgers/last.pldb").to_open(OnStart::NoLedger, None),
            None
        );
    }

    #[test]
    fn at_start_keeps_the_remembered_file() {
        assert_eq!(
            remembering("/ledgers/last.pldb").path(),
            Some(Path::new("/ledgers/last.pldb"))
        );
        assert_eq!(LastLedger::at_start(None).path(), None);
    }

    #[test]
    fn opening_another_file_replaces_it() {
        let mut last = remembering("/ledgers/last.pldb");
        assert!(last.opened(Path::new("/ledgers/other.pldb")));
        assert_eq!(last.path(), Some(Path::new("/ledgers/other.pldb")));
    }

    #[test]
    fn opening_the_remembered_file_again_changes_nothing() {
        let mut last = remembering("/ledgers/last.pldb");
        assert!(!last.opened(Path::new("/ledgers/last.pldb")));
        assert_eq!(last.path(), Some(Path::new("/ledgers/last.pldb")));
    }

    #[test]
    fn closing_clears_it() {
        let mut last = remembering("/ledgers/last.pldb");
        assert!(last.closed());
        assert_eq!(last.path(), None);
    }

    #[test]
    fn closing_with_none_remembered_changes_nothing() {
        let mut last = LastLedger::at_start(None);
        assert!(!last.closed());
        assert_eq!(last.path(), None);
    }

    #[test]
    fn opening_after_closing_remembers_again() {
        let mut last = remembering("/ledgers/last.pldb");
        last.closed();
        assert!(last.opened(Path::new("/ledgers/last.pldb")));
        assert_eq!(last.path(), Some(Path::new("/ledgers/last.pldb")));
    }

    #[test]
    fn it_serialises_as_the_bare_path_or_null() {
        let last = remembering("/ledgers/last.pldb");
        let json = serde_json::to_string(&last).expect("serialises");
        assert_eq!(json, r#""/ledgers/last.pldb""#);
        assert_eq!(
            serde_json::from_str::<LastLedger>(&json).expect("deserialises"),
            last
        );
        assert_eq!(
            serde_json::to_string(&LastLedger::default()).expect("serialises"),
            "null"
        );
        assert_eq!(
            serde_json::from_str::<LastLedger>("null").expect("deserialises"),
            LastLedger::default()
        );
    }

    #[test]
    fn reopen_last_ledger_is_the_default() {
        assert_eq!(OnStart::default(), OnStart::ReopenLastLedger);
    }
}
