//! The Settings frame's default keys, built on `lib_viper`'s [`Keymap`]: moving through the index,
//! stepping into and out of a page, and at Medium stepping between pages and opening the page
//! picker. Movement and `select` are the flat names every module shares; the rest are the frame's
//! own (`settings.picker`), each on today's key. `esc` is the Shell's `back`, which it hands the
//! frame, so the frame doesn't bind it.
//!
//! While the picker is open the same keys move its highlight and open its chosen page, and every
//! other key the frame binds is swallowed ([`SettingsFramePresenter::takes`]).
//!
//! The This device pages' keys ([`general_keymap`], [`display_keymap`]) walk a page's controls and
//! change the one focused, and on Display toggle its checkbox and choose a Colour Theme. A page's
//! keys are offered before the frame's, so its `h`/`l` win over the frame's `h`.
//!
//! [`SettingsFramePresenter::takes`]: crate::presenter::SettingsFramePresenter::takes

use lib_colour_theme::{ColourAppearance, ColourTheme};
use lib_list_cursor::Step;
use lib_viper::dialog::dialog_keymap;
use lib_viper::keymap::{
    ARROW_DOWN, ARROW_UP, Argument, ArgumentValue, BACK, Binding, END, FOCUS_NEXT, HALF_PAGE_DOWN,
    HALF_PAGE_UP, HOME, KeyBindingConfig, Keymap, MOVE_DOWN, MOVE_FIRST, MOVE_LAST, MOVE_UP,
    SELECT,
};
use lib_viper::view::Hint;

use crate::msg;

use crate::page::SettingsPage;
use crate::presenter::{
    BackupsEvent, DisplayEvent, GeneralEvent, LedgerEvent, LogScroll, LogsEvent,
    SettingsFrameEvent, SyncServerEvent,
};
use crate::protocols::ColourChoice;

/// From the index into the page on show.
pub const ENTER_PAGE: &str = "settings.enter_page";
/// From the index into the page on show, on the right arrow.
pub const ARROW_RIGHT: &str = "settings.arrow_right";
/// From the page back to the index.
pub const FOCUS_INDEX: &str = "settings.focus_index";
/// From the page back to the index, on the left arrow.
pub const ARROW_LEFT: &str = "settings.arrow_left";
/// At Medium, the page before in index order.
pub const PREVIOUS_PAGE: &str = "settings.previous_page";
/// At Medium, the page after in index order.
pub const NEXT_PAGE: &str = "settings.next_page";
/// At Medium, the page picker under the page's name.
pub const PICKER: &str = "settings.picker";

/// The frame's commands, with today's keys. None is listed in the palette: each is movement or
/// means something only where the focus is, and `settings <page>` already opens a page by name.
pub const SETTINGS_FRAME_BINDINGS: &[Binding<SettingsFrameEvent>] = &[
    Binding::hidden(MOVE_DOWN, "j", SettingsFrameEvent::Move(Step::Next)),
    Binding::hidden(MOVE_UP, "k", SettingsFrameEvent::Move(Step::Prev)),
    Binding::hidden(MOVE_FIRST, "g g", SettingsFrameEvent::Move(Step::First)),
    Binding::hidden(MOVE_LAST, "G", SettingsFrameEvent::Move(Step::Last)),
    Binding::hidden(ARROW_DOWN, "down", SettingsFrameEvent::Move(Step::Next)),
    Binding::hidden(ARROW_UP, "up", SettingsFrameEvent::Move(Step::Prev)),
    Binding::hidden(HOME, "home", SettingsFrameEvent::Move(Step::First)),
    Binding::hidden(END, "end", SettingsFrameEvent::Move(Step::Last)),
    Binding::hidden(SELECT, "enter", SettingsFrameEvent::Select),
    Binding::hidden(ENTER_PAGE, "l", SettingsFrameEvent::EnterPage),
    Binding::hidden(ARROW_RIGHT, "right", SettingsFrameEvent::EnterPage),
    Binding::hidden(FOCUS_INDEX, "h", SettingsFrameEvent::FocusIndex),
    Binding::hidden(ARROW_LEFT, "left", SettingsFrameEvent::FocusIndex),
    Binding::hidden(PREVIOUS_PAGE, "[", SettingsFrameEvent::StepPage(Step::Prev)),
    Binding::hidden(NEXT_PAGE, "]", SettingsFrameEvent::StepPage(Step::Next)),
    Binding::hidden(PICKER, "p", SettingsFrameEvent::OpenPicker),
];

/// The frame's keymap under `config`'s overrides.
pub fn settings_frame_keymap(config: &KeyBindingConfig) -> Keymap<SettingsFrameEvent> {
    Keymap::new(SETTINGS_FRAME_BINDINGS, config)
}

