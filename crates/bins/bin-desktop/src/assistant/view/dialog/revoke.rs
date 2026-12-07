//! Revoke assistant (16y·revoke, DESKTOP-220): a plain confirmation with no typed-back name, on
//! the shared `crate::dialog` frame's destructive variant.

use gpui::{AnyElement, App, div, prelude::*, px};
use lib_assistant::presenter::{RevokeAssistantPresenter, RevokeViewModel};

use crate::dialog;
use crate::shell::view::dialog_entity::ModuleDialogClicks;

/// The Dialog's 560px card (16y·revoke).
const WIDTH: gpui::Pixels = px(560.0);

pub(super) fn render(
    view: &RevokeViewModel,
    clicks: &ModuleDialogClicks<RevokeAssistantPresenter>,
    cx: &App,
) -> AnyElement {
    let card = div()
        .flex()
        .flex_col()
        .child(dialog::header(view.frame.title.clone(), true, cx))
        .child(dialog::body([div()
            .text_size(px(13.0))
            .child(view.warning.clone())
            .into_any_element()]))
        .child(dialog::action_row(
            [
                dialog::cancel_button("revoke-assistant-cancel", clicks.cancel.clone(), cx)
                    .into_any_element(),
                dialog::confirm_button(
                    "revoke-assistant-confirm",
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
