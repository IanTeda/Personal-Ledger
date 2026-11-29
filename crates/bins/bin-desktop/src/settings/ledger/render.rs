//! Settings › Ledger drawn from its view model: the field column (Ledger name, Owner, Financial
//! year starts, Base unit) beside the THIS LEDGER summary. The text fields draw the draft and a
//! caret while edited; the selects are the shared dropdown, their lists the Presenter's. Each
//! click is a Presenter event through [`PageClicks`]; a click on the page away from the fields
//! saves what is open.

use std::rc::Rc;

use gpui::{AnyElement, App, SharedString, div, prelude::*, px};
use lib_settings::LedgerEvent;
use lib_settings::presenter::{
    BaseUnitView, FinancialYearView, LedgerField, LedgerTextView, LedgerViewModel,
};
use lib_viper::select::SelectEvent;

use super::LedgerPage;
use crate::form::fields::field_label;
use crate::form::select_field::{OnSelect, SelectField};
use crate::form::text_box::editable;
use crate::shell::view::page_clicks::PageClicks;
use crate::theme::color;

/// The page drawn from `model`.
pub(super) fn page(
    model: &LedgerViewModel,
    clicks: &PageClicks<LedgerPage>,
    cx: &App,
) -> AnyElement {
    div()
        .id("settings-ledger")
        .debug_selector(|| "settings-ledger".to_string())
        .flex()
        .gap(px(40.0))
        .on_click(clicks.send(LedgerEvent::ClickAway))
        .child(field_column(model, clicks, cx))
        .child(summary_panel(model, cx))
        .into_any_element()
}

/// The 320px field column: Ledger name, Owner, Financial year starts, Base unit -- in the
/// mockup's own order.
fn field_column(
    model: &LedgerViewModel,
    clicks: &PageClicks<LedgerPage>,
    cx: &App,
) -> impl IntoElement {
    div()
        .w(px(320.0))
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(text_field(
            "settings-ledger-name",
            &model.name,
            LedgerField::Name,
            clicks,
            cx,
        ))
        .child(text_field(
            "settings-ledger-owner",
            &model.owner,
            LedgerField::Owner,
            clicks,
            cx,
        ))
        .child(financial_year_select(&model.financial_year, clicks))
        .child(base_unit_select(&model.base_unit, clicks))
}

/// A text field: what is stored, or the draft and a caret while it is edited. The border is the
/// accent while it has the keyboard, the negative colour once a save was refused.
fn text_field(
    id: &'static str,
    view: &LedgerTextView,
    field: LedgerField,
    clicks: &PageClicks<LedgerPage>,
    cx: &App,
) -> impl IntoElement {
    let editing = view.editing;
    let view_field = &view.field;
    // The caret and selection draw only while the draft is open, not on the field the walk is on.
    let mut shown = view_field.clone();
    shown.focused = editing;
    let border = if view.refused {
        color::negative(cx)
    } else if view_field.focused {
        color::accent(cx)
    } else {
        color::border(cx)
    };
    let frame = div()
        .id(id)
        .debug_selector(move || id.to_string())
        .w_full()
        .min_h(px(34.0))
        .py(px(8.0))
        .px(px(10.0))
        .border_1()
        .border_color(border)
        .bg(color::background(cx))
        .text_size(px(13.0))
        // A click on the box reaches no click-away behind it.
        .on_click(|_event, _window, cx| cx.stop_propagation());
    // A press on a closed field opens its edit and places the caret in one input, then lets the
    // page take the keyboard, as a click on any field does.
    let focus = (!editing).then_some(LedgerEvent::Press(field));
    div()
        .child(field_label(view_field.label.clone()))
        .child(editable(frame, id, &shown, clicks.text_edits(focus), cx))
}

