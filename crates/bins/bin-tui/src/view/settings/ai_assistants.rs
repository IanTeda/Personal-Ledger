//! Settings › AI Assistants (TUI-034, redrawn by #1828): the line pointing to This Ledger ›
//! Permissions, the ASSISTANT ACCESS · MCP SERVER block, the server's status over the device's
//! Assistants, NAME · ADDED, an Override's row naming its file (TUI-102 draws a refused file), and
//! the Add and Revoke assistant Dialogs (TUI-096), Rotate token (TUI-097, TUI-098) and Change port
//! (TUI-099, `:assistants port`). What each Assistant may do is each Ledger's Permission
//! (ADR-0076). Everything here stays on this Client and never syncs. Status is a glyph plus a
//! word, never colour alone (ADR-0034).
//!
//! The page draws `lib-assistant`'s Presenter's view model, hosted by `crate::assistant`'s
//! [`AssistantsHost`], which the Shell holds for the session so the switch and the Assistants
//! survive Settings being rebuilt. Every key but `[`, `]` and `p` is the Presenter's, so `n`, `r`,
//! `x` and `s` act here as on the Desktop, `[keybindings]` overrides included, and a Dialog opened
//! here draws over Settings. It reads no Ledger, so the page is open with none.
//!
//! At X-Large the page docks a detail pane for the selected row, from the same view model.

use std::cell::RefCell;
use std::rc::Rc;

use crossterm::event::KeyEvent;
use lib_assistant::keymap::{REVOKE, ROTATE};
use lib_assistant::presenter::{
    AssistantsPageEvent, AssistantsPageViewModel, Fact, PaneButton, PaneGroup, ServerState,
};
use lib_shell::WindowSize;
use lib_toast::ToastKind;
use lib_viper::keymap::NEW;
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
};

use super::list::{self, Cell, Column, Row, Table, Tone};
use super::pane::{Group, Pane};
use crate::assistant::AssistantsHost;
use crate::colours::Colours;
use crate::msg;
use crate::view::Action;

/// Widths of the ASSISTANT and ADDED columns; an Override's file takes the rest.
const ASSISTANT_WIDTH: u16 = 24;
const ADDED_WIDTH: u16 = 14;

/// The server's state as its row draws it: a glyph beside the words, so it never rests on colour.
const ON_GLYPH: &str = "\u{25cf} ";
const NOT_RUNNING_GLYPH: &str = "\u{25a0} ";
const OFF_GLYPH: &str = "\u{25cb} ";

pub(super) struct AiAssistantsPage {
    host: Rc<RefCell<AssistantsHost>>,
}

impl AiAssistantsPage {
    pub(super) fn new(host: Rc<RefCell<AssistantsHost>>) -> Self {
        Self { host }
    }

    pub(super) fn dialog_open(&self) -> bool {
        self.host.borrow().dialog_open()
    }

    pub(super) fn render_dialog(&self, frame: &mut Frame<'_>, area: Rect, c: &Colours) {
        self.host.borrow().render_dialog(frame, area, c);
    }

    pub(super) fn take_toasts(&mut self) -> Vec<(ToastKind, String)> {
        self.host.borrow_mut().take_toasts()
    }

    fn view(&self) -> AssistantsPageViewModel {
        self.host.borrow().view_model()
    }
}

/// The server's status as a cell.
fn status_cell(view: &AssistantsPageViewModel) -> Cell {
    let server = &view.server;
    match server.state {
        ServerState::On => Cell::tone(format!("{ON_GLYPH}{}", server.status), Tone::Accent),
        ServerState::NotRunning => Cell::tone(
            format!("{NOT_RUNNING_GLYPH}{}", server.status),
            Tone::Negative,
        ),
        ServerState::Off => Cell::muted(format!("{OFF_GLYPH}{}", server.status)),
    }
}

impl list::Page for AiAssistantsPage {
    /// Every key the Presenter's keymap binds, and the Dialog's while one is open; `None` leaves
    /// the rest to Settings.
    fn handle_key(&mut self, key: KeyEvent) -> Option<Action> {
        self.host.borrow_mut().handle_key(key)
    }

    fn scope_note(&self) -> String {
        msg::tui_settings_scope_ai_assistants_counts(
            i64::try_from(self.view().rows.len()).unwrap_or(i64::MAX),
        )
    }