/// `:settings general`: opens the page.
pub const OPEN_GENERAL: &str = "settings.open_general";
/// `:settings display`: opens the page.
pub const OPEN_DISPLAY: &str = "settings.open_display";
/// `:settings ai-assistants`: opens the page.
pub const OPEN_AI_ASSISTANTS: &str = "settings.open_ai_assistants";
/// `:settings logs`: opens the page.
pub const OPEN_LOGS: &str = "settings.open_logs";
/// `:settings about`: opens the page.
pub const OPEN_ABOUT: &str = "settings.open_about";
/// `:settings ledger`: opens the page.
pub const OPEN_LEDGER: &str = "settings.open_ledger";
/// `:settings units`: opens the page.
pub const OPEN_UNITS: &str = "settings.open_units";
/// `:settings institutions`: opens the page.
pub const OPEN_INSTITUTIONS: &str = "settings.open_institutions";
/// `:settings accounts`: opens the page.
pub const OPEN_ACCOUNTS: &str = "settings.open_accounts";
/// `:settings categories`: opens the page.
pub const OPEN_CATEGORIES: &str = "settings.open_categories";
/// `:settings tags`: opens the page.
pub const OPEN_TAGS: &str = "settings.open_tags";
/// `:settings payees`: opens the page.
pub const OPEN_PAYEES: &str = "settings.open_payees";
/// `:settings documents`: opens the page.
pub const OPEN_DOCUMENTS: &str = "settings.open_documents";
/// `:settings inventory`: opens the page.
pub const OPEN_INVENTORY: &str = "settings.open_inventory";
/// `:settings permissions`: opens the page.
pub const OPEN_PERMISSIONS: &str = "settings.open_permissions";
/// `:settings sync-server`: opens the page.
pub const OPEN_SYNC_SERVER: &str = "settings.open_sync_server";
/// `:settings backups`: opens the page.
pub const OPEN_BACKUPS: &str = "settings.open_backups";
/// `:settings history`: opens the page.
pub const OPEN_HISTORY: &str = "settings.open_history";

/// Every Settings page's Command (`:settings <page>`), each listed with no key (`g s`, which shows
/// the index, is the Shell's `settings`). A Command alias `:<domain> settings` reaches each This
/// Ledger page with a domain behind it. The palette lists the whole set, an unbuilt page's
/// (`history`) included: the Client marks it not yet built.
pub const SETTINGS_PAGE_BINDINGS: &[Binding<SettingsFrameEvent>] = &[
    Binding::listed(
        OPEN_GENERAL,
        "",
        SettingsFrameEvent::OpenPage(SettingsPage::General),
        "settings general",
        msg::settings_command_general,
    ),
    Binding::listed(
        OPEN_DISPLAY,
        "",
        SettingsFrameEvent::OpenPage(SettingsPage::Display),
        "settings display",
        msg::settings_command_display,
    ),
    Binding::listed(
        OPEN_AI_ASSISTANTS,
        "",
        SettingsFrameEvent::OpenPage(SettingsPage::AiAssistants),
        "settings ai-assistants",
        msg::settings_command_ai_assistants,
    ),
    Binding::listed(
        OPEN_LOGS,
        "",
        SettingsFrameEvent::OpenPage(SettingsPage::Logs),
        "settings logs",
        msg::settings_command_logs,
    ),
    Binding::listed(
        OPEN_ABOUT,
        "",
        SettingsFrameEvent::OpenPage(SettingsPage::About),
        "settings about",
        msg::settings_command_about,
    ),
    Binding::listed(
        OPEN_LEDGER,
        "",
        SettingsFrameEvent::OpenPage(SettingsPage::Ledger),
        "settings ledger",
        msg::settings_command_ledger,
    ),
    Binding::listed(
        OPEN_UNITS,
        "",
        SettingsFrameEvent::OpenPage(SettingsPage::Units),
        "settings units",
        msg::settings_command_units,
    )
    .with_aliases(&["units settings"]),
    Binding::listed(
        OPEN_INSTITUTIONS,
        "",
        SettingsFrameEvent::OpenPage(SettingsPage::Institutions),
        "settings institutions",
        msg::settings_command_institutions,
    )
    .with_aliases(&["institutions settings"]),
    Binding::listed(
        OPEN_ACCOUNTS,
        "",
        SettingsFrameEvent::OpenPage(SettingsPage::Accounts),
        "settings accounts",
        msg::settings_command_accounts,
    )
    .with_aliases(&["accounts settings"]),
    Binding::listed(
        OPEN_CATEGORIES,
        "",
        SettingsFrameEvent::OpenPage(SettingsPage::Categories),
        "settings categories",
        msg::settings_command_categories,
    )
    .with_aliases(&["categories settings"]),
    Binding::listed(
        OPEN_TAGS,
        "",
        SettingsFrameEvent::OpenPage(SettingsPage::Tags),
        "settings tags",
        msg::settings_command_tags,
    )
    .with_aliases(&["tags settings"]),
    Binding::listed(
        OPEN_PAYEES,
        "",
        SettingsFrameEvent::OpenPage(SettingsPage::Payees),
        "settings payees",
        msg::settings_command_payees,
    )
    .with_aliases(&["payees settings"]),
    Binding::listed(
        OPEN_DOCUMENTS,
        "",
        SettingsFrameEvent::OpenPage(SettingsPage::Documents),
        "settings documents",
        msg::settings_command_documents,
    )
    .with_aliases(&["documents settings"]),
    Binding::listed(
        OPEN_INVENTORY,
        "",
        SettingsFrameEvent::OpenPage(SettingsPage::Inventory),
        "settings inventory",
        msg::settings_command_inventory,
    )
    .with_aliases(&["inventory settings"]),
    Binding::listed(
        OPEN_PERMISSIONS,
        "",
        SettingsFrameEvent::OpenPage(SettingsPage::Permissions),
        "settings permissions",
        msg::settings_command_permissions,
    ),
    Binding::listed(
        OPEN_SYNC_SERVER,
        "",
        SettingsFrameEvent::OpenPage(SettingsPage::SyncServer),
        "settings sync-server",
        msg::settings_command_sync_server,
    ),
    Binding::listed(
        OPEN_BACKUPS,
        "",
        SettingsFrameEvent::OpenPage(SettingsPage::Backups),
        "settings backups",
        msg::settings_command_backups,
    ),
    Binding::listed(
        OPEN_HISTORY,
        "",
        SettingsFrameEvent::OpenPage(SettingsPage::History),
        "settings history",
        msg::settings_command_history,
    ),
];

