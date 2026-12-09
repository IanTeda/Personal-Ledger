//! Remove from this Ledger (DESKTOP-229): a plain confirmation on the shared `crate::dialog`
//! frame's destructive variant, `lib-assistant`'s Presenter's [`DialogView`].

use gpui::{AnyElement, App, div, prelude::*, px};
use lib_assistant::presenter::{RemovePermissionPresenter, RemovePermissionViewModel};
use lib_shell::Hint;

use crate::dialog;
use crate::shell::view::dialog_entity::{DialogView, ModuleDialogClicks, framed};
use crate::theme::color;

/// The Dialog's 560px card (DESKTOP-229).
const WIDTH: gpui::Pixels = px(560.0);

impl DialogView for RemovePermissionPresenter {
    type Widgets = ();

    fn kind(_view: &RemovePermissionViewModel) -> &'static str {
        "RemovePermission"
    }

    fn render(
        view: &RemovePermissionViewModel,
        _widgets: &mut (),
        clicks: &ModuleDialogClicks<Self>,
        cx: &App,
    ) -> AnyElement {
        let card = div()
            .flex()
            .flex_col()
            .child(dialog::header(view.frame.title.clone(), true, cx))
            .child(dialog::body([
                div()
                    .text_size(px(13.0))
                    .child(view.warning.clone())
                    .into_any_element(),
                div()
                    .text_size(px(12.0))
                    .text_color(color::muted(cx))
                    .child(view.keeps.clone())
                    .into_any_element(),
            ]))
            .child(dialog::action_row(
                [
                    dialog::cancel_button("remove-permission-cancel", clicks.cancel.clone(), cx)
                        .into_any_element(),
                    dialog::confirm_button(
                        "remove-permission-confirm",
                        view.frame.submit.clone(),
                        view.frame.can_confirm,
                        true,
                        clicks.confirm.clone(),
                        cx,
                    )
                    .into_any_element(),
                ],
                cx,
            ));
        dialog::overlay(WIDTH, true, card, cx)
    }

    fn readback(view: &RemovePermissionViewModel) -> Vec<(&'static str, String)> {
        framed(
            &view.frame,
            vec![
                ("warning", view.warning.clone()),
                ("keeps", view.keeps.clone()),
            ],
        )
    }

    fn hints(view: &RemovePermissionViewModel) -> Vec<Hint> {
        view.hints.clone()
    }
}
