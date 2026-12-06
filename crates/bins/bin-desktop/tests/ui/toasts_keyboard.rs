//! The Toast layer and the Toast history driven by keys and commands: raising and merging Toasts,
//! no key or Command dismissing them (#1576), `:toasts` opening the history, `:toasts toggle`,
//! `:toasts test` raising one Toast of each kind a second apart, and the Toast timer running a Toast's lifetime
//! out. State is read back from `Root`.

use std::time::Duration;

use super::common;

use bin_desktop::navigation::nav::InputMode;
use bin_desktop::shell::router::ToastSnapshot;
use common::Harness;
use gpui::TestAppContext;
use lib_toast::ToastKind;

fn mode(ui: &mut Harness<'_>) -> InputMode {
    ui.read(|shell| shell.nav().mode())
}

#[gpui::test]
fn a_raised_toast_shows_in_the_stack_and_the_history(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    assert!(ui.toasts().on);
    assert!(ui.toasts().visible.is_empty());

    ui.raise_toast(ToastKind::Success, "Saved");
    let toasts = ui.toasts();
    assert_eq!(toasts.visible.len(), 1);
    assert_eq!(toasts.visible[0].kind, "Success");
    assert_eq!(toasts.visible[0].text, "Saved");
    assert_eq!(toasts.history.len(), 1);
}

#[gpui::test]
fn a_repeated_toast_merges_into_one_with_a_count(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    ui.raise_toast(ToastKind::Info, "Synced");
    ui.raise_toast(ToastKind::Info, "Synced");
    let toasts = ui.toasts();
    assert_eq!(toasts.visible.len(), 1);
    assert_eq!(toasts.visible[0].count, 2);
    assert_eq!(toasts.history.len(), 1);
    assert_eq!(toasts.history[0].count, 2);
}

#[gpui::test]
fn neither_ctrl_l_nor_dismiss_all_dismisses_the_toasts(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.raise_toast(ToastKind::Info, "one");
    ui.raise_toast(ToastKind::Warning, "two");

    ui.press("ctrl-l");
    assert_eq!(ui.toasts().visible.len(), 2, "ctrl-l is no key");

    ui.press(": d i s m i s s space a l l enter");
    assert_eq!(ui.toasts().visible.len(), 2, "dismiss all is no Command");
}

#[gpui::test]
fn the_toasts_command_opens_the_history_newest_first_and_escape_closes_it(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::new(app);
    ui.raise_toast(ToastKind::Info, "older");
    ui.raise_toast(ToastKind::Error, "newer");

    ui.press(": t o a s t s enter");
    let toasts = ui.toasts();
    assert!(toasts.history_open);
    assert_eq!(mode(&mut ui), InputMode::Dialog);
    assert_eq!(toasts.history[0].text, "newer");
    assert_eq!(toasts.history[1].text, "older");

    ui.press("escape");
    assert!(!ui.toasts().history_open);
    assert_eq!(mode(&mut ui), InputMode::Normal);
    assert_eq!(ui.toasts().visible.len(), 2, "viewing dismissed nothing");
}

#[gpui::test]
fn toasts_toggle_turns_the_preference_off_and_on(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    ui.press(": t o a s t s space t o g g l e enter");
    assert!(!ui.toasts().on);
    ui.raise_toast(ToastKind::Info, "hidden");
    assert!(ui.toasts().visible.is_empty());

    ui.press(": t o a s t s space t o g g l e enter");
    assert!(ui.toasts().on);
}

#[gpui::test]
fn the_toast_timer_runs_a_toast_out_and_leaves_an_error(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.raise_toast(ToastKind::Success, "Saved");
    ui.raise_toast(ToastKind::Error, "Save failed");

    ui.advance_clock(Duration::from_secs(3));
    assert_eq!(ui.toasts().visible.len(), 2, "a Success lives four seconds");

    ui.advance_clock(Duration::from_secs(2));
    let texts: Vec<String> = ui.toasts().visible.into_iter().map(|t| t.text).collect();
    assert_eq!(texts, ["Save failed"], "an Error stays until dismissed");
}

#[gpui::test]
fn a_sticky_toast_ticks_without_an_input(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.raise_toast(ToastKind::Error, "Save failed");
    let commits = ui.commits();

    ui.advance_clock(Duration::from_secs(10));

    assert_eq!(ui.toasts().visible.len(), 1);
    assert_eq!(
        ui.commits(),
        commits,
        "a tick writes nothing, so commits nothing"
    );
}

fn kinds(toasts: &[ToastSnapshot]) -> Vec<&str> {
    toasts.iter().map(|toast| toast.kind.as_str()).collect()
}

#[gpui::test]
fn toasts_test_from_the_dashboard_raises_one_of_each_kind_a_second_apart(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press("g d");

    ui.press(": t o a s t s space t e s t enter");
    assert_eq!(kinds(&ui.toasts().visible), ["Success"]);
    assert_eq!(ui.toasts().visible[0].text, "Test: a Success Toast");

    ui.advance_clock(Duration::from_millis(1500));
    assert_eq!(kinds(&ui.toasts().visible), ["Success", "Info"]);
    ui.advance_clock(Duration::from_secs(1));
    assert_eq!(kinds(&ui.toasts().visible), ["Success", "Info", "Warning"]);
    ui.advance_clock(Duration::from_secs(1));
    let toasts = ui.toasts();
    assert_eq!(
        kinds(&toasts.visible),
        ["Info", "Warning", "Error"],
        "the Error evicts the Success"
    );
    assert_eq!(
        kinds(&toasts.history),
        ["Error", "Warning", "Info", "Success"]
    );
}

#[gpui::test]
fn toasts_test_with_toasts_off_echoes_all_but_the_error(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press(": t o a s t s space t o g g l e enter");

    ui.press(": t o a s t s space t e s t enter");
    let echo = |ui: &mut Harness<'_>| ui.toasts().echo.map(|toast| toast.kind);
    assert_eq!(echo(&mut ui).as_deref(), Some("Success"));
    ui.advance_clock(Duration::from_millis(1500));
    assert_eq!(echo(&mut ui).as_deref(), Some("Info"));
    ui.advance_clock(Duration::from_secs(1));
    assert_eq!(echo(&mut ui).as_deref(), Some("Warning"));
    ui.advance_clock(Duration::from_secs(1));
    let toasts = ui.toasts();
    assert_eq!(kinds(&toasts.visible), ["Error"], "only the Error toasts");
    assert_eq!(toasts.history.len(), 4);
}

#[gpui::test]
fn toasts_test_runs_with_no_ledger_open(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press(": c l o s e enter");

    ui.press(": t o a s t s space t e s t enter");
    assert_eq!(kinds(&ui.toasts().visible), ["Success"]);
}
