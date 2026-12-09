//! The Add assistant Dialog (16y·new, 16y): its one field, the name, then the token shown once.
//!
//! - The name is required, trimmed, and unique on the device ignoring case, checked live. It is
//!   the Assistant's identity and fixed once added: a rename is Revoke and Add (ADR-0076).
//! - Add grants nothing: what the Assistant may do is each Ledger's Assistant Permission, which
//!   the token step points to (Settings › Permissions).
//! - Add writes on Create, then shows the address and the whole token once, with `c` to copy it.
//!   Closing it any way, `Esc` included, drops the token for good: the Dialog closes with the
//!   Added outcome either way, since the Assistant is already kept.
//!
//! Every Add hands the server the Assistants afresh.

use lib_toast::{Notice, ToastKind};
use lib_viper::dialog::{DialogInput, DialogKeys, DialogRouter};
use lib_viper::keymap::BACK;
use lib_viper::presenter::{DialogPresenter, Presenter};
use lib_viper::text_field::TextField;
use lib_viper::view::{DialogFrame, DialogHint, Hint, TextFieldView};

use super::refusal_text;
use super::token_step::{TokenAction, TokenStep};
use crate::interactor::AddAssistant;
use crate::protocols::{AssistantChange, AssistantPorts, AssistantsOutcome};
use crate::{msg, name_key};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssistantFormEvent {
    /// A Dialog command or typed key, read for the name. After Create, `c` copies the token and
    /// `select` closes.
    Input(DialogInput),
    /// The Copy token button, after Create.
    CopyToken,
    /// Create on the form; Done after Create.
    Confirm,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantFormViewModel {
    pub frame: DialogFrame,
    pub name: TextFieldView,
    /// Under the field: what the name is for, and that it can't be changed later.
    pub name_help: String,
    /// The name's problem, checked live: a name another Assistant has.
    pub name_error: Option<String>,
    /// That what it may do is set per Ledger, on Settings › Permissions, once it is added.
    pub callout: String,
    /// Why the last confirm was refused.
    pub refusal: Option<String>,
    /// After Create: the connection details, shown this once.
    pub created: Option<CreatedView>,
    /// The status line's legend while the Dialog is open.
    pub hints: Vec<Hint>,
}

/// Add assistant after Create (16y), and Rotate token after Rotate (16y·rotated).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatedView {
    pub title: String,
    pub name: String,
    pub address_label: String,
    /// The MCP server's loopback address, on the port start-up read.
    pub address: String,
    pub token_label: String,
    /// The whole token, shown this once.
    pub token: String,
    pub copy: String,
    pub copy_token: String,
    pub done: String,
    pub shown_once: String,
    /// The step's footer: Add's says where the Assistant now appears, Rotate token's where to
    /// paste the new token.
    pub callout: String,
    /// Add's last line, over a rule: where to set what the Assistant may do on the Open Ledger
    /// (16y). `None` for Rotate token, which changes no Permission.
    pub permissions: Option<String>,
}

pub struct AssistantFormPresenter {
    ports: AssistantPorts,
    keys: DialogKeys,
    /// The Open Ledger's name, which the token step names, `None` with none open.
    ledger: Option<String>,
    /// Every Assistant's name on the device, by [`name_key`], for the uniqueness check.
    others: Vec<String>,
    name: TextField,
    refusal: Option<String>,
    /// After Create, the token shown once.
    created: TokenStep,
}

impl AssistantFormPresenter {
    /// A fresh Add form, showing the server's port in the address after Create and pointing to the
    /// Permissions of `ledger`, the Open Ledger's name; `keys` are the Dialog keymap's chords,
    /// which its hints show. `None` while the configuration files won't read or one is refused,
    /// when Add is Unavailable.
    pub fn add(ports: AssistantPorts, ledger: Option<String>, keys: DialogKeys) -> Option<Self> {
        let device = ports.file.read().ok()?;
        if !device.refused.is_empty() {
            return None;
        }
        let others = device
            .assistants
            .iter()
            .map(|kept| name_key(&kept.name))
            .collect();
        Some(Self {
            created: TokenStep::new(&ports),
            ports,
            keys,
            ledger,
            others,
            name: TextField::single_line(""),
            refusal: None,
        })
    }
}

impl Presenter for AssistantFormPresenter {
    type Event = AssistantFormEvent;
    type ViewModel = AssistantFormViewModel;
    type Router<'r> = dyn DialogRouter<AssistantsOutcome> + 'r;

