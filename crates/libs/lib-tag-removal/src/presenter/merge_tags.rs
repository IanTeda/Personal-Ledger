//! The Merge tags Dialog (`docs/ux/desktop-mockups/19-tags/README.md`'s 7e, #354): two selects,
//! the Tag to fold in and the Tag to keep, over the irreversible callout with live counts.
//!
//! - Both selects list every Tag in usage order, most-used first, labelled `Shared (9 txns)`. The
//!   target's list leaves out the chosen source, so the two can never be equal; choosing as source
//!   the Tag already picked as target clears the target.
//! - The target keeps its name, colour and Active flag, so the callout names its colour, or says
//!   it has none (#352).
//!
//! The usage is read when the Dialog opens, as it is modal. Its confirm runs [`MergeTags`] through
//! the removal port, which retags the Splits and deletes the source in the one commit of the
//! input; a refusal stays in the Dialog. It raises its own Toast on landing, so the page only
//! learns what it did. Its hints are built from the [`DialogKeys`] it is handed at open.

use lib_core::TagId;
use lib_locale::Segment;
use lib_tags::{Tag, TagChange, TagsOutcome};
use lib_toast::{Notice, ToastKind};
use lib_viper::dialog::{DialogInput, DialogKeys, DialogRouter};
use lib_viper::keymap::{BACK, NEXT_FIELD, SELECT};
use lib_viper::presenter::{DialogPresenter, Presenter};
use lib_viper::select::{AnySelect, Select, SelectEvent, SelectOutcome};
use lib_viper::text_field::TextEdit;
use lib_viper::view::{Choice, DialogFrame, Hint, SelectList, SelectView, count};

use super::refusal_text;
use crate::interactor::MergeTags;
use crate::msg;
use crate::protocols::{SharedTagRemoval, TagRemovalReads};

