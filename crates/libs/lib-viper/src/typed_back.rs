//! The Typed-back confirmation (`GLOSSARY.md`): a delete Dialog that asks the person to type the
//! name of what they are deleting back before it confirms. One field here, so each Dialog holds
//! it rather than its own text box and its own `text() == name` check.

use crate::dialog::DialogInput;
use crate::text_field::TextField;
use crate::view::TextFieldView;

/// The text box and the name it must hold before the Dialog confirms.
#[derive(Clone, Debug)]
pub struct TypedBack {
    field: TextField,
    expected: String,
}

impl TypedBack {
    /// An empty box asking for `expected`.
    pub fn new(expected: impl Into<String>) -> Self {
        Self {
            field: TextField::single_line(""),
            expected: expected.into(),
        }
    }

    /// This box, passing each typed or pasted text through `transform`
    /// ([`TextField::transforming`]), as a Unit code is upper-cased.
    #[must_use]
    pub fn transforming(mut self, transform: fn(&str) -> String) -> Self {
        self.field = self.field.transforming(transform);
        self
    }

    /// Takes a Dialog's `input`: a [`DialogInput::Text`] edits the field and any other input is
    /// left alone. Returns whether it took the input.
    pub fn input(&mut self, input: &DialogInput) -> bool {
        match input {
            DialogInput::Text(edit) => {
                self.field.edit(edit.clone());
                true
            }
            _ => false,
        }
    }

    /// Whether the typed text equals the expected name exactly: no trimming, no case folding.
    pub fn matches(&self) -> bool {
        self.field.text() == self.expected
    }

    /// The box as drawn: `label`, the expected name as the placeholder, and focused, for it is
    /// the Dialog's only field.
    pub fn view(&self, label: String) -> TextFieldView {
        self.field.view(label, self.expected.clone(), true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text_field::TextEdit;
    use crate::typed;

    fn type_into(back: &mut TypedBack, text: &str) {
        for edit in typed(text) {
            back.input(&DialogInput::Text(edit));
        }
    }

    #[test]
    fn matches_only_on_the_exact_text() {
        let mut back = TypedBack::new("Netflix");
        assert!(!back.matches());
        type_into(&mut back, "netflix");
        assert!(!back.matches(), "case is not folded");
        back.input(&DialogInput::Text(TextEdit::SelectAll));
        type_into(&mut back, "Netflix ");
        assert!(!back.matches(), "text is not trimmed");
        back.input(&DialogInput::Text(TextEdit::Backspace));
        assert!(back.matches());
    }

    #[test]
    fn the_view_carries_the_label_and_the_expected_name_as_placeholder() {
        let back = TypedBack::new("Netflix");
        let view = back.view("Type Netflix to confirm".to_string());
        assert_eq!(view.label, "Type Netflix to confirm");
        assert_eq!(view.placeholder, "Netflix");
        assert_eq!(view.text, "");
        assert!(view.focused);
    }

    #[test]
    fn a_transform_reaches_the_field() {
        let mut back = TypedBack::new("AUD").transforming(str::to_uppercase);
        type_into(&mut back, "aud");
        assert!(back.matches());
    }

    #[test]
    fn input_edits_on_text_and_ignores_another_input() {
        let mut back = TypedBack::new("x");
        assert!(!back.input(&DialogInput::Select));
        assert!(!back.matches());
        assert!(back.input(&DialogInput::Text(TextEdit::Insert('x'))));
        assert!(back.matches());
        assert!(!back.input(&DialogInput::Submit));
        assert!(back.matches());
    }
}
