//! `lib-units`' [`UnitPricing`] port, answered here so the Units Presenters show pricing without
//! naming a Price Source, a fetch or a failure (ADR-0077). [`LedgerPricing`] answers it over an
//! Open Ledger's fetching; [`DevicePricing`] over the device's Price Sources alone, for a Client
//! with no fetching.

use lib_core::{Clock, Date, UnitId};
use lib_units::{
    FetchFacts, FineState, Grain, PriceLink, PricingSource, SharedPorts, UnitBackfill, UnitFetch,
    UnitPricing, UnitRow,
};

use super::fetch_text::{Asked, failure_detail, failure_name, last_fetched};
use crate::fetching::{self, SharedFetching};
use crate::protocols::{SharedPriceSources, SourceCatalogue};
use crate::{PriceSource, pricing_source};

/// Every source in `catalogue`, as the Units Presenters read them.
fn pricing_sources(catalogue: &SourceCatalogue) -> Vec<PricingSource> {
    catalogue.sources().iter().map(pricing_source).collect()
}

/// The source `link` names in `catalogue`, built alone rather than with every other source.
fn linked_pricing_source(catalogue: &SourceCatalogue, link: &PriceLink) -> Option<PricingSource> {
    catalogue.linked(link).as_ref().map(pricing_source)
}

/// The Units' pricing on an Open Ledger: the device's sources and this Client's fetching of them.
pub struct LedgerPricing {
    ports: SharedPorts,
    fetching: SharedFetching,
    clock: Clock,
}

impl LedgerPricing {
    /// The pricing on the Ledger `ports` reach, as `fetching` fetches it, dated by `clock`: what
    /// [`LedgerPrices::pricing`](super::LedgerPrices::pricing) builds, for a Client that holds the
    /// fetching apart from its `LedgerPrices`.
    pub fn new(ports: SharedPorts, fetching: SharedFetching, clock: Clock) -> Self {
        Self {
            ports,
            fetching,
            clock,
        }
    }

    /// The symbol and quote code `unit`'s link asks its source for, for a failure's detail.
    fn quote_code(&self, unit: &UnitRow) -> String {
        self.ports
            .borrow()
            .units()
            .unit(unit.quote)
            .map(|quote| quote.code)
            .unwrap_or_default()
    }

    /// `f` on `unit`'s source, `None` when this device lacks it.
    fn on_source<T>(
        &self,
        unit: &UnitRow,
        f: impl FnOnce(&PriceSource<'_>) -> Option<T>,
    ) -> Option<T> {
        let catalogue = self.fetching.borrow().catalogue();
        let source = catalogue.linked_unit(unit)?;
        f(&source)
    }
}

impl UnitPricing for LedgerPricing {
    fn sources(&self) -> Vec<PricingSource> {
        pricing_sources(&self.fetching.borrow().catalogue())
    }

    fn linked(&self, link: &PriceLink) -> Option<PricingSource> {
        linked_pricing_source(&self.fetching.borrow().catalogue(), link)
    }

    /// Fetchable by `lib-prices`' one rule, `SourceCatalogue::fetching`, with the Unit's
    /// source found once for its fetch and backfill.
    fn fetch_facts(&self, unit: &UnitRow, base: UnitId) -> FetchFacts {
        let quote = self.quote_code(unit);
        let fetching = self.fetching.borrow();
        let catalogue = fetching.catalogue();
        let source = catalogue.linked_unit(unit);
        let last = source.as_ref().and_then(|source| {
            let last = fetching.unit_fetch(unit, source)?;
            Some(last_fetched(
                last,
                source.name,
                Some(Asked {
                    symbol: unit.link_symbol(),
                    quote: &quote,
                }),
            ))
        });
        let failed = source.as_ref().and_then(|source| {
            let (reason, retry_at) = fetching.history_failure(unit, source)?;
            Some((failure_name(reason), retry_at))
        });
        FetchFacts {
            fetchable: catalogue.fetching(unit, base).source().is_some(),
            fetch: UnitFetch {
                asked: fetching.unit_asked_for(unit.id),
                last,
            },
            backfill: UnitBackfill {
                asked: fetching.history_fetching(unit.id),
                failed,
            },
        }
    }