/// The Settings page Commands' keymap under `config`'s overrides.
pub fn settings_page_keymap(config: &KeyBindingConfig) -> Keymap<SettingsFrameEvent> {
    Keymap::new(SETTINGS_PAGE_BINDINGS, config)
}

/// `:colour-theme <name>`: use a Colour Theme.
pub const COLOUR_THEME: &str = "settings.colour_theme";
/// `:colour-appearance <choice>`: use the Light, Dark or System appearance.
pub const COLOUR_APPEARANCE: &str = "settings.colour_appearance";

/// The built-in Colour Themes' ids as typed: Tab completes to the first a value begins.
const THEME_VALUES: &[&str] = &[
    "modernist",
    "high-contrast",
    "catppuccin",
    "gruvbox",
    "nord",
];
const APPEARANCE_VALUES: &[&str] = &["light", "dark", "system"];

const THEME: &[Argument] = &[Argument {
    placeholder: "name",
    optional: false,
    preview: msg::settings_argument_colour_theme_preview,
    values: THEME_VALUES,
    record: None,
}];

const APPEARANCE: &[Argument] = &[Argument {
    placeholder: "choice",
    optional: false,
    preview: msg::settings_argument_colour_appearance_preview,
    values: APPEARANCE_VALUES,
    record: None,
}];

/// The event `:colour-theme` sends for the text typed after it: the Colour Theme it names, else
/// [`DisplayEvent::ShowColour`], as if the Argument were left out.
fn colour_theme_event(_name: &'static str, arguments: &[ArgumentValue]) -> DisplayEvent {
    let typed = ArgumentValue::first_text(arguments).trim().to_lowercase();
    ColourTheme::by_id(&typed.replace('-', "_")).map_or(DisplayEvent::ShowColour, |theme| {
        DisplayEvent::ChooseColour(ColourChoice::Theme(theme.id))
    })
}

/// The event `:colour-appearance` sends for the text typed after it: the choice it names, else
/// [`DisplayEvent::ShowColour`].
fn colour_appearance_event(_name: &'static str, arguments: &[ArgumentValue]) -> DisplayEvent {
    ColourAppearance::from_key(ArgumentValue::first_text(arguments))
        .map_or(DisplayEvent::ShowColour, |appearance| {
            DisplayEvent::ChooseColour(ColourChoice::Appearance(appearance))
        })
}

/// The Colour Commands, each listed with no key. With no Argument, or one it doesn't know, each
/// shows Settings › Display and changes nothing.
pub const COLOUR_BINDINGS: &[Binding<DisplayEvent>] = &[
    Binding::listed_with_argument(
        COLOUR_THEME,
        "",
        DisplayEvent::ShowColour,
        colour_theme_event,
        "colour-theme",
        msg::settings_command_colour_theme,
        THEME,
    ),
    Binding::listed_with_argument(
        COLOUR_APPEARANCE,
        "",
        DisplayEvent::ShowColour,
        colour_appearance_event,
        "colour-appearance",
        msg::settings_command_colour_appearance,
        APPEARANCE,
    ),
];