/// The Dialog's selects, in `Tab` order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MergeField {
    #[default]
    Source,
    Target,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MergeTagsEvent {
    /// A Dialog command or typed key for the focused select. `submit` merges a pair, as does
    /// `select` while the list is closed; `select` or `space` opens a closed list and picks from
    /// an open one, the arrows step a closed select's value or move an open list's highlight, and
    /// the field keys move to the other select, first committing an open list's highlight. Typing
    /// goes nowhere.
    Input(DialogInput),
    /// A click on a select: on its field, which focuses it and opens or closes its list, on a row
    /// of its open list, or outside that list.
    Select(MergeField, SelectEvent),
    /// Merges the pair; a Dialog without one does nothing, and a refusal stays in the Dialog.
    Confirm,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeTagsViewModel {
    pub frame: DialogFrame,
    pub source: SelectView<TagId>,
    pub target: SelectView<TagId>,
    /// The chosen Tags' names, without the counts the select labels carry.
    pub source_name: Option<String>,
    pub target_name: Option<String>,
    /// The irreversible callout: what the merge does once both Tags are chosen, else a prompt to
    /// choose them.
    pub callout: Vec<Segment>,
    /// Whether the callout is the prompt, rather than the live figures.
    pub choosing: bool,
    /// Why the last confirm was refused.
    pub refusal: Option<String>,
    pub focused: MergeField,
    /// The source's list: open, and its highlight.
    pub source_list: SelectList,
    /// The target's list: open, and its highlight.
    pub target_list: SelectList,
    /// The status line's legend while the Dialog is open.
    pub hints: Vec<Hint>,
}

/// A Tag a select offers, with its Transactions read when the Dialog opened.
#[derive(Debug, Clone)]
struct Offered {
    tag: Tag,
    transactions: usize,
}

pub struct MergeTagsPresenter {
    removal: SharedTagRemoval,
    keys: DialogKeys,
    /// Every Tag in usage order.
    options: Vec<Offered>,
    source: Select<TagId>,
    target: Select<TagId>,
    focused: MergeField,
    refusal: Option<String>,
}

impl MergeTagsPresenter {
    /// The Dialog opened on `source` and `target` (the target ignored if equal to it), focusing
    /// the first select still empty, its options read from `reads` when it opens. `keys` are the
    /// Dialog keymap's chords, which its hints show.
    pub fn new(
        removal: SharedTagRemoval,
        reads: &dyn TagRemovalReads,
        source: Option<TagId>,
        target: Option<TagId>,
        keys: DialogKeys,
    ) -> Self {
        let options: Vec<Offered> = reads
            .tags_by_usage()
            .into_iter()
            .map(|count| Offered {
                tag: count.tag,
                transactions: count.transactions,
            })
            .collect();
        let known = |id: &TagId| options.iter().any(|option| option.tag.id == *id);
        let source = source.filter(known);
        let target = target
            .filter(known)
            .filter(|target| Some(*target) != source);
        let mut dialog = Self {
            removal,
            keys,
            focused: if source.is_some() && target.is_none() {
                MergeField::Target
            } else {
                MergeField::Source
            },
            source: Select::new(Vec::new(), source),
            target: Select::new(Vec::new(), target),
            options,
            refusal: None,
        };
        dialog
            .source
            .set_options(dialog.choices(MergeField::Source));
        dialog
            .target
            .set_options(dialog.choices(MergeField::Target));
        dialog
    }
}

impl Presenter for MergeTagsPresenter {
    type Event = MergeTagsEvent;
    type ViewModel = MergeTagsViewModel;
    type Router<'r> = dyn DialogRouter<TagsOutcome> + 'r;

    fn handle(&mut self, event: MergeTagsEvent, router: &mut Self::Router<'_>) {
        match event {
            MergeTagsEvent::Input(input) => self.input(input, router),
            MergeTagsEvent::Select(field, event) => self.select_event(field, event),
            MergeTagsEvent::Confirm => self.merge(router),
            MergeTagsEvent::Cancel => router.close(None),
        }
    }

    fn view_model(&self) -> MergeTagsViewModel {
        let pair = self.source_tag().zip(self.target_tag());
        let callout = match &pair {
            Some((source, target)) => {
                let transactions = count(self.transactions_of(source.id));
                if target.color.is_some() {
                    msg::tags_merge_callout(transactions, &source.name, &target.name)
                } else {
                    msg::tags_merge_callout_no_colour(transactions, &source.name, &target.name)
                }
            }
            None => vec![Segment {
                text: msg::tags_merge_choose(),
                tag: None,
                token: None,
            }],
        };
        MergeTagsViewModel {
            frame: DialogFrame {
                title: msg::tags_merge_title(),
                submit: self
                    .target_tag()
                    .map_or_else(msg::tags_merge_submit_empty, |target| {
                        msg::tags_merge_submit(&target.name)
                    }),
                can_confirm: self.can_confirm(),
                destructive: false,
                hints: Vec::new(),
            },
            source: self.source.view(
                msg::tags_merge_source_label(),
                self.focused == MergeField::Source,
            ),
            target: self.target.view(
                msg::tags_merge_target_label(),
                self.focused == MergeField::Target,
            ),
            source_name: self.source_tag().map(|tag| tag.name.clone()),
            target_name: self.target_tag().map(|tag| tag.name.clone()),
            callout,
            choosing: pair.is_none(),
            refusal: self.refusal.clone(),
            focused: self.focused,
            source_list: self.source.list(),
            target_list: self.target.list(),
            hints: vec![
                self.keys.hint(BACK, lib_locale::msg::dialog_hint_cancel()),
                self.keys
                    .hint(SELECT, lib_locale::msg::dialog_hint_confirm()),
                self.keys
                    .hint(NEXT_FIELD, lib_locale::msg::dialog_hint_next_field()),
                Hint::new("\u{2191}/\u{2193}", lib_locale::msg::dialog_hint_choose()),
            ],
        }
    }
}

impl DialogPresenter for MergeTagsPresenter {
    type Outcome = TagsOutcome;

    fn input_event(input: DialogInput) -> MergeTagsEvent {
        MergeTagsEvent::Input(input)
    }

    fn confirm_event() -> MergeTagsEvent {
        MergeTagsEvent::Confirm
    }

    fn cancel_event() -> MergeTagsEvent {
        MergeTagsEvent::Cancel
    }

    /// Once both Tags are chosen.
    fn can_confirm(&self) -> bool {
        self.pair().is_some()
    }

    fn focused_select(&self) -> Option<&dyn AnySelect> {
        Some(self.select_of(self.focused))
    }

    fn focused_select_mut(&mut self) -> Option<&mut dyn AnySelect> {
        Some(self.select_of_mut(self.focused))
    }
}

impl MergeTagsPresenter {
    fn input(&mut self, input: DialogInput, router: &mut dyn DialogRouter<TagsOutcome>) {
        let field = self.focused;
        match input {
            DialogInput::Submit => self.merge(router),
            DialogInput::Select if !self.select_of(field).is_open() => self.merge(router),
            DialogInput::NextField | DialogInput::PreviousField => {
                let outcome = self.select_of_mut(field).leave();
                self.changed(field, outcome);
                self.focused = other(field);
            }
            DialogInput::Select
            | DialogInput::SelectNext
            | DialogInput::SelectPrevious
            | DialogInput::Text(TextEdit::Insert(' ')) => {
                let outcome = self.select_of_mut(field).input(input);
                self.changed(field, outcome);
            }
            _ => {}
        }
    }

    /// A click on `field`'s select. One on its field or a row moves focus there first, committing
    /// the select losing it.
    fn select_event(&mut self, field: MergeField, event: SelectEvent) {
        if event != SelectEvent::Dismiss && field != self.focused {
            let left = self.focused;
            let outcome = self.select_of_mut(left).leave();
            self.changed(left, outcome);
            self.focused = field;
        }
        let outcome = self.select_of_mut(field).event(event);
        self.changed(field, outcome);
    }

    fn select_of(&self, field: MergeField) -> &Select<TagId> {
        match field {
            MergeField::Source => &self.source,
            MergeField::Target => &self.target,
        }
    }

    fn select_of_mut(&mut self, field: MergeField) -> &mut Select<TagId> {
        match field {
            MergeField::Source => &mut self.source,
            MergeField::Target => &mut self.target,
        }
    }

    /// `field`'s options: every Tag for the source, every Tag but the source for the target.
    fn choices(&self, field: MergeField) -> Vec<Choice<TagId>> {
        let source = self.source.chosen().copied();
        self.options
            .iter()
            .filter(|option| field == MergeField::Source || Some(option.tag.id) != source)
            .map(|option| Choice {
                value: option.tag.id,
                label: msg::tags_merge_option(&option.tag.name, count(option.transactions)),
            })
            .collect()
    }

    /// A select's value changed: a new source re-filters the target's options, clearing the target
    /// when it was the Tag now the source.
    fn changed(&mut self, field: MergeField, outcome: SelectOutcome) {
        if outcome != SelectOutcome::Changed {
            return;
        }
        if field == MergeField::Source {
            let options = self.choices(MergeField::Target);
            self.target.set_options(options);
        }
        self.refusal = None;
    }

    /// Merges the pair, raises the Toast and closes the Dialog; a refusal stays in the Dialog. A
    /// Dialog without a pair does nothing.
    fn merge(&mut self, router: &mut dyn DialogRouter<TagsOutcome>) {
        let Some((source, target)) = self.pair() else {
            return;
        };
        let outcome = MergeTags { source, target }.run(&mut *self.removal.borrow_mut());
        match outcome {
            Ok(merged) => {
                router.notify(Notice::Changed(msg::tags_changed_merged(
                    &merged.source_name,
                    &merged.target_name,
                )));
                router.notify(Notice::Toast(
                    ToastKind::Success,
                    lib_locale::msg::toast_tag_merged(
                        &merged.source_name,
                        &merged.target_name,
                        count(merged.retagged),
                    ),
                ));
                router.close(Some(TagsOutcome {
                    change: TagChange::Merged,
                    id: merged.target,
                    name: merged.target_name,
                }));
            }
            Err(refusal) => self.refusal = Some(refusal_text(refusal)),
        }
    }

    /// The chosen source and target, once each is chosen and they differ.
    fn pair(&self) -> Option<(TagId, TagId)> {
        let (source, target) = (
            self.source.chosen().copied()?,
            self.target.chosen().copied()?,
        );
        (source != target).then_some((source, target))
    }

    fn source_tag(&self) -> Option<&Tag> {
        self.tag(self.source.chosen().copied())
    }

    fn target_tag(&self) -> Option<&Tag> {
        self.tag(self.target.chosen().copied())
    }

    fn tag(&self, id: Option<TagId>) -> Option<&Tag> {
        let tags: Vec<&Tag> = self.options.iter().map(|option| &option.tag).collect();
        let id = id?;
        tags.into_iter().find(|tag| tag.id == id)
    }

    fn transactions_of(&self, id: TagId) -> usize {
        self.options
            .iter()
            .find(|option| option.tag.id == id)
            .map_or(0, |option| option.transactions)
    }
}

fn other(field: MergeField) -> MergeField {
    match field {
        MergeField::Source => MergeField::Target,
        MergeField::Target => MergeField::Source,
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use lib_tags::TagRepository as _;
    use lib_tags::fake::{RecordingRouter, RouterCall};
    use lib_viper::dialog::DialogInput;

    use super::super::test_support::{dialog_keys, shared_world};
    use super::*;
    use crate::fake::InMemoryTagRemoval;
    use crate::fake::world::{GIFT, SHARED, WORK_TRIP, WORK_TRIP_DUPLICATE};

    type Rows = Rc<RefCell<InMemoryTagRemoval>>;

    /// The Dialog over the world, opened on `source` and `target`, with the rows it writes.
    fn open(source: Option<TagId>, target: Option<TagId>) -> (Rows, MergeTagsPresenter) {
        let (rows, removal) = shared_world();
        let dialog = MergeTagsPresenter::new(
            removal,
            &*rows.borrow(),
            source,
            target,
            DialogKeys::default(),
        );
        (rows, dialog)
    }

    fn send(dialog: &mut MergeTagsPresenter, events: Vec<MergeTagsEvent>) -> Vec<RouterCall> {
        let mut router = RecordingRouter::default();
        for event in events {
            dialog.handle(event, &mut router);
        }
        router.calls
    }

    fn press(dialog: &mut MergeTagsPresenter, inputs: &[DialogInput]) -> Vec<RouterCall> {
        let mut router = RecordingRouter::default();
        for input in inputs {
            dialog.handle(MergeTagsEvent::Input(input.clone()), &mut router);
        }
        router.calls
    }

    fn plain(segments: &[Segment]) -> String {
        segments
            .iter()
            .map(|segment| segment.text.as_str())
            .collect()
    }

    fn labels(view: &SelectView<TagId>) -> Vec<&str> {
        view.options
            .iter()
            .map(|choice| choice.label.as_str())
            .collect()
    }

    #[test]
    fn the_options_follow_usage_order_with_their_counts() {
        let (_, dialog) = open(None, None);
        let view = dialog.view_model();

        assert_eq!(
            labels(&view.source)[..2],
            ["shared (2 txns)", "Work Trip (2 txns)"]
        );
        assert!(labels(&view.source).contains(&"gift (1 txn)"));
        assert_eq!(view.source.options.len(), 9);
        assert_eq!(view.frame.title, "Merge tags");
        assert_eq!(view.frame.submit, "Merge");
        assert!(!view.frame.can_confirm);
        assert!(view.choosing);
        assert_eq!(
            plain(&view.callout),
            "Choose the tag to merge and the tag to keep."
        );
    }

    #[test]
    fn it_opens_on_its_pair_and_focuses_the_first_empty_select() {
        let (_, pair) = open(Some(WORK_TRIP_DUPLICATE), Some(WORK_TRIP));
        let (_, source_only) = open(Some(SHARED), None);
        let (_, equal) = open(Some(SHARED), Some(SHARED));

        let view = pair.view_model();
        assert_eq!(
            (view.source.chosen, view.target.chosen, view.focused),
            (
                Some(WORK_TRIP_DUPLICATE),
                Some(WORK_TRIP),
                MergeField::Source
            )
        );
        assert!(view.frame.can_confirm);
        assert_eq!(view.frame.submit, "Merge into \"work-trip\"");
        assert_eq!(source_only.view_model().focused, MergeField::Target);
        let view = equal.view_model();
        assert_eq!(view.target.chosen, None, "a Tag is not merged into itself");
        assert_eq!(view.focused, MergeField::Target);
    }

    #[test]
    fn the_target_list_leaves_out_the_source() {
        let (_, dialog) = open(Some(SHARED), None);
        let view = dialog.view_model();

        assert_eq!(view.target.options.len(), view.source.options.len() - 1);
        assert!(
            view.target
                .options
                .iter()
                .all(|choice| choice.value != SHARED)
        );
    }

    #[test]
    fn choosing_the_target_as_source_clears_the_target_and_the_target_never_lists_it() {
        let (_, mut dialog) = open(Some(SHARED), Some(GIFT));
        let row = dialog
            .view_model()
            .source
            .options
            .iter()
            .position(|choice| choice.value == GIFT)
            .expect("the source offers every Tag");

        send(
            &mut dialog,
            vec![MergeTagsEvent::Select(
                MergeField::Source,
                SelectEvent::Choose(row),
            )],
        );

        let view = dialog.view_model();
        assert_eq!((view.source.chosen, view.target.chosen), (Some(GIFT), None));
        assert!(
            view.target
                .options
                .iter()
                .all(|choice| choice.value != GIFT)
        );
    }

    #[test]
    fn a_field_key_moves_to_the_other_select_and_a_click_focuses_one() {
        let (_, mut dialog) = open(None, None);

        press(&mut dialog, &[DialogInput::NextField]);
        assert_eq!(dialog.view_model().focused, MergeField::Target);
        assert!(dialog.view_model().target.focused);
        press(&mut dialog, &[DialogInput::PreviousField]);
        assert_eq!(dialog.view_model().focused, MergeField::Source);
        send(
            &mut dialog,
            vec![MergeTagsEvent::Select(
                MergeField::Target,
                SelectEvent::Toggle,
            )],
        );
        assert_eq!(dialog.view_model().focused, MergeField::Target);
    }

    #[test]
    fn select_opens_a_list_on_the_chosen_tag_and_picks_the_highlight() {
        let (_, mut dialog) = open(None, None);

        press(&mut dialog, &[DialogInput::Text(TextEdit::Insert(' '))]);
        assert!(dialog.view_model().source_list.is_open());
        assert_eq!(dialog.view_model().source_list.highlight(), Some(0));
        press(&mut dialog, &[DialogInput::SelectNext]);
        assert_eq!(dialog.view_model().source_list.highlight(), Some(1));
        assert_eq!(dialog.view_model().source.chosen, None, "only highlighted");
        let second = dialog.view_model().source.options[1].value;
        press(&mut dialog, &[DialogInput::Select]);

        let view = dialog.view_model();
        assert!(!view.source_list.is_open());
        assert_eq!(view.source.chosen, Some(second));
    }

    #[test]
    fn the_arrows_step_a_closed_select_and_select_then_merges_a_pair() {
        let (_, mut dialog) = open(None, None);

        press(&mut dialog, &[DialogInput::SelectNext]);
        assert!(dialog.view_model().source.chosen.is_some());
        assert_eq!(press(&mut dialog, &[DialogInput::Select]), [], "no pair");
        press(
            &mut dialog,
            &[DialogInput::NextField, DialogInput::SelectNext],
        );
        let calls = press(&mut dialog, &[DialogInput::Select]);

        assert!(
            matches!(
                calls.last(),
                Some(RouterCall::CloseDialog(Some(outcome))) if outcome.change == TagChange::Merged
            ),
            "{calls:?}"
        );
    }

    #[test]
    fn leaving_an_open_list_commits_its_highlight_and_typing_goes_nowhere() {
        let (_, mut dialog) = open(None, None);

        press(
            &mut dialog,
            &[
                DialogInput::Text(TextEdit::Insert(' ')),
                DialogInput::SelectNext,
                DialogInput::Text(TextEdit::Insert('x')),
                DialogInput::Text(TextEdit::Backspace),
                DialogInput::NextField,
            ],
        );

        let view = dialog.view_model();
        assert!(!view.source_list.is_open());
        assert!(view.source.chosen.is_some());
        assert_eq!(view.focused, MergeField::Target);
    }

    #[test]
    fn a_click_opens_one_list_and_focus_leaving_commits_the_other() {
        let (_, mut dialog) = open(None, None);

        send(
            &mut dialog,
            vec![MergeTagsEvent::Select(
                MergeField::Source,
                SelectEvent::Toggle,
            )],
        );
        assert!(dialog.view_model().source_list.is_open());
        send(
            &mut dialog,
            vec![MergeTagsEvent::Select(
                MergeField::Target,
                SelectEvent::Toggle,
            )],
        );
        let view = dialog.view_model();
        assert!(!view.source_list.is_open() && view.target_list.is_open());
        assert_eq!(view.focused, MergeField::Target);
        assert!(
            view.source.chosen.is_some(),
            "the source's highlight was committed"
        );
        send(
            &mut dialog,
            vec![MergeTagsEvent::Select(
                MergeField::Target,
                SelectEvent::Dismiss,
            )],
        );
        assert!(!dialog.view_model().target_list.is_open());
    }

    #[test]
    fn the_callout_bolds_the_count_and_names_the_targets_colour_or_its_lack() {
        let strong = |view: &MergeTagsViewModel| -> Vec<String> {
            view.callout
                .iter()
                .filter(|segment| segment.tag.as_deref() == Some("strong"))
                .map(|segment| segment.text.clone())
                .collect()
        };

        let coloured = open(Some(SHARED), Some(WORK_TRIP)).1.view_model();
        assert_eq!(strong(&coloured), ["2 transactions"]);
        assert!(plain(&coloured.callout).contains("using work-trip's colour"));
        assert!(!coloured.choosing);
        let plain_target = open(Some(SHARED), Some(WORK_TRIP_DUPLICATE)).1.view_model();
        assert!(plain(&plain_target.callout).contains("which has no colour"));
    }

    #[test]
    fn confirming_a_pair_merges_toasts_and_closes_on_the_target() {
        let (rows, mut dialog) = open(Some(WORK_TRIP_DUPLICATE), Some(WORK_TRIP));
        let mut router = RecordingRouter::default();

        dialog.handle(MergeTagsEvent::Confirm, &mut router);

        assert_eq!(
            router.take(),
            [
                RouterCall::Notice(Notice::Changed("Merge tag Work Trip into work-trip".into())),
                RouterCall::Notice(Notice::Toast(
                    ToastKind::Success,
                    "Merged tag Work Trip into work-trip \u{b7} 2 transactions retagged".into()
                )),
                RouterCall::CloseDialog(Some(TagsOutcome {
                    change: TagChange::Merged,
                    id: WORK_TRIP,
                    name: "work-trip".into(),
                })),
            ]
        );
        assert!(rows.borrow().tags.tag(WORK_TRIP_DUPLICATE).is_none());
        assert!(rows.borrow().tags.tag(WORK_TRIP).is_some());
    }

    #[test]
    fn a_dialog_without_a_pair_does_nothing_and_a_gone_tag_is_refused() {
        let mut router = RecordingRouter::default();
        let (_, mut empty) = open(Some(SHARED), None);

        empty.handle(MergeTagsEvent::Confirm, &mut router);
        assert_eq!(router.take(), []);

        let (rows, mut dialog) = open(Some(SHARED), Some(GIFT));
        rows.borrow_mut().tags.tags.retain(|tag| tag.id != GIFT);
        dialog.handle(MergeTagsEvent::Confirm, &mut router);
        assert_eq!(router.take(), []);
        assert_eq!(
            dialog.view_model().refusal.as_deref(),
            Some("This tag has since been removed.")
        );
        assert_eq!(
            send(&mut dialog, vec![MergeTagsEvent::Cancel]),
            [RouterCall::CloseDialog(None)]
        );
    }

    #[test]
    fn both_selects_are_listed_for_esc() {
        let (_, mut dialog) = open(None, None);

        assert!(!dialog.close_open_select(), "no list is open yet");
        send(
            &mut dialog,
            vec![MergeTagsEvent::Select(
                MergeField::Target,
                SelectEvent::Toggle,
            )],
        );
        assert!(dialog.close_open_select());
        assert!(!dialog.view_model().target_list.is_open());
    }

    #[test]
    fn the_legend_reads_the_dialog_keys() {
        let (rows, removal) = shared_world();
        let dialog = MergeTagsPresenter::new(removal, &*rows.borrow(), None, None, dialog_keys());

        assert_eq!(
            dialog.view_model().hints,
            [
                Hint::new("esc", "cancel"),
                Hint::new("enter", "confirm"),
                Hint::new("tab", "next field"),
                Hint::new("\u{2191}/\u{2193}", "choose"),
            ]
        );
    }
}
