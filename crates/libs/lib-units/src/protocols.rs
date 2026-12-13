//! The ports the Units Interactors reach storage through. They are synchronous (ADR-0046): an
//! adapter serves reads from memory and queues each write, so a write never fails here; a failed
//! save is the adapter's to report. `fake` implements them in memory.
//!
//! The Presenters reach the ports together, through [`UnitsPorts`], and ask for navigation through
//! [`UnitsRouter`], which each Client implements.

use std::cell::RefCell;
use std::rc::Rc;

use lib_core::{AccountType, Date, Money, Timestamp, UnitId};
use lib_toast::Notify;

use crate::{
    FetchFacts, FineState, Grain, PriceLink, PricingSource, PricingState, PricingStatus, UnitRow,
};

/// The Units on the Ledger.
pub trait UnitRepository {
    /// Every Unit, in no particular order.
    fn units(&self) -> Vec<UnitRow>;

    /// How many Units there are. A store answers it from its row count; the default clones every
    /// row to count them, so a store that holds the rows overrides it.
    fn unit_count(&self) -> usize {
        self.units().len()
    }

    /// The Unit `id`. The default clones every row to find it, so a store that holds the rows
    /// overrides it.
    fn unit(&self, id: UnitId) -> Option<UnitRow> {
        self.units().into_iter().find(|unit| unit.id == id)
    }

    /// Writes `unit`, replacing the row with its id or adding it.
    fn upsert_unit(&mut self, unit: UnitRow);

    fn delete_unit(&mut self, id: UnitId);
}

/// Which Unit is the base: what new Accounts default to and what the net worth is figured in.
pub trait BaseUnitRepository {
    fn base_unit(&self) -> UnitId;

    fn set_base_unit(&mut self, id: UnitId);
}

/// How many rows in other domains name a Unit. A read port, so `lib-units` needn't depend on the
/// Accounts, Bills or Budgets crates to refuse deleting a Unit in use.
pub trait UnitUsage {
    fn unit_usage(&self, id: UnitId) -> UnitUse;
}

/// The Accounts held in a Unit, for the detail pane's ACCOUNTS group and its Used by count. A read
/// port, so `lib-units` needn't depend on the Accounts crate.
pub trait UnitHoldings {
    /// The Accounts whose Unit is `id`, in the Ledger's order.
    fn unit_holdings(&self, id: UnitId) -> Vec<Holding>;
}

/// When the Accounts held in a Unit were opened: how far back its history backfills (ADR-0043's
/// backfill amendment). A read port, so `lib-units` needn't depend on the Accounts crate.
pub trait UnitOpenings {
    /// The earliest Opened date of the Accounts whose Unit is `id`, deactivated ones included;
    /// `None` when no Account counts in it.
    fn earliest_opened(&self, id: UnitId) -> Option<Date>;
}

/// One Account held in a Unit, as the Units page shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Holding {
    pub name: String,
    pub kind: AccountType,
    pub balance: Money,
    pub transactions: u32,
}

/// How many rows name a Unit, carried by the delete refusal so a Dialog can say why and offer
/// Deactivate instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UnitUse {
    pub accounts: usize,
    pub bill_plans: usize,
    pub budgets: usize,
    pub locations: usize,
    /// Institutions naming the Unit as their Usual unit.
    pub institutions: usize,
}

impl UnitUse {
    pub fn is_used(self) -> bool {
        self.accounts + self.bill_plans + self.budgets + self.locations + self.institutions > 0
    }
}

/// One usage for every Unit: the usage a caller read for the one Unit it writes, copied out so no
/// borrow of the store it came from is held across the write, or none for a write that reads none.
impl UnitUsage for UnitUse {
    fn unit_usage(&self, _id: UnitId) -> UnitUse {
        *self
    }
}

/// Every Units port, as one value the Presenters share. An Interactor writes through several ports
/// at once, so [`Self::split_mut`] lends them out together rather than one `&mut` at a time.
pub trait UnitsPorts {
    fn units(&self) -> &dyn UnitRepository;

