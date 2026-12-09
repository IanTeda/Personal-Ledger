//! Settings › Permissions (TUI-100, #1831): what each Assistant may do with the Open Ledger. The
//! ASSISTANTS block lists every Assistant this device knows and every Permission this Ledger keeps
//! for a name it doesn't, then the selected one's level per domain, Approve changes and Remove
//! from this Ledger. Every rule, piece of text and key is `lib-assistant`'s Presenter's, hosted
//! by `crate::assistant`'s [`PermissionsHost`], which the Shell builds for each Open Ledger; with
//! none the page is refused, as every this ledger page is.
//!
//! A level is a word, its chosen one bracketed, so it never rests on colour (ADR-0034).

use std::cell::RefCell;
use std::rc::Rc;

use crossterm::event::KeyEvent;
use lib_assistant::presenter::{PermissionDetail, PermissionsFocus, PermissionsPageViewModel};
use lib_locale::format::upper;
use lib_toast::ToastKind;
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
};

use super::list::{self, Cell, Column, Row, Table, Tone};
use super::pane::Pane;
use crate::assistant::PermissionsHost;
use crate::colours::Colours;
use crate::msg;
use crate::view::Action;

/// Widths of the ASSISTANT and ACCESS columns; LAST USED takes the rest.
const ASSISTANT_WIDTH: u16 = 36;
const ACCESS_WIDTH: u16 = 34;
/// The domain label's column in the detail, wide enough for the longest domain name.
const DOMAIN_WIDTH: usize = 18;

/// The Shell's host for the Open Ledger, `None` with no Ledger open.
pub(crate) type SharedPermissions = Rc<RefCell<Option<PermissionsHost>>>;

pub(super) struct PermissionsPage {
    host: SharedPermissions,
}

impl PermissionsPage {
    pub(super) fn new(host: SharedPermissions) -> Self {
        Self { host }
    }

    pub(super) fn dialog_open(&self) -> bool {
        self.host
            .borrow()
            .as_ref()
            .is_some_and(PermissionsHost::dialog_open)
    }

    pub(super) fn render_dialog(&self, frame: &mut Frame<'_>, area: Rect, c: &Colours) {
        if let Some(host) = self.host.borrow().as_ref() {
            host.render_dialog(frame, area, c);
        }
    }

    pub(super) fn take_toasts(&mut self) -> Vec<(ToastKind, String)> {
        self.host
            .borrow_mut()
            .as_mut()
            .map(PermissionsHost::take_toasts)
            .unwrap_or_default()
    }

    /// Reads the Ledger's Permissions afresh, as the page is entered.
    pub(super) fn reload(&self) {
        if let Some(host) = self.host.borrow_mut().as_mut() {
            host.send(lib_assistant::presenter::PermissionsPageEvent::Reload);
        }
    }

    fn view(&self) -> Option<PermissionsPageViewModel> {
        self.host.borrow().as_ref().map(PermissionsHost::view_model)
    }
}

impl list::Page for PermissionsPage {
    fn handle_key(&mut self, key: KeyEvent) -> Option<Action> {
        self.host.borrow_mut().as_mut()?.handle_key(key)
    }

    fn scope_note(&self) -> String {
        self.view()
            .map(|view| msg::tui_settings_scope_permissions(&view.count))
            .unwrap_or_else(|| super::SettingsPage::Permissions.scope_note())
    }

