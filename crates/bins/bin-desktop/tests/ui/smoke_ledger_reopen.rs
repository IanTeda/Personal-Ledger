//! The Ledger reopen end-to-end smoke test (#1928): the Desktop's real start-up, real SQLite files
//! and a real state file in a tempdir. On start's Reopen last Ledger opens the Ledger the last run
//! left open however it ended: `:exit`, the window manager closing the window, or a crash, since the
//! state file names the Ledger as it opens. `:close` leaves none to reopen, and a remembered file
//! that won't open stays remembered. A write made just before a window close is in the file. Each
//! restart reads the state file once and hands that `StateFile` to `bin_desktop::start_on` and the
//! Shell, as `main` does. Run with the other smoke tests (`mise run end-to-end-ui smoke`).

use super::common;

use std::path::{Path, PathBuf};

use bin_desktop::{
    Started,
    persistence::{PersistedState, StateFile},
    shell::router::SettingsTagsSnapshot,
};
use common::{Device, Harness, new_ledger, state_file};
use gpui::TestAppContext;

/// The state file at `state`, read once as `main` reads it.
fn load(state: &Path) -> StateFile {
    StateFile::load(Some(state.to_path_buf()))
}

/// Start-up on a configuration naming no file, so On start's Reopen last Ledger reads
/// `state_file`.
fn start(state_file: &StateFile) -> Started {
    bin_desktop::start_on(&lib_config::Config::default(), state_file, common::today())
}

/// The Shell on what start-up made of `state_file`, which it then holds and writes, as `run`
/// builds it.
fn starting<'a>(app: &'a mut TestAppContext, state_file: StateFile) -> Harness<'a> {
    let started = start(&state_file);
    Harness::starting_on(app, started, state_file, Device::default())
}

/// A restart on the state file in `dir`, browsing `dir`.
fn restart<'a>(app: &'a mut TestAppContext, dir: &Path) -> Harness<'a> {
    let mut ui = starting(app, load(&state_file(dir)));
    ui.browse_from(dir);
    ui
}

/// A state file at `state` remembering `ledger`, as a run that left it open wrote it.
fn remembering(state: &Path, ledger: &Path) {
    let saved = bin_desktop::persistence::save_to(
        state,
        &PersistedState {
            last_ledger: lib_core::LastLedger::at_start(Some(ledger.to_path_buf())),
            ..Default::default()
        },
    );
    assert!(saved.is_ok(), "the state file is written: {saved:?}");
}

/// What the state file `ui`'s Shell writes remembers now, as the next start reads it.
fn remembered(ui: &mut Harness<'_>) -> Option<PathBuf> {
    ui.persisted().last_ledger.path().map(Path::to_path_buf)
}

/// `:new` a Ledger file `name`.pldb in the folder the explorer browses, on the Dialog's defaults.
fn create(ui: &mut Harness<'_>, name: &str) {
    ui.press(": n e w enter");
    ui.type_word(name);
    ui.press("enter");
    assert_eq!(ui.dialog(), Some("CreateLedger"));
    ui.press("enter");
    ui.press("ctrl-enter");
    assert!(
        ui.read(|shell| shell.ledger_open()),
        "the created Ledger is open"
    );
}

/// `:open` the explorer's row `row` in the folder it browses.
fn open_row(ui: &mut Harness<'_>, row: usize) {
    ui.press(": o p e n enter");
    ui.click(&format!("explorer-row-{row}"));
    ui.click("explorer-open");
}

/// The Open Ledger's file after a restart on `dir`'s state file, `None` with none open.
fn reopened(dir: &Path) -> Option<PathBuf> {
    start(&load(&state_file(dir))).path().map(Path::to_path_buf)
}

