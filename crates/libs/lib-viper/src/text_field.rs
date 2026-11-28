//! A text field's model (ADR-0063): its text, caret and selection, changed only through
//! [`TextField::edit`], so every editing rule (cleaning a paste, refusing a hidden field's cut,
//! stepping by grapheme cluster) is written and tested once, without a UI toolkit.
//!
//! Positions are byte offsets. Inside the model they index the text; in the view model and in
//! [`TextEdit::PlaceCaret`] and [`TextEdit::SelectWord`] they index the text the View drew, which
//! for a hidden field is one [`DOT`] per grapheme, so the View never sees the real text.
//!
//! The clipboard is the Client's: it reads the selection from the view model to copy, and sends
//! [`TextEdit::Paste`] with the clipboard's text to paste.

use std::fmt;
use std::ops::Range;

use secrecy::zeroize::Zeroize;
use secrecy::{ExposeSecret, ExposeSecretMut, SecretBox, SecretString};
use unicode_segmentation::UnicodeSegmentation;

use crate::view::{SecretView, TextFieldView};

/// What a hidden field draws in place of each grapheme of its text.
pub const DOT: char = '•';

/// One edit a [`TextField`] takes. With a selection, any delete deletes the selection, and typing
/// or a paste replaces it. A move with `extend` keeps the selection's other end where it is;
/// without it the selection collapses.
#[derive(Clone, PartialEq, Eq)]
pub enum TextEdit {
    /// Type a character at the caret.
    Insert(char),
    Backspace,
    Delete,
    /// Delete back to the start of the word before the caret.
    DeleteWordBack,
    /// Delete forward to the end of the word after the caret.
    DeleteWordForward,
    /// Paste the clipboard's text at the caret.
    Paste(String),
    /// Delete the selection, which the Client has already copied. Refused while hidden.
    Cut,
    Left {
        extend: bool,
    },
    Right {
        extend: bool,
    },
    /// To the start of the word before the caret, over any whitespace and punctuation.
    WordLeft {
        extend: bool,
    },
    /// To the end of the word after the caret, over any whitespace and punctuation.
    WordRight {
        extend: bool,
    },
    LineStart {
        extend: bool,
    },
    LineEnd {
        extend: bool,
    },
    TextStart {
        extend: bool,
    },
    TextEnd {
        extend: bool,
    },
    /// Up a line break, keeping the column the caret had when the line moves began.
    LineUp {
        extend: bool,
    },
    LineDown {
        extend: bool,
    },
    SelectAll,
    /// A click: the caret to the grapheme boundary nearest `at`, a byte offset into the drawn
    /// text.
    PlaceCaret {
        at: usize,
        extend: bool,
    },
    /// A double-click: select the word, or the run of whitespace or punctuation, at `at`.
    SelectWord {
        at: usize,
    },
    /// Show or hide a hidden field's text; ignored by any other.
    Reveal,
}

/// `text` as a person types it: one [`TextEdit::Insert`] per character, so each meets the field's
/// accept rule on its own, as a key does. A test that drives a field with it sees the rule refuse
/// the characters it would refuse from the keyboard. It is not a [`TextEdit::Paste`] because a
/// paste is cleaned first (trimmed, its control characters dropped), which would mask the rule
/// under test. To replace text already in the field, send [`TextEdit::SelectAll`] before it.
pub fn typed(text: &str) -> impl Iterator<Item = TextEdit> + '_ {
    text.chars().map(TextEdit::Insert)
}

/// `text` typed over whatever the field holds: [`TextEdit::SelectAll`], then [`typed`], whose
/// first accepted character replaces the selection, as a person's would. Only `""` adds a
/// [`TextEdit::Backspace`], since typing nothing after a select-all clears nothing; a character
/// the accept rule refuses so leaves the selected text as it was. It is not a [`TextEdit::Paste`]
/// for the reason `typed` isn't: a paste is cleaned first, which would mask the rule under test.
pub fn retyped(text: &str) -> impl Iterator<Item = TextEdit> + '_ {
    std::iter::once(TextEdit::SelectAll)
        .chain(text.is_empty().then_some(TextEdit::Backspace))
        .chain(typed(text))
}

/// A paste's text may be a credential bound for a hidden field, so it never reaches a log through
/// `{:?}`: only its length does.
impl fmt::Debug for TextEdit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Insert(_) => f.write_str("Insert(..)"),
            Self::Backspace => f.write_str("Backspace"),
            Self::Delete => f.write_str("Delete"),
            Self::DeleteWordBack => f.write_str("DeleteWordBack"),
            Self::DeleteWordForward => f.write_str("DeleteWordForward"),
            Self::Paste(text) => write!(f, "Paste({} bytes)", text.len()),
            Self::Cut => f.write_str("Cut"),
            Self::Left { extend } => write!(f, "Left {{ extend: {extend} }}"),
            Self::Right { extend } => write!(f, "Right {{ extend: {extend} }}"),
            Self::WordLeft { extend } => write!(f, "WordLeft {{ extend: {extend} }}"),
            Self::WordRight { extend } => write!(f, "WordRight {{ extend: {extend} }}"),
            Self::LineStart { extend } => write!(f, "LineStart {{ extend: {extend} }}"),
            Self::LineEnd { extend } => write!(f, "LineEnd {{ extend: {extend} }}"),
            Self::TextStart { extend } => write!(f, "TextStart {{ extend: {extend} }}"),
            Self::TextEnd { extend } => write!(f, "TextEnd {{ extend: {extend} }}"),
            Self::LineUp { extend } => write!(f, "LineUp {{ extend: {extend} }}"),
            Self::LineDown { extend } => write!(f, "LineDown {{ extend: {extend} }}"),
            Self::SelectAll => f.write_str("SelectAll"),
            Self::PlaceCaret { at, extend } => {
                write!(f, "PlaceCaret {{ at: {at}, extend: {extend} }}")
            }
            Self::SelectWord { at } => write!(f, "SelectWord {{ at: {at} }}"),
            Self::Reveal => f.write_str("Reveal"),
        }
    }
}

/// The bytes a hidden field reserves up front, so typing a key never lets its `String`
/// reallocate and leave a copy behind in the freed buffer.
const HIDDEN_CAPACITY: usize = 256;

enum Content {
    Plain(String),
    /// A credential: its text never reaches the view model while hidden, and even shown it is
    /// held as a secret so it zeroes on drop. It is edited in place, growing only through
    /// [`grow_hidden`], so no copy of it is left unzeroed in freed memory.
    Hidden {
        text: SecretBox<String>,
        shown: bool,
    },
}

