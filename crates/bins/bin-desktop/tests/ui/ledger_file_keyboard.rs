//! Start-up and the Ledger file, driven by the keyboard (#977): the Desktop starts with no Ledger
//! open unless On start or `file` names one, a named file that is missing or won't open leaves none
//! open and says so, and with none open every key that needs a Ledger is refused on the status line
//! while `:open`, `:new`, Help and the This device Settings pages still run. State is read back
//! from `Root`. `:open`'s file explorer picks a file by mouse alone (01-shell's "Row click selects
//! it"), so opening one is `ledger_file_mouse.rs`'s; here `:open` and `esc` run from the keys (#978).
//! `:new` names its file in a focused File name field, so creating one runs from the keys here
//! (#980): a fresh name opens the Create ledger Dialog (#1068), which asks for the base Unit and
//! writes nothing until Create, then creates the Ledger with what every new Ledger starts with
//! (#1067) and opens it, making a Data folder that isn't there yet; Esc leaves what was open and writes nothing, a
//! name already in the folder is refused
//! inline, as is one whose SQLite journal is still there, and a folder it can't write keeps the
//! Open Ledger. Start view (#983) chooses where it
//! lands: each value with a Ledger open, and with none, where a noun lands on the Dashboard.
//! The Create ledger Dialog is staged Base unit → Ledger (#1358): `enter` and `ctrl-enter` are Next
//! on Base unit and Create on Ledger, which asks the Ledger name (from the file name), Owner and
//! Financial year starts and refuses a blank or over-long name; `esc` closes an open list, goes
//! Back on Ledger keeping everything, and cancels on Base unit; `tab` cycles within the stage.

use super::common;
use lib_database::Domain;

use bin_desktop::{
    Started,
    navigation::nav::{InputMode, Noun},
    persistence::PersistedState,
};
use common::{Harness, config_for, new_ledger};
use gpui::TestAppContext;
use lib_core::StartView;

/// The state file of a run that last showed `noun` on Settings' `page`.
fn remembering(noun: Noun, page: &str) -> PersistedState {
    PersistedState {
        noun,
        settings_page: Some(page.to_string()),
        ..Default::default()
    }
}

#[gpui::test]
fn with_no_ledger_named_the_desktop_starts_on_the_dashboard_with_none_open(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::starting(app, Started::NoLedger, remembering(Noun::Bills, "units"));

    assert!(!ui.read(|shell| shell.ledger_open()));
    assert_eq!(ui.noun(), Noun::Dashboard, "whatever noun it last showed");
    assert!(ui.is_drawn("no-ledger-open"));
    assert!(ui.is_drawn("no-ledger-new"));
    assert!(ui.toasts().visible.is_empty(), "nothing went wrong to say");
}

#[gpui::test]
fn a_missing_named_ledger_starts_with_none_open_creates_nothing_and_says_so(
    app: &mut TestAppContext,
) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let missing = dir.path().join("missing.pldb");

    let started = bin_desktop::start_on(
        &config_for(&missing),
        &bin_desktop::persistence::StateFile::load(None),
        common::today(),
    );
    assert!(matches!(&started, Started::Failed { path, .. } if *path == missing));
    let mut ui = Harness::starting(app, started, PersistedState::default());

    assert!(!missing.exists(), "start-up never creates a Ledger file");
    assert!(!ui.read(|shell| shell.ledger_open()));
    assert_eq!(ui.noun(), Noun::Dashboard);
    let toast = ui
        .toasts()
        .visible
        .pop()
        .expect("a Toast says the Ledger didn't open");
    assert_eq!(toast.kind, "Error");
    assert_eq!(
        toast.text,
        "Couldn't open ledger missing.pldb: no such file"
    );
}

#[gpui::test]
fn a_named_ledger_that_opens_starts_on_it_on_the_dashboard(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let config = new_ledger(&dir.path().join("ledger.pldb"));

    let started = bin_desktop::start_on(
        &config,
        &bin_desktop::persistence::StateFile::load(None),
        common::today(),
    );
    assert!(matches!(started, Started::Opened { .. }));
    let mut ui = Harness::starting(app, started, remembering(Noun::Bills, "units"));

    assert!(ui.read(|shell| shell.ledger_open()));
    assert_eq!(
        ui.noun(),
        Noun::Dashboard,
        "Start view's default, whatever noun it last showed"
    );
    assert_eq!(ui.unit_codes(), ["AUD", "BTC", "VAS"]);
}

/// The Shell started on a new Ledger file in `dir`, under Start view `start_view`, from a state
/// file that last showed `noun` on Settings' `page`.
fn landing_on<'a>(
    app: &'a mut TestAppContext,
    dir: &tempfile::TempDir,
    start_view: StartView,
    noun: Noun,
    page: &str,
) -> Harness<'a> {
    let started = bin_desktop::start_on(
        &new_ledger(&dir.path().join("ledger.pldb")),
        &bin_desktop::persistence::StateFile::load(None),
        common::today(),
    );
    assert!(matches!(started, Started::Opened { .. }));
    starting_on(app, started, start_view, noun, page)
}

