//! The AI assistants module's TUI half (ADR-0071, #1756): Settings › AI assistants and its Add,
//! Edit and Revoke assistant and Rotate token Dialogs, its Router, and the device ports
//! `lib-assistant`'s Presenters reach. Every rule, every piece of text, the keymap and the hints
//! are `lib-assistant`'s; this folder turns crossterm keys into Presenter events and the Shell
//! draws the view models, as the Desktop's `assistant/` does in gpui.
//!
//! - `clipboard.rs` answers the `Clipboard` port through the Shell's copy; `lib-mcp` answers the
//!   other device ports and builds the `AssistantHosting` the page is hosted over, which `main`
//!   hands the Shell and the Shell tells of each Ledger opened or closed.
//! - `dialog.rs` hosts each Dialog's Presenter and draws it as a floating window.
//! - `router.rs` is the TUI's Assistants Router, and the other Routers.
//! - this file is [`AssistantsHost`]: the page Presenter, the Dialog open over it, and the Router
//!   that collects what a Presenter asked for. The Shell holds one for the session and lends it to
//!   each Settings View, since a View is rebuilt on every `:settings`.

mod clipboard;
mod dialog;
mod permissions;
mod router;

use std::path::Path;
use std::rc::Rc;

use crossterm::event::{KeyCode, KeyEvent};
use lib_assistant::presenter::{
    AssistantsPageEvent, AssistantsPagePresenter, AssistantsPageViewModel, LedgerState,
};
use lib_assistant::{AssistantPorts, Clipboard};
use lib_core::configuration::KeyBindingConfig;
use lib_list_cursor::Step;
use lib_mcp::AssistantHosting;
use lib_shell::{DialogCommand, WindowSize};
use lib_toast::{Notice, ToastKind};
use lib_viper::keymap::Keymap;
use lib_viper::presenter::{PagePresenter as _, Presenter as _};
use ratatui::{Frame, layout::Rect};

pub use clipboard::{NoClipboard, ShellClipboard};

use crate::colours::Colours;
use crate::keys::chord;
use crate::view::Action;
use dialog::Dialog;
pub use permissions::PermissionsHost;

/// The hosting the TUI runs: the Assistants' loopback MCP server on `runtime`, over every bound
/// tool in `tools` (ADR-0068). The TUI captures no log, so it serves no device tools (ADR-0079).
pub fn hosting<T>(
    config: &lib_config::Config,
    runtime: Option<tokio::runtime::Handle>,
    tools: std::sync::Arc<T>,
) -> AssistantHosting
where
    T: lib_viper::assistant::AssistantToolbox + lib_assistant::PermissionReader + 'static,
{
    AssistantHosting::device(config, runtime, tools, None)
}

/// The Toast a Notice reads as in the TUI, whose status line has no message slot: a status is an
/// Info Toast, and a change's label goes nowhere since the TUI keeps no History.
fn toast_of(notice: Notice) -> Option<(ToastKind, String)> {
    Some(match notice {
        Notice::Toast(kind, text) => (kind, text),
        Notice::Status(text) => (ToastKind::Info, text),
        Notice::Changed(_) => return None,
    })
}

/// The page Presenter, the Dialog open over it and the Toasts they raised since the Shell last
/// took them.
pub struct AssistantsHost {
    presenter: AssistantsPagePresenter,
    ports: AssistantPorts,
    dialog_keymap: Keymap<DialogCommand>,
    dialog: Option<Dialog>,
    /// Whether the Presenter was last told the detail pane is docked (X-Large).
    docked: bool,
    toasts: Vec<(ToastKind, String)>,
}

impl AssistantsHost {
    /// The page over `hosting`, copying through `clipboard`, dating each Assistant from `clock`,
    /// its keys built from `config`, and told whether a Ledger is `ledger`.
    pub fn new(
        hosting: AssistantHosting,
        clipboard: Rc<dyn Clipboard>,
        clock: lib_core::Clock,
        config: &KeyBindingConfig,
        ledger: LedgerState,
    ) -> Self {
        let ports = hosting.ports(clipboard, clock);
        Self {
            presenter: AssistantsPagePresenter::new(
                ports.clone(),
                hosting.enabled(),
                ledger,
                config,
            ),
            ports,
            dialog_keymap: lib_shell::dialog_keymap(config),
            dialog: None,
            docked: false,
            toasts: Vec::new(),
        }
    }

    /// A page with nothing to keep Assistants on, so a `Shell` built without hosting still has
    /// one.
    pub fn detached(clock: lib_core::Clock, config: &KeyBindingConfig) -> Self {
        Self::new(
            AssistantHosting::detached(),
            Rc::new(NoClipboard),
            clock,
            config,
            LedgerState::Closed,
        )
    }

    /// The page as drawn.
    pub fn view_model(&self) -> AssistantsPageViewModel {
        self.presenter.view_model()
    }

