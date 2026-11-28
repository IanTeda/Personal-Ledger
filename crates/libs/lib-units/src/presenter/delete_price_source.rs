//! The Delete price source Dialog (16z·del): the source's name typed back, and what happens to the
//! Units it prices, which fall back to Manual entry.

use lib_core::PriceSourceId;
use lib_viper::dialog::{DialogInput, DialogKeys, DialogRouter};
use lib_viper::presenter::{DialogPresenter, Presenter};
use lib_viper::text_field::TextField;
use lib_viper::view::{DialogFrame, Hint, TextFieldView, count};

use super::{UnitsOutcome, linked_codes};
use crate::interactor::{DeletePriceSource, KeyChange, SavePriceSourceKey};
use crate::protocols::SharedPorts;
use crate::{Error, msg};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeletePriceSourceEvent {
    /// A Dialog command or typed key, as the Desktop sends them: `select` and `submit` delete once
    /// the name is typed back, and typing goes to the typed-back name, the only field.
    Input(DialogInput),
    Confirm,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeletePriceSourceViewModel {
    pub frame: DialogFrame,
    /// `This price source values 1 unit.`
    pub warning: String,
    /// `1 unit falls back to Manual entry and keeps its last price: btc.`; `None` while no Unit uses it.
    pub fallback: Option<String>,
    pub confirm: TextFieldView,
    pub refusal: Option<String>,
    /// The status line's legend while the Dialog is open.
    pub hints: Vec<Hint>,
}

pub struct DeletePriceSourcePresenter {
    ports: SharedPorts,
    keys: DialogKeys,
    id: PriceSourceId,
    name: String,
    /// The Units it prices, copied when the Dialog opens.
    codes: Vec<String>,
    confirm: TextField,
    refusal: Option<String>,
}

impl DeletePriceSourcePresenter {
    /// The Dialog for source `id`, or `None` when it is gone. Only a Custom source can be deleted,
    /// but that is the Interactor's to refuse.
    /// `keys` are the Dialog keymap's chords, which its hints show.
    pub fn new(ports: SharedPorts, id: PriceSourceId, keys: DialogKeys) -> Option<Self> {
        let (name, codes) = {
            let ports = ports.borrow();
            let name = ports.source_catalogue().source(id)?.name.to_string();
            (name, linked_codes(&*ports, id))
        };
        Some(Self {
            ports,
            keys,
            id,
            name,
            codes,
            confirm: TextField::single_line(""),
            refusal: None,
        })
    }
}

impl Presenter for DeletePriceSourcePresenter {
    type Event = DeletePriceSourceEvent;
    type ViewModel = DeletePriceSourceViewModel;
    type Router<'r> = dyn DialogRouter<UnitsOutcome> + 'r;

    fn handle(&mut self, event: DeletePriceSourceEvent, router: &mut Self::Router<'_>) {
        match event {
            DeletePriceSourceEvent::Input(DialogInput::Select | DialogInput::Submit) => {
                self.save(router);
            }
            DeletePriceSourceEvent::Input(input) => {
                if let DialogInput::Text(edit) = input {
                    self.confirm.edit(edit);
                }
            }
            DeletePriceSourceEvent::Confirm => self.save(router),
            DeletePriceSourceEvent::Cancel => router.close(None),
        }
    }

    fn view_model(&self) -> DeletePriceSourceViewModel {
        let units = count(self.codes.len());
        DeletePriceSourceViewModel {
            frame: DialogFrame {
                title: msg::units_price_source_delete_title(&self.name),
                submit: msg::units_price_source_delete_submit(),
                can_confirm: self.confirms(),
                destructive: true,
                hints: vec![super::cancel_hint()],
            },
            hints: super::dialog_legend(&self.keys, &[super::cancel_hint()]),
            warning: msg::units_price_source_delete_warning(units),
            fallback: (!self.codes.is_empty())
                .then(|| msg::units_price_source_delete_fallback(units, &self.codes.join(", "))),
            confirm: self.confirm_view(),
            refusal: self.refusal.clone(),
        }
    }
}

impl DialogPresenter for DeletePriceSourcePresenter {
    type Outcome = UnitsOutcome;

    fn input_event(input: DialogInput) -> DeletePriceSourceEvent {
        DeletePriceSourceEvent::Input(input)
    }

    fn confirm_event() -> DeletePriceSourceEvent {
        DeletePriceSourceEvent::Confirm
    }

    fn cancel_event() -> DeletePriceSourceEvent {
        DeletePriceSourceEvent::Cancel
    }

    fn can_confirm(&self) -> bool {
        self.confirms()
    }

    /// The typed-back name, the only field and always focused.
    fn text_field(&self) -> Option<TextFieldView> {
        Some(self.confirm_view())
    }
}

impl DeletePriceSourcePresenter {
    fn confirm_view(&self) -> TextFieldView {
        self.confirm.view(
            msg::units_price_source_delete_confirm_label(&self.name),
            self.name.clone(),
            true,
        )
    }

    /// The typed or pasted name must match exactly, case and all, as Delete unit's code does.
    fn confirms(&self) -> bool {
        self.confirm.text() == self.name
    }

    fn save(&mut self, router: &mut dyn DialogRouter<UnitsOutcome>) {
        if !self.confirms() {
            return;
        }
        let deleted = {
            let mut ports = self.ports.borrow_mut();
            let split = ports.split_mut();
            let deleted = DeletePriceSource(self.id).run(split.price_sources, split.units);
            if deleted.is_ok() {
                // Its key goes in the same commit, so no orphan key is left (ADR-0043). A removal
                // is never refused.
                let _ = SavePriceSourceKey {
                    source: self.id,
                    change: KeyChange::Remove,
                }
                .run(ports.keys_mut());
            }
            deleted
        };
        self.refusal = match deleted {
            Ok(deleted) => {
                router.close(Some(UnitsOutcome::SourceDeleted {
                    name: deleted.source.name,
                    moved: deleted.moved,
                }));
                None
            }
            Err(Error::DeleteBuiltIn) => Some(msg::units_refusal_built_in_delete()),
            Err(Error::ChangeManualEntry) => Some(msg::units_refusal_manual_entry()),
            Err(Error::PriceSourceGone) => Some(msg::units_refusal_price_source_gone()),
            Err(refusal) => {
                debug_assert!(false, "DeletePriceSource doesn't return {refusal:?}");
                Some(msg::units_refusal_price_source_gone())
            }
        };
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{hints, pairs, sample};
    use super::*;
    use crate::fake::{RecordingRouter, RouterCall};
    use crate::interactor::AddPriceSource;
    use crate::{COINGECKO, MANUAL_ENTRY, Updates};
    use lib_viper::text_field::TextEdit;

    fn send(
        dialog: &mut DeletePriceSourcePresenter,
        events: Vec<DeletePriceSourceEvent>,
    ) -> Vec<RouterCall> {
        let mut router = RecordingRouter::default();
        for event in events {
            dialog.handle(event, &mut router);
        }
        router.calls
    }

    /// `name` typed over whatever the field holds, then confirmed.
    fn typed(name: &str) -> Vec<DeletePriceSourceEvent> {
        std::iter::once(TextEdit::SelectAll)
            .chain(lib_viper::typed(name))
            .map(|edit| DeletePriceSourceEvent::Input(DialogInput::Text(edit)))
            .chain([DeletePriceSourceEvent::Confirm])
            .collect()
    }

    #[test]
    fn deleting_a_custom_source_moves_its_units_to_manual_entry_and_closes_with_the_count() {
        let (ports, shared) = sample();
        let source = AddPriceSource {
            name: "Broker".into(),
            endpoint: crate::built_in(COINGECKO).unwrap().endpoint.clone(),
            updates: Updates::Daily,
        }
        .run(&mut ports.borrow_mut().price_sources);
        ports.borrow_mut().units.units[1].link.source_id = source.id;
        ports
            .borrow_mut()
            .keys
            .keys
            .insert(source.id, crate::fake::InMemoryKey::Saved("k3y".into()));
        let mut dialog =
            DeletePriceSourcePresenter::new(shared, source.id, DialogKeys::default()).unwrap();
        let view = dialog.view_model();
        assert_eq!(view.frame.title, "Delete price source — Broker");
        assert_eq!(view.warning, "This price source values 1 unit.");
        assert_eq!(
            view.fallback.as_deref(),
            Some("1 unit falls back to Manual entry and keeps its last price: BTC.")
        );

        assert_eq!(
            send(&mut dialog, typed("broker")),
            [],
            "the match is case-sensitive"
        );
        let calls = send(&mut dialog, typed("Broker"));

        assert_eq!(
            calls,
            [RouterCall::CloseDialog(Some(UnitsOutcome::SourceDeleted {
                name: "Broker".into(),
                moved: 1,
            }))]
        );
        assert_eq!(ports.borrow().units.units[1].link.source_id, MANUAL_ENTRY);
        assert!(ports.borrow().keys.keys.is_empty(), "its key goes with it");
    }

    #[test]
    fn a_built_in_or_a_gone_source_is_refused_as_text() {
        let (ports, shared) = sample();
        let mut built_in =
            DeletePriceSourcePresenter::new(shared.clone(), COINGECKO, DialogKeys::default())
                .unwrap();
        assert_eq!(send(&mut built_in, typed("CoinGecko")), []);
        assert_eq!(
            built_in.view_model().refusal.as_deref(),
            Some("A built-in price source can't be deleted.")
        );

        let source = AddPriceSource {
            name: "Broker".into(),
            endpoint: crate::built_in(COINGECKO).unwrap().endpoint.clone(),
            updates: Updates::Daily,
        }
        .run(&mut ports.borrow_mut().price_sources);
        let mut gone =
            DeletePriceSourcePresenter::new(shared, source.id, DialogKeys::default()).unwrap();
        ports.borrow_mut().price_sources.records.clear();
        send(&mut gone, typed("Broker"));
        assert_eq!(
            gone.view_model().refusal.as_deref(),
            Some("That price source was removed while the dialog was open.")
        );
    }

    #[test]
    fn its_text_field_is_the_typed_back_name_as_typed() {
        let (_, shared) = sample();
        let mut dialog =
            DeletePriceSourcePresenter::new(shared, COINGECKO, DialogKeys::default()).unwrap();

        let field = dialog.text_field().expect("the typed-back name is focused");
        assert_eq!(field.label, "Type CoinGecko to confirm");
        assert!(field.focused);
        send(
            &mut dialog,
            lib_viper::typed("Coin")
                .map(|edit| DeletePriceSourceEvent::Input(DialogInput::Text(edit)))
                .collect(),
        );
        assert_eq!(
            dialog.text_field().map(|field| field.text).as_deref(),
            Some("Coin")
        );
    }

    #[test]
    fn deleting_takes_no_field_keys() {
        let (_, shared) = sample();
        let view = DeletePriceSourcePresenter::new(shared, COINGECKO, DialogKeys::default())
            .unwrap()
            .view_model();

        assert_eq!(hints(&view.frame), pairs(&[("back", "cancel")]));
    }

    #[test]
    fn dialog_input_types_the_name_back_and_select_deletes() {
        let (ports, shared) = sample();
        let source = AddPriceSource {
            name: "Fx".into(),
            endpoint: crate::built_in(COINGECKO).unwrap().endpoint.clone(),
            updates: Updates::Daily,
        }
        .run(&mut ports.borrow_mut().price_sources);
        let mut dialog =
            DeletePriceSourcePresenter::new(shared, source.id, DialogKeys::default()).unwrap();
        let mut events: Vec<_> = "Fxx"
            .chars()
            .map(|ch| DeletePriceSourceEvent::Input(DialogInput::Text(TextEdit::Insert(ch))))
            .collect();
        events.push(DeletePriceSourceEvent::Input(DialogInput::Select));
        assert_eq!(send(&mut dialog, events), [], "Fxx is not the name");

        let calls = send(
            &mut dialog,
            vec![
                DeletePriceSourceEvent::Input(DialogInput::Text(TextEdit::Backspace)),
                DeletePriceSourceEvent::Input(DialogInput::Select),
            ],
        );
        assert_eq!(
            calls,
            [RouterCall::CloseDialog(Some(UnitsOutcome::SourceDeleted {
                name: "Fx".into(),
                moved: 0,
            }))]
        );
    }

    #[test]
    fn a_pasted_name_turns_delete_on_and_a_near_miss_or_a_replaced_selection_does_not() {
        let (ports, shared) = sample();
        let source = AddPriceSource {
            name: "Broker".into(),
            endpoint: crate::built_in(COINGECKO).unwrap().endpoint.clone(),
            updates: Updates::Daily,
        }
        .run(&mut ports.borrow_mut().price_sources);
        let mut dialog =
            DeletePriceSourcePresenter::new(shared, source.id, DialogKeys::default()).unwrap();
        let text = |edit| DeletePriceSourceEvent::Input(DialogInput::Text(edit));

        send(&mut dialog, vec![text(TextEdit::Paste("broker\n".into()))]);
        assert_eq!(dialog.view_model().confirm.text, "broker");
        assert!(!dialog.can_confirm(), "capitals count");

        send(
            &mut dialog,
            vec![
                text(TextEdit::SelectAll),
                text(TextEdit::Paste(" Broker ".into())),
            ],
        );
        let view = dialog.view_model();
        assert_eq!(
            view.confirm.text, "Broker",
            "the paste replaced the selection"
        );
        assert_eq!(view.confirm.caret, 6);
        assert!(dialog.can_confirm());

        send(
            &mut dialog,
            vec![
                text(TextEdit::Left { extend: true }),
                text(TextEdit::Insert('x')),
            ],
        );
        assert_eq!(dialog.view_model().confirm.text, "Brokex");
        assert!(!dialog.can_confirm());
    }
}
