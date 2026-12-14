//! Settings › AI assistants (16v, #1741, redrawn by #1828): one Server block, the switch and its
//! three states (Off, On, Not running with its reason), Reachable from (this device only,
//! ADR-0034), the Port and the full Address, then the line pointing to This Ledger › Permissions,
//! over the ASSISTANTS table, A–Z ignoring case, NAME · ADDED and the row's actions. What each
//! Assistant may do is each Ledger's Assistant Permission (ADR-0076), so there are no levels here,
//! and no Edit: a name is fixed once added.
//!
//! `:assistants port` and a click on the Port row open Change port (#1816, ADR-0068); there is no
//! letter key. The port it sets is the ports' shared one, so the page reads it on every draw.
//!
//! The switch writes `[AI-Assistants] enabled` (ADR-0068) and starts or stops the server at once.
//! A start reads the device's configuration files first: while one fails the ownership check or
//! its read, the server isn't started and the row names the file and the `chmod` that fixes it,
//! with Add Unavailable and that file's Assistants not listed (DESKTOP-230). Otherwise every start
//! hands the server the Assistants. A failure after switching on shows only in the row; one at a
//! Client's start ([`AssistantsPageEvent::BringUp`]) also raises an Error Toast, as a refused file
//! does whether or not the server is on.
//!
//! An Assistant from a configuration file other than the user's is an Override: its row names the
//! file, and Rotate token and Revoke on it raise an Info Toast naming it rather than opening.
//!
//! The Assistants are read when the page is built and again after each Dialog closes, not on every
//! draw, since the files are on disk. The selection is an Assistant's name key, resolved on every
//! read, so a revoked Assistant leaves the first row selected.
//!
//! Log Access (ADR-0079), whether an Assistant may read this device's log, is set on the page:
//! `L` on the selected row, `:assistants log [assistant]`, and the detail pane's toggle. It is the
//! user's own Assistant's, so an Override's is refused with an Info Toast naming its file, as its
//! Rotate token and Revoke are. The TUI captures no log, so it takes neither the key nor the Command.
//!
//! At X-Large the page docks a detail pane on the selected Assistant (DESKTOP-148,
//! [`AssistantsPageEvent::SetDocked`]). While it is docked a Success or Info outcome (an Assistant
//! added, revoked or its token rotated, its Log Access turned on or off, the server on or off) lands in its ACTIVITY instead of
//! raising a Toast, as Units' do; an Error still toasts (ADR-0027). The Dialogs raise no Success
//! Toast themselves: the page lands what each did as it closes.

use std::path::{Path, PathBuf};

use lib_core::DateStyle;
use lib_list_cursor::{Step, resolve, step};
use lib_locale::format::{format_date, format_time_minutes};
use lib_toast::{Notice, ToastKind};
use lib_viper::display::PageDisplay;
use lib_viper::keymap::{KeyBindingConfig, Keymap, MOVE_DOWN, MOVE_UP, NEW};
use lib_viper::presenter::{PagePresenter, Presenter};
use lib_viper::view::{Hint, count};

use super::assistants_pane::{ActivityLine, AssistantsPane, PaneInput, assistants_pane};
use super::token_step::mcp_address;
use super::{refusal_text, refused_file_text};
use crate::interactor::{SetLogAccess, StartServer, Started, SwitchServer, Switched};
use crate::keymap::{REVOKE, ROTATE, SERVER, assistants_page_keymap};
use crate::protocols::{
    AssistantChange, AssistantPorts, AssistantsDialog, AssistantsOutcome, AssistantsRouter,
};
use crate::server::{Reason, ServerStatus};
use crate::{Assistant, AssistantSource, DeviceAssistants, Error, Result, msg, name_key};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssistantsPageEvent {
    /// `j`/`k`, `g g`, `G`, `Ctrl-d`/`Ctrl-u` and their arrow, Home/End and Page keys.
    Move(Step),
    /// A click on a row, by the Assistant's name.
    Select(String),
    /// `n` and the square **+**: opens Add assistant.
    New,
    /// `x` and `r`: Revoke or Rotate the token of the selected Assistant.
    Revoke,
    Rotate,
    /// `assistants revoke <name>` and `assistants rotate <name>`: the Assistant named, ignoring
    /// case.
    RevokeNamed(String),
    RotateNamed(String),
    /// A row's **Rotate token** and **Revoke**, its menu's entries and the pane's buttons, on the
    /// Assistant named.
    RotateRow(String),
    RevokeRow(String),
    /// A right-click on a row: selects it and opens its menu.
    OpenMenu(String),
    /// `Esc` or a click elsewhere while a menu is open.
    CloseMenu,
    /// An entry of the open menu, run on the menu's row.
    Menu(MenuAction),
    /// `s` and a click on the switch.
    ToggleServer,
    /// `L`: turns the selected Assistant's Log Access on or off.
    ToggleLogAccess,
    /// `assistants log <name>`: the Assistant named, ignoring case.
    ToggleLogAccessNamed(String),
    /// A click on the pane's Log access toggle, on the Assistant named.
    ToggleLogAccessRow(String),
    /// `:assistants port` and, on the Desktop, a click on the Port row: opens Change port.
    ChangePort,
    /// The Client started: raises an Error Toast for each configuration file refused, and brings
    /// the server up when the switch is on (ADR-0068), a failure raising an Error Toast as well as
    /// showing in the row.
    BringUp,
    /// A Ledger opened or closed: the server reads `path` from now on, without a restart
    /// (ADR-0068), and with none open an Assistant's tools answer with an error, which the Server
    /// block says. A Ledger can be open with no file, as a test's in-memory one is.
    Ledger {
        state: LedgerState,
        path: Option<PathBuf>,
    },
    /// The open Dialog closed, with what its confirm did or `None` when cancelled.
    DialogClosed(Option<AssistantsOutcome>),
    /// Whether the detail pane is docked (X-Large), which sends outcomes to ACTIVITY.
    SetDocked(bool),
}

impl AssistantsPageEvent {
    /// Whether the event sets an Assistant's Log Access: the one list of those events, which a
    /// Client that serves no log asks rather than naming them. Every variant is named, so a new
    /// one fails to compile until it is decided.
    pub fn sets_log_access(&self) -> bool {
        match self {
            Self::ToggleLogAccess | Self::ToggleLogAccessNamed(_) | Self::ToggleLogAccessRow(_) => {
                true
            }
            Self::Move(_)
            | Self::Select(_)
            | Self::New
            | Self::Revoke
            | Self::Rotate
            | Self::RevokeNamed(_)
            | Self::RotateNamed(_)
            | Self::RotateRow(_)
            | Self::RevokeRow(_)
            | Self::OpenMenu(_)
            | Self::CloseMenu
            | Self::Menu(_)
            | Self::ToggleServer
            | Self::ChangePort
            | Self::BringUp
            | Self::Ledger { .. }
            | Self::DialogClosed(_)
            | Self::SetDocked(_) => false,
        }
    }
}

/// An action a row's menu offers, the row's own links and the pane's buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    RotateToken,
    RevokeAssistant,
}

impl MenuAction {
    /// In menu order, the destructive one last.
    pub(super) const ALL: [Self; 2] = [Self::RotateToken, Self::RevokeAssistant];

    /// A stable name (`rotate-token`), for a Client's element ids and tests.
    pub fn slug(self) -> &'static str {
        match self {
            Self::RotateToken => "rotate-token",
            Self::RevokeAssistant => "revoke-assistant",
        }
    }

    /// The event this action raises for the Assistant `name`.
    pub fn event(self, name: &str) -> AssistantsPageEvent {
        match self {
            Self::RotateToken => AssistantsPageEvent::RotateRow(name.to_owned()),
            Self::RevokeAssistant => AssistantsPageEvent::RevokeRow(name.to_owned()),
        }
    }

    /// The row's link and the pane's button label, a verb alone.
    pub fn label(self) -> String {
        match self {
            Self::RotateToken => msg::assistant_pane_rotate(),
            Self::RevokeAssistant => msg::assistant_pane_revoke(),
        }
    }

    fn entry(self) -> MenuEntry {
        match self {
            Self::RotateToken => MenuEntry {
                action: self,
                label: msg::assistant_menu_rotate(),
                destructive: false,
            },
            Self::RevokeAssistant => MenuEntry {
                action: self,
                label: msg::assistant_menu_revoke(),
                destructive: true,
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuEntry {
    pub action: MenuAction,
    pub label: String,
    pub destructive: bool,
}

/// The menu open on a row, its entries in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowMenu {
    /// The row's name key.
    pub row: String,
    pub entries: Vec<MenuEntry>,
}

/// The line under the heading pointing to This Ledger › Permissions (#1828): `lead`, then `link`,
/// then `command`, the Command that opens it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionsLink {
    pub lead: String,
    pub link: String,
    pub command: String,
}

/// The page as drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantsPageViewModel {
    pub server: ServerBlock,
    pub permissions_link: PermissionsLink,
    pub table_heading: String,
    /// `2 assistants`, for the heading's meta and the status line.
    pub count: String,
    /// Whether Add assistant can open: not while a configuration file is refused.
    pub add_available: bool,
    pub column_name: String,
    pub column_added: String,
    /// A–Z, ignoring case.
    pub rows: Vec<AssistantRow>,
    /// The row's actions, in order: Rotate token, then Revoke.
    pub actions: Vec<MenuAction>,
    /// What shows in place of the table while there are no Assistants.
    pub empty: Option<String>,
    /// Why some Assistants aren't shown: each refused file and its fix, or no file at all. Shown
    /// here while the Server row doesn't already say it.
    pub load_error: Option<String>,
    pub footnote: String,
    /// The selected row's name key.
    pub selected: Option<String>,
    pub hints: Vec<Hint>,
    /// The Dialog the page last opened, until it closes.
    pub open_dialog: Option<AssistantsDialog>,
    /// The menu a right-click opened, until any other event.
    pub menu: Option<RowMenu>,
    /// The detail pane, while docked; `None` below X-Large.
    pub pane: Option<AssistantsPane>,
}