    pub fn dialog_open(&self) -> bool {
        self.dialog.is_some()
    }

    /// The Toasts the Presenters raised since the last call.
    pub fn take_toasts(&mut self) -> Vec<(ToastKind, String)> {
        std::mem::take(&mut self.toasts)
    }

    /// The Client started: brings the server up when the switch is on (ADR-0068).
    pub fn bring_up(&mut self) {
        self.send(AssistantsPageEvent::BringUp);
    }

    /// A Ledger opened at `path`, or closed: the page tells the server which file to read from
    /// now on, without a restart, and says whether one is open (ADR-0068).
    pub fn ledger_opened(&mut self, path: Option<&Path>) {
        self.send(AssistantsPageEvent::Ledger {
            state: LedgerState::from(path.is_some()),
            path: path.map(Path::to_path_buf),
        });
    }

    /// Stops the server as the Shell quits, giving in-flight responses their grace (ADR-0068).
    pub fn stop(&self) {
        self.ports.server.stop();
    }

    /// Tells the Presenter whether the detail pane docks, which it does at X-Large, when that
    /// changes, so the pane is built and outcomes land in its ACTIVITY instead of a Toast.
    pub fn set_window_size(&mut self, size: WindowSize) {
        let docked = size == WindowSize::XLarge;
        if docked != self.docked {
            self.docked = docked;
            self.send(AssistantsPageEvent::SetDocked(docked));
        }
    }

    /// Settings › Permissions' ports over this device's Assistants and the Open Ledger's
    /// `permissions`, the Ledger named `ledger` in a Toast (#1831).
    pub fn permissions_ports(
        &self,
        permissions: Rc<std::cell::RefCell<dyn lib_assistant::AssistantPermissions>>,
        ledger: Option<String>,
    ) -> lib_assistant::PermissionsPorts {
        lib_assistant::PermissionsPorts::over(&self.ports, permissions, ledger)
    }

    /// The page's keymap, which names the keys the pane's buttons do.
    pub fn keymap(&self) -> &Keymap<AssistantsPageEvent> {
        self.presenter.keymap()
    }

    /// Runs the page Presenter's `event`, hosting the Dialog it asks for.
    pub fn send(&mut self, event: AssistantsPageEvent) {
        let mut router = router::router(&self.ports, &self.dialog_keymap, &mut self.toasts);
        self.presenter.handle(event, &mut router);
        let opened = router.opened.take();
        if opened.is_some() {
            self.dialog = opened;
        }
    }

    /// `key` for the open Dialog, or the page's keymap: `None` leaves the key to Settings.
    pub fn handle_key(&mut self, key: KeyEvent) -> Option<Action> {
        if self.dialog.is_some() {
            self.send_to_dialog(key);
            return Some(Action::NoOp);
        }
        let event = self.page_event(key)?;
        // The TUI captures no log, so Log Access is the Desktop's (ADR-0079).
        if matches!(
            event,
            AssistantsPageEvent::ToggleLogAccess
                | AssistantsPageEvent::ToggleLogAccessNamed(_)
                | AssistantsPageEvent::ToggleLogAccessRow(_)
        ) {
            return Some(Action::NotYetBuilt("assistants log"));
        }
        self.send(event);
        Some(Action::NoOp)
    }

    /// Hands `key` to the open Dialog and, once it closes, tells the page what it did.
    fn send_to_dialog(&mut self, key: KeyEvent) {
        let keymap = self.dialog_keymap.clone();
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let mut router = router::router(&self.ports, &keymap, &mut self.toasts);
        dialog.handle_key(key, &keymap, &mut router);
        let closed = router.closed.take();
        match closed {
            Some(outcome) => self.send(AssistantsPageEvent::DialogClosed(outcome)),
            None => self.dialog = Some(dialog),
        }
    }

    /// The page event `key` means: its chord in the page Presenter's keymap, or Home, End or a
    /// Page key, which [`chord`] doesn't name.
    fn page_event(&self, key: KeyEvent) -> Option<AssistantsPageEvent> {
        if let Some(event) = chord(key).and_then(|chord| self.presenter.keymap().event(&chord)) {
            return Some(event);
        }
        Some(AssistantsPageEvent::Move(match key.code {
            KeyCode::Home => Step::First,
            KeyCode::End => Step::Last,
            KeyCode::PageDown => Step::HalfPageDown,
            KeyCode::PageUp => Step::HalfPageUp,
            _ => return None,
        }))
    }

    /// The open Dialog as a floating window over `area`.
    pub fn render_dialog(&self, frame: &mut Frame<'_>, area: Rect, c: &Colours) {
        if let Some(dialog) = &self.dialog {
            dialog.render(frame, area, &self.dialog_keymap, c);
        }
    }
}