    fn base_unit(&self) -> &dyn BaseUnitRepository;

    fn usage(&self) -> &dyn UnitUsage;

    fn holdings(&self) -> &dyn UnitHoldings;

    fn openings(&self) -> &dyn UnitOpenings;

    fn split_mut(&mut self) -> PortsMut<'_>;
}

/// The ports borrowed together for one Interactor call.
pub struct PortsMut<'a> {
    pub units: &'a mut dyn UnitRepository,
    pub base_unit: &'a mut dyn BaseUnitRepository,
    pub usage: &'a dyn UnitUsage,
}

/// The ports as the page and its Dialogs hold them: one set, shared, so a Unit a Dialog adds is in
/// the page's table as soon as the Dialog closes. Single-threaded, as both Clients' UI threads are.
pub type SharedPorts = Rc<RefCell<dyn UnitsPorts>>;

/// What a Dialog did to a Unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitChange {
    /// Added or edited.
    Saved,
    Deleted,
    Deactivated,
    Reactivated,
    BaseSet,
}

/// What a confirmed Units Dialog did, handed to the page when the Dialog closes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnitsOutcome {
    /// What a Dialog did to the Unit `code`.
    Unit { change: UnitChange, code: String },
    /// A price was set by hand for the Unit `code`, in the week starting `week`.
    PriceSet { code: String, week: Date },
}

/// A Units Dialog, as the page asks the Router to open it and as its view model names the one
/// open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitsDialog {
    AddUnit,
    EditUnit(UnitId),
    DeleteUnit(UnitId),
    /// With the Unit the palette named chosen, else the base Unit, which the Dialog opens on.
    SetBaseUnit(Option<UnitId>),
    SetPrice(UnitId),
}

/// Navigation out of the Units Presenters, implemented by each Client. The Client passes it into
/// each `handle` call rather than the Presenter holding it, since the Desktop can only open a
/// Dialog with the gpui context that call runs in. A Toast or status-line message goes to the
/// Shell through [`Notify`] (ADR-0048).
///
/// A Unit's pricing actions leave the page here, as Bills hands off Pay (ADR-0077's amendment
/// "what lib-units sees of pricing"): the Units page asks, and the Client answers over
/// `lib-prices`, whose Price Sources the Desktop hosts on their own Settings page.
pub trait UnitsRouter: Notify {
    /// Builds `dialog`'s Presenter on the shared ports and hosts its View. Returns whether it
    /// opened: a Dialog on a row removed since it was asked for has no Presenter to build.
    fn open_dialog(&mut self, dialog: UnitsDialog) -> bool;
    /// `f` on a Unit whose source fetches: asks that source for the Unit's price now.
    fn fetch_unit(&mut self, unit: UnitId);
    /// The palette's `units fetch-all`: every fetching source's Units, one round per source.
    fn fetch_all(&mut self);
    /// `t` on a Unit with a Price Source: tests its link on its source, writing nothing.
    fn test_link(&mut self, unit: UnitId);
    /// `p` or Add price source… on a Unit whose link names a source this device lacks: the Add
    /// price source Dialog with that name filled in, the Unit fetched once it is saved.
    fn add_linked_source(&mut self, unit: UnitId);
    /// `o` or the pane's Open source on a Unit with no source or on a source this device has:
    /// that source, shown where the Client lists the Price Sources, with it selected.
    fn open_source(&mut self, unit: UnitId);
    /// The pane's Add price source on a Unit with no source: `lib-prices`' Add price source
    /// Dialog, whose save lands on the Price Sources table.
    fn add_source(&mut self);
}

/// What the Units Presenters show of pricing (ADR-0077's amendment "what lib-units sees of
/// pricing"): the sources on this device, a Unit's fetch and backfill on this Client, its Daily
/// and Hourly Prices, and whether this Client fetches at all. `lib-prices` implements it, over a
/// Ledger's fetching or, with no price feed, over the device's sources alone, where nothing
/// fetches. Every Units Presenter that shows pricing takes it, never optional.
pub trait UnitPricing {
    /// Every source on this device, sorted by name.
    fn sources(&self) -> Vec<PricingSource>;

