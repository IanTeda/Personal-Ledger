//! The Add category and Edit category Dialogs (`docs/ux/desktop-mockups/18-categories/README.md`'s
//! 5b and 5c) on the shared `crate::dialog` frame: Name, Type (segmented, dimmed while locked),
//! Parent category (the shared `select_field` dropdown), Monthly budget and the notice.
//!
//! The Presenter reads every Dialog command and typed key itself; the View draws its view model
//! and turns each click into an event.

use gpui::{AnyElement, App, SharedString, div, prelude::*, px};
use lib_categories::presenter::{
    CategoryField, CategoryFormEvent, CategoryFormPresenter, CategoryFormViewModel,
};
use lib_core::CategoryTypes;
use lib_shell::Hint;
use lib_viper::view::TextFieldView;

use crate::form::viper::{chosen_label, drawn, labels};
use crate::shell::view::dialog_entity::{DialogView, ModuleDialogClicks, framed};
use crate::{
    dialog,
    form::{
        dialog_fields::{editable_text_field, label, suffixed_label},
        select_field::{self, SelectFieldProps},
        text_box::OnTextEdits,
    },
    theme::color,
};

/// The Dialogs' width: the handoff's 5b and 5c.
const WIDTH: gpui::Pixels = px(440.0);

/// The open form's clicks.
type Clicks = ModuleDialogClicks<CategoryFormPresenter>;

/// The `lib-categories` form Presenter's [`DialogView`], hosted in a `ModuleDialog` (ADR-0056). Its
/// widget state is the top row of the Parent category list's window, which the View keeps between
/// draws.
impl DialogView for CategoryFormPresenter {
    type Widgets = usize;

    fn kind(view: &CategoryFormViewModel) -> &'static str {
        if view.editing {
            "EditCategory"
        } else {
            "AddCategory"
        }
    }

    fn render(
        view: &CategoryFormViewModel,
        scroll: &mut usize,
        clicks: &Clicks,
        cx: &App,
    ) -> AnyElement {
        render(view, scroll, clicks, cx)
    }

    /// The fields the form draws, between its title and whether it would confirm.
    fn readback(view: &CategoryFormViewModel) -> Vec<(&'static str, String)> {
        framed(&view.frame, readback(view))
    }

    fn hints(view: &CategoryFormViewModel) -> Vec<Hint> {
        view.hints.clone()
    }

    /// The focused text field, Name or Monthly budget, unless it is read-only: both are held on a
    /// `TextField`.
    fn text_field(view: &CategoryFormViewModel) -> Option<TextFieldView> {
        let name = (!view.name_read_only).then_some(&view.name);
        let budget = view
            .budget
            .read_only
            .is_none()
            .then_some(&view.budget.field);
        [name, budget]
            .into_iter()
            .flatten()
            .find(|field| field.focused)
            .cloned()
    }
}

