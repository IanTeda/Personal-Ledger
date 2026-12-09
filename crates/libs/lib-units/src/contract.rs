//! The contract every stored Units port set keeps (ADR-0046), run against both the in-memory
//! ports here and the `lib-database` adapter, so the fakes the Presenter tests use can be trusted.
//!
//! Each check is a function generic over a [`PortsFactory`]: a consumer runs it from its own test,
//! since an adapter's tests need their own set-up (a fresh database per test). Each drives the
//! Interactors, reloads as a restart would, and expects the same rows back.

use lib_core::{Date, TimeOfDay, Timestamp, UnitId};

use crate::fake::{InMemoryHoldings, InMemoryPorts, InMemoryPriceSourcesFile, InMemoryUnitUsage};
use crate::interactor::{
    AddPriceSource, AddUnit, DeactivateUnit, DeletePriceSource, DeleteUnit, EditUnit,
    RecordPriceHistory, SetBaseUnit, SetPrice,
};
use std::path::PathBuf;

use crate::protocols::{PortsMut, PriceSourcesFile, SourceLayer};
use crate::{
    COINGECKO, Endpoint, Error, Holding, KeyPlacement, Precision, PriceLink, PriceSourceAuth,
    PriceSourceRecord, UnitKind, UnitRow, UnitUsage, UnitUse, UnitsPorts, Updates, WeeklyPrice,
};

/// The instant the checks stamp the sample Units with, fixed so no check reads the wall clock.
fn sample_now() -> Timestamp {
    Timestamp::at(Date::ymd(2026, 10, 21), TimeOfDay::hms(9, 30, 0))
}

/// A stored set of the Units and base Unit ports, lent out together for one
/// Interactor call. Usage is another domain's, so the caller brings it.
pub trait StoredPorts {
    fn split_mut<'a>(&'a mut self, usage: &'a dyn UnitUsage) -> PortsMut<'a>;
}

/// Builds the ports a contract check runs on.
pub trait PortsFactory {
    type Ports: StoredPorts;

    /// Ports holding `seed`'s Units and base Unit, as if stored and loaded.
    fn create(&mut self, seed: InMemoryPorts) -> Self::Ports;

    /// Ends the Interactor calls made on `ports`, then loads a fresh set from wherever they were
    /// stored, as a restart would.
    fn reload(&mut self, ports: Self::Ports) -> Self::Ports;

    /// Ends one Interactor call made on `ports`, sending its changes to storage as an adapter's
    /// owner does after each call.
    fn commit(&mut self, ports: &mut Self::Ports);

    /// Makes every write from now on fail, as a store that refuses it would.
    fn break_writes(&mut self, ports: &mut Self::Ports);

    /// Settles the writes sent so far, then returns `ports` reloaded to the last committed rows,
    /// with the number of failures reported naming the Units domain.
    fn recover(&mut self, ports: Self::Ports) -> (Self::Ports, usize);
}

impl StoredPorts for InMemoryPorts {
    fn split_mut<'a>(&'a mut self, usage: &'a dyn UnitUsage) -> PortsMut<'a> {
        PortsMut {
            units: &mut self.units,
            base_unit: &mut self.base_unit,
            usage,
        }
    }
}

/// The in-memory ports are their own storage, so a reload hands them back as they are. It keeps
/// a copy as of the last commit, which a failed write falls back to.
#[derive(Debug, Default)]
pub struct InMemoryFactory {
    committed: Option<InMemoryPorts>,
    broken: bool,
    failures: usize,
}

impl PortsFactory for InMemoryFactory {
    type Ports = InMemoryPorts;

    fn create(&mut self, seed: InMemoryPorts) -> InMemoryPorts {
        self.committed = Some(seed.clone());
        seed
    }

    fn reload(&mut self, mut ports: InMemoryPorts) -> InMemoryPorts {
        self.commit(&mut ports);
        ports
    }

    fn commit(&mut self, ports: &mut InMemoryPorts) {
        if self.broken {
            self.failures += 1;
        } else {
            self.committed = Some(ports.clone());
        }
    }

    fn break_writes(&mut self, _ports: &mut InMemoryPorts) {
        self.broken = true;
    }

    fn recover(&mut self, _ports: InMemoryPorts) -> (InMemoryPorts, usize) {
        let committed = self.committed.clone().expect("create ran first");
        (committed, std::mem::take(&mut self.failures))
    }
}

