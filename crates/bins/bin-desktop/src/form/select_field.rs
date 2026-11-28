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
    /// A mouse-down outside the open list: closes it without choosing, as `esc` does.
    pub on_dismiss: dialog::OnClick,
    /// The table cell's size (`padding: 5px 6px`, 12px text), as the Import step draws it.
    pub compact: bool,
}

/// A select drawn in two parts: the labelled field, and its open list floating at the field, for
/// a caller that places the list itself.
pub struct SelectParts {
    pub field: AnyElement,
    pub list: Option<AnyElement>,
}

/// The select, its open list drawn over everything else.
pub fn render(props: SelectFieldProps<'_>, cx: &App) -> AnyElement {
    let SelectParts { field, list } = parts(props, cx);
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
        compact,
    } = props;
    let (padding_y, padding_x, text_size, icon_size) = if compact {
        (px(5.0), px(6.0), px(12.0), px(10.0))
    } else {
        (px(8.0), px(10.0), px(13.0), px(14.0))
    };
    let anchor = Anchor::default();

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
        .py(padding_y)
        .px(padding_x)
        .border_1()
        .border_color(if (focused || accent) && read_only.is_none() {
            color::accent(cx)
        } else {
            color::border(cx)
        })
        .text_size(text_size)
        .child(div().min_w(px(0.0)).truncate().child(text))
        .child(
            if state.is_open() {
                DesktopIcon::ChevronUp
            } else {
                DesktopIcon::ChevronDown
            }
            .icon()
            .flex_none()
            .with_size(icon_size)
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
            .on_click(move |_event, window, cx| on_field_click(window, cx))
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
        .child(div().relative().child(field).child(anchor.recorder()))
        .into_any_element();
    let shown = state.is_open() && read_only.is_none() && !floating_list::lists_hidden(cx);
    let list = shown.then(|| {
        let list = option_list(&id, options, state, on_option_click, compact, cx);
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
    compact: bool,
    cx: &App,
) -> impl IntoElement {
    let (padding_y, padding_x, text_size) = if compact {
        (px(4.0), px(6.0), px(12.0))
    } else {
        (px(6.0), px(10.0), px(13.0))
    };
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
                .py(padding_y)
                .px(padding_x)
                .text_size(text_size)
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