impl Clone for Content {
    fn clone(&self) -> Self {
        match self {
            Self::Plain(text) => Self::Plain(text.clone()),
            Self::Hidden { text, shown } => Self::Hidden {
                text: hidden_text(text.expose_secret()),
                shown: *shown,
            },
        }
    }
}

/// `text` in a new secret buffer with room to be typed into.
fn hidden_text(text: &str) -> SecretBox<String> {
    SecretBox::init_with_mut(|buffer: &mut String| {
        buffer.reserve_exact(text.len().max(HIDDEN_CAPACITY));
        buffer.push_str(text);
    })
}

/// Makes room for `needed` bytes in a hidden field's buffer. A `String` outgrowing its capacity
/// would copy itself and free the old buffer unzeroed, so a bigger buffer is made here and the
/// old one zeroed before it goes.
fn grow_hidden(text: &mut String, needed: usize) {
    if needed <= text.capacity() {
        return;
    }
    let mut grown = String::with_capacity(needed.max(text.capacity() * 2));
    grown.push_str(text);
    std::mem::swap(text, &mut grown);
    grown.zeroize();
}

/// The digit rule: an ASCII digit only.
pub fn digit(_before: &str, _after: &str, c: char) -> bool {
    c.is_ascii_digit()
}

/// The decimal amount rule: digits, and a point only when the text, `before` and `after` where
/// it goes, has none.
pub fn decimal_amount(before: &str, after: &str, c: char) -> bool {
    c.is_ascii_digit() || (c == '.' && !before.contains('.') && !after.contains('.'))
}

/// The decimal amount rule with a sign: also a `-`, only at the start of a text that has none.
/// Nothing goes ahead of a leading `-`.
pub fn signed_decimal_amount(before: &str, after: &str, c: char) -> bool {
    if before.is_empty() && after.starts_with('-') {
        return false;
    }
    decimal_amount(before, after, c) || (c == '-' && before.is_empty())
}

/// A text field's text, caret and selection. Built single-line, multi-line or hidden, optionally
/// with an accept rule; the caret starts at the end of the text.
#[derive(Clone)]
pub struct TextField {
    content: Content,
    multi_line: bool,
    /// The rule typing and a paste both go through.
    accept: Option<fn(&str, &str, char) -> bool>,
    /// The change typing and a paste both make to the text they insert, before the accept rule.
    transform: Option<fn(&str) -> String>,
    caret: usize,
    /// The selection's other end; equal to `caret` with nothing selected.
    anchor: usize,
    /// The column, in graphemes, a run of line moves keeps to.
    goal: Option<usize>,
}

impl fmt::Debug for TextField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut debug = f.debug_struct("TextField");
        match &self.content {
            Content::Plain(text) => debug.field("text", text),
            Content::Hidden { shown, .. } => debug.field("hidden", &!shown),
        };
        debug
            .field("multi_line", &self.multi_line)
            .field("caret", &self.caret)
            .field("anchor", &self.anchor)
            .finish_non_exhaustive()
    }
}

impl TextField {
    /// A one-line field: a paste loses its line breaks and tabs and is trimmed.
    pub fn single_line(text: impl Into<String>) -> Self {
        Self::new(Content::Plain(text.into()), false)
    }

    /// A field whose text keeps its newlines and moves by line.
    pub fn multi_line(text: impl Into<String>) -> Self {
        Self::new(Content::Plain(text.into()), true)
    }

    /// A one-line field for a credential, starting hidden. It takes no accept rule: a credential
    /// is opaque, and the field refuses control characters itself.
    pub fn hidden(text: SecretString) -> Self {
        let text = hidden_text(text.expose_secret());
        Self::new(Content::Hidden { text, shown: false }, false)
    }

    /// This field, judging each typed or pasted character with `rule` against the text on either
    /// side of where it goes: `before` it, the text ahead of the selection being replaced with
    /// the characters of this edit already kept, and `after` it, the text behind the selection. A
    /// refused character drops and the rest of a paste is kept, so a rule such as "one decimal
    /// point" can be written once. The rule sees only what the field keeps: a control character,
    /// but for a newline in a multi-line field, has already dropped. The text it already holds is
    /// not filtered. A hidden field takes no rule, and asserts it in debug builds.
    #[must_use]
    pub fn accepting(mut self, rule: fn(&str, &str, char) -> bool) -> Self {
        debug_assert!(
            !matches!(self.content, Content::Hidden { .. }),
            "a hidden field takes no accept rule"
        );
        self.accept = Some(rule);
        self
    }

    /// This field, passing the text each typed character (as a one-character string) or paste
    /// inserts through `transform` before the accept rule, which so sees what will land. A move,
    /// a delete, the text already held and `set_text` are not transformed. A hidden field takes
    /// none, and asserts it in debug builds.
    #[must_use]
    pub fn transforming(mut self, transform: fn(&str) -> String) -> Self {
        debug_assert!(
            !matches!(self.content, Content::Hidden { .. }),
            "a hidden field takes no transform"
        );
        self.transform = Some(transform);
        self
    }

    fn new(content: Content, multi_line: bool) -> Self {
        let mut field = Self {
            content,
            multi_line,
            accept: None,
            transform: None,
            caret: 0,
            anchor: 0,
            goal: None,
        };
        field.caret = field.raw().len();
        field.anchor = field.caret;
        field
    }

    /// The text of a field that isn't hidden. A hidden field's is reached only through
    /// [`Self::secret`], so it can't slip into a view model or a log as a plain string; this is
    /// empty for one.
    pub fn text(&self) -> &str {
        match &self.content {
            Content::Plain(text) => text,
            Content::Hidden { .. } => "",
        }
    }

