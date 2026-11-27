//! The Delete payee Dialog (`docs/ux/desktop-mockups/20-payees/README.md`'s 6d) on the shared
//! `crate::dialog` frame at the handoff's 440px, and the Deactivate and Reactivate Dialogs it turns
//! into (#283). The typed-back name holds every typed key; reactivating has no field, and drops the
//! red frame.

use gpui::{AnyElement, App, div, prelude::*, px};
use lib_payees::presenter::{DeletePayeePresenter, DeletePayeeViewModel};
use lib_shell::Hint;
use lib_viper::view::TextFieldView;

use super::rules_field::error_line;
use crate::form::fields::editable_text_field;
use crate::shell::view::dialog_entity::{DialogView, ModuleDialogClicks, framed};
use crate::{dialog, theme::color};

/// The Dialog's width: the handoff's 6d.
const WIDTH: gpui::Pixels = px(440.0);

/// The open Dialog's clicks.
type Clicks = ModuleDialogClicks<DeletePayeePresenter>;

/// The `lib-payees` Delete Presenter's [`DialogView`], hosted in a `ModuleDialog` (ADR-0056).
impl DialogView for DeletePayeePresenter {
    type Widgets = ();

    fn kind(_view: &DeletePayeeViewModel) -> &'static str {
        "DeletePayee"
    }

    fn render(
        view: &DeletePayeeViewModel,
        _widgets: &mut (),
        clicks: &Clicks,
        cx: &App,
    ) -> AnyElement {
        render(view, clicks, cx)
    }

    /// The typed-back name and the action, between the title and whether it would confirm.
    fn readback(view: &DeletePayeeViewModel) -> Vec<(&'static str, String)> {
        framed(&view.frame, readback(view))
    }

    fn hints(view: &DeletePayeeViewModel) -> Vec<Hint> {
        view.hints.clone()
    }

    /// The typed-back name, which a refusal or a reactivation doesn't have.
    fn text_field(view: &DeletePayeeViewModel) -> Option<TextFieldView> {
        view.confirm.clone()
    }
}

fn render(view: &DeletePayeeViewModel, actions: &Clicks, cx: &App) -> AnyElement {
    let destructive = view.frame.destructive;
    let mut fields = vec![warning(view), callout(view, cx)];
    fields.extend(view.confirm.as_ref().map(|confirm| {
        editable_text_field(
            "delete-payee-confirm-input",
            confirm.label.clone(),
            confirm,
            actions.text_edits(None),
            cx,
        )
        .into_any_element()
    }));
    fields.extend(view.refusal.clone().map(|text| error_line(text, cx)));

    let card = div()
        .flex()
        .flex_col()
        .child(dialog::header(view.frame.title.clone(), destructive, cx))
        .child(dialog::body(fields))
        .child(dialog::action_row(
            [
                dialog::cancel_button("delete-payee-cancel", actions.cancel.clone(), cx)
                    .into_any_element(),
                dialog::confirm_button(
                    "delete-payee-confirm",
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
    dialog::overlay(WIDTH, destructive, card, cx)
}

fn warning(view: &DeletePayeeViewModel) -> AnyElement {
    div()
        .flex()
        .flex_wrap()
        .text_size(px(13.0))
        .children(view.warning.iter().map(|segment| {
            let text = div().child(segment.text.clone());
            match segment.tag.as_deref() {
                Some("strong") => text.font_weight(gpui::FontWeight::EXTRA_BOLD),
                _ => text,
            }
        }))
        .into_any_element()
}

/// The handoff's red-bordered callout on a destructive action; reactivation's is the neutral
/// `info_panel`.
fn callout(view: &DeletePayeeViewModel, cx: &App) -> AnyElement {
    let text = view.callout.clone();
    if !view.frame.destructive {
        return dialog::info_panel(text, cx).into_any_element();
    }
    div()
        .p(px(10.0))
        .bg(color::chrome(cx))
        .border_l(px(2.0))
        .border_color(color::negative(cx))
        .text_size(px(11.5))
        .text_color(color::muted(cx))
        .child(text)
        .into_any_element()
}

/// The typed-back name and the action, for a test.
fn readback(view: &DeletePayeeViewModel) -> Vec<(&'static str, String)> {
    vec![
        (
            "confirm",
            view.confirm
                .as_ref()
                .map(|confirm| confirm.text.clone())
                .unwrap_or_default(),
        ),
        ("action", format!("{:?}", view.action)),
        (
            "warning",
            view.warning
                .iter()
                .map(|segment| segment.text.as_str())
                .collect(),
        ),
    ]
}
