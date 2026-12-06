//! Settings › General driven by the mouse: the On start and Toasts options and the Start view and Locale dropdowns (#1156), each saved to the conf file (ADR-0053), the Locale even under an override (DESKTOP-186), Toasts' Test raising the four test Toasts, the Data folder's **Change…** opening the folder picker, whose **Use <folder>** writes it (DESKTOP-187, DESKTOP-188), and the THIS DEVICE box drawn beside them, and a clicked change undone with `u` and redone with `ctrl-r` (#1244). State is read back from `Root` and the conf file.

use super::common;
use bin_desktop::shell::router::SettingsGeneralSnapshot;

use bin_desktop::WindowSize;
use common::Harness;
use gpui::{TestAppContext, size};
use lib_core::OnStart;
use std::time::Duration;

fn on_general(app: &mut TestAppContext) -> Harness<'_> {
    let mut ui = Harness::new(app);
    ui.press("g s enter");
    assert_eq!(ui.settings_frame().page, "General");
    ui
}

#[gpui::test]
fn clicking_the_on_start_options_sets_on_start(app: &mut TestAppContext) {
    let mut ui = on_general(app);

    ui.click("general-on-start-1");
    assert_eq!(
        ui.settings::<SettingsGeneralSnapshot>().on_start,
        OnStart::NoLedger
    );
    assert_eq!(ui.conf(), "[General]\non_start = none\n");
    ui.click("general-on-start-0");
    assert_eq!(
        ui.settings::<SettingsGeneralSnapshot>().on_start,
        OnStart::ReopenLastLedger
    );
}

#[gpui::test]
fn clicking_a_start_view_option_sets_start_view(app: &mut TestAppContext) {
    let mut ui = on_general(app);
    assert!(!ui.is_drawn("general-start-view-unlisted"));
    assert_eq!(
        ui.settings::<SettingsGeneralSnapshot>().start_view_list,
        None,
        "closed"
    );

    ui.click("general-start-view");
    assert_eq!(
        ui.settings::<SettingsGeneralSnapshot>().start_view_list,
        Some(0),
        "open"
    );
    ui.click("general-start-view-option-4");
    assert_eq!(
        ui.settings::<SettingsGeneralSnapshot>().start_view_list,
        None,
        "a pick closes it"
    );
    assert_eq!(
        ui.settings::<SettingsGeneralSnapshot>().start_view,
        "documents"
    );
    assert_eq!(ui.conf(), "[General]\nstart_view = documents\n");
    ui.click("general-start-view");
    ui.click("general-start-view-option-2");
    assert_eq!(
        ui.settings::<SettingsGeneralSnapshot>().start_view,
        "settings"
    );
    assert_eq!(ui.conf(), "[General]\nstart_view = settings\n");
}

#[gpui::test]
fn a_second_click_on_a_dropdown_closes_it_and_a_click_on_another_only_closes_the_open_one(
    app: &mut TestAppContext,
) {
    let mut ui = on_general(app);

    ui.click("general-start-view");
    assert_eq!(
        ui.settings::<SettingsGeneralSnapshot>().start_view_list,
        Some(0)
    );
    ui.click("general-start-view");
    assert_eq!(
        ui.settings::<SettingsGeneralSnapshot>().start_view_list,
        None,
        "a second click closes it"
    );
    ui.click("general-locale-select");
    assert_eq!(
        ui.settings::<SettingsGeneralSnapshot>().locale_list,
        Some(0)
    );
    // Start view sits above Locale, clear of its list.
    ui.click("general-start-view");
    let general = ui.settings::<SettingsGeneralSnapshot>();
    assert_eq!(general.locale_list, None, "the click outside closed it");
    assert_eq!(general.start_view_list, None, "and opened nothing else");
    assert_eq!(ui.conf(), "", "nothing written");
}

#[gpui::test]
fn clicking_a_shadowed_toasts_option_changes_nothing(app: &mut TestAppContext) {
    let mut ui = Harness::with_configuration(
        app,
        &lib_config::Config::default(),
        &[("PERSONAL_LEDGER_GENERAL__TOASTS", "true")],
    );
    ui.press("g s enter");
    assert!(ui.is_drawn("shadowed-toasts"));

    ui.click("general-toasts-1");

    assert!(ui.settings::<SettingsGeneralSnapshot>().toasts_on);
    assert!(ui.toasts().on);
    assert_eq!(ui.conf(), "");
}

