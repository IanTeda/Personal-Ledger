//! The Add and Edit tag dialogs' **Colour** field (#352): a "none" chip, the handoff's six preset
//! swatches (`26×26`, `gap 8px`, the pick outlined `2px`) and a free hex box that takes any other
//! colour. `lib-tags`' form Presenter keeps the hex box as the one source of the colour, so this
//! only draws its view model and reports clicks.

use std::rc::Rc;

use gpui::{AnyElement, App, SharedString, Window, div, prelude::*, px};

use super::swatch::{swatch, swatch_colour};
use lib_tags::presenter::ColourField;

use crate::{
    form::{
        dialog_fields::optional_label,
        text_box::{OnTextEdits, editable},
    },
    theme::color,
};

const SWATCH_SIZE: gpui::Pixels = px(26.0);
/// The hex box's preview swatch.
const PREVIEW_SIZE: gpui::Pixels = px(12.0);

/// Called with a pick: 0 for "none", `1..=6` for a preset.
pub type OnPick = Rc<dyn Fn(usize, &mut Window, &mut App)>;

pub struct ColourFieldProps<'a> {
    /// The dialog's id prefix, so each element id is unique.
    pub id: &'static str,
    pub field: &'a ColourField,
    pub on_pick: OnPick,
    /// The hex box's own id, `<id>-hex`.
    pub hex_id: &'static str,
    /// The hex box's mouse edits, after the event that focuses it.
    pub on_hex_edits: OnTextEdits,
}

pub fn render(props: ColourFieldProps<'_>, cx: &App) -> AnyElement {
    let ColourFieldProps {
        id,
        field,
        on_pick,
        hex_id,
        on_hex_edits,
    } = props;
    let picked = field.picked;
    let row_focused = field.row_focused;
    // The pick is outlined in ink; while the row has focus, in the accent, as a focused input is.
    let outline = if row_focused {
        color::accent(cx)
    } else {
        color::foreground(cx)
    };
    let pick = |index: usize, content: gpui::Div| {
        let on_pick = on_pick.clone();
        content
            .id(SharedString::from(format!("{id}-swatch-{index}")))
            .cursor_pointer()
            .flex_none()
            .h(SWATCH_SIZE)
            .when(picked == Some(index), |this| {
                this.border(px(2.0)).border_color(outline)
            })
            .on_click(move |_event, window, cx| on_pick(index, window, cx))
    };
    let none = pick(
        0,
        div()
            .px(px(6.0))
            .flex()
            .items_center()
            .border_1()
            .border_color(color::border(cx))
            .text_size(px(11.0))
            .text_color(color::muted(cx))
            .child(field.none.clone()),
    );
    let presets = field.swatches.iter().map(|preset| {
        pick(
            preset.pick,
            div().w(SWATCH_SIZE).bg(swatch_colour(&preset.color)),
        )
    });

    div()
        .child(optional_label(field.label.clone(), cx))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(none)
                .children(presets)
                .child(hex_box(hex_id, field, on_hex_edits, cx)),
        )
        .children(field.error.clone().map(|error| error_line(error, cx)))
        .into_any_element()
}

/// The free hex box: its own colour previewed ahead of the text once it parses.
fn hex_box(
    id: &'static str,
    field: &ColourField,
    on_edits: OnTextEdits,
    cx: &App,
) -> impl IntoElement {
    let focused = field.hex.focused;
    let preview = field.preview.clone();
    let frame = div()
        .id(id)
        .flex_1()
        .min_w(px(0.0))
        .h(SWATCH_SIZE)
        .px(px(8.0))
        .flex()
        .items_center()
        .gap(px(6.0))
        .border_1()
        .border_color(if focused {
            color::accent(cx)
        } else {
            color::border(cx)
        })
        .text_size(px(12.0))
        .when_some(preview, |this, colour| {
            this.child(swatch(Some(&colour), PREVIEW_SIZE))
        });
    editable(frame, id, &field.hex, on_edits, cx)
}

/// A field's inline error, under it in the accent text shade.
pub fn error_line(text: impl Into<SharedString>, cx: &App) -> AnyElement {
    div()
        .mt(px(6.0))
        .text_size(px(11.5))
        .font_weight(gpui::FontWeight::EXTRA_BOLD)
        .text_color(color::accent_text(cx))
        .child(text.into())
        .into_any_element()
}
