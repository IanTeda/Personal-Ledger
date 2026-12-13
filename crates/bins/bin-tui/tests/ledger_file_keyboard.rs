//! Keyboard tests for the Ledger file commands (#871, #910): the Shell starts by On start, and
//! `:open`, `:new` and `:close` act on a real Ledger file in a throwaway directory.

mod common;

use common::{
    cold_shell, new_file, open_file, press, remembered, remembering, restarted, run_command,
    screen, shell_with_failures, state_file, type_text,
};
use lib_database::{
    AccountsStore as _, CategoriesStore as _, Domain, InstitutionsStore as _, PayeesStore as _,
    TagsStore as _, WriteFailure,
};

/// The top row of a drawn frame.
fn status_line(frame: &str) -> &str {
    frame.lines().next().unwrap_or_default()
}

/// The bottom row of a drawn frame.
fn hint_bar(frame: &str) -> &str {
    frame.lines().last().unwrap_or_default()
}

#[test]
fn cold_start_has_no_ledger_open_and_creates_no_file() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("household.pldb");
    let mut shell = cold_shell(Some(&path));

    let frame = screen(&mut shell);

    assert!(frame.contains("No Ledger open."), "{frame}");
    assert!(
        frame.contains("Use :new to create a Ledger or :open to open one."),
        "{frame}"
    );
    assert!(!path.exists(), "cold start created the Ledger file");
}

#[test]
fn with_no_ledger_open_the_status_line_names_only_the_product() {
    let mut shell = cold_shell(None);

    let frame = screen(&mut shell);

    assert_eq!(status_line(&frame).trim(), "Personal Ledger", "{frame}");
}

#[test]
fn with_no_ledger_open_the_hint_bar_is_the_only_row_under_the_view() {
    let mut shell = cold_shell(None);

    let frame = screen(&mut shell);
    let hints = hint_bar(&frame);

    assert!(
        hints.starts_with(" NORMAL \u{b7} : command \u{b7} ? help"),
        "{frame}"
    );
    assert!(hints.trim_end().ends_with("No Ledger open"), "{frame}");
    let above = frame.lines().rev().nth(1).unwrap_or_default();
    assert!(!above.contains('\u{2500}'), "a rule is drawn:\n{frame}");
}

#[test]
fn the_status_line_names_the_mode_when_it_is_not_normal() {
    let mut shell = cold_shell(None);

    press(&mut shell, ":");
    let frame = screen(&mut shell);

    assert_eq!(
        status_line(&frame).trim(),
        "Personal Ledger \u{b7} COMMAND",
        "{frame}"
    );
}

#[test]
fn open_with_a_path_opens_that_ledger_file() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("household.pldb");
    ledger_file(&path);
    let mut shell = cold_shell(None);

    open_file(&mut shell, &path);
    let frame = screen(&mut shell);

    assert!(frame.contains("Opened ledger household.pldb"), "{frame}");
    assert!(!frame.contains("No Ledger open"), "{frame}");
    assert!(
        hint_bar(&frame).trim_end().ends_with("household.pldb"),
        "{frame}"
    );
    assert!(
        status_line(&frame).trim_end().ends_with("Never synced"),
        "{frame}"
    );
}

#[test]
fn a_bare_open_opens_the_configured_ledger_file() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("configured.pldb");
    ledger_file(&path);
    let mut shell = cold_shell(Some(&path));

    run_command(&mut shell, "open");
    let frame = screen(&mut shell);

    assert!(frame.contains("Opened ledger configured.pldb"), "{frame}");
}

#[test]
fn a_bare_open_with_no_file_configured_says_so_on_the_status_line() {
    let mut shell = cold_shell(None);

    run_command(&mut shell, "open");
    let frame = screen(&mut shell);

    assert!(
        hint_bar(&frame).contains("No Ledger file configured"),
        "{frame}"
    );
    assert!(frame.contains("No Ledger open."), "{frame}");
}

