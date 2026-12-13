//! In-memory ports and the sample seed, for tests and UI-first work. Each holds its rows in a plain
//! field so a test can set up or read state directly. [`RecordingRouter`] is a Router that only
//! records what it was asked, and [`FakeUnitPricing`] answers what the Units Presenters show of
//! pricing from what a test sets.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use lib_core::{Date, PriceSourceId, Timestamp, UnitId, UnitKind};
use lib_toast::{Notice, Notify};
use lib_viper::dialog::DialogRouter;

#[cfg(test)]
use crate::Precision;
use crate::protocols::{
    PortsMut, SharedPorts, UnitPricing, UnitsDialog, UnitsOutcome, UnitsPorts, UnitsRouter,
};
use crate::{
    BaseUnitRepository, FetchFacts, FineState, Grain, Holding, PriceLink, PricingSource,
    UnitBackfill, UnitFetch, UnitHoldings, UnitOpenings, UnitRepository, UnitRow, UnitUsage,
    UnitUse, Updates, sample_units,
};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InMemoryUnits {
    pub units: Vec<UnitRow>,
}

impl UnitRepository for InMemoryUnits {
    fn units(&self) -> Vec<UnitRow> {
        self.units.clone()
    }

    fn unit(&self, id: UnitId) -> Option<UnitRow> {
        self.units.iter().find(|unit| unit.id == id).cloned()
    }

    fn upsert_unit(&mut self, unit: UnitRow) {
        match self.units.iter_mut().find(|row| row.id == unit.id) {
            Some(row) => *row = unit,
            None => self.units.push(unit),
        }
    }

    fn delete_unit(&mut self, id: UnitId) {
        self.units.retain(|row| row.id != id);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InMemoryBaseUnit(pub UnitId);

impl BaseUnitRepository for InMemoryBaseUnit {
    fn base_unit(&self) -> UnitId {
        self.0
    }

    fn set_base_unit(&mut self, id: UnitId) {
        self.0 = id;
    }
}

/// Usage counts a test sets per Unit; a Unit not listed is unused.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InMemoryUnitUsage {
    pub uses: HashMap<UnitId, UnitUse>,
}

impl UnitUsage for InMemoryUnitUsage {
    fn unit_usage(&self, id: UnitId) -> UnitUse {
        self.uses.get(&id).copied().unwrap_or_default()
    }
}

/// Holdings a test sets per Unit; a Unit not listed is held by no Account.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InMemoryHoldings {
    pub by_unit: HashMap<UnitId, Vec<Holding>>,
}

impl UnitHoldings for InMemoryHoldings {
    fn unit_holdings(&self, id: UnitId) -> Vec<Holding> {
        self.by_unit.get(&id).cloned().unwrap_or_default()
    }
}

/// The earliest Opened date a test sets per Unit; a Unit not listed is held by no Account.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InMemoryOpenings {
    pub by_unit: HashMap<UnitId, Date>,
}

impl UnitOpenings for InMemoryOpenings {
    fn earliest_opened(&self, id: UnitId) -> Option<Date> {
        self.by_unit.get(&id).copied()
    }
}

/// Every Units port in memory, together, so a test can hand an Interactor the ones it takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InMemoryPorts {
    pub units: InMemoryUnits,
    pub base_unit: InMemoryBaseUnit,
    pub usage: InMemoryUnitUsage,
    pub holdings: InMemoryHoldings,
    pub openings: InMemoryOpenings,
}

impl InMemoryPorts {
    /// The sample seed: the Sample Ledger's Units (see [`sample_units`]) with aud as the base and
    /// nothing using any Unit. Ids match `lib-database`'s joined Sample Ledger, so its Accounts,
    /// Bill Plans and Budgets still resolve their Units. What they show of pricing is apart, in
    /// [`FakeUnitPricing`].
    pub fn sample(now: Timestamp) -> Self {
        Self {
            units: InMemoryUnits {
                units: sample_units(now),
            },
            base_unit: InMemoryBaseUnit(UnitId::SEED_AUD),
            usage: InMemoryUnitUsage::default(),
            holdings: InMemoryHoldings::default(),
            openings: InMemoryOpenings::default(),
        }
    }
}

