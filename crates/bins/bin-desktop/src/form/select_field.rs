//! The shared dropdown (the Desktop Accounts map's "select control" decision): a closed field
//! showing the current value and a `▾`, opening a list that **floats** over what lies beneath it
//! (#1530), so opening it never changes the height of its Dialog, page or row. The list shows at
//! most [`crate::form::select::MAX_VISIBLE_ROWS`] rows and scrolls with the highlight; where it
//! goes, and the backdrop that closes it on a click outside, are `crate::form::floating_list`'s.
//!
//! A pure render-helper over `crate::form::select::SelectState`; `Root` owns the state and the keys.
//! A read-only variant shows fixed text and takes no clicks (Institution while Type is Cash).

use std::rc::Rc;

use gpui::{AnyElement, App, SharedString, Window, div, prelude::*, px};

use gpui_component::Sizable as _;

use crate::assets::icon::DesktopIcon;
use crate::form::floating_list::{self, Anchor, FloatingList};
use crate::{dialog, form::select::SelectState, theme::color};

pub type OnOptionClick = Rc<dyn Fn(usize, &mut Window, &mut App)>;

pub struct SelectFieldProps<'a> {
    pub id: SharedString,
    /// Drawn above the field; an empty label draws none (a table cell's select).
    pub label: SharedString,
    pub options: &'a [String],
    pub state: &'a SelectState,
    pub focused: bool,
    /// Keeps the accent border on while unfocused: 7e's source select marks the Tag that goes.
    pub accent: bool,
    /// `Some` makes the field read-only, showing this text instead of the value.
    pub read_only: Option<SharedString>,
    pub on_field_click: dialog::OnClick,
    pub on_option_click: OnOptionClick,
    /// A mouse-down outside the open list: closes it without choosing, as `esc` does. `None`
    /// sends `on_field_click`, a click on the open field, which closes it.
    pub on_dismiss: Option<dialog::OnClick>,
}

/// A select's padding and text sizes: the form's, or a table cell's.
#[derive(Clone, Copy)]
struct Metrics {
    field_padding: (gpui::Pixels, gpui::Pixels),
    row_padding: (gpui::Pixels, gpui::Pixels),
    text_size: gpui::Pixels,
    icon_size: gpui::Pixels,
}

const REGULAR: Metrics = Metrics {
    field_padding: (px(8.0), px(10.0)),
    row_padding: (px(6.0), px(10.0)),
    text_size: px(13.0),
    icon_size: px(14.0),
};

/// The table cell's size (`padding: 5px 6px`, 12px text), as the Import step draws it.
const COMPACT: Metrics = Metrics {
    field_padding: (px(5.0), px(6.0)),
    row_padding: (px(4.0), px(6.0)),
    text_size: px(12.0),
    icon_size: px(10.0),
};

/// A select drawn in two parts: the labelled field, and its open list floating at the field, for
/// a caller that places the list itself.
pub struct SelectParts {
    pub field: AnyElement,
    pub list: Option<AnyElement>,
}

/// The select, its open list drawn over everything else.
pub fn render(props: SelectFieldProps<'_>, cx: &App) -> AnyElement {
    deferred(drawn(props, REGULAR, cx))
}

/// [`render`] at a table cell's size.
pub fn render_compact(props: SelectFieldProps<'_>, cx: &App) -> AnyElement {
    deferred(drawn(props, COMPACT, cx))
}

fn deferred(SelectParts { field, list }: SelectParts) -> AnyElement {
    div()
        .flex_1()
        .min_w(px(0.0))
        .child(field)
        .children(list.map(|list| gpui::deferred(list).with_priority(1)))
        .into_any_element()
}

/// The select as [`SelectParts`], for a caller already drawing in a deferred layer (the
/// Transactions filter popover), which can't defer the list again: it draws the list after
/// everything the list should cover.
pub fn parts(props: SelectFieldProps<'_>, cx: &App) -> SelectParts {
    drawn(props, REGULAR, cx)
}