#[test]
fn opening_a_missing_file_raises_an_error_toast_and_creates_nothing() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("missing.pldb");
    let mut shell = cold_shell(None);

    open_file(&mut shell, &path);
    let frame = screen(&mut shell);

    assert!(
        frame.contains("\u{2717} Couldn't open ledger missing.pldb"),
        "{frame}"
    );
    assert!(frame.contains("No Ledger open."), "{frame}");
    assert!(!path.exists(), "a failed open created the file");
}

#[test]
fn opening_a_file_that_is_not_a_ledger_raises_an_error_toast() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("notes.pldb");
    std::fs::write(&path, "not a database").expect("a file to write");
    let mut shell = cold_shell(None);

    open_file(&mut shell, &path);
    let frame = screen(&mut shell);

    assert!(
        frame.contains("\u{2717} Couldn't open ledger notes.pldb"),
        "{frame}"
    );
    assert!(frame.contains("No Ledger open."), "{frame}");
}

#[test]
fn new_creates_a_ledger_file_and_opens_it() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("business.pldb");
    let mut shell = cold_shell(None);

    new_file(&mut shell, &path);
    let frame = screen(&mut shell);

    assert!(frame.contains("Created ledger business.pldb"), "{frame}");
    assert!(
        hint_bar(&frame).trim_end().ends_with("business.pldb"),
        "{frame}"
    );
    assert!(path.exists(), "no Ledger file was created");
}

#[test]
fn new_creates_the_ledger_on_the_locales_currency_with_none_of_the_sample_rows() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("business.pldb");
    let mut shell = cold_shell(None);

    new_file(&mut shell, &path);
    run_command(&mut shell, "settings units");
    let frame = screen(&mut shell);

    assert!(frame.contains("USD"), "en-US's Currency:\n{frame}");
    assert!(frame.contains("US Dollar"), "{frame}");
    for sample in ["AUD", "BTC", "VAS"] {
        assert!(!frame.contains(sample), "the sample's {sample}:\n{frame}");
    }
    let storage = lib_database::open_storage(&path).expect("the new Ledger opens");
    let stores = lib_database::Stores::from(storage);
    let institutions = stores.institutions.institutions().institutions();
    assert_eq!(
        institutions
            .iter()
            .map(|institution| (institution.name.as_str(), institution.usual_unit))
            .collect::<Vec<_>>(),
        [("Personal", None)],
        "the Personal Institution alone, with no Usual unit"
    );
    assert!(stores.accounts.accounts().accounts().is_empty());
    assert!(stores.categories.categories().categories().is_empty());
    assert!(stores.payees.payees().payees().is_empty());
    assert!(stores.tags.tags().tags().is_empty());
}

#[test]
fn opening_a_file_that_is_not_a_complete_ledger_raises_an_error_toast_and_keeps_the_open_ledger() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("household.pldb");
    let cut_short = directory.path().join("cut-short.pldb");
    let (writer, _) = lib_database::Writer::open_ledger(&cut_short).expect("a migrated file");
    writer.close().expect("the writer is running");
    drop(writer);
    let mut shell = cold_shell(None);
    new_file(&mut shell, &path);

    open_file(&mut shell, &cut_short);
    let frame = screen(&mut shell);

    assert!(
        frame.contains("\u{2717} Couldn't open ledger cut-short.pldb"),
        "{frame}"
    );
    assert!(
        hint_bar(&frame).trim_end().ends_with("household.pldb"),
        "{frame}"
    );
}

#[test]
fn new_refuses_a_path_that_exists_and_writes_nothing() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("taken.pldb");
    std::fs::write(&path, "already here").expect("a file to write");
    let mut shell = cold_shell(None);

    new_file(&mut shell, &path);
    let frame = screen(&mut shell);

    assert!(hint_bar(&frame).contains("already exists"), "{frame}");
    assert!(frame.contains("No Ledger open."), "{frame}");
    assert_eq!(
        std::fs::read_to_string(&path).expect("the file is still there"),
        "already here"
    );
}

#[test]
fn close_returns_to_no_ledger_open() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("household.pldb");
    let mut shell = cold_shell(None);
    new_file(&mut shell, &path);

    run_command(&mut shell, "close");
    let frame = screen(&mut shell);

    assert!(frame.contains("No Ledger open."), "{frame}");
    assert!(
        hint_bar(&frame).trim_end().ends_with("No Ledger open"),
        "{frame}"
    );
    assert_eq!(status_line(&frame).trim(), "Personal Ledger", "{frame}");
}

