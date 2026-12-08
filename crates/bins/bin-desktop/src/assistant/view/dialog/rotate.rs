//! Rotate token (16y·rotate, DESKTOP-221): a plain confirmation with no typed-back name, on the
//! shared `crate::dialog` frame's destructive variant; then, after Rotate (16y·rotated,
//! DESKTOP-222), the new token shown once on Add assistant's token card.

use gpui::{AnyElement, App, div, prelude::*, px};
use lib_assistant::presenter::{RotateTokenEvent, RotateTokenPresenter, RotateTokenViewModel};

use super::assistant_form::token_card;
use crate::dialog;
use crate::shell::view::dialog_entity::ModuleDialogClicks;

/// The Dialog's 560px card (16y·rotate).
const WIDTH: gpui::Pixels = px(560.0);

pub(super) fn render(
    view: &RotateTokenViewModel,
    clicks: &ModuleDialogClicks<RotateTokenPresenter>,
    cx: &App,
) -> AnyElement {
    if let Some(rotated) = &view.rotated {
        return token_card(
            rotated,
            clicks.send(RotateTokenEvent::CopyToken),
            clicks.confirm.clone(),
            cx,
        );
    }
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
                dialog::cancel_button("rotate-token-cancel", clicks.cancel.clone(), cx)
                    .into_any_element(),
                dialog::confirm_button(
                    "rotate-token-confirm",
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
