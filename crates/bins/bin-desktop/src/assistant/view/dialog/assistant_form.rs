//! Add assistant (16y·new, 16y) and Edit assistant (16y·edit) on the shared `crate::dialog`
//! frame: Name with its live inline error, then one row per domain with a three-segment Off ·
//! Read · Read & write, Read & write dim where the domain has no write tool, then Approve changes,
//! a two-segment Ask each time · Don't ask, dim while no domain is on Read & write, its hint
//! replaced by a warning while Don't ask is chosen (ADR-0073). After Create, the address and the
//! whole token, shown once, with **Copy token** and **Done**, a card Rotate token shares. Edit's
//! footer leads with the destructive **Revoke assistant…**, which hands over to Revoke assistant.

use gpui::{AnyElement, App, FontWeight, SharedString, div, prelude::*, px};
use lib_assistant::Access;
use lib_assistant::presenter::{
    AccessField, ApproveField, AssistantField, AssistantFormEvent, AssistantFormPresenter,
    AssistantFormViewModel, CreatedView, DomainRow,
};

use crate::dialog::{self, OnClick};
use crate::form::colour_field::error_line;
use crate::form::dialog_fields::{editable_text_field, label};
use crate::shell::view::dialog_entity::ModuleDialogClicks;
use crate::theme::color;

type Clicks = ModuleDialogClicks<AssistantFormPresenter>;

/// The Dialog's 560px card (16y·new).
const WIDTH: gpui::Pixels = px(560.0);