/// The Shell from `started`, under Start view `start_view`, from a state file that last showed
/// `noun` on Settings' `page`.
fn starting_on<'a>(
    app: &'a mut TestAppContext,
    started: Started,
    start_view: StartView,
    noun: Noun,
    page: &str,
) -> Harness<'a> {
    let mut config = lib_config::Config::default();
    config.general.start_view = start_view;
    Harness::starting_with(app, started, remembering(noun, page), &config)
}

#[gpui::test]
fn start_view_last_lands_on_the_noun_showing_at_the_last_quit(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let mut ui = landing_on(app, &dir, StartView::Last, Noun::Bills, "units");

    assert_eq!(ui.noun(), Noun::Bills);
}

#[gpui::test]
fn start_view_names_a_noun_to_land_on(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let mut ui = landing_on(
        app,
        &dir,
        StartView::Noun("budgets".into()),
        Noun::Bills,
        "units",
    );

    assert_eq!(ui.noun(), Noun::Budgets, "not the remembered noun");
}

#[gpui::test]
fn start_view_settings_lands_on_the_remembered_settings_page(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let mut ui = landing_on(app, &dir, StartView::Settings, Noun::Bills, "units");

    assert_eq!(ui.noun(), Noun::Settings);
    assert_eq!(
        ui.settings_frame().page,
        "Units",
        "the cursor on the remembered page"
    );
    assert!(!ui.settings_frame().page_focused);
    assert!(
        ui.is_drawn("settings-index-page"),
        "a start lands on the index"
    );
}

#[gpui::test]
fn start_view_naming_a_noun_the_desktop_doesnt_have_lands_on_the_dashboard(
    app: &mut TestAppContext,
) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let mut ui = landing_on(
        app,
        &dir,
        StartView::Noun("units".into()),
        Noun::Bills,
        "units",
    );

    assert_eq!(ui.noun(), Noun::Dashboard);
}

#[gpui::test]
fn with_no_ledger_open_start_view_naming_a_noun_lands_on_the_dashboard(app: &mut TestAppContext) {
    let mut ui = starting_on(
        app,
        Started::NoLedger,
        StartView::Noun("bills".into()),
        Noun::Budgets,
        "units",
    );

    assert_eq!(ui.noun(), Noun::Dashboard);
    assert!(ui.is_drawn("no-ledger-open"), "its no Ledger open content");
}

#[gpui::test]
fn with_no_ledger_open_start_view_last_lands_on_the_dashboard_for_a_noun(app: &mut TestAppContext) {
    let mut ui = starting_on(
        app,
        Started::NoLedger,
        StartView::Last,
        Noun::Bills,
        "units",
    );

    assert_eq!(ui.noun(), Noun::Dashboard);
    assert!(ui.is_drawn("no-ledger-open"));
}

#[gpui::test]
fn with_no_ledger_open_start_view_settings_lands_on_the_remembered_this_device_page(
    app: &mut TestAppContext,
) {
    let mut ui = starting_on(
        app,
        Started::NoLedger,
        StartView::Settings,
        Noun::Bills,
        "display",
    );

    assert_eq!(ui.noun(), Noun::Settings);
    assert_eq!(ui.settings_frame().page, "Display");
}

#[gpui::test]
fn with_no_ledger_open_start_view_settings_lands_on_general_for_a_this_ledger_page(
    app: &mut TestAppContext,
) {
    let mut ui = starting_on(
        app,
        Started::NoLedger,
        StartView::Settings,
        Noun::Bills,
        "units",
    );

    assert_eq!(ui.noun(), Noun::Settings);
    assert_eq!(ui.settings_frame().page, "General");
    assert!(!ui.refused_without_ledger(), "landing is not a refusal");
}

#[gpui::test]
fn a_g_jump_to_a_noun_that_needs_a_ledger_is_refused(app: &mut TestAppContext) {
    let mut ui = Harness::without_ledger(app);

    for jump in ["g t", "g f", "g w", "g b"] {
        ui.press(jump);
        assert_eq!(ui.noun(), Noun::Dashboard, "{jump} stays put");
        assert!(ui.refused_without_ledger(), "{jump} says why");
    }
    ui.press("g d");
    assert_eq!(ui.noun(), Noun::Dashboard);
    assert!(
        !ui.refused_without_ledger(),
        "the Dashboard stands without a Ledger"
    );
}

#[gpui::test]
fn committing_the_rail_to_a_noun_that_needs_a_ledger_is_refused(app: &mut TestAppContext) {
    let mut ui = Harness::without_ledger(app);

    ui.press("shift-tab");
    ui.press("j");
    ui.press("enter");
    assert_eq!(ui.noun(), Noun::Dashboard);
    assert!(ui.refused_without_ledger());
}

#[gpui::test]
fn g_s_opens_settings_on_the_remembered_this_device_page(app: &mut TestAppContext) {
    let mut ui = Harness::starting(
        app,
        Started::NoLedger,
        remembering(Noun::Dashboard, "display"),
    );

    ui.press("g s");
    assert_eq!(ui.noun(), Noun::Settings);
    assert_eq!(ui.settings_frame().page, "Display");
}