/// The *Financial year starts* select: the twelve months, the chosen one shown.
fn financial_year_select(view: &FinancialYearView, clicks: &PageClicks<LedgerPage>) -> AnyElement {
    let starts: Vec<_> = view.select.options.iter().map(|o| o.value).collect();
    select(
        SelectField::open_on(
            "settings-ledger-financial-year",
            &view.select,
            view.highlight,
            on_select(
                clicks,
                LedgerField::FinancialYear,
                move |index| match starts.get(index).copied() {
                    Some(start) => LedgerEvent::ChooseMonth(start),
                    None => LedgerEvent::ClickAway,
                },
            ),
        ),
        "settings-ledger-financial-year",
    )
}

/// The *Base unit* select: every active Unit, the base one shown.
fn base_unit_select(view: &BaseUnitView, clicks: &PageClicks<LedgerPage>) -> AnyElement {
    let ids: Vec<_> = view.select.options.iter().map(|o| o.value).collect();
    let fallback = view.select.chosen;
    select(
        SelectField::open_on(
            "settings-ledger-base-unit",
            &view.select,
            view.highlight,
            on_select(clicks, LedgerField::BaseUnit, move |index| {
                match ids.get(index).copied().or(fallback) {
                    Some(id) => LedgerEvent::ChooseBaseUnit(id),
                    None => LedgerEvent::ClickAway,
                }
            }),
        ),
        "settings-ledger-base-unit",
    )
}

/// A select's clicks: a click on its field presses `field` and one outside its open list cancels
/// it, each then letting the page take the keyboard as a row's click does; a click on a row sends
/// the event `choose` builds from its index.
fn on_select(
    clicks: &PageClicks<LedgerPage>,
    field: LedgerField,
    choose: impl Fn(usize) -> LedgerEvent + 'static,
) -> OnSelect {
    let toggle = clicks.row::<_, ()>(LedgerEvent::Press(field));
    let dismiss = clicks.row::<_, ()>(LedgerEvent::Cancel);
    let choose = clicks.send_with(move |index: &usize| choose(*index));
    Rc::new(move |event, window, cx| match event {
        SelectEvent::Toggle => toggle(&(), window, cx),
        SelectEvent::Dismiss => dismiss(&(), window, cx),
        SelectEvent::Choose(index) => choose(&index, window, cx),
    })
}

/// The shared dropdown, wrapped so a click on it reaches no click-away behind it.
fn select(field: SelectField, id: &str) -> AnyElement {
    let id: SharedString = format!("{id}-box").into();
    div()
        .id(id)
        .on_click(|_event, _window, cx| cx.stop_propagation())
        .child(field)
        .into_any_element()
}

/// The right-hand "THIS LEDGER" panel: a bordered figure table, then a note explaining the page's
/// own Preference-vs-Configuration scope (mirrors the section's own "ledger identity" scope
/// note).
fn summary_panel(model: &LedgerViewModel, cx: &App) -> impl IntoElement {
    let rows = model.summary.len();
    div()
        .flex_1()
        .min_w(px(0.0))
        .max_w(px(400.0))
        .child(
            div()
                .font_weight(gpui::FontWeight::EXTRA_BOLD)
                .text_size(px(10.0))
                .text_color(color::faint_text(cx))
                .mb(px(10.0))
                .child(lib_locale::format::upper(&model.summary_title)),
        )
        .child(
            div()
                .border_1()
                .border_color(color::border(cx))
                .bg(color::chrome(cx))
                .flex()
                .flex_col()
                .children(
                    model
                        .summary
                        .iter()
                        .enumerate()
                        .map(|(index, (label, value))| {
                            summary_row(label.clone(), value.clone(), index + 1 == rows, cx)
                        }),
                ),
        )
        .child(
            div()
                .mt(px(14.0))
                .text_size(px(12.0))
                .text_color(color::muted(cx))
                .child(model.note.clone()),
        )
}

fn summary_row(label: String, value: String, last: bool, cx: &App) -> impl IntoElement {
    div()
        .flex()
        .justify_between()
        .px(px(12.0))
        .py(px(10.0))
        .text_size(px(12.0))
        .when(!last, |this| {
            this.border_b(px(1.0)).border_color(color::hairline(cx))
        })
        .child(div().text_color(color::muted(cx)).child(label))
        .child(div().font_weight(gpui::FontWeight::EXTRA_BOLD).child(value))
}
