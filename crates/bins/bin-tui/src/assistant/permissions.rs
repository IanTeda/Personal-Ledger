//! Settings › Permissions' host (TUI-100, TUI-101, #1831): `lib-assistant`'s Permissions page
//! Presenter over the Open Ledger's Assistant Permissions, the Remove from this Ledger Dialog open
//! over it, and the Router that collects what either asked for. Every rule, piece of text and key
//! is `lib-assistant`'s; this file turns crossterm keys into events and draws the Dialog.
//!
//! Each key that reaches a Presenter is one input, so the host commits the Ledger after it, as
//! the Shell commits a Units write. The TUI keeps no History, so the `Notice::Changed` a change
//! raises goes nowhere.

use std::rc::Rc;

use crossterm::event::{KeyCode, KeyEvent};
use lib_assistant::presenter::{
    PermissionsPageEvent, PermissionsPagePresenter, PermissionsPageViewModel,
    RemovePermissionEvent, RemovePermissionPresenter,
};
use lib_assistant::{PermissionsOutcome, PermissionsPorts, PermissionsRouter};
use lib_core::configuration::KeyBindingConfig;
use lib_database::Commit;
use lib_list_cursor::Step;
use lib_shell::DialogCommand;
use lib_toast::{Notice, Notify, ToastKind};
use lib_viper::dialog::{DialogKeys, DialogRouter};
use lib_viper::keymap::Keymap;
use lib_viper::presenter::{PagePresenter as _, Presenter as _};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph, Wrap},
};

use crate::colours::Colours;
use crate::keys::chord;
use crate::popup::form::{POPUP_WIDTH, footer_line, popup_rect};
use crate::view::Action;

/// The page Presenter, Remove from this Ledger while open, and the Toasts they raised since the
/// Shell last took them.
pub struct PermissionsHost {
    presenter: PermissionsPagePresenter,
    ports: PermissionsPorts,
    commit: Rc<dyn Commit>,
    dialog_keymap: Keymap<DialogCommand>,
    dialog: Option<RemovePermissionPresenter>,
    toasts: Vec<(ToastKind, String)>,
}

/// Collects what a Presenter asked for, for the host to apply once `handle` returns.
struct Router<'a> {
    ports: &'a PermissionsPorts,
    keys: DialogKeys,
    toasts: &'a mut Vec<(ToastKind, String)>,
    opened: Option<RemovePermissionPresenter>,
    closed: Option<Option<PermissionsOutcome>>,
}

impl Notify for Router<'_> {
    /// The TUI's status line has no message slot, so a status reads as an Info Toast, as the AI
    /// assistants Router's does; it keeps no History, so a change's label is dropped.
    fn notify(&mut self, notice: Notice) {
        self.toasts.push(match notice {
            Notice::Toast(kind, text) => (kind, text),
            Notice::Status(text) => (ToastKind::Info, text),
            Notice::Changed(_) => return,
        });
    }
}

impl PermissionsRouter for Router<'_> {
    fn open_remove(&mut self, name: &str) -> bool {
        self.opened = RemovePermissionPresenter::new(self.ports.clone(), name, self.keys.clone());
        self.opened.is_some()
    }
}

impl DialogRouter<PermissionsOutcome> for Router<'_> {
    fn close(&mut self, outcome: Option<PermissionsOutcome>) {
        self.closed = Some(outcome);
    }
}

impl PermissionsHost {
    /// The page over `ports`, committing each input through `commit`, its keys from `config`.
    pub fn new(ports: PermissionsPorts, commit: Rc<dyn Commit>, config: &KeyBindingConfig) -> Self {
        Self {
            presenter: PermissionsPagePresenter::new(ports.clone(), config),
            ports,
            commit,
            dialog_keymap: lib_shell::dialog_keymap(config),
            dialog: None,
            toasts: Vec::new(),
        }
    }

    pub fn view_model(&self) -> PermissionsPageViewModel {
        self.presenter.view_model()
    }

    pub fn dialog_open(&self) -> bool {
        self.dialog.is_some()
    }

    pub fn take_toasts(&mut self) -> Vec<(ToastKind, String)> {
        std::mem::take(&mut self.toasts)
    }

