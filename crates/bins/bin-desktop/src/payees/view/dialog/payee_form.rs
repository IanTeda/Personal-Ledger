//! The Add payee and Edit payee Dialogs (`docs/ux/desktop-mockups/20-payees/README.md`'s 6b and
//! 6c) on the shared `crate::dialog` frame: Name, Default category (the shared `select_field`
//! dropdown), the Match rules field and a callout.
//!
//! What each key means is the Presenter's (`lib_payees::presenter::PayeeFormPresenter`); this View
//! draws the form and turns its clicks into Presenter events.

use gpui::{AnyElement, App, div, prelude::*, px};
use lib_payees::presenter::{PayeeField, PayeeFormEvent, PayeeFormPresenter, PayeeFormViewModel};
use lib_shell::Hint;
use lib_viper::view::TextFieldView;

use super::rules_field;
use crate::form::viper::{chosen_label, drawn, labels};
use crate::shell::view::dialog_entity::{DialogView, ModuleDialogClicks, framed};
use crate::{
    dialog,
    form::{
        dialog_fields::{editable_text_field, label},
        select_field::{self, SelectFieldProps},
    },
    theme::color,
};

/// The Dialogs' width: the handoff's 6b and 6c.
const WIDTH: gpui::Pixels = px(460.0);

/// The open form's clicks.
type Clicks = ModuleDialogClicks<PayeeFormPresenter>;

/// The `lib-payees` form Presenter's [`DialogView`], hosted in a `ModuleDialog` (ADR-0056). Its
/// widget state is the top row of the Default category list's window, which the View keeps between
/// draws.
impl DialogView for PayeeFormPresenter {
    type Widgets = usize;

    fn kind(view: &PayeeFormViewModel) -> &'static str {
        if view.editing {
            "EditPayee"
        } else {
            "AddPayee"
        }
    }

    fn render(
        view: &PayeeFormViewModel,
        scroll: &mut usize,
        clicks: &Clicks,
        cx: &App,
    ) -> AnyElement {
        render(view, scroll, clicks, cx)
    }

    /// The fields the form draws, between its title and whether it would confirm.
    fn readback(view: &PayeeFormViewModel) -> Vec<(&'static str, String)> {
        framed(&view.frame, readback(view))
    }

    fn hints(view: &PayeeFormViewModel) -> Vec<Hint> {
        view.hints.clone()
    }

    /// The Name or the rule input, whichever has focus; the Default category is a select.
    fn text_field(view: &PayeeFormViewModel) -> Option<TextFieldView> {
        [&view.name, &view.rule_input]
            .into_iter()
            .find(|field| field.focused)
            .cloned()
    }
}

/// The form, its Default category list's window scrolled from `scroll`, which this draw moves to
/// follow the highlight.
fn render(view: &PayeeFormViewModel, scroll: &mut usize, actions: &Clicks, cx: &App) -> AnyElement {
    let id = if view.editing {
        "edit-payee"
    } else {
        "add-payee"
    };
    let element_id = |suffix: &str| gpui::SharedString::from(format!("{id}-{suffix}"));
    // `select_field` and `text_field` take a `'static` id, so these two are spelt out.
    let (name_id, category_id) = if view.editing {
        ("edit-payee-name", "edit-payee-category")
    } else {
        ("add-payee-name", "add-payee-category")
    };
    let options = labels(&view.default_category);
    // A click on row `index` of the open list picks its Category.
    let categories: Vec<_> = view
        .default_category
        .options
        .iter()
        .map(|choice| choice.value)
        .collect();
    let on_category = actions.option(move |index| {
        categories
            .get(index)
            .map(|category| PayeeFormEvent::Category(*category))
            .into_iter()
            .collect()
    });
    let card = div()
        .flex()
        .flex_col()
        .child(dialog::header(view.frame.title.clone(), false, cx))
        .child(dialog::body([
            div()
                .child(editable_text_field(
                    name_id,
                    label(view.name.label.clone()),
                    &view.name,
                    actions.text_edits(Some(PayeeFormEvent::Focus(PayeeField::Name))),
                    cx,
                ))
                .children(
                    view.name_error
                        .clone()
                        .map(|error| rules_field::error_line(error, cx)),
                )
                .into_any_element(),
            select_field::render(
                SelectFieldProps {
                    id: category_id.into(),
                    label: view.default_category.label.clone().into(),
                    options: &options,
                    state: &drawn(&view.default_category, view.default_category_list, scroll),
                    focused: view.default_category.focused,
                    accent: false,
                    read_only: None,
                    // A click on the closed field focuses it and toggles its list.
                    on_field_click: actions.send(PayeeFormEvent::ToggleCategories),
                    on_option_click: on_category,
                },
                cx,
            ),
            div()
                .child(rules_field::render(
                    id,
                    view.rule_input.label.clone(),
                    &view.rules,
                    view.no_rules.clone(),
                    &view.rule_input,
                    view.rule_add.clone(),
                    actions.text_edits(Some(PayeeFormEvent::Focus(PayeeField::Rule))),
                    actions.send(PayeeFormEvent::AddRule),
                    actions.option(|index| vec![PayeeFormEvent::RemoveRule(index)]),
                    cx,
                ))
                .children(
                    view.rule_error
                        .clone()
                        .map(|error| rules_field::error_line(error, cx)),
                )
                .into_any_element(),
            callout(view, cx),
        ]))
        .child(dialog::action_row(
            [
                dialog::cancel_button(element_id("cancel"), actions.cancel.clone(), cx)
                    .into_any_element(),
                dialog::confirm_button(
                    element_id("confirm"),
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

/// Add's dark-bordered note on how rules match; Edit's red-bordered usage warning while Splits
/// carry the Payee.
fn callout(view: &PayeeFormViewModel, cx: &App) -> AnyElement {
    let border = if view.callout.warning {
        color::negative(cx)
    } else {
        color::foreground(cx)
    };
    div()
        .p(px(10.0))
        .bg(color::chrome(cx))
        .border_l(px(2.0))
        .border_color(border)
        .text_size(px(11.5))
        .text_color(color::muted(cx))
        .child(view.callout.text.clone())
        .into_any_element()
}

/// The form's fields, for a test.
fn readback(view: &PayeeFormViewModel) -> Vec<(&'static str, String)> {
    vec![
        ("field", format!("{:?}", view.focused)),
        ("name", view.name.text.clone()),
        (
            "category",
            chosen_label(&view.default_category).unwrap_or_default(),
        ),
        ("rules", view.rules.join(", ")),
        ("rule_input", view.rule_input.text.clone()),
        (
            "error",
            view.name_error
                .clone()
                .or_else(|| view.rule_error.clone())
                .unwrap_or_default(),
        ),
    ]
}
