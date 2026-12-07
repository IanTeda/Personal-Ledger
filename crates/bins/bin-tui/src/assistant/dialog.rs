//! The AI assistants Dialogs' View: whichever `lib-assistant` Dialog Presenter is open, the keys
//! that drive it and the floating window that draws its view model. Every rule and every piece of
//! text is the Presenter's; what is the TUI's is the widget mechanics (a key types or backspaces,
//! `←`/`→` step the focused domain's level or Approve changes, ADR-0073).
//!
//! Keys: a key is looked up first in `lib-shell`'s Dialog keymap, so `[keybindings]` moves it (by
//! default `Tab`/`Shift-Tab` move between fields, `Enter` confirms and `Esc` cancels). `j`/`k` step
//! the domain rows while one is focused and type into the Name otherwise, as the Presenter says
//! (`steps_list`). Printable keys and `Backspace` edit the Name; after Create, `c` copies the
//! token. The footer names the keys the Presenter says its Dialog takes.

use crossterm::event::{KeyCode, KeyEvent};
use lib_assistant::presenter::{
    AssistantFormEvent, AssistantFormPresenter, AssistantFormViewModel, RevokeAssistantEvent,
    RevokeAssistantPresenter,
};
use lib_assistant::{Access, AssistantsOutcome};
use lib_shell::DialogCommand;
use lib_viper::dialog::{DialogInput, DialogRouter};
use lib_viper::keymap::{Keymap, SELECT};
use lib_viper::presenter::{DialogPresenter as _, Presenter as _};
use lib_viper::view::{DialogFrame, Hint, TextFieldView};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph, Wrap},
};

use crate::colours::Colours;
use crate::keys::{chord, edited};
use crate::popup::REFERENCE_TERMINAL_WIDTH;

/// The window's width: ~88% of the reference terminal, as the unit forms take.
const POPUP_WIDTH: u16 = (REFERENCE_TERMINAL_WIDTH as u32 * 88 / 100) as u16;

/// The label column, wide enough for the longest domain name and the Name label with a gap.
const LABEL_WIDTH: u16 = 20;

/// What separates one footer key from the next.
const FOOTER_SEPARATOR: &str = " \u{b7} ";

/// The open Dialog: its Presenter, the form boxed as the larger.
pub enum Dialog {
    Form(Box<AssistantFormPresenter>),
    Revoke(RevokeAssistantPresenter),
}

impl Dialog {
    /// Turns `key` into the open Presenter's event, if it means one, and sends it. `keymap` is the
    /// Dialog keymap, which a key is looked up in before it types or steps.
    pub fn handle_key(
        &mut self,
        key: KeyEvent,
        keymap: &Keymap<DialogCommand>,
        router: &mut dyn DialogRouter<AssistantsOutcome>,
    ) {
        let command = chord(key).and_then(|chord| keymap.event(&chord));
        match self {
            Self::Form(form) => {
                if let Some(event) = form_event(form, command, key) {
                    form.handle(event, router);
                }
            }
            Self::Revoke(revoke) => {
                let event = match command {
                    Some(DialogCommand::Back) => Some(RevokeAssistantEvent::Cancel),
                    Some(DialogCommand::Select | DialogCommand::Submit) => {
                        Some(RevokeAssistantEvent::Confirm)
                    }
                    _ => None,
                };
                if let Some(event) = event {
                    revoke.handle(event, router);
                }
            }
        }
    }