/// The Colour Commands' keymap under `config`'s overrides.
pub fn colour_keymap(config: &KeyBindingConfig) -> Keymap<DisplayEvent> {
    Keymap::new(COLOUR_BINDINGS, config)
}

/// The chord of the Shell's `back` under `config`, which the frame's and the pages' legends show.
/// `back` is one command name the Shell's keymap and the Dialog keymap share, both defaulting to
/// `lib_viper::keymap::BACK_DEFAULT`, so it is read from the Dialog keymap, which this crate
/// reaches through `lib_viper`.
pub fn back_chord(config: &KeyBindingConfig) -> String {
    dialog_keymap(config).hint_chord(BACK).to_string()
}

/// The keys of a Settings page with no row or field cursor of its own (the info pages), under
/// `config`: the legend an info page builds as it is made and again on each rebind. Their chords
/// are read from the frame's keymap, so a `[keybindings]` rebind of the frame's move or
/// focus-index key shows here.
pub fn settings_plain_page_legend(config: &KeyBindingConfig) -> Vec<Hint> {
    let keymap = settings_frame_keymap(config);
    vec![
        Hint::new(
            keymap.hint_chords(&[MOVE_DOWN, MOVE_UP]),
            msg::settings_hint_scroll(),
        ),
        Hint::new(keymap.hint_chord(FOCUS_INDEX), msg::settings_hint_index()),
    ]
}

/// An info page's keys: a keymap that binds nothing, since the page's only events are its
/// buttons' clicks, and the legend [`settings_plain_page_legend`] reads from the frame's keymap.
#[derive(Debug)]
pub(crate) struct PlainPageKeys<E> {
    pub(crate) keymap: Keymap<E>,
    pub(crate) legend: Vec<Hint>,
}

impl<E: Clone + 'static> PlainPageKeys<E> {
    pub(crate) fn new(config: &KeyBindingConfig) -> Self {
        Self {
            keymap: Keymap::new(&[], &KeyBindingConfig::default()),
            legend: settings_plain_page_legend(config),
        }
    }

    /// The legend under `config`; the keymap binds nothing to rebind.
    pub(crate) fn rebind(&mut self, config: &KeyBindingConfig) {
        self.legend = settings_plain_page_legend(config);
    }
}

/// On a This device page, the focused control's choice before.
pub const PREVIOUS_CHOICE: &str = "settings.previous_choice";
/// On a This device page, the focused control's choice after.
pub const NEXT_CHOICE: &str = "settings.next_choice";
/// The choice before, on the left arrow.
pub const CHOICE_LEFT: &str = "settings.choice_left";
/// The choice after, on the right arrow.
pub const CHOICE_RIGHT: &str = "settings.choice_right";
/// Ticks or clears the focused checkbox.
pub const TOGGLE: &str = "settings.toggle";
/// On General, with Toasts focused, raises the Toasts test.
pub const TEST_TOASTS: &str = "settings.test_toasts";

/// Settings › General's commands, with today's keys: `j`/`k` walk the controls, `h`/`l` change
/// the one focused, `t` on Toasts raises the Toasts test, and `enter` opens Start view's or the
/// Locale's list (then picks its highlight) and on the Data folder opens its picker. While a list
/// is open, `j`/`k` move its highlight; `esc`, the Shell's `back`, closes it. None is listed in
/// the palette: each means something only where the focus is, and `:toasts test` is the test's
/// own Command.
pub const GENERAL_BINDINGS: &[Binding<GeneralEvent>] = &[
    Binding::hidden(MOVE_DOWN, "j", GeneralEvent::Move(Step::Next)),
    Binding::hidden(MOVE_UP, "k", GeneralEvent::Move(Step::Prev)),
    Binding::hidden(ARROW_DOWN, "down", GeneralEvent::Move(Step::Next)),
    Binding::hidden(ARROW_UP, "up", GeneralEvent::Move(Step::Prev)),
    Binding::hidden(PREVIOUS_CHOICE, "h", GeneralEvent::Change(Step::Prev)),
    Binding::hidden(NEXT_CHOICE, "l", GeneralEvent::Change(Step::Next)),
    Binding::hidden(CHOICE_LEFT, "left", GeneralEvent::Change(Step::Prev)),
    Binding::hidden(CHOICE_RIGHT, "right", GeneralEvent::Change(Step::Next)),
    Binding::hidden(TEST_TOASTS, "t", GeneralEvent::TestToasts),
    Binding::hidden(SELECT, "enter", GeneralEvent::Select),
];