#[gpui::test]
fn a_ledger_open_when_the_window_manager_closes_the_window_reopens(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let path = dir.path().join("teda.pldb");
    {
        let mut ui = restart(app, dir.path());
        assert!(!ui.read(|shell| shell.ledger_open()), "the first run");
        create(&mut ui, "teda");

        assert!(!ui.close_window(), "the window stays for the quit save");
        assert_eq!(remembered(&mut ui), Some(path.clone()));
        assert!(ui.persisted().window.is_some(), "the quit save ran");
    }

    assert_eq!(reopened(dir.path()), Some(path));
}

#[gpui::test]
fn a_write_made_just_before_a_window_close_is_in_the_file(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let path = dir.path().join("ledger.pldb");
    new_ledger(&path);
    remembering(&state_file(dir.path()), &path);
    {
        let mut ui = restart(app, dir.path());
        assert_eq!(ui.ledger_path(), Some(path.clone()));
        ui.press("g s");
        ui.click("settings-index-Tags");
        ui.press("l");
        ui.press("n h o l i d a y enter");
        ui.close_window();
    }

    let mut ui = restart(app, dir.path());
    assert_eq!(ui.ledger_path(), Some(path));
    ui.press("g s");
    ui.click("settings-index-Tags");
    let names = ui.settings::<SettingsTagsSnapshot>().tag_names;
    assert!(names.iter().any(|name| name == "holiday"), "{names:?}");
}

#[gpui::test]
fn a_ledger_open_at_exit_reopens(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let path = dir.path().join("teda.pldb");
    {
        let mut ui = restart(app, dir.path());
        create(&mut ui, "teda");
        ui.press(": e x i t enter");
        assert!(ui.persisted().window.is_some(), "the quit save ran");
    }

    assert_eq!(reopened(dir.path()), Some(path));
}

#[gpui::test]
fn close_then_a_window_close_starts_with_no_ledger_open(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    {
        let mut ui = restart(app, dir.path());
        create(&mut ui, "teda");
        ui.press(": c l o s e enter");
        ui.close_window();
        assert_eq!(remembered(&mut ui), None);
    }

    assert!(matches!(
        start(&load(&state_file(dir.path()))),
        Started::NoLedger
    ));
}

#[gpui::test]
fn a_ledger_opened_before_a_crash_still_reopens(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let path = dir.path().join("ledger.pldb");
    new_ledger(&path);
    {
        let mut ui = restart(app, dir.path());
        open_row(&mut ui, 0);
        assert_eq!(ui.ledger_path(), Some(path.clone()));
        // Dropped with no quit, as a crash or a kill leaves it.
    }

    assert_eq!(reopened(dir.path()), Some(path));
}

#[gpui::test]
fn open_replaces_the_remembered_ledger(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let household = dir.path().join("a-household.pldb");
    let business = dir.path().join("b-business.pldb");
    new_ledger(&household);
    new_ledger(&business);
    remembering(&state_file(dir.path()), &household);
    {
        let mut ui = restart(app, dir.path());
        assert_eq!(ui.ledger_path(), Some(household));
        open_row(&mut ui, 1);
        assert_eq!(ui.ledger_path(), Some(business.clone()));
        ui.close_window();
    }

    assert_eq!(reopened(dir.path()), Some(business));
}

#[gpui::test]
fn a_missing_remembered_ledger_stays_remembered(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let missing = dir.path().join("unmounted.pldb");
    let state = state_file(dir.path());
    remembering(&state, &missing);

    let state_file = load(&state);
    let started = start(&state_file);
    assert!(matches!(&started, Started::Failed { path, .. } if *path == missing));
    let mut ui = Harness::starting_on(app, started, state_file, Device::default());
    let toast = ui.toasts().visible.pop().expect("an Error Toast says why");
    assert_eq!(toast.kind, "Error");
    assert!(!ui.read(|shell| shell.ledger_open()));
    ui.close_window();

    assert_eq!(remembered(&mut ui), Some(missing));
    assert!(ui.persisted().window.is_some(), "the quit save ran");
}
