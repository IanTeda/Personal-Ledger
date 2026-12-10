//! The pieces a View of a VIPER module's form shares: a select's chosen and joined labels
//! (`lib_viper::view::SelectView`), a Dialog's refusal line and a field's help line.

use gpui::{AnyElement, App, div, prelude::*, px};
use lib_viper::view::SelectView;

use crate::theme::color;

/// The label of the option `view` has chosen.
pub(crate) fn chosen_label<T: PartialEq>(view: &SelectView<T>) -> Option<String> {
    view.options
        .iter()
        .find(|choice| Some(&choice.value) == view.chosen.as_ref())
        .map(|choice| choice.label.clone())
}

/// Every option's label, joined by `|`, as a Dialog's readback lists a select's options.
pub(crate) fn joined_labels<T>(view: &SelectView<T>) -> String {
    view.options
        .iter()
        .map(|choice| choice.label.as_str())
        .collect::<Vec<_>>()
        .join("|")
}

/// Why the last confirm was refused, in the danger colour under the fields.
pub(crate) fn refusal(text: Option<String>, cx: &App) -> Option<AnyElement> {
    text.map(|text| {
        div()
            .debug_selector(|| "dialog-refusal".to_string())
            .text_size(px(12.0))
            .text_color(color::accent_text(cx))
            .child(text)
            .into_any_element()
    })
}

/// A field's 11.5px muted help line under it.
pub(crate) fn help(text: String, cx: &App) -> AnyElement {
    div()
        .mt(px(6.0))
        .text_size(px(11.5))
        .text_color(color::muted(cx))
        .child(text)
        .into_any_element()
}
