//! Converts a terminal key into what the TUI's keymaps and text fields read: a chord in the
//! `[keybindings]` spelling, or a text edit. Every View and the Shell reach a key through here, so
//! no one module owns the conversion.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use lib_viper::text_field::TextEdit;

/// `key` as `[keybindings]` writes a chord (`ctrl+d`, `G`, `tab`, `esc`), or `None` for one the
/// keymap can't name. crossterm already reports a shifted letter as its capital.
pub(crate) fn chord(key: KeyEvent) -> Option<String> {
    let base = match key.code {
        KeyCode::Char(ch) => ch.to_string(),
        KeyCode::Tab => "tab".to_string(),
        KeyCode::BackTab => "shift+tab".to_string(),
        KeyCode::Enter => "enter".to_string(),
        KeyCode::Esc => "esc".to_string(),
        KeyCode::Down => "down".to_string(),
        KeyCode::Up => "up".to_string(),
        _ => return None,
    };
    let mut chord = String::new();
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        chord.push_str("ctrl+");
    }
    if key.modifiers.contains(KeyModifiers::ALT) {
        chord.push_str("alt+");
    }
    chord.push_str(&base);
    Some(chord)
}

/// The edit `key` makes to a text field: a printable character typed, or `Backspace`. The TUI
/// sends no other edit, so the caret stays at the end and typing appends.
pub(crate) fn edited(key: KeyEvent) -> Option<TextEdit> {
    match key.code {
        KeyCode::Char(ch)
            if !key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
        {
            Some(TextEdit::Insert(ch))
        }
        KeyCode::Backspace => Some(TextEdit::Backspace),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn a_key_becomes_the_chord_keybindings_writes() {
        assert_eq!(chord(key(KeyCode::Char('d'))).as_deref(), Some("d"));
        let shifted = KeyEvent::new(KeyCode::Char('G'), KeyModifiers::SHIFT);
        assert_eq!(chord(shifted).as_deref(), Some("G"));
        let ctrl = KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL);
        assert_eq!(chord(ctrl).as_deref(), Some("ctrl+d"));
        assert_eq!(chord(key(KeyCode::Tab)).as_deref(), Some("tab"));
        assert_eq!(chord(key(KeyCode::F(1))), None);
    }

    #[test]
    fn a_printable_key_types_and_backspace_deletes_back() {
        assert_eq!(edited(key(KeyCode::Char('c'))), Some(TextEdit::Insert('c')));
        assert_eq!(edited(key(KeyCode::Backspace)), Some(TextEdit::Backspace));
        assert_eq!(edited(key(KeyCode::Left)), None);
        let ctrl = KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL);
        assert_eq!(edited(ctrl), None);
        let alt = KeyEvent::new(KeyCode::Char('s'), KeyModifiers::ALT);
        assert_eq!(edited(alt), None);
    }
}