    /// The Dialog as a floating window over `area`, its footer's confirm chord read from `keymap`.
    pub fn render(
        &self,
        frame: &mut Frame<'_>,
        area: Rect,
        keymap: &Keymap<DialogCommand>,
        c: &Colours,
    ) {
        let (dialog, lines, hints) = match self {
            Self::Form(form) => {
                let view = form.view_model();
                let lines = form_lines(&view, c);
                let mut frame = view.frame;
                // After Create the confirm key is Done.
                if let Some(created) = &view.created {
                    frame.submit.clone_from(&created.done);
                }
                (frame, lines, view.hints)
            }
            Self::Revoke(revoke) => {
                let view = revoke.view_model();
                let lines = vec![Line::from(view.warning)];
                (view.frame, lines, view.hints)
            }
        };
        // A long note wraps, so the body is as tall as its lines wrap to inside the border.
        let wrap_width = usize::from(POPUP_WIDTH.min(area.width).saturating_sub(2)).max(1);
        let body_rows: usize = lines
            .iter()
            .map(|line| line.width().div_ceil(wrap_width).max(1))
            .sum();
        // Title and its rule, the body, then the footer's rule and the footer.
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
        let bold = Style::default().add_modifier(Modifier::BOLD);
        frame.render_widget(
            Paragraph::new(Span::styled(dialog.title.clone(), bold)),
            title,
        );
        frame.render_widget(Block::new().borders(Borders::BOTTOM), rule);
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), body);
        frame.render_widget(Block::new().borders(Borders::BOTTOM), footer_rule);
        frame.render_widget(
            Paragraph::new(footer_line(&dialog, &hints, keymap, c)),
            footer,
        );
    }
}

/// The form's event for `key`: a Dialog command, a step of the focused domain's level, or typing.
fn form_event(
    form: &AssistantFormPresenter,
    command: Option<DialogCommand>,
    key: KeyEvent,
) -> Option<AssistantFormEvent> {
    match command {
        Some(DialogCommand::Back) => return Some(AssistantFormEvent::Cancel),
        // Typing, as `j` and `k` are in the Name.
        Some(command) if command.is_list_step() && !form.steps_list() => {}
        Some(command) => {
            if let Some(input) = command.input() {
                return Some(AssistantFormEvent::Input(input));
            }
            // `h`, `l` and `backspace` bind a command only the folder picker takes, and a
            // clipboard command has no Ctrl key to type: only the first types.
            if command.is_text_command() {
                return None;
            }
        }
        None => {}
    }
    match key.code {
        KeyCode::Left => Some(AssistantFormEvent::Input(DialogInput::Left)),
        KeyCode::Right => Some(AssistantFormEvent::Input(DialogInput::Right)),
        _ => edited(key).map(|edit| AssistantFormEvent::Input(DialogInput::Text(edit))),
    }
}

fn form_lines(view: &AssistantFormViewModel, c: &Colours) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    if let Some(created) = &view.created {
        lines.push(Line::from(Span::styled(
            created.title.clone(),
            Style::default().add_modifier(Modifier::BOLD),
        )));
        lines.push(Line::from(Span::styled(created.callout.clone(), c.muted())));
        lines.push(Line::default());
        lines.push(fact(&view.access.label, &created.access, c));
        lines.push(fact(&created.address_label, &created.address, c));
        lines.push(Line::from(vec![
            label(&created.token_label, true, c),
            Span::styled(
                created.token.clone(),
                Style::default().add_modifier(Modifier::BOLD),
            ),
        ]));
        lines.push(Line::default());
        lines.push(Line::from(Span::styled(
            created.shown_once.clone(),
            c.muted(),
        )));
        return lines;
    }
    lines.push(text_line(&view.name, c));
    if let Some(error) = &view.name_error {
        lines.push(Line::from(Span::styled(error.clone(), c.negative())));
    }
    lines.push(Line::default());
    lines.push(Line::from(Span::styled(
        view.access.label.clone(),
        c.muted(),
    )));
    for row in &view.access.rows {
        let mut spans = vec![label(&row.label, row.focused, c)];
        for (index, level) in view.access.levels.iter().enumerate() {
            if index > 0 {
                spans.push(Span::raw("  "));
            }
            let dim = level.value == Access::ReadWrite && row.no_write.is_some();
            let text = format!("[{}]", level.label);
            spans.push(if level.value == row.level {
                Span::styled(
                    text,
                    if row.focused {
                        c.selection()
                    } else {
                        Style::default().add_modifier(Modifier::BOLD)
                    },
                )
            } else if dim {
                // Offered nowhere on this domain: choosing it raises a Toast instead.
                Span::styled(
                    format!(" {} ", level.label),
                    c.muted().add_modifier(Modifier::DIM),
                )
            } else {
                Span::styled(format!(" {} ", level.label), c.muted())
            });
        }
        lines.push(Line::from(spans));
    }
    lines.push(Line::default());
    lines.extend(approve_lines(view, c));
    lines.push(Line::default());
    lines.push(Line::from(Span::styled(view.callout.clone(), c.muted())));
    if let Some(refusal) = &view.refusal {
        lines.push(Line::from(Span::styled(refusal.clone(), c.negative())));
    }
    lines
}

