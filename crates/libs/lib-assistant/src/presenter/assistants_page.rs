//! Settings › AI assistants (16v, #1741): one Server block, the switch and its three states (Off,
//! On, Not running with its reason), Reachable from (this device only, ADR-0034), the Port and the
//! full Address, over the ASSISTANTS table, A–Z ignoring case, NAME · ACCESS · ADDED · LAST USED.
//!
//! `:assistants port` and a click on the Port row open Change port (#1816, ADR-0068); there is no
//! letter key. The port it sets is the ports' shared one, so the page reads it on every draw.
//!
//! The switch writes `[AI-Assistants] enabled` (ADR-0068) and starts or stops the server at once.
//! A start reads `assistants.conf` first: a folder or file open to other users isn't served, so the
//! server isn't started and the row names the `chmod` that fixes it, with Add Unavailable
//! (ADR-0067, ADR-0071). Otherwise every start hands the server the Assistants kept. A failure
//! after switching on shows only in the row; one at a Client's start ([`AssistantsPageEvent::BringUp`])
//! also raises an Error Toast.
//!
//! The Assistants are read when the page is built, again after each Dialog closes and after a use
//! dates one's Last used ([`AssistantsPageEvent::Used`]), not on every draw, since the file is on
//! disk. The selection is an Assistant id, resolved on every read,
//! so a revoked Assistant leaves the first row selected.
//!
//! At X-Large the page docks a detail pane on the selected Assistant (DESKTOP-148,
//! [`AssistantsPageEvent::SetDocked`]). While it is docked a Success or Info outcome (an Assistant
//! added, saved, revoked or its token rotated, the server on or off) lands in its ACTIVITY instead
//! of raising a Toast, as Units' do; an Error still toasts (ADR-0027). The Dialogs raise no
//! Success Toast themselves: the page lands what each did as it closes.

use std::path::PathBuf;

use lib_core::DateStyle;
use lib_list_cursor::{Step, resolve, step_id};
use lib_locale::format::{format_date, format_time_minutes};
use lib_toast::{Notice, ToastKind};
use lib_viper::display::PageDisplay;
use lib_viper::keymap::{EDIT, KeyBindingConfig, Keymap, MOVE_DOWN, MOVE_UP, NEW};
use lib_viper::presenter::{PagePresenter, Presenter};
use lib_viper::view::{Hint, count};

use super::access_summary;
use super::assistants_pane::{ActivityLine, AssistantsPane, PaneInput, assistants_pane};
use super::token_step::mcp_address;
use crate::interactor::{RecordUses, StartServer, Started, SwitchServer, Switched};
use crate::keymap::{REVOKE, ROTATE, SERVER, assistants_page_keymap};
use crate::protocols::{
    AssistantChange, AssistantPorts, AssistantsDialog, AssistantsOutcome, AssistantsRouter,
};
use crate::server::{Reason, ServerStatus};
use crate::{Assistant, AssistantId, Error, Result, msg};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssistantsPageEvent {
    /// `j`/`k`, `g g`, `G`, `Ctrl-d`/`Ctrl-u` and their arrow, Home/End and Page keys.
    Move(Step),
    /// A click on a row.
    Select(AssistantId),
    /// `n` and the square **+**: opens Add assistant.
    New,
    /// `e`, `x` and `r`: Edit, Revoke or Rotate the token of the selected Assistant.
    Edit,
    Revoke,
    Rotate,
    /// `assistants edit <name>`, `assistants revoke <name>` and `assistants rotate <name>`: the
    /// Assistant named, ignoring case.
    EditNamed(String),
    RevokeNamed(String),
    RotateNamed(String),
    /// A double-click on a row, or its menu's Edit assistant… and Revoke assistant….
    EditRow(AssistantId),
    RevokeRow(AssistantId),
    /// A right-click on a row: selects it and opens its menu.
    OpenMenu(AssistantId),
    /// `Esc` or a click elsewhere while a menu is open.
    CloseMenu,
    /// An entry of the open menu, run on the menu's row.
    Menu(MenuAction),
    /// `s` and a click on the switch.
    ToggleServer,
    /// `:assistants port` and, on the Desktop, a click on the Port row: opens Change port.
    ChangePort,
    /// The Client started: brings the server up when the switch is on (ADR-0068). A failure
    /// raises an Error Toast as well as showing in the row.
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
    /// A request from this Assistant passed the server's bearer check, as the server sent it to
    /// the Client's main thread (#1787): it is dated last used today, at most once a day, and the
    /// table shows it at once (#1757).
    Used(AssistantId),
}

/// An action a row's menu offers. Rotate token stays on `r` and `:assistants rotate`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    EditAssistant,
    RevokeAssistant,
}

impl MenuAction {
    /// In menu order, the destructive one last.
    pub(super) const ALL: [Self; 2] = [Self::EditAssistant, Self::RevokeAssistant];