#[gpui::test]
fn clicking_a_locale_option_writes_it_and_system_takes_it_out(app: &mut TestAppContext) {
    let mut ui = on_general(app);
    assert!(!ui.is_drawn("general-locale-note"));

    ui.click("general-locale-select");
    ui.click("general-locale-select-option-2");
    assert_eq!(
        ui.settings::<SettingsGeneralSnapshot>().locale.as_deref(),
        Some("en-GB")
    );
    assert_eq!(ui.conf(), "[General]\nlocale = en-GB\n");
    assert!(ui.is_drawn("general-locale-note"));

    ui.click("general-locale-select");
    ui.click("general-locale-select-option-0");
    assert_eq!(ui.settings::<SettingsGeneralSnapshot>().locale, None);
    assert_eq!(ui.conf(), "[General]\n");
}

#[gpui::test]
fn under_an_environment_variable_a_locale_click_still_writes_and_the_override_is_drawn(
    app: &mut TestAppContext,
) {
    let var = "PERSONAL_LEDGER_GENERAL__LOCALE";
    let mut ui =
        Harness::with_configuration(app, &lib_config::Config::default(), &[(var, "en-GB")]);
    ui.press("g s enter");
    assert!(ui.is_drawn("general-locale-note"));

    ui.click("general-locale-select");
    ui.click("general-locale-select-option-3");

    assert_eq!(ui.conf(), "[General]\nlocale = en-US\n");
    assert_eq!(
        ui.settings::<SettingsGeneralSnapshot>().locale.as_deref(),
        Some("en-US")
    );
    let note = ui.settings::<SettingsGeneralSnapshot>().locale_note;
    assert!(note.is_some_and(|note| note.contains(var)));
}

#[gpui::test]
fn the_locale_data_folder_and_this_device_box_are_drawn(app: &mut TestAppContext) {
    let mut ui = on_general(app);

    assert!(ui.is_drawn("general-locale"));
    assert!(ui.is_drawn("general-data-folder"));
    assert!(ui.is_drawn("general-data-folder-change"));
    assert!(
        !ui.is_drawn("general-data-folder-note"),
        "nothing overrides it"
    );
    assert!(ui.is_drawn("general-this-device"));
    // A test Shell opened no Ledger file, and writes its own conf file.
    let general = ui.settings::<SettingsGeneralSnapshot>();
    assert_eq!(general.last_ledger, None);
    assert_eq!(
        general.configuration,
        Some(ui.conf_path().display().to_string())
    );
}

#[gpui::test]
fn toasts_are_no_longer_on_display(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press("g s j enter");
    assert_eq!(ui.settings_frame().page, "Display");

    assert!(ui.is_drawn("display-fields"));
    assert!(!ui.is_drawn("display-toasts-0"));
}

#[gpui::test]
fn the_fields_and_this_device_box_each_take_half_the_view(app: &mut TestAppContext) {
    for size in [WindowSize::Medium, WindowSize::Large, WindowSize::XLarge] {
        let mut ui = on_general(app);
        ui.resize_to(size);
        let page = ui.bounds("settings-page");
        let fields = ui.bounds("general-fields");
        let device = ui.bounds("general-this-device");
        let half = (page.size.width - gpui::px(40.0)) / 2.0;
        let close = |a: gpui::Pixels, b: gpui::Pixels| (a - b).abs() <= gpui::px(1.0);
        assert!(
            close(fields.size.width, half),
            "{size:?}: fields {fields:?} of {page:?}"
        );
        assert!(
            close(device.size.width, half),
            "{size:?}: box {device:?} of {page:?}"
        );
        assert!(
            device.origin.x >= fields.origin.x + fields.size.width,
            "{size:?}: side by side"
        );
        assert!(
            close(device.origin.y, fields.origin.y)
                || device.origin.y < fields.origin.y + gpui::px(40.0),
            "{size:?}: same row"
        );
    }
}

#[gpui::test]
fn clicking_test_raises_the_four_test_toasts(app: &mut TestAppContext) {
    let mut ui = on_general(app);
    assert!(ui.is_drawn("general-toasts-test"));

    ui.click("general-toasts-test");
    ui.advance_clock(Duration::from_millis(3500));

    let kinds: Vec<String> = ui
        .toasts()
        .history
        .into_iter()
        .map(|toast| toast.kind)
        .collect();
    assert_eq!(kinds, ["Error", "Warning", "Info", "Success"]);
    assert!(ui.settings::<SettingsGeneralSnapshot>().toasts_on);
}

