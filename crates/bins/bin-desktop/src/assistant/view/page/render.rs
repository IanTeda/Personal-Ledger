//! Draws Settings › AI assistants (16v, DESKTOP-161) from the Presenter's view model: the
//! ASSISTANT ACCESS · MCP SERVER block, a Server row with its state dot, words and a 36×18 switch,
//! the reason and the no-Ledger note under it, then the ASSISTANTS block with its square **+**
//! over the NAME · ACCESS · ADDED · LAST USED table, and the footnote.
//!
//! Every click is an event sent to the Presenter, so the keys (`s`, `n`, `e`, `x`) and the mouse
//! reach the same handlers: a click selects a row, a double-click edits it.

use gpui::{AnyElement, App, ClickEvent, FontWeight, Rgba, SharedString, div, prelude::*, px};
use lib_assistant::presenter::{
    AssistantRow, AssistantsPageEvent, AssistantsPageViewModel, ServerBlock, ServerState,
};
use lib_locale::format::upper;

use crate::assistant::AssistantsPage;
use crate::shell::view::page_clicks::PageClicks;
use crate::theme::color;

/// ACCESS, ADDED and LAST USED's widths; NAME takes the rest (16v).
const ACCESS_WIDTH: f32 = 260.0;
const ADDED_WIDTH: f32 = 120.0;
const LAST_USED_WIDTH: f32 = 130.0;

/// The heading's meta: how many Assistants the device keeps.
pub(super) fn heading_meta(view: &AssistantsPageViewModel, cx: &App) -> AnyElement {
    div()
        .text_color(color::muted(cx))
        .child(view.count.clone())
        .into_any_element()
}

pub(super) fn page(
    view: &AssistantsPageViewModel,
    clicks: &PageClicks<AssistantsPage>,
    focused: bool,
    cx: &App,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(32.0))
        .child(server_block(&view.server, clicks, cx))
        .child(assistants_block(view, clicks, focused, cx))
        .child(
            div()
                .max_w(px(640.0))
                .text_size(px(11.5))
                .text_color(color::muted(cx))
                .child(view.footnote.clone()),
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

fn server_block(
    server: &ServerBlock,
    clicks: &PageClicks<AssistantsPage>,
    cx: &App,
) -> impl IntoElement {
    let dot: Rgba = match server.state {
        ServerState::On => color::positive(cx),
        ServerState::NotRunning => color::negative(cx),
        ServerState::Off => color::faint_text(cx),
    };
    div()
        .flex()
        .flex_col()
        .child(block_header(&server.heading, cx))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(
                    div()
                        .w(px(160.0))
                        .text_color(color::muted(cx))
                        .child(server.label.clone()),
                )
                .child(div().size(px(8.0)).rounded_full().bg(dot))
                .child(
                    div()
                        .debug_selector(|| "settings-assistants-server-status".to_string())
                        .flex_1()
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .child(server.status.clone()),
                )
                .child(switch(server.switch_on, clicks, cx)),
        )
        .children(server.reason.clone().map(|reason| {
            div()
                .debug_selector(|| "settings-assistants-server-reason".to_string())
                .mt(px(6.0))
                .pl(px(172.0))
                .text_size(px(11.5))
                .text_color(color::negative_text(cx))
                .child(reason)
        }))
        .children(server.no_ledger.clone().map(|note| {
            div()
                .mt(px(6.0))
                .pl(px(172.0))
                .text_size(px(11.5))
                .text_color(color::muted(cx))
                .child(note)
        }))
}

/// The 36×18 switch, filled with its knob at the right while on.
fn switch(on: bool, clicks: &PageClicks<AssistantsPage>, cx: &App) -> impl IntoElement {
    div()
        .debug_selector(|| "settings-assistants-switch".to_string())
        .id("settings-assistants-switch")
        .cursor_pointer()
        .flex_none()
        .w(px(36.0))
        .h(px(18.0))
        .p(px(2.0))
        .flex()
        .items_center()
        .when(on, |this| this.justify_end())
        .border_1()
        .border_color(color::foreground(cx))
        .when(on, |this| this.bg(color::foreground(cx)))
        .on_click(clicks.send(AssistantsPageEvent::ToggleServer))
        .child(div().size(px(12.0)).bg(if on {
            color::background(cx)
        } else {
            color::foreground(cx)
        }))
}