/// Settings › General's keymap under `config`'s overrides.
pub fn general_keymap(config: &KeyBindingConfig) -> Keymap<GeneralEvent> {
    Keymap::new(GENERAL_BINDINGS, config)
}

/// Settings › Display's commands, with today's keys: General's, with `enter` and `space` for the
/// checkbox and `enter` to choose a Colour Theme. None is listed in the palette.
///
/// The Colour Theme grid binds the keys that leave it, under the Shell's own command names so one
/// override moves both: focus `tab` and the half-page moves leave the grid, then go on to the
/// Shell, which moves the focus or scrolls the page. `shift+tab` is a key the Shell keeps, so no
/// module sees it; it leaves the grid as the page loses the keyboard. Any other key the grid
/// doesn't take leaves the grid where it is.
pub const DISPLAY_BINDINGS: &[Binding<DisplayEvent>] = &[
    Binding::hidden(MOVE_DOWN, "j", DisplayEvent::Move(Step::Next)),
    Binding::hidden(MOVE_UP, "k", DisplayEvent::Move(Step::Prev)),
    Binding::hidden(ARROW_DOWN, "down", DisplayEvent::Move(Step::Next)),
    Binding::hidden(ARROW_UP, "up", DisplayEvent::Move(Step::Prev)),
    Binding::hidden(PREVIOUS_CHOICE, "h", DisplayEvent::Change(Step::Prev)),
    Binding::hidden(NEXT_CHOICE, "l", DisplayEvent::Change(Step::Next)),
    Binding::hidden(CHOICE_LEFT, "left", DisplayEvent::Change(Step::Prev)),
    Binding::hidden(CHOICE_RIGHT, "right", DisplayEvent::Change(Step::Next)),
    Binding::hidden(SELECT, "enter", DisplayEvent::Select),
    Binding::hidden(TOGGLE, "space", DisplayEvent::Toggle),
    Binding::hidden(FOCUS_NEXT, "tab", DisplayEvent::LeaveGrid),
    Binding::hidden(HALF_PAGE_DOWN, "ctrl+d", DisplayEvent::LeaveGrid),
    Binding::hidden(HALF_PAGE_UP, "ctrl+u", DisplayEvent::LeaveGrid),
];

/// Settings › Display's keymap under `config`'s overrides.
pub fn display_keymap(config: &KeyBindingConfig) -> Keymap<DisplayEvent> {
    Keymap::new(DISPLAY_BINDINGS, config)
}

/// Settings › Ledger's commands, with today's keys: `j`/`k` walk the fields, or an open list's
/// highlight, and `enter` edits a text field, opens a select's list or saves its highlight. None
/// is listed in the palette. While a text field is being edited none applies: every key types.
pub const LEDGER_BINDINGS: &[Binding<LedgerEvent>] = &[
    Binding::hidden(MOVE_DOWN, "j", LedgerEvent::Step(Step::Next)),
    Binding::hidden(MOVE_UP, "k", LedgerEvent::Step(Step::Prev)),
    Binding::hidden(ARROW_DOWN, "down", LedgerEvent::Step(Step::Next)),
    Binding::hidden(ARROW_UP, "up", LedgerEvent::Step(Step::Prev)),
    Binding::hidden(SELECT, "enter", LedgerEvent::Open),
];

/// Settings › Ledger's keymap under `config`'s overrides.
pub fn ledger_keymap(config: &KeyBindingConfig) -> Keymap<LedgerEvent> {
    Keymap::new(LEDGER_BINDINGS, config)
}

/// On Settings › Sync server, sync now.
pub const SYNC_NOW: &str = "settings.sync_now";
/// On Settings › Sync server, edit the server's address and access token.
pub const EDIT_SYNC_SERVER: &str = "settings.edit_sync_server";

/// Settings › Sync server's commands: `s` syncs now and `e` edits the address and access token,
/// which is not built. Both are listed in the palette, which opens the page first.
pub const SYNC_SERVER_BINDINGS: &[Binding<SyncServerEvent>] = &[
    Binding::listed(
        SYNC_NOW,
        "s",
        SyncServerEvent::SyncNow,
        "sync-server sync",
        msg::settings_command_sync,
    ),
    Binding::listed(
        EDIT_SYNC_SERVER,
        "e",
        SyncServerEvent::Edit,
        "sync-server edit",
        msg::settings_command_sync_edit,
    )
    .not_yet_built(),
];

