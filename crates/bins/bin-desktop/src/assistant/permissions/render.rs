//! Draws Settings › Permissions from the Presenter's view model, as DESKTOP-226 stacks it: the
//! ASSISTANTS table (NAME · ACCESS ON THIS LEDGER · LAST USED HERE), each name not on this device
//! tagged, and its note, then the selected Assistant's domains, each with its three-segment Off ·
//! Read · Read & write (Read & write dim where the domain has no write tool), Approve changes and
//! **Remove from this Ledger…**. Every click is an event sent to the Presenter, so a click and its
//! key reach the same handler.

use gpui::{AnyElement, App, FontWeight, SharedString, div, prelude::*, px};
use lib_assistant::Access;
use lib_assistant::presenter::{
    PermissionApprove, PermissionDetail, PermissionDomain, PermissionRow, PermissionsPageEvent,
    PermissionsPageViewModel,
};
use lib_locale::format::upper;

use super::PermissionsPage;
use crate::shell::view::page_clicks::PageClicks;
use crate::theme::color;

type Clicks = PageClicks<PermissionsPage>;

/// ACCESS ON THIS LEDGER and LAST USED HERE's widths; NAME takes the rest (DESKTOP-226).
const ACCESS_WIDTH: f32 = 240.0;
const LAST_USED_WIDTH: f32 = 160.0;
/// Each domain's and Approve changes' segments (DESKTOP-226).
const SEGMENTS_WIDTH: f32 = 340.0;

/// The heading's meta: how many Assistants have access to this Ledger.
pub(super) fn heading_meta(view: &PermissionsPageViewModel, cx: &App) -> AnyElement {
    div()
        .debug_selector(|| "settings-permissions-count".to_string())
        .text_color(color::muted(cx))
        .child(view.count.clone())
        .into_any_element()
}

/// A row's selector: its name key, spaces as `-`.
pub(super) fn row_selector(key: &str) -> String {
    format!("settings-permissions-row-{}", key.replace(' ', "-"))
}

pub(super) fn page(
    view: &PermissionsPageViewModel,
    clicks: &Clicks,
    focused: bool,
    cx: &App,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(28.0))
        .child(assistants_block(view, clicks, focused, cx))
        .children(
            view.detail
                .as_ref()
                .map(|detail| detail_block(detail, clicks, cx)),
        )
        .into_any_element()
}

/// A block's caps header over its 2px rule.
fn block_header(text: &str, cx: &App) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .pb(px(6.0))
        .mb(px(10.0))
        .border_b(px(2.0))
        .border_color(color::structural_rule(cx))
        .child(
            div()
                .font_weight(FontWeight::EXTRA_BOLD)
                .text_size(px(10.0))
                .text_color(color::muted(cx))
                .child(upper(text)),
        )
}

fn assistants_block(
    view: &PermissionsPageViewModel,
    clicks: &Clicks,
    focused: bool,
    cx: &App,
) -> impl IntoElement {
    let last = view.rows.len().saturating_sub(1);
    let list_focused =
        focused && view.focus == lib_assistant::presenter::PermissionsFocus::Assistants;
    div()
        .flex()
        .flex_col()
        .child(block_header(&view.heading, cx))
        .children(view.empty.clone().map(|empty| {
            div()
                .debug_selector(|| "settings-permissions-empty".to_string())
                .text_color(color::muted(cx))
                .child(empty)
        }))
        .when(!view.rows.is_empty(), |this| {
            this.child(
                div()
                    .flex()
                    .flex_col()
                    .border_1()
                    .border_color(color::border(cx))
                    .children(view.rows.iter().enumerate().map(|(position, row)| {
                        assistant_row(
                            row,
                            clicks,
                            position == last,
                            view.selected.as_deref() == Some(row.key.as_str()),
                            list_focused,
                            cx,
                        )
                    })),
            )
        })
        .child(
            div()
                .mt(px(8.0))
                .text_size(px(11.5))
                .text_color(color::muted(cx))
                .child(view.note.clone()),
        )
}