    /// A stable name (`edit-assistant`), for a Client's element ids and tests.
    pub fn slug(self) -> &'static str {
        match self {
            Self::EditAssistant => "edit-assistant",
            Self::RevokeAssistant => "revoke-assistant",
        }
    }

    /// The event this action raises for the Assistant `id`.
    pub(super) fn event(self, id: AssistantId) -> AssistantsPageEvent {
        match self {
            Self::EditAssistant => AssistantsPageEvent::EditRow(id),
            Self::RevokeAssistant => AssistantsPageEvent::RevokeRow(id),
        }
    }

    /// The pane's button label, a verb alone.
    pub(super) fn pane_label(self) -> String {
        match self {
            Self::EditAssistant => msg::assistant_pane_edit(),
            Self::RevokeAssistant => msg::assistant_pane_revoke(),
        }
    }

    fn entry(self) -> MenuEntry {
        match self {
            Self::EditAssistant => MenuEntry {
                action: self,
                label: msg::assistant_menu_edit(),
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
    pub row: AssistantId,
    pub entries: Vec<MenuEntry>,
}

/// The page as drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantsPageViewModel {
    pub server: ServerBlock,
    pub table_heading: String,
    /// `2 assistants`, for the heading's meta and the status line.
    pub count: String,
    /// Whether Add assistant can open: not while `assistants.conf` won't read.
    pub add_available: bool,
    pub column_name: String,
    pub column_access: String,
    pub column_added: String,
    pub column_last_used: String,
    /// A–Z, ignoring case.
    pub rows: Vec<AssistantRow>,
    /// What shows in place of the table while there are no Assistants.
    pub empty: Option<String>,
    /// Why no Assistant shows, while `assistants.conf` won't read.
    pub load_error: Option<String>,
    pub footnote: String,
    pub selected: Option<AssistantId>,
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
    pub id: AssistantId,
    pub name: String,
    /// `read · all`, `read · 4 of 7`, `read & write 1 · read 4 of 7` or `none`.
    pub access: String,
    pub added: String,
    /// `—` until a request passes with its token.
    pub last_used: String,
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
    /// The Assistants as last read.
    loaded: Result<Vec<Assistant>>,
    selected: Option<AssistantId>,
    open_dialog: Option<AssistantsDialog>,
    /// The row whose menu is open.
    menu: Option<AssistantId>,
    date_style: Option<DateStyle>,
    docked: bool,
    /// This session's Success and Info outcomes landed while docked, newest first.
    activity: Vec<ActivityLine>,
}

impl AssistantsPagePresenter {
    /// The page over `ports`, which carry `[AI-Assistants] port`, with the switch as its `enabled`
    /// holds it and its keys built from `config`. It reads `assistants.conf` and starts nothing:
    /// [`AssistantsPageEvent::BringUp`] does.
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

impl Presenter for AssistantsPagePresenter {
    type Event = AssistantsPageEvent;
    type ViewModel = AssistantsPageViewModel;
    type Router<'r> = dyn AssistantsRouter + 'r;

    /// Edit, Revoke and Rotate act on the selected Assistant and Add needs a file it can write, so without
    /// them the page refuses the key rather than swallowing it. `SetDocked` is taken only as a
    /// change.
    fn takes(&self, event: &AssistantsPageEvent) -> bool {
        match event {
            AssistantsPageEvent::New => self.loaded.is_ok(),
            AssistantsPageEvent::Edit
            | AssistantsPageEvent::Revoke
            | AssistantsPageEvent::Rotate => self.selected().is_some(),
            AssistantsPageEvent::SetDocked(docked) => *docked != self.docked,
            _ => true,
        }
    }

    fn handle(&mut self, event: AssistantsPageEvent, router: &mut Self::Router<'_>) {
        // Any event but the menu's own closes it, as a key or click elsewhere does.
        let menu = self.menu.take();
        match event {
            AssistantsPageEvent::Move(step) => {
                self.selected = step_id(&self.ids(), self.selected(), step);
            }
            AssistantsPageEvent::Select(id) => self.select(id),
            AssistantsPageEvent::New => {
                if self.loaded.is_ok() {
                    self.open(AssistantsDialog::AddAssistant, router);
                }
            }
            AssistantsPageEvent::Edit => {
                if let Some(id) = self.selected() {
                    self.open(AssistantsDialog::EditAssistant(id), router);
                }
            }
            AssistantsPageEvent::Revoke => {
                if let Some(id) = self.selected() {
                    self.open(AssistantsDialog::RevokeAssistant(id), router);
                }
            }
            AssistantsPageEvent::Rotate => {
                if let Some(id) = self.selected() {
                    self.open(AssistantsDialog::RotateToken(id), router);
                }
            }
            AssistantsPageEvent::EditNamed(name) => {
                if let Some(id) = self.named(&name, router) {
                    self.select(id);
                    self.open(AssistantsDialog::EditAssistant(id), router);
                }
            }
            AssistantsPageEvent::RevokeNamed(name) => {
                if let Some(id) = self.named(&name, router) {
                    self.select(id);
                    self.open(AssistantsDialog::RevokeAssistant(id), router);
                }
            }
            AssistantsPageEvent::RotateNamed(name) => {
                if let Some(id) = self.named(&name, router) {
                    self.select(id);
                    self.open(AssistantsDialog::RotateToken(id), router);
                }
            }
            AssistantsPageEvent::EditRow(id) => {
                self.select(id);
                self.open(AssistantsDialog::EditAssistant(id), router);
            }
            AssistantsPageEvent::RevokeRow(id) => {
                self.select(id);
                self.open(AssistantsDialog::RevokeAssistant(id), router);
            }
            AssistantsPageEvent::OpenMenu(id) => {
                if self.ids().contains(&id) {
                    self.select(id);
                    self.menu = Some(id);
                }
            }
            AssistantsPageEvent::CloseMenu => {}
            AssistantsPageEvent::Menu(action) => {
                if let Some(id) = menu {
                    self.handle(action.event(id), router);
                }
            }
            AssistantsPageEvent::ToggleServer => self.toggle_server(router),
            AssistantsPageEvent::ChangePort => self.open(AssistantsDialog::ChangePort, router),
            AssistantsPageEvent::BringUp => {
                if self.enabled {
                    self.start(router, true);
                }
            }
            AssistantsPageEvent::Ledger { state, path } => {
                self.ledger = state;
                self.ports.server.set_ledger(path);
            }
            AssistantsPageEvent::SetDocked(docked) => {
                self.docked = docked;
                self.menu = menu;
            }
            AssistantsPageEvent::DialogClosed(outcome) => {
                self.open_dialog = None;
                // A revoked Assistant is gone once the file is read again, so its name is kept.
                let before = match outcome {
                    Some(AssistantsOutcome::Assistant { id, .. }) => self.name_of(id),
                    _ => None,
                };
                // Change port writes the config file, not `assistants.conf`, so there is nothing
                // to read again.
                if !matches!(outcome, Some(AssistantsOutcome::PortChanged { .. })) {
                    self.loaded = self.ports.file.read();
                }
                match outcome {
                    Some(AssistantsOutcome::Assistant { change, id }) => {
                        // Edit's Revoke assistant… hands over to Revoke, as `RevokeRow` opens it.
                        if change == AssistantChange::RevokeAsked {
                            self.select(id);
                            self.open(AssistantsDialog::RevokeAssistant(id), router);
                            return;
                        }
                        if matches!(change, AssistantChange::Added | AssistantChange::Edited) {
                            self.select(id);
                        }
                        if let Some(name) = self.name_of(id).or(before) {
                            self.land_change(change, &name, router);
                        }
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
            AssistantsPageEvent::Used(used) => self.record_use(used),
        }
    }

    fn view_model(&self) -> AssistantsPageViewModel {
        let domains = &self.ports.domains;
        let sorted = self.sorted();
        let rows: Vec<AssistantRow> = sorted
            .iter()
            .map(|assistant| AssistantRow {
                id: assistant.id,
                name: assistant.name.clone(),
                access: access_summary(&assistant.access, assistant.approve, domains),
                added: format_date(assistant.created, self.date_style),
                last_used: assistant
                    .last_used
                    .map_or_else(msg::assistant_never_used, |day| {
                        format_date(day, self.date_style)
                    }),
            })
            .collect();
        let load_error = self.loaded.as_ref().err().map(load_error_text);
        let selected = resolve(rows.iter().map(|row| row.id), self.selected);
        let server = self.server_block();
        let pane = self.docked.then(|| {
            let row = rows.iter().find(|row| Some(row.id) == selected);
            assistants_pane(&PaneInput {
                selected: sorted
                    .iter()
                    .copied()
                    .find(|assistant| Some(assistant.id) == selected),
                domains,
                server: &server,
                port: self.ports.port.get(),
                add_available: self.loaded.is_ok(),
                added: row.map(|row| row.added.clone()).unwrap_or_default(),
                last_used: row.map(|row| row.last_used.clone()).unwrap_or_default(),
                activity: &self.activity,
            })
        });
        AssistantsPageViewModel {
            server,
            table_heading: msg::assistant_table_heading(),
            count: msg::assistant_count(count(rows.len())),
            add_available: self.loaded.is_ok(),
            column_name: msg::assistant_column_name(),
            column_access: msg::assistant_column_access(),
            column_added: msg::assistant_column_added(),
            column_last_used: msg::assistant_column_last_used(),
            selected,
            empty: (rows.is_empty() && load_error.is_none())
                .then(|| msg::assistant_empty(self.keymap.hint_chord(NEW))),
            rows,
            load_error,
            footnote: msg::assistant_footnote(),
            hints: self.hints(),
            open_dialog: self.open_dialog,
            menu: self.menu.map(|row| RowMenu {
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
    /// The Assistants as read, A–Z ignoring case; none while the file won't read.
    fn sorted(&self) -> Vec<&Assistant> {
        let mut assistants: Vec<&Assistant> = self.loaded.iter().flatten().collect();
        assistants.sort_by_cached_key(|assistant| (assistant.name.to_lowercase(), assistant.id));
        assistants
    }

    fn ids(&self) -> Vec<AssistantId> {
        self.sorted()
            .into_iter()
            .map(|assistant| assistant.id)
            .collect()
    }

    /// The selected Assistant: the stored id while it is still kept, else the first row.
    fn selected(&self) -> Option<AssistantId> {
        resolve(self.ids(), self.selected)
    }

    fn select(&mut self, id: AssistantId) {
        if self.ids().contains(&id) {
            self.selected = Some(id);
        }
    }

    /// The Assistant named `name`, ignoring case, or a status-line note that none is.
    fn named(&self, name: &str, router: &mut dyn AssistantsRouter) -> Option<AssistantId> {
        let wanted = name.trim().to_lowercase();
        let found = self
            .sorted()
            .into_iter()
            .find(|assistant| assistant.name.to_lowercase() == wanted)
            .map(|assistant| assistant.id);
        if found.is_none() {
            router.notify(Notice::Status(msg::assistant_no_such_assistant(name)));
        }
        found
    }

    /// The name of the Assistant `id` as last read.
    fn name_of(&self, id: AssistantId) -> Option<String> {
        self.loaded
            .as_ref()
            .ok()?
            .iter()
            .find(|kept| kept.id == id)
            .map(|kept| kept.name.clone())
    }

    /// What a Dialog did to the Assistant `name`, landed as its Toast or ACTIVITY line.
    fn land_change(
        &mut self,
        change: AssistantChange,
        name: &str,
        router: &mut dyn AssistantsRouter,
    ) {
        let (kind, text) = match change {
            AssistantChange::Added => (ToastKind::Success, msg::assistant_toast_added(name)),
            AssistantChange::Edited => (ToastKind::Success, msg::assistant_toast_edited(name)),
            AssistantChange::Revoked => (ToastKind::Success, msg::assistant_toast_revoked(name)),
            AssistantChange::Rotated => (ToastKind::Info, msg::assistant_toast_rotated(name)),
            // Changed nothing: the page opened Revoke assistant instead.
            AssistantChange::RevokeAsked => return,
        };
        self.land(kind, text, router);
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
        if router.open_dialog(dialog) {
            self.open_dialog = Some(dialog);
        }
    }

    /// Dates `used` as last used today. One the table already shows used today is skipped without
    /// reading the file, so a busy Assistant costs one write a day. A write that fails was logged
    /// by the Interactor and changes nothing here: the request it records was already answered.
    fn record_use(&mut self, used: AssistantId) {
        let today = self.ports.clock.today();
        let shown_today = self.loaded.as_ref().is_ok_and(|assistants| {
            assistants
                .iter()
                .any(|kept| kept.id == used && kept.last_used == Some(today))
        });
        if shown_today {
            return;
        }
        if let Ok(true) = (RecordUses { used, today }).run(&*self.ports.file) {
            self.loaded = self.ports.file.read();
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

    /// Starts the server unless `assistants.conf` is open to other users, then hands it the
    /// Assistants kept. `at_launch` raises a failure as an Error Toast too; switched on from the
    /// page, a failure shows only in the row.
    fn start(&mut self, router: &mut dyn AssistantsRouter, at_launch: bool) {
        let started = StartServer {
            port: self.ports.port.get(),
        }
        .run(&*self.ports.file, &*self.ports.server);
        self.started(started, router, at_launch);
    }

    fn started(&mut self, started: Started, router: &mut dyn AssistantsRouter, at_launch: bool) {
        let status = match started {
            Started::Refused(error) => {
                self.loaded = Err(error);
                if at_launch && let Err(error) = &self.loaded {
                    self.failed(router, load_error_text(error));
                }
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
                    self.failed(router, self.reason_text(reason));
                }
            }
            ServerStatus::Off => {}
        }
    }

    fn failed(&self, router: &mut dyn AssistantsRouter, reason: String) {
        router.notify(Notice::Toast(
            ToastKind::Error,
            msg::assistant_toast_server_failed(&reason),
        ));
    }

    fn reason_text(&self, reason: Reason) -> String {
        let port = self.ports.port.get().to_string();
        match reason {
            Reason::AddrInUse => msg::assistant_server_port_in_use(&port),
            Reason::BindFailed => msg::assistant_server_bind_failed(&port),
        }
    }

    fn server_block(&self) -> ServerBlock {
        let (state, status, reason) = if !self.enabled {
            (ServerState::Off, msg::assistant_server_off(), None)
        } else if let Err(error @ Error::NotRestricted { .. }) = &self.loaded {
            (
                ServerState::NotRunning,
                msg::assistant_server_not_running(),
                Some(load_error_text(error)),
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
            Hint::new(self.keymap.hint_chord(EDIT), msg::assistant_hint_edit()),
            Hint::new(self.keymap.hint_chord(REVOKE), msg::assistant_hint_revoke()),
            Hint::new(
                self.keymap.hint_chord(ROTATE),
                msg::assistant_hint_rotate_token(),
            ),
            Hint::new(self.keymap.hint_chord(SERVER), msg::assistant_hint_server()),
        ]
    }
}

/// Why no Assistant shows, for a file that won't read.
fn load_error_text(error: &Error) -> String {
    match error {
        Error::NotRestricted { path, fix } => {
            msg::assistant_server_not_restricted(&path.display().to_string(), fix.mode())
        }
        Error::Unreadable => msg::assistant_unreadable(),
        Error::NoFile => msg::assistant_no_file(),
        error @ (Error::NameRequired
        | Error::NotFound(_)
        | Error::WriteFailed
        | Error::PortOutOfRange
        | Error::SamePort(_)
        | Error::PortOverridden
        | Error::PortTaken { .. }) => {
            debug_assert!(false, "a read never refuses so: {error:?}");
            tracing::error!(
                error = ?error,
                "Reading the Assistants was refused with an error it never returns"
            );
            msg::assistant_unreadable()
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::super::assistants_pane::{Fact, PaneGroup};
    use super::super::test_support::{Fakes, fakes};
    use super::*;
    use crate::fake::RecordingRouter;
    use crate::interactor::test_support::{day, kept};
    use crate::protocols::{AssistantServer as _, AssistantsFile as _};
    use crate::{Access, Chmod, TokenHash};

    struct Page {
        presenter: AssistantsPagePresenter,
        router: RecordingRouter,
        fakes: Fakes,
    }

    impl Page {
        fn new(assistants: Vec<Assistant>, enabled: bool) -> Self {
            let fakes = fakes(assistants);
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

    fn not_restricted() -> Error {
        Error::NotRestricted {
            path: PathBuf::from("/home/me/.config/personal-ledger/assistants"),
            fix: Chmod::Folder,
        }
    }

    #[test]
    fn a_right_click_selects_the_row_and_opens_its_menu_whose_entry_runs_on_it() {
        let mut page = Page::new(vec![kept(1, "aider"), kept(2, "Claude Code")], false);

        page.send(AssistantsPageEvent::OpenMenu(AssistantId(2)));

        let view = page.view();
        let menu = view.menu.expect("the menu is open");
        assert_eq!(menu.row, AssistantId(2));
        let labels: Vec<_> = menu
            .entries
            .iter()
            .map(|entry| (entry.label.as_str(), entry.action.slug(), entry.destructive))
            .collect();
        assert_eq!(
            labels,
            [
                ("Edit assistant\u{2026}", "edit-assistant", false),
                ("Revoke assistant\u{2026}", "revoke-assistant", true)
            ]
        );
        assert_eq!(view.selected, Some(AssistantId(2)));

        page.send(AssistantsPageEvent::Menu(MenuAction::EditAssistant));
        assert_eq!(
            page.router.opened,
            [AssistantsDialog::EditAssistant(AssistantId(2))]
        );
        assert_eq!(page.view().menu, None);
    }

    #[test]
    fn the_menus_revoke_opens_the_revoke_dialog_and_any_other_event_closes_the_menu() {
        let mut page = Page::new(vec![kept(1, "aider"), kept(2, "Claude Code")], false);

        page.send(AssistantsPageEvent::OpenMenu(AssistantId(2)));
        page.send(AssistantsPageEvent::Menu(MenuAction::RevokeAssistant));
        assert_eq!(
            page.router.opened,
            [AssistantsDialog::RevokeAssistant(AssistantId(2))]
        );

        page.send(AssistantsPageEvent::OpenMenu(AssistantId(2)));
        page.send(AssistantsPageEvent::Move(Step::Next));
        assert_eq!(page.view().menu, None);
        page.send(AssistantsPageEvent::Menu(MenuAction::EditAssistant));
        assert_eq!(
            page.router.opened.len(),
            1,
            "with no menu open an entry does nothing"
        );
    }

    #[test]
    fn the_table_runs_a_to_z_ignoring_case() {
        let page = Page::new(
            vec![kept(1, "zed"), kept(2, "Claude Code"), kept(3, "aider")],
            false,
        );

        assert_eq!(page.names(), ["aider", "Claude Code", "zed"]);
        let view = page.view();
        assert_eq!(view.selected, Some(AssistantId(3)));
        assert_eq!(view.count, "3 assistants");
        assert_eq!(view.empty, None);
    }

    #[test]
    fn a_row_summarises_its_access_and_dates() {
        let mut used = kept(1, "Claude Code");
        used.access = [("transactions", Access::ReadWrite), ("tags", Access::Read)]
            .into_iter()
            .collect();
        used.last_used = Some(day("2026-12-06"));
        let mut page = Page::new(vec![used, kept(2, "Desk")], false);
        page.presenter.display(&PageDisplay {
            date_style: Some(DateStyle::Iso),
            ..PageDisplay::default()
        });

        let rows = page.view().rows;

        assert_eq!(rows[0].access, "read & write 1 · read 1 of 7");
        assert_eq!(rows[0].added, "2026-11-01");
        assert_eq!(rows[0].last_used, "2026-12-06");
        assert_eq!(rows[1].access, "read · 1 of 7");
        assert_eq!(rows[1].last_used, "—");
    }

    #[test]
    fn a_row_on_dont_ask_has_no_ask_appended_to_its_access() {
        let mut auto = kept(1, "Claude Code");
        auto.access = [("transactions", Access::ReadWrite)].into_iter().collect();
        auto.approve = crate::Approval::Auto;

        let page = Page::new(vec![auto, kept(2, "Desk")], false);

        let rows = page.view().rows;
        assert_eq!(rows[0].access, "read & write · 1 of 7 · no ask");
        assert_eq!(rows[1].access, "read · 1 of 7");
    }

    #[test]
    fn the_server_is_handed_each_assistants_approve_changes() {
        let mut auto = kept(1, "Claude Code");
        auto.approve = crate::Approval::Auto;
        let mut page = Page::new(vec![auto, kept(2, "Desk")], true);
        page.send(AssistantsPageEvent::BringUp);

        let handed = page.fakes.server.handed();
        let last = handed
            .last()
            .expect("the Assistants are handed over on start");
        let approvals: Vec<_> = last.iter().map(|served| served.approve).collect();
        assert_eq!(approvals, [crate::Approval::Auto, crate::Approval::Ask]);
    }

    #[test]
    fn a_use_shows_today_as_last_used_at_once_and_a_second_the_same_day_writes_nothing() {
        let mut page = Page::new(vec![kept(1, "Claude Code"), kept(2, "Desk")], true);
        page.presenter.display(&PageDisplay {
            date_style: Some(DateStyle::Iso),
            ..PageDisplay::default()
        });

        page.send(AssistantsPageEvent::Used(AssistantId(2)));

        let rows = page.view().rows;
        assert_eq!(rows[0].last_used, "—");
        assert_eq!(rows[1].last_used, "2026-12-07");
        assert_eq!(page.fakes.file.writes(), 1);

        page.send(AssistantsPageEvent::Used(AssistantId(2)));
        assert_eq!(page.fakes.file.writes(), 1);
        assert!(page.router.notices.is_empty(), "a use raises nothing");
    }

    #[test]
    fn a_use_that_wont_save_leaves_the_page_and_raises_nothing() {
        let mut page = Page::new(vec![kept(1, "Claude Code")], true);
        page.fakes.file.refuse(Some(Error::WriteFailed));

        page.send(AssistantsPageEvent::Used(AssistantId(1)));

        assert_eq!(page.view().rows[0].last_used, "—");
        assert!(page.router.notices.is_empty());
        assert_eq!(page.view().load_error, None);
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
        let groups = pane(&page);
        let Some(PaneGroup::Activity(activity)) = groups.last() else {
            panic!("ACTIVITY last: {groups:?}");
        };
        assert_eq!(
            activity.lines[0].text,
            "Moved the server to port 7430. Update each Assistant's address to \
             http://127.0.0.1:7430/mcp."
        );
    }

    #[test]
    fn switching_on_writes_the_setting_starts_and_hands_over_the_assistants() {
        let mut page = Page::new(vec![kept(1, "a")], false);

        page.send(AssistantsPageEvent::ToggleServer);

        assert_eq!(page.fakes.switch.written(), [true]);
        let server = page.view().server;
        assert_eq!(server.state, ServerState::On);
        assert_eq!(server.status, "On");
        assert!(server.switch_on);
        let handed = page.fakes.server.handed();
        assert_eq!(handed.len(), 1);
        assert_eq!(handed[0][0].id, AssistantId(1));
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
    fn a_loose_folder_starts_nothing_names_the_fix_and_makes_add_unavailable() {
        let mut page = Page::new(vec![kept(1, "a")], false);
        page.fakes.file.refuse(Some(not_restricted()));

        page.send(AssistantsPageEvent::ToggleServer);

        let view = page.view();
        assert_eq!(view.server.state, ServerState::NotRunning);
        let reason = view.server.reason.expect("the permission reason");
        assert!(
            reason.contains("chmod 700 /home/me/.config/personal-ledger/assistants"),
            "{reason}"
        );
        assert_eq!(
            page.fakes.server.status(),
            ServerStatus::Off,
            "never started"
        );
        assert!(page.fakes.server.handed().is_empty());
        assert!(!view.add_available);
        assert!(!page.presenter.takes(&AssistantsPageEvent::New));
        page.send(AssistantsPageEvent::New);
        assert!(page.router.opened.is_empty());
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
    fn new_edit_revoke_and_rotate_ask_for_their_dialogs() {
        let mut page = Page::new(vec![kept(1, "a"), kept(2, "b")], false);
        page.send(AssistantsPageEvent::Move(Step::Next));

        page.send(AssistantsPageEvent::New);
        page.send(AssistantsPageEvent::Edit);
        page.send(AssistantsPageEvent::Revoke);
        page.send(AssistantsPageEvent::EditNamed("A".into()));
        page.send(AssistantsPageEvent::RevokeRow(AssistantId(2)));
        page.send(AssistantsPageEvent::Rotate);
        page.send(AssistantsPageEvent::RotateNamed("A".into()));

        assert_eq!(
            page.router.opened,
            [
                AssistantsDialog::AddAssistant,
                AssistantsDialog::EditAssistant(AssistantId(2)),
                AssistantsDialog::RevokeAssistant(AssistantId(2)),
                AssistantsDialog::EditAssistant(AssistantId(1)),
                AssistantsDialog::RevokeAssistant(AssistantId(2)),
                AssistantsDialog::RotateToken(AssistantId(2)),
                AssistantsDialog::RotateToken(AssistantId(1)),
            ]
        );
        assert_eq!(
            page.view().open_dialog,
            Some(AssistantsDialog::RotateToken(AssistantId(1)))
        );
    }

    #[test]
    fn a_name_matching_no_assistant_says_so_on_the_status_line() {
        let mut page = Page::new(vec![kept(1, "a")], false);

        page.send(AssistantsPageEvent::RevokeNamed("nobody".into()));

        assert!(page.router.opened.is_empty());
        assert_eq!(
            page.router.notices,
            [Notice::Status("No Assistant is named nobody".into())]
        );
    }

    #[test]
    fn edit_revoke_and_rotate_with_no_assistants_are_refused() {
        let page = Page::new(Vec::new(), false);

        assert!(!page.presenter.takes(&AssistantsPageEvent::Edit));
        assert!(!page.presenter.takes(&AssistantsPageEvent::Revoke));
        assert!(!page.presenter.takes(&AssistantsPageEvent::Rotate));
        assert!(page.presenter.takes(&AssistantsPageEvent::New));
    }

    #[test]
    fn a_closed_dialog_rereads_the_file_and_selects_what_it_saved() {
        let mut page = Page::new(vec![kept(1, "a")], false);
        page.send(AssistantsPageEvent::New);
        page.fakes
            .file
            .write(&[kept(1, "a"), kept(2, "b")])
            .expect("the in-memory file writes");

        page.send(AssistantsPageEvent::DialogClosed(Some(
            AssistantsOutcome::Assistant {
                change: AssistantChange::Added,
                id: AssistantId(2),
            },
        )));

        assert_eq!(page.names(), ["a", "b"]);
        assert_eq!(page.view().selected, Some(AssistantId(2)));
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
                row("e", "edit"),
                row("x", "revoke"),
                row("r", "rotate token"),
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
        let mut page = Page::new(vec![kept(1, "a")], false);
        assert_eq!(page.view().pane, None);
        assert!(!page.presenter.takes(&AssistantsPageEvent::SetDocked(false)));

        page.send(AssistantsPageEvent::SetDocked(true));
        assert!(page.view().pane.is_some());
        assert!(!page.presenter.takes(&AssistantsPageEvent::SetDocked(true)));

        page.send(AssistantsPageEvent::SetDocked(false));
        assert_eq!(page.view().pane, None);
    }

    #[test]
    fn the_pane_shows_the_selected_assistant_its_access_and_activity_and_follows_the_selection() {
        let mut claude = kept(1, "Claude Code");
        claude.access = [("transactions", Access::ReadWrite), ("tags", Access::Read)]
            .into_iter()
            .collect();
        claude.last_used = Some(day("2026-12-06"));
        let mut page = docked(vec![claude, kept(2, "Desk")], true);
        page.presenter.display(&PageDisplay {
            date_style: Some(DateStyle::Iso),
            ..PageDisplay::default()
        });
        page.send(AssistantsPageEvent::BringUp);

        let groups = pane(&page);
        assert_eq!(slugs(&groups), ["assistant", "access", "activity"]);
        let PaneGroup::Assistant(assistant) = &groups[0] else {
            panic!("ASSISTANT first: {groups:?}");
        };
        assert_eq!(assistant.heading, "Assistant");
        assert_eq!(assistant.title, "Claude Code");
        assert_eq!(assistant.meta, "read & write 1 · read 1 of 7");
        assert_eq!(
            facts(&assistant.facts),
            [
                ("Added", "2026-11-01"),
                ("Last used", "2026-12-06"),
                ("Address", "http://127.0.0.1:7421/mcp"),
            ]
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
                    "edit-assistant",
                    "Edit",
                    AssistantsPageEvent::EditRow(AssistantId(1))
                ),
                (
                    "revoke-assistant",
                    "Revoke",
                    AssistantsPageEvent::RevokeRow(AssistantId(1))
                ),
            ]
        );
        let PaneGroup::Access(access) = &groups[1] else {
            panic!("ACCESS second: {groups:?}");
        };
        assert_eq!(
            facts(&access.facts),
            [
                ("Accounts", "Off"),
                ("Categories", "Off"),
                ("Payees", "Off"),
                ("Tags", "Read"),
                ("Transactions", "Read & write"),
                ("Budgets", "Off"),
                ("Bills", "Off"),
            ]
        );
        let PaneGroup::Activity(activity) = &groups[2] else {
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
            AssistantsPageEvent::RevokeRow(AssistantId(2))
        );
    }

    #[test]
    fn the_panes_address_is_the_servers_status_while_it_isnt_on() {
        let page = docked(vec![kept(1, "a")], false);

        let PaneGroup::Assistant(assistant) = &pane(&page)[0] else {
            panic!("ASSISTANT first");
        };
        assert_eq!(assistant.facts[2].value, "Off");
    }

    #[test]
    fn the_panes_buttons_open_the_edit_and_revoke_dialogs() {
        let mut page = docked(vec![kept(1, "a"), kept(2, "b")], false);
        page.send(AssistantsPageEvent::Move(Step::Next));
        let PaneGroup::Assistant(assistant) = &pane(&page)[0] else {
            panic!("ASSISTANT first");
        };
        for button in assistant.buttons.clone() {
            page.send(button.event);
        }

        assert_eq!(
            page.router.opened,
            [
                AssistantsDialog::EditAssistant(AssistantId(2)),
                AssistantsDialog::RevokeAssistant(AssistantId(2)),
            ]
        );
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
        assert_eq!(page.router.opened, [AssistantsDialog::AddAssistant]);
    }

    #[test]
    fn with_a_loose_folder_the_server_group_offers_no_add() {
        let mut page = docked(Vec::new(), false);
        page.fakes.file.refuse(Some(not_restricted()));
        page.send(AssistantsPageEvent::ToggleServer);

        let PaneGroup::Server(server) = &pane(&page)[0] else {
            panic!("SERVER first");
        };
        assert_eq!(server.facts[0].value, "Not running");
        assert!(server.buttons.is_empty());
    }

    #[test]
    fn edit_closed_asking_for_revoke_opens_revoke_on_that_assistant_and_lands_nothing() {
        let mut page = Page::new(vec![kept(1, "a"), kept(2, "b")], false);
        page.send(AssistantsPageEvent::EditRow(AssistantId(2)));

        page.send(AssistantsPageEvent::DialogClosed(Some(
            AssistantsOutcome::Assistant {
                change: AssistantChange::RevokeAsked,
                id: AssistantId(2),
            },
        )));

        assert_eq!(
            page.router.opened,
            [
                AssistantsDialog::EditAssistant(AssistantId(2)),
                AssistantsDialog::RevokeAssistant(AssistantId(2)),
            ]
        );
        let view = page.view();
        assert_eq!(
            view.open_dialog,
            Some(AssistantsDialog::RevokeAssistant(AssistantId(2)))
        );
        assert_eq!(view.selected, Some(AssistantId(2)));
        assert!(page.router.notices.is_empty(), "nothing was changed yet");

        page.send(AssistantsPageEvent::DialogClosed(None));
        assert_eq!(page.names(), ["a", "b"], "Revoke's Cancel changes nothing");
        assert_eq!(page.router.opened.len(), 2, "and doesn't go back to Edit");
        assert_eq!(page.view().open_dialog, None);
    }

    #[test]
    fn a_closed_dialogs_outcome_toasts_undocked() {
        let mut page = Page::new(vec![kept(1, "Claude Code"), kept(2, "Desk")], false);
        let closed = |change, id| {
            AssistantsPageEvent::DialogClosed(Some(AssistantsOutcome::Assistant {
                change,
                id: AssistantId(id),
            }))
        };

        page.send(closed(AssistantChange::Edited, 1));
        page.send(closed(AssistantChange::Rotated, 1));
        page.fakes
            .file
            .write(&[kept(1, "Claude Code")])
            .expect("the in-memory file writes");
        page.send(closed(AssistantChange::Revoked, 2));
        page.send(AssistantsPageEvent::DialogClosed(None));

        assert_eq!(
            page.router.notices,
            [
                Notice::Toast(ToastKind::Success, "Saved Claude Code".into()),
                Notice::Toast(ToastKind::Info, "Rotated the token for Claude Code".into()),
                Notice::Toast(ToastKind::Success, "Revoked Desk".into()),
            ]
        );
    }

    #[test]
    fn docked_an_outcome_lands_in_activity_newest_first_and_raises_no_toast() {
        let mut page = docked(vec![kept(1, "Claude Code")], false);
        page.fakes
            .file
            .write(&[kept(1, "Claude Code"), kept(2, "Desk")])
            .expect("the in-memory file writes");

        page.send(AssistantsPageEvent::DialogClosed(Some(
            AssistantsOutcome::Assistant {
                change: AssistantChange::Added,
                id: AssistantId(2),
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
        let page = Page::new(vec![kept(1, "a")], false);

        let drawn = format!("{:?}", page.view());

        assert!(!drawn.contains("plk_"), "{drawn}");
    }
}