#[gpui::test]
fn g_s_opens_general_when_the_remembered_page_needs_a_ledger(app: &mut TestAppContext) {
    let mut ui = Harness::starting(app, Started::NoLedger, remembering(Noun::Settings, "units"));

    ui.press("g s");
    assert_eq!(ui.noun(), Noun::Settings);
    assert_eq!(ui.settings_frame().page, "General");
}

#[gpui::test]
fn a_palette_command_that_needs_a_ledger_is_unavailable_and_enter_runs_nothing(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::without_ledger(app);

    for command in [": u n i t s enter", ": t r a n s a c t i o n s enter"] {
        ui.press(command);
        assert_eq!(ui.noun(), Noun::Dashboard, "{command}");
        assert!(!ui.refused_without_ledger(), "{command}");
        assert_eq!(
            ui.read(|shell| shell.nav().mode()),
            InputMode::Command,
            "{command}: the palette stays open"
        );
        assert!(ui.read(|shell| shell.palette_snapshot()).is_some());
        ui.press("escape");
    }
}

#[gpui::test]
fn open_help_and_this_device_settings_run_with_no_ledger_open(app: &mut TestAppContext) {
    let mut ui = Harness::without_ledger(app);

    ui.press(": s e t t i n g s space d i s p l a y enter");
    assert_eq!(ui.noun(), Noun::Settings);
    assert_eq!(ui.settings_frame().page, "Display");
    assert!(!ui.refused_without_ledger());

    ui.press("?");
    assert!(ui.read(bin_desktop::shell::router::Root::help_open));
    ui.press("escape");

    ui.press(": o p e n enter");
    assert_eq!(
        ui.read(|shell| shell.nav().mode()),
        InputMode::Command,
        "the file explorer is open"
    );
    assert!(!ui.refused_without_ledger());
}

#[gpui::test]
fn stepping_the_settings_index_onto_a_this_ledger_page_is_refused(app: &mut TestAppContext) {
    let mut ui = Harness::without_ledger(app);
    ui.press("g s");

    ui.press("j j j j j");
    assert_eq!(
        ui.settings_frame().page,
        "About",
        "the last This device page"
    );
    ui.press("j");
    assert_eq!(ui.settings_frame().page, "About", "Ledger stays muted");
    assert!(ui.refused_without_ledger());
    ui.press("shift-g");
    assert_eq!(ui.settings_frame().page, "About");
    assert!(ui.refused_without_ledger());
}

#[gpui::test]
fn the_status_line_names_the_open_ledgers_file(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let path = dir.path().join("ledger.pldb");
    let started = bin_desktop::start_on(
        &new_ledger(&path),
        &bin_desktop::persistence::StateFile::load(None),
        common::today(),
    );
    let mut ui = Harness::starting(app, started, PersistedState::default());

    assert_eq!(ui.ledger_path(), Some(path.clone()));
    assert_eq!(
        ui.read(|shell| shell.ledger_label_snapshot()),
        path.display().to_string()
    );
}

#[gpui::test]
fn with_no_ledger_open_the_status_line_says_so(app: &mut TestAppContext) {
    let mut ui = Harness::without_ledger(app);

    assert_eq!(ui.ledger_path(), None);
    assert_eq!(
        ui.read(|shell| shell.ledger_label_snapshot()),
        "No ledger open…"
    );
}

#[gpui::test]
fn escape_closes_open_s_file_explorer_keeping_the_open_ledger(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let path = dir.path().join("ledger.pldb");
    let started = bin_desktop::start_on(
        &new_ledger(&path),
        &bin_desktop::persistence::StateFile::load(None),
        common::today(),
    );
    let mut ui = Harness::starting(app, started, PersistedState::default());
    ui.browse_from(dir.path());
    ui.press("g w");

    ui.press(": o p e n enter");
    assert_eq!(ui.read(|shell| shell.nav().mode()), InputMode::Command);
    ui.press("escape");

    assert_eq!(ui.read(|shell| shell.nav().mode()), InputMode::Normal);
    assert_eq!(ui.ledger_path(), Some(path));
    assert_eq!(ui.noun(), Noun::Bills);
    assert!(ui.toasts().visible.is_empty(), "nothing opened to say");
}

/// `:new`'s File name field: the name typed, and the file it clashes with, if any; `None` while
/// `:new`'s explorer isn't open.
fn file_name_field(ui: &mut Harness<'_>) -> Option<(String, Option<String>)> {
    assert!(ui.is_drawn("explorer-file-name"), "the File name field");
    ui.read(|shell| shell.explorer_file_name_snapshot())
}