/// Each domain's three-segment control (16y·new).
const SEGMENTS_WIDTH: f32 = 300.0;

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
    let (id, name_id) = if view.editing {
        ("edit-assistant", "edit-assistant-name")
    } else {
        ("add-assistant", "add-assistant-name")
    };
    let mut fields = vec![
        div()
            .child(editable_text_field(
                name_id,
                label(view.name.label.clone()),
                &view.name,
                clicks.text_edits(Some(AssistantFormEvent::Focus(AssistantField::Name))),
                cx,
            ))
            .children(view.name_error.clone().map(|error| error_line(error, cx)))
            .into_any_element(),
        access_field(&view.access, clicks, cx),
        approve_field(&view.approve, clicks, cx),
        dialog::info_panel(view.callout.clone(), cx).into_any_element(),
    ];
    fields.extend(view.refusal.clone().map(|text| error_line(text, cx)));
    let card = div()
        .flex()
        .flex_col()
        .child(dialog::header(view.frame.title.clone(), false, cx))
        .child(dialog::body(fields))
        .child(dialog::action_row(
            [
                revoke_button(view.revoke.clone(), clicks, cx),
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

/// Edit's **Revoke assistant…** at the footer's left (16y·edit): red text, no fill, apart from
/// Cancel and Save, which the empty slot it fills on Add still pushes right.
fn revoke_button(label: Option<String>, clicks: &Clicks, cx: &App) -> AnyElement {
    let slot = div().flex_1();
    let Some(label) = label else {
        return slot.into_any_element();
    };
    let id = "edit-assistant-revoke";
    let on_click = clicks.send(AssistantFormEvent::Revoke);
    slot.child(
        div()
            .debug_selector(|| id.to_string())
            .id(id)
            .flex_none()
            .cursor_pointer()
            .py(px(8.0))
            .font_weight(FontWeight::EXTRA_BOLD)
            .text_color(color::accent_text(cx))
            .on_click(move |_event, window, cx| on_click(window, cx))
            .child(label),
    )
    .into_any_element()
}

fn access_field(access: &AccessField, clicks: &Clicks, cx: &App) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(label(access.label.clone()))
        .children(
            access
                .rows
                .iter()
                .enumerate()
                .map(|(row, domain)| domain_row(row, domain, access, clicks, cx)),
        )
        .into_any_element()
}

/// One domain: its name, underlined while focused, and its levels.
fn domain_row(
    row: usize,
    domain: &DomainRow,
    access: &AccessField,
    clicks: &Clicks,
    cx: &App,
) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(
            div()
                .text_size(px(13.0))
                .when(domain.focused, |this| {
                    this.underline().font_weight(FontWeight::EXTRA_BOLD)
                })
                .child(domain.label.clone()),
        )
        .child(
            div()
                .flex()
                .w(px(SEGMENTS_WIDTH))
                .border_1()
                .border_color(if domain.focused {
                    color::accent(cx)
                } else {
                    color::divider(cx)
                })
                .children(access.levels.iter().enumerate().map(|(index, level)| {
                    let chosen = level.value == domain.level;
                    let dim = level.value == Access::ReadWrite && domain.no_write.is_some();
                    let selector = format!("assistant-access-{}-{index}", domain.key);
                    div()
                        .debug_selector({
                            let selector = selector.clone();
                            move || selector.clone()
                        })
                        .id(SharedString::from(selector))
                        .cursor_pointer()
                        .flex_1()
                        .flex()
                        .justify_center()
                        .py(px(6.0))
                        .text_size(px(12.0))
                        .when(index > 0, |this| {
                            this.border_l(px(1.0)).border_color(color::divider(cx))
                        })
                        .when(chosen, |this| {
                            this.bg(color::accent(cx)).text_color(color::background(cx))
                        })
                        .when(dim && !chosen, |this| {
                            this.text_color(color::faint_text(cx))
                        })
                        .on_click({
                            let send = clicks.send(AssistantFormEvent::SetLevel(row, level.value));
                            move |_event, window, cx| send(window, cx)
                        })
                        .child(level.label.clone())
                })),
        )
        .into_any_element()
}

/// Approve changes (16y·new): its label and two segments, then its hint, or the warning while
/// Don't ask is chosen.
fn approve_field(approve: &ApproveField, clicks: &Clicks, cx: &App) -> AnyElement {
    let segments = div()
        .flex()
        .w(px(SEGMENTS_WIDTH))
        .border_1()
        .border_color(if approve.focused {
            color::accent(cx)
        } else {
            color::divider(cx)
        })
        .children(approve.choices.iter().enumerate().map(|(index, choice)| {
            let chosen = choice.value == approve.value;
            let selector = format!("assistant-approve-{index}");
            div()
                .debug_selector({
                    let selector = selector.clone();
                    move || selector.clone()
                })
                .id(SharedString::from(selector))
                .cursor_pointer()
                .flex_1()
                .flex()
                .justify_center()
                .py(px(6.0))
                .text_size(px(12.0))
                .when(index > 0, |this| {
                    this.border_l(px(1.0)).border_color(color::divider(cx))
                })
                .when(chosen && !approve.dim, |this| {
                    this.bg(color::accent(cx)).text_color(color::background(cx))
                })
                .when(approve.dim, |this| this.text_color(color::faint_text(cx)))
                .when(chosen && approve.dim, |this| this.underline())
                .on_click({
                    let send = clicks.send(AssistantFormEvent::SetApprove(choice.value));
                    move |_event, window, cx| send(window, cx)
                })
                .child(choice.label.clone())
        }));
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .when(approve.focused, |this| this.underline())
                        .when(approve.dim, |this| this.text_color(color::faint_text(cx)))
                        .child(approve.label.clone()),
                )
                .child(segments),
        )
        .child(
            div()
                .debug_selector(|| "assistant-approve-note".to_string())
                .text_size(px(11.5))
                .text_color(if approve.warning {
                    color::negative_text(cx)
                } else {
                    color::muted(cx)
                })
                .child(approve.note.clone()),
        )
        .into_any_element()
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
    let fields = vec![
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .child(created.name.clone()),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(color::muted(cx))
                    .child(created.access.clone()),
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

/// The name, each domain's level, the focused field, Approve changes, Edit's Revoke button and,
/// after Create, the address and token.
pub(super) fn readback(view: &AssistantFormViewModel) -> Vec<(&'static str, String)> {
    let levels = view
        .access
        .rows
        .iter()
        .map(|row| format!("{}={:?}", row.key, row.level))
        .collect::<Vec<_>>()
        .join(",");
    let mut values = vec![
        ("name", view.name.text.clone()),
        ("access", levels),
        ("focused", format!("{:?}", view.focused)),
        ("approve", format!("{:?}", view.approve.value)),
        ("approve_dim", view.approve.dim.to_string()),
        ("approve_warning", view.approve.warning.to_string()),
        ("name_error", view.name_error.clone().unwrap_or_default()),
        ("refusal", view.refusal.clone().unwrap_or_default()),
        ("revoke", view.revoke.clone().unwrap_or_default()),
    ];
    if let Some(created) = &view.created {
        values.push(("address", created.address.clone()));
        values.push(("token", created.token.clone()));
    }
    values
}