    fn fine_prices(&self, unit: &UnitRow, grain: Grain, range: (Date, Date)) -> FineState {
        let quote = self.quote_code(unit);
        let fetching = self.fetching.borrow();
        match fetching.fine_state(unit, grain, range, self.clock.now()) {
            fetching::FineState::Unasked => FineState::Unasked,
            fetching::FineState::Fetching { waiting } => FineState::Fetching { waiting },
            fetching::FineState::Shown(prices) => FineState::Shown(prices.to_vec()),
            fetching::FineState::Failed(reason) => {
                let name = self
                    .on_source(unit, |source| Some(source.name.to_string()))
                    .unwrap_or_default();
                FineState::Failed {
                    reason: failure_detail(
                        reason,
                        &name,
                        Some(Asked {
                            symbol: unit.link_symbol(),
                            quote: &quote,
                        }),
                    ),
                }
            }
        }
    }

    fn ask_fine(&self, unit: UnitId, grain: Grain, range: (Date, Date)) {
        self.fetching.borrow_mut().ask_fine(
            unit,
            grain,
            range,
            &*self.ports.borrow(),
            self.clock.now(),
        );
    }

    fn fetches(&self) -> bool {
        true
    }
}

/// The Units' pricing with no fetching: the device's sources, never fetched, asked or failed.
pub struct DevicePricing {
    sources: SharedPriceSources,
}

impl DevicePricing {
    pub fn new(sources: SharedPriceSources) -> Self {
        Self { sources }
    }
}

impl UnitPricing for DevicePricing {
    fn sources(&self) -> Vec<PricingSource> {
        pricing_sources(&self.sources.catalogue())
    }

    fn linked(&self, link: &PriceLink) -> Option<PricingSource> {
        linked_pricing_source(&self.sources.catalogue(), link)
    }

    /// Nothing fetches with no price feed.
    fn fetch_facts(&self, _: &UnitRow, _: UnitId) -> FetchFacts {
        FetchFacts::default()
    }

    fn fine_prices(&self, _: &UnitRow, _: Grain, _: (Date, Date)) -> FineState {
        FineState::Unasked
    }

    fn ask_fine(&self, _: UnitId, _: Grain, _: (Date, Date)) {}

