//! The Add, Edit and Revoke assistant, Rotate token and Change port Dialogs' Views:
//! `lib-assistant`'s form, revoke, rotate and port Presenters' [`DialogView`]s, each hosted in a `ModuleDialog` in the Dialog host (ADR-0056).
//! Every Dialog command and typed key reaches the Presenter as a `lib-viper` `DialogInput`, which
//! it reads itself, and every click is a Presenter event; the View draws the view model, hints
//! included, and nothing else.

mod assistant_form;
mod port;
mod revoke;
mod rotate;

use gpui::{AnyElement, App};
use lib_assistant::presenter::{
    AssistantFormPresenter, AssistantFormViewModel, ChangePortPresenter, ChangePortViewModel,
    RevokeAssistantPresenter, RevokeViewModel, RotateTokenPresenter, RotateTokenViewModel,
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

impl DialogView for RotateTokenPresenter {
    type Widgets = ();

    fn kind(view: &RotateTokenViewModel) -> &'static str {
        if view.rotated.is_some() {
            "TokenRotated"
        } else {
            "RotateToken"
        }
    }

    fn render(
        view: &RotateTokenViewModel,
        _widgets: &mut (),
        clicks: &ModuleDialogClicks<Self>,
        cx: &App,
    ) -> AnyElement {
        rotate::render(view, clicks, cx)
    }

    /// The warning and, after Rotate, the address and the new token.
    fn readback(view: &RotateTokenViewModel) -> Vec<(&'static str, String)> {
        let mut values = vec![("warning", view.warning.clone())];
        if let Some(rotated) = &view.rotated {
            values.push(("address", rotated.address.clone()));
            values.push(("token", rotated.token.clone()));
        }
        framed(&view.frame, values)
    }

    fn hints(view: &RotateTokenViewModel) -> Vec<Hint> {
        view.hints.clone()
    }
}

impl DialogView for ChangePortPresenter {
    type Widgets = ();

    fn kind(_view: &ChangePortViewModel) -> &'static str {
        "ChangePort"
    }

    fn render(
        view: &ChangePortViewModel,
        _widgets: &mut (),
        clicks: &ModuleDialogClicks<Self>,
        cx: &App,
    ) -> AnyElement {
        port::render(view, clicks, cx)
    }

    /// The port typed, its refusal, and the warning or the override note.
    fn readback(view: &ChangePortViewModel) -> Vec<(&'static str, String)> {
        let mut values = vec![("port", view.port.text.clone())];
        if let Some(refusal) = &view.refusal {
            values.push(("refusal", refusal.clone()));
        }
        values.push((
            "warning",
            view.overridden
                .clone()
                .unwrap_or_else(|| view.warning.clone()),
        ));
        framed(&view.frame, values)
    }

    fn hints(view: &ChangePortViewModel) -> Vec<Hint> {
        view.hints.clone()
    }
}
