//! The Delete payee Dialog (6d), and the Deactivate and Reactivate Dialogs it turns into (#283).
//!
//! It reads the Payee's use when it opens: a Payee nothing names is deleted, one in use can only be
//! deactivated, and an inactive one in use is offered reactivation. Delete and Deactivate sit
//! behind the typed-back name (exact, case-sensitive) and the destructive frame; reactivating
//! loses nothing, so it drops both. A Payee that came into use under the open Dialog turns it into
//! Deactivate, as the Interactor's refusal says.
//!
//! It takes the Dialog keymap's commands and typed keys as [`DialogInput`]s: typing edits the
//! typed-back name, and `select` or `submit` confirms only once it matches.
//!
//! The Dialog raises its own Toast on landing, so the page only learns what it did.

use lib_core::PayeeId;
use lib_locale::Segment;
use lib_toast::{Notice, ToastKind};
use lib_viper::dialog::{DialogInput, DialogKeys, DialogRouter};
use lib_viper::keymap::{BACK, SELECT};
use lib_viper::presenter::{DialogPresenter, Presenter};
use lib_viper::text_field::TextField;
use lib_viper::view::{DialogFrame, Hint, TextFieldView, count};

use super::refusal_text;
use crate::interactor::{DeactivatePayee, DeletePayee, ReactivatePayee};
use crate::protocols::{PayeeChange, PayeesOutcome, SharedPorts};
use crate::{Error, PayeeUse, msg};

/// What the Dialog does to the Payee, chosen from its use when it opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteAction {
    Delete,
    Deactivate,
    Reactivate,
}

impl DeleteAction {
    pub fn for_payee(is_active: bool, uses: PayeeUse) -> Self {
        if !uses.is_used() {
            Self::Delete
        } else if is_active {
            Self::Deactivate
        } else {
            Self::Reactivate
        }
    }

