//! The detail pane docked beside Settings › AI assistants at X-Large (DESKTOP-148), drawn from the
//! page view model's [`AssistantsPane`] as the Units pane is: 400px on the pane background behind
//! a 2px left rule, each group a caps label over a 2px rule, fact rows, and 112 × 34px buttons
//! sending their events to the page.

use gpui::{AnyElement, App, SharedString, div, prelude::*, px};
use lib_assistant::presenter::{
    ActivityGroup, AssistantGroup, AssistantsPane, Fact, LogAccessRow, PaneButton, PaneGroup,
    ServerGroup,
};

use crate::assistant::AssistantsPage;
use crate::shell::view::page_clicks::PageClicks;
use crate::theme::color;

/// `width:400px` at the View's right edge.
const PANE_WIDTH: gpui::Pixels = px(400.0);
/// Every pane button is 112 x 34px, so three fill the 368px row with 8px gaps.
const PANE_BUTTON_WIDTH: gpui::Pixels = px(112.0);
const PANE_BUTTON_HEIGHT: gpui::Pixels = px(34.0);

pub fn detail_pane(
    pane: &AssistantsPane,
    clicks: &PageClicks<AssistantsPage>,
    cx: &App,
) -> AnyElement {
    div()
        .debug_selector(|| "settings-assistants-pane".to_string())
        .id("settings-assistants-pane")
        .w(PANE_WIDTH)
        .flex_none()
        .h_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .bg(color::chrome(cx))
        .border_l(px(2.0))
        .border_color(color::structural_rule(cx))
        .children(pane.groups.iter().map(|group| match group {
            PaneGroup::Assistant(assistant) => assistant_group(assistant, group.slug(), clicks, cx),
            PaneGroup::Server(server) => server_group(server, group.slug(), clicks, cx),
            PaneGroup::Activity(activity) => activity_group(activity, group.slug(), cx),
        }))
        .into_any_element()
}

/// A group: a caps label over a 2px rule, then the body.
fn pane_group(label: &str, body: impl IntoElement, slug: &'static str, cx: &App) -> AnyElement {
    div()
        .debug_selector(move || format!("settings-assistants-pane-{slug}"))
        .flex()
        .flex_col()
        .child(
            div()
                .px(px(16.0))
                .pt(px(14.0))
                .pb(px(8.0))
                .border_b(px(2.0))
                .border_color(color::structural_rule(cx))
                .font_weight(gpui::FontWeight::EXTRA_BOLD)
                .text_size(px(10.0))
                .child(lib_locale::format::upper(label)),
        )
        .child(
            div()
                .px(px(16.0))
                .pt(px(12.0))
                .pb(px(16.0))
                .flex()
                .flex_col()
                .child(body),
        )
        .into_any_element()
}

/// A fact row: the label muted, the value right-aligned.
fn fact(fact: &Fact, cx: &App) -> impl IntoElement {
    div()
        .flex()
        .justify_between()
        .gap(px(12.0))
        .py(px(5.0))
        .border_b(px(1.0))
        .border_color(color::hairline(cx))
        .text_size(px(12.0))
        .child(
            div()
                .flex_none()
                .text_color(color::muted(cx))
                .child(fact.label.clone()),
        )
        .child(
            div()
                .min_w(px(0.0))
                .text_align(gpui::TextAlign::Right)
                .child(fact.value.clone()),
        )
}

fn buttons(
    buttons: &[PaneButton],
    clicks: &PageClicks<AssistantsPage>,
    cx: &App,
) -> impl IntoElement {
    div()
        .flex()
        .flex_wrap()
        .gap(px(8.0))
        .mt(px(12.0))
        .children(buttons.iter().map(|button| {
            let id = SharedString::from(format!("settings-assistants-pane-{}", button.slug));
            let on_click = clicks.send(button.event.clone());
            div()
                .debug_selector({
                    let id = id.clone();
                    move || id.to_string()
                })
                .id(id)
                .cursor_pointer()
                .w(PANE_BUTTON_WIDTH)
                .h(PANE_BUTTON_HEIGHT)
                .flex()
                .items_center()
                .px(px(10.0))
                .border_1()
                .border_color(color::border(cx))
                .bg(color::background(cx))
                .font_weight(gpui::FontWeight::EXTRA_BOLD)
                .text_size(px(12.0))
                .whitespace_nowrap()
                .on_click(on_click)
                .child(button.label.clone())
        }))
}