    fn hints(&self) -> Vec<(String, String)> {
        self.view()
            .map(|view| {
                view.hints
                    .into_iter()
                    .map(|hint| (hint.chord, hint.action))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn render(&self, frame: &mut Frame<'_>, area: Rect, focused: bool, _pane: bool, c: &Colours) {
        let Some(view) = self.view() else {
            return;
        };
        let rows_focused = focused && view.focus == PermissionsFocus::Assistants;
        let table = Table {
            heading: view.heading.clone(),
            add: Vec::new(),
            columns: vec![
                Column::left(String::new(), Constraint::Length(ASSISTANT_WIDTH)),
                Column::left(String::new(), Constraint::Length(ACCESS_WIDTH)),
                Column::left(String::new(), Constraint::Min(0)),
            ],
            rows: view
                .rows
                .iter()
                .map(|row| {
                    let mut name = vec![(row.name.clone(), Tone::Plain)];
                    if let Some(tag) = &row.not_on_device {
                        name.push((format!(" {tag}"), Tone::Muted));
                    }
                    Row::Item {
                        cells: vec![
                            Cell(name),
                            Cell::plain(row.summary.clone()),
                            Cell::muted(row.last_used.clone()),
                        ],
                        selected: Some(&row.key) == view.selected.as_ref(),
                        dim: !row.has_permission,
                    }
                })
                .collect(),
        };
        let detail = view
            .detail
            .as_ref()
            .map(|detail| detail_lines(detail, focused, c))
            .unwrap_or_default();
        let empty = view.empty.clone();
        let [table_area, empty_area, detail_area, note_area] = Layout::vertical([
            Constraint::Length(table.height_with(0)),
            Constraint::Length(if empty.is_some() { 2 } else { 0 }),
            Constraint::Min(0),
            Constraint::Length(2),
        ])
        .areas(area);
        table.render_with(&[], frame, table_area, rows_focused, c);
        if let Some(empty) = empty {
            frame.render_widget(
                Paragraph::new(Span::styled(empty, c.muted())).wrap(Wrap { trim: false }),
                empty_area,
            );
        }
        frame.render_widget(
            Paragraph::new(detail).wrap(Wrap { trim: false }),
            detail_area,
        );
        frame.render_widget(
            Paragraph::new(Span::styled(view.note, c.muted())).wrap(Wrap { trim: false }),
            note_area,
        );
    }

    fn pane(&self) -> Pane {
        Pane::default()
    }
}

/// A choice's segment: its label bracketed while chosen, so the choice never rests on colour
/// (ADR-0034).
fn segment(label: &str, chosen: bool) -> String {
    if chosen {
        format!("[{label}] ")
    } else {
        format!(" {label}  ")
    }
}

/// The selected Assistant's levels, Approve changes and Remove, a line each.
fn detail_lines(detail: &PermissionDetail, focused: bool, c: &Colours) -> Vec<Line<'static>> {
    let mut lines = vec![
        Line::from(""),
        Line::from(Span::styled(upper(&detail.heading), c.muted())),
    ];
    if let Some(note) = &detail.not_on_device {
        lines.push(Line::from(Span::styled(note.clone(), c.muted())));
    }
    for domain in &detail.domains {
        let marker = if focused && domain.focused {
            "> "
        } else {
            "  "
        };
        let mut spans = vec![Span::raw(format!(
            "{marker}{:<DOMAIN_WIDTH$}",
            domain.label
        ))];
        for choice in &detail.levels {
            let chosen = choice.value == domain.level;
            let unavailable =
                domain.no_write.is_some() && choice.value == lib_assistant::Access::ReadWrite;
            let text = segment(&choice.label, chosen);
            spans.push(if chosen {
                Span::styled(text, c.accent())
            } else if unavailable {
                Span::styled(text, c.muted())
            } else {
                Span::raw(text)
            });
        }
        lines.push(Line::from(spans));
    }
    let approve = &detail.approve;
    let mut spans = vec![Span::raw(format!("  {:<DOMAIN_WIDTH$}", approve.label))];
    for choice in &approve.choices {
        let chosen = choice.value == approve.value;
        let text = segment(&choice.label, chosen);
        spans.push(if approve.dim {
            Span::styled(text, c.muted())
        } else if chosen {
            Span::styled(text, c.accent())
        } else {
            Span::raw(text)
        });
    }
    lines.push(Line::from(spans));
    let note_style = if approve.warning {
        c.negative()
    } else {
        c.muted()
    };
    lines.push(Line::from(Span::styled(
        format!("  {}", approve.note),
        note_style,
    )));
    if let Some(remove) = &detail.remove {
        lines.push(Line::from(Span::styled(format!("  {remove}"), c.muted())));
    }
    lines
}
