//! Add assistant (16y·new, 16y) on the shared `crate::dialog` frame: Name with its help and its
//! live inline error, then the line saying what it may do is set per Ledger on Settings ›
//! Permissions (#1828, ADR-0076). After Create, the address and the whole token, shown once, with
//! **Copy token** and **Done**, a card Rotate token shares, ending with where to set what the
//! Assistant may do on the Open Ledger.

use gpui::{AnyElement, App, FontWeight, SharedString, div, prelude::*, px};
use lib_assistant::presenter::{
    AssistantFormEvent, AssistantFormPresenter, AssistantFormViewModel, CreatedView,
};

use crate::dialog::{self, OnClick};
use crate::form::colour_field::error_line;
use crate::form::dialog_fields::{editable_text_field, label};
use crate::shell::view::dialog_entity::ModuleDialogClicks;
use crate::theme::color;

type Clicks = ModuleDialogClicks<AssistantFormPresenter>;

/// The Dialog's 560px card (16y·new).
const WIDTH: gpui::Pixels = px(560.0);

pub(super) fn render(view: &AssistantFormViewModel, clicks: &Clicks, cx: &App) -> AnyElement {
    match &view.created {
        Some(created) => token_card(
            created,
            clicks.send(AssistantFormEvent::CopyToken),
            clicks.confirm.clone(),
            cx,
        ),
        None => form_card(view, clicks, cx),
    }
}

fn form_card(view: &AssistantFormViewModel, clicks: &Clicks, cx: &App) -> AnyElement {
    let id = "add-assistant";
    let mut fields = vec![
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(editable_text_field(
                "add-assistant-name",
                label(view.name.label.clone()),
                &view.name,
                clicks.text_edits(None),
                cx,
            ))
            .children(view.name_error.clone().map(|error| error_line(error, cx)))
            .child(
                div()
                    .debug_selector(|| "add-assistant-name-help".to_string())
                    .text_size(px(11.5))
                    .text_color(color::muted(cx))
                    .child(view.name_help.clone()),
            )
            .into_any_element(),
        div()
            .debug_selector(|| "add-assistant-permissions".to_string())
            .text_size(px(12.5))
            .text_color(color::muted(cx))
            .child(view.callout.clone())
            .into_any_element(),
    ];
    fields.extend(view.refusal.clone().map(|text| error_line(text, cx)));
    let card = div()
        .flex()
        .flex_col()
        .child(dialog::header(view.frame.title.clone(), false, cx))
        .child(dialog::body(fields))
        .child(dialog::action_row(
            [
                div().flex_1().into_any_element(),
                dialog::cancel_button(
                    SharedString::from(format!("{id}-cancel")),
                    clicks.cancel.clone(),
                    cx,
                )
                .into_any_element(),
                dialog::confirm_button(
                    SharedString::from(format!("{id}-confirm")),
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

/// Add assistant after Create (16y), and Rotate token after Rotate (16y·rotated): the Assistant as
/// kept, then the connection details with the token shown once. `copy` copies the token and `done`
/// closes.
pub(super) fn token_card(
    created: &CreatedView,
    copy: OnClick,
    done: OnClick,
    cx: &App,
) -> AnyElement {
    let details = div()
        .flex()
        .flex_col()
        .border_1()
        .border_color(color::border(cx))
        .child(copy_row(&created.address_label, &created.address, None, cx))
        .child(copy_row(
            &created.token_label,
            &created.token,
            Some((created.copy.clone(), copy.clone())),
            cx,
        ));
    let mut fields = vec![
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .child(created.name.clone()),
            )
            .into_any_element(),
        details.into_any_element(),
        div()
            .debug_selector(|| "assistant-shown-once".to_string())
            .text_size(px(11.5))
            .text_color(color::negative_text(cx))
            .child(created.shown_once.clone())
            .into_any_element(),
        dialog::info_panel(created.callout.clone(), cx).into_any_element(),
    ];
    fields.extend(created.permissions.clone().map(|line| {
        div()
            .debug_selector(|| "assistant-created-permissions".to_string())
            .pt(px(10.0))
            .border_t(px(1.0))
            .border_color(color::hairline(cx))
            .text_size(px(12.5))
            .child(line)
            .into_any_element()
    }));
    let hover = color::hover(cx);
    let card = div()
        .flex()
        .flex_col()
        .child(dialog::header(created.title.clone(), false, cx))
        .child(dialog::body(fields))
        .child(dialog::action_row(
            [
                div()
                    .debug_selector(|| "assistant-copy-token".to_string())
                    .id("assistant-copy-token")
                    .cursor_pointer()
                    .py(px(8.0))
                    .px(px(16.0))
                    .border_1()
                    .border_color(color::border(cx))
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .hover(move |style| style.bg(hover))
                    .on_click(move |_event, window, cx| copy(window, cx))
                    .child(created.copy_token.clone())
                    .into_any_element(),
                dialog::confirm_button(
                    "assistant-done",
                    created.done.clone(),
                    true,
                    false,
                    done,
                    cx,
                )
                .into_any_element(),
            ],
            cx,
        ));
    dialog::overlay(WIDTH, false, card, cx)
}

/// A connection detail: a 62px label cell, the value whole, and the token's underlined **Copy**.
fn copy_row(label: &str, value: &str, copy: Option<(String, OnClick)>, cx: &App) -> AnyElement {
    div()
        .flex()
        .items_center()
        .child(
            div()
                .w(px(62.0))
                .flex_none()
                .px(px(8.0))
                .py(px(8.0))
                .bg(color::chrome(cx))
                .text_size(px(11.0))
                .font_weight(FontWeight::EXTRA_BOLD)
                .child(label.to_owned()),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .px(px(8.0))
                .text_size(px(12.0))
                .child(value.to_owned()),
        )
        .children(copy.map(|(text, copy)| {
            div()
                .debug_selector(|| "assistant-copy".to_string())
                .id("assistant-copy")
                .cursor_pointer()
                .px(px(8.0))
                .underline()
                .text_size(px(12.0))
                .on_click(move |_event, window, cx| copy(window, cx))
                .child(text)
        }))
        .into_any_element()
}

/// The name, its error and, after Create, the address, the token and the pointer to Permissions.
pub(super) fn readback(view: &AssistantFormViewModel) -> Vec<(&'static str, String)> {
    let mut values = vec![
        ("name", view.name.text.clone()),
        ("name_error", view.name_error.clone().unwrap_or_default()),
        ("refusal", view.refusal.clone().unwrap_or_default()),
    ];
    if let Some(created) = &view.created {
        values.push(("address", created.address.clone()));
        values.push(("token", created.token.clone()));
        values.push((
            "permissions",
            created.permissions.clone().unwrap_or_default(),
        ));
    }
    values
}
