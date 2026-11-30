//! The select model every select edits through (ADR-0064): its options, the value chosen and its
//! open list, answering the whole select event set once, as [`crate::text_field::TextField`]
//! answers a text field's (ADR-0063). A Presenter holds one [`Select`] per select, routes its
//! clicks, the focused select's Dialog inputs and focus leaving it to it, and on
//! [`SelectOutcome::Changed`] reads [`Select::chosen`] and runs its own side effects.
//!
//! Focus stays the Presenter's: a [`Select`] knows nothing of it, so a Presenter calls
//! [`Select::leave`] on the select losing focus before it focuses another field.
//!
//! [`AnySelect`] is every part of a [`Select`] that doesn't depend on its value type, so a
//! Presenter whose selects hold different types reaches the focused one through one
//! `&mut dyn AnySelect` rather than a match per input; only the chosen value, the options and the
//! view stay typed.
//!
//! A Presenter that reads its values live, or whose select is a per-row cell, holds no [`Select`]
//! while its list is closed: it builds one on open and keeps it in an [`OpenOnly`] only while the
//! list stays open (ADR-0064's #1564 amendment), its held type naming the select through
//! [`HoldsSelect`].

use crate::dialog::DialogInput;
use crate::view::{Choice, SelectList, SelectMove, SelectView};

/// A click on a select, as every module wraps it once (`Select(Field, SelectEvent)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectEvent {
    /// A click on the select's field: opens a closed list, closes an open one.
    Toggle,
    /// A click outside the open list, as `esc`: closes it without choosing.
    Dismiss,
    /// A click on the open list's row, by index.
    Choose(usize),
}

/// What a select's input did to its chosen value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectOutcome {
    /// The chosen value is now different: the Presenter reads [`Select::chosen`] and runs its
    /// side effects.
    Changed,
    /// It opened, moved, closed, or re-chose the value already chosen.
    Unchanged,
    /// Not a select input (typing, or a row that isn't there); the Presenter decides what it means.
    Ignored,
}

/// A select, whatever its value type: its list and every input it takes, so a Presenter hands
/// the focused one to its host (`DialogPresenter::focused_select`) and dispatches to it without
/// knowing its type. Each method is the [`Select`] method of the same name.
pub trait AnySelect {
    fn is_open(&self) -> bool;

    /// Closes the list without choosing.
    fn close(&mut self);

    /// Its list as the View draws it: open, and its highlight.
    fn list(&self) -> SelectList;

    /// A click on the select.
    fn event(&mut self, event: SelectEvent) -> SelectOutcome;

    /// A Dialog input on the focused select.
    fn input(&mut self, input: DialogInput) -> SelectOutcome;

    /// Focus leaves the select, committing an open list's highlight.
    fn leave(&mut self) -> SelectOutcome;
}

/// One select: its options, the value chosen, and whether its list is open and on which option.
/// Only one select is open at a time because focus routes input to one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Select<T> {
    options: Vec<Choice<T>>,
    chosen: Option<T>,
    list: SelectList,
}

impl<T: Clone + PartialEq> Select<T> {
    /// A closed select over `options` with `chosen` chosen. `chosen` is kept even when it isn't
    /// one of `options`, so a form opening on a stored value that no longer fits (a Unit's source
    /// that can't price its Type) shows it until the options change.
    pub fn new(options: Vec<Choice<T>>, chosen: Option<T>) -> Self {
        Self {
            options,
            chosen,
            list: SelectList::default(),
        }
    }

    pub fn chosen(&self) -> Option<&T> {
        self.chosen.as_ref()
    }

    pub fn options(&self) -> &[Choice<T>] {
        &self.options
    }

    /// Its list as the View draws it beside [`Self::view`]: open, and its highlight.
    pub fn list(&self) -> SelectList {
        self.list
    }

    /// Replaces the options, closing the list, as its highlight indexed the old ones. Returns
    /// whether the chosen value survived; when it didn't, nothing is chosen and the Presenter
    /// picks a default if it wants one. Nothing chosen survives.
    pub fn set_options(&mut self, options: Vec<Choice<T>>) -> bool {
        self.options = options;
        self.list.close();
        let survived = self
            .chosen
            .as_ref()
            .is_none_or(|chosen| self.offers(chosen));
        if !survived {
            self.chosen = None;
        }
        survived
    }

