//! The AI assistants module's TUI half (ADR-0071, #1756): Settings › AI assistants and its Add,
//! Edit and Revoke assistant Dialogs, `impl AssistantsRouter`, and the device ports
//! `lib-assistant`'s Presenters reach. Every rule, every piece of text, the keymap and the hints
//! are `lib-assistant`'s; this folder turns crossterm keys into Presenter events and the Shell
//! draws the view models, as the Desktop's `assistant/` does in gpui.
//!
//! - `device.rs` answers the ports over `lib-config`, the OS random source and the Shell's copy.
//! - `hosting.rs` is what the page is hosted over: the device's ports and `lib-mcp`'s server,
//!   built by `main`, which the Shell tells of each Ledger opened or closed.
//! - `dialog.rs` hosts each Dialog's Presenter and draws it as a floating window.
//! - this file is [`AssistantsHost`]: the page Presenter, the Dialog open over it, and the Router
//!   that collects what a Presenter asked for. The Shell holds one for the session and lends it to
//!   each Settings View, since a View is rebuilt on every `:settings`.

mod device;
mod dialog;
mod hosting;

use std::path::Path;
use std::rc::Rc;

use crossterm::event::{KeyCode, KeyEvent};
use lib_assistant::presenter::{
    AssistantFormPresenter, AssistantsPageEvent, AssistantsPagePresenter, AssistantsPageViewModel,
    LedgerState, RevokeAssistantPresenter,
};
use lib_assistant::{
    AssistantPorts, AssistantServer, AssistantsDialog, AssistantsOutcome, AssistantsRouter,
    Clipboard,
};
use lib_core::configuration::KeyBindingConfig;
use lib_list_cursor::Step;
use lib_shell::DialogCommand;
use lib_toast::{Notice, Notify, ToastKind};
use lib_viper::dialog::{DialogKeys, DialogRouter};
use lib_viper::keymap::Keymap;
use lib_viper::presenter::{PagePresenter as _, Presenter as _};
use ratatui::{Frame, layout::Rect};

pub use device::{
    AssistantsConfFile, ConfSwitch, NoClipboard, OsTokenMint, ShellClipboard, ToolDomains,
};
pub use hosting::{AssistantHosting, LedgerPath};

use crate::colours::Colours;
use crate::keys::chord;
use crate::view::Action;
use dialog::Dialog;

/// The page Presenter, the Dialog open over it and the Toasts they raised since the Shell last
/// took them.
pub struct AssistantsHost {
    presenter: AssistantsPagePresenter,
    ports: AssistantPorts,
    /// The server's port, for the address Add shows after Create.
    port: u16,
    server: Rc<dyn AssistantServer>,
    ledger: LedgerPath,
    dialog_keymap: Keymap<DialogCommand>,
    dialog: Option<Dialog>,
    toasts: Vec<(ToastKind, String)>,
}

impl AssistantsHost {
    /// The page over `hosting`, copying through `clipboard`, dating each Assistant from `clock`,
    /// its keys built from `config`, and told whether a Ledger is `ledger_open`.
    pub fn new(
        hosting: AssistantHosting,
        clipboard: Rc<dyn Clipboard>,
        clock: lib_core::Clock,
        config: &KeyBindingConfig,
        ledger_open: bool,
    ) -> Self {
        let ports = AssistantPorts {
            file: hosting.file,
            mint: hosting.mint,
            server: hosting.server.clone(),
            domains: hosting.domains,
            switch: hosting.switch,
            clipboard,
            clock,
        };
        Self {
            presenter: AssistantsPagePresenter::new(
                ports.clone(),
                hosting.enabled,
                hosting.port,
                if ledger_open {
                    LedgerState::Open
                } else {
                    LedgerState::Closed
                },
                config,
            ),
            ports,
            port: hosting.port,
            server: hosting.server,
            ledger: hosting.ledger,
            dialog_keymap: lib_shell::dialog_keymap(config),
            dialog: None,
            toasts: Vec::new(),
        }
    }

