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
//! A multi-line box draws a row per line and hit-tests by row, then by position along it: a
//! point above the first row is on the first, one below the last on the last. Each row is
//! tagged `<id>-line-<n>`.
//!
//! On Linux and FreeBSD a middle-click places the caret, clearing any selection without deleting
//! it, then pastes the primary selection. Writing the primary selection is each text-field host's,
//! around each input, through [`with_primary`]: the Dialog host (`shell/view/dialog_entity.rs`), a
//! page (`shell/view/module_page.rs`) and the Shell's palette or explorer
//! (`shell/router/key_dispatch.rs`).

use std::cell::RefCell;
use std::ops::Range;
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

/// One drawn line as last laid out: where it sits, how it shaped and where in the drawn text it
/// starts, for a press to hit-test.
struct DrawnRow {
    bounds: Bounds<Pixels>,
    line: ShapedLine,
    start: usize,
}

/// Every drawn line, by row, as the last paint left them; a row not yet painted is `None`.
#[derive(Default)]
struct DrawnText(Vec<Option<DrawnRow>>);

impl DrawnText {
    /// The byte offset into the drawn text nearest `position`: on the row it falls in (the first
    /// above them all, the last below), then along that row.
    fn offset_at(&self, position: Point<Pixels>) -> Option<usize> {
        let rows: Vec<&DrawnRow> = self.0.iter().flatten().collect();
        let row = rows
            .iter()
            .rev()
            .find(|row| row.bounds.top() <= position.y)
            .or(rows.first())?;
        Some(row.start + row.offset_at(position))
    }
}

impl DrawnRow {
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
    let lines = line_ranges(&drawn, field.multi_line);
    let layout: Rc<RefCell<DrawnText>> = Rc::new(RefCell::new(DrawnText(
        lines.iter().map(|_| None).collect(),
    )));

    let press = {
        let (layout, on_edits) = (layout.clone(), on_edits.clone());
        move |event: &MouseDownEvent, window: &mut Window, cx: &mut App| {
            let Some(at) = layout.borrow().offset_at(event.position) else {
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

    let row = |index: usize, line: Range<usize>| {
        let contents = if drawn.is_empty() {
            caret::field_text_at(field, cx)
        } else {
            caret::line_at(field, &drawn, line.clone(), cx)
        };
        div()
            .relative()
            .min_w(px(0.0))
            .child(contents)
            .child(row_canvas(
                id,
                index,
                drawn.clone(),
                line,
                layout.clone(),
                on_edits.clone(),
            ))
    };
    let text = if field.multi_line {
        div()
            .flex()
            .flex_col()
            .min_w(px(0.0))
            .children(lines.iter().enumerate().map(|(index, line)| {
                row(index, line.clone())
                    .min_h(px(16.0))
                    .debug_selector(move || format!("{id}-line-{index}"))
            }))
    } else {
        row(0, 0..drawn.len())
    }
    .debug_selector(move || format!("{id}-text"));

    let frame = frame
        .cursor_text()
        .on_mouse_down(MouseButton::Left, press)
        .child(text);
    middle_click(frame, layout, on_edits)
}

/// The ranges of `drawn` each row draws: one for a single-line box, a line each, between the
/// line breaks, for a multi-line one.
fn line_ranges(drawn: &str, multi_line: bool) -> Vec<Range<usize>> {
    if !multi_line {
        return std::iter::once(0..drawn.len()).collect();
    }
    let mut start = 0;
    drawn
        .split('\n')
        .map(|line| {
            let range = start..start + line.len();
            start = range.end + 1;
            range
        })
        .collect()
}

/// Shapes row `index`'s `line` of `drawn` as it lays out and keeps it for the presses to
/// hit-test; the first row also follows a drag, once for the whole box.
fn row_canvas(
    id: &'static str,
    index: usize,
    drawn: SharedString,
    line: Range<usize>,
    layout: Rc<RefCell<DrawnText>>,
    on_edits: OnTextEdits,
) -> impl IntoElement {
    let start = line.start;
    canvas(
        move |bounds, window, _cx| {
            let text: SharedString = drawn[line].to_string().into();
            let style = window.text_style();
            let font_size = style.font_size.to_pixels(window.rem_size());
            let run = style.to_run(text.len());
            let line = window
                .text_system()
                .shape_line(text, font_size, &[run], None);
            DrawnRow {
                bounds,
                line,
                start,
            }
        },
        move |_bounds, row, window, _cx| {
            if let Some(slot) = layout.borrow_mut().0.get_mut(index) {
                *slot = Some(row);
            }
            if index == 0 {
                follow_drag(id, layout, on_edits, window);
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// While a drag that began in box `id` holds the left button, each move places the caret's end
/// at the pointer, inside the box or out; the release ends it.
fn follow_drag(
    id: &'static str,
    layout: Rc<RefCell<DrawnText>>,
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
        let Some(at) = layout.borrow().offset_at(event.position) else {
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
    layout: Rc<RefCell<DrawnText>>,
    on_edits: OnTextEdits,
) -> Stateful<Div> {
    frame.on_mouse_down(MouseButton::Middle, move |event, window, cx| {
        let Some(at) = layout.borrow().offset_at(event.position) else {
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
    _layout: Rc<RefCell<DrawnText>>,
    _on_edits: OnTextEdits,
) -> Stateful<Div> {
    frame
}

/// Runs `run` on `host` as one input and, on Linux and FreeBSD, writes the primary selection if it
/// left the field `read` takes from the host with a new selection: the one place a host's
/// before-read and write live. Other platforms have no primary selection, so it only runs.
pub(crate) fn with_primary<H, C, R>(
    host: &mut H,
    cx: &mut C,
    read: impl Fn(&H) -> Option<TextFieldView>,
    run: impl FnOnce(&mut H, &mut C) -> R,
) -> R
where
    C: std::ops::Deref<Target = App>,
{
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    {
        let before = read(host);
        let out = run(host, cx);
        write_primary(before.as_ref(), read(host).as_ref(), cx);
        out
    }
    #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
    {
        let _ = read;
        run(host, cx)
    }
}

/// Writes `after`'s selected text to the primary selection when the input changed which text is
/// selected: `None` for a hidden field or nothing selected, so neither writes.
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn write_primary(before: Option<&TextFieldView>, after: Option<&TextFieldView>, cx: &App) {
    let Some(text) = after.and_then(TextFieldView::selected_text) else {
        return;
    };
    fn selected(field: Option<&TextFieldView>) -> Option<(&str, Range<usize>)> {
        field.and_then(|field| Some((field.label.as_str(), field.selection()?)))
    }
    if selected(before) != selected(after) {
        cx.write_to_primary(gpui::ClipboardItem::new_string(text.to_string()));
    }
}
