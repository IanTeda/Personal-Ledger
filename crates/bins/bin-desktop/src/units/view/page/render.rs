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

use gpui::{AnyElement, App, Pixels, Point, SharedString, div, prelude::*, px};
use lib_toast::ToastKind;
use lib_units::presenter::{UnitColumns, UnitLine, UnitsPageEvent, UnitsPageViewModel, UnitsRow};

use crate::shell::view::table::{
    RowClicks, Selection, header_cell, header_row, row_frame, row_menu, table_frame, table_title,
};
use crate::units::UnitsPage;
use crate::{settings::SettingsPage, shell::view::page_clicks::PageClicks, theme::color};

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
                "settings-units-menu",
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
            }))
            .children(unit.not_priced_tag.clone().map(|tag| {
                div()
                    .debug_selector(move || format!("unit-not-priced-{index}"))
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