    /// A page with nothing to keep Assistants on, so a `Shell` built without hosting still has
    /// one.
    pub fn detached(clock: lib_core::Clock, config: &KeyBindingConfig) -> Self {
        Self::new(
            AssistantHosting::detached(clock.clone()),
            Rc::new(NoClipboard),
            clock,
            config,
            false,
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

    /// A Ledger opened at `path`, or closed: tells the server which file to read from now on,
    /// without a restart, and the page whether one is open (ADR-0068).
    pub fn ledger_opened(&mut self, path: Option<&Path>) {
        (self.ledger)(path);
        self.send(AssistantsPageEvent::LedgerOpen(path.is_some()));
    }

    /// Hands the page the Assistants a request has passed the server's bearer check as since the
    /// last call, which dates each one's Last used at most once a day (#1757). Called on each tick,
    /// since the server runs on Tokio and never writes `assistants.conf` (ADR-0071).
    pub fn record_uses(&mut self) {
        let used = self.server.take_uses();
        if !used.is_empty() {
            self.send(AssistantsPageEvent::Used(used));
        }
    }

    /// Stops the server as the Shell quits, giving in-flight responses their grace (ADR-0068).
    pub fn stop(&self) {
        self.server.stop();
    }

    /// Runs the page Presenter's `event`, hosting the Dialog it asks for.
    pub fn send(&mut self, event: AssistantsPageEvent) {
        let mut router = router(
            &self.ports,
            self.port,
            &self.dialog_keymap,
            &mut self.toasts,
        );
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
        self.send(event);
        Some(Action::NoOp)
    }

    /// Hands `key` to the open Dialog and, once it closes, tells the page what it did.
    fn send_to_dialog(&mut self, key: KeyEvent) {
        let keymap = self.dialog_keymap.clone();
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let mut router = router(&self.ports, self.port, &keymap, &mut self.toasts);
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

/// Collects what a Presenter asked for (a Dialog to open, the open one to close, Toasts), which
/// the host applies once `handle` returns. Built for each call, as the Units' is.
struct Router<'a> {
    ports: AssistantPorts,
    port: u16,
    keys: DialogKeys,
    toasts: &'a mut Vec<(ToastKind, String)>,
    opened: Option<Dialog>,
    /// Set once the open Dialog asked to close, with its confirmed outcome or `None` on cancel.
    closed: Option<Option<AssistantsOutcome>>,
}

fn router<'a>(
    ports: &AssistantPorts,
    port: u16,
    dialog_keymap: &Keymap<DialogCommand>,
    toasts: &'a mut Vec<(ToastKind, String)>,
) -> Router<'a> {
    Router {
        ports: ports.clone(),
        port,
        keys: DialogKeys::of(dialog_keymap),
        toasts,
        opened: None,
        closed: None,
    }
}

impl AssistantsRouter for Router<'_> {
    /// Builds `dialog`'s Presenter on the shared ports: none for an Assistant revoked since, or
    /// while `assistants.conf` won't read.
    fn open_dialog(&mut self, dialog: AssistantsDialog) -> bool {
        let ports = self.ports.clone();
        let keys = self.keys.clone();
        self.opened = match dialog {
            AssistantsDialog::AddAssistant => AssistantFormPresenter::add(ports, self.port, keys)
                .map(|form| Dialog::Form(Box::new(form))),
            AssistantsDialog::EditAssistant(id) => AssistantFormPresenter::edit(ports, id, keys)
                .map(|form| Dialog::Form(Box::new(form))),
            AssistantsDialog::RevokeAssistant(id) => {
                RevokeAssistantPresenter::new(ports, id, keys).map(Dialog::Revoke)
            }
        };
        self.opened.is_some()
    }
}

impl DialogRouter<AssistantsOutcome> for Router<'_> {
    fn close(&mut self, outcome: Option<AssistantsOutcome>) {
        self.closed = Some(outcome);
    }
}

impl Notify for Router<'_> {
    /// The TUI's status line has no message slot, so a status reads as an Info Toast.
    fn notify(&mut self, notice: Notice) {
        self.toasts.push(match notice {
            Notice::Toast(kind, text) => (kind, text),
            Notice::Status(text) => (ToastKind::Info, text),
            // The TUI keeps no History.
            Notice::Changed(_) => return,
        });
    }
}
