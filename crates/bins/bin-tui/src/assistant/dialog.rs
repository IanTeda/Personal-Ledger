//! The AI assistants Dialogs' View: whichever `lib-assistant` Dialog Presenter is open, the keys
//! that drive it and the floating window that draws its view model. Every rule and every piece of
//! text is the Presenter's; what is the TUI's is the widget mechanics (a key types or backspaces,
//! `←`/`→` step the focused domain's level or Approve changes, ADR-0073).
//!
//! Keys: a key is looked up first in `lib-shell`'s Dialog keymap, so `[keybindings]` moves it (by
//! default `Tab`/`Shift-Tab` move between fields, `Enter` confirms and `Esc` cancels). `j`/`k` step
//! the domain rows while one is focused and type into the Name otherwise, as the Presenter says
//! (`steps_list`). Printable keys and `Backspace` edit the Name; after Create, and after Rotate
//! token's Rotate, `c` copies the token. Change port's printable keys and `Backspace` edit the port. The footer names the keys the Presenter says its Dialog takes.

use crossterm::event::{KeyCode, KeyEvent};
use lib_assistant::presenter::{
    AssistantFormEvent, AssistantFormPresenter, AssistantFormViewModel, AssistantsDialogPresenter,
    ChangePortEvent, ChangePortPresenter, ChangePortViewModel, CreatedView, RevokeAssistantEvent,
    RevokeAssistantPresenter, RotateTokenEvent, RotateTokenPresenter,
};
use lib_assistant::{Access, AssistantsOutcome};
use lib_shell::DialogCommand;
use lib_viper::dialog::{DialogInput, DialogRouter};
use lib_viper::keymap::Keymap;
use lib_viper::presenter::{DialogPresenter as _, Presenter as _};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph, Wrap},
};

use crate::colours::Colours;
use crate::keys::{chord, edited};
use crate::popup::form::{self, POPUP_WIDTH, footer_line, popup_rect};

/// The label column, wide enough for the longest domain name and the Name label with a gap.
const LABEL_WIDTH: u16 = 20;

/// The open Dialog: its Presenter, the form boxed as the larger.
pub enum Dialog {
    Form(Box<AssistantFormPresenter>),
    Revoke(RevokeAssistantPresenter),
    Rotate(RotateTokenPresenter),
    Port(ChangePortPresenter),
}