impl InMemoryPorts {
    /// Links the stored `unit` to `source` and `symbol`, as a Unit's link is set once it is priced
    /// from a source. Panics if the Unit isn't stored, which is a test's own mistake.
    #[expect(
        clippy::expect_used,
        reason = "a test links only a Unit it has stored, so a missing one is the test's own mistake"
    )]
    pub fn link(&mut self, unit: UnitId, source: &str, symbol: &str) {
        let row = self
            .units
            .units
            .iter_mut()
            .find(|row| row.id == unit)
            .expect("the Unit is stored");
        row.link = Some(PriceLink {
            source: source.into(),
            symbol: symbol.into(),
        });
    }

    /// These ports as the Presenters share them, with the handle a test keeps to read them back.
    pub fn shared(self) -> (Rc<RefCell<Self>>, SharedPorts) {
        let ports = Rc::new(RefCell::new(self));
        let shared: SharedPorts = ports.clone();
        (ports, shared)
    }
}

impl UnitsPorts for InMemoryPorts {
    fn units(&self) -> &dyn UnitRepository {
        &self.units
    }

    fn base_unit(&self) -> &dyn BaseUnitRepository {
        &self.base_unit
    }

    fn usage(&self) -> &dyn UnitUsage {
        &self.usage
    }

    fn holdings(&self) -> &dyn UnitHoldings {
        &self.holdings
    }

    fn openings(&self) -> &dyn UnitOpenings {
        &self.openings
    }

    fn split_mut(&mut self) -> PortsMut<'_> {
        PortsMut {
            units: &mut self.units,
            base_unit: &mut self.base_unit,
            usage: &self.usage,
        }
    }
}

/// One request a Presenter made of its Router.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RouterCall {
    OpenDialog(UnitsDialog),
    CloseDialog(Option<UnitsOutcome>),
    Notice(Notice),
    FetchUnit(UnitId),
    FetchAll,
    TestLink(UnitId),
    AddLinkedSource(UnitId),
    OpenSource(UnitId),
    AddSource,
}

/// A Router that does nothing but record each call, in order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecordingRouter {
    pub calls: Vec<RouterCall>,
}

impl RecordingRouter {
    /// The calls made since the last `take`.
    pub fn take(&mut self) -> Vec<RouterCall> {
        std::mem::take(&mut self.calls)
    }
}

impl UnitsRouter for RecordingRouter {
    /// Always opens: the recording Router builds no Presenter that could fail.
    fn open_dialog(&mut self, dialog: UnitsDialog) -> bool {
        self.calls.push(RouterCall::OpenDialog(dialog));
        true
    }

    fn fetch_unit(&mut self, unit: UnitId) {
        self.calls.push(RouterCall::FetchUnit(unit));
    }

    fn fetch_all(&mut self) {
        self.calls.push(RouterCall::FetchAll);
    }

    fn test_link(&mut self, unit: UnitId) {
        self.calls.push(RouterCall::TestLink(unit));
    }

    fn add_linked_source(&mut self, unit: UnitId) {
        self.calls.push(RouterCall::AddLinkedSource(unit));
    }

    fn open_source(&mut self, unit: UnitId) {
        self.calls.push(RouterCall::OpenSource(unit));
    }

    fn add_source(&mut self) {
        self.calls.push(RouterCall::AddSource);
    }
}

impl DialogRouter<UnitsOutcome> for RecordingRouter {
    fn close(&mut self, outcome: Option<UnitsOutcome>) {
        self.calls.push(RouterCall::CloseDialog(outcome));
    }
}

impl Notify for RecordingRouter {
    fn notify(&mut self, notice: Notice) {
        self.calls.push(RouterCall::Notice(notice));
    }
}

/// One finer prices ask: the Unit, the grain and the window's first and last days.
pub type FineAsk = (UnitId, Grain, (Date, Date));

/// What the Units Presenters show of pricing, as a test sets it: the device's sources (the three
/// built-ins unless a test changes them), whether this Client fetches (not
/// unless [`Self::fetching`]), each Unit's fetch and backfill and the finer prices shown. It
/// records each finer prices ask. `lib-prices` keeps its built-ins in step with [`sample_sources`].
#[derive(Debug, Default)]
pub struct FakeUnitPricing {
    sources: RefCell<Option<Vec<PricingSource>>>,
    fetches: Cell<bool>,
    fetch: RefCell<HashMap<UnitId, UnitFetch>>,
    backfill: RefCell<HashMap<UnitId, UnitBackfill>>,
    fine: RefCell<HashMap<(UnitId, Grain, Date), FineState>>,
    fine_asks: RefCell<Vec<FineAsk>>,
    fetch_asks: RefCell<Vec<UnitId>>,
}

impl FakeUnitPricing {
    /// The fake on `sources` alone.
    pub fn holding(sources: Vec<PricingSource>) -> Self {
        let fake = Self::default();
        fake.set_sources(sources);
        fake
    }

    /// The fake fetching, as a Client with a price feed does.
    #[must_use]
    pub fn fetching(self) -> Self {
        self.fetches.set(true);
        self
    }