    /// The source `link` names, or `None` when this device lacks it: the Unit reads Not on this
    /// device.
    fn linked(&self, link: &PriceLink) -> Option<PricingSource> {
        crate::entity::pricing::find_linked(&self.sources(), link)
    }

    /// How `unit` is priced on this device, its link resolved once.
    fn state(&self, unit: &UnitRow) -> PricingState {
        PricingState::resolve(unit, |link| self.linked(link))
    }

    /// `unit`'s status, with `base` the base Unit at `now`: its state, the actions it offers,
    /// whether it is Out of date and how its fetching went, resolved once. The caller passes
    /// `base` and `now`, so an adapter holds no Clock.
    fn status(&self, unit: &UnitRow, base: UnitId, now: Timestamp) -> PricingStatus {
        PricingStatus::resolve(unit, base, now, self.state(unit), || {
            self.fetch_facts(unit, base)
        })
    }

    /// What this Client knows of `unit`'s fetching, with `base` the base Unit: whether it can be
    /// fetched, and its fetch and backfill. Read only by [`Self::status`], and only for a fetched
    /// Unit that isn't the base.
    fn fetch_facts(&self, unit: &UnitRow, base: UnitId) -> FetchFacts;

    /// What the Unit prices view has of `unit`'s prices at the finer `grain` in the window
    /// `range`, its first and last days.
    fn fine_prices(&self, unit: &UnitRow, grain: Grain, range: (Date, Date)) -> FineState;

    /// Asks `unit`'s source for its prices at the finer `grain` in the window `range`; nothing with
    /// no fetching.
    fn ask_fine(&self, unit: UnitId, grain: Grain, range: (Date, Date));

    /// Whether this Client fetches: with no price feed nothing does, and `f`, `z`, `t` and the
    /// pane's fetch buttons are offered nowhere.
    fn fetches(&self) -> bool;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_unit_use_answers_itself_for_every_unit() {
        let uses = UnitUse {
            accounts: 2,
            ..UnitUse::default()
        };

        assert_eq!(uses.unit_usage(UnitId::SEED_BTC), uses);
        assert_eq!(uses.unit_usage(UnitId::new()), uses);
        assert!(!UnitUse::default().unit_usage(UnitId::SEED_AUD).is_used());
    }

    #[test]
    fn a_units_pricing_state_reads_its_link_once_through_the_port() {
        use crate::fake::{FakeUnitPricing, custom_source, request_less_source};
        use crate::{Precision, PricingState};
        use lib_core::UnitKind;

        let pricing = FakeUnitPricing::holding(vec![
            request_less_source("Ledger book"),
            custom_source("My broker", "https://broker.example"),
        ]);
        let unit = |source: Option<&str>| {
            UnitRow::new(
                "XYZ".into(),
                "Xyz".into(),
                UnitKind::Equity,
                Precision::of_kind(UnitKind::Equity),
                UnitId::SEED_AUD,
                source.map(|source| PriceLink {
                    source: source.to_string(),
                    symbol: "XYZ".to_string(),
                }),
            )
        };

        assert_eq!(pricing.state(&unit(None)), PricingState::NoSource);
        assert_eq!(
            pricing.state(&unit(Some("Gone broker"))),
            PricingState::NotOnDevice
        );
        let by_hand = pricing.state(&unit(Some("ledger BOOK")));
        assert!(matches!(&by_hand, PricingState::ByHand(source) if source.name == "Ledger book"));
        assert!(by_hand.priced_by_hand());
        let fetched = pricing.state(&unit(Some("My broker")));
        assert!(matches!(&fetched, PricingState::Fetched(source) if source.name == "My broker"));
        assert!(!fetched.priced_by_hand());
        assert!(PricingState::NoSource.priced_by_hand());
        assert!(!PricingState::NotOnDevice.priced_by_hand());
        assert!(PricingState::NotOnDevice.not_on_device());
        assert_eq!(PricingState::NoSource.source(), None);
    }
}
