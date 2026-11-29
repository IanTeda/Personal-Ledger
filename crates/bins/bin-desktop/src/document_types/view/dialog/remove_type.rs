//! The Remove Document type Dialog on the shared `crate::dialog` frame. A type with Filed files
//! gets the red treatment and a destination dropdown; a type with none, a plain confirm.
//!
//! The Presenter reads every Dialog command and typed key itself; the View draws its view model
//! and turns each click into an event.

use gpui::{AnyElement, App, div, prelude::*, px};
use lib_documents::presenter::{RemoveTypeEvent, RemoveTypePresenter, RemoveTypeViewModel};
use lib_shell::Hint;

use crate::form::select_field::SelectField;
use crate::form::viper::chosen_label;
use crate::shell::view::dialog_entity::{DialogView, ModuleDialogClicks, framed};
use crate::{dialog, theme::color};

/// The open Dialog's clicks.
type Clicks = ModuleDialogClicks<RemoveTypePresenter>;

/// The `lib-documents` Remove type Presenter's [`DialogView`], hosted in a `ModuleDialog`
/// (ADR-0056).
impl DialogView for RemoveTypePresenter {
    type Widgets = ();

    fn kind(_view: &RemoveTypeViewModel) -> &'static str {
        "RemoveDocumentType"
    }

    fn render(
        view: &RemoveTypeViewModel,
        _widgets: &mut (),
        clicks: &Clicks,
        cx: &App,
    ) -> AnyElement {
        render(view, clicks, cx)
    }

    /// The destination chosen and what the Dialog says, between the title and whether it would
    /// confirm.
    fn readback(view: &RemoveTypeViewModel) -> Vec<(&'static str, String)> {
        framed(&view.frame, readback(view))
    }

    fn hints(view: &RemoveTypeViewModel) -> Vec<Hint> {
        view.hints.clone()
    }
}

fn render(view: &RemoveTypeViewModel, actions: &Clicks, cx: &App) -> AnyElement {
    let destructive = view.frame.destructive;
    let mut body: Vec<AnyElement> = vec![
        div()
            .text_size(px(13.0))
            .child(view.message.clone())
            .into_any_element(),
    ];
    if let Some(destination) = &view.destination {
        // A click on the field opens or closes its list, on a row picks that destination.
        body.push(
            SelectField::new(
                "document-type-destination",
                destination,
                view.destination_list,
                actions.select(RemoveTypeEvent::Select),
            )
            .into_any_element(),
        );
    }
    body.extend(
        view.moved_note
            .clone()
            .map(|note| dialog::info_panel(note, cx).into_any_element()),
    );
    body.extend(view.refusal.clone().map(|text| {
        div()
            .text_size(px(11.5))
            .font_weight(gpui::FontWeight::EXTRA_BOLD)
            .text_color(color::accent_text(cx))
            .child(text)
            .into_any_element()
    }));
    let card = div()
        .flex()
        .flex_col()
        .child(dialog::header(view.frame.title.clone(), destructive, cx))
        .child(dialog::body(body))
        .child(dialog::action_row(
            [
                dialog::cancel_button("remove-document-type-cancel", actions.cancel.clone(), cx)
                    .into_any_element(),
                dialog::confirm_button(
                    "remove-document-type-confirm",
                    view.frame.submit.clone(),
                    view.frame.can_confirm,
                    destructive,
                    actions.confirm.clone(),
                    cx,
                )
                .into_any_element(),
            ],
            cx,
        ));
    dialog::overlay(dialog::WIDTH, destructive, card, cx)
}

/// The destination chosen and what the Dialog says, for a test.
fn readback(view: &RemoveTypeViewModel) -> Vec<(&'static str, String)> {
    vec![
        (
            "destination",
            view.destination
                .as_ref()
                .and_then(chosen_label)
                .unwrap_or_default(),
        ),
        ("message", view.message.clone()),
        ("refusal", view.refusal.clone().unwrap_or_default()),
    ]
}
