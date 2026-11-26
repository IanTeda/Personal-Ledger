//! The mouse on a text box held on a `TextField` (ADR-0063, #1478): the one View every such box
//! draws its text through, so each gets click, drag, Shift+click, double- and triple-click, and on
//! Linux middle-click, as it moves onto the model.
//!
//! The View keeps no caret of its own. It hit-tests the text it drew with gpui's
//! [`ShapedLine::closest_index_for_x`] and sends the byte offset as `PlaceCaret` or `SelectWord`,
//! which the model snaps to a grapheme boundary and, in a hidden field, maps through the dots. A
//! triple-click sends select all. A drag keeps sending `PlaceCaret { extend: true }` while the
//! button is held, even outside the box, and a point past either edge is the start or the end:
//! there is no auto-scroll.
//!
//! On Linux and FreeBSD a middle-click places the caret, clearing any selection without deleting
//! it, then pastes the primary selection. Writing the primary selection is the Dialog host's, after
//! each input (`shell/view/dialog_entity.rs`).

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    App, Bounds, DispatchPhase, Div, Global, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, ShapedLine, SharedString, Stateful, Window, canvas, div,
    prelude::*, px,
};
use lib_viper::text_field::TextEdit;
use lib_viper::view::TextFieldView;

use super::caret;

/// A text box's mouse edits, sent as one input. The host puts its focus event for the box before
/// them, so a click on an unfocused box focuses it and places the caret in the same input.
pub(crate) type OnTextEdits = Rc<dyn Fn(Vec<TextEdit>, &mut Window, &mut App)>;

/// The drawn text as last laid out: where it starts and how it shaped, for a press to hit-test.
struct DrawnText {
    bounds: Bounds<Pixels>,
    line: ShapedLine,
}

impl DrawnText {
    /// The byte offset into the drawn text nearest `position`'s x: the start left of the text and
    /// the end right of it, whatever the y.
    fn offset_at(&self, position: Point<Pixels>) -> usize {
        let x = position.x - self.bounds.left();
        if x <= px(0.0) {
            return 0;
        }
        let len = self.line.len();
        let index = self.line.closest_index_for_x(x).min(len);
        // gpui answers the end for any x past the last glyph's start, so the left half of the
        // last character would put the caret after it.
        if index == len
            && let Some((last, _)) = self.line.text.char_indices().next_back()
        {
            let start = self.line.x_for_index(last);
            if x - start < self.line.width - x {
                return last;
            }
        }
        index
    }
}

/// The box a drag began in and the offset it last sent, held while the left button is down. One
/// for the App, as only one drag runs at a time.
#[derive(Default)]
struct TextDrag(Option<(&'static str, usize)>);

impl Global for TextDrag {}

/// `frame`, a text box's border and padding, made editable by the mouse: the I-beam cursor, the
/// presses that place the caret and select, and `field`'s text drawn with the caret and
/// selection where the model puts them. `id` names the box; its text is tagged `<id>-text`.
pub(crate) fn editable(
    frame: Stateful<Div>,
    id: &'static str,
    field: &TextFieldView,
    on_edits: OnTextEdits,
    cx: &App,
) -> Stateful<Div> {
    let drawn: SharedString = field.drawn().into_owned().into();
    let layout: Rc<RefCell<Option<DrawnText>>> = Rc::default();

    let press = {
        let (layout, on_edits) = (layout.clone(), on_edits.clone());
        move |event: &MouseDownEvent, window: &mut Window, cx: &mut App| {
            let Some(at) = layout
                .borrow()
                .as_ref()
                .map(|t| t.offset_at(event.position))
            else {
                return;
            };
            let edits = match event.click_count {
                0 | 1 => {
                    cx.set_global(TextDrag(Some((id, at))));
                    vec![TextEdit::PlaceCaret {
                        at,
                        extend: event.modifiers.shift,
                    }]
                }
                2 => vec![TextEdit::SelectWord { at }],
                _ => vec![TextEdit::SelectAll],
            };
            cx.stop_propagation();
            on_edits(edits, window, cx);
        }
    };

    let text = div()
        .relative()
        .min_w(px(0.0))
        .debug_selector(move || format!("{id}-text"))
        .child(caret::field_text_at(field, cx))
        .child(
            canvas(
                {
                    let drawn = drawn.clone();
                    move |bounds, window, _cx| {
                        let style = window.text_style();
                        let font_size = style.font_size.to_pixels(window.rem_size());
                        let run = style.to_run(drawn.len());
                        let line = window
                            .text_system()
                            .shape_line(drawn, font_size, &[run], None);
                        DrawnText { bounds, line }
                    }
                },
                {
                    let (layout, on_edits) = (layout.clone(), on_edits.clone());
                    move |_bounds, text, window, _cx| {
                        *layout.borrow_mut() = Some(text);
                        follow_drag(id, layout, on_edits, window);
                    }
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        );

    let frame = frame
        .cursor_text()
        .on_mouse_down(MouseButton::Left, press)
        .child(text);
    middle_click(frame, layout, on_edits)
}

/// While a drag that began in box `id` holds the left button, each move places the caret's end
/// at the pointer, inside the box or out; the release ends it.
fn follow_drag(
    id: &'static str,
    layout: Rc<RefCell<Option<DrawnText>>>,
    on_edits: OnTextEdits,
    window: &mut Window,
) {
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase != DispatchPhase::Capture {
            return;
        }
        let Some((dragging, last)) = cx.try_global::<TextDrag>().and_then(|drag| drag.0) else {
            return;
        };
        if dragging != id {
            return;
        }
        if event.pressed_button != Some(MouseButton::Left) {
            cx.set_global(TextDrag(None));
            return;
        }
        let Some(at) = layout
            .borrow()
            .as_ref()
            .map(|text| text.offset_at(event.position))
        else {
            return;
        };
        if at == last {
            return;
        }
        cx.set_global(TextDrag(Some((id, at))));
        on_edits(vec![TextEdit::PlaceCaret { at, extend: true }], window, cx);
    });
    window.on_mouse_event(move |event: &MouseUpEvent, phase, _window, cx| {
        if phase == DispatchPhase::Capture
            && event.button == MouseButton::Left
            && cx
                .try_global::<TextDrag>()
                .is_some_and(|drag| drag.0.is_some_and(|(dragging, _)| dragging == id))
        {
            cx.set_global(TextDrag(None));
        }
    });
}

/// A middle-click on the box: the caret to the click, clearing any selection without deleting
/// it, then the primary selection pasted there, as every X11 and Wayland app does.
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn middle_click(
    frame: Stateful<Div>,
    layout: Rc<RefCell<Option<DrawnText>>>,
    on_edits: OnTextEdits,
) -> Stateful<Div> {
    frame.on_mouse_down(MouseButton::Middle, move |event, window, cx| {
        let Some(at) = layout
            .borrow()
            .as_ref()
            .map(|text| text.offset_at(event.position))
        else {
            return;
        };
        let mut edits = vec![TextEdit::PlaceCaret { at, extend: false }];
        if let Some(text) = cx.read_from_primary().and_then(|item| item.text()) {
            edits.push(TextEdit::Paste(text));
        }
        cx.stop_propagation();
        on_edits(edits, window, cx);
    })
}

/// macOS and Windows have no primary selection, and a middle-click in a box does nothing.
#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
fn middle_click(
    frame: Stateful<Div>,
    _layout: Rc<RefCell<Option<DrawnText>>>,
    _on_edits: OnTextEdits,
) -> Stateful<Div> {
    frame
}
