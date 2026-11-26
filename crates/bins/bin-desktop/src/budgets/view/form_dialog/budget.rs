//! The New budget dialog (11c) and its edit mode on the shared `crate::dialog` frame at the
//! handoff's 640px: Name and Unit, the four method cards, the on-budget Account chips and Start
//! from. Only Category limits is built, so the other three cards are drawn dimmed and take no
//! click (#400). Edit mode locks the Unit and leaves Start from out.
//!
//! What each key means is the Presenter's (`lib_budgets::presenter::BudgetFormPresenter`); this
//! View draws the form and turns its clicks into Presenter events.

use gpui::{AnyElement, App, SharedString, div, prelude::*, px};
use lib_budgets::presenter::{
    AccountChip, BudgetField, BudgetFormEvent, BudgetFormPresenter, BudgetFormViewModel, MethodCard,
};
use lib_locale::format::upper;
use lib_shell::Hint;
use lib_viper::view::TextFieldView;

use super::{help, picker, segmented};
use crate::dialog;
use crate::form::colour_field::error_line;
use crate::form::dialog_fields::{editable_text_field, label, two_up};
use crate::form::select_field::{self, SelectFieldProps};
use crate::form::viper::{drawn, labels};
use crate::shell::view::dialog_entity::{DialogView, ModuleDialogClicks, framed};
use crate::theme::color;

/// The dialog's width: the handoff's 11c.
const WIDTH: gpui::Pixels = px(640.0);

/// The open form's clicks.
type Clicks = ModuleDialogClicks<BudgetFormPresenter>;

/// The `lib-budgets` Budget form Presenter's [`DialogView`], hosted in a `ModuleDialog`
/// (ADR-0056). Its widget state is the top row of the Unit list's window.
impl DialogView for BudgetFormPresenter {
    type Widgets = usize;

    fn kind(_view: &BudgetFormViewModel) -> &'static str {
        "Budget"
    }

    fn render(
        view: &BudgetFormViewModel,
        scroll: &mut usize,
        clicks: &Clicks,
        cx: &App,
    ) -> AnyElement {
        render(view, scroll, clicks, cx)
    }

    /// The Name draft.
    fn readback(view: &BudgetFormViewModel) -> Vec<(&'static str, String)> {
        framed(&view.frame, vec![("name", view.name.text.clone())])
    }

    fn hints(view: &BudgetFormViewModel) -> Vec<Hint> {
        view.hints.clone()
    }

    /// The Name, while it has focus: the one box held on a `TextField`.
    fn text_field(view: &BudgetFormViewModel) -> Option<TextFieldView> {
        view.name.focused.then(|| view.name.clone())
    }
}

/// The chosen card takes the 2px ink border and the `chrome` fill; the rest are dimmed and say
/// they come later.
fn method_card(card: &MethodCard, later: &str, cx: &App) -> AnyElement {
    div()
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(px(4.0))
        .p(px(12.0))
        .border(px(2.0))
        .border_color(if card.enabled {
            color::foreground(cx)
        } else {
            color::border(cx)
        })
        .when(card.enabled, |this| this.bg(color::chrome(cx)))
        .when(!card.enabled, |this| this.opacity(0.55))
        .child(
            div()
                .flex()
                .items_baseline()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .font_weight(gpui::FontWeight::EXTRA_BOLD)
                        .text_size(px(13.0))
                        .child(card.title.clone()),
                )
                .child(
                    div()
                        .flex_none()
                        .text_size(px(10.0))
                        .font_weight(gpui::FontWeight::EXTRA_BOLD)
                        .text_color(color::muted(cx))
                        .child(upper(&card.tag)),
                ),
        )
        .child(
            div()
                .text_size(px(11.5))
                .text_color(color::muted(cx))
                .child(card.detail.clone()),
        )
        .when(!card.enabled, |this| {
            this.child(
                div()
                    .text_size(px(10.0))
                    .font_weight(gpui::FontWeight::EXTRA_BOLD)
                    .text_color(color::muted(cx))
                    .child(upper(later)),
            )
        })
        .into_any_element()
}

fn method_grid(view: &BudgetFormViewModel, cx: &App) -> AnyElement {
    let rows = view.methods.chunks(2).map(|cards| {
        div().flex().gap(px(10.0)).children(
            cards
                .iter()
                .map(|card| method_card(card, &view.method_later, cx)),
        )
    });
    div()
        .child(label(view.method_label.clone()))
        .child(div().flex().flex_col().gap(px(10.0)).children(rows))
        .into_any_element()
}

