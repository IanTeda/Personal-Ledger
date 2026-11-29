//! Edit budget (9e) on the shared `crate::dialog` frame at the handoff's 480px: the Category
//! picker when opened from **+ Budget a category**, Amount per month, Starting, the Applies to and
//! Rollover segmented controls, the before/after summary and the note.
//!
//! What each key means is the Presenter's (`lib_budgets::presenter::LimitFormPresenter`); this View
//! draws the form and turns its clicks into Presenter events.

use gpui::{AnyElement, App, div, prelude::*, px};
use lib_budgets::presenter::{LimitField, LimitFormEvent, LimitFormPresenter, LimitFormViewModel};
use lib_shell::Hint;

use super::{picker, segmented};
use crate::dialog;
use crate::form::colour_field::error_line;
use crate::form::dialog_fields::{editable_text_field, label};
use crate::form::select_field::SelectField;
use crate::shell::view::dialog_entity::{DialogView, ModuleDialogClicks, framed};
use crate::theme::color;

/// The dialog's width: the handoff's 9e.
const WIDTH: gpui::Pixels = px(480.0);

/// The open form's clicks.
type Clicks = ModuleDialogClicks<LimitFormPresenter>;

/// The `lib-budgets` Edit budget Presenter's [`DialogView`], hosted in a `ModuleDialog`
/// (ADR-0056).
impl DialogView for LimitFormPresenter {
    type Widgets = ();

    fn kind(_view: &LimitFormViewModel) -> &'static str {
        "EditLimit"
    }

    fn render(
        view: &LimitFormViewModel,
        _widgets: &mut (),
        clicks: &Clicks,
        cx: &App,
    ) -> AnyElement {
        render(view, clicks, cx)
    }

    /// The Amount draft.
    fn readback(view: &LimitFormViewModel) -> Vec<(&'static str, String)> {
        framed(&view.frame, vec![("amount", view.amount.text.clone())])
    }

    fn hints(view: &LimitFormViewModel) -> Vec<Hint> {
        view.hints.clone()
    }
}

/// One summary line: what it is on the left, the figures on the right.
fn preview_line(what: String, figures: String, strong: bool, cx: &App) -> AnyElement {
    div()
        .flex()
        .justify_between()
        .gap(px(12.0))
        .text_size(px(12.5))
        .child(div().text_color(color::muted(cx)).child(what))
        .child(
            div()
                .when(strong, |this| {
                    this.font_weight(gpui::FontWeight::EXTRA_BOLD)
                })
                .child(figures),
        )
        .into_any_element()
}

fn render(view: &LimitFormViewModel, actions: &Clicks, cx: &App) -> AnyElement {
    let mut fields = Vec::new();
    if let Some(select) = &view.category {
        fields.push(
            SelectField::new(
                "budgets-limit-category",
                select,
                view.list,
                actions.select(|event| LimitFormEvent::Select(LimitField::Category, event)),
            )
            .into_any_element(),
        );
    }
    if let Some(none) = &view.no_categories {
        fields.push(dialog::info_panel(none.clone(), cx).into_any_element());
    }
    fields.push(
        div()
            .child(editable_text_field(
                "budgets-limit-amount",
                label(view.amount.label.clone()),
                &view.amount,
                actions.text_edits(Some(LimitFormEvent::Focus(LimitField::Amount))),
                cx,
            ))
            .children(view.amount_error.clone().map(|text| error_line(text, cx)))
            .into_any_element(),
    );
    fields.push(
        SelectField::new(
            "budgets-limit-starting",
            &view.starting,
            view.list,
            actions.select(|event| LimitFormEvent::Select(LimitField::Starting, event)),
        )
        .into_any_element(),
    );
    let on_span = actions.choose(|span| vec![LimitFormEvent::Span(span)]);
    fields.push(segmented(
        "budgets-limit-span",
        view.span.label.clone(),
        view.span.focused,
        view.span
            .options
            .iter()
            .map(|choice| {
                (
                    choice.label.clone(),
                    view.span.chosen == Some(choice.value),
                    picker(on_span.clone(), choice.value),
                )
            })
            .collect(),
        cx,
    ));
    let on_rollover = actions.choose(|rollover| vec![LimitFormEvent::Rollover(rollover)]);
    fields.push(segmented(
        "budgets-limit-rollover",
        view.rollover.label.clone(),
        view.rollover.focused,
        view.rollover
            .options
            .iter()
            .map(|choice| {
                (
                    choice.label.clone(),
                    view.rollover.chosen == Some(choice.value),
                    picker(on_rollover.clone(), choice.value),
                )
            })
            .collect(),
        cx,
    ));
    if !view.preview.is_empty() {
        fields.push(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .p(px(12.0))
                .border_1()
                .border_color(color::border(cx))
                .children(view.preview.iter().map(|line| {
                    preview_line(line.what.clone(), line.figures.clone(), line.strong, cx)
                }))
                .into_any_element(),
        );
    }
    fields.push(
        div()
            .text_size(px(11.5))
            .text_color(color::muted(cx))
            .child(view.note.clone())
            .into_any_element(),
    );
    if let Some(error) = &view.error {
        fields.push(error_line(error.clone(), cx));
    }

    let mut buttons = Vec::new();
    if let Some(stop) = &view.stop {
        let on_stop = actions.send(LimitFormEvent::StopBudgeting);
        buttons.push(
            div()
                .id("budgets-limit-stop")
                .debug_selector(|| "budgets-limit-stop".to_string())
                .cursor_pointer()
                .py(px(8.0))
                .px(px(16.0))
                .mr_auto()
                .font_weight(gpui::FontWeight::EXTRA_BOLD)
                .text_color(color::foreground(cx))
                .on_click(move |_event, window, cx| on_stop(window, cx))
                .child(stop.clone())
                .into_any_element(),
        );
    }
    buttons.push(
        dialog::cancel_button("budgets-limit-cancel", actions.cancel.clone(), cx)
            .into_any_element(),
    );
    buttons.push(
        dialog::confirm_button(
            "budgets-limit-confirm",
            view.frame.submit.clone(),
            view.frame.can_confirm,
            false,
            actions.confirm.clone(),
            cx,
        )
        .into_any_element(),
    );

    let card = div()
        .flex()
        .flex_col()
        .child(dialog::header(view.frame.title.clone(), false, cx))
        .child(dialog::body(fields))
        .child(dialog::action_row(buttons, cx));
    dialog::overlay(WIDTH, false, card, cx)
}