/// Builds the ports a usage check runs on: what names a Unit and the Accounts held in it are other
/// domains' rows, so the factory books them.
pub trait UsageFactory {
    type Ports: UnitsPorts;

    /// Ports on a Ledger whose aud Accounts hold Transactions.
    fn create(&mut self) -> Self::Ports;

    /// Books one more Transaction to the Account named `account`, in this input: written to the
    /// Transactions, not yet committed.
    fn book(&mut self, ports: &mut Self::Ports, account: &str);

    /// Ends the input's writes, as a Client does once per input.
    fn commit(&mut self, ports: &mut Self::Ports);
}

/// The in-memory ports' usage is what a test sets, so a booking adds to it.
#[derive(Debug, Default)]
pub struct InMemoryUsageFactory;

impl UsageFactory for InMemoryUsageFactory {
    type Ports = InMemoryPorts;

    fn create(&mut self) -> InMemoryPorts {
        let held = |name: &str, transactions| Holding {
            name: name.into(),
            kind: lib_core::AccountType::Bank,
            balance: "0".parse().expect("an amount"),
            transactions,
        };
        let holdings = vec![held("ANZ Everyday", 2), held("Amex", 1)];
        let mut ports = InMemoryPorts::sample(sample_now());
        ports.usage.uses.insert(
            UnitId::SEED_AUD,
            UnitUse {
                accounts: holdings.len(),
                ..UnitUse::default()
            },
        );
        ports.holdings = InMemoryHoldings {
            by_unit: [(UnitId::SEED_AUD, holdings)].into(),
        };
        ports
    }

    fn book(&mut self, ports: &mut InMemoryPorts, account: &str) {
        let holding = ports
            .holdings
            .by_unit
            .values_mut()
            .flatten()
            .find(|holding| holding.name == account)
            .expect("the Account is held");
        holding.transactions += 1;
    }

    fn commit(&mut self, _ports: &mut InMemoryPorts) {}
}

/// [`UnitUsage`] counts the Accounts held in a Unit and [`crate::UnitHoldings`] the Transactions
/// booked to each, a Transaction booked earlier in the same input included before its commit
/// (#1123); a Unit nothing names has neither.
pub fn usage_counts_the_accounts_and_transactions_in_a_unit<F: UsageFactory>(factory: &mut F) {
    let mut ports = factory.create();
    let aud = UnitId::SEED_AUD;
    let before = ports.holdings().unit_holdings(aud);
    let used = ports.usage().unit_usage(aud);
    assert_eq!(used.accounts, before.len(), "one Account per holding");
    let account = before
        .iter()
        .find(|holding| holding.transactions > 0)
        .expect("an AUD Account holds Transactions")
        .name
        .clone();
    let nothing = UnitId::new();
    assert_eq!(ports.usage().unit_usage(nothing), UnitUse::default());
    assert!(ports.holdings().unit_holdings(nothing).is_empty());

    factory.book(&mut ports, &account);
    let counted = |ports: &F::Ports| {
        before
            .iter()
            .map(|was| {
                let now = ports
                    .holdings()
                    .unit_holdings(aud)
                    .into_iter()
                    .find(|holding| holding.name == was.name)
                    .expect("still held");
                (was.name.clone(), now.transactions)
            })
            .collect::<Vec<_>>()
    };
    let plus_one: Vec<_> = before
        .iter()
        .map(|was| {
            let added = u32::from(was.name == account);
            (was.name.clone(), was.transactions + added)
        })
        .collect();
    assert_eq!(counted(&ports), plus_one, "counted before the commit");
    assert_eq!(ports.usage().unit_usage(aud), used, "no Account is added");

    factory.commit(&mut ports);
    assert_eq!(counted(&ports), plus_one, "and after it");
}

/// What a port set holds, in a fixed order so two sets compare whatever order they list in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub units: Vec<UnitRow>,
    pub base_unit: UnitId,
}

pub fn snapshot(ports: &mut impl StoredPorts) -> Snapshot {
    let usage = InMemoryUnitUsage::default();
    let ports = ports.split_mut(&usage);
    let mut units = ports.units.units();
    units.sort_by_key(|unit| unit.id);
    Snapshot {
        units,
        base_unit: ports.base_unit.base_unit(),
    }
}