    /// Runs the page Presenter's `event` as one input, hosting the Dialog it asks for.
    pub fn send(&mut self, event: PermissionsPageEvent) {
        if !self.presenter.takes(&event) {
            return;
        }
        let mut router = Router {
            ports: &self.ports,
            keys: DialogKeys::of(&self.dialog_keymap),
            toasts: &mut self.toasts,
            opened: None,
            closed: None,
        };
        self.presenter.handle(event, &mut router);
        if let Some(opened) = router.opened.take() {
            self.dialog = Some(opened);
        }
        self.commit.commit();
    }

    /// `key` for the open Dialog, or the page's keymap: `None` leaves the key to Settings.
    pub fn handle_key(&mut self, key: KeyEvent) -> Option<Action> {
        if self.dialog.is_some() {
            self.send_to_dialog(key);
            return Some(Action::NoOp);
        }
        let event = self.page_event(key)?;
        if !self.presenter.takes(&event) {
            return None;
        }
        self.send(event);
        Some(Action::NoOp)
    }

    /// `Esc` with the domains focused hands the keyboard back to the list, so Settings doesn't
    /// leave the page.
    fn page_event(&self, key: KeyEvent) -> Option<PermissionsPageEvent> {
        if key.code == KeyCode::Esc {
            return Some(PermissionsPageEvent::Back);
        }
        if let Some(event) = chord(key).and_then(|chord| self.presenter.keymap().event(&chord)) {
            return Some(event);
        }
        Some(PermissionsPageEvent::Move(match key.code {
            KeyCode::Home => Step::First,
            KeyCode::End => Step::Last,
            KeyCode::PageDown => Step::HalfPageDown,
            KeyCode::PageUp => Step::HalfPageUp,
            _ => return None,
        }))
    }

    fn send_to_dialog(&mut self, key: KeyEvent) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let event = match chord(key).and_then(|chord| self.dialog_keymap.event(&chord)) {
            Some(DialogCommand::Back) => RemovePermissionEvent::Cancel,
            Some(DialogCommand::Select | DialogCommand::Submit) => RemovePermissionEvent::Confirm,
            _ => {
                self.dialog = Some(dialog);
                return;
            }
        };
        let mut router = Router {
            ports: &self.ports,
            keys: DialogKeys::of(&self.dialog_keymap),
            toasts: &mut self.toasts,
            opened: None,
            closed: None,
        };
        dialog.handle(event, &mut router);
        match router.closed.take() {
            Some(outcome) => {
                self.commit.commit();
                self.send(PermissionsPageEvent::DialogClosed(outcome));
            }
            None => self.dialog = Some(dialog),
        }
    }

    /// Remove from this Ledger as a floating window over `area` (TUI-101).
    pub fn render_dialog(&self, frame: &mut Frame<'_>, area: Rect, c: &Colours) {
        let Some(dialog) = &self.dialog else {
            return;
        };
        let view = dialog.view_model();
        let lines = vec![
            Line::from(view.warning),
            Line::from(""),
            Line::from(Span::styled(view.keeps, c.muted())),
        ];
        let wrap_width = usize::from(POPUP_WIDTH.min(area.width).saturating_sub(2)).max(1);
        let body_rows: usize = lines
            .iter()
            .map(|line| line.width().div_ceil(wrap_width).max(1))
            .sum();
        let content = u16::try_from(body_rows)
            .unwrap_or(u16::MAX)
            .saturating_add(4);
        let window = popup_rect(area, content);
        frame.render_widget(Clear, window);
        let block = Block::bordered();
        let inner = block.inner(window);
        frame.render_widget(block, window);
        let [title, rule, body, footer_rule, footer] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(0),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(inner);
        frame.render_widget(
            Paragraph::new(Span::styled(
                view.frame.title.clone(),
                Style::default().add_modifier(Modifier::BOLD),
            )),
            title,
        );
        frame.render_widget(Block::new().borders(Borders::BOTTOM), rule);
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), body);
        frame.render_widget(Block::new().borders(Borders::BOTTOM), footer_rule);
        frame.render_widget(
            Paragraph::new(footer_line(
                &view.frame,
                view.frame.legend(&self.dialog_keymap),
                &self.dialog_keymap,
                c,
            )),
            footer,
        );
    }
}