/// A failed Units write, as the writer reports one for the last batch before the Ledger closes.
fn failed_units_write() -> WriteFailure {
    WriteFailure {
        domains: vec![Domain::Units],
        error: lib_database::Error::WriterStopped,
    }
}

#[test]
fn a_write_that_fails_just_before_close_raises_an_error_toast() {
    let (mut shell, report) = shell_with_failures();
    report
        .send(failed_units_write())
        .expect("the Shell holds the receiver");

    run_command(&mut shell, "close");
    let frame = screen(&mut shell);

    assert!(frame.contains("No Ledger open."), "{frame}");
    assert!(
        frame.contains("\u{2717} Last change to test.pldb wasn't saved"),
        "{frame}"
    );
}

#[test]
fn a_write_that_fails_just_before_open_raises_an_error_toast() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let other = directory.path().join("other.pldb");
    ledger_file(&other);
    let (mut shell, report) = shell_with_failures();
    report
        .send(failed_units_write())
        .expect("the Shell holds the receiver");

    open_file(&mut shell, &other);
    let frame = screen(&mut shell);

    assert!(frame.contains("Opened ledger other.pldb"), "{frame}");
    assert!(
        frame.contains("Last change to test.pldb wasn't saved"),
        "{frame}"
    );
}

#[test]
fn a_unit_added_after_new_is_there_after_close_and_open() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("household.pldb");
    let mut shell = cold_shell(None);
    new_file(&mut shell, &path);
    add_gold(&mut shell);
    run_command(&mut shell, "close");

    open_file(&mut shell, &path);
    run_command(&mut shell, "settings units");
    let frame = screen(&mut shell);

    assert!(frame.contains("XAU"), "{frame}");
    assert!(frame.contains("USD"), "the base Unit stays:\n{frame}");
}

#[test]
fn reopening_the_open_ledger_file_keeps_its_last_write() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("household.pldb");
    let mut shell = cold_shell(None);
    new_file(&mut shell, &path);
    add_gold(&mut shell);

    open_file(&mut shell, &path);
    run_command(&mut shell, "settings units");
    let frame = screen(&mut shell);

    assert!(frame.contains("XAU"), "{frame}");
}

/// Adds the Unit `xau` (Gold) in the Units View.
fn add_gold(shell: &mut bin_tui::Shell) {
    run_command(shell, "settings units");
    press(shell, "n");
    type_text(shell, "XAU");
    press(shell, "Tab Tab");
    type_text(shell, "Gold");
    press(shell, "Enter");
}

/// The Sample Ledger in a file at `path` (`seed::sample_ledger`).
fn ledger_file(path: &std::path::Path) {
    assert!(
        lib_database::seed::sample_ledger(path, common::TODAY).is_ok(),
        "a Ledger file to open"
    );
}

/// `shell` with On start set to start with no Ledger open, as the config file would set it.
fn no_ledger_on_start(shell: bin_tui::Shell) -> bin_tui::Shell {
    let mut config = lib_config::Config::default();
    config.general.on_start = lib_core::OnStart::NoLedger;
    shell.with_configuration(&config, lib_config::ConfigWriter::default())
}

#[test]
fn reopen_last_ledger_opens_the_remembered_ledger_file_at_start() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("household.pldb");
    ledger_file(&path);
    let state = remembering(directory.path(), Some(&path), None);
    let mut shell = cold_shell(None).with_state_file(Some(state));

    shell.open_on_start();
    let frame = screen(&mut shell);

    assert!(frame.contains("Opened ledger household.pldb"), "{frame}");
    assert!(
        hint_bar(&frame).trim_end().ends_with("household.pldb"),
        "{frame}"
    );
}

#[test]
fn start_with_no_ledger_open_ignores_the_remembered_ledger_file() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("household.pldb");
    ledger_file(&path);
    let state = remembering(directory.path(), Some(&path), None);
    let mut shell = no_ledger_on_start(cold_shell(None).with_state_file(Some(state)));

    shell.open_on_start();
    let frame = screen(&mut shell);

    assert!(frame.contains("No Ledger open."), "{frame}");
}

