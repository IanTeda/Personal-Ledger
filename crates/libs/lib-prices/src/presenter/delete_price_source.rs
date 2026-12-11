//! The Delete price source Dialog (16z·del): the source's name typed back, and what happens to the
//! Units it prices, which keep their links and read Not on this device.

use lib_core::PriceSourceId;
use lib_viper::TypedBack;
use lib_viper::dialog::{DialogInput, DialogKeys, DialogRouter};
use lib_viper::presenter::{DialogPresenter, Presenter};
use lib_viper::view::{DialogFrame, Hint, TextFieldView, count};

use super::{PriceSourcesOutcome, linked_codes};
use crate::interactor::DeletePriceSource;
use crate::protocols::{SharedPorts, SharedPriceSources, UnitRepository};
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
    /// `1 unit will read Not on this device and keeps its last price: btc.`; `None` while no Unit
    /// uses it.
    pub fallback: Option<String>,
    pub confirm: TextFieldView,
    pub refusal: Option<String>,
    /// The status line's legend while the Dialog is open.
    pub hints: Vec<Hint>,
}

pub struct DeletePriceSourcePresenter {
    /// The Open Ledger's Units, `None` with no Ledger open.
    ports: Option<SharedPorts>,
    sources: SharedPriceSources,
    /// The file that sets the source, an Override, which refuses the delete.
    overridden_by: Option<String>,
    keys: DialogKeys,
    id: PriceSourceId,
    name: String,
    /// The Units it prices, copied when the Dialog opens.
    codes: Vec<String>,
    confirm: TypedBack,
    refusal: Option<String>,
}

impl DeletePriceSourcePresenter {
    /// The Dialog for source `id`, or `None` when it is gone. Only a Custom source can be deleted,
    /// but that is the Interactor's to refuse. `ports` are the Open Ledger's, `None` with none
    /// open: then it names no Units, and says the Units linked to it in any Ledger read Not on this
    /// device. `keys` are the Dialog keymap's chords, which its hints show.
    pub fn new(
        ports: Option<SharedPorts>,
        sources: SharedPriceSources,
        id: PriceSourceId,
        keys: DialogKeys,
    ) -> Option<Self> {
        let catalogue = sources.catalogue();
        let name = catalogue.source(id)?.name.to_string();
        let codes = ports
            .as_ref()
            .map(|ports| linked_codes(&*ports.borrow(), &catalogue, id))
            .unwrap_or_default();
        let overridden_by = catalogue
            .overridden_by(id)
            .map(|path| path.display().to_string());
        Some(Self {
            ports,
            sources,
            overridden_by,
            keys,
            id,
            confirm: TypedBack::new(name.clone()),
            name,
            codes,
            refusal: None,
        })
    }
}

impl Presenter for DeletePriceSourcePresenter {
    type Event = DeletePriceSourceEvent;
    type ViewModel = DeletePriceSourceViewModel;
    type Router<'r> = dyn DialogRouter<PriceSourcesOutcome> + 'r;

    fn handle(&mut self, event: DeletePriceSourceEvent, router: &mut Self::Router<'_>) {
        match event {
            DeletePriceSourceEvent::Input(DialogInput::Select | DialogInput::Submit) => {
                self.save(router);
            }
            DeletePriceSourceEvent::Input(input) => {
                self.confirm.input(input);
            }
            DeletePriceSourceEvent::Confirm => self.save(router),
            DeletePriceSourceEvent::Cancel => router.close(None),
        }
    }

    fn view_model(&self) -> DeletePriceSourceViewModel {
        let units = count(self.codes.len());
        DeletePriceSourceViewModel {
            frame: DialogFrame {
                title: msg::prices_price_source_delete_title(&self.name),
                submit: msg::prices_price_source_delete_submit(),
                can_confirm: self.confirms(),
                destructive: true,
                hints: vec![super::cancel_hint()],
            },
            hints: super::status_legend(&self.keys, &[super::cancel_hint()]),
            warning: if self.ports.is_some() {
                msg::prices_price_source_delete_warning(units)
            } else {
                msg::prices_price_source_delete_no_ledger()
            },
            fallback: (!self.codes.is_empty())
                .then(|| msg::prices_price_source_delete_fallback(units, &self.codes.join(", "))),
            confirm: self.confirm_view(),
            refusal: self.refusal.clone(),
        }
    }
}

