//! The **Match rules** field the Add (6b) and Edit (6c) payee Dialogs share: a chip row (a neutral
//! "no rules yet" chip while empty, otherwise one accent chip per rule with a `✕` to remove it),
//! then the monospace rule input and its **+ add** button.

use gpui::{AnyElement, App, SharedString, div, prelude::*, px};

use lib_viper::view::TextFieldView;

use crate::form::text_box::{OnTextEdits, editable};
use crate::shell::view::dialog_entity::OnChoose;
use crate::{dialog, form::dialog_fields, theme::color};

const MONOSPACE: &str = "monospace";

/// `id` prefixes every element id, so the Add and Edit Dialogs never share one. `on_remove_rule` is
/// called with the index of the chip whose `✕` was clicked.
#[expect(
    clippy::too_many_arguments,
    reason = "the field is part of the Payees Dialog's View, so it takes the Dialog's view-model fields and its callbacks directly"
)]
pub(super) fn render(
    id: &'static str,
    label: String,
    rules: &[String],
    no_rules: String,
    input: &TextFieldView,
    add: String,
    on_input_edits: OnTextEdits,
    on_add_click: dialog::OnClick,
    on_remove_rule: OnChoose<usize>,
    cx: &App,
) -> AnyElement {
    let chips = if rules.is_empty() {
        vec![
            div()
                .px(px(8.0))
                .py(px(3.0))
                .bg(color::chrome(cx))
                .border_1()
                .border_color(color::border(cx))
                .text_size(px(11.5))
                .text_color(color::muted(cx))
                .child(no_rules)
                .into_any_element(),
        ]
    } else {
        rules
            .iter()
            .enumerate()
            .map(|(index, rule)| rule_chip(id, index, rule, on_remove_rule.clone(), cx))
            .collect()
    };

    let hover = color::hover(cx);

    div()
        .child(dialog_fields::optional_label(label, cx))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(6.0))
                .mb(px(8.0))
                .children(chips),
        )
        .child(
            div()
                .flex()
                .gap(px(6.0))
                .child(editable(
                    div()
                        .id(SharedString::from(format!("{id}-rule-input")))
                        .debug_selector(move || format!("{id}-rule-input"))
                        .flex_1()
                        .min_w(px(0.0))
                        .py(px(8.0))
                        .px(px(10.0))
                        .border_1()
                        .border_color(if input.focused {
                            color::accent(cx)
                        } else {
                            color::border(cx)
                        })
                        .font_family(MONOSPACE)
                        .text_size(px(12.5)),
                    rule_input_id(id),
                    input,
                    on_input_edits,
                    cx,
                ))
                .child(
                    div()
                        .id(SharedString::from(format!("{id}-rule-add")))
                        .debug_selector(move || format!("{id}-rule-add"))
                        .cursor_pointer()
                        .flex_none()
                        .py(px(8.0))
                        .px(px(12.0))
                        .border_1()
                        .border_color(color::border(cx))
                        .text_size(px(12.0))
                        .font_weight(gpui::FontWeight::EXTRA_BOLD)
                        .hover(move |style| style.bg(hover))
                        .on_click(move |_event, window, cx| on_add_click(window, cx))
                        .child(add),
                ),
        )
        .into_any_element()
}

/// The rule input's id as the text box View tags it; the Add and Edit Dialogs each have their own.
fn rule_input_id(id: &'static str) -> &'static str {
    match id {
        "edit-payee" => "edit-payee-rule-input",
        _ => "add-payee-rule-input",
    }
}

/// `.tag-accent`, monospace 11.5px, `padding:3px 8px`, with a trailing `✕`.
fn rule_chip(
    id: &'static str,
    index: usize,
    rule: &str,
    on_remove_rule: OnChoose<usize>,
    cx: &App,
) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .px(px(8.0))
        .py(px(3.0))
        .bg(color::accent(cx))
        .text_color(color::selection_text(cx))
        .font_family(MONOSPACE)
        .text_size(px(11.5))
        .child(rule.to_string())
        .child(
            div()
                .id(SharedString::from(format!("{id}-rule-remove-{index}")))
                .debug_selector(move || format!("{id}-rule-remove-{index}"))
                .cursor_pointer()
                .font_weight(gpui::FontWeight::EXTRA_BOLD)
                .on_click(move |_event, window, cx| on_remove_rule(index, window, cx))
                .child("\u{2715}"),
        )
        .into_any_element()
}

/// The inline error under a field, in the accent text colour.
pub(super) fn error_line(text: String, cx: &App) -> AnyElement {
    div()
        .mt(px(6.0))
        .text_size(px(11.5))
        .font_weight(gpui::FontWeight::EXTRA_BOLD)
        .text_color(color::accent_text(cx))
        .child(text)
        .into_any_element()
}