#[gpui::test]
fn new_with_a_fresh_name_creates_the_ledger_file_and_opens_it(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let mut ui = Harness::without_ledger(app);
    ui.browse_from(dir.path());

    ui.press(": n e w enter");
    ui.press("t e d a 2 0 2 7");
    assert_eq!(
        file_name_field(&mut ui),
        Some(("teda2027".to_string(), None))
    );
    ui.press("enter");

    let created = dir.path().join("teda2027.pldb");
    assert_eq!(ui.dialog(), Some("CreateLedger"), "the Dialog asks first");
    assert_eq!(ui.dialog_value("code").as_deref(), Some("USD"));
    assert_eq!(ui.dialog_value("name").as_deref(), Some("US Dollar"));
    assert_eq!(ui.dialog_value("kind").as_deref(), Some("Currency"));
    assert!(!created.exists(), "nothing is written until Create");
    assert!(!ui.read(|shell| shell.ledger_open()));
    ui.press("enter");
    assert_eq!(
        ui.dialog_value("stage").as_deref(),
        Some("Ledger"),
        "enter is Next"
    );
    assert!(!created.exists(), "Next writes nothing");
    ui.press("enter");

    assert_eq!(ui.dialog(), None);
    assert!(created.is_file(), "the file written");
    assert_eq!(ui.ledger_path(), Some(created));
    assert_eq!(ui.noun(), Noun::Dashboard);
    assert_eq!(ui.read(|shell| shell.nav().mode()), InputMode::Normal);
    assert_eq!(
        ui.unit_codes(),
        ["USD"],
        "the Locale's Currency is the only Unit"
    );
    assert!(ui.dashboard_bills().is_empty(), "none of the sample rows");
    let toast = ui.toasts().visible.pop().expect("a Toast says so");
    assert_eq!(toast.kind, "Success");
    assert_eq!(toast.text, "Created ledger teda2027.pldb");
}

#[gpui::test]
fn new_makes_a_missing_data_folder_and_creates_the_ledger_in_it(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let data = dir.path().join("Documents").join("Personal Ledger");
    let mut ui = Harness::without_ledger(app);
    ui.browse_from(&data);

    ui.press(": n e w enter");
    assert!(data.is_dir(), "the Data folder made as `:new` opens");
    assert_eq!(
        ui.read(|shell| shell.explorer_snapshot())
            .map(|explorer| explorer.folder),
        Some(data.clone()),
        "the explorer opens in it, not the home folder"
    );
    ui.press("t e d a enter enter enter");

    let created = data.join("teda.pldb");
    assert!(created.is_file(), "the file written in the Data folder");
    assert_eq!(ui.ledger_path(), Some(created));
}

#[gpui::test]
fn up_and_down_step_the_create_ledger_dialogs_precision(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let mut ui = Harness::without_ledger(app);
    ui.browse_from(dir.path());

    ui.press(": n e w enter");
    ui.press("e m m a enter");
    assert_eq!(ui.dialog(), Some("CreateLedger"));
    ui.press("shift-tab");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("Precision"));
    ui.press("up up up down");

    assert_eq!(ui.dialog_value("precision").as_deref(), Some("4"));
    assert_eq!(ui.dialog_value("stage").as_deref(), Some("BaseUnit"));
}

#[gpui::test]
fn new_refuses_a_name_already_in_the_folder_inline_and_writes_nothing(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let existing = dir.path().join("teda.pldb");
    std::fs::write(&existing, "someone's file").expect("a writable file");
    let mut ui = Harness::without_ledger(app);
    ui.browse_from(dir.path());

    ui.press(": n e w enter");
    ui.press("t e d a");
    assert_eq!(
        file_name_field(&mut ui),
        Some(("teda".to_string(), Some("teda.pldb".to_string()))),
        "refused inline"
    );
    assert!(ui.is_drawn("explorer-name-taken"));
    ui.press("enter");

    assert_eq!(
        ui.read(|shell| shell.nav().mode()),
        InputMode::Command,
        "the explorer stays open"
    );
    assert!(!ui.read(|shell| shell.ledger_open()));
    assert_eq!(
        std::fs::read_to_string(&existing).ok().as_deref(),
        Some("someone's file"),
        "the file there is left alone"
    );

    ui.press("backspace backspace backspace backspace e m m a");
    assert_eq!(
        file_name_field(&mut ui),
        Some(("emma".to_string(), None)),
        "a free name is taken back"
    );
    ui.press("escape");
    assert_eq!(ui.read(|shell| shell.nav().mode()), InputMode::Normal);
    assert!(
        !dir.path().join("emma.pldb").exists(),
        "esc creates nothing"
    );
    assert!(ui.toasts().visible.is_empty());
}

#[gpui::test]
fn new_refuses_a_name_whose_journal_is_still_in_the_folder(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let journal = dir.path().join("teda.pldb-wal");
    std::fs::write(&journal, "an old Ledger's journal").expect("a writable file");
    let mut ui = Harness::without_ledger(app);
    ui.browse_from(dir.path());

    ui.press(": n e w enter");
    ui.press("t e d a");
    assert_eq!(
        file_name_field(&mut ui),
        Some(("teda".to_string(), Some("teda.pldb".to_string()))),
        "a stale journal would replay into the new Ledger"
    );
    ui.press("enter");

    assert!(!ui.read(|shell| shell.ledger_open()));
    assert!(!dir.path().join("teda.pldb").exists());
    assert!(journal.exists(), "the journal is left alone");
}

