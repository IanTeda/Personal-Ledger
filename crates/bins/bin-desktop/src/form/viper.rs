//! The pieces a View of a VIPER module's form shares: a select's chosen label
//! (`lib_viper::view::SelectView`).

use lib_viper::view::SelectView;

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