/// The selected row is inverted while the list has the keyboard and only tinted otherwise.
fn assistant_row(
    row: &PermissionRow,
    clicks: &Clicks,
    last: bool,
    selected: bool,
    focused: bool,
    cx: &App,
) -> impl IntoElement {
    let inverted = selected && focused;
    let hover = color::hover(cx);
    let secondary = if inverted {
        color::selection_muted(cx)
    } else {
        color::muted(cx)
    };
    let selector = row_selector(&row.key);
    div()
        .debug_selector({
            let selector = selector.clone();
            move || selector.clone()
        })
        .id(SharedString::from(selector))
        .cursor_pointer()
        .flex()
        .items_center()
        .p(px(10.0))
        .text_size(px(12.5))
        .when(!last, |this| {
            this.border_b(px(1.0)).border_color(color::hairline(cx))
        })
        .when(selected && !focused, |this| this.bg(color::chrome(cx)))
        .when(inverted, |this| {
            this.bg(color::foreground(cx))
                .text_color(color::selection_text(cx))
        })
        .when(!selected, |this| this.hover(move |style| style.bg(hover)))
        .on_click(clicks.row(PermissionsPageEvent::Select(row.key.clone())))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .truncate()
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .child(row.name.clone()),
                )
                .children(
                    row.not_on_device
                        .clone()
                        .map(|tag| div().text_size(px(10.5)).text_color(secondary).child(tag)),
                ),
        )
        .child(div().w(px(ACCESS_WIDTH)).child(row.summary.clone()))
        .child(
            div()
                .w(px(LAST_USED_WIDTH))
                .text_color(secondary)
                .child(row.last_used.clone()),
        )
}

fn detail_block(detail: &PermissionDetail, clicks: &Clicks, cx: &App) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(block_header(&detail.heading, cx).mb(px(0.0)))
        .children(detail.not_on_device.clone().map(|note| {
            div()
                .debug_selector(|| "settings-permissions-not-on-device".to_string())
                .text_size(px(12.0))
                .text_color(color::muted(cx))
                .child(note)
        }))
        .children(
            detail
                .domains
                .iter()
                .map(|domain| domain_row(domain, detail, clicks, cx)),
        )
        .child(approve_field(&detail.approve, clicks, cx))
        .children(detail.remove.clone().map(|label| {
            div().flex().child(
                div()
                    .debug_selector(|| "settings-permissions-remove".to_string())
                    .id("settings-permissions-remove")
                    .cursor_pointer()
                    .mt(px(8.0))
                    .h(px(34.0))
                    .px(px(14.0))
                    .flex()
                    .items_center()
                    .border_1()
                    .border_color(color::negative_text(cx))
                    .text_color(color::negative_text(cx))
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .on_click(clicks.send(PermissionsPageEvent::Remove))
                    .child(label),
            )
        }))
}

/// One domain: its name, underlined while the keyboard is on it, and its levels.
fn domain_row(
    domain: &PermissionDomain,
    detail: &PermissionDetail,
    clicks: &Clicks,
    cx: &App,
) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(12.0))
        .child(
            div()
                .w(px(160.0))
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
                .children(detail.levels.iter().enumerate().map(|(index, level)| {
                    let chosen = level.value == domain.level;
                    let dim = level.value == Access::ReadWrite && domain.no_write.is_some();
                    let selector = format!("settings-permissions-level-{}-{index}", domain.key);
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
                        .on_click(clicks.row(PermissionsPageEvent::SetLevel {
                            domain: domain.key.clone(),
                            level: level.value,
                        }))
                        .child(level.label.clone())
                })),
        )
        .into_any_element()
}

/// Approve changes: its label and two segments, then its hint, or the warning while Don't ask is
/// chosen; dim while no domain is on Read & write.
fn approve_field(approve: &PermissionApprove, clicks: &Clicks, cx: &App) -> AnyElement {
    let segments = div()
        .flex()
        .w(px(SEGMENTS_WIDTH))
        .border_1()
        .border_color(color::divider(cx))
        .children(approve.choices.iter().enumerate().map(|(index, choice)| {
            let chosen = choice.value == approve.value;
            let selector = format!("settings-permissions-approve-{index}");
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
                .on_click(clicks.row(PermissionsPageEvent::SetApprove(choice.value)))
                .child(choice.label.clone())
        }));
    div()
        .mt(px(6.0))
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(
                    div()
                        .w(px(160.0))
                        .text_size(px(13.0))
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .when(approve.dim, |this| this.text_color(color::faint_text(cx)))
                        .child(approve.label.clone()),
                )
                .child(segments),
        )
        .child(
            div()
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