    fn fetches(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use lib_core::UnitId;
    use lib_units::{FineState, Grain, LastFetched, UnitPricing, UnitRepository as _};

    use super::DevicePricing;
    use crate::fake::{InMemoryPriceSourcesFile, LedgerPricesFixture, answered, currency};
    use crate::presenter::test_support::{now, sample, today};

    #[test]
    fn device_pricing_lists_the_devices_sources_and_never_fetches() {
        let (ports, _) = sample();
        let btc = ports.borrow().units.unit(UnitId::SEED_BTC).expect("btc");
        let pricing = DevicePricing::new(Rc::new(InMemoryPriceSourcesFile::default()));

        assert_eq!(pricing.sources(), lib_units::fake::sample_sources());
        assert!(!pricing.fetches());
        let status = pricing.status(&btc, UnitId::SEED_AUD, now());
        assert!(!status.offers_fetch());
        assert!(!status.fetch_asked());
        assert_eq!(status.last_fetch(), None);
        assert_eq!(status.backfill(), Some(&Default::default()));
        pricing.ask_fine(btc.id, Grain::Day, (today(), today()));
        assert_eq!(
            pricing.fine_prices(&btc, Grain::Day, (today(), today())),
            FineState::Unasked
        );
    }

    #[test]
    fn ledger_pricing_fetches_and_renders_a_units_failure_with_its_source_and_quote() {
        crate::presenter::test_support::locale();
        let mut fixture = LedgerPricesFixture::with_units(vec![currency("EUR")], now());
        let pricing = fixture.pricing();
        assert!(pricing.fetches());
        fixture.fetch_now("EUR");
        fixture.answer_last(answered(404, r#"{"message":"not found"}"#, None));

        let status = pricing.status(&fixture.unit("EUR"), UnitId::SEED_AUD, now());
        assert!(status.offers_fetch());
        assert!(status.fetch_failed());
        let Some(LastFetched::Failed { reason, .. }) = status.last_fetch() else {
            panic!("EUR failed, not {status:?}");
        };
        assert_eq!(reason, "Not found: Frankfurter has no EUR in AUD");
    }

    #[test]
    fn ledger_pricings_status_for_a_unit_priced_by_hand_carries_no_fetch_facts() {
        crate::presenter::test_support::locale();
        let mut fixture = LedgerPricesFixture::with_units(vec![currency("EUR")], now());
        let pricing = fixture.pricing();
        fixture.fetch_now("EUR");
        fixture.answer_last(answered(404, r#"{"message":"not found"}"#, None));
        fixture.fetch_now("EUR");
        let fetched = pricing.status(&fixture.unit("EUR"), UnitId::SEED_AUD, now());
        assert!(
            fetched.fetch_failed() && fetched.fetch_asked(),
            "the contrast: {fetched:?}"
        );

        fixture.edit_unit("EUR", |eur| eur.link = None);
        let status = pricing.status(&fixture.unit("EUR"), UnitId::SEED_AUD, now());

        assert!(status.offers_set_price());
        assert!(!status.offers_fetch());
        assert!(!status.fetch_failed());
        assert!(!status.fetch_asked());
        assert_eq!(status.last_fetch(), None);
        assert_eq!(status.backfill(), None);
    }
}

#[cfg(test)]
mod finer {
    //! The Unit prices view's finer grains on an Open Ledger: `lib-units`' Presenter over
    //! [`LedgerPricing`](super::LedgerPricing), each request answered through the fixture.

    use std::time::Duration;

    use lib_core::{Date, TimeOfDay, Timestamp, UnitId};
    use lib_list_cursor::Step;
    use lib_locale::format::format_date;
    use lib_toast::Notice;
    use lib_units::fake::{InMemoryPorts, RecordingRouter, RouterCall};
    use lib_units::keymap::unit_prices_keymap;
    use lib_units::presenter::{UnitPricesEvent, UnitPricesPresenter, UnitPricesViewModel};
    use lib_units::{Grain, Precision, PriceLink, UnitKind, UnitRepository as _, UnitRow};
    use lib_viper::keymap::KeyBindingConfig;
    use lib_viper::presenter::Presenter as _;

    use crate::fake::LedgerPricesFixture;
    use crate::{COINGECKO, FRANKFURTER, TransportError, TransportOutcome};

    fn fact(view: &UnitPricesViewModel, label: &str) -> String {
        view.facts
            .iter()
            .find(|fact| fact.label == label)
            .map(|fact| fact.value.clone())
            .unwrap_or_else(|| panic!("no {label} in {:?}", view.facts))
    }

    /// The Unit prices view on the fixture's fetching, its responses landing through the
    /// fixture on a Clock a test moves.
    struct Finer {
        prices: LedgerPricesFixture,
        presenter: UnitPricesPresenter,
        router: RecordingRouter,
    }

    impl Finer {
        fn of(unit: UnitId) -> Self {
            Self::with(unit, |_| {})
        }

        fn with(unit: UnitId, arrange: impl FnOnce(&mut InMemoryPorts)) -> Self {
            let prices = crate::presenter::test_support::prices();
            arrange(&mut prices.ports().borrow_mut());
            Self {
                presenter: UnitPricesPresenter::new(
                    prices.shared(),
                    prices.pricing(),
                    prices.clock(),
                    unit_prices_keymap(&KeyBindingConfig::default()),
                    unit,
                ),
                prices,
                router: RecordingRouter::default(),
            }
        }

        fn press(&mut self, event: UnitPricesEvent) {
            self.presenter.handle(event, &mut self.router);
        }

        fn view(&self) -> UnitPricesViewModel {
            self.presenter.view_model()
        }

        fn answer(&mut self, status: u16, body: &str) {
            let response = self.prices.transport().answer_last(status, body);
            self.prices.land(response);
        }

        fn answer_with(&mut self, outcome: TransportOutcome) {
            self.prices.answer_last(outcome);
        }

        fn sent(&self) -> usize {
            self.prices.sent()
        }

        fn last_url(&self) -> String {
            self.prices
                .transport()
                .urls()
                .last()
                .cloned()
                .unwrap_or_default()
        }

        fn later(&self, by: Duration) {
            self.prices.later(by);
        }

        fn today(&self) -> Date {
            self.prices.today()
        }
    }

    /// A Unit on `source` priced in AUD.
    fn priced_on(ports: &mut InMemoryPorts, source: lib_core::PriceSourceId, code: &str) -> UnitId {
        let unit = UnitRow::new(
            code.into(),
            code.into(),
            UnitKind::Currency,
            Precision::of_kind(UnitKind::Currency),
            UnitId::SEED_AUD,
            Some(PriceLink {
                source: crate::entity::LinkKeyOf::link_key(source),
                symbol: code.into(),
            }),
        );
        let id = unit.id;
        ports.units.units.push(unit);
        id
    }

    /// CoinGecko's `[ms, price]` pairs at 00:00 UTC on each of `days`.
    fn coingecko_days(days: &[(Date, &str)]) -> String {
        let pairs: Vec<String> = days
            .iter()
            .map(|(on, price)| {
                let ms = Timestamp::at(*on, TimeOfDay::MIDNIGHT).unix_millis();
                format!("[{ms},{price}]")
            })
            .collect();
        format!(r#"{{"prices":[{}]}}"#, pairs.join(","))
    }

    fn grains(view: &UnitPricesViewModel) -> Vec<(Grain, bool)> {
        view.grains
            .iter()
            .map(|choice| (choice.grain, choice.active))
            .collect()
    }

    #[test]
    fn z_cycles_week_day_hour_on_coingecko_and_each_finer_grain_asks_in_place() {
        let mut btc = Finer::of(UnitId::SEED_BTC);
        assert_eq!(btc.view().grain, Grain::Week, "the view opens at Week");
        assert_eq!(
            grains(&btc.view()),
            [
                (Grain::Week, true),
                (Grain::Day, false),
                (Grain::Hour, false)
            ]
        );
        assert!(
            btc.view()
                .hints
                .iter()
                .any(|hint| hint.chord == "z" && hint.action == "grain")
        );

        btc.press(UnitPricesEvent::CycleGrain);
        let day = btc.view();
        assert_eq!(day.grain, Grain::Day);
        assert_eq!(day.chart_heading, "Daily close");
        assert_eq!(day.columns.week, "Day");
        assert_eq!(
            day.empty.as_deref(),
            Some("Fetching daily prices from CoinGecko…")
        );
        assert!(
            btc.last_url()
                .contains("/coins/bitcoin/market_chart/range?vs_currency=aud")
        );
        assert!(
            btc.last_url().ends_with("&interval=daily"),
            "{}",
            btc.last_url()
        );
        assert_eq!(
            fact(&day, "Last price"),
            "148,212.40 AUD · 5 minutes ago",
            "figures stay weekly"
        );

        btc.press(UnitPricesEvent::CycleGrain);
        assert_eq!(btc.view().grain, Grain::Hour);
        assert_eq!(btc.view().chart_heading, "Hourly close");
        assert_eq!(
            btc.view().empty.as_deref(),
            Some("Fetching hourly prices from CoinGecko…")
        );
        assert!(!btc.last_url().contains("interval"), "{}", btc.last_url());

        btc.press(UnitPricesEvent::CycleGrain);
        assert_eq!(btc.view().grain, Grain::Week);
        assert_eq!(btc.view().rows.len(), 52);
    }

    #[test]
    fn frankfurter_offers_day_alone_and_a_manual_unit_no_finer_grain() {
        let mut eur_id = None;
        let mut eur = Finer::with(UnitId::SEED_BTC, |ports| {
            eur_id = Some(priced_on(ports, FRANKFURTER, "EUR"));
        });
        eur.presenter = UnitPricesPresenter::new(
            eur.prices.shared(),
            eur.prices.pricing(),
            eur.prices.clock(),
            unit_prices_keymap(&KeyBindingConfig::default()),
            eur_id.expect("added"),
        );
        assert_eq!(
            grains(&eur.view()),
            [(Grain::Week, true), (Grain::Day, false)]
        );
        eur.press(UnitPricesEvent::CycleGrain);
        assert_eq!(eur.view().grain, Grain::Day);
        assert!(
            eur.last_url()
                .starts_with("https://api.frankfurter.dev/v2/rates?base=EUR&quotes=AUD")
        );
        eur.press(UnitPricesEvent::CycleGrain);
        assert_eq!(eur.view().grain, Grain::Week, "no Hour to step to");

        let mut vas = Finer::of(UnitId::SEED_VAS);
        vas.press(UnitPricesEvent::CycleGrain);
        assert_eq!(vas.view().grain, Grain::Week);
        assert!(vas.view().grains.is_empty());
        assert!(!vas.view().hints.iter().any(|hint| hint.chord == "z"));
        vas.press(UnitPricesEvent::SetGrain(Grain::Day));
        assert_eq!(vas.view().grain, Grain::Week);
        assert_eq!(vas.sent(), 0);
    }

    #[test]
    fn landed_daily_prices_show_newest_first_with_change_against_the_day_before_and_write_nothing()
    {
        let mut btc = Finer::of(UnitId::SEED_BTC);
        let weeks_before = btc
            .prices
            .ports()
            .borrow()
            .units
            .unit(UnitId::SEED_BTC)
            .expect("btc")
            .prices;
        btc.press(UnitPricesEvent::SetGrain(Grain::Day));
        let today = btc.today();
        let (two, one) = (today.add_days(-2), today.add_days(-1));
        btc.answer(200, &coingecko_days(&[(two, "100"), (one, "110")]));

        let view = btc.view();
        assert_eq!(view.empty, None);
        assert_eq!(view.rows.len(), 2, "a day with no price is absent");
        assert_eq!(view.rows[0].week, one);
        assert_eq!(view.rows[0].close, "110.00");
        assert_eq!(view.rows[0].change, "+10.00%");
        assert_eq!(view.rows[1].change, "—");
        assert!(view.rows[0].selected);
        assert_eq!(view.chart.len(), 2);
        assert!(!view.chart[0].candle, "a close-only day is a tick");
        assert_eq!(btc.prices.notices(), [], "no Toast");
        assert_eq!(
            btc.prices
                .ports()
                .borrow()
                .units
                .unit(UnitId::SEED_BTC)
                .expect("btc")
                .prices,
            weeks_before,
            "nothing finer than a week is written"
        );

        btc.press(UnitPricesEvent::Move(Step::Next));
        assert!(btc.view().rows[1].selected);
    }

    #[test]
    fn hourly_prices_bucket_by_the_local_hour() {
        let mut btc = Finer::of(UnitId::SEED_BTC);
        // Ten hours east of UTC: noon UTC is 10 pm there, so an hour read in UTC is wrong.
        btc.prices.set_zone(10 * 3600);
        btc.press(UnitPricesEvent::SetGrain(Grain::Hour));
        let noon = Timestamp::at(btc.today(), TimeOfDay::hms(12, 0, 0));
        let instant = |minutes: u64| (noon + Duration::from_mins(minutes)).unix_millis();
        btc.answer(
            200,
            &format!(
                r#"{{"prices":[[{},10],[{},12],[{},11]]}}"#,
                instant(5),
                instant(40),
                instant(65)
            ),
        );

        let view = btc.view();
        let starts: Vec<_> = view.rows.iter().map(|row| row.at.time()).collect();
        assert_eq!(starts, [TimeOfDay::hms(23, 0, 0), TimeOfDay::hms(22, 0, 0)]);
        assert_eq!(view.rows[1].open, "10.00");
        assert_eq!(view.rows[1].close, "12.00");
        assert!(
            view.rows[0].label.contains("1:00") || view.rows[0].label.contains("13:00"),
            "{}",
            view.rows[0].label
        );
    }

    #[test]
    fn a_day_window_steps_a_week_and_stops_at_coingeckos_365_days() {
        let mut btc = Finer::of(UnitId::SEED_BTC);
        btc.press(UnitPricesEvent::SetGrain(Grain::Day));
        let today = btc.today();
        let current = btc.view().window;
        assert_eq!(
            current,
            format!(
                "{} – {}",
                format_date(today.add_days(-90), None),
                format_date(today, None)
            )
        );
        assert!(!btc.view().can_go_later);

        btc.press(UnitPricesEvent::Earlier);
        let earlier = today.add_days(-7);
        assert!(btc.view().window.ends_with(&format_date(earlier, None)));
        assert!(btc.view().can_go_later);
        btc.press(UnitPricesEvent::Later);
        assert_eq!(btc.view().window, current);

        // A window reaching past 365 days back is never asked for.
        for _ in 0..39 {
            btc.press(UnitPricesEvent::Earlier);
        }
        assert!(btc.router.calls.is_empty(), "{:?}", btc.router.calls);
        let furthest = btc.view().window;
        btc.press(UnitPricesEvent::Earlier);
        assert_eq!(btc.view().window, furthest, "[ stops at the reach");
        assert_eq!(
            btc.router.take(),
            [RouterCall::Notice(Notice::Status(
                "No older daily prices from CoinGecko.".into()
            ))]
        );
    }

    #[test]
    fn an_hour_window_is_seven_days_stepped_a_day_and_stops_at_364_days() {
        let mut btc = Finer::of(UnitId::SEED_BTC);
        btc.press(UnitPricesEvent::SetGrain(Grain::Hour));
        let today = btc.today();
        assert!(
            btc.view()
                .window
                .starts_with(&format_date(today.add_days(-6), None))
        );
        btc.press(UnitPricesEvent::Earlier);
        assert!(
            btc.view()
                .window
                .ends_with(&format_date(today.add_days(-1), None))
        );
        for _ in 0..364 {
            btc.press(UnitPricesEvent::Earlier);
        }
        assert_eq!(
            btc.router.calls.last(),
            Some(&RouterCall::Notice(Notice::Status(
                "No older hourly prices from CoinGecko.".into()
            )))
        );
        assert!(
            btc.view()
                .window
                .starts_with(&format_date(today.add_days(-364), None))
        );
    }

    #[test]
    fn a_failure_shows_in_place_with_no_toast_and_no_held_failure_and_z_back_asks_again() {
        let mut btc = Finer::of(UnitId::SEED_BTC);
        btc.press(UnitPricesEvent::SetGrain(Grain::Day));
        btc.answer(404, "{}");

        assert_eq!(
            btc.view().empty.as_deref(),
            Some("Couldn't fetch: CoinGecko has no bitcoin in AUD. Press z to go back to weekly.")
        );
        assert_eq!(btc.prices.notices(), []);
        let ports = btc.prices.ports().borrow();
        let catalogue = btc.prices.sources().catalogue();
        let coingecko = catalogue.source(COINGECKO).expect("built in");
        let unit = ports.units.unit(UnitId::SEED_BTC).expect("btc");
        let fetching = btc.prices.fetching().borrow();
        assert_eq!(fetching.unit_fetch(&unit, &coingecko), None);
        assert_eq!(fetching.source_fetch(&coingecko), None);
        assert!(!fetching.source_backing_off(&coingecko, btc.prices.now()));
        drop((fetching, catalogue, ports));

        let sent = btc.sent();
        btc.press(UnitPricesEvent::CycleGrain);
        btc.press(UnitPricesEvent::CycleGrain);
        btc.press(UnitPricesEvent::CycleGrain);
        assert_eq!(btc.view().grain, Grain::Day);
        assert_eq!(btc.sent(), sent + 2, "Hour, then Day again");
    }

    #[test]
    fn offline_and_rate_limited_back_the_source_off_quietly() {
        let mut btc = Finer::of(UnitId::SEED_BTC);
        btc.press(UnitPricesEvent::SetGrain(Grain::Day));
        btc.answer_with(TransportOutcome::Failed(TransportError::Offline));

        assert_eq!(
            btc.view().empty.as_deref(),
            Some("Couldn't fetch: couldn't reach CoinGecko. Press z to go back to weekly.")
        );
        let _ports = btc.prices.ports().borrow();
        let catalogue = btc.prices.sources().catalogue();
        let coingecko = catalogue.source(COINGECKO).expect("built in");
        assert!(
            btc.prices
                .fetching()
                .borrow()
                .source_backing_off(&coingecko, btc.prices.now())
        );
        assert_eq!(
            btc.prices.fetching().borrow().source_fetch(&coingecko),
            None
        );
        assert_eq!(btc.prices.notices(), []);
    }

    #[test]
    fn a_retry_after_is_waited_out_in_place_and_back_off_is_ignored() {
        let mut btc = Finer::of(UnitId::SEED_BTC);
        btc.press(UnitPricesEvent::SetGrain(Grain::Day));
        let response = btc
            .prices
            .transport()
            .answer_last_with(429, "{}", Some("40"));
        btc.prices.land(response);
        assert!(
            btc.view()
                .empty
                .as_deref()
                .is_some_and(|text| text.contains("asked to be called less often"))
        );

        // Backing off doesn't refuse it, but the Retry-After holds it in the queue.
        btc.press(UnitPricesEvent::SetGrain(Grain::Week));
        btc.press(UnitPricesEvent::SetGrain(Grain::Day));
        let sent = btc.sent();
        assert_eq!(
            btc.view().empty.as_deref(),
            Some("Waiting for CoinGecko, 40 s…")
        );
        btc.later(Duration::from_secs(41));
        btc.prices.pump();
        assert_eq!(btc.sent(), sent + 1);
        assert_eq!(
            btc.view().empty.as_deref(),
            Some("Fetching daily prices from CoinGecko…")
        );
    }

    #[test]
    fn a_request_waits_behind_its_sources_round_and_a_scheduled_check_skips_it_meanwhile() {
        let mut btc = Finer::of(UnitId::SEED_BTC);
        // Past CoinGecko's 15 minutes, so btc is due.
        btc.later(Duration::from_hours(1));
        let today = btc.today();
        let now = btc.prices.now();
        let started =
            btc.prices
                .fetching()
                .borrow_mut()
                .check(&*btc.prices.ports().borrow(), today, now);
        assert_eq!(started, [COINGECKO]);
        let round = btc.sent();

        btc.press(UnitPricesEvent::SetGrain(Grain::Day));
        assert_eq!(btc.sent(), round, "queued behind the round");
        assert_eq!(
            btc.view().empty.as_deref(),
            Some("Fetching daily prices from CoinGecko…")
        );
        btc.answer(200, r#"{"bitcoin":{"aud":150000}}"#);
        assert_eq!(btc.sent(), round + 1, "sent once the round landed");
        assert!(btc.last_url().contains("market_chart"));

        btc.later(Duration::from_hours(2));
        let started = btc.prices.fetching().borrow_mut().check(
            &*btc.prices.ports().borrow(),
            today,
            btc.prices.now(),
        );
        assert!(started.is_empty(), "the daily request counts as in flight");
    }

    #[test]
    fn a_past_window_is_cached_for_the_session_and_a_current_one_for_15_minutes() {
        let mut btc = Finer::of(UnitId::SEED_BTC);
        btc.press(UnitPricesEvent::SetGrain(Grain::Day));
        btc.answer(200, &coingecko_days(&[]));
        btc.press(UnitPricesEvent::Earlier);
        btc.answer(200, &coingecko_days(&[]));
        let sent = btc.sent();

        btc.later(Duration::from_mins(10));
        btc.press(UnitPricesEvent::Later);
        btc.press(UnitPricesEvent::Earlier);
        assert_eq!(btc.sent(), sent, "both served from the cache");
        assert_eq!(
            btc.view().empty.as_deref(),
            Some("No daily prices in this window.")
        );

        btc.later(Duration::from_mins(10));
        btc.press(UnitPricesEvent::Later);
        assert_eq!(
            btc.sent(),
            sent + 1,
            "the current window refetches after 15 minutes"
        );
        btc.press(UnitPricesEvent::Earlier);
        assert_eq!(
            btc.sent(),
            sent + 1,
            "the past window stays for the session"
        );
    }

    #[test]
    fn yahoo_asks_hourly_bars_back_to_700_days() {
        let mut bhp = None;
        let mut view = Finer::with(UnitId::SEED_BTC, |ports| {
            bhp = Some(priced_on(ports, crate::YAHOO_FINANCE, "BHP.AX"));
        });
        view.presenter = UnitPricesPresenter::new(
            view.prices.shared(),
            view.prices.pricing(),
            view.prices.clock(),
            unit_prices_keymap(&KeyBindingConfig::default()),
            bhp.expect("added"),
        );
        view.press(UnitPricesEvent::SetGrain(Grain::Hour));
        assert!(
            view.last_url()
                .starts_with("https://query1.finance.yahoo.com/v8/finance/chart/BHP.AX?period1=")
                && view.last_url().ends_with("&interval=1h"),
            "{}",
            view.last_url()
        );
        for _ in 0..694 {
            view.press(UnitPricesEvent::Earlier);
        }
        assert!(view.router.calls.is_empty(), "{:?}", view.router.calls);
        view.press(UnitPricesEvent::Earlier);
        assert_eq!(
            view.router.take(),
            [RouterCall::Notice(Notice::Status(
                "No older hourly prices from Yahoo Finance.".into()
            ))]
        );
    }

    #[test]
    fn a_change_to_the_units_link_drops_its_series() {
        let mut btc = Finer::of(UnitId::SEED_BTC);
        btc.press(UnitPricesEvent::SetGrain(Grain::Day));
        btc.answer(200, &coingecko_days(&[(btc.today(), "1")]));
        assert_eq!(btc.view().rows.len(), 1);

        let mut unit = btc
            .prices
            .ports()
            .borrow()
            .units
            .unit(UnitId::SEED_BTC)
            .expect("btc");
        crate::fake::link_mut(&mut unit).symbol = "wrapped-bitcoin".into();
        btc.prices.ports().borrow_mut().units.upsert_unit(unit);
        assert!(
            btc.view().rows.is_empty(),
            "the old link's series no longer shows"
        );
        let sent = btc.sent();
        btc.press(UnitPricesEvent::CycleGrain);
        btc.press(UnitPricesEvent::SetGrain(Grain::Day));
        assert_eq!(btc.sent(), sent + 2);
        assert!(btc.last_url().contains("/coins/wrapped-bitcoin/"));
    }
}