/// A Custom source whose key travels in a header, that sends a fixed header and that has a keyed
/// history request, so its auth, headers and history round-trip too.
fn custom_source(name: &str) -> AddPriceSource {
    AddPriceSource {
        name: name.into(),
        endpoint: Endpoint {
            address: "https://prices.example.com".into(),
            request: "/quote/{symbol}?in={quote}".into(),
            price_path: "/price".into(),
            auth: PriceSourceAuth::ApiKey {
                placement: KeyPlacement::Header,
                name: "X-Api-Key".into(),
                optional: false,
            },
            headers: vec![crate::RequestHeader {
                name: "Accept".into(),
                value: "application/json".into(),
            }]
            .into(),
            batch: None,
            history: Some(crate::HistoryRef::from(crate::HistoryEndpoint {
                request: "/history/{symbol}?from={from_unix}&to={to_unix}".into(),
                series_path: "/rates".into(),
                date_path: "".into(),
                price_path: "/{quote}".into(),
                shape: crate::SeriesShape::Keyed,
            })),
        },
        updates: Updates::Hourly,
    }
}

/// The device's Price Sources a link is checked against: none but the built-ins and Manual entry.
fn no_sources() -> InMemoryPriceSourcesFile {
    InMemoryPriceSourcesFile::default()
}

fn add_unit(
    ports: PortsMut<'_>,
    sources: &InMemoryPriceSourcesFile,
    code: &str,
    kind: UnitKind,
    link: PriceLink,
) -> UnitRow {
    AddUnit {
        id: UnitId::new(),
        code: code.into(),
        name: code.to_uppercase(),
        kind,
        precision: Precision::of_kind(kind),
        link,
        created_on: sample_now().date_utc(),
    }
    .run(ports.units, sources)
    .expect("the unit's price source exists")
}

/// Writes every kind of row through the Interactors, reloads, and gets the same rows: added,
/// edited and deactivated Units, a moved base, and a Unit linked to a Custom source by its name.
pub fn written_rows_reload_the_same<F: PortsFactory>(factory: &mut F) {
    let usage = InMemoryUnitUsage::default();
    let mut ports = factory.create(InMemoryPorts::sample(sample_now()));
    let sources = no_sources();

    let source = custom_source("Example prices")
        .run(&sources)
        .expect("no other source has the name");
    let eur = add_unit(
        ports.split_mut(&usage),
        &sources,
        "EUR",
        UnitKind::Currency,
        PriceLink {
            source: source.name.clone(),
            symbol: "EUR".into(),
            quote: UnitId::SEED_AUD,
        },
    );
    let split = ports.split_mut(&usage);
    EditUnit {
        id: UnitId::SEED_VAS,
        code: "VAS".into(),
        name: "Vanguard Australian Shares".into(),
        kind: UnitKind::Equity,
        // Off Equity's 2, so a stored Precision, not a default, is what reloads.
        precision: Precision::new(4).expect("in range"),
        link: PriceLink::manual(eur.id),
    }
    .run(split.units, &no_sources())
    .expect("VAS is on the sample");
    let split = ports.split_mut(&usage);
    DeactivateUnit(UnitId::SEED_BTC)
        .run(split.units, split.base_unit)
        .expect("BTC is not the base");
    let split = ports.split_mut(&usage);
    SetBaseUnit(eur.id)
        .run(split.units, split.base_unit)
        .expect("EUR is active");

    let before = snapshot(&mut ports);
    let mut ports = factory.reload(ports);
    assert_eq!(snapshot(&mut ports), before);
    assert_eq!(before.base_unit, eur.id);
}

/// Deleting the base Unit moves the base first, so storage that checks the base names a Unit
/// accepts the delete.
pub fn deleting_the_base_unit_with_a_move_lands_in_order<F: PortsFactory>(factory: &mut F) {
    let usage = InMemoryUnitUsage::default();
    let mut ports = factory.create(InMemoryPorts::sample(sample_now()));
    // A base nothing quotes, so the delete only has the base to move.
    let usd = add_unit(
        ports.split_mut(&usage),
        &no_sources(),
        "USD",
        UnitKind::Currency,
        PriceLink::manual(UnitId::SEED_AUD),
    );
    let split = ports.split_mut(&usage);
    SetBaseUnit(usd.id)
        .run(split.units, split.base_unit)
        .expect("USD is active");
    let mut ports = factory.reload(ports);

    let split = ports.split_mut(&usage);
    DeleteUnit {
        id: usd.id,
        new_base: Some(UnitId::SEED_AUD),
    }
    .run(split.units, split.base_unit, split.usage)
    .expect("USD is unused and AUD is active");
    let before = snapshot(&mut ports);
    let mut ports = factory.reload(ports);

    let after = snapshot(&mut ports);
    assert_eq!(after, before);
    assert_eq!(after.base_unit, UnitId::SEED_AUD);
    assert!(after.units.iter().all(|unit| unit.id != usd.id));
}