fn assistants_block(
    view: &AssistantsPageViewModel,
    clicks: &PageClicks<AssistantsPage>,
    focused: bool,
    cx: &App,
) -> impl IntoElement {
    let last = view.rows.len().saturating_sub(1);
    div()
        .flex()
        .flex_col()
        .child(block_header(&view.table_heading, cx).child(add_button(view, clicks, cx)))
        .children(view.load_error.clone().map(|error| {
            div()
                .debug_selector(|| "settings-assistants-load-error".to_string())
                .mb(px(10.0))
                .text_size(px(12.0))
                .text_color(color::negative_text(cx))
                .child(error)
        }))
        .children(view.empty.clone().map(|empty| {
            div()
                .debug_selector(|| "settings-assistants-empty".to_string())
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
                    .child(table_header(view, cx))
                    .children(view.rows.iter().enumerate().map(|(position, row)| {
                        assistant_row(
                            row,
                            clicks,
                            position == last,
                            view.selected == Some(row.id),
                            focused,
                            cx,
                        )
                    })),
            )
        })
}

/// The square 26px **+**, Unavailable while `assistants.conf` won't read.
fn add_button(
    view: &AssistantsPageViewModel,
    clicks: &PageClicks<AssistantsPage>,
    cx: &App,
) -> impl IntoElement {
    let hover = color::muted(cx);
    let available = view.add_available;
    div()
        .debug_selector(|| "settings-assistants-add".to_string())
        .id("settings-assistants-add")
        .flex_none()
        .size(px(26.0))
        .flex()
        .items_center()
        .justify_center()
        .font_weight(FontWeight::EXTRA_BOLD)
        .when(available, |this| {
            this.cursor_pointer()
                .bg(color::foreground(cx))
                .text_color(color::selection_text(cx))
                .hover(move |style| style.bg(hover))
                .on_click(clicks.send(AssistantsPageEvent::New))
        })
        .when(!available, |this| {
            this.bg(color::chrome(cx)).text_color(color::faint_text(cx))
        })
        .child("+")
}

fn table_header(view: &AssistantsPageViewModel, cx: &App) -> impl IntoElement {
    div()
        .flex()
        .px(px(10.0))
        .py(px(6.0))
        .bg(color::chrome(cx))
        .border_b(px(1.0))
        .border_color(color::border(cx))
        .font_weight(FontWeight::EXTRA_BOLD)
        .text_size(px(10.0))
        .text_color(color::muted(cx))
        .child(div().flex_1().child(upper(&view.column_name)))
        .child(div().w(px(ACCESS_WIDTH)).child(upper(&view.column_access)))
        .child(div().w(px(ADDED_WIDTH)).child(upper(&view.column_added)))
        .child(
            div()
                .w(px(LAST_USED_WIDTH))
                .child(upper(&view.column_last_used)),
        )
}

/// The selected row is inverted while the page has focus and only tinted while the index does.
fn assistant_row(
    row: &AssistantRow,
    clicks: &PageClicks<AssistantsPage>,
    last: bool,
    selected: bool,
    focused: bool,
    cx: &App,
) -> impl IntoElement {
    let id = row.id;
    let inverted = selected && focused;
    let hover = color::hover(cx);
    let secondary = if inverted {
        color::selection_muted(cx)
    } else {
        color::muted(cx)
    };
    let select = clicks.row(AssistantsPageEvent::Select(id));
    let edit = clicks.row(AssistantsPageEvent::EditRow(id));
    let selector = format!("settings-assistants-row-{}", id.0);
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
        .on_click(move |event: &ClickEvent, window, cx| {
            if event.click_count() >= 2 {
                edit(event, window, cx);
            } else {
                select(event, window, cx);
            }
        })
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .truncate()
                .font_weight(FontWeight::EXTRA_BOLD)
                .child(row.name.clone()),
        )
        .child(div().w(px(ACCESS_WIDTH)).child(row.access.clone()))
        .child(
            div()
                .w(px(ADDED_WIDTH))
                .text_color(secondary)
                .child(row.added.clone()),
        )
        .child(
            div()
                .w(px(LAST_USED_WIDTH))
                .text_color(secondary)
                .child(row.last_used.clone()),
        )
}
