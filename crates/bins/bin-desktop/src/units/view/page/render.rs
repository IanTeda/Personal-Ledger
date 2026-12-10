//! Draws the Units table (`docs/ux/desktop-mockups/16-settings/README.md`'s 16g) from its
//! Presenter's view model: a UNITS title with a square **+** over ◆ (the base unit) ·
//! CODE · NAME · TYPE · PRICE SOURCE and the `◆ base unit` legend ([`page`]). [`UnitsView`] puts
//! PRICE HISTORY below it, below X-Large, where the docked pane holds it (`history.rs`). Settings
//! › Price Sources' table (`price_sources/view/table.rs`) shares its row and menu.
//!
//! Rows carry no buttons: a click selects, a double-click edits and a right-click opens the row's
//! menu at the pointer. Every click is an event to its table's Presenter, sent through
//! [`PageClicks`]. The selection is inverted while its page has focus.
//!
//! [`UnitsView`]: super::UnitsView

use gpui::{
    AnyElement, App, BoxShadow, ClickEvent, MouseButton, MouseDownEvent, Pixels, Point,
    SharedString, Window, div, point, prelude::*, px,
};
use lib_toast::ToastKind;
use lib_units::presenter::{
    MenuAction, MenuEntry, UnitColumns, UnitLine, UnitsPageEvent, UnitsPageViewModel, UnitsRow,
};

use crate::shell::view::page_clicks::PresenterPage;
use crate::units::UnitsPage;
use crate::{settings::SettingsPage, shell::view::page_clicks::PageClicks, theme::color};

/// The context menu's width (`width:190px`).
const MENU_WIDTH: f32 = 190.0;
/// The narrowest both tables draw: the width the page gets in a window at Medium's 720px floor
/// (ADR-0042). Any wider window, up to X-Large beside the docked pane, they fill.
const TABLE_MIN_WIDTH: Pixels = px(610.0);
/// The square **+** beside each table title (`26px`).
const ADD_BUTTON_SIZE: Pixels = px(26.0);
/// The base unit's marker, in the table's unheaded glyph column. A glyph, not a Message.
const BASE_GLYPH: &str = "\u{25c6}";

const GLYPH_WIDTH: Pixels = px(24.0);
const CODE_WIDTH: Pixels = px(100.0);
const TYPE_WIDTH: Pixels = px(90.0);
const SOURCE_WIDTH: Pixels = px(130.0);
const LAST_WIDTH: Pixels = px(130.0);

/// The Units table under its title and over its legend, and the row menu where the pointer
/// opened it; the selection inverted while the table has `focused`.
pub(super) fn page(
    view: &UnitsPageViewModel,
    clicks: &PageClicks<UnitsPage>,
    menu_at: Point<Pixels>,
    focused: bool,
    cx: &App,
) -> AnyElement {
    let UnitsPageViewModel {
        unit_columns,
        units,
        base_legend,
        menu,
        ..
    } = view;
    div()
        .flex()
        .flex_col()
        .child(table_title(
            lib_locale::format::upper(&SettingsPage::Units.label()),
            "settings-add-unit",
            clicks.send(UnitsPageEvent::NewUnit),
            cx,
        ))
        .child(units_table(unit_columns, units, clicks, focused, cx))
        .child(legend(base_legend.clone(), cx))
        .children(menu.clone().map(|menu| {
            row_menu(
                menu.entries,
                menu_at,
                clicks,
                UnitsPageEvent::Menu,
                UnitsPageEvent::CloseMenu,
                cx,
            )
        }))
        .into_any_element()
}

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

