//! The Revoke assistant Dialog (16y·revoke): a plain confirmation with no typed-back name. Revoke
//! removes the Assistant, hands the server the rest, which cuts it off at once, and raises a
//! Success Toast; Cancel keeps it.

use lib_toast::{Notice, ToastKind};
use lib_viper::dialog::{DialogInput, DialogKeys, DialogRouter};
use lib_viper::keymap::BACK;
use lib_viper::presenter::{DialogPresenter, Presenter};
use lib_viper::view::{DialogFrame, DialogHint, Hint};

use super::refusal_text;
use crate::AssistantId;
use crate::interactor::RevokeAssistant;
use crate::interactor::hand_over;
use crate::msg;
use crate::protocols::{AssistantChange, AssistantPorts, AssistantsOutcome};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RevokeAssistantEvent {
    /// A Dialog command or typed key: `Enter` revokes, and the Dialog has no field to type into.
    Input(DialogInput),
    Confirm,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevokeViewModel {
    pub frame: DialogFrame,
    /// `Revoke Claude Code? It stops reading …`.
    pub warning: String,
    /// The status line's legend while the Dialog is open.
    pub hints: Vec<Hint>,
}

pub struct RevokeAssistantPresenter {
    ports: AssistantPorts,
    keys: DialogKeys,
    id: AssistantId,
    name: String,
}

impl RevokeAssistantPresenter {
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
            ports,
            keys,
            id,
            name,
        })
    }

    /// Revokes, hands the server the Assistants left and closes. A refusal is an Error Toast, and
    /// the Dialog closes having changed nothing.
    fn revoke(&mut self, router: &mut dyn DialogRouter<AssistantsOutcome>) {
        match RevokeAssistant(self.id).run(&*self.ports.file) {
            Ok(()) => {
                hand_over(&self.ports);
                router.notify(Notice::Toast(
                    ToastKind::Success,
                    msg::assistant_toast_revoked(&self.name),
                ));
                router.close(Some(AssistantsOutcome {
                    change: AssistantChange::Revoked,
                    id: self.id,
                }));
            }
            Err(refusal) => {
                router.notify(Notice::Toast(ToastKind::Error, refusal_text(&refusal)));
                router.close(None);
            }
        }
    }
}

impl Presenter for RevokeAssistantPresenter {
    type Event = RevokeAssistantEvent;
    type ViewModel = RevokeViewModel;
    type Router<'r> = dyn DialogRouter<AssistantsOutcome> + 'r;

    fn handle(&mut self, event: RevokeAssistantEvent, router: &mut Self::Router<'_>) {
        match event {
            RevokeAssistantEvent::Input(DialogInput::Select | DialogInput::Submit)
            | RevokeAssistantEvent::Confirm => self.revoke(router),
            RevokeAssistantEvent::Input(_) => {}
            RevokeAssistantEvent::Cancel => router.close(None),
        }
    }

    fn view_model(&self) -> RevokeViewModel {
        let hints = vec![DialogHint::new(
            &[BACK],
            lib_locale::msg::dialog_hint_cancel(),
        )];
        RevokeViewModel {
            frame: DialogFrame {
                title: msg::assistant_revoke_title(),
                submit: msg::assistant_revoke_submit(),
                can_confirm: true,
                destructive: true,
                hints: hints.clone(),
            },
            warning: msg::assistant_revoke_warning(&self.name),
            hints: self
                .keys
                .status_legend(lib_locale::msg::dialog_hint_confirm(), &hints),
        }
    }
}

impl DialogPresenter for RevokeAssistantPresenter {
    type Outcome = AssistantsOutcome;

    fn input_event(input: DialogInput) -> RevokeAssistantEvent {
        RevokeAssistantEvent::Input(input)
    }

    fn confirm_event() -> RevokeAssistantEvent {
        RevokeAssistantEvent::Confirm
    }

    fn cancel_event() -> RevokeAssistantEvent {
        RevokeAssistantEvent::Cancel
    }

    fn can_confirm(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{Fakes, dialog_keys, fakes};
    use super::*;
    use crate::Error;
    use crate::fake::RecordingDialogRouter;
    use crate::interactor::test_support::kept;
    use crate::protocols::AssistantsFile as _;

    fn dialog() -> (RevokeAssistantPresenter, RecordingDialogRouter, Fakes) {
        let fakes = fakes(vec![kept(1, "Claude Code"), kept(2, "Desk")]);
        let presenter =
            RevokeAssistantPresenter::new(fakes.ports.clone(), AssistantId(1), dialog_keys())
                .expect("the Assistant is kept");
        (presenter, RecordingDialogRouter::default(), fakes)
    }

    #[test]
    fn revoke_removes_it_hands_over_the_rest_and_closes_with_a_success_toast() {
        let (mut presenter, mut router, fakes) = dialog();

        presenter.handle(
            RevokeAssistantEvent::Input(DialogInput::Select),
            &mut router,
        );

        assert_eq!(fakes.file.read(), Ok(vec![kept(2, "Desk")]));
        let handed = fakes.server.handed();
        assert_eq!(handed.len(), 1, "set_assistants after Revoke");
        assert_eq!(
            handed[0].iter().map(|served| served.id).collect::<Vec<_>>(),
            [AssistantId(2)]
        );
        assert_eq!(
            router.notices,
            [Notice::Toast(
                ToastKind::Success,
                "Revoked Claude Code".into()
            )]
        );
        assert_eq!(
            router.closed,
            [Some(AssistantsOutcome {
                change: AssistantChange::Revoked,
                id: AssistantId(1),
            })]
        );
    }

    #[test]
    fn the_legend_is_confirm_then_cancel() {
        let (presenter, _, _) = dialog();

        let view = presenter.view_model();
        let legend: Vec<String> = view
            .hints
            .iter()
            .map(|hint| format!("{} {}", hint.chord, hint.action))
            .collect();

        assert_eq!(legend, ["enter confirm", "esc cancel"]);
        assert_eq!(view.frame.hints.len(), 1, "the frame lists only cancel");
    }

    #[test]
    fn cancel_keeps_it() {
        let (mut presenter, mut router, fakes) = dialog();

        presenter.handle(RevokeAssistantEvent::Cancel, &mut router);

        assert_eq!(fakes.file.read().map(|kept| kept.len()), Ok(2));
        assert!(fakes.server.handed().is_empty());
        assert_eq!(router.closed, [None]);
    }

    #[test]
    fn a_file_that_wont_write_is_an_error_toast() {
        let (mut presenter, mut router, fakes) = dialog();
        fakes.file.refuse(Some(Error::WriteFailed));

        presenter.handle(RevokeAssistantEvent::Confirm, &mut router);

        assert!(matches!(
            router.notices.as_slice(),
            [Notice::Toast(ToastKind::Error, _)]
        ));
        assert_eq!(router.closed, [None]);
    }

    #[test]
    fn the_confirmation_names_the_assistant() {
        let (presenter, _, _) = dialog();

        let view = presenter.view_model();

        assert_eq!(view.frame.title, "Revoke assistant");
        assert_eq!(view.frame.submit, "Revoke");
        assert!(view.frame.destructive);
        assert!(
            view.warning
                .starts_with("Revoke Claude Code? It stops reading")
        );
    }
}
