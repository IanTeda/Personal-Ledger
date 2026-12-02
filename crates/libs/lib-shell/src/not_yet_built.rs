//! The "not yet built" Dialog's Presenter (ADR-0065's 2026-12-02 amendment): what running a
//! Command the Client hasn't built shows over the View you're on, when the Command belongs to no
//! screen not yet built. Titled with the Command's name as the palette lists it, or the key's
//! description for a key with no Command, over one line saying it isn't built. It is read-only:
//! `Enter`, the Close button and `Esc` close it, and every other key is left to the Shell.

use lib_locale::msg;
use lib_viper::dialog::{DialogInput, DialogRouter};
use lib_viper::presenter::{DialogPresenter, Presenter};

/// What the "not yet built" card shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotYetBuiltViewModel {
    /// The Command's name as the palette lists it (`accounts deactivate`).
    pub title: String,
    /// The one line saying it isn't built, in the Locale in effect when it opened.
    pub body: String,
}

/// The "not yet built" Dialog's Presenter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotYetBuiltPresenter {
    view_model: NotYetBuiltViewModel,
}

impl NotYetBuiltPresenter {
    /// Opens for the Command titled `title`.
    pub fn open(title: impl Into<String>) -> Self {
        Self {
            view_model: NotYetBuiltViewModel {
                title: title.into(),
                body: msg::not_yet_built_body(),
            },
        }
    }
}

/// What the "not yet built" card takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotYetBuiltEvent {
    /// A Dialog command or typed key: `Enter` closes the card, every other key is left to the
    /// Shell.
    Input(DialogInput),
    /// The Close button.
    Confirm,
    /// `Esc`, the Shell's `back`.
    Cancel,
}

impl Presenter for NotYetBuiltPresenter {
    type Event = NotYetBuiltEvent;
    type ViewModel = NotYetBuiltViewModel;
    type Router<'r> = dyn DialogRouter<()> + 'r;

    fn handle(&mut self, event: NotYetBuiltEvent, router: &mut Self::Router<'_>) {
        match event {
            NotYetBuiltEvent::Input(DialogInput::Select) | NotYetBuiltEvent::Confirm => {
                router.close(Some(()));
            }
            NotYetBuiltEvent::Input(_) => {}
            NotYetBuiltEvent::Cancel => router.close(None),
        }
    }

    fn view_model(&self) -> NotYetBuiltViewModel {
        self.view_model.clone()
    }
}

impl DialogPresenter for NotYetBuiltPresenter {
    type Outcome = ();

    fn input_event(input: DialogInput) -> NotYetBuiltEvent {
        NotYetBuiltEvent::Input(input)
    }

    fn confirm_event() -> NotYetBuiltEvent {
        NotYetBuiltEvent::Confirm
    }

    fn cancel_event() -> NotYetBuiltEvent {
        NotYetBuiltEvent::Cancel
    }

    fn can_confirm(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use lib_toast::{Notice, Notify};
    use lib_viper::text_field::TextEdit;

    use super::*;

    #[derive(Default)]
    struct Closing {
        closed: Vec<Option<()>>,
    }

    impl Notify for Closing {
        fn notify(&mut self, _notice: Notice) {}
    }

    impl DialogRouter<()> for Closing {
        fn close(&mut self, outcome: Option<()>) {
            self.closed.push(outcome);
        }
    }

    #[test]
    fn it_is_titled_with_the_command_over_the_not_yet_built_line() {
        let presenter = NotYetBuiltPresenter::open("accounts deactivate");

        assert_eq!(
            presenter.view_model(),
            NotYetBuiltViewModel {
                title: "accounts deactivate".to_string(),
                body: "This part of the ledger is not built yet.".to_string(),
            }
        );
    }

    #[test]
    fn enter_and_the_close_button_close_it_with_an_outcome_and_esc_without() {
        let mut presenter = NotYetBuiltPresenter::open("tags merge");
        let mut router = Closing::default();

        presenter.handle(NotYetBuiltEvent::Input(DialogInput::Select), &mut router);
        presenter.handle(NotYetBuiltEvent::Confirm, &mut router);
        presenter.handle(NotYetBuiltEvent::Cancel, &mut router);

        assert_eq!(router.closed, [Some(()), Some(()), None]);
    }

    #[test]
    fn any_other_key_leaves_it_open() {
        let mut presenter = NotYetBuiltPresenter::open("tags merge");
        let mut router = Closing::default();

        presenter.handle(
            NotYetBuiltEvent::Input(DialogInput::Text(TextEdit::Insert('x'))),
            &mut router,
        );

        assert!(router.closed.is_empty());
    }
}
