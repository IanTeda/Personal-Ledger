//! The Revoke assistant Dialog (16y·revoke): a plain confirmation with no typed-back name. Revoke
//! removes the Assistant, hands the server the rest, which cuts it off at once, and closes with
//! the outcome the page lands as a Toast or an ACTIVITY line; Cancel keeps it.

use lib_toast::{Notice, ToastKind};
use lib_viper::dialog::{DialogInput, DialogKeys, DialogRouter};
use lib_viper::keymap::BACK;
use lib_viper::presenter::{DialogPresenter, Presenter};
use lib_viper::view::{DialogFrame, DialogHint, Hint};

use super::refusal_text;
use crate::interactor::RevokeAssistant;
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
    /// The Assistant's name as the device keeps it.
    name: String,
}

impl RevokeAssistantPresenter {
    /// The confirmation for Assistant `id`, or `None` when it is gone or the file won't read.
    pub fn new(ports: AssistantPorts, name: &str, keys: DialogKeys) -> Option<Self> {
        let name = ports.file.read().ok()?.named(name)?.name.clone();
        Some(Self { ports, keys, name })
    }

    /// Revokes and closes. A refusal is an Error Toast, and
    /// the Dialog closes having changed nothing.
    fn revoke(&mut self, router: &mut dyn DialogRouter<AssistantsOutcome>) {
        match RevokeAssistant(self.name.clone()).run(&*self.ports.file, &*self.ports.server) {
            Ok(()) => {
                router.close(Some(AssistantsOutcome::Assistant {
                    change: AssistantChange::Revoked,
                    name: self.name.clone(),
                }));
            }
            Err(refusal) => {
                router.notify(Notice::Toast(
                    ToastKind::Error,
                    refusal_text(&refusal, &self.name),
                ));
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
        let fakes = fakes(vec![kept("Claude Code"), kept("Desk")]);
        let presenter =
            RevokeAssistantPresenter::new(fakes.ports.clone(), "claude code", dialog_keys())
                .expect("the Assistant is kept");
        (presenter, RecordingDialogRouter::default(), fakes)
    }

    #[test]
    fn revoke_removes_it_hands_over_the_rest_and_closes_with_the_outcome() {
        let (mut presenter, mut router, fakes) = dialog();

        presenter.handle(
            RevokeAssistantEvent::Input(DialogInput::Select),
            &mut router,
        );

        assert_eq!(
            fakes.file.read().map(|device| device.assistants),
            Ok(vec![kept("Desk")])
        );
        let handed = fakes.server.handed();
        assert_eq!(handed.len(), 1, "set_assistants after Revoke");
        assert_eq!(
            handed[0]
                .iter()
                .map(|served| served.name.as_str())
                .collect::<Vec<_>>(),
            ["Desk"]
        );
        assert!(router.notices.is_empty(), "the page lands the outcome");
        assert_eq!(
            router.closed,
            [Some(AssistantsOutcome::Assistant {
                change: AssistantChange::Revoked,
                name: "Claude Code".into(),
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

        assert_eq!(
            fakes.file.read().map(|device| device.assistants.len()),
            Ok(2)
        );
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
    fn the_confirmation_names_the_assistant_and_says_each_ledger_keeps_its_permission() {
        let (presenter, _, _) = dialog();

        let view = presenter.view_model();

        assert_eq!(view.frame.title, "Revoke assistant");
        assert_eq!(view.frame.submit, "Revoke");
        assert!(view.frame.destructive);
        assert_eq!(
            view.warning,
            "Revoke Claude Code? It stops reaching your Ledgers on this device at once. Each \
             Ledger keeps its Permission for Claude Code, so adding it again under the same name \
             gets them back. To reconnect it, add it again and paste the new token into its \
             settings."
        );
    }
}