#[cfg(unix)]
#[gpui::test]
fn new_in_a_folder_it_cannot_write_keeps_the_open_ledger_and_says_why(app: &mut TestAppContext) {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().expect("a temporary directory");
    let path = dir.path().join("ledger.pldb");
    let started = bin_desktop::start_on(
        &new_ledger(&path),
        &bin_desktop::persistence::StateFile::load(None),
        common::today(),
    );
    let mut ui = Harness::starting(app, started, PersistedState::default());
    let locked = dir.path().join("locked");
    std::fs::create_dir(&locked).expect("a folder");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555))
        .expect("a read-only folder");
    ui.browse_from(&locked);
    ui.press("g w");

    ui.press(": n e w enter");
    ui.press("t e d a enter");
    assert_eq!(ui.dialog(), Some("CreateLedger"));
    ui.press("enter enter");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755))
        .expect("the folder writable again, for the clean-up");

    assert_eq!(ui.ledger_path(), Some(path), "the Open Ledger stays");
    assert_eq!(ui.noun(), Noun::Bills, "stays where it was");
    let toast = ui.toasts().visible.pop().expect("a Toast says why");
    assert_eq!(toast.kind, "Error");
    assert_eq!(
        toast.text,
        "Couldn't create ledger teda.pldb: it can't be written there"
    );
    assert!(!locked.join("teda.pldb").exists());
    assert_eq!(
        ui.dialog(),
        Some("CreateLedger"),
        "the Dialog stays for another try"
    );
    assert_eq!(
        ui.dialog_value("stage").as_deref(),
        Some("Ledger"),
        "on the Ledger stage"
    );
}

#[gpui::test]
fn esc_on_the_create_ledger_dialog_writes_nothing_and_leaves_the_open_ledger(
    app: &mut TestAppContext,
) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let path = dir.path().join("ledger.pldb");
    let started = bin_desktop::start_on(
        &new_ledger(&path),
        &bin_desktop::persistence::StateFile::load(None),
        common::today(),
    );
    let mut ui = Harness::starting(app, started, PersistedState::default());
    ui.browse_from(dir.path());
    ui.press("g w");

    ui.press(": n e w enter");
    ui.press("t e d a enter");
    assert_eq!(ui.dialog(), Some("CreateLedger"));
    ui.press("escape");

    assert_eq!(ui.dialog(), None);
    assert!(!dir.path().join("teda.pldb").exists(), "esc writes nothing");
    assert_eq!(ui.ledger_path(), Some(path), "the Open Ledger stays");
    assert_eq!(ui.noun(), Noun::Bills);
    assert!(ui.toasts().visible.is_empty());
    assert_eq!(
        file_name_field(&mut ui),
        Some(("teda".to_string(), None)),
        "the explorer is still up for another name"
    );
}

#[gpui::test]
fn create_ledger_with_a_changed_base_unit_makes_it_the_new_ledgers_base(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let mut ui = Harness::without_ledger(app);
    ui.browse_from(dir.path());

    ui.press(": n e w enter");
    ui.press("t e d a enter");
    ui.press("backspace backspace backspace b t c");
    ui.press("tab down");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("Type"));
    assert_eq!(ui.dialog_value("kind").as_deref(), Some("Crypto"));
    assert_eq!(
        ui.dialog_value("precision").as_deref(),
        Some("8"),
        "Precision follows the Type until typed"
    );
    ui.press("tab");
    ui.press(&"backspace ".repeat("US Dollar".len()));
    ui.press("B i t c o i n");
    assert_eq!(ui.dialog_value("name").as_deref(), Some("Bitcoin"));
    ui.press("enter enter");

    assert_eq!(ui.dialog(), None);
    assert_eq!(ui.noun(), Noun::Dashboard);
    assert_eq!(ui.base_unit_code().as_deref(), Some("BTC"));
    assert_eq!(
        ui.unit_rows(),
        [(
            "BTC".to_string(),
            "Bitcoin".to_string(),
            "Crypto".to_string()
        )]
    );
}

#[gpui::test]
fn create_is_off_while_a_field_is_invalid_and_enter_writes_nothing(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let mut ui = Harness::without_ledger(app);
    ui.browse_from(dir.path());

    ui.press(": n e w enter");
    ui.press("t e d a enter");
    ui.press("backspace backspace backspace");
    assert_eq!(ui.dialog_value("code").as_deref(), Some(""));
    assert_eq!(ui.dialog_value("can_confirm").as_deref(), Some("false"));
    ui.press("enter");

    assert_eq!(ui.dialog(), Some("CreateLedger"), "Next is refused");
    assert_eq!(ui.dialog_value("stage").as_deref(), Some("BaseUnit"));
    assert!(!dir.path().join("teda.pldb").exists());
    ui.press("u s d");
    assert_eq!(ui.dialog_value("can_confirm").as_deref(), Some("true"));
}

/// The Shell started on a new Ledger file `ledger.pldb` in `dir`.
fn started_on_new<'a>(app: &'a mut TestAppContext, dir: &tempfile::TempDir) -> Harness<'a> {
    let started = bin_desktop::start_on(
        &new_ledger(&dir.path().join("ledger.pldb")),
        &bin_desktop::persistence::StateFile::load(None),
        common::today(),
    );
    assert!(matches!(started, Started::Opened { .. }));
    Harness::starting(app, started, PersistedState::default())
}

