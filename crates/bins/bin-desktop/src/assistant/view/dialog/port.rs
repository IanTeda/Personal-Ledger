//! Change port (16y·port, DESKTOP-223–225) on the shared `crate::dialog` frame: the Port field with
//! its help, the refusal under it in place (a port out of range, the current one or one in use),
//! the warning that every Assistant's saved address changes, and the footer's note. While a flag or
//! the environment sets the port, the field is read-only, the override note replaces the warning
//! and Save is Unavailable.

use gpui::{AnyElement, App, div, prelude::*, px};
use lib_assistant::presenter::{ChangePortPresenter, ChangePortViewModel};

use crate::dialog;
use crate::form::colour_field::error_line;
use crate::form::dialog_fields::{editable_text_field, label, text_field};
use crate::shell::view::dialog_entity::ModuleDialogClicks;
use crate::theme::color;

/// The Dialog's 560px card (16y·port).
const WIDTH: gpui::Pixels = px(560.0);

pub(super) fn render(
    view: &ChangePortViewModel,
    clicks: &ModuleDialogClicks<ChangePortPresenter>,
    cx: &App,
) -> AnyElement {
    let field = if view.overridden.is_some() {
        let noop: dialog::OnClick = std::rc::Rc::new(|_window, _cx| {});
        text_field(
            "change-port-field",
            label(view.port.label.clone()),
            &view.port.text,
            "",
            false,
            noop,
            cx,
        )
    } else {
        editable_text_field(
            "change-port-field",
            label(view.port.label.clone()),
            &view.port,
            clicks.text_edits(None),
            cx,
        )
    };
    let mut fields = vec![
        div().w(px(140.0)).child(field).into_any_element(),
        muted(view.help.clone(), cx),
    ];
    fields.extend(view.refusal.clone().map(|refusal| {
        div()
            .debug_selector(|| "change-port-refusal".to_string())
            .child(error_line(refusal, cx))
            .into_any_element()
    }));
    fields.push(
        dialog::info_panel(
            view.overridden
                .clone()
                .unwrap_or_else(|| view.warning.clone()),
            cx,
        )
        .into_any_element(),
    );
    fields.push(muted(view.footer.clone(), cx));
    let card = div()
        .flex()
        .flex_col()
        .child(dialog::header(view.frame.title.clone(), false, cx))
        .child(dialog::body(fields))
        .child(dialog::action_row(
            [
                div().flex_1().into_any_element(),
                dialog::cancel_button("change-port-cancel", clicks.cancel.clone(), cx)
                    .into_any_element(),
                dialog::confirm_button(
                    "change-port-confirm",
                    view.frame.submit.clone(),
                    view.frame.can_confirm,
                    false,
                    clicks.confirm.clone(),
                    cx,
                )
                .into_any_element(),
            ],
            cx,
        ));
    dialog::overlay(WIDTH, false, card, cx)
}

fn muted(text: String, cx: &App) -> AnyElement {
    div()
        .text_size(px(11.5))
        .text_color(color::muted(cx))
        .child(text)
        .into_any_element()
}