impl DialogPresenter for DeletePriceSourcePresenter {
    type Outcome = PriceSourcesOutcome;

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
        self.confirm
            .view(msg::prices_price_source_delete_confirm_label(&self.name))
    }

    /// The typed or pasted name must match exactly, case and all, as Delete unit's code does.
    fn confirms(&self) -> bool {
        self.confirm.matches()
    }

    fn save(&mut self, router: &mut dyn DialogRouter<PriceSourcesOutcome>) {
        if !self.confirms() {
            return;
        }
        // Its key goes with its section; no Ledger is touched.
        let deleted = match &self.ports {
            Some(ports) => DeletePriceSource(self.id).run(&*self.sources, ports.borrow().units()),
            None => DeletePriceSource(self.id).run(&*self.sources, &NoUnits),
        };
        self.refusal = match deleted {
            Ok(deleted) => {
                router.close(Some(PriceSourcesOutcome::SourceDeleted {
                    name: deleted.source.name,
                    stranded: deleted.stranded,
                }));
                None
            }
            Err(Error::DeleteBuiltIn) => Some(msg::prices_refusal_built_in_delete()),
            Err(Error::PriceSourceGone) => Some(lib_units::msg::units_refusal_price_source_gone()),
            Err(Error::SourceOverridden) => Some(msg::prices_refusal_source_overridden(
                self.overridden_by.as_deref().unwrap_or_default(),
            )),
            Err(Error::SourcesFileRefused) => Some(msg::prices_refusal_sources_file_refused()),
            Err(Error::NoSourcesFile) => Some(msg::prices_refusal_no_sources_file()),
            Err(Error::SourcesNotWritten) => Some(msg::prices_refusal_sources_not_written()),
            Err(refusal) => {
                debug_assert!(false, "DeletePriceSource doesn't return {refusal:?}");
                Some(lib_units::msg::units_refusal_price_source_gone())
            }
        };
    }
}

/// The Units with no Ledger open: none, so a delete strands none here.
struct NoUnits;

impl UnitRepository for NoUnits {
    fn units(&self) -> Vec<crate::UnitRow> {
        Vec::new()
    }

    fn upsert_unit(&mut self, _unit: crate::UnitRow) {}