#[test]
fn an_explicit_file_opens_at_start_whatever_on_start_says() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let explicit = directory.path().join("explicit.pldb");
    let remembered = directory.path().join("remembered.pldb");
    ledger_file(&explicit);
    ledger_file(&remembered);
    let state = remembering(directory.path(), Some(&remembered), None);
    let mut shell = no_ledger_on_start(cold_shell(Some(&explicit)).with_state_file(Some(state)));

    shell.open_on_start();
    let frame = screen(&mut shell);

    assert!(
        hint_bar(&frame).trim_end().ends_with("explicit.pldb"),
        "{frame}"
    );
}

#[test]
fn a_remembered_file_that_won_t_open_raises_an_error_toast_and_starts_with_none_open() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("gone.pldb");
    let state = remembering(directory.path(), Some(&path), None);
    let mut shell = cold_shell(None).with_state_file(Some(state.clone()));

    shell.open_on_start();
    let frame = screen(&mut shell);

    assert!(
        frame.contains("\u{2717} Couldn't open ledger gone.pldb"),
        "{frame}"
    );
    assert!(frame.contains("No Ledger open."), "{frame}");
    assert!(!path.exists(), "a failed open created the file");

    shell.quit();
    assert_eq!(
        remembered(&state),
        Some(path),
        "still remembered, so the next start tries it again"
    );
}

#[test]
fn a_file_opened_is_remembered_before_any_quit() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("household.pldb");
    let state = state_file(directory.path());
    ledger_file(&path);
    let mut shell = restarted(&state);

    open_file(&mut shell, &path);

    assert_eq!(remembered(&state), Some(path));
}

#[test]
fn a_file_created_is_remembered_before_any_quit() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("business.pldb");
    let state = state_file(directory.path());
    let mut shell = restarted(&state);

    new_file(&mut shell, &path);

    assert_eq!(remembered(&state), Some(path.clone()));
    let mut shell = restarted(&state);
    let frame = screen(&mut shell);
    assert!(
        hint_bar(&frame).trim_end().ends_with("business.pldb"),
        "a restart opens it:\n{frame}"
    );
}

#[test]
fn close_clears_the_remembered_file_so_a_restart_opens_none() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("household.pldb");
    let state = state_file(directory.path());
    ledger_file(&path);
    let mut shell = restarted(&state);
    open_file(&mut shell, &path);

    run_command(&mut shell, "close");

    assert_eq!(remembered(&state), None);
    let mut shell = restarted(&state);
    let frame = screen(&mut shell);
    assert!(frame.contains("No Ledger open."), "{frame}");
}

#[test]
fn open_over_an_open_ledger_that_fails_keeps_the_open_ledger() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("household.pldb");
    let notes = directory.path().join("notes.pldb");
    std::fs::write(&notes, "not a database").expect("a file to write");
    let mut shell = cold_shell(None);
    new_file(&mut shell, &path);
    add_gold(&mut shell);

    open_file(&mut shell, &notes);
    let frame = screen(&mut shell);

    assert!(
        frame.contains("\u{2717} Couldn't open ledger notes.pldb"),
        "{frame}"
    );
    assert!(
        hint_bar(&frame).trim_end().ends_with("household.pldb"),
        "{frame}"
    );
    assert!(frame.contains("XAU"), "the Units View closed:\n{frame}");
}

#[test]
fn open_over_an_open_ledger_swaps_to_the_new_file_on_the_dashboard() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let first = directory.path().join("household.pldb");
    let second = directory.path().join("business.pldb");
    ledger_file(&second);
    let mut shell = cold_shell(None);
    new_file(&mut shell, &first);
    add_gold(&mut shell);

    open_file(&mut shell, &second);
    let frame = screen(&mut shell);

    assert!(frame.contains("Opened ledger business.pldb"), "{frame}");
    assert!(
        hint_bar(&frame).trim_end().ends_with("business.pldb"),
        "{frame}"
    );
    assert!(!frame.contains("XAU"), "still on the Units View:\n{frame}");
}