/// Settings › Sync server's keymap under `config`'s overrides.
pub fn sync_server_keymap(config: &KeyBindingConfig) -> Keymap<SyncServerEvent> {
    Keymap::new(SYNC_SERVER_BINDINGS, config)
}

/// On Settings › Backups, Remove all API keys.
pub const REMOVE_API_KEYS: &str = "settings.remove_api_keys";

/// On Settings › Backups, back up now.
pub const BACKUP_NOW: &str = "settings.backup_now";
/// On Settings › Backups, export the Ledger as CSV.
pub const EXPORT_LEDGER: &str = "settings.export_ledger";
/// On Settings › Backups, set up or edit Git backup.
pub const EDIT_GIT: &str = "settings.edit_git";

/// Settings › Backups's commands: `B` backs up now, `X` exports, `e` edits Git backup (not built)
/// and `x` Remove all API keys, which asks first. `b` is the Shell's sidebar toggle. All are listed
/// in the palette, which opens the page first.
pub const BACKUPS_BINDINGS: &[Binding<BackupsEvent>] = &[
    Binding::listed(
        BACKUP_NOW,
        "B",
        BackupsEvent::BackupNow,
        "backups create",
        msg::settings_command_backups_create,
    ),
    Binding::listed(
        EXPORT_LEDGER,
        "X",
        BackupsEvent::ExportLedger,
        "backups export",
        msg::settings_command_backups_export,
    ),
    Binding::listed(
        EDIT_GIT,
        "e",
        BackupsEvent::EditGit,
        "backups edit-git",
        msg::settings_command_backups_edit_git,
    )
    .not_yet_built(),
    Binding::listed(
        REMOVE_API_KEYS,
        "x",
        BackupsEvent::RemoveKeys,
        "backups remove-api-keys",
        msg::settings_command_backups_remove_api_keys,
    ),
];

/// Settings › Backups's keymap under `config`'s overrides.
pub fn backups_keymap(config: &KeyBindingConfig) -> Keymap<BackupsEvent> {
    Keymap::new(BACKUPS_BINDINGS, config)
}

/// On Settings › Logs, a page of the log box down.
pub const PAGE_DOWN: &str = "settings.log_page_down";
/// On Settings › Logs, a page of the log box up.
pub const PAGE_UP: &str = "settings.log_page_up";
/// On Settings › Logs, the log box's oldest entry.
pub const OLDEST: &str = "settings.log_oldest";
/// On Settings › Logs, Clear logs.
pub const CLEAR_LOGS: &str = "settings.clear_logs";

/// Settings › Logs's commands, with today's keys: `h`/`l` the level, `j`/`k` a line, `J`/`K` a
/// page, `G` the oldest entry and `c` Clear logs, which the palette lists as `logs clear`.
pub const LOGS_BINDINGS: &[Binding<LogsEvent>] = &[
    Binding::hidden(PREVIOUS_CHOICE, "h", LogsEvent::Level(Step::Prev)),
    Binding::hidden(NEXT_CHOICE, "l", LogsEvent::Level(Step::Next)),
    Binding::hidden(CHOICE_LEFT, "left", LogsEvent::Level(Step::Prev)),
    Binding::hidden(CHOICE_RIGHT, "right", LogsEvent::Level(Step::Next)),
    Binding::hidden(
        MOVE_DOWN,
        "j",
        LogsEvent::Scroll(LogScroll::Line(Step::Next)),
    ),
    Binding::hidden(MOVE_UP, "k", LogsEvent::Scroll(LogScroll::Line(Step::Prev))),
    Binding::hidden(
        ARROW_DOWN,
        "down",
        LogsEvent::Scroll(LogScroll::Line(Step::Next)),
    ),
    Binding::hidden(
        ARROW_UP,
        "up",
        LogsEvent::Scroll(LogScroll::Line(Step::Prev)),
    ),
    Binding::hidden(
        PAGE_DOWN,
        "J",
        LogsEvent::Scroll(LogScroll::Page(Step::Next)),
    ),
    Binding::hidden(PAGE_UP, "K", LogsEvent::Scroll(LogScroll::Page(Step::Prev))),
    Binding::hidden(OLDEST, "G", LogsEvent::Scroll(LogScroll::Oldest)),
    Binding::listed(
        CLEAR_LOGS,
        "c",
        LogsEvent::ClearLogs,
        "logs clear",
        msg::settings_command_logs_clear,
    ),
];