/// The server's state as the row draws it, beside its words: never colour alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerState {
    Off,
    On,
    NotRunning,
}

/// The ASSISTANT ACCESS · MCP SERVER block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerBlock {
    pub heading: String,
    pub label: String,
    pub state: ServerState,
    /// `Off`, `On` or `Not running`.
    pub status: String,
    /// Whether the switch is on, which a Not running server still is.
    pub switch_on: bool,
    /// Why a switched-on server isn't running, on a line under the row.
    pub reason: Option<String>,
    /// The muted note while the server is on with no Ledger open.
    pub no_ledger: Option<String>,
    /// `Reachable from` · `This device only`, with its muted line: the server binds no network.
    pub reachable_label: String,
    pub reachable: String,
    pub reachable_note: String,
    /// `Port` · `7421`, which a click opens Change port on.
    pub port_label: String,
    pub port: String,
    /// `Address` · the full URL an Assistant pastes, `http://127.0.0.1:7421/mcp`.
    pub address_label: String,
    pub address: String,
    /// What sets the switch above the file, `PERSONAL_LEDGER_AI_ASSISTANTS__ENABLED`, with the
    /// note the row draws: the switch writes nothing while it is set.
    pub server_overridden: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantRow {
    /// The name key the row is selected by.
    pub key: String,
    pub name: String,
    pub added: String,
    /// For an Override: `set by <file>`, the tag after its name.
    pub overridden: Option<String>,
    /// For an Override: why its actions are refused, in place of them.
    pub actions_refused: Option<String>,
}

/// Whether a Ledger is open, which the page's no-Ledger note reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LedgerState {
    Open,
    Closed,
}

impl From<bool> for LedgerState {
    fn from(open: bool) -> Self {
        if open { Self::Open } else { Self::Closed }
    }
}

pub struct AssistantsPagePresenter {
    ports: AssistantPorts,
    keymap: Keymap<AssistantsPageEvent>,
    /// `[AI-Assistants] enabled`, as read at start and written by the switch.
    enabled: bool,
    ledger: LedgerState,
    /// The Open Ledger's name as Add's token step names it: its file name, `this Ledger` for one
    /// with no file, `None` with none open.
    ledger_name: Option<String>,
    /// The Assistants as last read.
    loaded: Result<DeviceAssistants>,
    /// The selected row's name key.
    selected: Option<String>,
    open_dialog: Option<AssistantsDialog>,
    /// The row whose menu is open, by name key.
    menu: Option<String>,
    date_style: Option<DateStyle>,
    docked: bool,
    /// This session's Success and Info outcomes landed while docked, newest first.
    activity: Vec<ActivityLine>,
}

impl AssistantsPagePresenter {
    /// The page over `ports`, which carry `[AI-Assistants] port`, with the switch as its `enabled`
    /// holds it and its keys built from `config`. It reads the configuration files and starts
    /// nothing: [`AssistantsPageEvent::BringUp`] does.
    pub fn new(
        ports: AssistantPorts,
        enabled: bool,
        ledger: LedgerState,
        config: &KeyBindingConfig,
    ) -> Self {
        let loaded = ports.file.read();
        Self {
            ports,
            keymap: assistants_page_keymap(config),
            enabled,
            ledger,
            ledger_name: ledger_name(ledger, None),
            loaded,
            selected: None,
            open_dialog: None,
            menu: None,
            date_style: None,
            docked: false,
            activity: Vec::new(),
        }
    }
}

/// The Open Ledger's name for Add's token step: its file name, else `this Ledger`.
fn ledger_name(state: LedgerState, path: Option<&Path>) -> Option<String> {
    match state {
        LedgerState::Closed => None,
        LedgerState::Open => Some(
            path.and_then(Path::file_name)
                .map_or_else(msg::assistant_permissions_this_ledger, |name| {
                    name.to_string_lossy().into_owned()
                }),
        ),
    }
}

impl Presenter for AssistantsPagePresenter {
    type Event = AssistantsPageEvent;
    type ViewModel = AssistantsPageViewModel;
    type Router<'r> = dyn AssistantsRouter + 'r;

    /// Revoke and Rotate act on the selected Assistant and Add needs files it can write, so
    /// without them the page refuses the key rather than swallowing it. `SetDocked` is taken only
    /// as a change.
    fn takes(&self, event: &AssistantsPageEvent) -> bool {
        match event {
            AssistantsPageEvent::New => self.add_available(),
            AssistantsPageEvent::Revoke
            | AssistantsPageEvent::Rotate
            | AssistantsPageEvent::ToggleLogAccess => self.selected_key().is_some(),
            AssistantsPageEvent::SetDocked(docked) => *docked != self.docked,
            _ => true,
        }
    }

    fn handle(&mut self, event: AssistantsPageEvent, router: &mut Self::Router<'_>) {
        // Any event but the menu's own closes it, as a key or click elsewhere does.
        let menu = self.menu.take();
        match event {
            AssistantsPageEvent::Move(towards) => self.step(towards),
            AssistantsPageEvent::Select(name) => {
                self.select(&name);
            }
            AssistantsPageEvent::New => {
                if self.add_available() {
                    self.open(
                        AssistantsDialog::AddAssistant {
                            ledger: self.ledger_name.clone(),
                        },
                        router,
                    );
                }
            }
            AssistantsPageEvent::Revoke => {
                if let Some(assistant) = self.selected_assistant() {
                    self.act(MenuAction::RevokeAssistant, &assistant, router);
                }
            }
            AssistantsPageEvent::Rotate => {
                if let Some(assistant) = self.selected_assistant() {
                    self.act(MenuAction::RotateToken, &assistant, router);
                }
            }
            AssistantsPageEvent::RevokeNamed(name) => {
                if let Some(assistant) = self.named(&name, router) {
                    self.act(MenuAction::RevokeAssistant, &assistant, router);
                }
            }
            AssistantsPageEvent::RotateNamed(name) => {
                if let Some(assistant) = self.named(&name, router) {
                    self.act(MenuAction::RotateToken, &assistant, router);
                }
            }
            AssistantsPageEvent::RevokeRow(name) => {
                if let Some(assistant) = self.find(&name) {
                    self.act(MenuAction::RevokeAssistant, &assistant, router);
                }
            }
            AssistantsPageEvent::RotateRow(name) => {
                if let Some(assistant) = self.find(&name) {
                    self.act(MenuAction::RotateToken, &assistant, router);
                }
            }
            AssistantsPageEvent::OpenMenu(name) => {
                if self.select(&name) {
                    self.menu = Some(name_key(&name));
                }
            }
            AssistantsPageEvent::CloseMenu => {}
            AssistantsPageEvent::Menu(action) => {
                if let Some(assistant) = menu.and_then(|key| self.find(&key)) {
                    self.act(action, &assistant, router);
                }
            }
            AssistantsPageEvent::ToggleServer => self.toggle_server(router),
            event if event.sets_log_access() && !self.ports.device.serves_log() => {}
            AssistantsPageEvent::ToggleLogAccess => {
                if let Some(assistant) = self.selected_assistant() {
                    self.toggle_log_access(&assistant, router);
                }
            }
            AssistantsPageEvent::ToggleLogAccessNamed(name) => {
                if let Some(assistant) = self.named(&name, router) {
                    self.toggle_log_access(&assistant, router);
                }
            }
            AssistantsPageEvent::ToggleLogAccessRow(name) => {
                if let Some(assistant) = self.find(&name) {
                    self.toggle_log_access(&assistant, router);
                }
            }
            AssistantsPageEvent::ChangePort => self.open(AssistantsDialog::ChangePort, router),
            AssistantsPageEvent::BringUp => self.bring_up(router),
            AssistantsPageEvent::Ledger { state, path } => {
                self.ledger = state;
                self.ledger_name = ledger_name(state, path.as_deref());
                self.ports.server.set_ledger(path);
            }
            AssistantsPageEvent::SetDocked(docked) => {
                self.docked = docked;
                self.menu = menu;
            }
            AssistantsPageEvent::DialogClosed(outcome) => self.dialog_closed(outcome, router),
        }
    }