#[gpui::test]
fn change_opens_the_folder_picker_and_use_writes_the_data_folder(app: &mut TestAppContext) {
    let dir = common::data_folder();
    let mut ui = on_general(app);
    ui.browse_from(dir.path());

    ui.click("general-data-folder-change");
    let picker = ui.explorer().expect("the picker is open");
    assert_eq!(picker.mode, lib_shell::ExplorerMode::PickFolder);
    assert_eq!(picker.folder, dir.path());
    assert!(ui.is_drawn("explorer-current"), "the header names it");
    ui.click("explorer-row-1");
    ui.click("explorer-open");

    let finance = dir.path().join("finance");
    assert_eq!(ui.explorer(), None);
    assert_eq!(ui.settings_frame().page, "General");
    assert_eq!(
        ui.conf(),
        format!("[General]\ndata = {}\n", finance.display())
    );
    assert_eq!(
        ui.settings::<SettingsGeneralSnapshot>().data_folder_shown,
        finance.display().to_string()
    );
    assert_eq!(
        ui.toasts().visible.pop().map(|toast| toast.text),
        Some(format!("Data folder is now {}", finance.display()))
    );
}

#[gpui::test]
fn a_clicked_change_is_undone_and_redone_closing_an_open_dropdown(app: &mut TestAppContext) {
    let mut ui = on_general(app);
    ui.click("general-start-view");
    ui.click("general-start-view-option-4");
    assert_eq!(ui.conf(), "[General]\nstart_view = documents\n");
    ui.click("general-locale-select");
    assert_eq!(
        ui.settings::<SettingsGeneralSnapshot>().locale_list,
        Some(0)
    );

    ui.press("u");

    let general = ui.settings::<SettingsGeneralSnapshot>();
    assert_eq!(general.start_view, "dashboard");
    assert_eq!(general.locale_list, None, "the reload closes the open list");
    assert_eq!(ui.conf(), "[General]\n");

    ui.press("ctrl-r");
    assert_eq!(
        ui.settings::<SettingsGeneralSnapshot>().start_view,
        "documents"
    );
    assert_eq!(ui.conf(), "[General]\nstart_view = documents\n");
}

#[gpui::test]
fn a_clicked_toasts_change_is_undone_on_the_shell_too(app: &mut TestAppContext) {
    let mut ui = on_general(app);
    ui.click("general-toasts-1");
    assert!(!ui.toasts().on);

    ui.press("u");

    assert!(ui.toasts().on);
    assert!(ui.settings::<SettingsGeneralSnapshot>().toasts_on);
    ui.press("ctrl-r");
    assert!(!ui.toasts().on);
}

/// A page's open list never floats over the Shell's overlays (#1530): under the palette the Start
/// view list isn't drawn, and it is back, still open, once the palette closes.
#[gpui::test]
fn an_open_dropdown_hides_under_the_palette_and_comes_back_after(app: &mut TestAppContext) {
    let mut ui = on_general(app);
    ui.click("general-start-view");
    assert!(ui.is_drawn("general-start-view-list"));

    ui.press(":");
    assert!(!ui.is_drawn("general-start-view-list"), "under the palette");

    ui.press("escape");
    assert!(ui.is_drawn("general-start-view-list"), "the palette closed");
    assert_eq!(
        ui.settings::<SettingsGeneralSnapshot>().start_view_list,
        Some(0)
    );
}

/// The Start view list floats over Settings › General (#1530): opening it moves nothing
/// beneath it, and the list hangs from the field's bottom edge.
#[gpui::test]
fn the_start_view_list_floats_and_moves_nothing_beneath_it(app: &mut TestAppContext) {
    let mut ui = on_general(app);
    let locale = ui.bounds("general-locale-select");

    ui.click("general-start-view");

    assert_eq!(
        ui.settings::<SettingsGeneralSnapshot>().start_view_list,
        Some(0)
    );
    assert_eq!(ui.bounds("general-locale-select"), locale);
    let field = ui.bounds("general-start-view");
    let list = ui.bounds("general-start-view-list");
    assert_eq!(list.origin.x, field.origin.x, "aligned with its field");
    assert_eq!(list.origin.y, field.bottom(), "flush below its field");
}

/// A list with no room below its field opens flush above it (#1568): the list's bottom meets the
/// field's top, it stays aligned with the field, and the box beneath the field doesn't move.
#[gpui::test]
fn the_locale_list_opens_flush_above_when_there_is_no_room_below(app: &mut TestAppContext) {
    let mut ui = on_general(app);
    // Short enough that the list's 133px don't fit under the Locale field.
    ui.resize(size(gpui::px(1100.0), gpui::px(700.0)));
    let device = ui.bounds("general-this-device");

    ui.click("general-locale-select");

    let field = ui.bounds("general-locale-select");
    let list = ui.bounds("general-locale-select-list");
    assert_eq!(list.origin.x, field.origin.x, "aligned with its field");
    assert_eq!(
        list.origin.y + list.size.height,
        field.origin.y,
        "flush above its field"
    );
    assert_eq!(ui.bounds("general-this-device"), device);
}
