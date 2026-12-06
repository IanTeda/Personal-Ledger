//! The "not yet built" Dialog (ADR-0065's 2026-12-02 amendment): what running a Command the
//! Desktop hasn't built shows over the View you're on, titled with the Command, over the one line
//! the placeholder View reads too. `Enter`, `Esc` and Close shut it.

use std::rc::Rc;

use gpui::{AnyElement, App, div, prelude::*, px};
use lib_shell::{Hint, NotYetBuiltPresenter, NotYetBuiltViewModel};

use crate::{
    dialog,
    shell::view::dialog_entity::{DialogView, ModuleDialogClicks},
    theme::{color, type_scale},
};

const WIDTH: gpui::Pixels = px(420.0);

/// `lib-shell`'s [`NotYetBuiltPresenter`] hosted in a `ModuleDialog`. Read-only, so every key but
/// `Enter` and `Esc` is left to the Shell.
impl DialogView for NotYetBuiltPresenter {
    type Widgets = ();

    fn kind(_view: &NotYetBuiltViewModel) -> &'static str {
        "NotYetBuilt"
    }

    fn render(
        view: &NotYetBuiltViewModel,
        _widgets: &mut (),
        clicks: &ModuleDialogClicks<Self>,
        cx: &App,
    ) -> AnyElement {
        render(view, clicks.confirm.clone(), cx)
    }

    fn readback(view: &NotYetBuiltViewModel) -> Vec<(&'static str, String)> {
        vec![("title", view.title.clone()), ("body", view.body.clone())]
    }

    /// The card is read-only and leaves the View's hints on the status line.
    fn hints(_view: &NotYetBuiltViewModel) -> Vec<Hint> {
        Vec::new()
    }
}

fn render(view: &NotYetBuiltViewModel, on_close: dialog::OnClick, cx: &App) -> AnyElement {
    let overlay = dialog::overlay(
        WIDTH,
        false,
        div()
            .flex()
            .flex_col()
            .font_family(type_scale::FONT_FAMILY)
            .child(dialog::header(view.title.clone(), false, cx))
            .child(
                div()
                    .debug_selector(|| "not-yet-built-body".to_string())
                    .p(px(20.0))
                    .text_size(type_scale::BODY)
                    .text_color(color::faint_text(cx))
                    .child(view.body.clone()),
            )
            .child(dialog::action_row(
                [dialog::confirm_button(
                    "not-yet-built-close",
                    lib_locale::msg::dialog_close(),
                    true,
                    false,
                    Rc::clone(&on_close),
                    cx,
                )
                .into_any_element()],
                cx,
            )),
        cx,
    );
    // Keyboard input is already swallowed in `InputMode::Dialog`; this stops clicks reaching the
    // rails behind.
    div()
        .id("not-yet-built-occluder")
        .absolute()
        .inset_0()
        .occlude()
        .child(overlay)
        .into_any_element()
}