#[gpui::test]
fn close_drops_the_ledger_and_lands_on_the_dashboard_with_none_open(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let mut ui = started_on_new(app, &dir);
    ui.press("g w");
    assert_eq!(ui.noun(), Noun::Bills);

    ui.press(": c l o s e enter");

    assert!(!ui.read(|shell| shell.ledger_open()));
    assert_eq!(ui.ledger_path(), None);
    assert_eq!(ui.noun(), Noun::Dashboard);
    assert_eq!(ui.read(|shell| shell.nav().mode()), InputMode::Normal);
    assert_eq!(
        ui.read(|shell| shell.ledger_label_snapshot()),
        "No ledger open…"
    );
    ui.press("g w");
    assert_eq!(ui.noun(), Noun::Dashboard, "Bills is muted again");
    assert!(ui.refused_without_ledger());
}

#[gpui::test]
fn close_moves_focus_off_the_context_rail(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let mut ui = started_on_new(app, &dir);
    ui.press("g w");
    ui.press("ctrl-w l");
    ui.press(": c l o s e enter");

    assert_ne!(
        ui.read(|shell| shell.nav().focus()),
        bin_desktop::navigation::nav::FocusZone::ContextRail
    );
}

#[gpui::test]
fn close_with_none_open_is_unavailable_like_any_ledger_command(app: &mut TestAppContext) {
    let mut ui = Harness::without_ledger(app);

    ui.press(": c l o s e enter");

    assert!(!ui.refused_without_ledger());
    assert!(
        ui.read(|shell| shell.palette_snapshot()).is_some(),
        "enter leaves the palette open"
    );
    assert!(!ui.read(|shell| shell.ledger_open()));
}

#[gpui::test]
fn close_flushes_the_last_writes_into_the_file(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let path = dir.path().join("ledger.pldb");
    let mut ui = started_on_new(app, &dir);
    ui.press("g s");
    ui.click("settings-index-Tags");
    ui.press("l");
    ui.press("n h o l i d a y enter");
    ui.press(": c l o s e enter");
    drop(ui);

    let reopened = bin_desktop::start_on(
        &config_for(&path),
        &bin_desktop::persistence::StateFile::load(None),
        common::today(),
    );
    let Started::Opened { storage, .. } = reopened else {
        panic!("the closed Ledger file opens again");
    };
    let names: Vec<String> = storage
        .tags
        .tags()
        .tags()
        .into_iter()
        .map(|tag| tag.name)
        .collect();
    assert!(names.iter().any(|name| name == "holiday"), "{names:?}");
}

#[gpui::test]
fn quitting_after_close_remembers_no_last_ledger(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let mut ui = started_on_new(app, &dir);
    assert_eq!(
        ui.persisted().last_ledger,
        Some(dir.path().join("ledger.pldb"))
    );

    ui.press(": c l o s e enter");
    ui.press(": e x i t enter");

    assert_eq!(
        ui.persisted().last_ledger,
        None,
        "the quit save remembers none"
    );
}

#[gpui::test]
fn a_write_that_failed_just_before_close_is_reported(app: &mut TestAppContext) {
    let mut ui = Harness::arrange(app, |fakes| fakes.fails.writes = vec![Domain::Documents]);
    ui.press("g s");
    ui.press("j j j j j j j j j j j j j");
    ui.press("l");
    ui.press("n l e a s e s enter");

    ui.press(": c l o s e enter");

    let toast = ui.toasts().visible.pop().expect("an Error Toast");
    assert_eq!(toast.kind, "Error");
    assert!(toast.text.contains("wasn't saved"), "{}", toast.text);
    assert!(!ui.read(|shell| shell.ledger_open()));
}

/// `:new` named `teda` in `dir` with no Ledger open, on the Create ledger Dialog's Base unit stage.
fn creating_teda<'a>(app: &'a mut TestAppContext, dir: &tempfile::TempDir) -> Harness<'a> {
    let mut ui = Harness::without_ledger(app);
    ui.browse_from(dir.path());
    ui.press(": n e w enter");
    ui.press("t e d a enter");
    assert_eq!(ui.dialog_value("stage").as_deref(), Some("BaseUnit"));
    ui
}

/// The Ledger name, Owner and Financial year start's month the Ledger file at `path` holds, read
/// back from a fresh start on it.
#[expect(
    clippy::expect_used,
    reason = "test support: a created Ledger that won't open should fail the test loudly"
)]
fn ledger_preferences(path: &std::path::Path) -> (String, Option<String>, u8) {
    let storage = bin_desktop::start_on(
        &config_for(path),
        &bin_desktop::persistence::StateFile::load(None),
        common::today(),
    )
    .storage()
    .expect("the created Ledger opens");
    let ledger = storage.ledger.row();
    (
        ledger.name.as_str().to_string(),
        ledger
            .owner
            .as_ref()
            .map(|owner| owner.as_str().to_string()),
        ledger.financial_year_start.month(),
    )
}