    fn delete_unit(&mut self, _id: lib_core::UnitId) {}
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{hints, pairs, sourced};
    use super::*;
    use crate::fake::{RecordingRouter, RouterCall};
    use crate::interactor::AddPriceSource;
    use crate::{COINGECKO, Updates};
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
        lib_viper::retyped(name)
            .map(|edit| DeletePriceSourceEvent::Input(DialogInput::Text(edit)))
            .chain([DeletePriceSourceEvent::Confirm])
            .collect()
    }

    #[test]
    fn with_no_ledger_open_it_names_no_units_and_deletes_stranding_none_here() {
        let (_ports, _shared, sources) = sourced();
        let source = AddPriceSource {
            note: None,
            name: "Broker".into(),
            endpoint: Some(crate::built_in(COINGECKO).unwrap().endpoint.clone()),
            updates: Updates::Daily,
        }
        .run(&*sources)
        .unwrap();
        let mut dialog = DeletePriceSourcePresenter::new(
            None,
            sources.clone(),
            source.id,
            DialogKeys::default(),
        )
        .unwrap();

        let view = dialog.view_model();
        assert_eq!(
            view.warning,
            "Units linked to it in any Ledger will read Not on this device until you add it again."
        );
        assert_eq!(view.fallback, None, "no reference box");

        let calls = send(&mut dialog, typed("Broker"));
        assert_eq!(
            calls,
            [RouterCall::CloseDialog(Some(
                PriceSourcesOutcome::SourceDeleted {
                    name: "Broker".into(),
                    stranded: 0,
                }
            ))]
        );
        assert!(sources.catalogue().source(source.id).is_none());
    }

    #[test]
    fn deleting_a_custom_source_leaves_its_units_links_and_closes_with_the_count() {
        let (ports, shared, sources) = sourced();
        let source = AddPriceSource {
            note: None,
            name: "Broker".into(),
            endpoint: Some(crate::built_in(COINGECKO).unwrap().endpoint.clone()),
            updates: Updates::Daily,
        }
        .run(&*sources)
        .unwrap();
        ports.borrow_mut().units.units[1]
            .link
            .as_mut()
            .expect("the unit has a link")
            .source = source.name.clone();
        sources.put_key(source.id, "k3y");
        let mut dialog = DeletePriceSourcePresenter::new(
            Some(shared),
            sources.clone(),
            source.id,
            DialogKeys::default(),
        )
        .unwrap();
        let view = dialog.view_model();
        assert_eq!(view.frame.title, "Delete price source — Broker");
        assert_eq!(view.warning, "This price source values 1 unit.");
        assert_eq!(
            view.fallback.as_deref(),
            Some(
                "1 unit in the open ledger will read Not on this device and keeps its last price: BTC."
            )
        );

        assert_eq!(
            send(&mut dialog, typed("broker")),
            [],
            "the match is case-sensitive"
        );
        let calls = send(&mut dialog, typed("Broker"));

        assert_eq!(
            calls,
            [RouterCall::CloseDialog(Some(
                PriceSourcesOutcome::SourceDeleted {
                    name: "Broker".into(),
                    stranded: 1,
                }
            ))]
        );
        assert_eq!(
            ports.borrow().units.units[1]
                .link
                .as_ref()
                .map(|link| link.source.as_str()),
            Some("Broker"),
            "its Units keep their links, which read Not on this device"
        );
        assert!(sources.exposed().is_empty(), "its key goes with it");
    }

    #[test]
    fn a_built_in_or_a_gone_source_is_refused_as_text() {
        let (_ports, shared, sources) = sourced();
        let mut built_in = DeletePriceSourcePresenter::new(
            Some(shared.clone()),
            sources.clone(),
            COINGECKO,
            DialogKeys::default(),
        )
        .unwrap();
        assert_eq!(send(&mut built_in, typed("CoinGecko")), []);
        assert_eq!(
            built_in.view_model().refusal.as_deref(),
            Some("A built-in price source can't be deleted.")
        );

        let source = AddPriceSource {
            note: None,
            name: "Broker".into(),
            endpoint: Some(crate::built_in(COINGECKO).unwrap().endpoint.clone()),
            updates: Updates::Daily,
        }
        .run(&*sources)
        .unwrap();
        let mut gone = DeletePriceSourcePresenter::new(
            Some(shared),
            sources.clone(),
            source.id,
            DialogKeys::default(),
        )
        .unwrap();
        sources.device.borrow_mut().sources.clear();
        send(&mut gone, typed("Broker"));
        assert_eq!(
            gone.view_model().refusal.as_deref(),
            Some("That price source was removed while the dialog was open.")
        );
    }

    #[test]
    fn its_text_field_is_the_typed_back_name_as_typed() {
        let (_, shared, sources) = sourced();
        let mut dialog = DeletePriceSourcePresenter::new(
            Some(shared),
            sources.clone(),
            COINGECKO,
            DialogKeys::default(),
        )
        .unwrap();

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
        let (_, shared, sources) = sourced();
        let view = DeletePriceSourcePresenter::new(
            Some(shared),
            sources.clone(),
            COINGECKO,
            DialogKeys::default(),
        )
        .unwrap()
        .view_model();

        assert_eq!(hints(&view.frame), pairs(&[("back", "cancel")]));
    }

    #[test]
    fn dialog_input_types_the_name_back_and_select_deletes() {
        let (_ports, shared, sources) = sourced();
        let source = AddPriceSource {
            note: None,
            name: "Fx".into(),
            endpoint: Some(crate::built_in(COINGECKO).unwrap().endpoint.clone()),
            updates: Updates::Daily,
        }
        .run(&*sources)
        .unwrap();
        let mut dialog = DeletePriceSourcePresenter::new(
            Some(shared),
            sources.clone(),
            source.id,
            DialogKeys::default(),
        )
        .unwrap();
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
            [RouterCall::CloseDialog(Some(
                PriceSourcesOutcome::SourceDeleted {
                    name: "Fx".into(),
                    stranded: 0,
                }
            ))]
        );
    }

    #[test]
    fn a_pasted_name_turns_delete_on_and_a_near_miss_or_a_replaced_selection_does_not() {
        let (_ports, shared, sources) = sourced();
        let source = AddPriceSource {
            note: None,
            name: "Broker".into(),
            endpoint: Some(crate::built_in(COINGECKO).unwrap().endpoint.clone()),
            updates: Updates::Daily,
        }
        .run(&*sources)
        .unwrap();
        let mut dialog = DeletePriceSourcePresenter::new(
            Some(shared),
            sources.clone(),
            source.id,
            DialogKeys::default(),
        )
        .unwrap();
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