/// The Log access row (ADR-0079): the label muted, then its state in words and a 36×18 toggle
/// (none for an Override, which names why), over a muted line saying what the log can hold.
fn log_access_row(
    row: &LogAccessRow,
    clicks: &PageClicks<AssistantsPage>,
    cx: &App,
) -> impl IntoElement {
    let value = div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(row.value.clone())
        .children(row.toggle.clone().map(|event| {
            let on = row.on;
            div()
                .debug_selector(|| "settings-assistants-pane-log-access".to_string())
                .id("settings-assistants-pane-log-access")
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
                .on_click(clicks.send(event))
                .child(div().size(px(12.0)).bg(if on {
                    color::background(cx)
                } else {
                    color::foreground(cx)
                }))
        }));
    div()
        .debug_selector(|| "settings-assistants-pane-log".to_string())
        .flex()
        .flex_col()
        .py(px(5.0))
        .border_b(px(1.0))
        .border_color(color::hairline(cx))
        .text_size(px(12.0))
        .child(
            div()
                .flex()
                .justify_between()
                .items_center()
                .gap(px(12.0))
                .child(
                    div()
                        .flex_none()
                        .text_color(color::muted(cx))
                        .child(row.label.clone()),
                )
                .child(value),
        )
        .children(row.overridden.clone().map(|why| {
            div()
                .mt(px(4.0))
                .text_size(px(11.0))
                .text_color(color::muted(cx))
                .child(why)
        }))
        .child(
            div()
                .mt(px(4.0))
                .text_size(px(11.0))
                .text_color(color::faint_text(cx))
                .child(row.hint.clone()),
        )
}

/// The Assistant's 15px name over where it comes from, its facts and Log access, the line pointing
/// to This Ledger › Permissions, then Rotate token and Revoke (none for an Override).
fn assistant_group(
    group: &AssistantGroup,
    slug: &'static str,
    clicks: &PageClicks<AssistantsPage>,
    cx: &App,
) -> AnyElement {
    let body = div()
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .flex_col()
                .mb(px(8.0))
                .child(
                    div()
                        .font_weight(gpui::FontWeight::EXTRA_BOLD)
                        .text_size(px(15.0))
                        .line_height(gpui::relative(1.25))
                        .child(group.title.clone()),
                )
                .child(
                    div()
                        .mt(px(2.0))
                        .text_size(px(11.5))
                        .text_color(color::muted(cx))
                        .child(group.meta.clone()),
                ),
        )
        .children(group.facts.iter().map(|row| fact(row, cx)))
        .child(log_access_row(&group.log_access, clicks, cx))
        .child(
            div()
                .debug_selector(|| "settings-assistants-pane-permissions".to_string())
                .mt(px(10.0))
                .text_size(px(12.0))
                .child(group.permissions.clone()),
        )
        .when(!group.buttons.is_empty(), |this| {
            this.child(buttons(&group.buttons, clicks, cx))
        });
    pane_group(&group.heading, body, slug, cx)
}

fn server_group(
    group: &ServerGroup,
    slug: &'static str,
    clicks: &PageClicks<AssistantsPage>,
    cx: &App,
) -> AnyElement {
    let body = div()
        .flex()
        .flex_col()
        .children(group.facts.iter().map(|row| fact(row, cx)))
        .when(!group.buttons.is_empty(), |this| {
            this.child(buttons(&group.buttons, clicks, cx))
        });
    pane_group(&group.heading, body, slug, cx)
}

/// This session's outcomes, newest first, each a 12px row with a 38px tabular time.
fn activity_group(group: &ActivityGroup, slug: &'static str, cx: &App) -> AnyElement {
    let body = div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .children(group.lines.iter().map(|line| {
            div()
                .flex()
                .gap(px(8.0))
                .text_size(px(12.0))
                .child(
                    div()
                        .w(px(38.0))
                        .flex_none()
                        .text_color(color::muted(cx))
                        .child(line.time.clone()),
                )
                .child(div().child(line.text.clone()))
        }))
        .child(
            div()
                .mt(px(6.0))
                .text_size(px(11.0))
                .text_color(color::faint_text(cx))
                .child(group.note.clone()),
        );
    pane_group(&group.heading, body, slug, cx)
}