#[gpui::test]
fn next_shows_the_ledger_stage_prefilled_and_names_it_on_the_status_line(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let mut ui = creating_teda(app, &dir);
    assert_eq!(ui.dialog_value("submit").as_deref(), Some("Next"));
    assert_eq!(
        ui.dialog_value("steps").as_deref(),
        Some("1 · Base unit|2 · Ledger")
    );
    let status = ui.status().expect("the status line names the stage");
    assert_eq!(
        status.hints[0],
        ("Base unit".to_string(), "(1 of 2)".to_string())
    );

    ui.press("ctrl-enter");

    assert_eq!(ui.dialog_value("stage").as_deref(), Some("Ledger"));
    assert_eq!(ui.dialog_value("submit").as_deref(), Some("Create"));
    assert_eq!(ui.dialog_value("field").as_deref(), Some("Ledger name"));
    assert_eq!(ui.dialog_value("ledger_name").as_deref(), Some("teda"));
    assert_eq!(ui.dialog_value("owner").as_deref(), Some(""));
    assert_eq!(
        ui.dialog_value("financial_year").as_deref(),
        Some("Jan"),
        "en-US's year"
    );
    assert_eq!(
        ui.dialog_value("months")
            .map(|months| months.split('|').count()),
        Some(12)
    );
    let status = ui.status().expect("the status line names the stage");
    assert_eq!(
        status.hints[0],
        ("Ledger".to_string(), "(2 of 2)".to_string())
    );
    assert!(
        !dir.path().join("teda.pldb").exists(),
        "Next writes nothing"
    );
}

#[gpui::test]
fn a_too_long_file_name_prefills_the_ledger_name_cut_to_sixty(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let mut ui = Harness::without_ledger(app);
    ui.browse_from(dir.path());
    ui.press(": n e w enter");
    ui.press(&"a ".repeat(65));
    ui.press("enter enter");

    assert_eq!(ui.dialog_value("ledger_name"), Some("a".repeat(60)));
    assert_eq!(ui.dialog_value("can_confirm").as_deref(), Some("true"));
}

#[gpui::test]
fn create_writes_the_typed_ledger_name_owner_and_financial_year_start(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let path = dir.path().join("teda.pldb");
    let mut ui = creating_teda(app, &dir);
    ui.press("enter");
    ui.press("backspace backspace backspace backspace H o m e");
    ui.press("tab I a n");
    ui.press("tab enter down down down enter");
    assert_eq!(ui.dialog_value("financial_year").as_deref(), Some("Apr"));
    assert_eq!(
        ui.dialog(),
        Some("CreateLedger"),
        "the list's enter only picks"
    );
    ui.press("ctrl-enter");

    assert_eq!(ui.dialog(), None);
    assert_eq!(ui.ledger_path(), Some(path.clone()));
    ui.press(": c l o s e enter");
    drop(ui);
    assert_eq!(
        ledger_preferences(&path),
        ("Home".to_string(), Some("Ian".to_string()), 4)
    );
}

#[gpui::test]
fn create_is_refused_while_the_ledger_name_is_blank_or_too_long(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let mut ui = creating_teda(app, &dir);
    ui.press("enter");
    ui.press("backspace backspace backspace backspace");

    assert_eq!(ui.dialog_value("can_confirm").as_deref(), Some("false"));
    assert_eq!(
        ui.dialog_value("ledger_name_error").as_deref(),
        Some("A Ledger needs a name")
    );
    let status = ui.status().expect("the status line");
    assert_eq!(
        status.hints.last().map(|(_, action)| action.as_str()),
        Some("A Ledger needs a name"),
        "the status line says why"
    );
    ui.press("enter ctrl-enter");
    assert_eq!(
        ui.dialog_value("stage").as_deref(),
        Some("Ledger"),
        "refused"
    );

    ui.press(&"x ".repeat(61));
    assert_eq!(ui.dialog_value("can_confirm").as_deref(), Some("false"));
    assert_eq!(
        ui.dialog_value("ledger_name_error").as_deref(),
        Some("A ledger name is at most 60 characters")
    );
    ui.press("ctrl-enter");
    assert_eq!(ui.dialog_value("stage").as_deref(), Some("Ledger"));
    assert_eq!(
        ui.dialog_value("ledger_name"),
        Some("x".repeat(61)),
        "the text is kept"
    );
    assert!(!dir.path().join("teda.pldb").exists());

    ui.press("backspace");
    assert_eq!(ui.dialog_value("can_confirm").as_deref(), Some("true"));
}

#[gpui::test]
fn esc_goes_back_from_the_ledger_stage_keeping_everything_and_cancels_on_base_unit(
    app: &mut TestAppContext,
) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let mut ui = creating_teda(app, &dir);
    ui.press("backspace backspace backspace e u r");
    ui.press("enter");
    ui.press("space 2 0 2 7 tab I a n");

    ui.press("escape");
    assert_eq!(ui.dialog_value("stage").as_deref(), Some("BaseUnit"));
    assert_eq!(
        ui.dialog_value("field").as_deref(),
        Some("Code"),
        "its first field"
    );
    assert_eq!(ui.dialog_value("code").as_deref(), Some("EUR"));

    ui.press("enter");
    assert_eq!(ui.dialog_value("ledger_name").as_deref(), Some("teda 2027"));
    assert_eq!(ui.dialog_value("owner").as_deref(), Some("Ian"));

    ui.press("escape escape");
    assert_eq!(ui.dialog(), None, "esc on Base unit cancels");
    assert!(!dir.path().join("teda.pldb").exists(), "nothing written");
}