    fn view_model(&self) -> AssistantsPageViewModel {
        let sorted = self.sorted();
        let rows: Vec<AssistantRow> = sorted.iter().map(|assistant| self.row(assistant)).collect();
        let selected = resolve(
            rows.iter().map(|row| row.key.clone()),
            self.selected.clone(),
        );
        let server = self.server_block();
        // The Server row names a refused file while switched on, so it isn't said twice.
        let load_error = self
            .load_error()
            .filter(|text| server.reason.as_ref() != Some(text));
        let pane = self.docked.then(|| {
            let selected_assistant = sorted
                .iter()
                .copied()
                .find(|assistant| Some(name_key(&assistant.name)) == selected);
            assistants_pane(&PaneInput {
                selected: selected_assistant,
                server: &server,
                port: self.ports.port.get(),
                add_available: self.add_available(),
                added: selected_assistant
                    .map(|assistant| format_date(assistant.created, self.date_style))
                    .unwrap_or_default(),
                ledger: self.ledger_name.as_deref(),
                activity: &self.activity,
                serves_log: self.ports.device.serves_log(),
            })
        });
        AssistantsPageViewModel {
            server,
            permissions_link: PermissionsLink {
                lead: msg::assistant_permissions_link_lead(),
                link: msg::assistant_permissions_link(),
                command: msg::assistant_permissions_link_command(),
            },
            table_heading: msg::assistant_table_heading(),
            count: msg::assistant_count(count(rows.len())),
            add_available: self.add_available(),
            column_name: msg::assistant_column_name(),
            column_added: msg::assistant_column_added(),
            selected,
            empty: (rows.is_empty() && self.load_error().is_none())
                .then(|| msg::assistant_empty(self.keymap.hint_chord(NEW))),
            rows,
            actions: MenuAction::ALL.to_vec(),
            load_error,
            footnote: msg::assistant_footnote(),
            hints: self.hints(),
            open_dialog: self.open_dialog.clone(),
            menu: self.menu.clone().map(|row| RowMenu {
                row,
                entries: MenuAction::ALL.into_iter().map(MenuAction::entry).collect(),
            }),
            pane,
        }
    }
}

impl PagePresenter for AssistantsPagePresenter {
    type Outcome = AssistantsOutcome;

    fn dialog_closed(outcome: Option<AssistantsOutcome>) -> Option<AssistantsPageEvent> {
        Some(AssistantsPageEvent::DialogClosed(outcome))
    }

    fn keymap(&self) -> &Keymap<AssistantsPageEvent> {
        &self.keymap
    }

    fn rebind(&mut self, keys: &KeyBindingConfig) {
        self.keymap = assistants_page_keymap(keys);
    }

    fn display(&mut self, display: &PageDisplay) {
        self.date_style = display.date_style;
    }
}

impl AssistantsPagePresenter {
    /// The Assistants as read, A–Z ignoring case; none while the files won't read.
    fn sorted(&self) -> Vec<&Assistant> {
        let mut assistants: Vec<&Assistant> = self
            .loaded
            .iter()
            .flat_map(|device| device.assistants.iter())
            .collect();
        assistants.sort_by_cached_key(|assistant| name_key(&assistant.name));
        assistants
    }

    fn row(&self, assistant: &Assistant) -> AssistantRow {
        let file = overriding_file(assistant);
        AssistantRow {
            key: name_key(&assistant.name),
            name: assistant.name.clone(),
            added: format_date(assistant.created, self.date_style),
            overridden: file.map(|file| msg::assistant_override_tag(&file.display().to_string())),
            actions_refused: file.map(|_| msg::assistant_override_refused()),
        }
    }

    fn keys(&self) -> Vec<String> {
        self.sorted()
            .into_iter()
            .map(|assistant| name_key(&assistant.name))
            .collect()
    }

    /// The selected row's name key: the stored one while it is still listed, else the first.
    fn selected_key(&self) -> Option<String> {
        resolve(self.keys(), self.selected.clone())
    }

    fn selected_assistant(&self) -> Option<Assistant> {
        self.find(&self.selected_key()?)
    }

    /// The Assistant listed under `name`, matched by [`name_key`].
    fn find(&self, name: &str) -> Option<Assistant> {
        self.loaded.as_ref().ok()?.named(name).cloned()
    }

    /// Selects the row named `name`, returning whether it is listed.
    fn select(&mut self, name: &str) -> bool {
        let key = name_key(name);
        let listed = self.keys().contains(&key);
        if listed {
            self.selected = Some(key);
        }
        listed
    }

    fn step(&mut self, towards: Step) {
        let keys = self.keys();
        let at = self
            .selected_key()
            .and_then(|key| keys.iter().position(|listed| *listed == key));
        if let Some(at) = at {
            self.selected = keys.get(step(at, keys.len(), towards)).cloned();
        }
    }

    /// The Assistant named `name`, ignoring case, or a status-line note that none is.
    fn named(&self, name: &str, router: &mut dyn AssistantsRouter) -> Option<Assistant> {
        let found = self.find(name);
        if found.is_none() {
            router.notify(Notice::Status(msg::assistant_no_such_assistant(name)));
        }
        found
    }

    /// Selects `assistant` and opens `action`'s Dialog on it; for an Override, an Info Toast
    /// naming its file instead, as the Interactor would refuse it (ADR-0076).
    fn act(
        &mut self,
        action: MenuAction,
        assistant: &Assistant,
        router: &mut dyn AssistantsRouter,
    ) {
        self.select(&assistant.name);
        if let Some(file) = overriding_file(assistant) {
            let refused = Error::Overridden {
                file: file.to_path_buf(),
            };
            self.land(
                ToastKind::Info,
                refusal_text(&refused, &assistant.name),
                router,
            );
            return;
        }
        let dialog = match action {
            MenuAction::RotateToken => AssistantsDialog::RotateToken(assistant.name.clone()),
            MenuAction::RevokeAssistant => {
                AssistantsDialog::RevokeAssistant(assistant.name.clone())
            }
        };
        self.open(dialog, router);
    }

    /// Turns `assistant`'s Log Access the other way and reads the files again, landing what it
    /// did; an Override's is refused with an Info Toast naming its file, any other refusal an
    /// Error Toast.
    fn toggle_log_access(&mut self, assistant: &Assistant, router: &mut dyn AssistantsRouter) {
        self.select(&assistant.name);
        let log_access = !assistant.log_access;
        let set = SetLogAccess {
            name: assistant.name.clone(),
            log_access,
        }
        .run(&*self.ports.file, &*self.ports.server);
        self.loaded = self.ports.file.read();
        match set {
            Ok(()) => {
                let text = if log_access {
                    msg::assistant_toast_log_on(&assistant.name)
                } else {
                    msg::assistant_toast_log_off(&assistant.name)
                };
                self.land(ToastKind::Success, text, router);
            }
            Err(refusal @ Error::Overridden { .. }) => {
                self.land(
                    ToastKind::Info,
                    refusal_text(&refusal, &assistant.name),
                    router,
                );
            }
            Err(refusal) => router.notify(Notice::Toast(
                ToastKind::Error,
                refusal_text(&refusal, &assistant.name),
            )),
        }
    }

    fn dialog_closed(
        &mut self,
        outcome: Option<AssistantsOutcome>,
        router: &mut dyn AssistantsRouter,
    ) {
        self.open_dialog = None;
        // Change port writes `[AI-Assistants]`, not an Assistant, so there is nothing to read
        // again.
        if !matches!(outcome, Some(AssistantsOutcome::PortChanged { .. })) {
            self.loaded = self.ports.file.read();
        }
        match outcome {
            Some(AssistantsOutcome::Assistant { change, name }) => {
                if change == AssistantChange::Added {
                    self.select(&name);
                }
                let (kind, text) = match change {
                    AssistantChange::Added => {
                        (ToastKind::Success, msg::assistant_toast_added(&name))
                    }
                    AssistantChange::Revoked => {
                        (ToastKind::Success, msg::assistant_toast_revoked(&name))
                    }
                    AssistantChange::Rotated => {
                        (ToastKind::Info, msg::assistant_toast_rotated(&name))
                    }
                };
                self.land(kind, text, router);
            }
            Some(AssistantsOutcome::PortChanged { port, moved }) => {
                let address = mcp_address(port);
                let port = port.to_string();
                let text = if moved {
                    msg::assistant_toast_port_moved(&port, &address)
                } else {
                    msg::assistant_toast_port_saved(&port, &address)
                };
                self.land(ToastKind::Success, text, router);
            }
            None => {}
        }
    }

    /// The docked detail pane is already in view beside the row, so a Success or Info outcome goes
    /// to ACTIVITY, newest first, instead of raising a Toast (DESKTOP-148), as Units' do.
    fn land(&mut self, kind: ToastKind, text: String, router: &mut dyn AssistantsRouter) {
        if self.docked {
            let clock = &self.ports.clock;
            let time = format_time_minutes(clock.local_time(clock.now()).time());
            self.activity.insert(0, ActivityLine { time, text });
        } else {
            router.notify(Notice::Toast(kind, text));
        }
    }

