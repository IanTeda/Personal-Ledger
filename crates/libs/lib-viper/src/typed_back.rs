//! The Typed-back confirmation (`GLOSSARY.md`): a delete Dialog that asks the person to type the
//! name of what they are deleting back before it confirms. One field here, so each Dialog holds
//! it rather than its own text box and its own `text() == name` check.

use crate::text_field::{TextEdit, TextField};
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

    pub fn edit(&mut self, edit: TextEdit) {
        self.field.edit(edit);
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

    pub fn field(&self) -> &TextField {
        &self.field
    }

    pub fn field_mut(&mut self) -> &mut TextField {
        &mut self.field
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typed;

    fn type_into(back: &mut TypedBack, text: &str) {
        for edit in typed(text) {
            back.edit(edit);
        }
    }

    #[test]
    fn matches_only_on_the_exact_text() {
        let mut back = TypedBack::new("Netflix");
        assert!(!back.matches());
        type_into(&mut back, "netflix");
        assert!(!back.matches(), "case is not folded");
        back.edit(TextEdit::SelectAll);
        type_into(&mut back, "Netflix ");
        assert!(!back.matches(), "text is not trimmed");
        back.edit(TextEdit::Backspace);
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
        assert_eq!(back.field().text(), "AUD");
        assert!(back.matches());
    }

    #[test]
    fn field_mut_edits_the_same_text() {
        let mut back = TypedBack::new("x");
        back.field_mut().edit(TextEdit::Insert('x'));
        assert!(back.matches());
    }
}