    fn handle(&mut self, event: AssistantFormEvent, router: &mut Self::Router<'_>) {
        if self.created.is_shown() {
            return self.handle_created(event, router);
        }
        match event {
            AssistantFormEvent::Input(input) => match input {
                DialogInput::Select | DialogInput::Submit => self.save(router),
                DialogInput::Text(edit) => {
                    self.name.edit(edit);
                    self.refusal = None;
                }
                DialogInput::NextField
                | DialogInput::PreviousField
                | DialogInput::SelectNext
                | DialogInput::SelectPrevious
                | DialogInput::Left
                | DialogInput::Right => {}
            },
            AssistantFormEvent::CopyToken => {}
            AssistantFormEvent::Confirm => self.save(router),
            AssistantFormEvent::Cancel => router.close(None),
        }
    }

    fn view_model(&self) -> AssistantFormViewModel {
        AssistantFormViewModel {
            frame: DialogFrame {
                title: msg::assistant_add_title(),
                submit: msg::assistant_add_submit(),
                can_confirm: self.can_confirm(),
                destructive: false,
                hints: self.frame_hints(),
            },
            name: self.name_view(),
            name_help: msg::assistant_name_help(),
            name_error: self
                .name_taken()
                .then(|| msg::assistant_name_taken(&self.typed_name())),
            callout: msg::assistant_add_callout(),
            refusal: self.refusal.clone(),
            created: self
                .created
                .view(
                    |assistant| msg::assistant_created_title(&assistant.name),
                    |_| msg::assistant_created_callout(),
                )
                .map(|created| CreatedView {
                    permissions: Some(match &self.ledger {
                        Some(ledger) => msg::assistant_created_permissions(&created.name, ledger),
                        None => msg::assistant_created_permissions_no_ledger(&created.name),
                    }),
                    ..created
                }),
            hints: self.hints(),
        }
    }
}

impl DialogPresenter for AssistantFormPresenter {
    type Outcome = AssistantsOutcome;

    fn input_event(input: DialogInput) -> AssistantFormEvent {
        AssistantFormEvent::Input(input)
    }

    fn confirm_event() -> AssistantFormEvent {
        AssistantFormEvent::Confirm
    }

    fn cancel_event() -> AssistantFormEvent {
        AssistantFormEvent::Cancel
    }

    /// A named form whose name no other Assistant has; Done, after Create.
    fn can_confirm(&self) -> bool {
        self.created.is_shown() || (!self.typed_name().is_empty() && !self.name_taken())
    }

    fn text_field(&self) -> Option<TextFieldView> {
        (!self.created.is_shown()).then(|| self.name_view())
    }
}

impl AssistantFormPresenter {
    fn name_view(&self) -> TextFieldView {
        self.name.view(
            msg::assistant_field_name(),
            msg::assistant_name_placeholder(),
            true,
        )
    }

