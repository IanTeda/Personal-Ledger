//! Settings › Price Sources' table (DESKTOP-211): the page's rows, its refused files and its note,
//! drawn from the `lib-prices` page Presenter's view model. The row, its header and its menu are
//! the Units table's ([`crate::units`]), so this file shares them rather than copying them.

use gpui::{AnyElement, App, Pixels, Point, SharedString, div, prelude::*, px};
use lib_prices::presenter::{
    PriceSourcesPageEvent, PriceSourcesPageViewModel, SourceKind, SourceLine,
};
use lib_toast::ToastKind;
use lib_units::presenter::NOT_FETCHED_GLYPH;

use crate::price_sources::PriceSourcesPage;
use crate::shell::view::page_clicks::{PageClicks, PresenterPage};
use crate::theme::color;
use crate::units::{
    RowClicks, Selection, header_cell, header_row, row_frame, row_menu, table_frame, table_title,
};

const PRICE_SOURCE_NAME_WIDTH: Pixels = px(130.0);
const PRICE_SOURCE_LAST_UPDATED_WIDTH: Pixels = px(130.0);
/// Settings › Price Sources' VALUES column (`120px`).
const PRICE_SOURCE_VALUES_WIDTH: Pixels = px(120.0);

/// Settings › Price Sources (DESKTOP-211): its kicker and **+** over NAME · SOURCE · VALUES ·
/// LAST UPDATED, any configuration file whose sources weren't read, the note under the table, and
/// the row menu where the pointer opened it; the selection inverted while the page has `focused`.
pub(super) fn price_sources_page(
    view: &PriceSourcesPageViewModel,
    clicks: &PageClicks<PriceSourcesPage>,
    menu_at: Point<Pixels>,
    focused: bool,
    cx: &App,
) -> AnyElement {
    let PriceSourcesPageViewModel {
        columns,
        rows,
        note,
        sources_refused,
        menu,
        ..
    } = view;
    let last = rows.len().saturating_sub(1);
    let table = table_frame("settings-price-sources-page-table", cx)
        .child(
            header_row(cx)
                .child(header_cell(
                    Some(PRICE_SOURCE_NAME_WIDTH),
                    Some(&columns.name),
                ))
                .child(header_cell(None, Some(&columns.source)))
                .child(header_cell(
                    Some(PRICE_SOURCE_VALUES_WIDTH),
                    Some(&columns.values),
                ))
                .child(header_cell(
                    Some(PRICE_SOURCE_LAST_UPDATED_WIDTH),
                    Some(&columns.last_updated),
                )),
        )
        .children(rows.iter().enumerate().map(|(index, row)| {
            let id = row.line.id;
            source_row(
                &row.line,
                Some(&row.values),
                (index, index == last),
                RowClicks {
                    activate: PriceSourcesPageEvent::Activate(id),
                    select: PriceSourcesPageEvent::Select(id),
                    open_menu: PriceSourcesPageEvent::OpenMenu(id),
                },
                clicks,
                focused,
                cx,
            )
        }));
    div()
        .flex()
        .flex_col()
        .child(table_title(
            lib_locale::format::upper(&lib_units::msg::units_price_sources_heading()),
            "settings-add-price-source",
            clicks.send(PriceSourcesPageEvent::New),
            cx,
        ))
        .child(table)
        .children(
            sources_refused
                .iter()
                .enumerate()
                .map(|(index, line)| refused_file(line, index, cx)),
        )
        .child(
            div()
                .debug_selector(|| "price-sources-note".to_string())
                .max_w(px(640.0))
                .text_size(px(11.5))
                .text_color(color::muted(cx))
                .child(note.clone()),
        )
        .children(menu.clone().map(|menu| {
            row_menu(
                menu.entries,
                menu_at,
                clicks,
                PriceSourcesPageEvent::Menu,
                PriceSourcesPageEvent::CloseMenu,
                cx,
            )
        }))
        .into_any_element()
}

/// A configuration file whose Price Sources weren't read: its path and fix, in the warning colour.
fn refused_file(line: &str, index: usize, cx: &App) -> impl IntoElement {
    div()
        .debug_selector(move || format!("price-sources-refused-{index}"))
        .mt(px(8.0))
        .text_color(color::toast_mark(ToastKind::Warning, cx))
        .child(line.to_string())
}

/// One Price Sources row: its name, the address it fetches from (a muted — for Manual entry), the
/// file that sets it when one above the user's does, and when it last did (a muted ✗ before the
/// first fetch).
fn source_row<P, E>(
    source: &SourceLine,
    values: Option<&str>,
    (index, last): (usize, bool),
    row: RowClicks<E>,
    clicks: &PageClicks<P>,
    focused: bool,
    cx: &App,
) -> impl IntoElement
where
    P: PresenterPage<E>,
    E: Clone + 'static,
{
    let selection = Selection::of(source.selected, focused);
    let inverted = selection.inverted();
    let muted = if inverted {
        color::selection_muted(cx)
    } else {
        color::muted(cx)
    };
    let manual = source.kind == SourceKind::ManualEntry;
    let last_updated = if source.failed {
        // The round's reason, in place of the age until the next success.
        div()
            .debug_selector(move || format!("price-source-failed-{index}"))
            .text_color(color::toast_mark(ToastKind::Warning, cx))
            .child(source.last_updated.clone())
    } else if source.not_fetched {
        div()
            .flex()
            .gap(px(4.0))
            .text_color(muted)
            .child(NOT_FETCHED_GLYPH)
            .child(source.last_updated.clone())
    } else if manual {
        div().text_color(muted).child(source.last_updated.clone())
    } else {
        div()
            .text_color(if inverted {
                color::selection_muted(cx)
            } else {
                color::faint_text(cx)
            })
            .child(source.last_updated.clone())
    };
    row_frame(
        SharedString::from(format!("price-source-row-{index}")),
        last,
        selection,
        row,
        clicks,
        cx,
    )
    .child(
        div()
            .w(PRICE_SOURCE_NAME_WIDTH)
            .flex_none()
            .font_weight(gpui::FontWeight::EXTRA_BOLD)
            .child(source.name.clone()),
    )
    .child(
        div()
            .flex_1()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .child(
                div()
                    .when(manual, |this| this.text_color(muted))
                    .child(source.address.clone()),
            )
            // A source a configuration file above the user's sets, which can't be edited here.
            .children(source.overridden.clone().map(|overridden| {
                div()
                    .debug_selector(move || format!("price-source-overridden-{index}"))
                    .text_color(muted)
                    .child(overridden)
            })),
    )
    // VALUES, on Settings › Price Sources only: the codes of the open Ledger's Units on it.
    .children(values.map(|values| {
        div()
            .debug_selector(move || format!("price-source-values-{index}"))
            .w(PRICE_SOURCE_VALUES_WIDTH)
            .flex_none()
            .text_color(muted)
            .child(values.to_string())
    }))
    .child(last_updated.w(PRICE_SOURCE_LAST_UPDATED_WIDTH).flex_none())
}