fn drawn(props: SelectFieldProps<'_>, metrics: Metrics, cx: &App) -> SelectParts {
    let SelectFieldProps {
        id,
        label,
        options,
        state,
        focused,
        accent,
        read_only,
        on_field_click,
        on_option_click,
        on_dismiss,
    } = props;
    let shown = state.is_open() && read_only.is_none() && !floating_list::lists_hidden(cx);
    // Only a floating list reads where its field is.
    let anchor = shown.then(Anchor::default);
    let on_dismiss = on_dismiss.unwrap_or_else(|| on_field_click.clone());

    let text = read_only
        .as_ref()
        .map(SharedString::as_str)
        .or_else(|| state.value())
        .unwrap_or("")
        .to_string();

    let mut field = div()
        .id(id.clone())
        .debug_selector({
            let id = id.clone();
            move || id.to_string()
        })
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .w_full()
        .py(metrics.field_padding.0)
        .px(metrics.field_padding.1)
        .border_1()
        .border_color(if (focused || accent) && read_only.is_none() {
            color::accent(cx)
        } else {
            color::border(cx)
        })
        .text_size(metrics.text_size)
        .child(div().min_w(px(0.0)).truncate().child(text))
        .child(
            if state.is_open() {
                DesktopIcon::ChevronUp
            } else {
                DesktopIcon::ChevronDown
            }
            .icon()
            .flex_none()
            .with_size(metrics.icon_size)
            .text_color(color::muted(cx)),
        );
    field = if read_only.is_some() {
        field
            .bg(color::chrome(cx))
            .text_color(color::faint_text(cx))
    } else {
        field
            .bg(color::background(cx))
            .cursor_pointer()
            // The click is the select's alone: a row beneath it doesn't take it too.
            .on_click(move |_event, window, cx| {
                cx.stop_propagation();
                on_field_click(window, cx);
            })
    };

    let field = div()
        .w_full()
        .when(!label.is_empty(), |this| {
            this.child(
                div()
                    .font_weight(gpui::FontWeight::EXTRA_BOLD)
                    .text_size(px(12.0))
                    .mb(px(6.0))
                    .child(label),
            )
        })
        // Unpadded and unbordered, so the bounds it records are the field's own.
        .child(
            div()
                .relative()
                .children(anchor.as_ref().map(Anchor::recorder))
                .child(field),
        )
        .into_any_element();
    let list = anchor.map(|anchor| {
        let list = option_list(&id, options, state, on_option_click, metrics, cx);
        let list = list.into_any_element();
        FloatingList::new(id, anchor, list, on_dismiss).into_any_element()
    });
    SelectParts { field, list }
}

fn option_list(
    id: &SharedString,
    options: &[String],
    state: &SelectState,
    on_option_click: OnOptionClick,
    metrics: Metrics,
    cx: &App,
) -> impl IntoElement {
    div()
        .id(SharedString::from(format!("{id}-list")))
        .debug_selector({
            let id = id.clone();
            move || format!("{id}-list")
        })
        .flex()
        .flex_col()
        .bg(color::background(cx))
        .border_1()
        .border_color(color::border(cx))
        .children(state.visible_range(options.len()).map(|index| {
            let highlighted = index == state.highlight();
            let current = state.value() == Some(options[index].as_str());
            let on_option_click = on_option_click.clone();
            div()
                .id(SharedString::from(format!("{id}-option-{index}")))
                .debug_selector({
                    let id = id.clone();
                    move || format!("{id}-option-{index}")
                })
                .cursor_pointer()
                .py(metrics.row_padding.0)
                .px(metrics.row_padding.1)
                .text_size(metrics.text_size)
                .truncate()
                .when(highlighted, |this| {
                    this.bg(color::selection_background(cx))
                        .text_color(color::selection_text(cx))
                })
                .when(current && !highlighted, |this| {
                    this.font_weight(gpui::FontWeight::EXTRA_BOLD)
                })
                .on_click(move |_event, window, cx| on_option_click(index, window, cx))
                .child(options[index].clone())
        }))
}