    /// Sets the chosen value without a pick, closing the list: a form filled from a stored value
    /// or reset to a default. Like [`Self::new`], it keeps a value the options don't offer.
    pub fn set_chosen(&mut self, chosen: Option<T>) {
        self.chosen = chosen;
        self.list.close();
    }

    pub fn view(&self, label: String, focused: bool) -> SelectView<T> {
        SelectView {
            label,
            options: self.options.clone(),
            chosen: self.chosen.clone(),
            focused,
        }
    }

    /// A click on the select.
    pub fn event(&mut self, event: SelectEvent) -> SelectOutcome {
        match event {
            SelectEvent::Toggle => {
                self.list.toggle(&self.options, self.chosen.as_ref());
                SelectOutcome::Unchanged
            }
            SelectEvent::Dismiss => {
                self.list.close();
                SelectOutcome::Unchanged
            }
            SelectEvent::Choose(row) => match self.options.get(row) {
                Some(choice) => {
                    let value = choice.value.clone();
                    self.list.close();
                    self.set(value)
                }
                None => SelectOutcome::Ignored,
            },
        }
    }

    /// A Dialog input on the focused select. `Select` (or `Space`) opens a closed list and
    /// commits an open one's highlight; `SelectNext` and `SelectPrevious` step a closed select's
    /// value or move an open list's highlight, wrapping at either end.
    pub fn input(&mut self, input: DialogInput) -> SelectOutcome {
        match self.list.input(input, &self.options, self.chosen.as_ref()) {
            SelectMove::Chose(value) => self.set(value),
            SelectMove::Moved => SelectOutcome::Unchanged,
            SelectMove::Ignored => SelectOutcome::Ignored,
        }
    }

    /// Focus leaves the select: an open list's highlight is chosen, as a click on it would be.
    pub fn leave(&mut self) -> SelectOutcome {
        match self.list.commit(&self.options) {
            Some(value) => self.set(value),
            None => SelectOutcome::Unchanged,
        }
    }

    /// Chooses an offered `value` directly, closing the list: a pick, or a fill that should drop a
    /// value no longer offered. A value that isn't an option is ignored; `set_chosen` keeps one.
    pub fn choose_value(&mut self, value: &T) -> SelectOutcome {
        if !self.offers(value) {
            return SelectOutcome::Ignored;
        }
        self.list.close();
        self.set(value.clone())
    }

    /// The row of `value` among the options, `None` when it isn't offered: what a click on its
    /// row sends as `SelectEvent::Choose`.
    pub fn row_of(&self, value: &T) -> Option<usize> {
        self.options
            .iter()
            .position(|choice| &choice.value == value)
    }

    fn offers(&self, value: &T) -> bool {
        self.row_of(value).is_some()
    }

    fn set(&mut self, value: T) -> SelectOutcome {
        if self.chosen.as_ref() == Some(&value) {
            return SelectOutcome::Unchanged;
        }
        self.chosen = Some(value);
        SelectOutcome::Changed
    }
}

impl<T: Clone + PartialEq> AnySelect for Select<T> {
    fn is_open(&self) -> bool {
        self.list.is_open()
    }

    fn close(&mut self) {
        self.list.close();
    }

    fn list(&self) -> SelectList {
        Select::list(self)
    }

    fn event(&mut self, event: SelectEvent) -> SelectOutcome {
        Select::event(self, event)
    }

    fn input(&mut self, input: DialogInput) -> SelectOutcome {
        Select::input(self, input)
    }

    fn leave(&mut self) -> SelectOutcome {
        Select::leave(self)
    }
}

/// What an [`OpenOnly`] holds: a select, with whatever the Presenter keeps beside it (which field
/// or row it is, its value type).
pub trait HoldsSelect {
    fn select(&mut self) -> &mut dyn AnySelect;
}

/// A select held only while its list is open: empty when closed, so a Presenter that reads its
/// values live never draws a closed select from a stale copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenOnly<S>(Option<S>);

impl<S> Default for OpenOnly<S> {
    fn default() -> Self {
        Self(None)
    }
}

