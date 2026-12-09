//! The Change port Dialog (16y·port, DESKTOP-223–225, TUI-099, ADR-0068): one Port field, filled
//! with the port the server has now, and a warning that every Assistant's saved address changes.
//! Save runs [`ChangePort`]: a port outside 1024–65535, no whole number, the current port and a
//! port the server can't bind are each refused in place under the field, and the Dialog stays
//! open having changed nothing. Done, it closes with the outcome the page lands as a Success Toast
//! or ACTIVITY line. While a flag or the environment sets the port, the field is read-only, the
//! override note replaces the warning, and Save is Unavailable.

use lib_viper::dialog::{DialogInput, DialogKeys, DialogRouter};
use lib_viper::keymap::BACK;
use lib_viper::presenter::{DialogPresenter, Presenter};
use lib_viper::text_field::TextField;
use lib_viper::view::{DialogFrame, DialogHint, Hint, TextFieldView};

use super::token_step::mcp_address;
use crate::interactor::ChangePort;
use crate::protocols::{AssistantPorts, AssistantsOutcome};
use crate::server::Reason;
use crate::{Error, msg};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChangePortEvent {
    /// A Dialog command or typed key: typing edits the port, `Enter` saves.
    Input(DialogInput),
    Confirm,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangePortViewModel {
    pub frame: DialogFrame,
    pub port: TextFieldView,
    /// `A whole number from 1024 to 65535. Now 7421.`
    pub help: String,
    /// Why the last Save was refused, under the field.
    pub refusal: Option<String>,
    /// That every Assistant's saved address changes, to the typed port's while it is one; or,
    /// while a flag or the environment sets the port, the override note in its place.
    pub note: String,
    /// The footer's note: Save moves a server that is on; nothing to save while overridden.
    pub footer: String,
    /// Whether a flag or the environment sets the port, so the field is read-only.
    pub overridden: bool,
    /// The status line's legend while the Dialog is open.
    pub hints: Vec<Hint>,
}

pub struct ChangePortPresenter {
    ports: AssistantPorts,
    keys: DialogKeys,
    port: TextField,
    refusal: Option<String>,
    /// The flag or environment variable that sets the port, read as the Dialog opens.
    overridden: Option<String>,
}

impl ChangePortPresenter {
    /// The Dialog on the port the server has now; `keys` are the Dialog keymap's chords.
    pub fn new(ports: AssistantPorts, keys: DialogKeys) -> Self {
        Self {
            port: TextField::single_line(ports.port.get().to_string()),
            overridden: ports.switch.port_override(),
            ports,
            keys,
            refusal: None,
        }
    }

    /// The typed port, while it is a whole number a port can be.
    fn typed(&self) -> Option<u16> {
        self.port.text().trim().parse().ok()
    }

    /// Saves through [`ChangePort`], closing with the outcome; a refusal stays in place.
    fn save(&mut self, router: &mut dyn DialogRouter<AssistantsOutcome>) {
        if !self.can_confirm() {
            return;
        }
        let result = match self.typed() {
            Some(port) => ChangePort { port }
                .run(&*self.ports.switch, &*self.ports.server, &self.ports.port)
                .map(|moved| AssistantsOutcome::PortChanged { port, moved }),
            None => Err(Error::PortOutOfRange),
        };
        match result {
            Ok(outcome) => router.close(Some(outcome)),
            Err(refusal) => self.refusal = Some(self.refusal_text(&refusal)),
        }
    }

    fn refusal_text(&self, refusal: &Error) -> String {
        let current = self.ports.port.get().to_string();
        match refusal {
            Error::PortOutOfRange => msg::assistant_port_out_of_range(),
            Error::SamePort(port) => msg::assistant_port_same(&port.to_string()),
            Error::PortTaken {
                port,
                reason: Reason::AddrInUse,
            } => msg::assistant_port_in_use(&port.to_string(), &current),
            Error::PortTaken {
                port,
                reason: Reason::BindFailed,
            } => msg::assistant_port_bind_failed(&port.to_string(), &current),
            Error::WriteFailed => msg::assistant_port_write_failed(),
            error @ (Error::PortOverridden
            | Error::NameRequired
            | Error::NotFound
            | Error::NameInUse
            | Error::Overridden { .. }
            | Error::NoFile
            | Error::UnknownDomain
            | Error::NoWriteTool
            | Error::ApproveNeedsWrite
            | Error::Refused(_)) => {
                debug_assert!(
                    false,
                    "Change port is never refused so while it can save: {error:?}"
                );
                tracing::error!(
                    error = ?error,
                    "Change port was refused with an error it never returns"
                );
                msg::assistant_port_write_failed()
            }
        }
    }

    fn frame_hints() -> Vec<DialogHint> {
        vec![DialogHint::new(
            &[BACK],
            lib_locale::msg::dialog_hint_cancel(),
        )]
    }

    /// Save and cancel; while overridden, only close.
    fn hints(&self) -> Vec<Hint> {
        if self.overridden.is_some() {
            return vec![self.keys.hint(BACK, msg::assistant_hint_close())];
        }
        self.keys
            .status_legend(msg::assistant_port_submit_hint(), &Self::frame_hints())
    }

    fn port_view(&self) -> TextFieldView {
        self.port.view(
            msg::assistant_port_label(),
            String::new(),
            self.overridden.is_none(),
        )
    }
}

impl Presenter for ChangePortPresenter {
    type Event = ChangePortEvent;
    type ViewModel = ChangePortViewModel;
    type Router<'r> = dyn DialogRouter<AssistantsOutcome> + 'r;

    fn handle(&mut self, event: ChangePortEvent, router: &mut Self::Router<'_>) {
        match event {
            ChangePortEvent::Input(DialogInput::Select | DialogInput::Submit)
            | ChangePortEvent::Confirm => self.save(router),
            ChangePortEvent::Input(DialogInput::Text(edit)) => {
                if self.overridden.is_none() {
                    self.port.edit(edit);
                    self.refusal = None;
                }
            }
            ChangePortEvent::Input(_) => {}
            ChangePortEvent::Cancel => router.close(None),
        }
    }

    fn view_model(&self) -> ChangePortViewModel {
        let current = self.ports.port.get().to_string();
        let note = match (&self.overridden, self.typed()) {
            (Some(source), _) => msg::assistant_port_overridden(source, &current),
            (None, Some(port)) => msg::assistant_port_warning(&mcp_address(port)),
            (None, None) => msg::assistant_port_warning_unnamed(),
        };
        ChangePortViewModel {
            frame: DialogFrame {
                title: msg::assistant_port_title(),
                submit: msg::assistant_port_submit(),
                can_confirm: self.can_confirm(),
                destructive: false,
                hints: Self::frame_hints(),
            },
            port: self.port_view(),
            help: msg::assistant_port_help(&current),
            refusal: self.refusal.clone(),
            note,
            footer: if self.overridden.is_some() {
                msg::assistant_port_overridden_footer()
            } else {
                msg::assistant_port_footer()
            },
            overridden: self.overridden.is_some(),
            hints: self.hints(),
        }
    }
}

impl DialogPresenter for ChangePortPresenter {
    type Outcome = AssistantsOutcome;

    fn input_event(input: DialogInput) -> ChangePortEvent {
        ChangePortEvent::Input(input)
    }

    fn confirm_event() -> ChangePortEvent {
        ChangePortEvent::Confirm
    }

    fn cancel_event() -> ChangePortEvent {
        ChangePortEvent::Cancel
    }

    /// Nothing to save while a flag or the environment sets the port.
    fn can_confirm(&self) -> bool {
        self.overridden.is_none()
    }

    fn text_field(&self) -> Option<TextFieldView> {
        self.overridden.is_none().then(|| self.port_view())
    }
}

#[cfg(test)]
mod tests {
    use lib_viper::text_field::retyped;

    use super::super::test_support::{Fakes, dialog_keys, fakes};
    use super::*;
    use crate::fake::RecordingDialogRouter;
    use crate::protocols::AssistantServer as _;
    use crate::server::ServerStatus;

    struct Dialog {
        presenter: ChangePortPresenter,
        router: RecordingDialogRouter,
        fakes: Fakes,
    }

    impl Dialog {
        fn open(fakes: Fakes) -> Self {
            Self {
                presenter: ChangePortPresenter::new(fakes.ports.clone(), dialog_keys()),
                router: RecordingDialogRouter::default(),
                fakes,
            }
        }

        fn save(&mut self, text: &str) {
            for edit in retyped(text) {
                self.presenter.handle(
                    ChangePortEvent::Input(DialogInput::Text(edit)),
                    &mut self.router,
                );
            }
            self.presenter.handle(
                ChangePortEvent::Input(DialogInput::Submit),
                &mut self.router,
            );
        }

        fn view(&self) -> ChangePortViewModel {
            self.presenter.view_model()
        }
    }

    #[test]
    fn the_dialog_opens_on_the_current_port_warning_that_each_address_changes() {
        let mut dialog = Dialog::open(fakes(Vec::new()));

        let view = dialog.view();
        assert_eq!(view.frame.title, "Change port");
        assert_eq!(view.frame.submit, "Save");
        assert!(view.frame.can_confirm);
        assert_eq!(view.port.text, "7421");
        assert_eq!(view.help, "A whole number from 1024 to 65535. Now 7421.");
        assert!(!view.overridden);
        assert_eq!(
            view.footer,
            "With the server on, Save moves it to the new port."
        );

        for edit in retyped("7430") {
            dialog.presenter.handle(
                ChangePortEvent::Input(DialogInput::Text(edit)),
                &mut dialog.router,
            );
        }
        assert_eq!(
            dialog.view().note,
            "Every Assistant's saved address changes to http://127.0.0.1:7430/mcp. Update each \
             one's settings after you save."
        );
    }

    #[test]
    fn a_port_outside_the_range_a_non_number_and_the_current_port_are_refused_in_place() {
        let mut dialog = Dialog::open(fakes(Vec::new()));

        for text in ["0", "80", "70000", "port", ""] {
            dialog.save(text);
            assert_eq!(
                dialog.view().refusal.as_deref(),
                Some("Enter a whole number from 1024 to 65535."),
                "{text:?}"
            );
        }
        dialog.save("7421");
        assert_eq!(
            dialog.view().refusal.as_deref(),
            Some("The server already uses port 7421.")
        );

        assert!(dialog.router.closed.is_empty(), "the Dialog stays open");
        assert!(dialog.fakes.switch.ports().is_empty(), "nothing is written");
    }

    #[test]
    fn typing_clears_the_refusal() {
        let mut dialog = Dialog::open(fakes(Vec::new()));
        dialog.save("80");

        for edit in lib_viper::text_field::typed("0") {
            dialog.presenter.handle(
                ChangePortEvent::Input(DialogInput::Text(edit)),
                &mut dialog.router,
            );
        }

        assert_eq!(dialog.view().refusal, None);
    }

    #[test]
    fn an_overridden_port_shows_the_note_and_writes_nothing() {
        let fakes = fakes(Vec::new());
        fakes
            .switch
            .override_port("PERSONAL_LEDGER_AI_ASSISTANTS__PORT");
        let mut dialog = Dialog::open(fakes);

        let view = dialog.view();
        assert!(view.overridden);
        assert_eq!(
            view.note,
            "PERSONAL_LEDGER_AI_ASSISTANTS__PORT sets 7421 until it is unset, so the server \
             listens there. Unset it to change the port here."
        );
        assert_eq!(view.footer, "Nothing to save while the port is overridden.");
        assert!(!view.frame.can_confirm);
        assert_eq!(
            dialog.presenter.text_field(),
            None,
            "the field is read-only"
        );

        dialog.save("7430");

        assert_eq!(dialog.view().port.text, "7421", "typing changes nothing");
        assert!(dialog.router.closed.is_empty());
        assert!(dialog.fakes.switch.ports().is_empty(), "nothing is written");
    }

    #[test]
    fn save_with_the_server_off_only_writes_and_closes_with_the_port() {
        let mut dialog = Dialog::open(fakes(Vec::new()));

        dialog.save("7430");

        assert_eq!(dialog.fakes.switch.ports(), [7430]);
        assert_eq!(dialog.fakes.server.status(), ServerStatus::Off);
        assert_eq!(
            dialog.router.closed,
            [Some(AssistantsOutcome::PortChanged {
                port: 7430,
                moved: false
            })]
        );
    }

    #[test]
    fn save_with_the_server_on_and_the_port_free_moves_it_and_writes() {
        let fakes = fakes(Vec::new());
        fakes.server.start(7421);
        let mut dialog = Dialog::open(fakes);

        dialog.save("7430");

        assert_eq!(
            dialog.fakes.server.status(),
            ServerStatus::On { port: 7430 }
        );
        assert_eq!(dialog.fakes.switch.ports(), [7430]);
        assert_eq!(
            dialog.router.closed,
            [Some(AssistantsOutcome::PortChanged {
                port: 7430,
                moved: true
            })]
        );
    }

    #[test]
    fn with_the_port_taken_nothing_is_written_and_the_old_port_still_serves() {
        let fakes = fakes(Vec::new());
        fakes.server.start(7421);
        fakes.server.answer(Some(Reason::AddrInUse));
        let mut dialog = Dialog::open(fakes);

        dialog.save("7422");

        assert_eq!(
            dialog.view().refusal.as_deref(),
            Some(
                "Port 7422 is in use by another program. The server stays on 7421; choose \
                 another port."
            )
        );
        assert_eq!(
            dialog.fakes.server.status(),
            ServerStatus::On { port: 7421 }
        );
        assert!(dialog.fakes.switch.ports().is_empty());
        assert!(dialog.router.closed.is_empty(), "the Dialog stays open");
    }

    #[test]
    fn the_legend_is_save_then_cancel() {
        let dialog = Dialog::open(fakes(Vec::new()));

        let legend: Vec<String> = dialog
            .view()
            .hints
            .iter()
            .map(|hint| format!("{} {}", hint.chord, hint.action))
            .collect();

        assert_eq!(legend, ["enter save", "esc cancel"]);
    }
}