/// `◆ base unit`, aligned right under the Units table.
fn legend(text: String, cx: &App) -> impl IntoElement {
    div()
        .flex()
        .justify_end()
        .text_size(px(11.5))
        .text_color(color::muted(cx))
        .child(
            div()
                .flex()
                .gap(px(4.0))
                .child(div().text_color(color::accent(cx)).child(BASE_GLYPH))
                .child(text),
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

fn units_table(
    columns: &UnitColumns,
    units: &[UnitLine],
    clicks: &PageClicks<UnitsPage>,
    focused: bool,
    cx: &App,
) -> impl IntoElement {
    let last = units.len().saturating_sub(1);
    table_frame("settings-units-table", cx)
        .child(
            header_row(cx)
                .child(header_cell(Some(GLYPH_WIDTH), None))
                .child(header_cell(Some(CODE_WIDTH), Some(&columns.code)))
                .child(header_cell(None, Some(&columns.name)))
                .child(header_cell(Some(TYPE_WIDTH), Some(&columns.kind)))
                .child(header_cell(Some(SOURCE_WIDTH), Some(&columns.price_source)))
                .child(header_cell(Some(LAST_WIDTH), Some(&columns.last))),
        )
        .children(
            units
                .iter()
                .enumerate()
                .map(|(index, unit)| unit_row(unit, index, index == last, clicks, focused, cx)),
        )
}

fn unit_row(
    unit: &UnitLine,
    index: usize,
    last: bool,
    clicks: &PageClicks<UnitsPage>,
    focused: bool,
    cx: &App,
) -> impl IntoElement {
    let selection = Selection::of(unit.selected, focused);
    let inverted = selection.inverted();
    let muted = if inverted {
        color::selection_muted(cx)
    } else {
        color::faint_text(cx)
    };
    let warning = color::toast_mark(ToastKind::Warning, cx);
    let row = UnitsRow::Unit(unit.id);
    row_frame(
        SharedString::from(format!("unit-row-{index}")),
        last,
        selection,
        RowClicks {
            activate: UnitsPageEvent::Activate(row),
            select: UnitsPageEvent::Select(row),
            open_menu: UnitsPageEvent::OpenMenu(row),
        },
        clicks,
        cx,
    )
    // A deactivated Unit stays listed, dimmed and tagged, rather than hidden.
    .when(unit.inactive_tag.is_some(), |this| this.opacity(0.55))
    .child(
        div()
            .w(GLYPH_WIDTH)
            .flex_none()
            .text_size(px(12.0))
            .when(unit.is_base, |this| {
                this.text_color(if inverted {
                    color::selection_text(cx)
                } else {
                    color::accent(cx)
                })
                .child(BASE_GLYPH)
            }),
    )
    .child(
        div()
            .w(CODE_WIDTH)
            .flex_none()
            .font_weight(gpui::FontWeight::EXTRA_BOLD)
            .child(unit.code.clone()),
    )
    .child(
        div()
            .flex_1()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(unit.name.clone())
            .children(unit.inactive_tag.clone().map(|tag| {
                div()
                    .flex_none()
                    .px(px(6.0))
                    .py(px(1.0))
                    .border_1()
                    .text_size(px(10.0))
                    .text_color(muted)
                    .child(tag)
            }))
            .children(unit.fetch_failed_tag.clone().map(|tag| {
                div()
                    .debug_selector(move || format!("unit-fetch-failed-{index}"))
                    .flex_none()
                    .px(px(6.0))
                    .py(px(1.0))
                    .border_1()
                    .text_size(px(10.0))
                    .text_color(warning)
                    .child(tag)
            })),
    )
    .child(
        div()
            .w(TYPE_WIDTH)
            .flex_none()
            .text_color(muted)
            .child(unit.kind.clone()),
    )
    .child(
        div()
            .w(SOURCE_WIDTH)
            .flex_none()
            .text_color(muted)
            .child(unit.price_source.clone()),
    )
    // The last price over its age, as the detail pane draws a value.
    .child(
        div()
            .debug_selector(move || format!("unit-last-{index}"))
            .w(LAST_WIDTH)
            .flex_none()
            .flex()
            .flex_col()
            .child(unit.last_price.clone())
            .children(unit.last_age.clone().map(|age| {
                div()
                    .debug_selector(move || format!("unit-last-age-{index}"))
                    .text_size(px(11.0))
                    // An Out of date price keeps its value; only its age warns.
                    .text_color(if unit.out_of_date { warning } else { muted })
                    .child(age)
            })),
    )
}

/// The row's context menu at the pointer: `190px`, `border:2px solid`, the dialog shadow, the
/// destructive entry last in red below a 1px rule. A press anywhere outside it closes it.
pub(crate) fn row_menu<P, E>(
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
            let id = SharedString::from(format!("settings-units-menu-{}", action.slug()));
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
                .debug_selector(|| "settings-units-menu".to_string())
                .id("settings-units-menu")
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