/// Deleting a Unit other Units are quoted in is refused with how many, before any write reaches
/// storage, whose foreign key would refuse it: the sample's btc and vas are quoted in aud, the base.
pub fn deleting_a_quoted_unit_is_refused_and_writes_nothing<F: PortsFactory>(factory: &mut F) {
    let usage = InMemoryUnitUsage::default();
    let mut ports = factory.create(InMemoryPorts::sample(sample_now()));
    let before = snapshot(&mut ports);

    let split = ports.split_mut(&usage);
    let refusal = DeleteUnit {
        id: UnitId::SEED_AUD,
        new_base: Some(UnitId::SEED_BTC),
    }
    .run(split.units, split.base_unit, split.usage)
    .expect_err("BTC and VAS are quoted in AUD");
    assert_eq!(refusal, Error::QuotedBy(2));
    factory.commit(&mut ports);

    assert_eq!(
        snapshot(&mut ports),
        before,
        "the refused delete wrote nothing"
    );
    let mut ports = factory.reload(ports);
    assert_eq!(snapshot(&mut ports), before);
}

/// Adding or editing a Unit quoted in a Unit that isn't on the Ledger is refused before any write
/// reaches storage, whose foreign key would refuse it; a new Unit quoted in itself is added.
pub fn a_gone_quote_unit_is_refused_and_writes_nothing<F: PortsFactory>(factory: &mut F) {
    let usage = InMemoryUnitUsage::default();
    let mut ports = factory.create(InMemoryPorts::sample(sample_now()));
    let before = snapshot(&mut ports);
    let gone = PriceLink::manual(UnitId::new());

    let split = ports.split_mut(&usage);
    let refusal = AddUnit {
        id: UnitId::new(),
        code: "ETH".into(),
        name: "ETH".into(),
        kind: UnitKind::Crypto,
        precision: Precision::of_kind(UnitKind::Crypto),
        link: gone.clone(),
        created_on: sample_now().date_utc(),
    }
    .run(split.units, &no_sources())
    .expect_err("the quote names no Unit");
    assert_eq!(refusal, Error::QuoteGone);
    factory.commit(&mut ports);

    let split = ports.split_mut(&usage);
    let refusal = EditUnit {
        id: UnitId::SEED_BTC,
        code: "BTC".into(),
        name: "BTC".into(),
        kind: UnitKind::Crypto,
        precision: Precision::of_kind(UnitKind::Crypto),
        link: gone,
    }
    .run(split.units, &no_sources())
    .expect_err("the quote names no Unit");
    assert_eq!(refusal, Error::QuoteGone);
    factory.commit(&mut ports);

    assert_eq!(
        snapshot(&mut ports),
        before,
        "the refused saves wrote nothing"
    );
    let mut ports = factory.reload(ports);
    assert_eq!(snapshot(&mut ports), before);

    let id = UnitId::new();
    let split = ports.split_mut(&usage);
    let eth = AddUnit {
        id,
        code: "ETH".into(),
        name: "ETH".into(),
        kind: UnitKind::Crypto,
        precision: Precision::of_kind(UnitKind::Crypto),
        link: PriceLink::manual(id),
        created_on: sample_now().date_utc(),
    }
    .run(split.units, &no_sources())
    .expect("a Unit may quote itself");
    factory.commit(&mut ports);
    let mut ports = factory.reload(ports);
    assert!(snapshot(&mut ports).units.contains(&eth));
}

