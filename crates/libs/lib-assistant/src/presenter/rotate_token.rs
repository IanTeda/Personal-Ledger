//! The Rotate token Dialog (16y·rotate, 16y·rotated): a plain confirmation with no typed-back name,
//! then the new token shown once as Add assistant's last step shows it. Rotate writes the new
//! token's hash and hands the server the Assistants, which refuses the old token at once; Cancel
//! writes nothing. After Rotate, `c` or Copy token copies the token, and closing the Dialog any
//! way, `Esc` included, drops it for good with an Info Toast, since the token is already rotated.

use lib_toast::{Notice, ToastKind};
use lib_viper::dialog::{DialogInput, DialogKeys, DialogRouter};
use lib_viper::keymap::BACK;
use lib_viper::presenter::{DialogPresenter, Presenter};
use lib_viper::view::{DialogFrame, DialogHint, Hint};

use super::token_step::{TokenAction, TokenStep};
use super::{CreatedView, refusal_text};
use crate::AssistantId;
use crate::interactor::{RotateToken, hand_over};
use crate::msg;
use crate::protocols::{AssistantChange, AssistantPorts, AssistantsOutcome};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RotateTokenEvent {
    /// A Dialog command or typed key: `Enter` rotates, and after Rotate `c` copies the token and
    /// `Enter` closes.
    Input(DialogInput),
    /// The Copy token button, after Rotate.
    CopyToken,
    /// Rotate on the confirmation; Done after it.
    Confirm,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RotateTokenViewModel {
    pub frame: DialogFrame,
    /// `Rotate token for Claude Code? The current token stops working at once.`
    pub warning: String,
    /// After Rotate: the connection details with the new token, shown this once.
    pub rotated: Option<CreatedView>,
    /// The status line's legend while the Dialog is open.
    pub hints: Vec<Hint>,
}

pub struct RotateTokenPresenter {
    ports: AssistantPorts,
    keys: DialogKeys,
    id: AssistantId,
    name: String,
    /// After Rotate, the token shown once.
    rotated: TokenStep,
}

impl RotateTokenPresenter {
    /// The confirmation for Assistant `id`, or `None` when it is gone or the file won't read.
    pub fn new(ports: AssistantPorts, id: AssistantId, keys: DialogKeys) -> Option<Self> {
        let name = ports
            .file
            .read()
            .ok()?
            .into_iter()
            .find(|kept| kept.id == id)?
            .name;
        Some(Self {
            rotated: TokenStep::new(&ports),
            ports,
            keys,
            id,
            name,
        })
    }

    /// Rotates and hands the server the Assistants, staying open on the new token. A refusal is an
    /// Error Toast, and the Dialog closes having changed nothing.
    fn rotate(&mut self, router: &mut dyn DialogRouter<AssistantsOutcome>) {
        match RotateToken(self.id).run(&*self.ports.file, &*self.ports.mint) {
            Ok(rotated) => {
                hand_over(&self.ports);
                self.rotated.show(rotated.assistant, rotated.token);
            }
            Err(refusal) => {
                router.notify(Notice::Toast(ToastKind::Error, refusal_text(&refusal)));
                router.close(None);
            }
        }
    }

    /// After Rotate: `c` or Copy token copies it; anything that closes drops it first.
    fn handle_rotated(
        &mut self,
        event: RotateTokenEvent,
        router: &mut dyn DialogRouter<AssistantsOutcome>,
    ) {
        let action = match event {
            RotateTokenEvent::CopyToken => TokenAction::Copy,
            RotateTokenEvent::Confirm | RotateTokenEvent::Cancel => TokenAction::Close,
            RotateTokenEvent::Input(input) => TokenAction::of_input(&input),
        };
        if let Some(assistant) = self.rotated.handle(action, router) {
            router.notify(Notice::Toast(
                ToastKind::Info,
                msg::assistant_toast_rotated(&assistant.name),
            ));
            router.close(Some(AssistantsOutcome {
                change: AssistantChange::Rotated,
                id: assistant.id,
            }));
        }
    }

    /// The keys besides the submit: cancel, then after Rotate the token step's.
    fn frame_hints(&self) -> Vec<DialogHint> {
        if self.rotated.is_shown() {
            return TokenStep::frame_hints();
        }
        vec![DialogHint::new(
            &[BACK],
            lib_locale::msg::dialog_hint_cancel(),
        )]
    }

    /// The status line: rotate, then cancel; after Rotate, the token step's keys alone.
    fn hints(&self) -> Vec<Hint> {
        if self.rotated.is_shown() {
            return TokenStep::hints(&self.keys);
        }
        self.keys
            .status_legend(msg::assistant_hint_rotate(), &self.frame_hints())
    }
}

impl Presenter for RotateTokenPresenter {
    type Event = RotateTokenEvent;
    type ViewModel = RotateTokenViewModel;
    type Router<'r> = dyn DialogRouter<AssistantsOutcome> + 'r;

    fn handle(&mut self, event: RotateTokenEvent, router: &mut Self::Router<'_>) {
        if self.rotated.is_shown() {
            return self.handle_rotated(event, router);
        }
        match event {
            RotateTokenEvent::Input(DialogInput::Select | DialogInput::Submit)
            | RotateTokenEvent::Confirm => self.rotate(router),
            RotateTokenEvent::Input(_) | RotateTokenEvent::CopyToken => {}
            RotateTokenEvent::Cancel => router.close(None),
        }
    }

    fn view_model(&self) -> RotateTokenViewModel {
        let rotated: Option<CreatedView> = self.rotated.view(
            |_| msg::assistant_rotate_title(),
            |assistant| msg::assistant_rotated_callout(&assistant.name),
        );
        RotateTokenViewModel {
            frame: DialogFrame {
                title: msg::assistant_rotate_title(),
                submit: if rotated.is_some() {
                    msg::assistant_done()
                } else {
                    msg::assistant_rotate_submit()
                },
                can_confirm: true,
                destructive: rotated.is_none(),
                hints: self.frame_hints(),
            },
            warning: msg::assistant_rotate_warning(&self.name),
            rotated,
            hints: self.hints(),
        }
    }
}

impl DialogPresenter for RotateTokenPresenter {
    type Outcome = AssistantsOutcome;

    fn input_event(input: DialogInput) -> RotateTokenEvent {
        RotateTokenEvent::Input(input)
    }

    fn confirm_event() -> RotateTokenEvent {
        RotateTokenEvent::Confirm
    }

    fn cancel_event() -> RotateTokenEvent {
        RotateTokenEvent::Cancel
    }

    fn can_confirm(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use lib_viper::text_field::TextEdit;

    use super::super::test_support::{Fakes, dialog_keys, fakes};
    use super::*;
    use crate::fake::RecordingDialogRouter;
    use crate::interactor::test_support::kept;
    use crate::protocols::AssistantsFile as _;
    use crate::{Error, TokenHash};

    fn dialog() -> (RotateTokenPresenter, RecordingDialogRouter, Fakes) {
        let fakes = fakes(vec![kept(1, "Claude Code"), kept(2, "Desk")]);
        let presenter =
            RotateTokenPresenter::new(fakes.ports.clone(), AssistantId(1), dialog_keys())
                .expect("the Assistant is kept");
        (presenter, RecordingDialogRouter::default(), fakes)
    }

    fn token(fakes: &Fakes) -> String {
        fakes.ports.mint.mint().expose_secret().to_owned()
    }

    fn legend(presenter: &RotateTokenPresenter) -> String {
        presenter
            .view_model()
            .hints
            .iter()
            .map(|hint| format!("{} {}", hint.chord, hint.action))
            .collect::<Vec<_>>()
            .join(" · ")
    }

    #[test]
    fn the_confirmation_names_the_assistant_and_shows_no_token() {
        let (presenter, _, _) = dialog();

        let view = presenter.view_model();

        assert_eq!(view.frame.title, "Rotate token");
        assert_eq!(view.frame.submit, "Rotate");
        assert_eq!(
            view.warning,
            "Rotate token for Claude Code? The current token stops working at once."
        );
        assert_eq!(view.rotated, None);
        assert_eq!(legend(&presenter), "enter rotate · esc cancel");
        assert_eq!(view.frame.hints.len(), 1, "the frame lists only cancel");
    }

    #[test]
    fn rotate_replaces_the_hash_hands_over_and_shows_the_new_token_once() {
        let (mut presenter, mut router, fakes) = dialog();

        presenter.handle(RotateTokenEvent::Input(DialogInput::Select), &mut router);

        let kept_now = fakes.file.read().expect("the in-memory file reads");
        assert_eq!(kept_now[0].token_sha256, TokenHash::of(&token(&fakes)));
        assert_eq!(kept_now[1], kept(2, "Desk"));
        let handed = fakes.server.handed();
        assert_eq!(handed.len(), 1, "set_assistants after Rotate");
        assert_eq!(handed[0][0].token_hash, TokenHash::of(&token(&fakes)));
        assert!(router.closed.is_empty(), "stays open on the token");
        assert!(router.notices.is_empty(), "the Toast waits for Done");
        let view = presenter.view_model();
        let rotated = view.rotated.expect("the token step");
        assert_eq!(rotated.title, "Rotate token");
        assert_eq!(rotated.name, "Claude Code");
        assert_eq!(rotated.token, token(&fakes));
        assert_eq!(rotated.address, "http://127.0.0.1:7421/mcp");
        assert_eq!(view.frame.submit, "Done");
        assert_eq!(legend(&presenter), "c copy token · esc close");
        assert_eq!(presenter.view_model().frame.hints.len(), 2);
    }

    #[test]
    fn the_token_step_labels_its_access_as_add_assistants_does() {
        let (mut presenter, mut router, _) = dialog();

        presenter.handle(RotateTokenEvent::Confirm, &mut router);

        let rotated = presenter.view_model().rotated.expect("the token step");
        assert_eq!(rotated.access_label, "Access");
    }

    #[test]
    fn c_copies_the_token_and_done_closes_with_an_info_toast_dropping_it() {
        let (mut presenter, mut router, fakes) = dialog();
        presenter.handle(RotateTokenEvent::Confirm, &mut router);

        presenter.handle(
            RotateTokenEvent::Input(DialogInput::Text(TextEdit::Insert('c'))),
            &mut router,
        );
        presenter.handle(RotateTokenEvent::Confirm, &mut router);

        assert_eq!(fakes.clipboard.copied(), [token(&fakes)]);
        assert_eq!(
            router.notices,
            [
                Notice::Status("Token copied".into()),
                Notice::Toast(ToastKind::Info, "Rotated the token for Claude Code".into()),
            ]
        );
        assert_eq!(
            router.closed,
            [Some(AssistantsOutcome {
                change: AssistantChange::Rotated,
                id: AssistantId(1),
            })]
        );
        let view = presenter.view_model();
        assert_eq!(view.rotated, None, "never shown again");
        assert!(!format!("{view:?}").contains(&token(&fakes)));
    }

    #[test]
    fn esc_after_rotate_also_closes_with_the_info_toast() {
        let (mut presenter, mut router, _) = dialog();
        presenter.handle(RotateTokenEvent::Confirm, &mut router);

        presenter.handle(RotateTokenEvent::Cancel, &mut router);

        assert_eq!(
            router.notices,
            [Notice::Toast(
                ToastKind::Info,
                "Rotated the token for Claude Code".into()
            )]
        );
        assert_eq!(router.closed.len(), 1);
    }

    #[test]
    fn cancel_writes_nothing() {
        let (mut presenter, mut router, fakes) = dialog();

        presenter.handle(RotateTokenEvent::Cancel, &mut router);

        assert_eq!(
            fakes.file.read(),
            Ok(vec![kept(1, "Claude Code"), kept(2, "Desk")])
        );
        assert!(fakes.server.handed().is_empty());
        assert!(fakes.clipboard.copied().is_empty());
        assert_eq!(router.closed, [None]);
    }

    #[test]
    fn a_file_that_wont_write_is_an_error_toast_and_closes() {
        let (mut presenter, mut router, fakes) = dialog();
        fakes.file.refuse(Some(Error::WriteFailed));

        presenter.handle(RotateTokenEvent::Confirm, &mut router);

        assert!(matches!(
            router.notices.as_slice(),
            [Notice::Toast(ToastKind::Error, _)]
        ));
        assert_eq!(router.closed, [None]);
        assert!(fakes.server.handed().is_empty());
    }

    #[test]
    fn an_assistant_gone_builds_no_dialog() {
        let fakes = fakes(vec![kept(1, "Claude Code")]);

        assert!(RotateTokenPresenter::new(fakes.ports, AssistantId(9), dialog_keys()).is_none());
    }
}