/// The Account chips: a selected one is solid ink with a `✓`; the keyboard cursor takes the
/// accent border while the chips are focused.
fn account_chips(view: &BudgetFormViewModel, actions: &Clicks, cx: &App) -> AnyElement {
    let choose = actions.choose(|id| vec![BudgetFormEvent::ToggleAccount(id)]);
    let chips = view.accounts.iter().map(|chip: &AccountChip| {
        let on_click = picker(choose.clone(), chip.id);
        let id = chip.id;
        div()
            .id(SharedString::from(format!("budgets-new-account-{id}")))
            .debug_selector(move || format!("budgets-new-account-{id}"))
            .cursor_pointer()
            .py(px(5.0))
            .px(px(10.0))
            .border(px(if chip.cursor { 2.0 } else { 1.0 }))
            .border_color(if chip.cursor {
                color::accent(cx)
            } else if chip.selected {
                color::foreground(cx)
            } else {
                color::border(cx)
            })
            .text_size(px(12.5))
            .font_weight(gpui::FontWeight::EXTRA_BOLD)
            .when(chip.selected, |this| {
                this.bg(color::foreground(cx))
                    .text_color(color::background(cx))
            })
            .on_click(move |_event, window, cx| on_click(window, cx))
            .child(if chip.selected {
                format!("\u{2713} {}", chip.name)
            } else {
                chip.name.clone()
            })
    });
    div()
        .child(label(view.accounts_label.clone()))
        .child(div().flex().flex_wrap().gap(px(6.0)).children(chips))
        .child(help(view.accounts_help.clone(), cx))
        .into_any_element()
}

/// A click on row `index` of the Unit's open list picks it; Edit's is locked. The Units are fixed
/// while the Dialog is open.
fn unit_option(view: &BudgetFormViewModel, actions: &Clicks) -> select_field::OnOptionClick {
    if view.editing {
        return actions.option(|_| Vec::new());
    }
    let units: Vec<_> = view
        .unit
        .options
        .iter()
        .map(|choice| choice.value)
        .collect();
    actions.option(move |index| {
        units
            .get(index)
            .map(|unit| {
                vec![
                    BudgetFormEvent::Focus(BudgetField::Unit),
                    BudgetFormEvent::Unit(*unit),
                ]
            })
            .unwrap_or_default()
    })
}

fn render(
    view: &BudgetFormViewModel,
    scroll: &mut usize,
    actions: &Clicks,
    cx: &App,
) -> AnyElement {
    let mut fields = vec![
        two_up([
            div()
                .flex_1()
                .min_w(px(0.0))
                .child(editable_text_field(
                    "budgets-new-name",
                    label(view.name.label.clone()),
                    &view.name,
                    actions.text_edits(Some(BudgetFormEvent::Focus(BudgetField::Name))),
                    cx,
                ))
                .into_any_element(),
            div()
                .flex_1()
                .min_w(px(0.0))
                .child(select_field::render(
                    SelectFieldProps {
                        id: "budgets-new-unit".into(),
                        label: view.unit.label.clone().into(),
                        options: &labels(&view.unit),
                        state: &drawn(&view.unit, view.unit_list, scroll),
                        focused: view.unit.focused,
                        accent: false,
                        read_only: view.unit_fixed.clone().map(SharedString::from),
                        on_field_click: actions.send(BudgetFormEvent::ToggleUnitList),
                        on_option_click: unit_option(view, actions),
                    },
                    cx,
                ))
                .into_any_element(),
        ]),
        method_grid(view, cx),
        account_chips(view, actions, cx),
    ];
    if let Some(start) = &view.start {
        let choose = actions.choose(|choice| vec![BudgetFormEvent::StartFrom(choice)]);
        fields.push(
            div()
                .child(segmented(
                    "budgets-new-start",
                    start.label.clone(),
                    start.focused,
                    start
                        .options
                        .iter()
                        .map(|choice| {
                            (
                                choice.label.clone(),
                                start.chosen == Some(choice.value),
                                picker(choose.clone(), choice.value),
                            )
                        })
                        .collect(),
                    cx,
                ))
                .child(help(view.start_help.clone(), cx))
                .into_any_element(),
        );
    }
    if let Some(error) = &view.error {
        fields.push(error_line(error.clone(), cx));
    }

    let card = div()
        .flex()
        .flex_col()
        .child(dialog::header(view.frame.title.clone(), false, cx))
        .child(dialog::body(fields))
        .child(dialog::action_row(
            [
                dialog::cancel_button("budgets-new-cancel", actions.cancel.clone(), cx)
                    .into_any_element(),
                dialog::confirm_button(
                    "budgets-new-confirm",
                    view.frame.submit.clone(),
                    view.frame.can_confirm,
                    false,
                    actions.confirm.clone(),
                    cx,
                )
                .into_any_element(),
            ],
            cx,
        ));
    dialog::overlay(WIDTH, false, card, cx)
}