#[test]
fn with_no_ledger_open_a_jump_is_refused_on_the_status_line() {
    let mut shell = cold_shell(None);

    press(&mut shell, "g a");
    let frame = screen(&mut shell);

    assert!(
        hint_bar(&frame).contains("No Ledger open: :open or :new first"),
        "{frame}"
    );
    assert!(frame.contains("No Ledger open."), "{frame}");
}

#[test]
fn with_no_ledger_open_a_command_needing_one_is_unavailable_in_the_palette() {
    for command in ["settings units", "units new", "close"] {
        let mut shell = cold_shell(None);

        run_command(&mut shell, command);
        let frame = screen(&mut shell);

        assert!(
            frame.contains("unavailable — No Ledger open"),
            ":{command} wasn't refused:\n{frame}"
        );
        assert!(
            frame.contains("COMMAND"),
            "the palette stays open:\n{frame}"
        );
    }
}

#[test]
fn with_no_ledger_open_help_still_opens() {
    for keys in ["?", ": h e l p Enter"] {
        let mut shell = cold_shell(None);

        press(&mut shell, keys);
        let frame = screen(&mut shell);

        assert!(!frame.contains("No Ledger open."), "{keys}:\n{frame}");
        assert!(!frame.contains("first"), "{keys} was refused:\n{frame}");
    }
}

#[test]
fn with_no_ledger_open_quit_still_quits() {
    let mut shell = cold_shell(None);

    press(&mut shell, "q");

    assert!(shell.should_quit());
}

/// `shell` with Start view set to `start_view`, as the config file would set it.
fn start_view(shell: bin_tui::Shell, start_view: lib_core::StartView) -> bin_tui::Shell {
    let mut config = lib_config::Config::default();
    config.general.start_view = start_view;
    shell.with_configuration(&config, lib_config::ConfigWriter::default())
}

/// A cold `Shell` started as `main` starts it on a state file in `directory` remembering `path`'s
/// Ledger, if any, and the View `remembered`: On start reopening the Ledger, then landing where
/// `view` says, `last` reading the View.
fn started(
    directory: &std::path::Path,
    path: Option<&std::path::Path>,
    view: lib_core::StartView,
    remembered: Option<&str>,
) -> String {
    let state = remembering(directory, path, remembered);
    let mut shell = start_view(cold_shell(None).with_state_file(Some(state)), view);
    shell.open_on_start();
    shell.land_on_start();
    screen(&mut shell)
}

#[test]
fn start_view_lands_on_each_value_with_a_ledger_open() {
    use lib_core::StartView;
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("household.pldb");
    ledger_file(&path);
    for (view, marker) in [
        (StartView::Dashboard, "NET POSITION"),
        (StartView::Settings, "18 pages"),
        (StartView::Noun("units".into()), "UNITS"),
        (StartView::Noun("tags".into()), "tags 3 of"),
        (StartView::Last, "NET POSITION"),
    ] {
        let frame = started(directory.path(), Some(&path), view.clone(), None);
        assert!(frame.contains(marker), "{view:?}:\n{frame}");
    }
}

#[test]
fn start_view_last_lands_on_the_view_showing_at_the_last_quit() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("household.pldb");
    ledger_file(&path);

    let frame = started(
        directory.path(),
        Some(&path),
        lib_core::StartView::Last,
        Some("units"),
    );

    assert!(frame.contains("UNITS"), "{frame}");
}

#[test]
fn with_no_ledger_open_a_start_view_that_needs_one_lands_on_the_dashboard() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    for (view, remembered) in [
        (lib_core::StartView::Noun("units".into()), None),
        (lib_core::StartView::Last, Some("tags")),
        (lib_core::StartView::Noun("bills".into()), None),
    ] {
        let frame = started(directory.path(), None, view.clone(), remembered);
        assert!(frame.contains("No Ledger open."), "{view:?}:\n{frame}");
    }
}

#[test]
fn with_no_ledger_open_start_view_settings_opens_settings() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let frame = started(directory.path(), None, lib_core::StartView::Settings, None);

    assert!(frame.contains("5 without a Ledger"), "{frame}");
}
