//! The drawing every VIPER Dialog's TUI window shares (the Units and the Assistants Dialogs): the
//! window's size and place, a field's label and text line, and the footer of keys.

use lib_shell::DialogCommand;
use lib_viper::keymap::{Keymap, SELECT};
use lib_viper::view::{DialogFrame, Hint, TextFieldView};
use ratatui::{
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
};

use crate::colours::Colours;
use crate::popup::REFERENCE_TERMINAL_WIDTH;

/// The window's width: the ~88% of the reference terminal the unit forms have always taken
/// (`docs/ux/tui-mockups/07-units/README.md` "The forms").
pub(crate) const POPUP_WIDTH: u16 = (REFERENCE_TERMINAL_WIDTH as u32 * 88 / 100) as u16;

/// What separates one footer key from the next.
const FOOTER_SEPARATOR: &str = " \u{b7} ";

/// A field's label, padded to the Dialog's label column `width`, bold while the field has focus.
pub(crate) fn label(text: &str, focused: bool, width: u16, c: &Colours) -> Span<'static> {
    let style = if focused {
        Style::default().add_modifier(Modifier::BOLD)
    } else {
        c.muted()
    };
    Span::styled(format!("{text:<width$}", width = usize::from(width)), style)
}

/// A text field's line: its label, then what it holds or its placeholder, with the caret while it
/// has focus. A hidden field (an API key) draws its dots.
pub(crate) fn text_line(field: &TextFieldView, label_width: u16, c: &Colours) -> Line<'static> {
    let drawn = field.drawn();
    let empty = drawn.is_empty();
    let value = if empty {
        Span::styled(field.placeholder.clone(), c.muted())
    } else {
        Span::raw(drawn.into_owned())
    };
    let mut spans = vec![label(&field.label, field.focused, label_width, c)];
    if field.focused && empty {
        // The caret sits before the placeholder, which typing replaces.
        spans.push(Span::styled(" ", c.cursor()));
        spans.push(value);
    } else {
        spans.push(value);
        if field.focused {
            spans.push(Span::styled(" ", c.cursor()));
        }
    }
    Line::from(spans)
}

/// `enter Add · tab next field · up/down choose · esc cancel`: the submit, dimmed while it can't
/// confirm and in the danger colour when it destroys something, then `hints`, the keys the Dialog
/// takes, each chord already read from `keymap`.
pub(crate) fn footer_line<'a>(
    dialog: &DialogFrame,
    hints: impl IntoIterator<Item = Hint>,
    keymap: &Keymap<DialogCommand>,
    c: &Colours,
) -> Line<'a> {
    let submit = if !dialog.can_confirm {
        c.muted()
    } else if dialog.destructive {
        c.negative().add_modifier(Modifier::BOLD)
    } else {
        Style::default().add_modifier(Modifier::BOLD)
    };
    let confirm = keymap.hint_chord(SELECT);
    let mut spans = vec![Span::styled(format!("{confirm} {}", dialog.submit), submit)];
    for hint in hints {
        spans.push(Span::styled(
            format!("{FOOTER_SEPARATOR}{} {}", hint.chord, hint.action),
            c.muted(),
        ));
    }
    Line::from(spans)
}

/// A window `content_rows` tall plus its border, centred across `area` and anchored in its top
/// third, shrunk to fit a short terminal.
pub(crate) fn popup_rect(area: Rect, content_rows: u16) -> Rect {
    let width = POPUP_WIDTH.min(area.width);
    let x = area.x + area.width.saturating_sub(width) / 2;
    let height = content_rows.saturating_add(2).min(area.height);
    let anchor_y = area.y + (area.height / 6).max(1);
    let y = anchor_y.min(area.y + area.height.saturating_sub(height));
    Rect {
        x,
        y,
        width,
        height,
    }
}