    /// The fake as the Presenters share it, with the handle a test keeps to set it.
    pub fn shared(self) -> (Rc<Self>, Rc<dyn UnitPricing>) {
        let fake = Rc::new(self);
        let shared: Rc<dyn UnitPricing> = fake.clone();
        (fake, shared)
    }

    pub fn set_sources(&self, sources: Vec<PricingSource>) {
        *self.sources.borrow_mut() = Some(sources);
    }

    /// Adds `source` to the device's sources.
    pub fn add_source(&self, source: PricingSource) {
        let mut sources = self.sources();
        sources.push(source);
        sources.sort_by_cached_key(|source| source.name.to_lowercase());
        self.set_sources(sources);
    }

    /// Removes the source a link names by `key`, as deleting it from the device does.
    pub fn remove_source(&self, key: &str) {
        let sources = self
            .sources()
            .into_iter()
            .filter(|source| !source.is_named_by(key))
            .collect();
        self.set_sources(sources);
    }

    pub fn set_fetches(&self, fetches: bool) {
        self.fetches.set(fetches);
    }

    pub fn set_fetch(&self, unit: UnitId, fetch: UnitFetch) {
        self.fetch.borrow_mut().insert(unit, fetch);
    }

    pub fn set_backfill(&self, unit: UnitId, backfill: UnitBackfill) {
        self.backfill.borrow_mut().insert(unit, backfill);
    }

    /// What `unit`'s `grain` window starting `first` shows.
    pub fn set_fine(&self, unit: UnitId, grain: Grain, first: Date, state: FineState) {
        self.fine.borrow_mut().insert((unit, grain, first), state);
    }

    /// Every finer prices ask, in order.
    pub fn fine_asks(&self) -> Vec<FineAsk> {
        self.fine_asks.borrow().clone()
    }

    /// The Unit of every `fetch_facts` call, in order.
    pub fn fetch_asks(&self) -> Vec<UnitId> {
        self.fetch_asks.borrow().clone()
    }
}

impl UnitPricing for FakeUnitPricing {
    fn sources(&self) -> Vec<PricingSource> {
        self.sources.borrow().clone().unwrap_or_else(sample_sources)
    }

    /// Fetchable as `lib-prices`' rule says: on a source with a request, active, not the base
    /// Unit, and this Client fetching.
    fn fetch_facts(&self, unit: &UnitRow, base: UnitId) -> FetchFacts {
        self.fetch_asks.borrow_mut().push(unit.id);
        FetchFacts {
            fetchable: self.fetches()
                && unit.is_active
                && unit.id != base
                && self.state(unit).fetched().is_some(),
            fetch: self
                .fetch
                .borrow()
                .get(&unit.id)
                .cloned()
                .unwrap_or_default(),
            backfill: self
                .backfill
                .borrow()
                .get(&unit.id)
                .cloned()
                .unwrap_or_default(),
        }
    }

    fn fine_prices(&self, unit: &UnitRow, grain: Grain, (first, _): (Date, Date)) -> FineState {
        self.fine
            .borrow()
            .get(&(unit.id, grain, first))
            .cloned()
            .unwrap_or(FineState::Unasked)
    }

    fn ask_fine(&self, unit: UnitId, grain: Grain, range: (Date, Date)) {
        self.fine_asks.borrow_mut().push((unit, grain, range));
    }

    fn fetches(&self) -> bool {
        self.fetches.get()
    }
}

/// The device's sources with nothing added: the built-ins on their defaults, in
/// name order, as `lib-prices` builds them (a test there keeps the two in step).
pub fn sample_sources() -> Vec<PricingSource> {
    let source = |id: u32, key: &str, name: &str, kinds: &[UnitKind], updates| PricingSource {
        id: PriceSourceId::seed(id),
        link_key: key.to_string(),
        name: name.to_string(),
        kinds: kinds.to_vec(),
        updates,
        grains: vec![Grain::Week],
        reach: Vec::new(),
        attribution: None,
        address: Some("https://prices.example".to_string()),
        note: None,
        has_history: false,
    };
    let coingecko = PricingSource {
        grains: vec![Grain::Week, Grain::Day, Grain::Hour],
        reach: vec![(Grain::Day, 365), (Grain::Hour, 364)],
        attribution: Some("Powered by CoinGecko".to_string()),
        address: Some("https://api.coingecko.com/api/v3".to_string()),
        note: None,
        has_history: true,
        ..source(
            1,
            "coingecko",
            "CoinGecko",
            &[UnitKind::Crypto],
            Updates::Every15Minutes,
        )
    };
    let frankfurter = PricingSource {
        grains: vec![Grain::Week, Grain::Day],
        address: Some("https://api.frankfurter.dev".to_string()),
        note: None,
        has_history: true,
        ..source(
            3,
            "frankfurter",
            "Frankfurter",
            &[UnitKind::Currency],
            Updates::Daily,
        )
    };
    let yahoo = PricingSource {
        grains: vec![Grain::Week, Grain::Day, Grain::Hour],
        reach: vec![(Grain::Hour, 700)],
        address: Some("https://query1.finance.yahoo.com".to_string()),
        note: None,
        has_history: true,
        ..source(
            2,
            "yahoo-finance",
            "Yahoo Finance",
            &[UnitKind::Equity, UnitKind::FixedIncome, UnitKind::Commodity],
            Updates::Hourly,
        )
    };
    vec![coingecko, frankfurter, yahoo]
}