impl From<AssistantsDialogPresenter> for Dialog {
    /// The View over the Presenter `lib-assistant` built.
    fn from(presenter: AssistantsDialogPresenter) -> Self {
        match presenter {
            AssistantsDialogPresenter::Form(form) => Self::Form(form),
            AssistantsDialogPresenter::Revoke(revoke) => Self::Revoke(revoke),
            AssistantsDialogPresenter::Rotate(rotate) => Self::Rotate(rotate),
            AssistantsDialogPresenter::Port(port) => Self::Port(port),
        }
    }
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
            Self::Rotate(rotate) => {
                let event = match command {
                    Some(DialogCommand::Back) => Some(RotateTokenEvent::Cancel),
                    Some(DialogCommand::Select | DialogCommand::Submit) => {
                        Some(RotateTokenEvent::Confirm)
                    }
                    // `c` copies the new token once it is shown.
                    _ => edited(key).map(|edit| RotateTokenEvent::Input(DialogInput::Text(edit))),
                };
                if let Some(event) = event {
                    rotate.handle(event, router);
                }
            }
            Self::Port(port) => {
                let event = match command {
                    Some(DialogCommand::Back) => Some(ChangePortEvent::Cancel),
                    Some(DialogCommand::Select | DialogCommand::Submit) => {
                        Some(ChangePortEvent::Confirm)
                    }
                    _ => edited(key).map(|edit| ChangePortEvent::Input(DialogInput::Text(edit))),
                };
                if let Some(event) = event {
                    port.handle(event, router);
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
        let (dialog, lines) = match self {
            Self::Form(form) => {
                let view = form.view_model();
                let lines = form_lines(&view, c);
                let mut frame = view.frame;
                // After Create the confirm key is Done.
                if let Some(created) = &view.created {
                    frame.submit.clone_from(&created.done);
                }
                (frame, lines)
            }
            Self::Revoke(revoke) => {
                let view = revoke.view_model();
                let lines = vec![Line::from(view.warning)];
                (view.frame, lines)
            }
            Self::Rotate(rotate) => {
                let view = rotate.view_model();
                let lines = match &view.rotated {
                    Some(rotated) => token_lines(rotated, c),
                    None => vec![Line::from(view.warning)],
                };
                (view.frame, lines)
            }
            Self::Port(port) => {
                let view = port.view_model();
                let lines = port_lines(&view, c);
                (view.frame, lines)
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
        // The submit leads the footer, then the keys the frame lists besides it, as Units does.
        frame.render_widget(
            Paragraph::new(footer_line(&dialog, dialog.legend(keymap), keymap, c)),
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

/// The token step Add assistant shows after Create and Rotate token after Rotate: the Assistant,
/// the address and the whole token, shown once.
fn token_lines(created: &CreatedView, c: &Colours) -> Vec<Line<'static>> {
    vec![
        Line::from(Span::styled(
            created.title.clone(),
            Style::default().add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(created.callout.clone(), c.muted())),
        Line::default(),
        fact(&created.access_label, &created.access, c),
        fact(&created.address_label, &created.address, c),
        Line::from(vec![
            label(&created.token_label, true, c),
            Span::styled(
                created.token.clone(),
                Style::default().add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::default(),
        Line::from(Span::styled(created.shown_once.clone(), c.muted())),
    ]
}

/// Change port (TUI-099): the field, its help or refusal on the dim line under it, then the
/// warning, or the override note while a flag or the environment sets the port.
fn port_lines(view: &ChangePortViewModel, c: &Colours) -> Vec<Line<'static>> {
    let field = if view.overridden.is_some() {
        Line::from(vec![
            label(&view.port.label, false, c),
            Span::styled(
                view.port.text.clone(),
                c.muted().add_modifier(Modifier::DIM),
            ),
        ])
    } else {
        form::text_line(&view.port, LABEL_WIDTH, c)
    };
    let under = match &view.refusal {
        Some(refusal) => Span::styled(format!("\u{25a0} {refusal}"), c.negative()),
        None => Span::styled(view.help.clone(), c.muted()),
    };
    vec![
        field,
        Line::from(under),
        Line::default(),
        Line::from(
            view.overridden
                .clone()
                .unwrap_or_else(|| view.warning.clone()),
        ),
        Line::from(Span::styled(view.footer.clone(), c.muted())),
    ]
}

fn form_lines(view: &AssistantFormViewModel, c: &Colours) -> Vec<Line<'static>> {
    if let Some(created) = &view.created {
        return token_lines(created, c);
    }
    let mut lines = Vec::new();
    lines.push(form::text_line(&view.name, LABEL_WIDTH, c));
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
    form::label(text, focused, LABEL_WIDTH, c)
}

fn fact(name: &str, value: &str, c: &Colours) -> Line<'static> {
    Line::from(vec![label(name, false, c), Span::raw(value.to_owned())])
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use lib_assistant::fake::{
        FakeServer, FixedMint, InMemoryAssistantsFile, RecordingClipboard, RecordingDialogRouter,
        RecordingSwitch,
    };
    use lib_assistant::{AddAssistant, AssistantDraft, AssistantId, AssistantPorts};
    use lib_core::Clock;
    use lib_core::configuration::KeyBindingConfig;
    use lib_mcp::AssistantHosting;
    use lib_viper::dialog::DialogKeys;
    use lib_viper::text_field::TextEdit;
    use ratatui::{Terminal, backend::TestBackend};

    use super::*;
    use crate::units::SAMPLE_DAY;

    /// Ports over an in-memory file keeping Assistant 1, Claude Code.
    fn ports() -> AssistantPorts {
        crate::locale::init_for_tests();
        let file = Rc::new(InMemoryAssistantsFile::default());
        AddAssistant {
            draft: AssistantDraft {
                name: "Claude Code".into(),
                ..AssistantDraft::default()
            },
            today: SAMPLE_DAY,
        }
        .run(&*file, &FixedMint([1; 32]), &FakeServer::default())
        .expect("the in-memory file keeps it");
        AssistantHosting::detached()
            .with_file(file)
            .with_mint(Rc::new(FixedMint([7; 32])))
            .with_server(Rc::new(FakeServer::default()))
            .with_switch(Rc::new(RecordingSwitch::default()))
            .ports(
                Rc::new(RecordingClipboard::default()),
                Clock::fixed(SAMPLE_DAY),
            )
    }

    fn keymap() -> Keymap<DialogCommand> {
        lib_shell::dialog_keymap(&KeyBindingConfig::default())
    }

    fn keys() -> DialogKeys {
        DialogKeys::of(&keymap())
    }

    /// The drawn footer: the row that names the submit on its chord.
    fn footer(dialog: &Dialog, submit: &str) -> String {
        let mut terminal =
            Terminal::new(TestBackend::new(120, 40)).expect("the test backend initialises");
        terminal
            .draw(|frame| {
                let area = frame.area();
                dialog.render(frame, area, &keymap(), &Colours::default());
            })
            .expect("the Dialog draws");
        let buffer = terminal.backend().buffer();
        let width = usize::from(buffer.area.width);
        let rows: Vec<String> = buffer
            .content()
            .chunks(width)
            .map(|row| row.iter().map(ratatui::buffer::Cell::symbol).collect())
            .collect();
        let named = format!("enter {submit}");
        rows.into_iter()
            .find(|row| row.contains(&named))
            .unwrap_or_else(|| panic!("no footer names {named}"))
    }

    fn assert_submit_once(dialog: &Dialog, submit: &str, then: &str) {
        let footer = footer(dialog, submit);
        assert_eq!(footer.matches("enter").count(), 1, "{footer}");
        assert!(footer.contains(then), "{footer}");
    }

    #[test]
    fn each_assistants_dialogs_footer_names_its_submit_once_then_its_frames_keys() {
        let ports = ports();
        let add = AssistantFormPresenter::add(ports.clone(), keys()).expect("the file reads");
        assert_submit_once(
            &Dialog::Form(Box::new(add)),
            "Create",
            "tab next field \u{b7} \u{2190}/\u{2192} level \u{b7} j/k domain \u{b7} esc cancel",
        );

        let edit = AssistantFormPresenter::edit(ports.clone(), AssistantId(1), keys())
            .expect("the Assistant is kept");
        let submit = edit.view_model().frame.submit;
        assert_submit_once(&Dialog::Form(Box::new(edit)), &submit, "esc cancel");

        let revoke = RevokeAssistantPresenter::new(ports.clone(), AssistantId(1), keys())
            .expect("the Assistant is kept");
        assert_submit_once(&Dialog::Revoke(revoke), "Revoke", "esc cancel");

        let rotate = RotateTokenPresenter::new(ports.clone(), AssistantId(1), keys())
            .expect("the Assistant is kept");
        assert_submit_once(&Dialog::Rotate(rotate), "Rotate", "esc cancel");
    }

    #[test]
    fn the_token_steps_footer_names_done_once_then_copy_and_close() {
        let ports = ports();
        let mut router = RecordingDialogRouter::default();

        let mut add = AssistantFormPresenter::add(ports.clone(), keys()).expect("the file reads");
        for typed in "Desk".chars() {
            add.handle(
                AssistantFormEvent::Input(DialogInput::Text(TextEdit::Insert(typed))),
                &mut router,
            );
        }
        add.handle(AssistantFormEvent::Input(DialogInput::Select), &mut router);
        let done = add
            .view_model()
            .created
            .expect("Create shows the token")
            .done;
        assert_submit_once(
            &Dialog::Form(Box::new(add)),
            &done,
            "c copy token \u{b7} esc close",
        );

        let mut rotate = RotateTokenPresenter::new(ports, AssistantId(1), keys())
            .expect("the Assistant is kept");
        rotate.handle(RotateTokenEvent::Confirm, &mut router);
        assert_submit_once(
            &Dialog::Rotate(rotate),
            &done,
            "c copy token \u{b7} esc close",
        );
    }
}