    /// The name as it would be kept: one line, its runs of whitespace one space.
    fn typed_name(&self) -> String {
        self.name
            .text()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Whether the name, as it would be kept, is another Assistant's, trimmed and case-folded.
    fn name_taken(&self) -> bool {
        let name = name_key(&self.typed_name());
        !name.is_empty() && self.others.contains(&name)
    }

    /// Adds through the Interactor, which hands the server the Assistants, and stays open on the
    /// token. A refusal stays on the form, as an Error Toast too.
    fn save(&mut self, router: &mut dyn DialogRouter<AssistantsOutcome>) {
        if !self.can_confirm() {
            return;
        }
        let added = AddAssistant {
            name: self.name.text().to_owned(),
            today: self.ports.clock.today(),
        }
        .run(&*self.ports.file, &*self.ports.mint, &*self.ports.server);
        match added {
            // What it did lands as the Dialog closes: the page Toasts it, or puts it in ACTIVITY.
            Ok(added) => self.created.show(added.assistant, added.token),
            Err(refusal) => {
                let text = refusal_text(&refusal, &self.typed_name());
                router.notify(Notice::Toast(ToastKind::Error, text.clone()));
                self.refusal = Some(text);
            }
        }
    }

    /// After Create: `c` or Copy token copies it; anything that closes drops it first.
    fn handle_created(
        &mut self,
        event: AssistantFormEvent,
        router: &mut dyn DialogRouter<AssistantsOutcome>,
    ) {
        let action = match event {
            AssistantFormEvent::CopyToken => TokenAction::Copy,
            AssistantFormEvent::Confirm | AssistantFormEvent::Cancel => TokenAction::Close,
            AssistantFormEvent::Input(input) => TokenAction::of_input(&input),
        };
        if let Some(assistant) = self.created.handle(action, router) {
            router.close(Some(AssistantsOutcome::Assistant {
                change: AssistantChange::Added,
                name: assistant.name,
            }));
        }
    }

    /// The form's keys besides its submit (16y·new): cancel; after Create, copy the token and
    /// close.
    fn frame_hints(&self) -> Vec<DialogHint> {
        if self.created.is_shown() {
            return TokenStep::frame_hints();
        }
        vec![DialogHint::new(
            &[BACK],
            lib_locale::msg::dialog_hint_cancel(),
        )]
    }

    /// The status line: confirm, then the frame's keys; after Create, the token step's keys alone.
    fn hints(&self) -> Vec<Hint> {
        if self.created.is_shown() {
            return TokenStep::hints(&self.keys);
        }
        self.keys
            .status_legend(lib_locale::msg::dialog_hint_confirm(), &self.frame_hints())
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{Fakes, dialog_keys, fakes};
    use lib_viper::text_field::TextEdit;

    use super::*;
    use crate::fake::{FixedMint, RecordingDialogRouter};
    use crate::interactor::test_support::{day, kept, overriding};
    use crate::protocols::{AssistantsFile as _, TokenMint as _};
    use crate::{Assistant, AssistantSource, Error, Refusal, RefusedFile, TokenHash};

    struct Dialog {
        presenter: AssistantFormPresenter,
        router: RecordingDialogRouter,
        fakes: Fakes,
    }

    impl Dialog {
        fn add(assistants: Vec<Assistant>) -> Self {
            let fakes = fakes(assistants);
            Self {
                presenter: AssistantFormPresenter::add(
                    fakes.ports.clone(),
                    Some("teda.pldb".into()),
                    dialog_keys(),
                )
                .expect("the file reads"),
                router: RecordingDialogRouter::default(),
                fakes,
            }
        }

        fn send(&mut self, event: AssistantFormEvent) {
            self.presenter.handle(event, &mut self.router);
        }

        fn input(&mut self, input: DialogInput) {
            self.send(AssistantFormEvent::Input(input));
        }

        fn type_name(&mut self, name: &str) {
            for c in name.chars() {
                self.input(DialogInput::Text(TextEdit::Insert(c)));
            }
        }

        fn view(&self) -> AssistantFormViewModel {
            self.presenter.view_model()
        }
    }

    fn token() -> String {
        FixedMint([7; 32]).mint().expose_secret().to_owned()
    }

    #[test]
    fn create_adds_hands_over_and_shows_the_token_once_pointing_to_permissions() {
        let mut dialog = Dialog::add(vec![kept("a")]);
        dialog.type_name(" Claude  Code ");

        dialog.send(AssistantFormEvent::Confirm);

        let kept_now = dialog.fakes.file.read().expect("the in-memory file reads");
        let added = kept_now.assistants.last().expect("the new Assistant");
        assert_eq!(added.name, "Claude Code");
        assert_eq!(added.created, day("2026-12-07"));
        assert_eq!(added.source, AssistantSource::User);
        assert_eq!(added.token_sha256, TokenHash::of(&token()));
        let handed = dialog.fakes.server.handed();
        assert_eq!(handed.len(), 1, "set_assistants after Add");
        assert_eq!(handed[0].len(), 2);
        assert!(dialog.router.closed.is_empty(), "stays open on the token");
        let created = dialog.view().created.expect("the token step");
        assert_eq!(created.token, token());
        assert_eq!(created.address, "http://127.0.0.1:7421/mcp");
        assert_eq!(
            created.callout,
            "The assistant now appears under Assistants."
        );
        assert_eq!(
            created.permissions.as_deref(),
            Some("Set what Claude Code may do on teda.pldb in Settings › Permissions.")
        );
        assert!(
            dialog.router.notices.is_empty(),
            "the page lands the outcome as the Dialog closes"
        );
    }

    #[test]
    fn c_copies_the_token_and_closing_any_way_drops_it_for_good() {
        for close in [AssistantFormEvent::Cancel, AssistantFormEvent::Confirm] {
            let mut dialog = Dialog::add(Vec::new());
            dialog.type_name("Claude Code");
            dialog.input(DialogInput::Select);

            dialog.input(DialogInput::Text(TextEdit::Insert('c')));
            assert_eq!(dialog.fakes.clipboard.copied(), [token()]);

            dialog.send(close.clone());

            assert_eq!(
                dialog.router.closed,
                [Some(AssistantsOutcome::Assistant {
                    change: AssistantChange::Added,
                    name: "Claude Code".into(),
                })],
                "{close:?} lands the Added outcome"
            );
            let view = dialog.view();
            assert_eq!(view.created, None, "never shown again");
            assert!(!format!("{view:?}").contains(&token()));
            dialog.send(AssistantFormEvent::CopyToken);
            assert_eq!(dialog.fakes.clipboard.copied().len(), 1);
        }
    }

    #[test]
    fn a_blank_name_or_one_in_use_keeps_create_from_confirming() {
        let mut dialog = Dialog::add(vec![kept("Claude Code"), overriding("Team bot")]);
        assert!(!dialog.presenter.can_confirm());

        dialog.type_name(" claude code ");

        assert!(!dialog.presenter.can_confirm());
        assert_eq!(
            dialog.view().name_error.as_deref(),
            Some("An Assistant named claude code is already on this device")
        );
        dialog.send(AssistantFormEvent::Confirm);
        assert_eq!(dialog.fakes.file.writes(), 0);
        assert!(dialog.fakes.server.handed().is_empty());

        let mut dialog = Dialog::add(vec![overriding("Team bot")]);
        dialog.type_name("TEAM BOT");
        assert!(
            !dialog.presenter.can_confirm(),
            "an Override's name is in use"
        );
    }

    #[test]
    fn a_file_that_wont_write_is_an_error_toast_and_the_form_stays() {
        let mut dialog = Dialog::add(Vec::new());
        dialog.fakes.file.refuse(Some(Error::WriteFailed));
        dialog.type_name("Claude Code");

        dialog.send(AssistantFormEvent::Confirm);

        assert_eq!(
            dialog.router.notices,
            [Notice::Toast(
                ToastKind::Error,
                "The configuration file couldn't be written".into()
            )]
        );
        assert_eq!(dialog.view().created, None);
        assert!(dialog.router.closed.is_empty());
        assert!(dialog.fakes.server.handed().is_empty());
    }

    #[test]
    fn with_a_refused_file_add_opens_no_dialog() {
        let fakes = fakes(Vec::new());
        fakes.file.refuse_files(vec![RefusedFile {
            path: "/home/me/.config/personal-ledger/personal-ledger.conf".into(),
            refusal: Refusal::NotRestricted {
                file: true,
                folder: false,
            },
        }]);

        assert!(AssistantFormPresenter::add(fakes.ports.clone(), None, dialog_keys()).is_none());
    }

    #[test]
    fn the_form_says_what_the_name_is_for_and_that_permissions_come_later() {
        let dialog = Dialog::add(Vec::new());

        let view = dialog.view();

        assert_eq!(
            view.name_help,
            "Shown in the Assistants list and on each Ledger's Permissions. No other assistant on \
             this device may have it, and it can't be changed later."
        );
        assert_eq!(
            view.callout,
            "What it may do is set per Ledger, on Settings › Permissions, once it's added. Until \
             then it reaches nothing."
        );
    }

    #[test]
    fn with_no_ledger_open_the_token_step_says_no_ledger_gives_access_yet() {
        let fakes = fakes(Vec::new());
        let mut presenter = AssistantFormPresenter::add(fakes.ports.clone(), None, dialog_keys())
            .expect("the file reads");
        let mut router = RecordingDialogRouter::default();
        for c in "Claude Desktop".chars() {
            presenter.handle(
                AssistantFormEvent::Input(DialogInput::Text(TextEdit::Insert(c))),
                &mut router,
            );
        }

        presenter.handle(AssistantFormEvent::Confirm, &mut router);

        assert_eq!(
            presenter
                .view_model()
                .created
                .and_then(|created| created.permissions)
                .as_deref(),
            Some(
                "No Ledger gives Claude Desktop access yet. Open one and set it in Settings › \
                 Permissions."
            )
        );
    }

    #[test]
    fn the_legends_read_the_decided_keys() {
        let mut dialog = Dialog::add(Vec::new());
        let legend = |dialog: &Dialog| {
            dialog
                .view()
                .hints
                .into_iter()
                .map(|hint| format!("{} {}", hint.chord, hint.action))
                .collect::<Vec<_>>()
                .join(" · ")
        };
        assert_eq!(legend(&dialog), "enter confirm · esc cancel");
        assert_eq!(
            dialog.view().frame.hints.len(),
            1,
            "the frame lists every key but the submit"
        );
        dialog.type_name("x");
        dialog.input(DialogInput::Select);
        assert_eq!(legend(&dialog), "c copy token · esc close");
        assert_eq!(dialog.view().frame.hints.len(), 2);
    }
}