/// Approve changes (TUI-096): its segments, all dim while no domain is on Read & write, then its
/// hint, or the warning while Don't ask is chosen.
fn approve_lines(view: &AssistantFormViewModel, c: &Colours) -> Vec<Line<'static>> {
    let approve = &view.approve;
    let mut spans = vec![label(&approve.label, approve.focused, c)];
    for (index, choice) in approve.choices.iter().enumerate() {
        if index > 0 {
            spans.push(Span::raw("  "));
        }
        let chosen = choice.value == approve.value;
        let text = if chosen {
            format!("[{}]", choice.label)
        } else {
            format!(" {} ", choice.label)
        };
        let style = match (approve.dim, chosen, approve.focused) {
            (true, _, _) => c.muted().add_modifier(Modifier::DIM),
            (false, true, true) => c.selection(),
            (false, true, false) => Style::default().add_modifier(Modifier::BOLD),
            (false, false, _) => c.muted(),
        };
        spans.push(Span::styled(text, style));
    }
    let note = if approve.warning {
        c.negative()
    } else {
        c.muted()
    };
    vec![
        Line::from(spans),
        Line::from(Span::styled(approve.note.clone(), note)),
    ]
}

fn label(text: &str, focused: bool, c: &Colours) -> Span<'static> {
    let style = if focused {
        Style::default().add_modifier(Modifier::BOLD)
    } else {
        c.muted()
    };
    Span::styled(
        format!("{text:<width$}", width = usize::from(LABEL_WIDTH)),
        style,
    )
}

fn fact(name: &str, value: &str, c: &Colours) -> Line<'static> {
    Line::from(vec![label(name, false, c), Span::raw(value.to_owned())])
}

fn text_line(field: &TextFieldView, c: &Colours) -> Line<'static> {
    let drawn = field.drawn();
    let empty = drawn.is_empty();
    let value = if empty {
        Span::styled(field.placeholder.clone(), c.muted())
    } else {
        Span::raw(drawn.into_owned())
    };
    let mut spans = vec![label(&field.label, field.focused, c)];
    if field.focused && empty {
        spans.push(Span::styled(" ", c.cursor()));
        spans.push(value);
    } else {
        spans.push(value);
        if field.focused {
            spans.push(Span::styled(" ", c.cursor()));
        }
    }
    Line::from(spans)
}

fn footer_line<'a>(
    dialog: &DialogFrame,
    hints: &[Hint],
    keymap: &Keymap<DialogCommand>,
    c: &Colours,
) -> Line<'a> {
    let submit = if !dialog.can_confirm {
        c.muted()
    } else if dialog.destructive {
        c.negative().add_modifier(Modifier::BOLD)
    } else {
        Style::default().add_modifier(Modifier::BOLD)
    };
    let confirm = keymap.hint_chord(SELECT);
    let mut spans = vec![Span::styled(format!("{confirm} {}", dialog.submit), submit)];
    for hint in hints.iter().filter(|hint| hint.chord != confirm) {
        spans.push(Span::styled(
            format!("{FOOTER_SEPARATOR}{} {}", hint.chord, hint.action),
            c.muted(),
        ));
    }
    Line::from(spans)
}

fn popup_rect(area: Rect, content_rows: u16) -> Rect {
    let width = POPUP_WIDTH.min(area.width);
    let x = area.x + area.width.saturating_sub(width) / 2;
    let height = content_rows.saturating_add(2).min(area.height);
    let anchor_y = area.y + (area.height / 6).max(1);
    let y = anchor_y.min(area.y + area.height.saturating_sub(height));
    Rect {
        x,
        y,
        width,
        height,
    }
}