fn render(
    view: &CategoryFormViewModel,
    scroll: &mut usize,
    actions: &Clicks,
    cx: &App,
) -> AnyElement {
    let id = if view.editing {
        "edit-category"
    } else {
        "add-category"
    };
    let element_id = |suffix: &str| SharedString::from(format!("{id}-{suffix}"));
    // `select_field` and `text_field` take a `'static` id, so these are spelt out.
    let (name_id, parent_id, budget_id) = if view.editing {
        (
            "edit-category-name",
            "edit-category-parent",
            "edit-category-budget",
        )
    } else {
        (
            "add-category-name",
            "add-category-parent",
            "add-category-budget",
        )
    };
    let options = labels(&view.parent);
    let state = drawn(&view.parent, view.parent_list, scroll);
    let on_field = |field: CategoryField| actions.text_edits(Some(CategoryFormEvent::Focus(field)));
    // A click on row `index` of the open list picks its parent.
    let parents: Vec<_> = view
        .parent
        .options
        .iter()
        .map(|choice| choice.value)
        .collect();
    let on_parent = actions.option(move |index| {
        parents
            .get(index)
            .map(|parent| CategoryFormEvent::Parent(*parent))
            .into_iter()
            .collect()
    });
    let name_field = if view.name_read_only {
        div()
            .child(label(view.name.label.clone()))
            .child(read_only_box(view.name.text.clone(), cx))
            .into_any_element()
    } else {
        editable_text_field(
            name_id,
            label(view.name.label.clone()),
            &view.name,
            on_field(CategoryField::Name),
            cx,
        )
    };
    let mut fields = vec![
        div()
            .child(name_field)
            .children(view.name_error.clone().map(|error| error_line(error, cx)))
            .into_any_element(),
        type_field(view, actions, cx),
        select_field::render(
            SelectFieldProps {
                id: parent_id.into(),
                label: view.parent.label.clone().into(),
                options: &options,
                state: &state,
                focused: view.parent.focused,
                accent: false,
                read_only: view
                    .parent_read_only
                    .then(|| chosen_label(&view.parent).unwrap_or_default().into()),
                // A click on the closed field focuses it and toggles its list.
                on_field_click: actions.send(CategoryFormEvent::ToggleParents),
                on_option_click: on_parent,
            },
            cx,
        ),
        budget_field(view, budget_id, on_field(CategoryField::Budget), cx),
        notice(view.notice.clone(), cx),
    ];
    fields.extend(view.refusal.clone().map(|text| error_line(text, cx)));
    let card = div()
        .flex()
        .flex_col()
        .child(dialog::header(view.frame.title.clone(), false, cx))
        .child(dialog::body(fields))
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

/// Expense and Income side by side, the chosen one filled; dimmed and not clickable while the type
/// follows the parent.
fn type_field(view: &CategoryFormViewModel, actions: &Clicks, cx: &App) -> AnyElement {
    let prefix = if view.editing { "edit-type" } else { "type" };
    let locked = view.type_locked;
    div()
        .child(label(view.category_type.label.clone()))
        .child(
            div()
                .flex()
                .gap(px(8.0))
                .children(view.category_type.options.iter().map(|choice| {
                    let chosen = view.category_type.chosen.as_ref() == Some(&choice.value);
                    let suffix = match choice.value {
                        CategoryTypes::Expense => "expense",
                        CategoryTypes::Income => "income",
                    };
                    let element = format!("{prefix}-{suffix}");
                    let value = choice.value.clone();
                    let on_click = actions.send(CategoryFormEvent::Type(value));
                    div()
                        .debug_selector({
                            let element = element.clone();
                            move || element.clone()
                        })
                        .id(SharedString::from(element))
                        .cursor_pointer()
                        .px(px(12.0))
                        .py(px(6.0))
                        .border_1()
                        .border_color(if chosen {
                            color::selection_background(cx)
                        } else {
                            color::border(cx)
                        })
                        .bg(if chosen {
                            color::selection_background(cx)
                        } else {
                            color::background(cx)
                        })
                        .text_color(if chosen {
                            color::selection_text(cx)
                        } else {
                            color::foreground(cx)
                        })
                        .text_size(px(12.0))
                        .font_weight(gpui::FontWeight::BOLD)
                        .when(!locked, |this| {
                            this.on_click(move |_event, window, cx| on_click(window, cx))
                        })
                        .when(locked, |this| this.opacity(0.6))
                        .child(choice.label.clone())
                })),
        )
        .into_any_element()
}

/// The Monthly budget input, or while read-only the text the Presenter gives in its place.
fn budget_field(
    view: &CategoryFormViewModel,
    id: &'static str,
    on_edits: OnTextEdits,
    cx: &App,
) -> AnyElement {
    let field = &view.budget.field;
    let Some(read_only) = view.budget.read_only.clone() else {
        return editable_text_field(
            id,
            suffixed_label(field.label.clone(), view.optional.clone(), cx),
            field,
            on_edits,
            cx,
        );
    };
    div()
        .child(suffixed_label(
            field.label.clone(),
            view.optional.clone(),
            cx,
        ))
        .child(read_only_box(read_only, cx))
        .into_any_element()
}

/// The dimmed box that stands in for an input while it can't be changed.
fn read_only_box(text: String, cx: &App) -> impl IntoElement {
    div()
        .w_full()
        .py(px(8.0))
        .px(px(10.0))
        .border_1()
        .border_color(color::border(cx))
        .bg(color::chrome(cx))
        .text_size(px(13.0))
        .text_color(color::muted(cx))
        .opacity(0.6)
        .child(text)
}

/// The dark-bordered note under the fields.
fn notice(text: String, cx: &App) -> AnyElement {
    div()
        .border_l(px(2.0))
        .border_color(color::foreground(cx))
        .bg(color::chrome(cx))
        .px(px(10.0))
        .py(px(10.0))
        .text_size(px(11.5))
        .text_color(color::muted(cx))
        .child(text)
        .into_any_element()
}

/// A problem with a field or a refused confirm, under the field.
fn error_line(text: String, cx: &App) -> AnyElement {
    div()
        .mt(px(4.0))
        .text_size(px(11.5))
        .font_weight(gpui::FontWeight::EXTRA_BOLD)
        .text_color(color::accent_text(cx))
        .child(text)
        .into_any_element()
}

/// The form's fields, for a test: the parent chosen, when there is one, the parents offered and
/// the fields that are read-only.
fn readback(view: &CategoryFormViewModel) -> Vec<(&'static str, String)> {
    let mut values = vec![
        ("field", format!("{:?}", view.focused)),
        ("name", view.name.text.clone()),
        (
            "type",
            view.category_type
                .chosen
                .as_ref()
                .map(|chosen| format!("{chosen:?}"))
                .unwrap_or_default(),
        ),
        ("budget", view.budget.field.text.clone()),
        ("notice", view.notice.clone()),
        (
            "error",
            view.name_error
                .clone()
                .or_else(|| view.refusal.clone())
                .unwrap_or_default(),
        ),
    ];
    if view.parent.chosen.flatten().is_some() {
        values.push(("parent", chosen_label(&view.parent).unwrap_or_default()));
    }
    // Uncategorised's Name, Parent and Type go read-only together.
    if view.name_read_only && view.parent_read_only && view.type_locked {
        values.push(("read_only", "name,parent,type".to_string()));
    }
    let parents: Vec<&str> = view
        .parent
        .options
        .iter()
        .filter(|choice| choice.value.is_some())
        .map(|choice| choice.label.as_str())
        .collect();
    values.push(("parents", parents.join(",")));
    values
}