#[gpui::test]
fn esc_closes_the_open_month_list_before_going_back(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let mut ui = creating_teda(app, &dir);
    ui.press("enter shift-tab enter");
    assert_eq!(ui.dialog_value("select_open").as_deref(), Some("true"));

    ui.press("escape");
    assert_eq!(ui.dialog_value("select_open").as_deref(), Some("false"));
    assert_eq!(ui.dialog_value("stage").as_deref(), Some("Ledger"));
    ui.press("escape");
    assert_eq!(ui.dialog_value("stage").as_deref(), Some("BaseUnit"));
}

#[gpui::test]
fn tab_cycles_within_the_ledger_stage(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let mut ui = creating_teda(app, &dir);
    ui.press("enter");

    for field in ["Owner", "Financial year starts", "Ledger name"] {
        ui.press("tab");
        assert_eq!(ui.dialog_value("field").as_deref(), Some(field));
    }
    ui.press("shift-tab");
    assert_eq!(
        ui.dialog_value("field").as_deref(),
        Some("Financial year starts"),
        "never back onto Base unit's fields"
    );
    assert_eq!(ui.dialog_value("stage").as_deref(), Some("Ledger"));
}

#[gpui::test]
fn a_paste_into_the_create_ledger_dialog_upper_cases_the_code_and_keeps_digits_in_the_precision(
    app: &mut TestAppContext,
) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let mut ui = creating_teda(app, &dir);
    ui.cx
        .write_to_clipboard(gpui::ClipboardItem::new_string("vas".to_string()));
    ui.press("ctrl-a ctrl-v");
    assert_eq!(ui.dialog_value("code").as_deref(), Some("VAS"));

    ui.cx
        .write_to_clipboard(gpui::ClipboardItem::new_string("12a".to_string()));
    ui.press("shift-tab ctrl-a ctrl-v");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("Precision"));
    assert_eq!(ui.dialog_value("precision").as_deref(), Some("12"));

    ui.cx
        .write_to_clipboard(gpui::ClipboardItem::new_string("Family".to_string()));
    ui.press("enter ctrl-a ctrl-v");
    assert_eq!(ui.dialog_value("stage").as_deref(), Some("Ledger"));
    assert_eq!(ui.dialog_value("ledger_name").as_deref(), Some("Family"));
}

#[gpui::test]
fn a_pasted_file_name_already_in_the_folder_is_refused_inline_as_a_typed_one_is(
    app: &mut TestAppContext,
) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    std::fs::write(dir.path().join("teda.pldb"), "someone's file").expect("a writable file");
    let mut ui = Harness::without_ledger(app);
    ui.browse_from(dir.path());
    ui.press(": n e w enter");
    ui.cx
        .write_to_clipboard(gpui::ClipboardItem::new_string(" teda\n".to_string()));

    ui.press("ctrl-v");

    assert_eq!(
        file_name_field(&mut ui),
        Some(("teda".to_string(), Some("teda.pldb".to_string()))),
        "cleaned as a single-line paste, and refused inline"
    );
    assert!(
        ui.is_drawn("explorer-file-name-input-text"),
        "the name drawn"
    );
    assert!(ui.is_drawn("explorer-name-taken"));

    ui.cx
        .write_to_clipboard(gpui::ClipboardItem::new_string("family".to_string()));
    ui.press("ctrl-a ctrl-v");
    assert_eq!(
        file_name_field(&mut ui),
        Some(("family".to_string(), None)),
        "the paste replaced the selection and the name is free"
    );
}

/// The Type select's list floats over the Create ledger Dialog (#1530): opened by key, it moves
/// none of the Dialog's fields or buttons, and `esc` closes only it.
#[gpui::test]
fn the_create_ledger_type_list_opens_over_the_dialog_moving_nothing(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let mut ui = Harness::without_ledger(app);
    ui.browse_from(dir.path());
    ui.press(": n e w enter");
    ui.press("e m m a enter");
    while ui.dialog_value("field").as_deref() != Some("Type") {
        ui.press("tab");
    }
    let precision = ui.bounds("create-ledger-precision");
    let confirm = ui.bounds("create-ledger-confirm");

    ui.press("enter");

    assert_eq!(ui.dialog_value("select_open").as_deref(), Some("true"));
    assert!(ui.is_drawn("create-ledger-type-list"));
    assert_eq!(ui.bounds("create-ledger-precision"), precision);
    assert_eq!(ui.bounds("create-ledger-confirm"), confirm);
    ui.press("escape");
    assert_eq!(ui.dialog_value("select_open").as_deref(), Some("false"));
    assert_eq!(ui.dialog(), Some("CreateLedger"));
}