    /// A hidden field's text, `None` for any other.
    pub fn secret(&self) -> Option<&SecretBox<String>> {
        match &self.content {
            Content::Plain(_) => None,
            Content::Hidden { text, .. } => Some(text),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.raw().is_empty()
    }

    /// Whether this is a hidden field whose text is hidden now.
    pub fn is_hidden(&self) -> bool {
        matches!(self.content, Content::Hidden { shown: false, .. })
    }

    /// Hides a hidden field's text again, as when focus leaves it.
    pub fn hide(&mut self) {
        if let Content::Hidden { shown, .. } = &mut self.content {
            *shown = false;
        }
    }

    /// Replaces the text, the caret going to its end: a Presenter clearing or refilling a field.
    pub fn set_text(&mut self, text: impl Into<String>) {
        let text = text.into();
        let end = text.len();
        self.store(text);
        self.caret = end;
        self.anchor = end;
        self.goal = None;
    }

    /// The field as drawn, with the label, placeholder and focus its Presenter gives it.
    pub fn view(&self, label: String, placeholder: String, focused: bool) -> TextFieldView {
        let (text, secret) = match &self.content {
            Content::Plain(text) => (text.clone(), None),
            Content::Hidden { text, shown: true } => {
                (text.expose_secret().to_string(), Some(SecretView::Shown))
            }
            Content::Hidden { shown: false, .. } => (
                String::new(),
                Some(SecretView::Hidden {
                    len: self.raw().graphemes(true).count(),
                }),
            ),
        };
        TextFieldView {
            label,
            text,
            placeholder,
            focused,
            caret: self.drawn_offset(self.caret),
            anchor: self.drawn_offset(self.anchor),
            secret,
            multi_line: self.multi_line,
        }
    }

    /// Applies one edit. An edit the field refuses (a hidden cut, a refused character) leaves it
    /// as it was.
    pub fn edit(&mut self, edit: TextEdit) {
        if !matches!(edit, TextEdit::LineUp { .. } | TextEdit::LineDown { .. }) {
            self.goal = None;
        }
        match edit {
            TextEdit::Insert(c) => {
                let mut kept = self.kept(c.encode_utf8(&mut [0; 4]));
                if !kept.is_empty() {
                    self.replace_selection(&kept);
                }
                self.forget(&mut kept);
            }
            TextEdit::Paste(mut text) => {
                let mut cleaned = self.clean(&text);
                if !cleaned.is_empty() {
                    self.replace_selection(&cleaned);
                }
                self.forget(&mut cleaned);
                self.forget(&mut text);
            }
            TextEdit::Backspace => self.delete_or(Self::previous_boundary),
            TextEdit::Delete => self.delete_or(Self::next_boundary),
            TextEdit::DeleteWordBack => self.delete_or(Self::word_left),
            TextEdit::DeleteWordForward => self.delete_or(Self::word_right),
            TextEdit::Cut => {
                if !self.is_hidden() {
                    self.replace_selection("");
                }
            }
            TextEdit::Left { extend } => {
                let to = match self.selection() {
                    Some(selection) if !extend => selection.start,
                    _ => self.previous_boundary(self.caret),
                };
                self.move_to(to, extend);
            }
            TextEdit::Right { extend } => {
                let to = match self.selection() {
                    Some(selection) if !extend => selection.end,
                    _ => self.next_boundary(self.caret),
                };
                self.move_to(to, extend);
            }
            TextEdit::WordLeft { extend } => self.move_to(self.word_left(self.caret), extend),
            TextEdit::WordRight { extend } => self.move_to(self.word_right(self.caret), extend),
            TextEdit::LineStart { extend } => self.move_to(self.line_start(self.caret), extend),
            TextEdit::LineEnd { extend } => self.move_to(self.line_end(self.caret), extend),
            TextEdit::TextStart { extend } => self.move_to(0, extend),
            TextEdit::TextEnd { extend } => self.move_to(self.raw().len(), extend),
            TextEdit::LineUp { extend } => self.move_line(false, extend),
            TextEdit::LineDown { extend } => self.move_line(true, extend),
            TextEdit::SelectAll => {
                self.anchor = 0;
                self.caret = self.raw().len();
            }
            TextEdit::PlaceCaret { at, extend } => {
                let to = self.model_offset(at);
                self.move_to(to, extend);
            }
            TextEdit::SelectWord { at } => {
                let span = self.span_at(self.model_offset(at));
                self.anchor = span.start;
                self.caret = span.end;
            }
            TextEdit::Reveal => {
                if let Content::Hidden { shown, .. } = &mut self.content {
                    *shown = !*shown;
                }
            }
        }
    }

    /// The text whatever the kind, for the model's own arithmetic.
    fn raw(&self) -> &str {
        match &self.content {
            Content::Plain(text) => text,
            Content::Hidden { text, .. } => text.expose_secret(),
        }
    }

    /// Replaces the whole text. A hidden field copies it into its own buffer and zeroes the
    /// `String` it was handed, so the caller's copy doesn't outlive the edit.
    fn store(&mut self, mut text: String) {
        match &mut self.content {
            Content::Plain(plain) => *plain = text,
            Content::Hidden { text: secret, .. } => {
                let secret = secret.expose_secret_mut();
                secret.zeroize();
                grow_hidden(secret, text.len());
                secret.push_str(&text);
                text.zeroize();
            }
        }
    }

    /// Zeroes a working copy of typed or pasted text once a hidden field has taken it in.
    fn forget(&self, text: &mut String) {
        if matches!(self.content, Content::Hidden { .. }) {
            text.zeroize();
        }
    }

    fn selection(&self) -> Option<Range<usize>> {
        (self.caret != self.anchor)
            .then(|| self.caret.min(self.anchor)..self.caret.max(self.anchor))
    }

    /// The characters of `typed` the field keeps. A control character drops, but for a newline
    /// in a multi-line field, before any text rule: typing can't produce one, but a paste can,
    /// and no box wants an escape or a null. A text rule judges each remaining character against
    /// the text ahead of the selection with the ones kept before it, and the text behind the
    /// selection; the text ahead is copied only when the field has a rule, and a hidden field
    /// never has one, so it never copies its secret. Nor does a hidden field have a transform,
    /// so `typed` is the only copy coming in, and `kept` is reserved at its length (the most it
    /// can keep) so it never reallocates and frees an unzeroed copy of a secret.
    fn kept(&self, typed: &str) -> String {
        let range = self.selection().unwrap_or(self.caret..self.caret);
        let raw = self.raw();
        let (before, after) = (&raw[..range.start], &raw[range.end..]);
        let mut ahead: Option<String> = None;
        let transformed = self.transform.map(|transform| transform(typed));
        let source = transformed.as_deref().unwrap_or(typed);
        let mut kept = String::with_capacity(source.len());
        for c in source.chars() {
            let control = c.is_control() && !(self.multi_line && c == '\n');
            let accepted = !control
                && match self.accept {
                    None => true,
                    Some(rule) => rule(ahead.get_or_insert_with(|| before.to_string()), after, c),
                };
            if accepted {
                kept.push(c);
                if let Some(ahead) = ahead.as_mut() {
                    ahead.push(c);
                }
            }
        }
        kept
    }

    /// A paste as this field takes it: one line trimmed for a single-line field, newlines kept
    /// (a `\r\n` or lone `\r` read as one) for a multi-line one, then what [`Self::kept`] keeps.
    /// `one_line` is reserved at the paste's length, so a hidden field's working copy never
    /// reallocates and is zeroed once read.
    fn clean(&self, text: &str) -> String {
        if self.multi_line {
            // These copies are never zeroed, which is safe only because a hidden field is
            // single-line and never takes this path.
            return self.kept(&text.replace("\r\n", "\n").replace('\r', "\n"));
        }
        let mut one_line = String::with_capacity(text.len());
        for c in text.chars() {
            if !matches!(c, '\n' | '\r' | '\t') {
                one_line.push(c);
            }
        }
        let kept = self.kept(one_line.trim());
        self.forget(&mut one_line);
        kept
    }

    /// Replaces the selection with `with`. A hidden field edits its buffer in place, with room
    /// made first so the splice can't reallocate.
    fn replace_selection(&mut self, with: &str) {
        let range = self.selection().unwrap_or(self.caret..self.caret);
        match &mut self.content {
            Content::Plain(text) => text.replace_range(range.clone(), with),
            Content::Hidden { text, .. } => {
                let text = text.expose_secret_mut();
                grow_hidden(text, text.len() - range.len() + with.len());
                text.replace_range(range.clone(), with);
            }
        }
        self.caret = range.start + with.len();
        self.anchor = self.caret;
    }

    /// Deletes the selection, or from the caret to where `to` goes from it.
    fn delete_or(&mut self, to: fn(&Self, usize) -> usize) {
        if self.selection().is_none() {
            let other = to(self, self.caret);
            self.anchor = other;
        }
        self.replace_selection("");
    }

    fn move_to(&mut self, to: usize, extend: bool) {
        self.caret = to;
        if !extend {
            self.anchor = to;
        }
    }

    /// Every grapheme boundary, the text's end included.
    fn boundaries(&self) -> Vec<usize> {
        let text = self.raw();
        text.grapheme_indices(true)
            .map(|(at, _)| at)
            .chain(std::iter::once(text.len()))
            .collect()
    }

    fn previous_boundary(&self, from: usize) -> usize {
        self.boundaries()
            .into_iter()
            .rev()
            .find(|&at| at < from)
            .unwrap_or(0)
    }

    fn next_boundary(&self, from: usize) -> usize {
        self.boundaries()
            .into_iter()
            .find(|&at| at > from)
            .unwrap_or(self.raw().len())
    }

    /// The words, as UAX #29 has them; a hidden field's whole text is one, so a word move can't
    /// show where its dashes fall.
    fn words(&self) -> Vec<Range<usize>> {
        let text = self.raw();
        if self.is_hidden() {
            return if text.is_empty() {
                Vec::new()
            } else {
                std::iter::once(0..text.len()).collect()
            };
        }
        text.unicode_word_indices()
            .map(|(at, word)| at..at + word.len())
            .collect()
    }

    fn word_left(&self, from: usize) -> usize {
        self.words()
            .into_iter()
            .rev()
            .find(|word| word.start < from)
            .map_or(0, |word| word.start)
    }

    fn word_right(&self, from: usize) -> usize {
        self.words()
            .into_iter()
            .find(|word| word.end > from)
            .map_or(self.raw().len(), |word| word.end)
    }

    /// The word, or run of whitespace or punctuation, a double-click at `at` selects.
    fn span_at(&self, at: usize) -> Range<usize> {
        let text = self.raw();
        if self.is_hidden() {
            return 0..text.len();
        }
        let mut spans = text
            .split_word_bound_indices()
            .map(|(start, span)| start..start + span.len());
        let last = spans.clone().next_back();
        spans
            .find(|span| span.contains(&at))
            .or(last)
            .unwrap_or(at..at)
    }

    fn line_start(&self, from: usize) -> usize {
        if !self.multi_line {
            return 0;
        }
        self.raw()[..from].rfind('\n').map_or(0, |at| at + 1)
    }

    fn line_end(&self, from: usize) -> usize {
        let text = self.raw();
        if !self.multi_line {
            return text.len();
        }
        text[from..].find('\n').map_or(text.len(), |at| from + at)
    }

    fn column(&self, at: usize) -> usize {
        self.raw()[self.line_start(at)..at].graphemes(true).count()
    }

    /// Up or down one line break to the goal column, or to the text's edge from its first or
    /// last line.
    fn move_line(&mut self, down: bool, extend: bool) {
        let goal = self.goal.unwrap_or_else(|| self.column(self.caret));
        let text = self.raw();
        let to = if down {
            let end = self.line_end(self.caret);
            if end == text.len() {
                end
            } else {
                self.at_column(end + 1, goal)
            }
        } else {
            let start = self.line_start(self.caret);
            if start == 0 {
                0
            } else {
                self.at_column(self.line_start(start - 1), goal)
            }
        };
        self.move_to(to, extend);
        self.goal = Some(goal);
    }

    /// The offset `column` graphemes into the line starting at `start`, or the line's end if it
    /// is shorter.
    fn at_column(&self, start: usize, column: usize) -> usize {
        let line = &self.raw()[start..self.line_end(start)];
        line.grapheme_indices(true)
            .nth(column)
            .map_or(start + line.len(), |(at, _)| start + at)
    }

    /// A model offset as an offset into the drawn text.
    fn drawn_offset(&self, at: usize) -> usize {
        if self.is_hidden() {
            self.raw()[..at].graphemes(true).count() * DOT.len_utf8()
        } else {
            at
        }
    }

    /// An offset into the drawn text as the nearest grapheme boundary of the model's; a tie goes
    /// to the earlier boundary.
    fn model_offset(&self, at: usize) -> usize {
        let boundaries = self.boundaries();
        if self.is_hidden() {
            let dot = DOT.len_utf8();
            let index = (at + dot / 2) / dot;
            return boundaries.get(index).copied().unwrap_or(self.raw().len());
        }
        boundaries
            .into_iter()
            .min_by_key(|&boundary| boundary.abs_diff(at))
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The field's text with `|` at the caret and `[`…`]` around a selection, read from its view
    /// model as a View would draw it.
    fn shown(field: &TextField) -> String {
        let view = field.view(String::new(), String::new(), true);
        let drawn = view.drawn().into_owned();
        match view.selection() {
            Some(range) => format!(
                "{}[{}]{}",
                &drawn[..range.start],
                &drawn[range.clone()],
                &drawn[range.end..]
            )
            .replacen(
                if view.caret == range.start { "[" } else { "]" },
                if view.caret == range.start {
                    "|["
                } else {
                    "]|"
                },
                1,
            ),
            None => format!("{}|{}", &drawn[..view.caret], &drawn[view.caret..]),
        }
    }

    fn edits(field: &mut TextField, edits: impl IntoIterator<Item = TextEdit>) {
        for edit in edits {
            field.edit(edit);
        }
    }

    const LEFT: TextEdit = TextEdit::Left { extend: false };
    const RIGHT: TextEdit = TextEdit::Right { extend: false };
    const SHIFT_LEFT: TextEdit = TextEdit::Left { extend: true };
    const SHIFT_RIGHT: TextEdit = TextEdit::Right { extend: true };
    const WORD_LEFT: TextEdit = TextEdit::WordLeft { extend: false };
    const WORD_RIGHT: TextEdit = TextEdit::WordRight { extend: false };
    const HOME: TextEdit = TextEdit::LineStart { extend: false };
    const UP: TextEdit = TextEdit::LineUp { extend: false };
    const DOWN: TextEdit = TextEdit::LineDown { extend: false };

    #[test]
    fn typed_text_is_one_insert_per_character_through_the_accept_rule() {
        assert_eq!(
            typed("aé").collect::<Vec<_>>(),
            [TextEdit::Insert('a'), TextEdit::Insert('é')]
        );
        assert_eq!(typed("").count(), 0);

        let mut field = TextField::single_line("").accepting(decimal_amount);
        edits(&mut field, typed("1.2.3x"));
        assert_eq!(
            field.text(),
            "1.23",
            "the second point and the letter are refused"
        );

        let mut field = TextField::single_line("old");
        edits(&mut field, retyped("new"));
        assert_eq!(shown(&field), "new|");
    }

    #[test]
    fn a_new_field_has_its_caret_at_the_end() {
        assert_eq!(shown(&TextField::single_line("abc")), "abc|");
        assert_eq!(shown(&TextField::single_line("")), "|");
    }

    #[test]
    fn the_caret_steps_over_an_accented_letter_as_one() {
        // `e` and a combining acute accent: two code points, one grapheme.
        let mut field = TextField::single_line("cafe\u{301}!");
        edits(&mut field, [LEFT, LEFT]);
        assert_eq!(shown(&field), "caf|e\u{301}!");

        field.edit(TextEdit::Delete);
        assert_eq!(shown(&field), "caf|!");
    }

    #[test]
    fn backspace_deletes_a_multi_code_point_emoji_whole() {
        // A family: four people joined by zero-width joiners, seven code points.
        let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}\u{200D}\u{1F466}";
        let mut field = TextField::single_line(format!("a{family}b"));
        field.edit(LEFT);
        field.edit(LEFT);
        assert_eq!(shown(&field), format!("a|{family}b"));
        field.edit(RIGHT);
        field.edit(TextEdit::Backspace);
        assert_eq!(shown(&field), "a|b");
    }

    #[test]
    fn the_caret_stops_at_either_end() {
        let mut field = TextField::single_line("ab");
        edits(&mut field, [RIGHT, RIGHT]);
        assert_eq!(shown(&field), "ab|");
        edits(&mut field, [LEFT, LEFT, LEFT]);
        assert_eq!(shown(&field), "|ab");
        field.edit(TextEdit::Backspace);
        assert_eq!(shown(&field), "|ab", "nothing before the caret to delete");
    }

    #[test]
    fn typing_inserts_at_the_caret() {
        let mut field = TextField::single_line("ac");
        field.edit(LEFT);
        field.edit(TextEdit::Insert('b'));
        assert_eq!(shown(&field), "ab|c");
    }

    #[test]
    fn a_contraction_and_a_decimal_are_one_word() {
        let mut field = TextField::single_line("don't pay 12.50 now");
        field.edit(TextEdit::TextStart { extend: false });

        field.edit(WORD_RIGHT);
        assert_eq!(shown(&field), "don't| pay 12.50 now");
        edits(&mut field, [WORD_RIGHT, WORD_RIGHT]);
        assert_eq!(shown(&field), "don't pay 12.50| now");
        field.edit(WORD_LEFT);
        assert_eq!(shown(&field), "don't pay |12.50 now");
    }

    #[test]
    fn a_word_move_skips_whitespace_and_punctuation_runs() {
        let mut field = TextField::single_line("one -- ... two");
        field.edit(WORD_LEFT);
        assert_eq!(shown(&field), "one -- ... |two");
        field.edit(WORD_LEFT);
        assert_eq!(shown(&field), "|one -- ... two");
        field.edit(WORD_RIGHT);
        field.edit(WORD_RIGHT);
        assert_eq!(shown(&field), "one -- ... two|");
        field.edit(WORD_RIGHT);
        assert_eq!(shown(&field), "one -- ... two|", "no word after: the end");
    }

    #[test]
    fn a_word_move_from_inside_a_word_goes_to_its_own_edge() {
        let mut field = TextField::single_line("hello world");
        field.edit(TextEdit::PlaceCaret {
            at: 2,
            extend: false,
        });
        field.edit(WORD_LEFT);
        assert_eq!(shown(&field), "|hello world");
        field.edit(TextEdit::PlaceCaret {
            at: 2,
            extend: false,
        });
        field.edit(WORD_RIGHT);
        assert_eq!(shown(&field), "hello| world");
    }

    #[test]
    fn word_deletes_take_the_word_and_the_run_before_it() {
        let mut field = TextField::single_line("pay 12.50, now");
        field.edit(TextEdit::DeleteWordBack);
        assert_eq!(shown(&field), "pay 12.50, |");
        field.edit(TextEdit::DeleteWordBack);
        assert_eq!(shown(&field), "pay |");

        field.edit(TextEdit::TextStart { extend: false });
        field.edit(TextEdit::DeleteWordForward);
        assert_eq!(shown(&field), "| ");
    }

    #[test]
    fn shift_extends_and_a_plain_move_collapses_to_the_selections_edge() {
        let mut field = TextField::single_line("abcd");
        edits(&mut field, [SHIFT_LEFT, SHIFT_LEFT]);
        assert_eq!(shown(&field), "ab|[cd]");
        field.edit(SHIFT_RIGHT);
        assert_eq!(shown(&field), "abc|[d]");

        edits(&mut field, [SHIFT_LEFT, SHIFT_LEFT]);
        field.edit(RIGHT);
        assert_eq!(shown(&field), "abcd|", "right collapses to the end");

        edits(&mut field, [SHIFT_LEFT, SHIFT_LEFT]);
        field.edit(LEFT);
        assert_eq!(shown(&field), "ab|cd", "left collapses to the start");
    }

    #[test]
    fn shift_word_and_home_extend_too_and_select_all_takes_everything() {
        let mut field = TextField::single_line("one two");
        field.edit(TextEdit::WordLeft { extend: true });
        assert_eq!(shown(&field), "one |[two]");
        field.edit(TextEdit::LineStart { extend: true });
        assert_eq!(shown(&field), "|[one two]");
        field.edit(TextEdit::LineEnd { extend: false });
        assert_eq!(shown(&field), "one two|");
        field.edit(TextEdit::SelectAll);
        assert_eq!(shown(&field), "[one two]|");
    }

    #[test]
    fn typing_deleting_and_pasting_replace_a_selection() {
        let mut field = TextField::single_line("abcd");
        edits(&mut field, [SHIFT_LEFT, SHIFT_LEFT]);
        field.edit(TextEdit::Insert('x'));
        assert_eq!(shown(&field), "abx|");

        field.edit(TextEdit::SelectAll);
        field.edit(TextEdit::Paste("new".to_string()));
        assert_eq!(shown(&field), "new|");

        edits(&mut field, [LEFT, SHIFT_LEFT]);
        field.edit(TextEdit::Delete);
        assert_eq!(
            shown(&field),
            "n|w",
            "a delete takes the selection, not the next"
        );

        field.edit(TextEdit::SelectAll);
        field.edit(TextEdit::DeleteWordBack);
        assert_eq!(shown(&field), "|");
    }

    #[test]
    fn cut_deletes_the_selection_and_nothing_without_one() {
        let mut field = TextField::single_line("abcd");
        field.edit(TextEdit::Cut);
        assert_eq!(shown(&field), "abcd|");
        edits(&mut field, [SHIFT_LEFT, SHIFT_LEFT]);
        field.edit(TextEdit::Cut);
        assert_eq!(shown(&field), "ab|");
    }

    #[test]
    fn a_single_line_paste_loses_line_breaks_and_tabs_and_is_trimmed() {
        let mut field = TextField::single_line("");
        field.edit(TextEdit::Paste("  CG-ab\tc\r\nde  \n".to_string()));
        assert_eq!(field.text(), "CG-abcde");
        assert_eq!(shown(&field), "CG-abcde|");
    }

    #[test]
    fn a_multi_line_paste_keeps_its_newlines() {
        let mut field = TextField::multi_line("");
        field.edit(TextEdit::Paste("/a\r\n/b\n/c".to_string()));
        assert_eq!(field.text(), "/a\n/b\n/c");
    }

    #[test]
    fn a_paste_loses_its_control_characters_but_a_multi_line_field_keeps_its_newlines() {
        let mut single = TextField::single_line("");
        single.edit(TextEdit::Paste("a\x1bb\x00c".to_string()));
        assert_eq!(single.text(), "abc");

        let mut multi = TextField::multi_line("");
        multi.edit(TextEdit::Paste("a\nb\x07".to_string()));
        assert_eq!(multi.text(), "a\nb");
    }

    #[test]
    fn a_single_line_field_refuses_a_typed_line_break_and_a_multi_line_one_takes_it() {
        let mut single = TextField::single_line("a");
        single.edit(TextEdit::Insert('\n'));
        assert_eq!(single.text(), "a");

        let mut multi = TextField::multi_line("a");
        multi.edit(TextEdit::Insert('\n'));
        assert_eq!(multi.text(), "a\n");
    }

    #[test]
    fn the_digit_rule_takes_an_ascii_digit_and_refuses_other_digits_and_letters() {
        assert!(digit("", "", '7'));
        assert!(!digit("", "", '\u{663}'));
        assert!(!digit("", "", 'a'));
    }

    #[test]
    fn a_transform_changes_typed_characters_and_pastes_and_leaves_the_caret_after_them() {
        let mut field = TextField::single_line("").transforming(str::to_uppercase);
        edits(
            &mut field,
            [TextEdit::Insert('a'), TextEdit::Insert('\u{df}')],
        );
        assert_eq!(field.text(), "ASS");
        field.edit(TextEdit::Paste("vas".into()));
        assert_eq!(field.text(), "ASSVAS");
        field.edit(TextEdit::Insert('b'));
        assert_eq!(field.text(), "ASSVASB");
    }

    #[test]
    fn a_transform_leaves_moves_deletes_and_set_text_alone() {
        let mut field = TextField::single_line("ab").transforming(str::to_uppercase);
        assert_eq!(field.text(), "ab");
        edits(
            &mut field,
            [TextEdit::Left { extend: false }, TextEdit::Backspace],
        );
        assert_eq!(field.text(), "b");
        field.set_text("xy");
        assert_eq!(field.text(), "xy");
    }

    fn uppercase_only(_before: &str, _after: &str, c: char) -> bool {
        c.is_ascii_uppercase()
    }

    #[test]
    fn retyped_replaces_the_text_and_clears_a_field_for_nothing() {
        let mut field = TextField::single_line("old");
        edits(&mut field, retyped("ab"));
        assert_eq!(field.text(), "ab");
        edits(&mut field, retyped(""));
        assert_eq!(field.text(), "");
    }

    #[test]
    fn the_accept_rule_sees_the_transformed_text() {
        let mut field = TextField::single_line("")
            .transforming(str::to_uppercase)
            .accepting(uppercase_only);
        field.edit(TextEdit::Paste("ab1".into()));
        assert_eq!(field.text(), "AB");
    }

    #[test]
    fn an_accept_rule_filters_typing_and_pastes() {
        let mut field = TextField::single_line("").accepting(digit);
        field.edit(TextEdit::Paste("12a".to_string()));
        assert_eq!(field.text(), "12");
        field.edit(TextEdit::Insert('x'));
        field.edit(TextEdit::Insert('3'));
        assert_eq!(field.text(), "123");
    }

    #[test]
    fn a_paste_with_nothing_accepted_leaves_the_selection() {
        let mut field = TextField::single_line("12").accepting(digit);
        field.edit(TextEdit::SelectAll);
        field.edit(TextEdit::Paste(" ab ".to_string()));
        assert_eq!(shown(&field), "[12]|");
    }

    #[test]
    fn a_decimal_field_drops_a_second_point_from_a_paste() {
        let mut field = TextField::single_line("").accepting(decimal_amount);
        field.edit(TextEdit::Paste("1.2.3".to_string()));
        assert_eq!(shown(&field), "1.23|");
    }

    #[test]
    fn a_second_point_typed_inside_a_decimal_changes_nothing() {
        let mut field = TextField::single_line("12.5").accepting(decimal_amount);
        edits(&mut field, [LEFT, LEFT, LEFT, TextEdit::Insert('.')]);
        assert_eq!(shown(&field), "1|2.5");
    }

    #[test]
    fn a_paste_over_the_selected_point_may_bring_a_new_one() {
        let mut field = TextField::single_line("12.5").accepting(decimal_amount);
        edits(&mut field, [SHIFT_LEFT, SHIFT_LEFT]);
        field.edit(TextEdit::Paste("3.4.5".to_string()));
        assert_eq!(shown(&field), "123.45|");
    }

    #[test]
    fn the_signed_rule_takes_a_minus_only_at_the_start() {
        let mut field = TextField::single_line("12").accepting(signed_decimal_amount);
        field.edit(TextEdit::Insert('-'));
        assert_eq!(shown(&field), "12|");
        field.edit(TextEdit::TextStart { extend: false });
        field.edit(TextEdit::Insert('-'));
        assert_eq!(shown(&field), "-|12");
        field.edit(TextEdit::TextStart { extend: false });
        field.edit(TextEdit::Insert('5'));
        assert_eq!(shown(&field), "|-12");
    }

    #[test]
    fn the_signed_rule_keeps_one_minus() {
        let mut field = TextField::single_line("").accepting(signed_decimal_amount);
        field.edit(TextEdit::Paste("--1-2".to_string()));
        assert_eq!(shown(&field), "-12|");
        field.set_text("");
        field.edit(TextEdit::Paste("-1.2.3".to_string()));
        assert_eq!(shown(&field), "-1.23|");
    }

    fn secret(text: &str) -> TextField {
        TextField::hidden(SecretString::from(text))
    }

    #[test]
    fn a_hidden_field_puts_only_its_length_in_the_view() {
        let field = secret("k\u{e9}y");
        let view = field.view(String::new(), String::new(), true);

        assert_eq!(view.text, "");
        assert_eq!(view.secret, Some(SecretView::Hidden { len: 3 }));
        assert_eq!(view.drawn(), "•••");
        assert_eq!(view.caret, 3 * DOT.len_utf8(), "the caret indexes the dots");
        assert_eq!(field.text(), "", "the plain text accessor never gives it");
        assert_eq!(
            field.secret().map(|text| text.expose_secret().as_str()),
            Some("k\u{e9}y")
        );
        assert!(!format!("{field:?}").contains("k\u{e9}y"));
    }

    #[test]
    fn a_hidden_field_refuses_cut_and_hides_the_selection_from_a_copy() {
        let mut field = secret("abcd");
        field.edit(TextEdit::SelectAll);
        assert_eq!(
            field
                .view(String::new(), String::new(), true)
                .selected_text(),
            None
        );
        field.edit(TextEdit::Cut);
        assert_eq!(shown(&field), "[••••]|");

        field.edit(TextEdit::Delete);
        assert_eq!(shown(&field), "|", "a delete is not refused");
    }

    #[test]
    fn a_hidden_fields_whole_text_is_one_word() {
        let mut field = secret("CG-abc_def");
        field.edit(WORD_LEFT);
        assert_eq!(shown(&field), "|••••••••••");
        field.edit(WORD_RIGHT);
        assert_eq!(shown(&field), "••••••••••|");
        field.edit(TextEdit::SelectWord { at: 6 });
        assert_eq!(shown(&field), "[••••••••••]|");
        field.edit(TextEdit::DeleteWordBack);
        assert!(field.is_empty());
    }

    #[test]
    fn reveal_shows_the_text_and_its_words_and_cut_works_again() {
        let mut field = secret("CG-abc");
        field.edit(TextEdit::Reveal);
        let view = field.view(String::new(), String::new(), true);
        assert_eq!(view.secret, Some(SecretView::Shown));
        assert_eq!(view.text, "CG-abc");
        assert!(!field.is_hidden());

        field.edit(WORD_LEFT);
        assert_eq!(shown(&field), "CG-|abc", "shown, words are words again");
        field.edit(TextEdit::LineEnd { extend: true });
        assert_eq!(
            field
                .view(String::new(), String::new(), true)
                .selected_text(),
            Some("abc")
        );
        field.edit(TextEdit::Cut);
        assert_eq!(shown(&field), "CG-|");

        field.edit(TextEdit::Reveal);
        assert!(field.is_hidden());
        field.edit(TextEdit::Reveal);
        field.hide();
        assert!(field.is_hidden());
    }

    #[test]
    fn a_hidden_field_takes_a_paste_without_showing_it() {
        let mut field = secret("");
        field.edit(TextEdit::Paste(" CG-key\n".to_string()));
        assert_eq!(shown(&field), "••••••|");
        assert_eq!(
            field.secret().map(|text| text.expose_secret().as_str()),
            Some("CG-key")
        );
        assert!(!format!("{:?}", TextEdit::Paste("CG-key".to_string())).contains("CG-key"));
    }

    #[test]
    fn a_hidden_field_grows_past_its_reserved_capacity_and_keeps_the_whole_key() {
        let mut field = secret("");
        let key: String = ('a'..='z').cycle().take(HIDDEN_CAPACITY * 2 + 3).collect();
        edits(&mut field, key.chars().map(TextEdit::Insert));
        field.edit(TextEdit::Paste("-tail".to_string()));

        assert_eq!(
            field.secret().map(|text| text.expose_secret().as_str()),
            Some(format!("{key}-tail").as_str())
        );
        field.set_text(key.repeat(3));
        assert_eq!(
            field.secret().map(|text| text.expose_secret().as_str()),
            Some(key.repeat(3).as_str())
        );
    }

    #[test]
    fn a_hidden_field_cleans_a_long_paste_of_control_characters_and_a_trailing_newline() {
        let key: String = ('a'..='z').cycle().take(HIDDEN_CAPACITY + 40).collect();
        let (head, tail) = key.split_at(HIDDEN_CAPACITY / 2);
        let mut field = secret("");
        field.edit(TextEdit::Paste(format!(" {head}\u{1b}\t\0{tail}\r\n")));

        assert_eq!(
            field.secret().map(|text| text.expose_secret().as_str()),
            Some(key.as_str())
        );
    }

    #[test]
    fn reveal_is_ignored_by_a_field_that_isnt_hidden() {
        let mut field = TextField::single_line("abc");
        field.edit(TextEdit::Reveal);
        assert_eq!(field.view(String::new(), String::new(), true).secret, None);
    }

    #[test]
    fn place_caret_snaps_to_the_nearest_grapheme_boundary() {
        // `é` as `e` and a combining accent spans bytes 1..4.
        let mut field = TextField::single_line("ae\u{301}b");
        field.edit(TextEdit::PlaceCaret {
            at: 2,
            extend: false,
        });
        assert_eq!(
            shown(&field),
            "a|e\u{301}b",
            "inside the grapheme, nearer its start"
        );
        field.edit(TextEdit::PlaceCaret {
            at: 3,
            extend: false,
        });
        assert_eq!(shown(&field), "ae\u{301}|b", "nearer its end");
        field.edit(TextEdit::PlaceCaret {
            at: 99,
            extend: true,
        });
        assert_eq!(shown(&field), "ae\u{301}[b]|", "past the end, the end");
    }

    #[test]
    fn place_caret_extends_from_the_anchor() {
        let mut field = TextField::single_line("abcd");
        field.edit(TextEdit::PlaceCaret {
            at: 1,
            extend: false,
        });
        field.edit(TextEdit::PlaceCaret {
            at: 3,
            extend: true,
        });
        assert_eq!(shown(&field), "a[bc]|d");
        field.edit(TextEdit::PlaceCaret {
            at: 0,
            extend: true,
        });
        assert_eq!(shown(&field), "|[a]bcd");
    }

    #[test]
    fn place_caret_in_a_hidden_field_maps_through_the_dots() {
        let mut field = secret("ab\u{e9}d");
        let dot = DOT.len_utf8();
        field.edit(TextEdit::PlaceCaret {
            at: 2 * dot + 1,
            extend: false,
        });
        assert_eq!(shown(&field), "••|••");
        field.edit(TextEdit::PlaceCaret {
            at: 3 * dot - 1,
            extend: true,
        });
        assert_eq!(shown(&field), "••[•]|•");
        field.edit(TextEdit::Insert('x'));
        assert_eq!(
            field.secret().map(|text| text.expose_secret().as_str()),
            Some("abxd"),
            "the dot's offset reached the accented letter's bytes"
        );
    }

    #[test]
    fn select_word_takes_the_word_or_run_under_the_offset() {
        let mut field = TextField::single_line("pay 12.50 now");
        field.edit(TextEdit::SelectWord { at: 6 });
        assert_eq!(shown(&field), "pay [12.50]| now");
        field.edit(TextEdit::SelectWord { at: 3 });
        assert_eq!(shown(&field), "pay[ ]|12.50 now");
        field.edit(TextEdit::SelectWord { at: 13 });
        assert_eq!(
            shown(&field),
            "pay 12.50 [now]|",
            "past the end, the last word"
        );
    }

    #[test]
    fn line_start_and_end_stay_on_the_line_in_a_multi_line_field() {
        let mut field = TextField::multi_line("/a/one\n/b/two");
        field.edit(HOME);
        assert_eq!(shown(&field), "/a/one\n|/b/two");
        field.edit(TextEdit::TextStart { extend: false });
        field.edit(TextEdit::LineEnd { extend: false });
        assert_eq!(shown(&field), "/a/one|\n/b/two");
        field.edit(TextEdit::TextEnd { extend: false });
        assert_eq!(shown(&field), "/a/one\n/b/two|");
    }

    #[test]
    fn line_up_and_down_keep_the_goal_column_across_a_short_line() {
        let mut field = TextField::multi_line("abcdef\nab\nabcdef");
        field.edit(TextEdit::TextStart { extend: false });
        field.edit(TextEdit::PlaceCaret {
            at: 4,
            extend: false,
        });

        field.edit(DOWN);
        assert_eq!(
            shown(&field),
            "abcdef\nab|\nabcdef",
            "a short line takes its end"
        );
        field.edit(DOWN);
        assert_eq!(
            shown(&field),
            "abcdef\nab\nabcd|ef",
            "the goal column comes back"
        );
        field.edit(UP);
        field.edit(UP);
        assert_eq!(shown(&field), "abcd|ef\nab\nabcdef");
    }

    #[test]
    fn a_sideways_move_or_typing_resets_the_goal_column() {
        let mut field = TextField::multi_line("abcdef\nab\nabcdef");
        field.edit(TextEdit::PlaceCaret {
            at: 4,
            extend: false,
        });
        field.edit(DOWN);
        field.edit(LEFT);
        field.edit(DOWN);
        assert_eq!(shown(&field), "abcdef\nab\na|bcdef");

        field.edit(UP);
        field.edit(TextEdit::Insert('x'));
        field.edit(UP);
        assert_eq!(shown(&field), "ab|cdef\naxb\nabcdef");
    }

    #[test]
    fn up_on_the_first_line_and_down_on_the_last_go_to_the_edges() {
        let mut field = TextField::multi_line("abc\ndef");
        field.edit(TextEdit::PlaceCaret {
            at: 2,
            extend: false,
        });
        field.edit(UP);
        assert_eq!(shown(&field), "|abc\ndef");
        field.edit(TextEdit::PlaceCaret {
            at: 5,
            extend: false,
        });
        field.edit(DOWN);
        assert_eq!(shown(&field), "abc\ndef|");
        field.edit(TextEdit::LineUp { extend: true });
        assert_eq!(
            shown(&field),
            "a|[bc\ndef]",
            "the column the caret had before the edge comes back"
        );
    }

    #[test]
    fn line_moves_count_the_goal_column_in_graphemes() {
        let mut field = TextField::multi_line("e\u{301}e\u{301}x\nabcd");
        field.edit(TextEdit::PlaceCaret {
            at: 6,
            extend: false,
        });
        field.edit(DOWN);
        assert_eq!(shown(&field), "e\u{301}e\u{301}x\nab|cd");
        field.edit(UP);
        assert_eq!(shown(&field), "e\u{301}e\u{301}|x\nabcd");
    }

    #[test]
    fn line_moves_in_a_single_line_field_go_to_its_ends() {
        let mut field = TextField::single_line("abc");
        field.edit(LEFT);
        field.edit(UP);
        assert_eq!(shown(&field), "|abc");
        field.edit(DOWN);
        assert_eq!(shown(&field), "abc|");
    }

    #[test]
    fn set_text_replaces_the_text_with_the_caret_at_its_end() {
        let mut field = TextField::single_line("old");
        field.edit(TextEdit::SelectAll);
        field.set_text("");
        assert_eq!(shown(&field), "|");
        assert!(field.is_empty());
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic]
    fn a_hidden_field_refuses_an_accept_rule_in_a_debug_build() {
        let _ = secret("k").accepting(decimal_amount);
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "a hidden field takes no transform")]
    fn a_hidden_field_refuses_a_transform_in_a_debug_build() {
        let _ = secret("k").transforming(str::to_uppercase);
    }
}