/// Settings › Logs's keymap under `config`'s overrides.
pub fn logs_keymap(config: &KeyBindingConfig) -> Keymap<LogsEvent> {
    Keymap::new(LOGS_BINDINGS, config)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lib_viper::keymap::Palette;

    #[test]
    fn the_back_chord_is_esc_until_a_rebind_moves_it() {
        assert_eq!(back_chord(&KeyBindingConfig::default()), "esc");
        assert_eq!(
            back_chord(&KeyBindingConfig::overriding(BACK, "ctrl+q")),
            "ctrl+q"
        );
    }

    #[test]
    fn a_plain_pages_hints_read_the_frames_chords() {
        lib_locale::init_with_layers("en-US", &[msg::LAYER]);
        assert_eq!(
            settings_plain_page_legend(&KeyBindingConfig::overriding(MOVE_DOWN, "n")),
            [Hint::new("n/k", "scroll"), Hint::new("h", "index")]
        );
    }

    #[test]
    fn the_defaults_are_todays_keys() {
        let keymap = settings_frame_keymap(&KeyBindingConfig::default());

        for (chord, event) in [
            ("j", SettingsFrameEvent::Move(Step::Next)),
            ("k", SettingsFrameEvent::Move(Step::Prev)),
            ("g g", SettingsFrameEvent::Move(Step::First)),
            ("G", SettingsFrameEvent::Move(Step::Last)),
            ("enter", SettingsFrameEvent::Select),
            ("l", SettingsFrameEvent::EnterPage),
            ("right", SettingsFrameEvent::EnterPage),
            ("h", SettingsFrameEvent::FocusIndex),
            ("left", SettingsFrameEvent::FocusIndex),
            ("[", SettingsFrameEvent::StepPage(Step::Prev)),
            ("]", SettingsFrameEvent::StepPage(Step::Next)),
            ("p", SettingsFrameEvent::OpenPicker),
        ] {
            assert_eq!(keymap.event(chord), Some(event), "{chord}");
        }
        assert_eq!(keymap.listed().count(), 0, "the palette lists none");
    }

    #[test]
    fn the_general_defaults_are_todays_keys() {
        let keymap = general_keymap(&KeyBindingConfig::default());

        for (chord, event) in [
            ("j", GeneralEvent::Move(Step::Next)),
            ("down", GeneralEvent::Move(Step::Next)),
            ("k", GeneralEvent::Move(Step::Prev)),
            ("h", GeneralEvent::Change(Step::Prev)),
            ("left", GeneralEvent::Change(Step::Prev)),
            ("l", GeneralEvent::Change(Step::Next)),
            ("right", GeneralEvent::Change(Step::Next)),
            ("enter", GeneralEvent::Select),
        ] {
            assert_eq!(keymap.event(chord), Some(event), "{chord}");
        }
        assert_eq!(keymap.listed().count(), 0, "the palette lists none");
    }

    #[test]
    fn the_display_defaults_are_todays_keys() {
        let keymap = display_keymap(&KeyBindingConfig::default());

        for (chord, event) in [
            ("j", DisplayEvent::Move(Step::Next)),
            ("down", DisplayEvent::Move(Step::Next)),
            ("k", DisplayEvent::Move(Step::Prev)),
            ("h", DisplayEvent::Change(Step::Prev)),
            ("left", DisplayEvent::Change(Step::Prev)),
            ("l", DisplayEvent::Change(Step::Next)),
            ("right", DisplayEvent::Change(Step::Next)),
            ("enter", DisplayEvent::Select),
            ("space", DisplayEvent::Toggle),
            ("tab", DisplayEvent::LeaveGrid),
            ("ctrl+d", DisplayEvent::LeaveGrid),
            ("ctrl+u", DisplayEvent::LeaveGrid),
        ] {
            assert_eq!(keymap.event(chord), Some(event), "{chord}");
        }
        assert_eq!(keymap.listed().count(), 0, "the palette lists none");
    }

    #[test]
    fn keybindings_rebinds_a_frame_command() {
        let mut config = KeyBindingConfig::default();
        config
            .bindings
            .insert(PICKER.to_string(), "ctrl+p".to_string());
        let keymap = settings_frame_keymap(&config);

        assert_eq!(keymap.event("ctrl+p"), Some(SettingsFrameEvent::OpenPicker));
        assert_eq!(keymap.event("p"), None);
    }

    #[test]
    fn the_tracing_defaults_are_todays_keys() {
        let keymap = logs_keymap(&KeyBindingConfig::default());

        for (chord, event) in [
            ("h", LogsEvent::Level(Step::Prev)),
            ("left", LogsEvent::Level(Step::Prev)),
            ("l", LogsEvent::Level(Step::Next)),
            ("right", LogsEvent::Level(Step::Next)),
            ("j", LogsEvent::Scroll(LogScroll::Line(Step::Next))),
            ("up", LogsEvent::Scroll(LogScroll::Line(Step::Prev))),
            ("J", LogsEvent::Scroll(LogScroll::Page(Step::Next))),
            ("K", LogsEvent::Scroll(LogScroll::Page(Step::Prev))),
            ("G", LogsEvent::Scroll(LogScroll::Oldest)),
            ("c", LogsEvent::ClearLogs),
        ] {
            assert_eq!(keymap.event(chord), Some(event), "{chord}");
        }
        assert_eq!(
            keymap
                .listed()
                .map(|listed| listed.name)
                .collect::<Vec<_>>(),
            ["logs clear"]
        );
    }

    #[test]
    fn each_page_has_a_listed_command_with_no_key_and_the_domain_pages_an_alias() {
        lib_locale::init_with_layers("en-US", &[msg::LAYER]);
        let keymap = settings_page_keymap(&KeyBindingConfig::default());
        let mut pages: Vec<_> = SettingsPage::ALL.to_vec();
        pages.push(SettingsPage::History);

        let listed: Vec<_> = keymap.bindings().collect();
        assert_eq!(listed.len(), 18);
        for page in pages {
            let name = format!("settings {}", page.id());
            let bound = listed
                .iter()
                .find(|bound| matches!(bound.palette, Palette::Listed { name: n, .. } if n == name))
                .unwrap_or_else(|| panic!("{name} is listed"));
            assert_eq!(bound.chord, "", "{name} has no key");
            let command = keymap.event_for(bound.command);
            assert_eq!(command, Some(SettingsFrameEvent::OpenPage(page)), "{name}");
            let Palette::Listed {
                description,
                aliases,
                ..
            } = bound.palette
            else {
                unreachable!("matched as listed");
            };
            assert!(!description().is_empty(), "{name}");
            let domain = matches!(
                page,
                SettingsPage::Units
                    | SettingsPage::Institutions
                    | SettingsPage::Accounts
                    | SettingsPage::Categories
                    | SettingsPage::Tags
                    | SettingsPage::Payees
                    | SettingsPage::Documents
                    | SettingsPage::Inventory
            );
            assert_eq!(aliases.len(), usize::from(domain), "{name}");
            if domain {
                assert_eq!(aliases, [format!("{} settings", page.id())], "{name}");
            }
        }
    }

    #[test]
    fn the_page_actions_are_listed_on_their_keys() {
        let sync = sync_server_keymap(&KeyBindingConfig::default());
        assert_eq!(sync.event("s"), Some(SyncServerEvent::SyncNow));
        assert_eq!(sync.event("e"), Some(SyncServerEvent::Edit));

        let backups = backups_keymap(&KeyBindingConfig::default());
        for (chord, event) in [
            ("B", BackupsEvent::BackupNow),
            ("X", BackupsEvent::ExportLedger),
            ("e", BackupsEvent::EditGit),
            ("x", BackupsEvent::RemoveKeys),
        ] {
            assert_eq!(backups.event(chord), Some(event), "{chord}");
        }
        assert_eq!(backups.event("b"), None, "b is the Shell's sidebar toggle");
        assert_eq!(
            backups
                .listed()
                .map(|listed| listed.name)
                .collect::<Vec<_>>(),
            [
                "backups create",
                "backups export",
                "backups edit-git",
                "backups remove-api-keys"
            ]
        );
    }

    #[test]
    fn the_colour_commands_choose_what_is_typed_and_show_the_page_otherwise() {
        let keymap = colour_keymap(&KeyBindingConfig::default());
        let sent = |command, argument: &str| {
            keymap.palette_event(command, &[ArgumentValue::Text(argument.to_string())])
        };

        assert_eq!(
            sent(COLOUR_THEME, "high-contrast"),
            Some(DisplayEvent::ChooseColour(ColourChoice::Theme(
                "high_contrast"
            )))
        );
        assert_eq!(
            sent(COLOUR_THEME, " Nord "),
            Some(DisplayEvent::ChooseColour(ColourChoice::Theme("nord")))
        );
        assert_eq!(sent(COLOUR_THEME, ""), Some(DisplayEvent::ShowColour));
        assert_eq!(sent(COLOUR_THEME, "nope"), Some(DisplayEvent::ShowColour));
        assert_eq!(
            sent(COLOUR_APPEARANCE, "dark"),
            Some(DisplayEvent::ChooseColour(ColourChoice::Appearance(
                ColourAppearance::Dark
            )))
        );
        assert_eq!(sent(COLOUR_APPEARANCE, "x"), Some(DisplayEvent::ShowColour));
    }

    #[test]
    fn every_built_in_colour_theme_is_a_completion_of_colour_theme() {
        for theme in ColourTheme::built_in() {
            assert!(
                THEME_VALUES.contains(&theme.id.replace('_', "-").as_str()),
                "{}",
                theme.id
            );
        }
    }
}