/// Deleting a Custom source leaves its Units' links naming it, which read Not on this device, and
/// they stay so after a reload.
pub fn deleting_a_custom_source_keeps_its_units_links<F: PortsFactory>(factory: &mut F) {
    let usage = InMemoryUnitUsage::default();
    let mut ports = factory.create(InMemoryPorts::sample(sample_now()));
    let sources = no_sources();
    let source = custom_source("Doomed prices")
        .run(&sources)
        .expect("no other source has the name");
    let gold = add_unit(
        ports.split_mut(&usage),
        &sources,
        "XAU",
        UnitKind::Commodity,
        PriceLink {
            source: source.name.clone(),
            symbol: "gold".into(),
            quote: UnitId::SEED_AUD,
        },
    );
    let mut ports = factory.reload(ports);

    let split = ports.split_mut(&usage);
    let deleted = DeletePriceSource(source.id)
        .run(&sources, split.units)
        .expect("the source is Custom");
    assert_eq!(deleted.stranded, 1);
    let before = snapshot(&mut ports);
    let mut ports = factory.reload(ports);

    let after = snapshot(&mut ports);
    assert_eq!(after, before);
    assert!(sources.records().is_empty());
    let gold = after
        .units
        .iter()
        .find(|unit| unit.id == gold.id)
        .expect("the Unit stays");
    assert_eq!(
        gold.link.source, "Doomed prices",
        "the link is never rewritten"
    );
    assert_eq!(gold.link.symbol, "gold");
    assert!(!crate::price_source_exists(
        &sources.records(),
        &gold.link.source
    ));
}

/// Weekly Prices reload the same, a close-only week and a full one alike; an edit in the same quote
/// keeps them in storage, a quote change clears them there, and a priced Unit deletes with them.
pub fn weekly_prices_reload_and_a_quote_change_clears_them<F: PortsFactory>(factory: &mut F) {
    let usage = InMemoryUnitUsage::default();
    let mut ports = factory.create(InMemoryPorts::sample(sample_now()));
    let eth = add_unit(
        ports.split_mut(&usage),
        &no_sources(),
        "ETH",
        UnitKind::Crypto,
        PriceLink::manual(UnitId::SEED_AUD),
    );
    let day = |d: u8| Date::ymd(2026, 10, d);
    let at = |d: u8| Timestamp::at(day(d), TimeOfDay::hms(9, 0, 0));
    for (on, close) in [(20, "3900.00"), (27, "4000.00"), (28, "4100.25")] {
        SetPrice {
            id: eth.id,
            day: day(on),
            close: close.parse().expect("a decimal"),
        }
        .run(ports.split_mut(&usage).units, day(on), at(on))
        .expect("ETH is on Manual entry");
    }
    let before = snapshot(&mut ports);
    let mut ports = factory.reload(ports);
    assert_eq!(snapshot(&mut ports), before);

    let edit = |ports: &mut F::Ports, quote: UnitId| {
        let split = ports.split_mut(&usage);
        EditUnit {
            id: UnitId::SEED_BTC,
            code: "BTC".into(),
            name: "Bitcoin".into(),
            kind: UnitKind::Crypto,
            precision: Precision::of_kind(UnitKind::Crypto),
            link: PriceLink::manual(quote),
        }
        .run(split.units, &no_sources())
        .expect("BTC is on the sample")
    };
    let kept = edit(&mut ports, UnitId::SEED_AUD);
    assert_eq!(kept.prices.len(), 52, "a source change keeps them");
    let mut ports = factory.reload(ports);
    assert_eq!(unit(&mut ports, UnitId::SEED_BTC).prices, kept.prices);

    edit(&mut ports, eth.id);
    let split = ports.split_mut(&usage);
    DeleteUnit {
        id: eth.id,
        new_base: None,
    }
    .run(split.units, split.base_unit, split.usage)
    .expect_err("BTC is quoted in ETH now");
    edit(&mut ports, UnitId::SEED_AUD);
    let split = ports.split_mut(&usage);
    DeleteUnit {
        id: eth.id,
        new_base: None,
    }
    .run(split.units, split.base_unit, split.usage)
    .expect("ETH is unused");
    let before = snapshot(&mut ports);
    let mut ports = factory.reload(ports);
    assert_eq!(snapshot(&mut ports), before);
    assert!(
        unit(&mut ports, UnitId::SEED_BTC).prices.is_empty(),
        "the quote change cleared them"
    );
}

