//! The Add, Edit and Revoke assistant Dialogs' Views: `lib-assistant`'s form and revoke
//! Presenters' [`DialogView`]s, each hosted in a `ModuleDialog` in the Dialog host (ADR-0056).
//! Every Dialog command and typed key reaches the Presenter as a `lib-viper` `DialogInput`, which
//! it reads itself, and every click is a Presenter event; the View draws the view model, hints
//! included, and nothing else.

mod assistant_form;
mod revoke;

use gpui::{AnyElement, App};
use lib_assistant::presenter::{
    AssistantFormPresenter, AssistantFormViewModel, RevokeAssistantPresenter, RevokeViewModel,
};
use lib_shell::Hint;

use crate::shell::view::dialog_entity::{DialogView, ModuleDialogClicks, framed};

impl DialogView for AssistantFormPresenter {
    type Widgets = ();

    fn kind(view: &AssistantFormViewModel) -> &'static str {
        match (view.editing, view.created.is_some()) {
            (true, _) => "EditAssistant",
            (false, false) => "AddAssistant",
            (false, true) => "AssistantCreated",
        }
    }

    fn render(
        view: &AssistantFormViewModel,
        _widgets: &mut (),
        clicks: &ModuleDialogClicks<Self>,
        cx: &App,
    ) -> AnyElement {
        assistant_form::render(view, clicks, cx)
    }

    /// The name, each domain's level and, after Create, the address and the token.
    fn readback(view: &AssistantFormViewModel) -> Vec<(&'static str, String)> {
        framed(&view.frame, assistant_form::readback(view))
    }

    fn hints(view: &AssistantFormViewModel) -> Vec<Hint> {
        view.hints.clone()
    }
}

impl DialogView for RevokeAssistantPresenter {
    type Widgets = ();

    fn kind(_view: &RevokeViewModel) -> &'static str {
        "RevokeAssistant"
    }

    fn render(
        view: &RevokeViewModel,
        _widgets: &mut (),
        clicks: &ModuleDialogClicks<Self>,
        cx: &App,
    ) -> AnyElement {
        revoke::render(view, clicks, cx)
    }

    fn readback(view: &RevokeViewModel) -> Vec<(&'static str, String)> {
        framed(&view.frame, vec![("warning", view.warning.clone())])
    }

    fn hints(view: &RevokeViewModel) -> Vec<Hint> {
        view.hints.clone()
    }
}
