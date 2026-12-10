//! The table widgets Settings › Units and Settings › Price Sources share: a table's title with
//! its **+**, its frame, header and rows, the row's clicks and selection, and the row's context
//! menu. Neither page's module owns them, so restyling a row changes both tables on purpose.

use gpui::{
    AnyElement, App, BoxShadow, ClickEvent, MouseButton, MouseDownEvent, Pixels, Point,
    SharedString, Window, div, point, prelude::*, px,
};
use lib_units::presenter::{MenuAction, MenuEntry};

use crate::shell::view::page_clicks::{PageClicks, PresenterPage};
use crate::theme::color;

/// The context menu's width (`width:190px`).
const MENU_WIDTH: f32 = 190.0;
/// The narrowest both tables draw: the width the page gets in a window at Medium's 720px floor
/// (ADR-0042). Any wider window, up to X-Large beside the docked pane, they fill.
const TABLE_MIN_WIDTH: Pixels = px(610.0);
/// The square **+** beside each table title (`26px`).
const ADD_BUTTON_SIZE: Pixels = px(26.0);

/// A table's caps title sharing its row with a square **+** at the table's right edge.
pub(crate) fn table_title(
    text: String,
    id: &'static str,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .mb(px(8.0))
        .child(
            div()
                .font_weight(gpui::FontWeight::EXTRA_BOLD)
                .text_size(px(10.0))
                .text_color(color::faint_text(cx))
                .child(text),
        )
        .child(
            div()
                .debug_selector(move || id.to_string())
                .id(id)
                .cursor_pointer()
                .size(ADD_BUTTON_SIZE)
                .flex()
                .items_center()
                .justify_center()
                .border_1()
                .border_color(color::border(cx))
                .bg(color::chrome(cx))
                .font_weight(gpui::FontWeight::EXTRA_BOLD)
                .text_size(px(15.0))
                .on_click(on_click)
                .child("+"),
        )
}

pub(crate) fn header_cell(width: Option<Pixels>, text: Option<&str>) -> impl IntoElement {
    let cell = div();
    let cell = match width {
        Some(width) => cell.w(width).flex_none(),
        None => cell.flex_1(),
    };
    cell.children(text.map(lib_locale::format::upper))
}

pub(crate) fn header_row(cx: &App) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .px(px(16.0))
        .py(px(12.0))
        .bg(color::chrome(cx))
        .border_b(px(1.0))
        .border_color(color::border(cx))
        .font_weight(gpui::FontWeight::EXTRA_BOLD)
        .text_size(px(10.0))
        .text_color(color::muted(cx))
}

pub(crate) fn table_frame(selector: &'static str, cx: &App) -> gpui::Div {
    div()
        .debug_selector(move || selector.to_string())
        .min_w(TABLE_MIN_WIDTH)
        .flex()
        .flex_col()
        .mb(px(16.0))
        .border_1()
        .border_color(color::border(cx))
}

/// A row's three clicks: a double-click activates it, a single click selects it and a
/// right-click opens its menu.
pub(crate) struct RowClicks<E> {
    pub(crate) activate: E,
    pub(crate) select: E,
    pub(crate) open_menu: E,
}

/// How a selected row is drawn: inverted while its table has focus, tinted while the other has.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Selection {
    None,
    Focused,
    Unfocused,
}

impl Selection {
    pub(crate) fn of(selected: bool, focused: bool) -> Self {
        match (selected, focused) {
            (false, _) => Self::None,
            (true, true) => Self::Focused,
            (true, false) => Self::Unfocused,
        }
    }

    pub(crate) fn inverted(self) -> bool {
        self == Self::Focused
    }
}

/// A row's frame: `padding:12px 16px`, a hairline under every row but the last, the selection
/// treatment, and its `row` clicks.
pub(crate) fn row_frame<P, E>(
    id: SharedString,
    last: bool,
    selection: Selection,
    row: RowClicks<E>,
    clicks: &PageClicks<P>,
    cx: &App,
) -> gpui::Stateful<gpui::Div>
where
    P: PresenterPage<E>,
    E: Clone + 'static,
{
    let activate = clicks.row(row.activate);
    let select = clicks.row(row.select);
    let open_menu = clicks.menu(row.open_menu);
    div()
        .debug_selector({
            let id = id.clone();
            move || id.to_string()
        })
        .id(id)
        .cursor_pointer()
        .flex()
        .items_center()
        .px(px(16.0))
        .py(px(12.0))
        .when(!last, |this| {
            this.border_b(px(1.0)).border_color(color::hairline(cx))
        })
        .when(selection.inverted(), |this| {
            this.bg(color::foreground(cx))
                .text_color(color::selection_text(cx))
        })
        .when(selection == Selection::Unfocused, |this| {
            this.bg(color::hover(cx))
        })
        .on_click(move |event: &ClickEvent, window, cx| {
            if event.click_count() >= 2 {
                activate(event, window, cx);
            } else {
                select(event, window, cx);
            }
        })
        .on_mouse_down(
            MouseButton::Right,
            move |event: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                open_menu(event, window, cx);
            },
        )
}

/// The row's context menu at the pointer: `190px`, `border:2px solid`, the dialog shadow, the
/// destructive entry last in red below a 1px rule. A press anywhere outside it closes it. The menu
/// draws `id` and each entry `<id>-<slug>`.
pub(crate) fn row_menu<P, E>(
    id: &'static str,
    entries: Vec<MenuEntry>,
    at: Point<Pixels>,
    clicks: &PageClicks<P>,
    entry: fn(MenuAction) -> E,
    close: E,
    cx: &App,
) -> AnyElement
where
    P: PresenterPage<E>,
    E: Clone + 'static,
{
    let hover = color::hover(cx);
    let items = entries.into_iter().map(
        |MenuEntry {
             action,
             label,
             destructive,
         }| {
            let on_click = clicks.send(entry(action));
            let id = SharedString::from(format!("{id}-{}", action.slug()));
            let item = div()
                .debug_selector({
                    let id = id.clone();
                    move || id.to_string()
                })
                .id(id)
                .cursor_pointer()
                .py(px(7.0))
                .px(px(12.0))
                .text_size(px(12.5))
                .text_color(if destructive {
                    color::accent_text(cx)
                } else {
                    color::foreground(cx)
                })
                .hover(move |style| style.bg(hover).font_weight(gpui::FontWeight::EXTRA_BOLD))
                .on_click(on_click)
                .child(label);
            if destructive {
                div()
                    .flex()
                    .flex_col()
                    .child(div().h(px(1.0)).my(px(4.0)).bg(color::hairline(cx)))
                    .child(item)
                    .into_any_element()
            } else {
                item.into_any_element()
            }
        },
    );
    let dismiss = clicks.send(close);
    gpui::deferred(
        gpui::anchored().position(at).snap_to_window().child(
            div()
                .debug_selector(|| id.to_string())
                .id(id)
                .occlude()
                .w(px(MENU_WIDTH))
                .flex()
                .flex_col()
                .py(px(4.0))
                .bg(color::background(cx))
                .border_2()
                .border_color(color::foreground(cx))
                .shadow(vec![BoxShadow {
                    color: color::dialog_shadow(cx).into(),
                    offset: point(px(0.0), px(16.0)),
                    blur_radius: px(48.0),
                    spread_radius: px(0.0),
                }])
                .font_weight(gpui::FontWeight::NORMAL)
                .on_mouse_down_out(dismiss)
                .children(items),
        ),
    )
    .with_priority(1)
    .into_any_element()
}