/// Backfilled weeks land only in the weeks still empty, a hand-set week kept, and reload the same;
/// a Unit relinked or deactivated since its history was asked for takes none.
pub fn recording_price_history_fills_only_the_empty_weeks<F: PortsFactory>(factory: &mut F) {
    let usage = InMemoryUnitUsage::default();
    let mut ports = factory.create(InMemoryPorts::sample(sample_now()));
    let link = PriceLink {
        source: "frankfurter".into(),
        symbol: "EUR".into(),
        quote: UnitId::SEED_AUD,
    };
    let eur = add_unit(
        ports.split_mut(&usage),
        &no_sources(),
        "EUR",
        UnitKind::Currency,
        PriceLink::manual(UnitId::SEED_AUD),
    );
    let day = |d: u8| Date::ymd(2026, 10, d);
    let at = Timestamp::at(day(21), TimeOfDay::hms(9, 0, 0));
    SetPrice {
        id: eur.id,
        day: day(12),
        close: "9.99".parse().expect("a decimal"),
    }
    .run(ports.split_mut(&usage).units, day(21), at)
    .expect("EUR is on Manual entry");
    let relink = |ports: &mut F::Ports, link: PriceLink| {
        let split = ports.split_mut(&usage);
        EditUnit {
            id: eur.id,
            code: "EUR".into(),
            name: "EUR".into(),
            kind: UnitKind::Currency,
            precision: Precision::of_kind(UnitKind::Currency),
            link,
        }
        .run(split.units, &no_sources())
        .expect("EUR is stored");
    };
    // Linked to a fetching source in the same quote, it keeps the week priced by hand.
    relink(&mut ports, link.clone());
    factory.commit(&mut ports);
    let week = |monday: u8, close: &str| {
        let close: crate::Money = close.parse().expect("a decimal");
        WeeklyPrice {
            week: day(monday),
            open: Some(close.clone()),
            high: Some(close.clone()),
            low: Some(close.clone()),
            close,
            written_at: at,
        }
    };

    let written = RecordPriceHistory {
        unit: eur.id,
        link: link.clone(),
        weeks: vec![week(5, "1.61"), week(12, "1.60")],
    }
    .run(ports.split_mut(&usage).units);
    factory.commit(&mut ports);
    assert_eq!(written, 1);

    let before = snapshot(&mut ports);
    let mut ports = factory.reload(ports);
    assert_eq!(snapshot(&mut ports), before);
    let prices = unit(&mut ports, eur.id).prices;
    assert_eq!(prices.len(), 2);
    assert_eq!(prices[0], week(5, "1.61"));
    assert_eq!(
        prices[1].close,
        "9.99".parse().expect("a decimal"),
        "the hand-set week stays"
    );

    relink(
        &mut ports,
        PriceLink {
            symbol: "EURO".into(),
            ..link.clone()
        },
    );
    let written = RecordPriceHistory {
        unit: eur.id,
        link,
        weeks: vec![week(19, "1.62")],
    }
    .run(ports.split_mut(&usage).units);
    assert_eq!(written, 0, "relinked since it was asked");
    let mut ports = factory.reload(ports);
    assert_eq!(unit(&mut ports, eur.id).prices.len(), 2);
}

fn unit(ports: &mut impl StoredPorts, id: UnitId) -> UnitRow {
    let usage = InMemoryUnitUsage::default();
    ports
        .split_mut(&usage)
        .units
        .unit(id)
        .expect("the Unit is stored")
}

/// A write that fails is reported once, naming the Units domain, and the ports go back to the last
/// committed rows rather than keeping the change the store refused.
pub fn a_failed_write_reloads_and_reports<F: PortsFactory>(factory: &mut F) {
    let usage = InMemoryUnitUsage::default();
    let mut ports = factory.create(InMemoryPorts::sample(sample_now()));
    let stored = snapshot(&mut ports);

    factory.break_writes(&mut ports);
    add_unit(
        ports.split_mut(&usage),
        &no_sources(),
        "EUR",
        UnitKind::Currency,
        PriceLink::manual(UnitId::SEED_AUD),
    );
    factory.commit(&mut ports);

    let (mut ports, failures) = factory.recover(ports);
    assert_eq!(failures, 1, "one failure naming the Units domain");
    assert_eq!(snapshot(&mut ports), stored, "the refused write is gone");
}

/// Builds the device files a [`PriceSourcesFile`] check runs on.
pub trait PriceSourcesFileFactory {
    type File: PriceSourcesFile;

    /// Files that take writes to the user's own and hold no Price Sources yet.
    fn empty(&mut self) -> Self::File;

    /// Files whose only source, `record`, is set by a file above the user's: an Override. Returns
    /// the files and the overriding file's path.
    fn overriding(&mut self, record: &PriceSourceRecord) -> (Self::File, PathBuf);
}

/// Runs every [`PriceSourcesFile`] check over files from `factory`.
pub fn price_sources_file_run_all(factory: &mut impl PriceSourcesFileFactory) {
    empty_files_read_no_sources(&factory.empty());
    added_sources_read_back_from_the_users_file(&factory.empty());
    adding_a_source_the_device_has_is_refused(&factory.empty());
    replace_rewrites_a_source_and_keeps_its_key(&factory.empty());
    remove_takes_the_section_and_its_key(&factory.empty());
    a_built_in_with_no_section_takes_a_key_on_its_defaults(&factory.empty());
    a_source_the_users_file_lacks_is_gone(&factory.empty());
    an_override_is_refused_every_write(factory);
}

