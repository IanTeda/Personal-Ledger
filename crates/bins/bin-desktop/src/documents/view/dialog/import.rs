//! **Import files** on the shared `crate::dialog` frame: a multi-line box, one path a line.
//! `select` types a new line, so `submit` imports; why each path of an import that took none
//! failed shows under the box until the paths change. The box is held on a multi-line
//! `TextField` (ADR-0063): the caret keys, the line keys, the clipboard and the mouse edit it.

use gpui::{AnyElement, App, div, prelude::*, px};
use lib_documents::presenter::{ImportPresenter, ImportViewModel};
use lib_shell::Hint;
use lib_viper::view::TextFieldView;

use super::document_form::error_line;
use crate::dialog;
use crate::form::dialog_fields::label;
use crate::form::text_box::editable;
use crate::shell::view::dialog_entity::{DialogView, ModuleDialogClicks, framed};
use crate::theme::color;

type Clicks = ModuleDialogClicks<ImportPresenter>;

/// The `lib-documents` Import files Presenter's [`DialogView`], hosted in a `ModuleDialog`
/// (ADR-0056).
impl DialogView for ImportPresenter {
    type Widgets = ();

    fn kind(_view: &ImportViewModel) -> &'static str {
        "import"
    }

    fn render(view: &ImportViewModel, _widgets: &mut (), clicks: &Clicks, cx: &App) -> AnyElement {
        render(view, clicks, cx)
    }

    fn readback(view: &ImportViewModel) -> Vec<(&'static str, String)> {
        framed(
            &view.frame,
            vec![
                ("paths", view.paths.text.clone()),
                ("paths_caret", view.paths.caret.to_string()),
                (
                    "paths_selection",
                    view.paths
                        .selection()
                        .map(|range| format!("{}..{}", range.start, range.end))
                        .unwrap_or_default(),
                ),
                ("notes", view.notes.join("\n")),
            ],
        )
    }

    fn hints(view: &ImportViewModel) -> Vec<Hint> {
        view.hints.clone()
    }

    /// The paths box, which always has focus.
    fn text_field(view: &ImportViewModel) -> Option<TextFieldView> {
        Some(view.paths.clone())
    }
}

fn render(view: &ImportViewModel, actions: &Clicks, cx: &App) -> AnyElement {
    let field = div()
        .child(label(view.paths.label.clone()))
        .child(editable(
            div()
                .id("documents-import-paths")
                .w_full()
                .min_h(px(96.0))
                .py(px(8.0))
                .px(px(10.0))
                .border_1()
                .border_color(color::accent(cx))
                .text_size(px(12.5)),
            "documents-import-paths",
            &view.paths,
            actions.text_edits(None),
            cx,
        ))
        .children(view.notes.iter().map(|note| error_line(note.clone(), cx)))
        .into_any_element();
    let card = div()
        .flex()
        .flex_col()
        .child(dialog::header(view.frame.title.clone(), false, cx))
        .child(dialog::body([
            field,
            dialog::info_panel(view.note.clone(), cx).into_any_element(),
        ]))
        .child(dialog::action_row(
            [
                dialog::cancel_button("import-documents-cancel", actions.cancel.clone(), cx)
                    .into_any_element(),
                dialog::confirm_button(
                    "import-documents-confirm",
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
    dialog::overlay(dialog::WIDTH, false, card, cx)
}