    /// Reactivating loses nothing, so it skips the typed-back name and the destructive frame.
    fn is_destructive(self) -> bool {
        self != Self::Reactivate
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeletePayeeEvent {
    /// A Dialog keymap command or a typed key.
    Input(DialogInput),
    Confirm,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeletePayeeViewModel {
    pub frame: DialogFrame,
    pub action: DeleteAction,
    /// What the action does, its emphasis tagged `strong`.
    pub warning: Vec<Segment>,
    /// What goes with it: the match rules a delete removes, or what deactivating keeps.
    pub callout: String,
    /// `Type J Smith to confirm`; `None` to reactivate.
    pub confirm: Option<TextFieldView>,
    /// Why the last confirm was refused.
    pub refusal: Option<String>,
    /// The status line's legend while the Dialog is open.
    pub hints: Vec<Hint>,
}

pub struct DeletePayeePresenter {
    ports: SharedPorts,
    keys: DialogKeys,
    id: PayeeId,
    name: String,
    rules: usize,
    uses: PayeeUse,
    action: DeleteAction,
    confirm: TextField,
    refusal: Option<String>,
}

impl DeletePayeePresenter {
    /// The Dialog for Payee `id`, or `None` when it is gone. `keys` are the Dialog keymap's chords,
    /// which its hints show.
    pub fn new(ports: SharedPorts, id: PayeeId, keys: DialogKeys) -> Option<Self> {
        let (payee, uses) = {
            let ports = ports.borrow();
            (ports.payees().payee(id)?, ports.usage().payee_usage(id))
        };
        Some(Self {
            ports,
            keys,
            id,
            action: DeleteAction::for_payee(payee.is_active, uses),
            name: payee.name,
            rules: payee.aliases.len(),
            uses,
            confirm: TextField::single_line(""),
            refusal: None,
        })
    }
}

impl Presenter for DeletePayeePresenter {
    type Event = DeletePayeeEvent;
    type ViewModel = DeletePayeeViewModel;
    type Router<'r> = dyn DialogRouter<PayeesOutcome> + 'r;

    fn handle(&mut self, event: DeletePayeeEvent, router: &mut Self::Router<'_>) {
        match event {
            DeletePayeeEvent::Input(DialogInput::Select | DialogInput::Submit)
            | DeletePayeeEvent::Confirm => self.save(router),
            // Reactivating has no typed-back name to type into.
            DeletePayeeEvent::Input(input) if self.action.is_destructive() => {
                if let DialogInput::Text(edit) = input {
                    self.confirm.edit(edit);
                }
            }
            // One field, and no select.
            DeletePayeeEvent::Input(_) => {}
            DeletePayeeEvent::Cancel => router.close(None),
        }
    }

    fn view_model(&self) -> DeletePayeeViewModel {
        let name = self.name.as_str();
        let (title, submit, warning, callout) = match self.action {
            DeleteAction::Delete => (
                msg::payees_delete_title(name),
                msg::payees_delete_submit(),
                msg::payees_delete_warning(),
                msg::payees_delete_callout(count(self.rules)),
            ),
            DeleteAction::Deactivate => (
                msg::payees_deactivate_title(name),
                msg::payees_deactivate_submit(),
                msg::payees_deactivate_warning(
                    count(self.uses.splits),
                    count(self.uses.bill_plans),
                ),
                msg::payees_deactivate_callout(),
            ),
            DeleteAction::Reactivate => (
                msg::payees_reactivate_title(name),
                msg::payees_reactivate_submit(),
                msg::payees_reactivate_warning(
                    count(self.uses.splits),
                    count(self.uses.bill_plans),
                ),
                msg::payees_reactivate_callout(),
            ),
        };
        let destructive = self.action.is_destructive();
        DeletePayeeViewModel {
            frame: DialogFrame {
                title,
                submit,
                can_confirm: self.can_confirm(),
                destructive,
                hints: Vec::new(),
            },
            action: self.action,
            warning,
            callout,
            confirm: self.confirm_view(),
            refusal: self.refusal.clone(),
            hints: self.hints(),
        }
    }
}

impl DialogPresenter for DeletePayeePresenter {
    type Outcome = PayeesOutcome;

    fn input_event(input: DialogInput) -> DeletePayeeEvent {
        DeletePayeeEvent::Input(input)
    }

    fn confirm_event() -> DeletePayeeEvent {
        DeletePayeeEvent::Confirm
    }

    fn cancel_event() -> DeletePayeeEvent {
        DeletePayeeEvent::Cancel
    }

    /// The typed name must match exactly, case and all, for a destructive action: the view
    /// model's `frame.can_confirm`, without building the rest of it.
    fn can_confirm(&self) -> bool {
        !self.action.is_destructive() || self.confirm.text() == self.name
    }
    /// The typed-back name, the only field and always focused, while the Dialog asks for it.
    fn text_field(&self) -> Option<TextFieldView> {
        self.confirm_view()
    }
}

impl DeletePayeePresenter {
    /// The typed-back name, asked for only by a destructive action.
    fn confirm_view(&self) -> Option<TextFieldView> {
        self.action.is_destructive().then(|| {
            self.confirm.view(
                msg::payees_delete_confirm_label(&self.name),
                self.name.clone(),
                true,
            )
        })
    }

    /// Cancel and confirm, from the Dialog keys.
    fn hints(&self) -> Vec<Hint> {
        vec![
            self.keys.hint(BACK, lib_locale::msg::dialog_hint_cancel()),
            self.keys
                .hint(SELECT, lib_locale::msg::dialog_hint_confirm()),
        ]
    }

    fn save(&mut self, router: &mut dyn DialogRouter<PayeesOutcome>) {
        if !self.can_confirm() {
            return;
        }
        let landed = {
            let mut ports = self.ports.borrow_mut();
            let ports = ports.split_mut();
            match self.action {
                DeleteAction::Delete => DeletePayee(self.id)
                    .run(ports)
                    .map(|payee| (PayeeChange::Deleted, payee.name)),
                DeleteAction::Deactivate => DeactivatePayee(self.id)
                    .run(ports.payees)
                    .map(|payee| (PayeeChange::Deactivated, payee.name)),
                DeleteAction::Reactivate => ReactivatePayee(self.id)
                    .run(ports.payees)
                    .map(|payee| (PayeeChange::Reactivated, payee.name)),
            }
        };
        match landed {
            Ok((change, name)) => {
                let toast = match change {
                    PayeeChange::Deactivated => lib_locale::msg::toast_payee_deactivated(&name),
                    PayeeChange::Reactivated => lib_locale::msg::toast_payee_reactivated(&name),
                    PayeeChange::Deleted => lib_locale::msg::toast_payee_deleted(&name),
                    // The Delete Dialog never saves a Payee, so no Toast is due for one.
                    PayeeChange::Saved => {
                        debug_assert!(false, "the Delete payee Dialog doesn't save a payee");
                        lib_locale::msg::toast_payee_deleted(&name)
                    }
                };
                router.notify(Notice::Changed(match change {
                    PayeeChange::Deactivated => msg::payees_changed_deactivated(&name),
                    PayeeChange::Reactivated => msg::payees_changed_reactivated(&name),
                    PayeeChange::Deleted | PayeeChange::Saved => msg::payees_changed_deleted(&name),
                }));
                router.notify(Notice::Toast(ToastKind::Success, toast));
                router.close(Some(PayeesOutcome {
                    change,
                    id: self.id,
                    name,
                }));
            }
            // It came into use under the Dialog: what's left to offer is Deactivate.
            Err(Error::InUse(uses)) => {
                self.uses = uses;
                self.action = DeleteAction::Deactivate;
                self.refusal = None;
            }
            Err(refusal) => self.refusal = Some(refusal_text(&refusal)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::sample;
    use super::*;
    use crate::PayeeRepository as _;
    use crate::fake::{RecordingRouter, RouterCall};
    use lib_viper::text_field::TextEdit;

    const WOOLWORTHS: PayeeId = PayeeId::seed(1);
    const NETFLIX: PayeeId = PayeeId::seed(3);
    const DON_QUIJOTE: PayeeId = PayeeId::seed(18);

    fn used(splits: usize) -> PayeeUse {
        PayeeUse {
            splits,
            bill_plans: 0,
        }
    }

    fn used_by(splits: usize, bill_plans: usize) -> PayeeUse {
        PayeeUse { splits, bill_plans }
    }

    fn send(dialog: &mut DeletePayeePresenter, events: Vec<DeletePayeeEvent>) -> Vec<RouterCall> {
        let mut router = RecordingRouter::default();
        for event in events {
            dialog.handle(event, &mut router);
        }
        router.calls
    }

    /// `text` typed over whatever the confirmation field holds.
    fn typed(text: &str) -> Vec<DeletePayeeEvent> {
        std::iter::once(TextEdit::SelectAll)
            .chain(lib_viper::typed(text))
            .map(|edit| DeletePayeeEvent::Input(DialogInput::Text(edit)))
            .collect()
    }

    fn then(mut events: Vec<DeletePayeeEvent>, event: DeletePayeeEvent) -> Vec<DeletePayeeEvent> {
        events.push(event);
        events
    }

    fn toast(text: &str) -> RouterCall {
        RouterCall::Notice(Notice::Toast(ToastKind::Success, text.to_string()))
    }

    #[test]
    fn the_three_outcomes_are_chosen_from_the_payees_use_when_it_opens() {
        let (ports, shared) = sample();
        ports.borrow_mut().usage.uses.insert(WOOLWORTHS, used(4));
        ports.borrow_mut().usage.uses.insert(DON_QUIJOTE, used(1));
        let open = |id| {
            DeletePayeePresenter::new(shared.clone(), id, DialogKeys::default())
                .expect("a sample Payee")
                .view_model()
        };

        let delete = open(NETFLIX);
        assert_eq!(delete.action, DeleteAction::Delete);
        assert_eq!(delete.frame.title, "Delete payee — Netflix");
        assert!(delete.frame.destructive);
        assert_eq!(delete.callout, "Deleting also removes its 1 match rule.");
        let deactivate = open(WOOLWORTHS);
        assert_eq!(deactivate.action, DeleteAction::Deactivate);
        let strong: Vec<&str> = deactivate
            .warning
            .iter()
            .filter(|segment| segment.tag.as_deref() == Some("strong"))
            .map(|segment| segment.text.as_str())
            .collect();
        assert_eq!(strong.concat(), "4 transactions");
        assert!(deactivate.confirm.is_some());
        let reactivate = open(DON_QUIJOTE);
        assert_eq!(reactivate.action, DeleteAction::Reactivate);
        assert!(!reactivate.frame.destructive);
        assert_eq!(reactivate.confirm, None);
        assert!(
            reactivate.frame.can_confirm,
            "reactivating needs no typed name"
        );
        assert!(DeletePayeePresenter::new(shared, PayeeId::new(), DialogKeys::default()).is_none());
    }

    #[test]
    fn its_text_field_is_the_typed_back_name_only_while_it_asks_for_one() {
        let (ports, shared) = sample();
        ports.borrow_mut().usage.uses.insert(DON_QUIJOTE, used(1));
        let mut delete = DeletePayeePresenter::new(shared.clone(), NETFLIX, DialogKeys::default())
            .expect("a sample Payee");
        let reactivate = DeletePayeePresenter::new(shared, DON_QUIJOTE, DialogKeys::default())
            .expect("a sample Payee");

        let field = delete.text_field().expect("deleting asks for the name");
        assert_eq!(field.label, "Type Netflix to confirm");
        assert!(field.focused);
        send(&mut delete, typed("Net"));
        assert_eq!(
            delete.text_field().map(|field| field.text).as_deref(),
            Some("Net")
        );
        assert_eq!(
            reactivate.text_field(),
            None,
            "reactivating asks for nothing"
        );
    }

    #[test]
    fn delete_waits_for_the_exact_name_then_deletes_and_raises_its_toast() {
        let (ports, shared) = sample();
        let mut dialog = DeletePayeePresenter::new(shared, NETFLIX, DialogKeys::default())
            .expect("a sample Payee");

        assert_eq!(
            send(
                &mut dialog,
                then(typed("netflix"), DeletePayeeEvent::Confirm)
            ),
            []
        );
        assert!(!dialog.view_model().frame.can_confirm);

        let calls = send(
            &mut dialog,
            then(typed("Netflix"), DeletePayeeEvent::Confirm),
        );

        assert_eq!(
            calls,
            [
                RouterCall::Notice(Notice::Changed("Delete payee Netflix".into())),
                toast("Deleted payee Netflix"),
                RouterCall::CloseDialog(Some(PayeesOutcome {
                    change: PayeeChange::Deleted,
                    id: NETFLIX,
                    name: "Netflix".into(),
                })),
            ]
        );
        assert_eq!(ports.borrow().payees.payee(NETFLIX), None);
    }

    #[test]
    fn deactivate_and_reactivate_keep_the_payee_and_raise_their_toasts() {
        let (ports, shared) = sample();
        ports.borrow_mut().usage.uses.insert(WOOLWORTHS, used(4));
        let mut deactivate =
            DeletePayeePresenter::new(shared.clone(), WOOLWORTHS, DialogKeys::default())
                .expect("sample");

        let calls = send(
            &mut deactivate,
            then(typed("Woolworths"), DeletePayeeEvent::Confirm),
        );
        assert_eq!(calls[1], toast("Deactivated payee Woolworths"));
        assert!(
            !ports
                .borrow()
                .payees
                .payee(WOOLWORTHS)
                .is_some_and(|payee| payee.is_active)
        );

        let mut reactivate =
            DeletePayeePresenter::new(shared, WOOLWORTHS, DialogKeys::default()).expect("sample");
        let calls = send(&mut reactivate, vec![DeletePayeeEvent::Confirm]);
        assert_eq!(calls[1], toast("Reactivated payee Woolworths"));
        assert!(
            ports
                .borrow()
                .payees
                .payee(WOOLWORTHS)
                .is_some_and(|payee| payee.is_active)
        );
    }

    #[test]
    fn a_payee_that_came_into_use_under_the_dialog_turns_it_into_deactivate() {
        let (ports, shared) = sample();
        let mut dialog = DeletePayeePresenter::new(shared, NETFLIX, DialogKeys::default())
            .expect("a sample Payee");
        ports.borrow_mut().usage.uses.insert(NETFLIX, used(2));

        assert_eq!(
            send(
                &mut dialog,
                then(typed("Netflix"), DeletePayeeEvent::Confirm)
            ),
            []
        );

        let view = dialog.view_model();
        assert_eq!(view.action, DeleteAction::Deactivate);
        assert_eq!(view.frame.title, "Deactivate payee — Netflix");
        assert!(ports.borrow().payees.payee(NETFLIX).is_some());
    }

    fn plain(segments: &[Segment]) -> String {
        segments
            .iter()
            .map(|segment| segment.text.as_str())
            .collect()
    }

    #[test]
    fn the_warnings_count_what_names_the_payee() {
        let (ports, shared) = sample();
        let warnings = |id, uses| {
            ports.borrow_mut().usage.uses.insert(id, uses);
            let view = DeletePayeePresenter::new(shared.clone(), id, DialogKeys::default())
                .expect("a sample Payee")
                .view_model();
            plain(&view.warning)
        };

        assert_eq!(
            warnings(NETFLIX, used_by(0, 1)),
            "This payee is used by 1 bill plan, so it can't be deleted — only deactivated."
        );
        assert_eq!(
            warnings(NETFLIX, used_by(0, 3)),
            "This payee is used by 3 bill plans, so it can't be deleted — only deactivated."
        );
        assert_eq!(
            warnings(NETFLIX, used_by(2, 1)),
            "This payee is used by 2 transactions and 1 bill plan, so it can't be deleted — only deactivated."
        );
        assert_eq!(
            warnings(NETFLIX, used_by(1, 0)),
            "This payee is used by 1 transaction, so it can't be deleted — only deactivated."
        );
        assert_eq!(
            warnings(DON_QUIJOTE, used_by(0, 2)),
            "This payee is inactive and used by 2 bill plans."
        );
        assert_eq!(
            warnings(DON_QUIJOTE, used_by(4, 2)),
            "This payee is inactive and used by 4 transactions and 2 bill plans."
        );
    }

    #[test]
    fn a_use_counted_under_the_dialog_turns_it_into_deactivate() {
        let (ports, shared) = sample();
        let mut dialog = DeletePayeePresenter::new(shared, NETFLIX, DialogKeys::default())
            .expect("a sample Payee");
        ports.borrow_mut().usage.uses.insert(NETFLIX, used(2));

        assert_eq!(
            send(
                &mut dialog,
                then(typed("Netflix"), DeletePayeeEvent::Confirm)
            ),
            []
        );

        let view = dialog.view_model();
        assert_eq!(view.action, DeleteAction::Deactivate);
        assert_eq!(
            plain(&view.warning),
            "This payee is used by 2 transactions, so it can't be deleted — only deactivated."
        );
        assert!(ports.borrow().payees.payee(NETFLIX).is_some());
    }

    #[test]
    fn a_payee_gone_under_the_dialog_is_refused_and_cancel_closes() {
        let (ports, shared) = sample();
        let mut dialog = DeletePayeePresenter::new(shared, NETFLIX, DialogKeys::default())
            .expect("a sample Payee");
        ports.borrow_mut().payees.delete_payee(NETFLIX);

        assert_eq!(
            send(
                &mut dialog,
                then(typed("Netflix"), DeletePayeeEvent::Confirm)
            ),
            []
        );
        assert_eq!(
            dialog.view_model().refusal.as_deref(),
            Some("This payee has since been deleted.")
        );
        assert_eq!(
            send(&mut dialog, vec![DeletePayeeEvent::Cancel]),
            [RouterCall::CloseDialog(None)]
        );
    }

    fn keys(text: &str) -> Vec<DeletePayeeEvent> {
        text.chars()
            .map(|ch| DeletePayeeEvent::Input(DialogInput::Text(TextEdit::Insert(ch))))
            .collect()
    }

    #[test]
    fn typing_fills_the_typed_back_name_and_select_or_submit_confirms_once_it_matches() {
        let (ports, shared) = sample();
        let mut dialog = DeletePayeePresenter::new(shared.clone(), NETFLIX, DialogKeys::default())
            .expect("sample");
        let select = DeletePayeeEvent::Input(DialogInput::Select);
        let submit = DeletePayeeEvent::Input(DialogInput::Submit);

        send(&mut dialog, keys("Netflixx"));
        assert_eq!(send(&mut dialog, vec![select.clone()]), [], "no match yet");
        send(
            &mut dialog,
            vec![
                DeletePayeeEvent::Input(DialogInput::Text(TextEdit::Backspace)),
                DeletePayeeEvent::Input(DialogInput::NextField),
            ],
        );
        assert_eq!(
            dialog
                .view_model()
                .confirm
                .map(|field| field.text)
                .as_deref(),
            Some("Netflix")
        );
        assert_eq!(
            send(&mut dialog, vec![select])[1],
            toast("Deleted payee Netflix")
        );
        assert_eq!(ports.borrow().payees.payee(NETFLIX), None);

        ports.borrow_mut().usage.uses.insert(DON_QUIJOTE, used(1));
        let mut reactivate =
            DeletePayeePresenter::new(shared, DON_QUIJOTE, DialogKeys::default()).expect("sample");
        send(&mut reactivate, keys("x"));
        assert!(
            reactivate.view_model().frame.can_confirm,
            "nothing to type into"
        );
        assert_eq!(
            send(&mut reactivate, vec![submit])[1],
            toast("Reactivated payee Don Quijote")
        );
    }

    #[test]
    fn a_pasted_name_turns_delete_on_and_a_replaced_selection_turns_it_off() {
        use lib_viper::text_field::TextEdit;
        let (_, shared) = sample();
        let mut dialog =
            DeletePayeePresenter::new(shared, NETFLIX, DialogKeys::default()).expect("sample");
        let text = |edit| DeletePayeeEvent::Input(DialogInput::Text(edit));

        send(&mut dialog, vec![text(TextEdit::Paste("Netflix\n".into()))]);
        assert_eq!(dialog.view_model().confirm.expect("asked").text, "Netflix");
        assert!(dialog.can_confirm());

        send(
            &mut dialog,
            vec![
                text(TextEdit::Left { extend: true }),
                text(TextEdit::Insert('z')),
            ],
        );
        assert_eq!(dialog.view_model().confirm.expect("asked").text, "Netfliz");
        assert!(!dialog.can_confirm());
    }

    #[test]
    fn a_reactivation_has_no_box_to_paste_into() {
        use lib_viper::text_field::TextEdit;
        let (ports, shared) = sample();
        ports.borrow_mut().usage.uses.insert(DON_QUIJOTE, used(1));
        let mut dialog =
            DeletePayeePresenter::new(shared, DON_QUIJOTE, DialogKeys::default()).expect("sample");

        send(
            &mut dialog,
            vec![DeletePayeeEvent::Input(DialogInput::Text(TextEdit::Paste(
                "Don Quijote".into(),
            )))],
        );
        assert_eq!(dialog.view_model().confirm, None);
        assert!(dialog.can_confirm(), "reactivating asks for nothing typed");
    }

    #[test]
    fn the_legend_reads_the_dialog_keys() {
        let (_, shared) = sample();
        let dialog =
            DeletePayeePresenter::new(shared, NETFLIX, super::super::test_support::dialog_keys())
                .expect("a sample Payee");

        let legend: Vec<String> = dialog
            .view_model()
            .hints
            .into_iter()
            .map(|hint| format!("{} {}", hint.chord, hint.action))
            .collect();
        assert_eq!(legend, ["esc cancel", "enter confirm"]);
    }
}