    fn open(&mut self, dialog: AssistantsDialog, router: &mut dyn AssistantsRouter) {
        if router.open_dialog(dialog.clone()) {
            self.open_dialog = Some(dialog);
        }
    }

    /// Whether Add assistant can open: the files read and none is refused.
    fn add_available(&self) -> bool {
        self.loaded
            .as_ref()
            .is_ok_and(|device| device.refused.is_empty())
    }

    /// Why some Assistants aren't shown: each refused file with its fix, or no file at all.
    fn load_error(&self) -> Option<String> {
        match &self.loaded {
            Ok(device) if device.refused.is_empty() => None,
            Ok(device) => Some(
                device
                    .refused
                    .iter()
                    .map(refused_file_text)
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            Err(error) => Some(load_error_text(error)),
        }
    }

    /// At a Client's start: an Error Toast for each refused file, then the server, if switched
    /// on.
    fn bring_up(&mut self, router: &mut dyn AssistantsRouter) {
        self.loaded = self.ports.file.read();
        if let Ok(device) = &self.loaded {
            for refused in &device.refused {
                router.notify(Notice::Toast(ToastKind::Error, refused_file_text(refused)));
            }
        }
        if self.enabled {
            self.start(router, true);
        }
    }

    /// Writes the switch's new value, then starts or stops the server. A value that won't write
    /// changes nothing.
    fn toggle_server(&mut self, router: &mut dyn AssistantsRouter) {
        if let Some(source) = self.ports.switch.enabled_override() {
            self.land(
                ToastKind::Info,
                msg::assistant_toast_server_overridden(&source),
                router,
            );
            return;
        }
        let enabled = !self.enabled;
        let switch = SwitchServer {
            enabled,
            port: self.ports.port.get(),
        };
        match switch.run(&*self.ports.switch, &*self.ports.file, &*self.ports.server) {
            Err(_) => router.notify(Notice::Toast(
                ToastKind::Error,
                msg::assistant_toast_setting_failed(),
            )),
            Ok(Switched::Stopped) => {
                self.enabled = enabled;
                self.land(ToastKind::Info, msg::assistant_toast_server_off(), router);
            }
            Ok(Switched::Started(started)) => {
                self.enabled = enabled;
                self.started(started, router, false);
            }
        }
    }

    /// Starts the server unless a configuration file is refused, then hands it the Assistants.
    /// `at_launch` raises a bind failure as an Error Toast too; switched on from the page, a
    /// failure shows only in the row. A refused file was toasted by [`Self::bring_up`] already.
    fn start(&mut self, router: &mut dyn AssistantsRouter, at_launch: bool) {
        let started = StartServer {
            port: self.ports.port.get(),
        }
        .run(&*self.ports.file, &*self.ports.server);
        self.started(started, router, at_launch);
    }

    fn started(&mut self, started: Started, router: &mut dyn AssistantsRouter, at_launch: bool) {
        let status = match started {
            Started::Refused(device) => {
                self.loaded = Ok(device);
                return;
            }
            Started::Ran { loaded, status } => {
                self.loaded = loaded;
                status
            }
        };
        match status {
            ServerStatus::On { port } => {
                if !at_launch {
                    self.land(
                        ToastKind::Success,
                        msg::assistant_toast_server_on(&port.to_string()),
                        router,
                    );
                }
            }
            ServerStatus::NotRunning(reason) => {
                if at_launch {
                    router.notify(Notice::Toast(
                        ToastKind::Error,
                        msg::assistant_toast_server_failed(&self.reason_text(reason)),
                    ));
                }
            }
            ServerStatus::Off => {}
        }
    }

    fn reason_text(&self, reason: Reason) -> String {
        let port = self.ports.port.get().to_string();
        match reason {
            Reason::AddrInUse => msg::assistant_server_port_in_use(&port),
            Reason::BindFailed => msg::assistant_server_bind_failed(&port),
        }
    }

    fn server_block(&self) -> ServerBlock {
        let refused = self
            .loaded
            .as_ref()
            .is_ok_and(|device| !device.refused.is_empty());
        let (state, status, reason) = if !self.enabled {
            (ServerState::Off, msg::assistant_server_off(), None)
        } else if refused {
            (
                ServerState::NotRunning,
                msg::assistant_server_not_running(),
                self.load_error(),
            )
        } else {
            match self.ports.server.status() {
                ServerStatus::Off => (ServerState::Off, msg::assistant_server_off(), None),
                ServerStatus::On { .. } => (ServerState::On, msg::assistant_server_on(), None),
                ServerStatus::NotRunning(reason) => (
                    ServerState::NotRunning,
                    msg::assistant_server_not_running(),
                    Some(self.reason_text(reason)),
                ),
            }
        };
        ServerBlock {
            heading: msg::assistant_server_heading(),
            label: msg::assistant_server_label(),
            no_ledger: (state == ServerState::On && self.ledger == LedgerState::Closed)
                .then(msg::assistant_server_no_ledger),
            state,
            status,
            switch_on: self.enabled,
            reason,
            reachable_label: msg::assistant_reachable_label(),
            reachable: msg::assistant_reachable_value(),
            reachable_note: msg::assistant_reachable_note(),
            port_label: msg::assistant_port_label(),
            port: self.ports.port.get().to_string(),
            address_label: msg::assistant_field_address(),
            address: mcp_address(self.ports.port.get()),
            server_overridden: self
                .ports
                .switch
                .enabled_override()
                .map(|source| msg::assistant_server_overridden(&source)),
        }
    }

    fn hints(&self) -> Vec<Hint> {
        vec![
            Hint::new(
                self.keymap.hint_chords(&[MOVE_DOWN, MOVE_UP]),
                msg::assistant_hint_row(),
            ),
            Hint::new(self.keymap.hint_chord(NEW), msg::assistant_hint_add()),
            Hint::new(
                self.keymap.hint_chord(ROTATE),
                msg::assistant_hint_rotate_token(),
            ),
            Hint::new(self.keymap.hint_chord(REVOKE), msg::assistant_hint_revoke()),
            Hint::new(self.keymap.hint_chord(SERVER), msg::assistant_hint_server()),
        ]
    }
}

/// The file an Override comes from, `None` for the user's own Assistant.
fn overriding_file(assistant: &Assistant) -> Option<&Path> {
    match &assistant.source {
        AssistantSource::User => None,
        AssistantSource::Override(file) => Some(file),
    }
}

/// Why no Assistant shows, for files that won't read at all.
fn load_error_text(error: &Error) -> String {
    match error {
        Error::NoFile => msg::assistant_no_file(),
        Error::Refused(refused) => refused_file_text(refused),
        error @ (Error::NameRequired
        | Error::NotFound
        | Error::NameInUse
        | Error::Overridden { .. }
        | Error::WriteFailed
        | Error::PortOutOfRange
        | Error::SamePort(_)
        | Error::PortOverridden
        | Error::UnknownDomain
        | Error::NoWriteTool
        | Error::ApproveNeedsWrite
        | Error::PortTaken { .. }) => {
            debug_assert!(false, "a read never refuses so: {error:?}");
            tracing::error!(
                error = ?error,
                "Reading the Assistants was refused with an error it never returns"
            );
            msg::assistant_refusal_write_failed()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::assistants_pane::{Fact, LogAccessControl, PaneGroup};
    use super::super::test_support::{Fakes, fakes};
    use super::*;
    use crate::fake::RecordingRouter;
    use crate::interactor::test_support::{kept, overriding, overriding_file};
    use crate::protocols::{AssistantServer as _, AssistantsFile as _};
    use crate::{Refusal, RefusedFile, TokenHash};

    #[test]
    fn sets_log_access_is_true_only_for_the_log_access_events() {
        assert!(AssistantsPageEvent::ToggleLogAccess.sets_log_access());
        assert!(AssistantsPageEvent::ToggleLogAccessNamed(String::new()).sets_log_access());
        assert!(AssistantsPageEvent::ToggleLogAccessRow(String::new()).sets_log_access());
        assert!(!AssistantsPageEvent::ToggleServer.sets_log_access());
    }

    struct Page {
        presenter: AssistantsPagePresenter,
        router: RecordingRouter,
        fakes: Fakes,
    }

    impl Page {
        fn new(assistants: Vec<Assistant>, enabled: bool) -> Self {
            let fakes = fakes(assistants);
            Self::over(fakes, enabled)
        }

        fn over(fakes: Fakes, enabled: bool) -> Self {
            Self {
                presenter: AssistantsPagePresenter::new(
                    fakes.ports.clone(),
                    enabled,
                    LedgerState::Open,
                    &KeyBindingConfig::default(),
                ),
                router: RecordingRouter::default(),
                fakes,
            }
        }

        fn send(&mut self, event: AssistantsPageEvent) {
            self.presenter.handle(event, &mut self.router);
        }

        fn view(&self) -> AssistantsPageViewModel {
            self.presenter.view_model()
        }

        fn names(&self) -> Vec<String> {
            self.view().rows.into_iter().map(|row| row.name).collect()
        }
    }

    fn loose_file() -> RefusedFile {
        RefusedFile {
            path: PathBuf::from("/home/me/.config/personal-ledger/personal-ledger.conf"),
            refusal: Refusal::NotRestricted {
                file: true,
                folder: true,
            },
        }
    }

    /// A page whose files hold `assistants` but whose user's file fails the ownership check.
    fn refused(assistants: Vec<Assistant>, enabled: bool) -> Page {
        let fakes = fakes(assistants);
        fakes.file.refuse_files(vec![loose_file()]);
        Page::over(fakes, enabled)
    }

    const LOOSE: &str = "/home/me/.config/personal-ledger/personal-ledger.conf is open to other \
                         users, so its Assistants aren't read. Run chmod 600 \
                         /home/me/.config/personal-ledger/personal-ledger.conf and chmod 700 \
                         /home/me/.config/personal-ledger.";

    #[test]
    fn a_right_click_selects_the_row_and_opens_its_menu_whose_entry_runs_on_it() {
        let mut page = Page::new(vec![kept("aider"), kept("Claude Code")], false);

        page.send(AssistantsPageEvent::OpenMenu("Claude Code".into()));

        let view = page.view();
        let menu = view.menu.expect("the menu is open");
        assert_eq!(menu.row, "claude code");
        let labels: Vec<_> = menu
            .entries
            .iter()
            .map(|entry| (entry.label.as_str(), entry.action.slug(), entry.destructive))
            .collect();
        assert_eq!(
            labels,
            [
                ("Rotate token\u{2026}", "rotate-token", false),
                ("Revoke assistant\u{2026}", "revoke-assistant", true)
            ]
        );
        assert_eq!(view.selected.as_deref(), Some("claude code"));

        page.send(AssistantsPageEvent::Menu(MenuAction::RotateToken));
        assert_eq!(
            page.router.opened,
            [AssistantsDialog::RotateToken("Claude Code".into())]
        );
        assert_eq!(page.view().menu, None);
    }

    #[test]
    fn the_menus_revoke_opens_the_revoke_dialog_and_any_other_event_closes_the_menu() {
        let mut page = Page::new(vec![kept("aider"), kept("Claude Code")], false);

        page.send(AssistantsPageEvent::OpenMenu("Claude Code".into()));
        page.send(AssistantsPageEvent::Menu(MenuAction::RevokeAssistant));
        assert_eq!(
            page.router.opened,
            [AssistantsDialog::RevokeAssistant("Claude Code".into())]
        );

        page.send(AssistantsPageEvent::OpenMenu("Claude Code".into()));
        page.send(AssistantsPageEvent::Move(Step::Next));
        assert_eq!(page.view().menu, None);
        page.send(AssistantsPageEvent::Menu(MenuAction::RotateToken));
        assert_eq!(
            page.router.opened.len(),
            1,
            "with no menu open an entry does nothing"
        );
    }

    #[test]
    fn the_table_runs_a_to_z_ignoring_case_with_name_and_added_only() {
        let mut page = Page::new(vec![kept("zed"), kept("Claude Code"), kept("aider")], false);
        page.presenter.display(&PageDisplay {
            date_style: Some(DateStyle::Iso),
            ..PageDisplay::default()
        });

        assert_eq!(page.names(), ["aider", "Claude Code", "zed"]);
        let view = page.view();
        assert_eq!(view.selected.as_deref(), Some("aider"));
        assert_eq!(view.count, "3 assistants");
        assert_eq!(view.empty, None);
        assert_eq!(
            (view.column_name.as_str(), view.column_added.as_str()),
            ("Name", "Added")
        );
        assert_eq!(view.rows[0].added, "2026-11-01");
        assert_eq!(view.rows[0].overridden, None);
        assert_eq!(
            view.actions,
            [MenuAction::RotateToken, MenuAction::RevokeAssistant]
        );
    }

    #[test]
    fn the_line_under_the_heading_points_to_permissions() {
        let page = Page::new(Vec::new(), false);

        let link = page.view().permissions_link;

        assert_eq!(link.lead, "What each Assistant may do is set per Ledger:");
        assert_eq!(link.link, "This Ledger › Permissions →");
        assert_eq!(link.command, "(or :settings permissions)");
    }

    #[test]
    fn an_override_is_tagged_with_its_file_and_its_actions_refused_with_an_info_toast() {
        let mut page = Page::new(vec![kept("Claude Code"), overriding("Team bot")], false);

        let row = page.view().rows.remove(1);
        assert_eq!(
            row.overridden.as_deref(),
            Some("set by /etc/personal-ledger/personal-ledger.conf")
        );
        assert_eq!(
            row.actions_refused.as_deref(),
            Some("Rotate token and Revoke refused: set by an Override")
        );

        page.send(AssistantsPageEvent::Move(Step::Next));
        page.send(AssistantsPageEvent::Rotate);
        page.send(AssistantsPageEvent::RevokeRow("team bot".into()));
        page.send(AssistantsPageEvent::RotateNamed("TEAM BOT".into()));

        assert!(
            page.router.opened.is_empty(),
            "no Dialog opens on an Override"
        );
        let refusal = format!(
            "Team bot is set by {}, so it can't be changed here. Change it in that file.",
            overriding_file().display()
        );
        assert_eq!(
            page.router.notices,
            [
                Notice::Toast(ToastKind::Info, refusal.clone()),
                Notice::Toast(ToastKind::Info, refusal.clone()),
                Notice::Toast(ToastKind::Info, refusal),
            ]
        );
    }

    #[test]
    fn with_no_assistants_the_table_says_how_to_add_one() {
        let page = Page::new(Vec::new(), false);

        let view = page.view();

        assert_eq!(
            view.empty.as_deref(),
            Some("No Assistants yet. Press n (or +) to add one.")
        );
        assert_eq!(view.selected, None);
    }

    #[test]
    fn switched_off_the_server_is_off() {
        let page = Page::new(Vec::new(), false);

        let server = page.view().server;

        assert_eq!(server.state, ServerState::Off);
        assert_eq!(server.status, "Off");
        assert!(!server.switch_on);
        assert_eq!(server.reason, None);
    }

    #[test]
    fn the_server_block_says_this_device_only_and_shows_the_port_and_full_address() {
        let page = Page::new(Vec::new(), false);

        let server = page.view().server;

        assert_eq!(
            (server.reachable_label.as_str(), server.reachable.as_str()),
            ("Reachable from", "This device only")
        );
        assert_eq!(
            server.reachable_note,
            "Assistants on this computer can connect; nothing on your network can."
        );
        assert_eq!(
            (server.port_label.as_str(), server.port.as_str()),
            ("Port", "7421")
        );
        assert_eq!(
            (server.address_label.as_str(), server.address.as_str()),
            ("Address", "http://127.0.0.1:7421/mcp")
        );
    }

    #[test]
    fn change_port_opens_its_dialog_and_a_saved_port_lands_and_shows() {
        let mut page = Page::new(Vec::new(), false);

        page.send(AssistantsPageEvent::ChangePort);
        assert_eq!(page.router.opened, [AssistantsDialog::ChangePort]);
        assert_eq!(page.view().open_dialog, Some(AssistantsDialog::ChangePort));

        // The Dialog sets the shared port as it saves.
        page.fakes.ports.port.set(7430);
        page.send(AssistantsPageEvent::DialogClosed(Some(
            AssistantsOutcome::PortChanged {
                port: 7430,
                moved: false,
            },
        )));

        let server = page.view().server;
        assert_eq!(server.port, "7430");
        assert_eq!(server.address, "http://127.0.0.1:7430/mcp");
        assert_eq!(
            page.router.notices,
            [Notice::Toast(
                ToastKind::Success,
                "Saved port 7430. Update each Assistant's address to http://127.0.0.1:7430/mcp."
                    .into()
            )]
        );
    }

    #[test]
    fn a_server_moved_to_a_new_port_lands_in_activity_while_docked() {
        let mut page = docked(Vec::new(), true);
        page.send(AssistantsPageEvent::BringUp);

        page.send(AssistantsPageEvent::DialogClosed(Some(
            AssistantsOutcome::PortChanged {
                port: 7430,
                moved: true,
            },
        )));

        assert!(page.router.notices.is_empty(), "no Toast while docked");
        assert_eq!(
            activity(&page),
            [
                "Moved the server to port 7430. Update each Assistant's address to \
              http://127.0.0.1:7430/mcp."
            ]
        );
    }

    #[test]
    fn switching_on_writes_the_setting_starts_and_hands_over_the_assistants() {
        let mut page = Page::new(vec![kept("a")], false);

        page.send(AssistantsPageEvent::ToggleServer);

        assert_eq!(page.fakes.switch.written(), [true]);
        let server = page.view().server;
        assert_eq!(server.state, ServerState::On);
        assert_eq!(server.status, "On");
        assert!(server.switch_on);
        let handed = page.fakes.server.handed();
        assert_eq!(handed.len(), 1);
        assert_eq!(handed[0][0].name, "a");
        assert_eq!(handed[0][0].token_hash, TokenHash::of("a"));
        assert_eq!(
            page.router.notices,
            [Notice::Toast(
                ToastKind::Success,
                "Assistant server on at 127.0.0.1:7421".into()
            )]
        );
    }

    #[test]
    fn an_overridden_switch_writes_nothing_and_names_the_source() {
        let mut page = Page::new(Vec::new(), false);
        assert_eq!(page.view().server.server_overridden, None);
        page.fakes
            .switch
            .override_enabled("PERSONAL_LEDGER_AI_ASSISTANTS__ENABLED");

        page.send(AssistantsPageEvent::ToggleServer);

        assert_eq!(page.fakes.switch.written(), Vec::<bool>::new());
        let server = page.view().server;
        assert_eq!(server.state, ServerState::Off);
        assert!(!server.switch_on);
        assert!(
            server
                .server_overridden
                .is_some_and(|note| note.contains("PERSONAL_LEDGER_AI_ASSISTANTS__ENABLED"))
        );
        let [Notice::Toast(ToastKind::Info, text)] = page.router.notices.as_slice() else {
            panic!("one Info Toast: {:?}", page.router.notices);
        };
        assert!(
            text.contains("PERSONAL_LEDGER_AI_ASSISTANTS__ENABLED"),
            "{text}"
        );
    }

    #[test]
    fn switching_off_writes_the_setting_and_stops() {
        let mut page = Page::new(Vec::new(), true);
        page.send(AssistantsPageEvent::BringUp);

        page.send(AssistantsPageEvent::ToggleServer);

        assert_eq!(page.fakes.switch.written(), [false]);
        assert_eq!(page.fakes.server.status(), ServerStatus::Off);
        assert_eq!(page.view().server.state, ServerState::Off);
    }

    #[test]
    fn a_port_in_use_is_not_running_with_its_reason_in_the_row_only() {
        let mut page = Page::new(Vec::new(), false);
        page.fakes.server.answer(Some(Reason::AddrInUse));

        page.send(AssistantsPageEvent::ToggleServer);

        let server = page.view().server;
        assert_eq!(server.state, ServerState::NotRunning);
        assert_eq!(server.status, "Not running");
        assert!(server.switch_on);
        assert_eq!(
            server.reason.as_deref(),
            Some(
                "Port 7421 is in use, probably by another Personal Ledger Client. Switch off and \
                 on to retry."
            )
        );
        assert!(page.router.notices.is_empty(), "shown only in the row");
    }

    #[test]
    fn a_bind_failure_is_not_running_with_its_reason() {
        let mut page = Page::new(Vec::new(), false);
        page.fakes.server.answer(Some(Reason::BindFailed));

        page.send(AssistantsPageEvent::ToggleServer);

        assert_eq!(
            page.view().server.reason.as_deref(),
            Some("Couldn't listen on 127.0.0.1:7421. Switch off and on to retry.")
        );
    }

    #[test]
    fn a_refused_file_starts_nothing_names_the_file_and_fix_and_makes_add_unavailable() {
        let mut page = refused(vec![kept("a")], false);

        page.send(AssistantsPageEvent::ToggleServer);

        let view = page.view();
        assert_eq!(view.server.state, ServerState::NotRunning);
        assert_eq!(view.server.reason.as_deref(), Some(LOOSE));
        assert_eq!(view.load_error, None, "said once, under the Server row");
        assert_eq!(
            page.fakes.server.status(),
            ServerStatus::Off,
            "never started"
        );
        assert!(page.fakes.server.handed().is_empty());
        assert!(!view.add_available);
        assert_eq!(view.empty, None);
        assert!(!page.presenter.takes(&AssistantsPageEvent::New));
        page.send(AssistantsPageEvent::New);
        assert!(page.router.opened.is_empty());
    }

    #[test]
    fn switched_off_a_refused_file_shows_over_the_table() {
        let page = refused(Vec::new(), false);

        let view = page.view();

        assert_eq!(view.server.reason, None);
        assert_eq!(view.load_error.as_deref(), Some(LOOSE));
        assert!(!view.add_available);
    }

    #[test]
    fn at_a_clients_start_a_refused_file_raises_an_error_toast_whether_or_not_the_server_is_on() {
        for enabled in [false, true] {
            let mut page = refused(Vec::new(), enabled);

            page.send(AssistantsPageEvent::BringUp);

            assert_eq!(
                page.router.notices,
                [Notice::Toast(ToastKind::Error, LOOSE.into())],
                "enabled {enabled}"
            );
            assert_eq!(page.fakes.server.status(), ServerStatus::Off);
        }
    }

    #[test]
    fn at_a_clients_start_a_failure_also_raises_an_error_toast() {
        let mut page = Page::new(Vec::new(), true);
        page.fakes.server.answer(Some(Reason::AddrInUse));

        page.send(AssistantsPageEvent::BringUp);

        assert!(matches!(
            page.router.notices.as_slice(),
            [Notice::Toast(ToastKind::Error, text)] if text.contains("Port 7421 is in use")
        ));
        assert_eq!(
            page.fakes.server.handed().len(),
            1,
            "handed over at every start"
        );
    }

    #[test]
    fn bring_up_starts_nothing_while_switched_off() {
        let mut page = Page::new(Vec::new(), false);

        page.send(AssistantsPageEvent::BringUp);

        assert_eq!(page.fakes.server.status(), ServerStatus::Off);
        assert!(page.fakes.server.handed().is_empty());
        assert!(page.router.notices.is_empty());
    }

    #[test]
    fn a_switch_that_wont_save_changes_nothing() {
        let mut page = Page::new(Vec::new(), false);
        page.fakes.switch.fail();

        page.send(AssistantsPageEvent::ToggleServer);

        assert_eq!(page.view().server.state, ServerState::Off);
        assert_eq!(page.fakes.server.status(), ServerStatus::Off);
        assert!(matches!(
            page.router.notices.as_slice(),
            [Notice::Toast(ToastKind::Error, _)]
        ));
    }

    #[test]
    fn with_the_server_on_and_no_ledger_open_a_note_says_so() {
        let mut page = Page::new(Vec::new(), true);
        page.send(AssistantsPageEvent::BringUp);
        assert_eq!(page.view().server.no_ledger, None);

        page.send(AssistantsPageEvent::Ledger {
            state: LedgerState::Closed,
            path: None,
        });

        assert_eq!(
            page.view().server.no_ledger.as_deref(),
            Some("No Ledger open: Assistants get an error until you open one.")
        );
    }

    #[test]
    fn the_server_is_pointed_at_each_ledger_opened_and_at_none_on_close() {
        let mut page = Page::new(Vec::new(), true);
        let household = PathBuf::from("/ledgers/household.pldb");

        page.send(AssistantsPageEvent::Ledger {
            state: LedgerState::Open,
            path: Some(household.clone()),
        });
        page.send(AssistantsPageEvent::Ledger {
            state: LedgerState::Closed,
            path: None,
        });

        assert_eq!(page.fakes.server.ledgers(), [Some(household), None]);
    }

    #[test]
    fn a_ledger_open_with_no_file_points_the_server_at_none_and_reads_as_open() {
        let mut page = Page::new(Vec::new(), true);
        page.send(AssistantsPageEvent::BringUp);

        page.send(AssistantsPageEvent::Ledger {
            state: LedgerState::Open,
            path: None,
        });

        assert_eq!(page.fakes.server.ledgers(), [None]);
        assert_eq!(page.view().server.no_ledger, None);
    }

    #[test]
    fn add_names_the_open_ledger_for_its_token_step() {
        let mut page = Page::new(Vec::new(), false);
        page.send(AssistantsPageEvent::New);
        page.send(AssistantsPageEvent::Ledger {
            state: LedgerState::Open,
            path: Some(PathBuf::from("/ledgers/teda.pldb")),
        });
        page.send(AssistantsPageEvent::New);
        page.send(AssistantsPageEvent::Ledger {
            state: LedgerState::Closed,
            path: None,
        });
        page.send(AssistantsPageEvent::New);

        assert_eq!(
            page.router.opened,
            [
                AssistantsDialog::AddAssistant {
                    ledger: Some("this Ledger".into())
                },
                AssistantsDialog::AddAssistant {
                    ledger: Some("teda.pldb".into())
                },
                AssistantsDialog::AddAssistant { ledger: None },
            ]
        );
    }

    #[test]
    fn revoke_and_rotate_ask_for_their_dialogs_on_the_assistant_by_name() {
        let mut page = Page::new(vec![kept("a"), kept("b")], false);
        page.send(AssistantsPageEvent::Move(Step::Next));

        page.send(AssistantsPageEvent::Revoke);
        page.send(AssistantsPageEvent::RevokeRow("B".into()));
        page.send(AssistantsPageEvent::Rotate);
        page.send(AssistantsPageEvent::RotateNamed("A".into()));
        page.send(AssistantsPageEvent::RotateRow("b".into()));

        assert_eq!(
            page.router.opened,
            [
                AssistantsDialog::RevokeAssistant("b".into()),
                AssistantsDialog::RevokeAssistant("b".into()),
                AssistantsDialog::RotateToken("b".into()),
                AssistantsDialog::RotateToken("a".into()),
                AssistantsDialog::RotateToken("b".into()),
            ]
        );
        assert_eq!(
            page.view().open_dialog,
            Some(AssistantsDialog::RotateToken("b".into()))
        );
        assert_eq!(page.view().selected.as_deref(), Some("b"));
    }

    #[test]
    fn a_name_matching_no_assistant_says_so_on_the_status_line() {
        let mut page = Page::new(vec![kept("a")], false);

        page.send(AssistantsPageEvent::RevokeNamed("nobody".into()));

        assert!(page.router.opened.is_empty());
        assert_eq!(
            page.router.notices,
            [Notice::Status("No Assistant is named nobody".into())]
        );
    }

    #[test]
    fn revoke_and_rotate_with_no_assistants_are_refused() {
        let page = Page::new(Vec::new(), false);

        assert!(!page.presenter.takes(&AssistantsPageEvent::Revoke));
        assert!(!page.presenter.takes(&AssistantsPageEvent::Rotate));
        assert!(page.presenter.takes(&AssistantsPageEvent::New));
    }

    #[test]
    fn a_closed_dialog_rereads_the_files_and_selects_what_it_added() {
        let mut page = Page::new(vec![kept("a")], false);
        page.send(AssistantsPageEvent::New);
        page.fakes
            .file
            .add("b", &TokenHash::of("b"), kept("b").created)
            .expect("the in-memory file adds");

        page.send(AssistantsPageEvent::DialogClosed(Some(
            AssistantsOutcome::Assistant {
                change: AssistantChange::Added,
                name: "b".into(),
            },
        )));

        assert_eq!(page.names(), ["a", "b"]);
        assert_eq!(page.view().selected.as_deref(), Some("b"));
        assert_eq!(page.view().open_dialog, None);
    }

    #[test]
    fn the_legend_reads_the_decided_keys() {
        let page = Page::new(Vec::new(), false);
        let hints: Vec<(String, String)> = page
            .view()
            .hints
            .into_iter()
            .map(|hint| (hint.chord, hint.action))
            .collect();
        let row = |chord: &str, action: &str| (chord.to_string(), action.to_string());
        assert_eq!(
            hints,
            [
                row("j/k", "assistant"),
                row("n", "add"),
                row("r", "rotate token"),
                row("x", "revoke"),
                row("s", "server"),
            ]
        );
    }

    fn docked(assistants: Vec<Assistant>, enabled: bool) -> Page {
        let mut page = Page::new(assistants, enabled);
        page.send(AssistantsPageEvent::SetDocked(true));
        page
    }

    fn pane(page: &Page) -> Vec<PaneGroup> {
        page.view().pane.expect("the page is docked").groups
    }

    fn slugs(groups: &[PaneGroup]) -> Vec<&'static str> {
        groups.iter().map(PaneGroup::slug).collect()
    }

    fn facts(facts: &[Fact]) -> Vec<(&str, &str)> {
        facts
            .iter()
            .map(|fact| (fact.label.as_str(), fact.value.as_str()))
            .collect()
    }

    fn activity(page: &Page) -> Vec<String> {
        pane(page)
            .into_iter()
            .find_map(|group| match group {
                PaneGroup::Activity(activity) => Some(activity),
                _ => None,
            })
            .expect("an ACTIVITY group")
            .lines
            .into_iter()
            .map(|line| line.text)
            .collect()
    }

    #[test]
    fn the_pane_is_built_only_while_docked_and_set_docked_is_taken_only_as_a_change() {
        let mut page = Page::new(vec![kept("a")], false);
        assert_eq!(page.view().pane, None);
        assert!(!page.presenter.takes(&AssistantsPageEvent::SetDocked(false)));

        page.send(AssistantsPageEvent::SetDocked(true));
        assert!(page.view().pane.is_some());
        assert!(!page.presenter.takes(&AssistantsPageEvent::SetDocked(true)));

        page.send(AssistantsPageEvent::SetDocked(false));
        assert_eq!(page.view().pane, None);
    }

    #[test]
    fn the_pane_shows_the_selected_assistant_where_it_comes_from_and_points_to_permissions() {
        let mut page = docked(vec![kept("Claude Code"), kept("Desk")], true);
        page.presenter.display(&PageDisplay {
            date_style: Some(DateStyle::Iso),
            ..PageDisplay::default()
        });
        page.send(AssistantsPageEvent::Ledger {
            state: LedgerState::Open,
            path: Some(PathBuf::from("/ledgers/teda.pldb")),
        });
        page.send(AssistantsPageEvent::BringUp);

        let groups = pane(&page);
        assert_eq!(slugs(&groups), ["assistant", "activity"]);
        let PaneGroup::Assistant(assistant) = &groups[0] else {
            panic!("ASSISTANT first: {groups:?}");
        };
        assert_eq!(assistant.heading, "Assistant");
        assert_eq!(assistant.title, "Claude Code");
        assert_eq!(assistant.meta, "your configuration file · added 2026-11-01");
        assert_eq!(
            facts(&assistant.facts),
            [
                ("Added", "2026-11-01"),
                ("From", "your configuration file"),
                ("Address", "http://127.0.0.1:7421/mcp"),
            ]
        );
        assert_eq!(
            assistant.permissions,
            "What Claude Code may do is set per Ledger. On teda.pldb: This Ledger › Permissions \
             (:settings permissions)."
        );
        let buttons: Vec<_> = assistant
            .buttons
            .iter()
            .map(|button| (button.slug, button.label.as_str(), button.event.clone()))
            .collect();
        assert_eq!(
            buttons,
            [
                (
                    "rotate-token",
                    "Rotate token",
                    AssistantsPageEvent::RotateRow("Claude Code".into())
                ),
                (
                    "revoke-assistant",
                    "Revoke",
                    AssistantsPageEvent::RevokeRow("Claude Code".into())
                ),
            ]
        );
        let PaneGroup::Activity(activity) = &groups[1] else {
            panic!("ACTIVITY last: {groups:?}");
        };
        assert_eq!(
            activity.note,
            "This session's AI assistants outcomes, newest first. Errors still toast."
        );

        page.send(AssistantsPageEvent::Move(Step::Next));
        let PaneGroup::Assistant(assistant) = &pane(&page)[0] else {
            panic!("ASSISTANT first");
        };
        assert_eq!(assistant.title, "Desk");
        assert_eq!(
            assistant.buttons[1].event,
            AssistantsPageEvent::RevokeRow("Desk".into())
        );
    }

    #[test]
    fn the_pane_names_an_overrides_file_and_offers_no_buttons() {
        let page = docked(vec![overriding("Team bot")], false);

        let PaneGroup::Assistant(assistant) = &pane(&page)[0] else {
            panic!("ASSISTANT first");
        };
        assert_eq!(
            assistant.facts[1].value,
            "/etc/personal-ledger/personal-ledger.conf"
        );
        assert!(assistant.buttons.is_empty());
    }

    #[test]
    fn the_panes_address_is_the_servers_status_while_it_isnt_on() {
        let page = docked(vec![kept("a")], false);

        let PaneGroup::Assistant(assistant) = &pane(&page)[0] else {
            panic!("ASSISTANT first");
        };
        assert_eq!(assistant.facts[2].value, "Off");
    }

    #[test]
    fn with_no_assistants_the_pane_shows_the_server_and_add() {
        let mut page = docked(Vec::new(), true);
        page.send(AssistantsPageEvent::BringUp);

        let groups = pane(&page);
        assert_eq!(slugs(&groups), ["server", "activity"]);
        let PaneGroup::Server(server) = &groups[0] else {
            panic!("SERVER first: {groups:?}");
        };
        assert_eq!(server.heading, "Server");
        assert_eq!(
            facts(&server.facts),
            [
                ("State", "On"),
                ("Port", "7421"),
                ("Address", "http://127.0.0.1:7421/mcp")
            ]
        );
        assert_eq!(server.buttons.len(), 1);
        assert_eq!(
            (server.buttons[0].slug, server.buttons[0].label.as_str()),
            ("add-assistant", "Add")
        );

        page.send(server.buttons[0].event.clone());
        assert_eq!(
            page.router.opened,
            [AssistantsDialog::AddAssistant {
                ledger: Some("this Ledger".into())
            }]
        );
    }

    #[test]
    fn with_a_refused_file_the_server_group_offers_no_add() {
        let mut page = refused(Vec::new(), false);
        page.send(AssistantsPageEvent::SetDocked(true));
        page.send(AssistantsPageEvent::ToggleServer);

        let PaneGroup::Server(server) = &pane(&page)[0] else {
            panic!("SERVER first");
        };
        assert_eq!(server.facts[0].value, "Not running");
        assert!(server.buttons.is_empty());
    }

    fn log_access(page: &Page) -> Vec<(String, bool)> {
        page.fakes
            .file
            .read()
            .expect("the in-memory file reads")
            .assistants
            .into_iter()
            .map(|kept| (kept.name, kept.log_access))
            .collect()
    }

    #[test]
    fn l_turns_the_selected_assistants_log_access_on_then_off_with_a_toast() {
        let mut page = Page::new(vec![kept("aider"), kept("Claude Code")], false);
        page.send(AssistantsPageEvent::Move(Step::Next));

        page.send(AssistantsPageEvent::ToggleLogAccess);
        assert_eq!(
            log_access(&page),
            [("aider".into(), false), ("Claude Code".into(), true)]
        );
        page.send(AssistantsPageEvent::ToggleLogAccess);

        assert_eq!(
            log_access(&page),
            [("aider".into(), false), ("Claude Code".into(), false)]
        );
        assert_eq!(
            page.router.notices,
            [
                Notice::Toast(
                    ToastKind::Success,
                    "Claude Code can now read this device's log".into()
                ),
                Notice::Toast(
                    ToastKind::Success,
                    "Claude Code can no longer read this device's log".into()
                ),
            ]
        );
    }

    #[test]
    fn the_command_names_its_assistant_and_a_name_none_has_is_a_status_note() {
        let mut page = Page::new(vec![kept("aider"), kept("Claude Code")], false);

        page.send(AssistantsPageEvent::ToggleLogAccessNamed(
            " claude CODE ".into(),
        ));
        page.send(AssistantsPageEvent::ToggleLogAccessNamed("Nobody".into()));

        assert_eq!(
            log_access(&page),
            [("aider".into(), false), ("Claude Code".into(), true)]
        );
        assert_eq!(page.view().selected.as_deref(), Some("claude code"));
        assert_eq!(
            page.router.notices.last(),
            Some(&Notice::Status("No Assistant is named Nobody".into()))
        );
    }

    #[test]
    fn with_no_assistant_l_is_refused_to_settings() {
        let page = Page::new(Vec::new(), false);
        assert!(!page.presenter.takes(&AssistantsPageEvent::ToggleLogAccess));
    }

    #[test]
    fn an_overrides_log_access_is_refused_with_an_info_toast_naming_its_file() {
        let mut page = Page::new(vec![overriding("Team bot")], false);

        page.send(AssistantsPageEvent::ToggleLogAccess);

        assert_eq!(page.fakes.file.writes(), 0);
        assert!(matches!(
            &page.router.notices[..],
            [Notice::Toast(ToastKind::Info, text)] if text.contains("/etc/personal-ledger/personal-ledger.conf")
        ));
    }

    #[test]
    fn a_write_that_fails_raises_an_error_toast() {
        let mut page = Page::new(vec![kept("Claude Code")], false);
        page.fakes.file.refuse(Some(Error::WriteFailed));

        page.send(AssistantsPageEvent::ToggleLogAccess);

        assert!(matches!(
            &page.router.notices[..],
            [Notice::Toast(ToastKind::Error, _)]
        ));
        assert_eq!(log_access(&page), [("Claude Code".into(), false)]);
    }

    #[test]
    fn the_panes_log_access_row_toggles_and_lands_in_activity_while_docked() {
        let mut page = docked(vec![kept("Claude Code"), overriding("Team bot")], false);
        let row = |page: &Page| match &pane(page)[0] {
            PaneGroup::Assistant(assistant) => assistant
                .log_access
                .clone()
                .expect("the fixture serves the log"),
            other => panic!("ASSISTANT first: {other:?}"),
        };

        let off = row(&page);
        assert_eq!(
            (off.label.as_str(), off.on, off.value.as_str()),
            ("Log access", false, "Off")
        );
        assert!(off.hint.contains("file paths"), "{}", off.hint);
        assert!(
            off.hint.contains("never hold amounts or names"),
            "{}",
            off.hint
        );
        let LogAccessControl::Toggle(toggle) = off.control else {
            panic!(
                "the user's own Assistant has a toggle, not {:?}",
                off.control
            );
        };
        assert_eq!(
            toggle,
            AssistantsPageEvent::ToggleLogAccessRow("Claude Code".into())
        );

        page.send(toggle);
        let on = row(&page);
        assert_eq!((on.on, on.value.as_str()), (true, "On"));
        assert_eq!(
            activity(&page),
            ["Claude Code can now read this device's log"]
        );
        assert!(page.router.notices.is_empty(), "docked, no Toast");

        page.send(AssistantsPageEvent::Move(Step::Next));
        let overridden = row(&page);
        assert_eq!(
            overridden.control,
            LogAccessControl::Overridden("Set by an Override: change it in that file.".into())
        );
    }

    #[test]
    fn with_no_log_device_domain_the_row_is_absent_and_the_events_write_nothing() {
        let mut fakes = fakes(vec![kept("Claude Code")]);
        fakes.ports.device = crate::DeviceOffering::default();
        let mut page = Page::over(fakes, false);
        page.send(AssistantsPageEvent::SetDocked(true));
        let PaneGroup::Assistant(group) = &pane(&page)[0] else {
            panic!("ASSISTANT first");
        };
        assert_eq!(group.log_access, None);

        for event in [
            AssistantsPageEvent::ToggleLogAccess,
            AssistantsPageEvent::ToggleLogAccessNamed("Claude Code".into()),
            AssistantsPageEvent::ToggleLogAccessRow("Claude Code".into()),
        ] {
            page.send(event);
        }

        assert_eq!(page.fakes.file.writes(), 0);
        assert!(page.router.notices.is_empty());
        assert!(activity(&page).is_empty());
        assert_eq!(log_access(&page), [("Claude Code".into(), false)]);
    }

    #[test]
    fn a_closed_dialogs_outcome_toasts_undocked() {
        let mut page = Page::new(vec![kept("Claude Code"), kept("Desk")], false);
        let closed = |change, name: &str| {
            AssistantsPageEvent::DialogClosed(Some(AssistantsOutcome::Assistant {
                change,
                name: name.into(),
            }))
        };

        page.send(closed(AssistantChange::Rotated, "Claude Code"));
        page.fakes
            .file
            .remove("Desk")
            .expect("the in-memory file removes");
        page.send(closed(AssistantChange::Revoked, "Desk"));
        page.send(AssistantsPageEvent::DialogClosed(None));

        assert_eq!(
            page.router.notices,
            [
                Notice::Toast(ToastKind::Info, "Rotated the token for Claude Code".into()),
                Notice::Toast(ToastKind::Success, "Revoked Desk".into()),
            ]
        );
        assert_eq!(page.names(), ["Claude Code"]);
    }

    #[test]
    fn docked_an_outcome_lands_in_activity_newest_first_and_raises_no_toast() {
        let mut page = docked(vec![kept("Claude Code")], false);
        page.fakes
            .file
            .add("Desk", &TokenHash::of("Desk"), kept("Desk").created)
            .expect("the in-memory file adds");

        page.send(AssistantsPageEvent::DialogClosed(Some(
            AssistantsOutcome::Assistant {
                change: AssistantChange::Added,
                name: "Desk".into(),
            },
        )));
        page.send(AssistantsPageEvent::ToggleServer);
        page.send(AssistantsPageEvent::ToggleServer);

        assert!(page.router.notices.is_empty(), "{:?}", page.router.notices);
        assert_eq!(
            activity(&page),
            [
                "Assistant server off",
                "Assistant server on at 127.0.0.1:7421",
                "Added Desk",
            ]
        );
        let lines = page.view().pane.expect("docked").groups;
        let Some(PaneGroup::Activity(group)) = lines.last() else {
            panic!("ACTIVITY last");
        };
        assert!(
            group.lines.iter().all(|line| !line.time.is_empty()),
            "each line has its time"
        );
    }

    #[test]
    fn docked_an_error_still_toasts() {
        let mut page = docked(Vec::new(), false);
        page.fakes.switch.fail();

        page.send(AssistantsPageEvent::ToggleServer);

        assert!(matches!(
            page.router.notices.as_slice(),
            [Notice::Toast(ToastKind::Error, _)]
        ));
        assert!(activity(&page).is_empty());
    }

    #[test]
    fn undocking_toasts_again_and_redocking_keeps_the_sessions_activity() {
        let mut page = docked(Vec::new(), false);
        page.send(AssistantsPageEvent::ToggleServer);
        page.send(AssistantsPageEvent::SetDocked(false));

        page.send(AssistantsPageEvent::ToggleServer);
        assert_eq!(
            page.router.notices,
            [Notice::Toast(
                ToastKind::Info,
                "Assistant server off".into()
            )]
        );

        page.send(AssistantsPageEvent::SetDocked(true));
        assert_eq!(activity(&page), ["Assistant server on at 127.0.0.1:7421"]);
    }

    #[test]
    fn the_page_shows_no_token() {
        let page = Page::new(vec![kept("a")], false);

        let drawn = format!("{:?}", page.view());

        assert!(!drawn.contains("plk_"), "{drawn}");
    }
}