    fn hints(&self) -> Vec<(String, String)> {
        self.view()
            .hints
            .into_iter()
            .map(|hint| (hint.chord, hint.action))
            .collect()
    }

    fn render(&self, frame: &mut Frame<'_>, area: Rect, focused: bool, _pane: bool, c: &Colours) {
        let view = self.view();
        let table = Table {
            heading: view.server.heading.clone(),
            add: Vec::new(),
            columns: vec![
                Column::left(
                    view.column_name.clone(),
                    Constraint::Length(ASSISTANT_WIDTH),
                ),
                Column::left(view.column_added.clone(), Constraint::Length(ADDED_WIDTH)),
                Column::left(String::new(), Constraint::Min(0)),
            ],
            rows: view
                .rows
                .iter()
                .map(|row| Row::Item {
                    cells: vec![
                        Cell::plain(row.name.clone()),
                        Cell::muted(row.added.clone()),
                        // An Override names its file; `r` and `x` on it say why they are refused.
                        row.overridden
                            .clone()
                            .map_or_else(|| Cell::muted(String::new()), Cell::muted),
                    ],
                    selected: view.selected.as_ref() == Some(&row.key),
                    dim: false,
                })
                .collect(),
        };
        // The MCP server's facts, drawn between the block's rule and its Assistants. A refused
        // file's reason names its `chmod`, too long for a cell, so it wraps under the table.
        let refused = (!view.add_available)
            .then(|| view.server.reason.clone())
            .flatten();
        let mut lead = vec![(view.server.label.clone(), status_cell(&view))];
        for note in [
            if refused.is_some() {
                &None
            } else {
                &view.server.reason
            },
            &view.server.no_ledger,
            &view.server.server_overridden,
        ]
        .into_iter()
        .flatten()
        {
            lead.push((String::new(), Cell::muted(note.clone())));
        }
        let server = &view.server;
        lead.extend([
            (
                server.reachable_label.clone(),
                Cell::plain(server.reachable.clone()),
            ),
            (String::new(), Cell::muted(server.reachable_note.clone())),
            (server.port_label.clone(), Cell::plain(server.port.clone())),
            (
                server.address_label.clone(),
                Cell::plain(server.address.clone()),
            ),
        ]);
        let note = refused
            .clone()
            .or_else(|| view.load_error.clone())
            .map(|text| (text, true))
            .or_else(|| view.empty.clone().map(|text| (text, false)));
        let [link_area, table_area, note_area, _, footnote] = Layout::vertical([
            Constraint::Length(2),
            Constraint::Length(table.height_with(lead.len())),
            Constraint::Length(if note.is_some() { 3 } else { 0 }),
            Constraint::Min(0),
            Constraint::Length(2),
        ])
        .areas(area);
        // The line pointing to This Ledger › Permissions, under the page's heading (#1828).
        let link = &view.permissions_link;
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::raw(format!("{} ", link.lead)),
                Span::styled(format!("{} ", link.link), c.accent()),
                Span::styled(link.command.clone(), c.muted()),
            ]))
            .wrap(Wrap { trim: false }),
            link_area,
        );
        table.render_with(&lead, frame, table_area, focused, c);
        if let Some((text, error)) = note {
            let style = if error { c.negative() } else { c.muted() };
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(text, style))).wrap(Wrap { trim: false }),
                note_area,
            );
        }
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(view.footnote, c.muted())))
                .wrap(Wrap { trim: false }),
            footnote,
        );
    }

    fn pane(&self) -> Pane {
        let host = self.host.borrow();
        let Some(pane) = host.view_model().pane else {
            return Pane::default();
        };
        let keys = |buttons: &[PaneButton]| -> Vec<(String, String)> {
            buttons
                .iter()
                .filter_map(|button| {
                    let command = match button.event {
                        AssistantsPageEvent::RotateRow(_) => ROTATE,
                        AssistantsPageEvent::RevokeRow(_) => REVOKE,
                        AssistantsPageEvent::New => NEW,
                        _ => return None,
                    };
                    let chord = host.keymap().chord(command).filter(|c| !c.is_empty())?;
                    Some((chord.to_string(), button.label.clone()))
                })
                .collect()
        };
        let facts = |mut group: Group, facts: &[Fact]| {
            for fact in facts {
                group = group.fact(fact.label.clone(), fact.value.clone());
            }
            group
        };
        let groups = pane
            .groups
            .iter()
            .map(|group| match group {
                PaneGroup::Assistant(group) => facts(
                    Group::new(group.heading.clone())
                        .title(group.title.clone())
                        .meta(group.meta.clone()),
                    &group.facts,
                )
                .note(group.permissions.clone())
                .keys(keys(&group.buttons)),
                PaneGroup::Server(group) => facts(Group::new(group.heading.clone()), &group.facts)
                    .keys(keys(&group.buttons)),
                PaneGroup::Activity(group) => group
                    .lines
                    .iter()
                    .fold(Group::new(group.heading.clone()), |out, line| {
                        out.line(super::pane::Line::Timed(
                            line.time.clone(),
                            line.text.clone(),
                        ))
                    })
                    .note(group.note.clone()),
            })
            .collect();
        // ACTIVITY is the Presenter's, so the pane adds none of its own.
        Pane {
            groups,
            activity: false,
        }
    }

    fn set_window_size(&mut self, size: WindowSize) {
        self.host.borrow_mut().set_window_size(size);
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use crossterm::event::{KeyCode, KeyModifiers};
    use lib_assistant::fake::{
        FakeServer, FixedMint, InMemoryAssistantsFile, RecordingClipboard, RecordingSwitch,
    };
    use lib_assistant::{
        Assistant, AssistantSource, AssistantsFile as _, Reason, Refusal, RefusedFile, TokenHash,
    };
    use lib_core::configuration::KeyBindingConfig;

    use super::*;
    use crate::view::View;
    use crate::view::settings::tests::{render_at, render_dialog_at};
    use crate::view::settings::{SettingsPage, SettingsView};
    use lib_mcp::AssistantHosting;
    use lib_shell::WindowSize;

    /// The fakes behind a hosted page, for a test to read back.
    struct Fakes {
        file: Rc<InMemoryAssistantsFile>,
        server: Rc<FakeServer>,
        switch: Rc<RecordingSwitch>,
        clipboard: Rc<RecordingClipboard>,
        host: Rc<RefCell<AssistantsHost>>,
    }

    fn day() -> lib_core::Date {
        lib_core::Date::ymd(2026, 12, 7)
    }

    fn kept(name: &str) -> Assistant {
        Assistant {
            name: name.to_string(),
            token_sha256: TokenHash::from_hex(&"ab".repeat(32)).expect("a SHA-256"),
            created: lib_core::Date::ymd(2026, 9, 12),
            source: AssistantSource::User,
            log_access: false,
        }
    }

    /// An Assistant a system file sets, which the user's file can't change.
    fn overriding(name: &str) -> Assistant {
        Assistant {
            source: AssistantSource::Override("/etc/personal-ledger/personal-ledger.conf".into()),
            ..kept(name)
        }
    }

    fn fakes(assistants: Vec<Assistant>, enabled: bool) -> Fakes {
        crate::locale::init_for_tests();
        let file = Rc::new(InMemoryAssistantsFile::holding(assistants));
        let server = Rc::new(FakeServer::default());
        let switch = Rc::new(RecordingSwitch::default());
        let clipboard = Rc::new(RecordingClipboard::default());
        let clock = lib_core::Clock::fixed(day());
        // The bound tools, so the page lists the real domains; no write reaches this page.
        let (_writes, calls) = lib_mcp::write_channel();
        let hosting = AssistantHosting::detached()
            .with_file(file.clone())
            .with_mint(Rc::new(FixedMint([7; 32])))
            .with_server(server.clone())
            .with_writes(
                calls,
                std::sync::Arc::new(lib_database::AssistantTools::bound(clock.clone())),
            )
            .with_switch(switch.clone())
            .with_enabled(enabled);
        let host = Rc::new(RefCell::new(AssistantsHost::new(
            hosting,
            clipboard.clone(),
            clock,
            &KeyBindingConfig::default(),
            lib_assistant::presenter::LedgerState::Open,
        )));
        Fakes {
            file,
            server,
            switch,
            clipboard,
            host,
        }
    }

    fn page(fakes: &Fakes) -> SettingsView {
        let mut view = SettingsView::new().with_assistants(fakes.host.clone());
        view.update(&Action::OpenSettingsPage(SettingsPage::AiAssistants));
        view
    }

    fn press(view: &mut SettingsView, code: KeyCode) {
        view.handle_key(KeyEvent::new(code, KeyModifiers::NONE));
    }

    fn type_text(view: &mut SettingsView, text: &str) {
        for ch in text.chars() {
            press(view, KeyCode::Char(ch));
        }
    }

    fn names(fakes: &Fakes) -> Vec<String> {
        fakes
            .file
            .read()
            .expect("the file reads")
            .assistants
            .into_iter()
            .map(|assistant| assistant.name)
            .collect()
    }

    #[test]
    fn the_page_draws_the_presenters_server_and_assistants_with_no_fixture() {
        let fakes = fakes(vec![kept("Claude Code")], true);
        fakes.host.borrow_mut().bring_up();

        let text = render_at(&page(&fakes), 96, 30);

        for needle in [
            "Settings › AI assistants",
            "this device · 1 assistant",
            "● On",
            "Reachable from",
            "This device only",
            "Assistants on this computer can connect; nothing on your network can.",
            "Port",
            "7421",
            "http://127.0.0.1:7421/mcp",
            "Claude Code",
        ] {
            assert!(text.contains(needle), "{needle} missing:\n{text}");
        }
        for gone in ["Claude Desktop", "model providers", "keychain"] {
            assert!(!text.contains(gone), "{gone} still shows:\n{text}");
        }
    }

    #[test]
    fn l_is_not_yet_built_and_sets_no_log_access_as_the_tui_captures_no_log() {
        let fakes = fakes(vec![kept("Claude Code")], false);
        let mut view = page(&fakes);

        let action = view.handle_key(KeyEvent::new(KeyCode::Char('L'), KeyModifiers::SHIFT));

        assert_eq!(action, Some(Action::NotYetBuilt("assistants log")));
        assert!(!fakes.file.read().expect("reads").assistants[0].log_access);
        assert_eq!(fakes.file.writes(), 0);
    }

    #[test]
    fn an_assistant_with_log_access_shows_no_log_access_row_in_the_pane() {
        let logging = Assistant {
            log_access: true,
            ..kept("Claude Code")
        };
        let fakes = fakes(vec![logging], false);

        let text = render_at(&page(&fakes), 160, 40);

        assert!(text.contains("Claude Code"), "{text}");
        assert!(!text.contains("Log access"), "{text}");
    }

    #[test]
    fn the_tui_hands_the_hosting_no_device_toolbox_so_read_log_is_never_listed() {
        let config = lib_config::Config::default();
        let tools = std::sync::Arc::new(lib_database::AssistantTools::bound(
            lib_core::Clock::fixed(day()),
        ));
        let ports = crate::assistant::hosting(&config, None, tools).ports(
            Rc::new(RecordingClipboard::default()),
            lib_core::Clock::fixed(day()),
        );
        assert!(!ports.device.serves_log());
        assert_eq!(ports.device, lib_assistant::DeviceOffering::default());
    }

    #[test]
    fn with_none_kept_the_page_says_how_to_add_one() {
        let text = render_at(&page(&fakes(Vec::new(), false)), 96, 30);

        assert!(text.contains("○ Off"), "{text}");
        assert!(text.contains("this device · 0 assistants"), "{text}");
        assert!(text.contains("Press n"), "{text}");
    }

    #[test]
    fn s_switches_the_server_on_and_off_through_the_switch_and_the_server() {
        let fakes = fakes(vec![kept("Claude Code")], false);
        let mut view = page(&fakes);

        press(&mut view, KeyCode::Char('s'));
        assert_eq!(fakes.switch.written(), [true]);
        assert!(render_at(&view, 96, 30).contains("● On"));
        assert!(
            fakes
                .server
                .handed()
                .last()
                .is_some_and(|handed| handed.len() == 1)
        );

        press(&mut view, KeyCode::Char('s'));
        assert_eq!(fakes.switch.written(), [true, false]);
        assert!(render_at(&view, 96, 30).contains("○ Off"));
    }

    #[test]
    fn an_overridden_switch_shows_the_note_and_s_writes_nothing() {
        let fakes = fakes(Vec::new(), false);
        fakes
            .switch
            .override_enabled("PERSONAL_LEDGER_AI_ASSISTANTS__ENABLED");
        let mut view = page(&fakes);

        press(&mut view, KeyCode::Char('s'));

        assert!(fakes.switch.written().is_empty());
        let text = render_at(&view, 120, 30);
        assert!(
            text.contains("PERSONAL_LEDGER_AI_ASSISTANTS__ENABLED sets"),
            "{text}"
        );
        assert!(text.contains("○ Off"), "{text}");
        let toasts = fakes.host.borrow_mut().take_toasts();
        assert!(
            toasts.iter().any(|(kind, text)| *kind == ToastKind::Info
                && text.contains("PERSONAL_LEDGER_AI_ASSISTANTS__ENABLED")),
            "{toasts:?}"
        );
    }

    #[test]
    fn a_port_in_use_is_not_running_with_its_reason() {
        let fakes = fakes(Vec::new(), false);
        fakes.server.answer(Some(Reason::AddrInUse));
        let mut view = page(&fakes);

        press(&mut view, KeyCode::Char('s'));

        let text = render_at(&view, 96, 30);
        assert!(text.contains("■ Not running"), "{text}");
        assert!(text.contains("7421"), "{text}");
    }

    #[test]
    fn at_launch_a_failed_start_raises_an_error_toast() {
        let fakes = fakes(Vec::new(), true);
        fakes.server.answer(Some(Reason::AddrInUse));

        fakes.host.borrow_mut().bring_up();

        let toasts = fakes.host.borrow_mut().take_toasts();
        assert!(
            toasts.iter().any(|(kind, _)| *kind == ToastKind::Error),
            "{toasts:?}"
        );
    }

    #[test]
    fn n_opens_add_whose_create_keeps_the_assistant_and_shows_its_token_once() {
        let fakes = fakes(Vec::new(), true);
        let mut view = page(&fakes);

        press(&mut view, KeyCode::Char('n'));
        assert!(view.dialog_open());
        // The Name is the only field, so `j` and `k` type into it.
        type_text(&mut view, "Claude Code");
        let form = render_dialog_at(&view, 96, 30);
        assert!(form.contains("Claude Code"), "{form}");
        for gone in ["Read & write", "Approve changes"] {
            assert!(
                !form.contains(gone),
                "{gone} is set on Permissions now:\n{form}"
            );
        }
        press(&mut view, KeyCode::Enter);

        assert_eq!(names(&fakes), ["Claude Code"]);
        let created = render_dialog_at(&view, 96, 30);
        assert!(created.contains("plk_"), "the token shows once:\n{created}");
        assert!(created.contains("http://127.0.0.1:7421/mcp"), "{created}");

        press(&mut view, KeyCode::Char('c'));
        assert_eq!(fakes.clipboard.copied().len(), 1);
        press(&mut view, KeyCode::Enter);
        assert!(!view.dialog_open());
        let after = render_at(&view, 96, 30);
        assert!(after.contains("Claude Code"), "{after}");
        assert!(!after.contains("plk_"), "the token is gone:\n{after}");
    }

    #[test]
    fn an_override_names_its_file_and_r_and_x_refuse_it_with_an_info_toast() {
        let fakes = fakes(vec![overriding("Claude Code")], false);
        let mut view = page(&fakes);

        let text = render_at(&view, 240, 30);
        assert!(
            text.contains("set by /etc/personal-ledger/personal-ledger.conf"),
            "{text}"
        );

        for key in ['r', 'x'] {
            press(&mut view, KeyCode::Char(key));
            assert!(!view.dialog_open(), "{key} opens nothing for an Override");
            let toasts = view.take_toasts();
            assert!(
                toasts.iter().any(|(kind, text)| *kind == ToastKind::Info
                    && text.contains("/etc/personal-ledger/personal-ledger.conf")),
                "{key}: {toasts:?}"
            );
        }
        assert_eq!(names(&fakes), ["Claude Code"]);
        assert_eq!(fakes.file.writes(), 0);
    }

    #[test]
    fn x_revokes_the_selected_assistant_and_e_edits_nothing() {
        let fakes = fakes(vec![kept("Claude Code"), kept("Claude Desktop")], false);
        let mut view = page(&fakes);

        press(&mut view, KeyCode::Char('e'));
        assert!(!view.dialog_open(), "there is no Edit assistant");

        press(&mut view, KeyCode::Char('j'));
        press(&mut view, KeyCode::Char('x'));
        assert!(view.dialog_open());
        assert!(render_dialog_at(&view, 96, 30).contains("Claude Desktop"));
        press(&mut view, KeyCode::Enter);
        assert_eq!(names(&fakes), ["Claude Code"]);
        assert!(
            fakes
                .server
                .handed()
                .last()
                .is_some_and(|handed| handed.len() == 1),
            "the server was handed the rest"
        );
    }

    #[test]
    fn r_rotates_the_selected_assistants_token_keeping_the_rest_and_shows_it_once() {
        let fakes = fakes(vec![kept("Claude Code"), kept("Claude Desktop")], false);
        let mut view = page(&fakes);
        let before = fakes.file.read().expect("reads");

        press(&mut view, KeyCode::Char('r'));
        assert!(view.dialog_open());
        let confirm = render_dialog_at(&view, 96, 30);
        assert!(
            confirm.contains("Rotate token for Claude Code?"),
            "{confirm}"
        );
        press(&mut view, KeyCode::Esc);
        assert!(!view.dialog_open());
        assert_eq!(
            fakes.file.read().as_ref(),
            Ok(&before),
            "Esc writes nothing"
        );

        press(&mut view, KeyCode::Char('r'));
        press(&mut view, KeyCode::Enter);
        let rotated = render_dialog_at(&view, 96, 30);
        assert!(
            rotated.contains("plk_"),
            "the new token shows once:\n{rotated}"
        );
        assert!(rotated.contains("http://127.0.0.1:7421/mcp"), "{rotated}");
        let after = fakes.file.read().expect("reads").assistants;
        let before = before.assistants;
        assert_ne!(after[0].token_sha256, before[0].token_sha256);
        assert_eq!(
            Assistant {
                token_sha256: before[0].token_sha256.clone(),
                ..after[0].clone()
            },
            before[0],
            "only the hash changes"
        );
        assert_eq!(after[1], before[1]);

        press(&mut view, KeyCode::Char('c'));
        assert_eq!(fakes.clipboard.copied().len(), 1);
        assert!(fakes.clipboard.copied()[0].starts_with("plk_"));
        press(&mut view, KeyCode::Enter);
        assert!(!view.dialog_open());
        assert!(
            view.take_toasts().contains(&(
                ToastKind::Info,
                "Rotated the token for Claude Code".to_string()
            )),
            "Done raises the Info Toast"
        );
        let page = render_at(&view, 96, 30);
        assert!(!page.contains("plk_"), "the token is gone:\n{page}");
    }

    #[test]
    fn assistants_port_opens_change_port_whose_enter_moves_the_server_or_says_why_not() {
        let fakes = fakes(vec![kept("Claude Code")], true);
        fakes.host.borrow_mut().bring_up();
        let mut view = page(&fakes);

        fakes
            .host
            .borrow_mut()
            .send(AssistantsPageEvent::ChangePort);
        assert!(view.dialog_open());
        let opened = render_dialog_at(&view, 96, 30);
        for needle in ["Change port", "7421", "A whole number from 1024 to 65535"] {
            assert!(opened.contains(needle), "{needle} missing:\n{opened}");
        }

        fakes.server.answer(Some(Reason::AddrInUse));
        press(&mut view, KeyCode::Backspace);
        type_text(&mut view, "2");
        press(&mut view, KeyCode::Enter);
        assert!(view.dialog_open(), "a port in use keeps the overlay open");
        let refused = render_dialog_at(&view, 96, 30);
        assert!(
            refused.contains("Port 7422 is in use by another program."),
            "{refused}"
        );
        assert!(fakes.switch.ports().is_empty(), "nothing is written");

        fakes.server.answer(None);
        press(&mut view, KeyCode::Enter);
        assert!(!view.dialog_open());
        assert_eq!(fakes.switch.ports(), [7422]);
        assert_eq!(
            lib_assistant::AssistantServer::status(&*fakes.server),
            lib_assistant::ServerStatus::On { port: 7422 }
        );
        assert!(
            view.take_toasts().contains(&(
                ToastKind::Success,
                "Moved the server to port 7422. Update each Assistant's address to \
                 http://127.0.0.1:7422/mcp."
                    .to_string()
            )),
            "Save raises the Success Toast"
        );
        let page = render_at(&view, 96, 30);
        assert!(page.contains("http://127.0.0.1:7422/mcp"), "{page}");
    }

    #[test]
    fn an_overridden_port_shows_the_note_and_enter_writes_nothing() {
        let fakes = fakes(Vec::new(), false);
        fakes
            .switch
            .override_port("PERSONAL_LEDGER_AI_ASSISTANTS__PORT");
        let mut view = page(&fakes);

        fakes
            .host
            .borrow_mut()
            .send(AssistantsPageEvent::ChangePort);
        type_text(&mut view, "9");
        press(&mut view, KeyCode::Enter);

        assert!(view.dialog_open());
        let overlay = render_dialog_at(&view, 120, 30);
        assert!(
            overlay.contains("PERSONAL_LEDGER_AI_ASSISTANTS__PORT sets 7421"),
            "{overlay}"
        );
        assert!(fakes.switch.ports().is_empty());
        press(&mut view, KeyCode::Esc);
        assert!(!view.dialog_open());
    }

    #[test]
    fn esc_cancels_a_dialog_first_and_then_steps_back_to_the_index() {
        let fakes = fakes(vec![kept("Claude Code")], false);
        let mut view = page(&fakes);

        press(&mut view, KeyCode::Char('x'));
        assert!(view.dialog_open());
        press(&mut view, KeyCode::Esc);
        assert!(!view.dialog_open());
        assert_eq!(names(&fakes), ["Claude Code"]);
        assert!(view.back(), "the page steps back to the index");
    }

    #[test]
    fn a_refused_file_costs_its_assistants_makes_add_unavailable_and_says_why() {
        let fakes = fakes(vec![kept("Claude Code")], true);
        fakes.file.refuse_files(vec![RefusedFile {
            path: "/home/me/.config/personal-ledger/personal-ledger.conf".into(),
            refusal: Refusal::NotRestricted {
                file: true,
                folder: false,
            },
        }]);
        fakes.host.borrow_mut().bring_up();
        let mut view = page(&fakes);

        let toasts = fakes.host.borrow_mut().take_toasts();
        assert!(
            toasts
                .iter()
                .any(|(kind, text)| *kind == ToastKind::Error
                    && text.contains("is open to other users")),
            "{toasts:?}"
        );
        assert!(
            fakes.server.handed().is_empty(),
            "a refused file keeps the server off"
        );
        let text = render_at(&view, 240, 30);
        assert!(
            text.contains("chmod 600 /home/me/.config/personal-ledger/personal-ledger.conf"),
            "the reason names the fix:\n{text}"
        );

        press(&mut view, KeyCode::Char('n'));
        assert!(!view.dialog_open());
    }

    #[test]
    fn the_hint_bar_is_the_presenters_legend() {
        use list::Page as _;

        let fakes = fakes(Vec::new(), false);
        let page = AiAssistantsPage::new(fakes.host.clone());
        let hints = page.hints();

        assert_eq!(
            hints
                .iter()
                .map(|(chord, _)| chord.as_str())
                .collect::<Vec<_>>(),
            ["j/k", "n", "r", "x", "s"]
        );
    }

    fn at(view: &mut SettingsView, width: u16) -> String {
        view.set_window_size(WindowSize::from_columns(width));
        render_at(view, width, 40).to_uppercase()
    }

    #[test]
    fn at_x_large_the_pane_draws_the_presenters_groups_and_a_revoke_lands_in_activity() {
        let fakes = fakes(vec![kept("Claude Code"), kept("Claude Desktop")], false);
        let mut view = page(&fakes);

        let text = at(&mut view, 220);
        for needle in ["ASSISTANT", "PERMISSIONS", "ACTIVITY", "CLAUDE CODE"] {
            assert!(text.contains(needle), "{needle} in the pane:\n{text}");
        }

        press(&mut view, KeyCode::Char('x'));
        press(&mut view, KeyCode::Enter);
        assert_eq!(names(&fakes), ["Claude Desktop"]);
        assert!(
            view.take_toasts().is_empty(),
            "docked, the outcome goes to ACTIVITY, not a Toast"
        );
        let text = at(&mut view, 220);
        assert!(
            text.contains("REVOKED CLAUDE CODE"),
            "ACTIVITY lists the revoke:\n{text}"
        );
    }

    #[test]
    fn with_no_assistants_the_pane_draws_server_and_below_x_large_there_is_no_pane() {
        let fakes = fakes(Vec::new(), false);
        let mut view = page(&fakes);
        assert!(at(&mut view, 220).contains("SERVER"));

        let fakes = self::fakes(vec![kept("Claude Code")], false);
        let mut view = page(&fakes);
        let text = at(&mut view, 120);
        assert!(!text.contains("ACTIVITY"), "no pane below X-Large:\n{text}");
        press(&mut view, KeyCode::Char('x'));
        press(&mut view, KeyCode::Enter);
        assert_eq!(
            view.take_toasts().len(),
            1,
            "below X-Large the outcome is a Toast"
        );
    }
}