impl<S: HoldsSelect> OpenOnly<S> {
    /// Holds `select`, replacing any other.
    pub fn open(&mut self, select: S) {
        self.0 = Some(select);
    }

    /// Drops the held select without choosing.
    pub fn close(&mut self) {
        self.0 = None;
    }

    pub fn get(&self) -> Option<&S> {
        self.0.as_ref()
    }

    pub fn is_open(&self) -> bool {
        self.0.is_some()
    }

    /// Hands the held select `input`, calling `on_changed` on [`SelectOutcome::Changed`] so the
    /// Presenter saves what it chose, and drops it once its list is no longer open. With nothing
    /// held, the input is [`SelectOutcome::Ignored`].
    pub fn send(
        &mut self,
        input: impl FnOnce(&mut dyn AnySelect) -> SelectOutcome,
        on_changed: impl FnOnce(&S),
    ) -> SelectOutcome {
        let Some(held) = &mut self.0 else {
            return SelectOutcome::Ignored;
        };
        let outcome = input(held.select());
        if outcome == SelectOutcome::Changed {
            on_changed(held);
        }
        if !held.select().is_open() {
            self.0 = None;
        }
        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text_field::TextEdit;

    fn options(values: &[usize]) -> Vec<Choice<usize>> {
        values
            .iter()
            .map(|value| Choice {
                value: *value,
                label: format!("option {value}"),
            })
            .collect()
    }

    fn select(chosen: Option<usize>) -> Select<usize> {
        Select::new(options(&[0, 1, 2]), chosen)
    }

    impl HoldsSelect for Select<usize> {
        fn select(&mut self) -> &mut dyn AnySelect {
            self
        }
    }

    /// An [`OpenOnly`] holding a select on option 1 with its list open.
    fn open_on_one() -> OpenOnly<Select<usize>> {
        let mut open = select(Some(1));
        open.event(SelectEvent::Toggle);
        let mut held = OpenOnly::default();
        held.open(open);
        held
    }

    #[test]
    fn send_calls_on_changed_once_with_the_choice_and_drops_the_closed_select() {
        let mut held = open_on_one();
        let mut seen = Vec::new();

        let outcome = held.send(
            |select| select.event(SelectEvent::Choose(2)),
            |select| seen.push(select.chosen().copied()),
        );

        assert_eq!(outcome, SelectOutcome::Changed);
        assert_eq!(seen, vec![Some(2)]);
        assert!(!held.is_open(), "choosing closes the list");
        assert!(held.get().is_none());
    }

    #[test]
    fn send_keeps_a_select_whose_list_stays_open_without_calling_on_changed() {
        let mut held = open_on_one();
        let mut calls = 0;

        let outcome = held.send(
            |select| select.input(DialogInput::SelectNext),
            |_| calls += 1,
        );

        assert_eq!(outcome, SelectOutcome::Unchanged);
        assert_eq!(calls, 0);
        assert_eq!(
            held.get().map(|select| select.list().highlight()),
            Some(Some(2))
        );
    }

    #[test]
    fn send_drops_a_select_closed_unchanged_without_calling_on_changed() {
        let mut held = open_on_one();
        let mut calls = 0;

        let outcome = held.send(|select| select.event(SelectEvent::Dismiss), |_| calls += 1);

        assert_eq!(outcome, SelectOutcome::Unchanged);
        assert_eq!(calls, 0);
        assert!(!held.is_open());
    }

    #[test]
    fn send_answers_ignored_for_an_input_the_select_declines_and_keeps_it() {
        let mut held = open_on_one();
        let mut calls = 0;

        let outcome = held.send(
            |select| select.event(SelectEvent::Choose(9)),
            |_| calls += 1,
        );

        assert_eq!(outcome, SelectOutcome::Ignored);
        assert_eq!(calls, 0);
        assert!(held.is_open());
    }

    #[test]
    fn send_with_nothing_held_is_ignored_and_never_calls_either() {
        let mut held = OpenOnly::<Select<usize>>::default();
        let calls = std::cell::Cell::new(0);

        let outcome = held.send(
            |_| {
                calls.set(calls.get() + 1);
                SelectOutcome::Changed
            },
            |_| calls.set(calls.get() + 1),
        );

        assert_eq!(outcome, SelectOutcome::Ignored);
        assert_eq!(calls.get(), 0);
    }

    #[test]
    fn close_drops_the_held_select() {
        let mut held = open_on_one();

        held.close();

        assert!(!held.is_open());
    }

    #[test]
    fn row_of_finds_an_offered_value_and_not_one_that_is_missing() {
        let select = select(Some(0));

        assert_eq!(select.row_of(&2), Some(2));
        assert_eq!(select.row_of(&9), None);
    }

    #[test]
    fn toggle_opens_on_the_chosen_option_and_closes_without_choosing() {
        let mut select = select(Some(1));

        assert_eq!(select.event(SelectEvent::Toggle), SelectOutcome::Unchanged);
        assert_eq!(select.list().highlight(), Some(1));
        assert_eq!(select.event(SelectEvent::Toggle), SelectOutcome::Unchanged);
        assert!(!select.is_open());
        assert_eq!(select.chosen(), Some(&1));
    }

    #[test]
    fn an_open_list_wraps_at_either_end_and_select_commits_its_highlight() {
        let mut select = select(Some(2));
        assert_eq!(
            select.input(DialogInput::Select),
            SelectOutcome::Unchanged,
            "select opens a closed list"
        );

        select.input(DialogInput::SelectNext);
        assert_eq!(
            select.list().highlight(),
            Some(0),
            "past the last wraps to the first"
        );
        select.input(DialogInput::SelectPrevious);
        select.input(DialogInput::SelectPrevious);
        assert_eq!(select.list().highlight(), Some(1));

        assert_eq!(
            select.input(DialogInput::Text(TextEdit::Insert(' '))),
            SelectOutcome::Changed,
            "space commits as select does"
        );
        assert_eq!(select.chosen(), Some(&1));
        assert!(!select.is_open());
    }

    #[test]
    fn a_closed_select_steps_its_value_wrapping_and_from_nothing_onto_either_end() {
        let mut select = select(Some(2));

        assert_eq!(
            select.input(DialogInput::SelectNext),
            SelectOutcome::Changed
        );
        assert_eq!(select.chosen(), Some(&0));
        assert_eq!(
            select.input(DialogInput::SelectPrevious),
            SelectOutcome::Changed
        );
        assert_eq!(select.chosen(), Some(&2));
        assert!(!select.is_open());

        let mut empty = Select::new(options(&[0, 1, 2]), None);
        empty.input(DialogInput::SelectPrevious);
        assert_eq!(empty.chosen(), Some(&2));

        let mut unoffered = Select::new(options(&[0, 1, 2]), Some(7));
        unoffered.input(DialogInput::SelectPrevious);
        assert_eq!(
            unoffered.chosen(),
            Some(&2),
            "a value not offered counts as nothing chosen"
        );
    }

    #[test]
    fn typing_is_ignored_and_an_empty_select_never_opens() {
        let mut select = select(Some(0));
        assert_eq!(
            select.input(DialogInput::Text(TextEdit::Insert('x'))),
            SelectOutcome::Ignored
        );

        let mut empty: Select<usize> = Select::new(Vec::new(), None);
        assert_eq!(empty.input(DialogInput::Select), SelectOutcome::Ignored);
        empty.event(SelectEvent::Toggle);
        assert!(!empty.is_open());
    }

    #[test]
    fn leaving_commits_an_open_highlight_and_a_closed_select_keeps_its_value() {
        let mut select = select(Some(0));
        assert_eq!(select.leave(), SelectOutcome::Unchanged);

        select.event(SelectEvent::Toggle);
        select.input(DialogInput::SelectNext);
        assert_eq!(select.leave(), SelectOutcome::Changed);
        assert_eq!(select.chosen(), Some(&1));
        assert!(!select.is_open());

        select.event(SelectEvent::Toggle);
        assert_eq!(
            select.leave(),
            SelectOutcome::Unchanged,
            "an untouched highlight re-chooses the value"
        );
    }

    #[test]
    fn any_select_reaches_a_selects_list_and_inputs_without_its_type() {
        let mut typed = select(Some(0));
        let erased: &mut dyn AnySelect = &mut typed;

        assert_eq!(erased.event(SelectEvent::Toggle), SelectOutcome::Unchanged);
        assert!(erased.is_open());
        assert_eq!(erased.list().highlight(), Some(0));
        assert_eq!(
            erased.input(DialogInput::SelectNext),
            SelectOutcome::Unchanged
        );
        assert_eq!(erased.list().highlight(), Some(1));
        assert_eq!(erased.leave(), SelectOutcome::Changed, "leaving commits");
        assert!(!erased.list().is_open());
        assert_eq!(
            erased.input(DialogInput::Text(TextEdit::Insert('x'))),
            SelectOutcome::Ignored
        );
        assert_eq!(erased.event(SelectEvent::Choose(2)), SelectOutcome::Changed);
        erased.event(SelectEvent::Toggle);
        erased.close();
        assert!(!erased.is_open());

        assert_eq!(typed.chosen(), Some(&2));
    }

    #[test]
    fn dismiss_closes_without_choosing() {
        let mut select = select(Some(0));
        select.event(SelectEvent::Toggle);
        select.input(DialogInput::SelectNext);

        assert_eq!(select.event(SelectEvent::Dismiss), SelectOutcome::Unchanged);
        assert!(!select.is_open());
        assert_eq!(select.chosen(), Some(&0));
    }

    #[test]
    fn choose_picks_a_row_and_closes_and_a_row_out_of_range_is_ignored() {
        let mut select = select(Some(0));
        select.event(SelectEvent::Toggle);

        assert_eq!(select.event(SelectEvent::Choose(3)), SelectOutcome::Ignored);
        assert!(select.is_open(), "an ignored row leaves the list as it was");
        assert_eq!(select.event(SelectEvent::Choose(2)), SelectOutcome::Changed);
        assert_eq!(select.chosen(), Some(&2));
        assert!(!select.is_open());
    }

    #[test]
    fn re_choosing_the_chosen_value_is_unchanged() {
        let mut select = select(Some(1));

        assert_eq!(
            select.event(SelectEvent::Choose(1)),
            SelectOutcome::Unchanged
        );
        assert_eq!(select.choose_value(&1), SelectOutcome::Unchanged);
    }

    #[test]
    fn choose_value_ignores_a_value_that_isnt_an_option() {
        let mut select = select(Some(1));

        assert_eq!(select.choose_value(&7), SelectOutcome::Ignored);
        assert_eq!(select.chosen(), Some(&1));
        assert_eq!(select.choose_value(&2), SelectOutcome::Changed);
        assert_eq!(select.chosen(), Some(&2));
    }

    #[test]
    fn set_options_keeps_a_choice_still_offered_and_drops_one_that_isnt() {
        let mut select = select(Some(1));
        select.event(SelectEvent::Toggle);

        assert!(select.set_options(options(&[1, 5])));
        assert_eq!(select.chosen(), Some(&1));
        assert!(!select.is_open(), "new options close the list");

        assert!(!select.set_options(options(&[5])));
        assert_eq!(select.chosen(), None);
        assert!(select.set_options(options(&[6])), "nothing chosen survives");
    }

    #[test]
    fn a_value_off_its_options_is_kept_until_the_options_change() {
        let mut select = Select::new(options(&[0, 1]), Some(9));
        assert_eq!(select.view("Label".into(), true).chosen, Some(9));

        assert!(!select.set_options(options(&[0, 1])));
        assert_eq!(select.chosen(), None);
    }

    #[test]
    fn set_chosen_keeps_the_options_closes_the_list_and_keeps_a_value_off_them() {
        let mut select = select(Some(0));
        select.event(SelectEvent::Toggle);

        select.set_chosen(Some(9));

        assert!(!select.is_open());
        assert_eq!(select.chosen(), Some(&9));
        assert_eq!(select.options(), options(&[0, 1, 2]).as_slice());
    }

    #[test]
    fn its_view_draws_its_label_options_choice_and_focus() {
        let view = select(Some(2)).view("Type".into(), true);

        assert_eq!(
            view,
            SelectView {
                label: "Type".into(),
                options: options(&[0, 1, 2]),
                chosen: Some(2),
                focused: true,
            }
        );
    }
}