/// A Custom source named `name` at `address`, with a history request, pricing every Kind.
pub fn custom_source(name: &str, address: &str) -> PricingSource {
    PricingSource {
        id: PriceSourceId::new(),
        link_key: name.to_string(),
        name: name.to_string(),
        kinds: UnitKind::all().to_vec(),
        updates: Updates::Daily,
        grains: vec![Grain::Week, Grain::Day],
        reach: Vec::new(),
        attribution: None,
        address: Some(address.to_string()),
        note: None,
        has_history: true,
    }
}

/// A Custom source named `name` with no request, priced only by hand, pricing every Kind.
pub fn request_less_source(name: &str) -> PricingSource {
    PricingSource {
        address: None,
        note: None,
        has_history: false,
        ..custom_source(name, "")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sample_seed_holds_aud_btc_and_vas_with_aud_as_base() {
        let ports = InMemoryPorts::sample(crate::presenter::test_support::now());
        let codes: Vec<_> = ports
            .units
            .units()
            .into_iter()
            .map(|unit| unit.code)
            .collect();
        assert_eq!(codes, vec!["AUD", "BTC", "VAS"]);
        assert_eq!(ports.base_unit.base_unit(), UnitId::SEED_AUD);
        assert!(!ports.usage.unit_usage(UnitId::SEED_AUD).is_used());
    }

    #[test]
    fn upserting_a_unit_replaces_the_row_with_its_id_or_appends_it() {
        let mut units = InMemoryPorts::sample(crate::presenter::test_support::now()).units;
        let mut btc = units.unit(UnitId::SEED_BTC).unwrap();
        btc.name = "Bitcoin core".into();
        units.upsert_unit(btc.clone());
        let eth = UnitRow::new(
            "ETH".into(),
            "Ethereum".into(),
            UnitKind::Crypto,
            Precision::of_kind(UnitKind::Crypto),
            UnitId::SEED_AUD,
            None,
        );
        units.upsert_unit(eth.clone());

        assert_eq!(units.units().len(), 4);
        assert_eq!(units.unit(UnitId::SEED_BTC), Some(btc));
        assert_eq!(units.unit(eth.id), Some(eth));

        units.delete_unit(UnitId::SEED_BTC);
        assert_eq!(units.unit(UnitId::SEED_BTC), None);
    }

    #[test]
    fn the_fake_pricing_answers_what_a_test_set_and_records_each_fine_ask() {
        let (fake, pricing) = FakeUnitPricing::default().fetching().shared();
        let btc = InMemoryPorts::sample(crate::presenter::test_support::now())
            .units
            .unit(UnitId::SEED_BTC)
            .expect("seeded");
        assert!(pricing.fetches());
        assert_eq!(
            pricing
                .linked(btc.link.as_ref().expect("linked"))
                .map(|source| source.name),
            Some("CoinGecko".to_string())
        );
        let now = crate::presenter::test_support::now();
        let status = |pricing: &dyn UnitPricing| pricing.status(&btc, UnitId::SEED_AUD, now);
        assert!(!status(&*pricing).fetch_asked());
        assert!(status(&*pricing).offers_fetch());

        let asked = UnitFetch {
            asked: true,
            last: None,
        };
        fake.set_fetch(UnitId::SEED_BTC, asked);
        let window = (Date::ymd(2026, 10, 15), Date::ymd(2026, 10, 21));
        pricing.ask_fine(UnitId::SEED_BTC, Grain::Hour, window);

        assert!(status(&*pricing).fetch_asked());
        assert_eq!(fake.fine_asks(), [(UnitId::SEED_BTC, Grain::Hour, window)]);
        assert_eq!(
            pricing.fine_prices(&btc, Grain::Hour, window),
            FineState::Unasked
        );
    }
}