fn coins() -> PriceSourceRecord {
    PriceSourceRecord::BuiltIn(crate::BuiltInOverride {
        id: COINGECKO,
        name: "Coins".into(),
        updates: Updates::Daily,
    })
}

fn custom_record(name: &str) -> PriceSourceRecord {
    let source = custom_source(name);
    PriceSourceRecord::Custom(crate::CustomSource {
        id: crate::custom_source_id(name),
        name: name.into(),
        endpoint: source.endpoint,
        updates: source.updates,
    })
}

fn sorted(file: &impl PriceSourcesFile) -> Vec<crate::DeviceSource> {
    let mut sources = file.read().sources;
    sources.sort_by_key(|source| source.record.id());
    sources
}

fn mine(record: PriceSourceRecord, key: Option<&str>) -> crate::DeviceSource {
    crate::DeviceSource {
        record,
        layer: SourceLayer::User,
        key: key.map(|key| key.to_string().into()),
    }
}

pub fn empty_files_read_no_sources(file: &impl PriceSourcesFile) {
    assert_eq!(file.read(), crate::DeviceSources::default());
}

/// A built-in's name and Updates and a Custom source's every field, its auth, headers and history
/// request among them, read back as written, from the user's own file.
pub fn added_sources_read_back_from_the_users_file(file: &impl PriceSourcesFile) {
    let custom = custom_record("Example prices");
    file.add(&coins()).expect("CoinGecko has no section");
    file.add(&custom).expect("no source has the name");

    let mut expected = vec![mine(coins(), None), mine(custom, None)];
    expected.sort_by_key(|source| source.record.id());
    assert_eq!(sorted(file), expected);
    assert!(file.read().refused.is_empty());
}

pub fn adding_a_source_the_device_has_is_refused(file: &impl PriceSourcesFile) {
    file.add(&custom_record("Example prices"))
        .expect("no source has the name");
    let before = sorted(file);

    assert_eq!(
        file.add(&custom_record("example PRICES")),
        Err(Error::SourceNameTaken)
    );
    file.add(&coins()).expect("CoinGecko has no section");
    assert_eq!(file.add(&coins()), Err(Error::SourceNameTaken));
    assert_eq!(sorted(file).len(), before.len() + 1);
}

pub fn replace_rewrites_a_source_and_keeps_its_key(file: &impl PriceSourcesFile) {
    let custom = custom_record("Example prices");
    file.add(&custom).expect("no source has the name");
    file.set_key(custom.id(), "s3cret".to_string().into())
        .expect("the source is the user's");
    let PriceSourceRecord::Custom(mut edited) = custom.clone() else {
        unreachable!("a Custom record");
    };
    edited.updates = Updates::Every15Minutes;
    edited.endpoint.address = "https://elsewhere.example.com".into();
    let edited = PriceSourceRecord::Custom(edited);

    file.replace(&edited).expect("the source is the user's");

    assert_eq!(sorted(file), vec![mine(edited, Some("s3cret"))]);
}

pub fn remove_takes_the_section_and_its_key(file: &impl PriceSourcesFile) {
    let custom = custom_record("Example prices");
    file.add(&custom).expect("no source has the name");
    file.set_key(custom.id(), "s3cret".to_string().into())
        .expect("the source is the user's");

    file.remove(custom.id()).expect("the source is the user's");

    assert_eq!(sorted(file), Vec::new());
    file.add(&custom).expect("the name is free again");
    assert_eq!(sorted(file), vec![mine(custom, None)], "no key came back");
}

/// Setting a key on a built-in on its defaults gives it a section holding them; removing the key
/// keeps the section.
pub fn a_built_in_with_no_section_takes_a_key_on_its_defaults(file: &impl PriceSourcesFile) {
    let defaults = PriceSourceRecord::BuiltIn(crate::BuiltInOverride {
        id: COINGECKO,
        name: "CoinGecko".into(),
        updates: Updates::Every15Minutes,
    });

    file.set_key(COINGECKO, "CG-1".to_string().into())
        .expect("a built-in takes a key");
    assert_eq!(sorted(file), vec![mine(defaults.clone(), Some("CG-1"))]);
    file.set_key(COINGECKO, "CG-2".to_string().into())
        .expect("a key is replaced");
    assert_eq!(sorted(file), vec![mine(defaults.clone(), Some("CG-2"))]);

    file.remove_key(COINGECKO).expect("the key goes");
    assert_eq!(sorted(file), vec![mine(defaults, None)]);
}

pub fn a_source_the_users_file_lacks_is_gone(file: &impl PriceSourcesFile) {
    let custom = custom_record("Example prices");
    assert_eq!(file.replace(&custom), Err(Error::PriceSourceGone));
    assert_eq!(file.remove(custom.id()), Err(Error::PriceSourceGone));
    assert_eq!(
        file.set_key(custom.id(), "k".to_string().into()),
        Err(Error::PriceSourceGone)
    );
    assert_eq!(sorted(file), Vec::new());
}

/// A source a file above the user's sets reads as an Override naming that file, and every write to
/// it is refused, the files left as they were.
pub fn an_override_is_refused_every_write(factory: &mut impl PriceSourcesFileFactory) {
    for record in [coins(), custom_record("Team prices")] {
        let (file, path) = factory.overriding(&record);
        let id = record.id();
        let expected = vec![crate::DeviceSource {
            record: record.clone(),
            layer: SourceLayer::Override(path),
            key: None,
        }];
        assert_eq!(sorted(&file), expected);

        assert_eq!(file.replace(&record), Err(Error::SourceOverridden));
        assert_eq!(file.remove(id), Err(Error::SourceOverridden));
        assert_eq!(
            file.set_key(id, "k".to_string().into()),
            Err(Error::SourceOverridden)
        );
        assert_eq!(file.remove_key(id), Err(Error::SourceOverridden));
        assert_eq!(file.add(&record), Err(Error::SourceOverridden));
        assert_eq!(sorted(&file), expected);
    }
}

/// The in-memory files: an Override is set directly.
#[derive(Debug, Default)]
pub struct InMemorySourcesFactory;

impl PriceSourcesFileFactory for InMemorySourcesFactory {
    type File = InMemoryPriceSourcesFile;

    fn empty(&mut self) -> InMemoryPriceSourcesFile {
        InMemoryPriceSourcesFile::default()
    }

    fn overriding(&mut self, record: &PriceSourceRecord) -> (InMemoryPriceSourcesFile, PathBuf) {
        let path = PathBuf::from("/etc/personal-ledger/personal-ledger.conf");
        let file = InMemoryPriceSourcesFile::default();
        file.override_with(record.clone(), path.clone());
        (file, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_memory_written_rows_reload_the_same() {
        written_rows_reload_the_same(&mut InMemoryFactory::default());
    }

    #[test]
    fn in_memory_deleting_the_base_unit_with_a_move_lands_in_order() {
        deleting_the_base_unit_with_a_move_lands_in_order(&mut InMemoryFactory::default());
    }

    #[test]
    fn in_memory_deleting_a_quoted_unit_is_refused_and_writes_nothing() {
        deleting_a_quoted_unit_is_refused_and_writes_nothing(&mut InMemoryFactory::default());
    }

    #[test]
    fn in_memory_a_gone_quote_unit_is_refused_and_writes_nothing() {
        a_gone_quote_unit_is_refused_and_writes_nothing(&mut InMemoryFactory::default());
    }

    #[test]
    fn in_memory_deleting_a_custom_source_keeps_its_units_links() {
        deleting_a_custom_source_keeps_its_units_links(&mut InMemoryFactory::default());
    }

    #[test]
    fn in_memory_weekly_prices_reload_and_a_quote_change_clears_them() {
        weekly_prices_reload_and_a_quote_change_clears_them(&mut InMemoryFactory::default());
    }

    #[test]
    fn in_memory_recording_price_history_fills_only_the_empty_weeks() {
        recording_price_history_fills_only_the_empty_weeks(&mut InMemoryFactory::default());
    }

    #[test]
    fn in_memory_a_failed_write_reloads_and_reports() {
        a_failed_write_reloads_and_reports(&mut InMemoryFactory::default());
    }

    #[test]
    fn the_in_memory_price_sources_file_keeps_the_contract() {
        price_sources_file_run_all(&mut InMemorySourcesFactory);
    }

    #[test]
    fn in_memory_usage_counts_the_accounts_and_transactions_in_a_unit() {
        usage_counts_the_accounts_and_transactions_in_a_unit(&mut InMemoryUsageFactory);
    }
}
