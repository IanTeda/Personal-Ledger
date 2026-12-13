//! Planning what fetching sends without being asked: the scheduled check (which Units are due a
//! price, one round per source, and the retry of due history) and a backfill (ADR-0043's backfill
//! amendment: which Units want history, which of their past weeks, and the request asking for
//! them, queued oldest gap first). Methods on [`PriceFetching`] since they span the call queue,
//! the last fetches and the history requests.

use std::collections::HashMap;

use lib_core::{Date, PriceSourceId, Timestamp, UnitId};

use super::history::{floor, gaps, history_request, wanted_weeks};
use super::request::is_due;
use super::{FetchFailure, HistoryCall, PriceFetching, SourceSettings, Wanted};
use crate::protocols::{Fetching, UnitsPorts};
use crate::{Error, PriceSource, UnitRow, Updates, WeeklyPrice, units_by_code};

/// Which Units a backfill asks history for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum BackfillUnits {
    /// Every Unit wanting history, as the Ledger opens: never one on a Manual only source.
    Every,
    /// The Units a person's fetch now just priced, a Manual only source's included.
    Asked(Vec<UnitId>),
    /// The Units whose history request failed and is due again, while last week is still empty;
    /// older gaps wait for the next open.
    Due,
}

impl PriceFetching {
    /// The scheduled check (ADR-0043's "where and when fetching runs"): fetch every due Unit, one
    /// round per source, then try a failed history request again once its wait is over. Run on
    /// Ledger open and every minute after. Only sends: each round is written in one commit when
    /// its last response comes back, through [`crate::interactor::RecordFetchedPrices`], and tells
    /// no one.
    ///
    /// Never fetches a Unit with no source or on a Manual only source, a deactivated Unit or the
    /// base Unit, and leaves a source with a round already in flight alone, as it does a source or
    /// Unit still backing off a failure and a source the Unit prices view is asking for finer
    /// prices. A Unit this Client fetched on another link is due at once. A source needing a key
    /// this Client doesn't have fails its round Key missing without sending. A source with a batch
    /// request asks for its due Units in batches; every call waits its turn behind the calls a
    /// person asked for. Returns the sources a round was started on, in the order the Units list
    /// by code; a history retry adds nothing to it.
    pub(crate) fn check(
        &mut self,
        ports: &dyn UnitsPorts,
        today: Date,
        now: Timestamp,
    ) -> Vec<PriceSourceId> {
        let rounds = self.due_rounds(ports, today, now);
        let mut started = Vec::with_capacity(rounds.len());
        let catalogue = self.catalogue();
        for (source, wanted) in rounds {
            let Some(listed) = catalogue.source(source) else {
                continue;
            };
            let key = catalogue.key(source);
            match self.start_round(&listed, &wanted, key.as_ref(), false, now) {
                Ok(calls) => {
                    tracing::info!(
                        price_source_id = %source,
                        units = wanted.len(),
                        calls = calls.len(),
                        "Fetching due Units' prices"
                    );
                    started.push(source);
                }
                Err(Error::KeyMissing) => {
                    tracing::warn!(price_source_id = %source, "A price source needs an API key this Client doesn't have");
                }
                Err(
                    error @ (Error::UnitGone
                    | Error::PriceSourceGone
                    | Error::QuoteGone
                    | Error::DeleteBuiltIn
                    | Error::BuiltInEndpoint
                    // `NotFetched` can't reach this arm: `due` keeps only Units whose source has an
                    // endpoint, so `start_round` never refuses a due round with it.
                    | Error::NotFetched
                    | Error::AlreadyFetching
                    | Error::SourceOverridden
                    | Error::SourcesFileRefused
                    | Error::NoSourcesFile
                    | Error::SourcesNotWritten
                    | Error::SourceNameTaken
                    | Error::SourceNameBuiltIn
                    | Error::SourceNameFixed),
                ) => {
                    debug_assert!(false, "A due round was refused with {error:?}");
                    tracing::error!(error = ?error, "A due round was refused with an error it never returns");
                }
            }
        }
        if started.is_empty() {
            tracing::debug!("No Unit's price is due");
        }
        self.plan_backfill(BackfillUnits::Due, ports, today, now);
        started
    }

    /// Every due Unit, grouped by source.
    fn due_rounds(
        &self,
        ports: &dyn UnitsPorts,
        today: Date,
        now: Timestamp,
    ) -> Vec<(PriceSourceId, Vec<Wanted>)> {
        let base = ports.base_unit().base_unit();
        let catalogue = self.catalogue();
        let units = ports.units().units();
        let mut rounds: Vec<(PriceSourceId, Vec<Wanted>)> = Vec::new();
        for unit in units_by_code(&units) {
            let Some(source) = catalogue.fetching(unit, base).source() else {
                continue;
            };
            if !self.due(unit, &source, today, now) {
                continue;
            }
            let Some(wanted) = Wanted::of(unit, &units) else {
                tracing::warn!(unit_id = %unit.id, "Skipped a due Unit whose quote Unit is gone");
                continue;
            };
            match rounds.iter_mut().find(|(id, _)| *id == source.id) {
                Some((_, due)) => due.push(wanted),
                None => rounds.push((source.id, vec![wanted])),
            }
        }
        rounds
    }

    /// Whether `unit`, which `source` fetches, is due a scheduled fetch on `today` at `now`: the
    /// source has no round or finer prices request in flight and isn't backing off, the Unit
    /// isn't backing off, and it was fetched on another link than it has now or is due by its
    /// source's Updates.
    fn due(&self, unit: &UnitRow, source: &PriceSource<'_>, today: Date, now: Timestamp) -> bool {
        !self.source_in_flight(source.id)
            && !self.fine_in_flight(source.id)
            && !self.last.source_backing_off(source, now)
            && !self.unit_backing_off(unit, source, now)
            && (self.relinked(unit) || is_due(unit, source.updates, today, now))
    }
}

impl PriceFetching {
    /// The backfill on Ledger open: asks every Unit's source for the past weeks it has no Weekly
    /// Price for, silently. Only sends; the Units wanting history are worked out by
    /// [`Self::plan_backfill`], which a check and a landed Fetch now use for their own Units.
    pub(crate) fn backfill(&mut self, ports: &dyn UnitsPorts, today: Date, now: Timestamp) {
        self.plan_backfill(BackfillUnits::Every, ports, today, now);
    }

    /// Asks each of `units`' sources for the past weeks it has no Weekly Price for: from the week
    /// holding its floor, the earliest Opened date of its Accounts or else its creation, to last
    /// week on `today`, within its source's history depth, leaving out the weeks its provider
    /// already answered with nothing. Only sends, at `now`: each Unit's weeks land through
    /// [`Self::land`] for the writer. Returns how many Units' history was queued.
    ///
    /// Never backfills a Unit with no source, a deactivated Unit, the base Unit or a Unit on a
    /// source with no history request. One request per source is in flight at a time, the Unit
    /// with the oldest gap first, each paced by the source's call rate behind the calls a person
    /// asked for. A source needing a key this Client doesn't have fails the Unit's history Key
    /// missing unsent.
    pub(super) fn plan_backfill(
        &mut self,
        units: BackfillUnits,
        ports: &dyn UnitsPorts,
        today: Date,
        now: Timestamp,
    ) -> usize {
        let (only, asked, retrying) = match units {
            BackfillUnits::Every => (None, false, false),
            BackfillUnits::Asked(ids) => (Some(ids), true, false),
            BackfillUnits::Due => {
                let due = self.backfill.retries(now);
                if due.is_empty() {
                    return 0;
                }
                (Some(due), false, true)
            }
        };
        let base = ports.base_unit().base_unit();
        let catalogue = self.catalogue();
        let units = ports.units().units();
        let last_week = WeeklyPrice::week_of(today).add_days(-7);
        let mut calls: Vec<HistoryCall> = Vec::new();
        // Each source's key, opened once however many of its Units want history.
        let mut keys = HashMap::new();
        for unit in units_by_code(&units) {
            if only.as_ref().is_some_and(|ids| !ids.contains(&unit.id)) {
                continue;
            }
            if retrying {
                // Tried again or not, the failure is spent: one that fails again is noted anew.
                self.backfill.clear_failure(unit.id);
            }
            if self.backfill.wanted(unit.id) {
                continue;
            }
            let (Fetching::By { source, endpoint }, Some(link)) =
                (catalogue.fetching(unit, base), &unit.link)
            else {
                continue;
            };
            let Some(history) = endpoint.history.as_deref() else {
                continue;
            };
            if source.updates == Updates::ManualOnly && !asked && !retrying {
                continue;
            }
            let Some(weeks) = self.unit_gaps(ports, unit, today, source.history_depth()) else {
                continue;
            };
            if retrying && weeks.last() != Some(&last_week) {
                continue;
            }
            let Some(quote) = units.iter().find(|quote| quote.id == unit.quote) else {
                tracing::warn!(unit_id = %unit.id, "Skipped backfilling a Unit whose quote Unit is gone");
                continue;
            };
            let (Some(&from), Some(&to)) = (weeks.first(), weeks.last()) else {
                continue;
            };
            let key = keys
                .entry(source.id)
                .or_insert_with(|| catalogue.key(source.id))
                .clone();
            let mut call = HistoryCall {
                unit: unit.id,
                code: unit.code.clone(),
                link: link.clone(),
                source: source.id,
                settings: SourceSettings::of(&source),
                history: history.clone(),
                quote: quote.code.clone(),
                weeks,
                asked,
                request: None,
            };
            if endpoint.needs_key() && key.is_none() {
                tracing::warn!(price_source_id = %source.id, unit_id = %unit.id, "A Unit's history needs an API key this Client doesn't have");
                // Failed Key missing, tried again after `HISTORY_RETRY` as a sent one that failed would.
                self.history_failed(&call, FetchFailure::KeyMissing, now);
                continue;
            }
            call.request = Some(history_request(
                endpoint,
                history,
                &link.symbol,
                &quote.code,
                (from, to.add_days(6)),
                key,
            ));
            calls.push(call);
        }
        // Oldest gap first, across every source's Units.
        calls.sort_by_key(|call| call.weeks.first().copied());
        let mut queued = 0;
        for call in calls {
            if self.queue_history(call, now) {
                queued += 1;
            }
        }
        if queued == 0 {
            tracing::debug!("No Unit's history is wanted");
        }
        queued
    }

    /// `unit`'s empty weeks on `today`, oldest first, on a source whose history reaches `depth`
    /// days back; `None` when it wants none.
    fn unit_gaps(
        &self,
        ports: &dyn UnitsPorts,
        unit: &UnitRow,
        today: Date,
        depth: Option<u32>,
    ) -> Option<Vec<Date>> {
        let floor = floor(unit, ports.openings().earliest_opened(unit.id))?;
        let wanted = wanted_weeks(floor, today, depth)?;
        let weeks = gaps(unit, wanted, &self.backfill.empty_weeks(unit));
        (!weeks.is_empty()).then_some(weeks)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use lib_core::{TimeOfDay, UnitKind};

    use super::*;
    use crate::fake::{LedgerPricesFixture, answered, currency, rates};
    use crate::fetching::TransportOutcome;
    use crate::interactor::FetchNow;
    use crate::{BuiltInOverride, COINGECKO, PriceLink, PriceSourceRecord, YAHOO_FINANCE};

    fn now() -> Timestamp {
        Timestamp::at(Date::ymd(2026, 10, 21), TimeOfDay::hms(9, 0, 0))
    }

    fn on(source: impl crate::entity::LinkKeyOf, code: &str, symbol: &str) -> UnitRow {
        let mut unit = currency(code);
        crate::fake::link_mut(&mut unit).source = source.link_key();
        crate::fake::link_mut(&mut unit).symbol = symbol.into();
        unit
    }

    fn ok(body: &str) -> TransportOutcome {
        answered(200, body, None)
    }

    /// One Open Ledger's prices over the sample with `units` added, landing every response as the
    /// Client does, a fetch now's priced Units backfilled.
    fn ledger(units: Vec<UnitRow>) -> LedgerPricesFixture {
        crate::presenter::test_support::locale();
        LedgerPricesFixture::with_units(units, now())
    }

    /// Backfills every Unit wanting history, returning how many Units' history was queued.
    fn backfill(ledger: &LedgerPricesFixture) -> usize {
        ledger.fetching().borrow_mut().plan_backfill(
            BackfillUnits::Every,
            &*ledger.ports().borrow(),
            now().date_utc(),
            now(),
        )
    }

    /// Adds a Custom source with `history`, returning its id.
    /// A Custom source named `name`, returning the name a link names it by.
    fn custom_source(
        ledger: &LedgerPricesFixture,
        name: &'static str,
        history: Option<crate::HistoryEndpoint>,
    ) -> &'static str {
        ledger.sources().add_custom(
            name.into(),
            crate::Endpoint {
                address: "https://rates.example".to_string().into(),
                request: "/{symbol}".to_string().into(),
                price_path: "/price".to_string().into(),
                auth: crate::PriceSourceAuth::None,
                headers: Vec::new().into(),
                batch: None,
                history: history.map(crate::HistoryRef::from),
            },
            Updates::Daily,
        );
        name
    }

    #[test]
    fn a_unit_is_fetched_by_its_linked_source_only_when_nothing_rules_it_out() {
        use crate::protocols::Unfetched;

        let ledger = ledger(Vec::new());
        ledger
            .sources()
            .add_custom("House".into(), None, Updates::Daily);
        let catalogue = ledger.sources().catalogue();
        let base = UnitId::SEED_AUD;

        let mut inactive = currency("EUR");
        inactive.is_active = false;
        let mut based = currency("EUR");
        based.id = base;
        let mut unlinked = currency("NZD");
        unlinked.link = None;
        let cases = [
            (inactive, Some(Unfetched::Inactive)),
            (based, Some(Unfetched::BaseUnit)),
            (unlinked, Some(Unfetched::NoLink)),
            (on("Nowhere", "GBP", "GBP"), Some(Unfetched::NotOnDevice)),
            (on("House", "BTC", "BTC"), Some(Unfetched::NoRequest)),
            (currency("EUR"), None),
        ];

        for (unit, reason) in cases {
            match (catalogue.fetching(&unit, base), reason) {
                (Fetching::Not(answered), Some(reason)) => {
                    assert_eq!(answered, reason, "{}", unit.code);
                }
                (Fetching::By { source, endpoint }, None) => {
                    assert_eq!(source.id, crate::FRANKFURTER);
                    assert_eq!(endpoint.address, "https://api.frankfurter.dev");
                }
                (answered, reason) => panic!("{}: {answered:?}, wanted {reason:?}", unit.code),
            }
        }
    }

    #[test]
    fn a_unit_with_accounts_opened_in_2019_asks_back_to_then_and_fills_what_comes() {
        let mut ledger = ledger(vec![currency("EUR")]);
        ledger.opened("EUR", Date::ymd(2019, 6, 5));

        assert_eq!(backfill(&ledger), 1);

        assert_eq!(
            ledger.urls(),
            [
                "https://api.frankfurter.dev/v2/rates?base=EUR&quotes=AUD&from=2019-06-03&to=2026-10-18"
            ],
            "from the week of the first Opened date to the end of last week"
        );
        ledger.answer_last(rates());

        assert_eq!(
            ledger.weeks("EUR"),
            [
                Date::ymd(2026, 9, 28),
                Date::ymd(2026, 10, 5),
                Date::ymd(2026, 10, 12)
            ]
        );
        assert_eq!(
            ledger.unit("EUR").prices[1].close,
            "1.6092".parse().expect("a decimal"),
            "each week closes on its last day's rate"
        );

        backfill(&ledger);
        assert_eq!(
            ledger.urls().len(),
            1,
            "the weeks that came back empty aren't asked again until the link changes"
        );
        ledger.edit_unit("EUR", |eur| {
            crate::fake::link_mut(eur).symbol = "eur".into()
        });
        backfill(&ledger);
        assert_eq!(ledger.urls().len(), 2, "a relinked Unit asks again");
    }

    #[test]
    fn a_custom_source_backfills_from_a_list_of_points_or_a_series_keyed_by_date() {
        let mut ledger = ledger(Vec::new());
        let points = custom_source(
            &ledger,
            "Points",
            Some(crate::HistoryEndpoint {
                request: "/points/{symbol}?from={from_unix}&to={to_unix}"
                    .to_string()
                    .into(),
                series_path: "/prices".to_string().into(),
                date_path: "/0".to_string().into(),
                price_path: "/1".to_string().into(),
                shape: crate::SeriesShape::Points,
            }),
        );
        let keyed = custom_source(
            &ledger,
            "Keyed",
            Some(crate::HistoryEndpoint {
                request: "/keyed/{symbol}?from={from}&to={to}".to_string().into(),
                series_path: "/rates".to_string().into(),
                date_path: "".into(),
                price_path: "/{quote}".to_string().into(),
                shape: crate::SeriesShape::Keyed,
            }),
        );
        ledger
            .ports()
            .borrow_mut()
            .units
            .units
            .extend([on(points, "EUR", "EUR"), on(keyed, "USD", "USD")]);
        ledger.edit_unit("EUR", |eur| eur.created_on = Some(Date::ymd(2026, 10, 7)));
        ledger.edit_unit("USD", |usd| usd.created_on = Some(Date::ymd(2026, 10, 7)));

        backfill(&ledger);
        let urls = ledger.urls();
        assert!(
            urls.contains(
                &"https://rates.example/points/EUR?from=1791072000&to=1792368000".to_string()
            ),
            "{urls:?}"
        );
        assert!(
            urls.contains(
                &"https://rates.example/keyed/USD?from=2026-10-05&to=2026-10-18".to_string()
            ),
            "{urls:?}"
        );
        for (id, request) in ledger.transport().requests() {
            let body = if request.url.contains("/points/") {
                // 6 and 13 October 2026, in milliseconds.
                r#"{"prices":[[1791244800000,1.61],[1791849600000,1.62]]}"#
            } else {
                r#"{"rates":{"2026-10-06":{"AUD":1.51},"2026-10-13T00:00:00Z":{"AUD":"1.52"}}}"#
            };
            ledger.land(ledger.transport().answer(id, ok(body)));
        }

        assert_eq!(
            ledger.weeks("EUR"),
            [Date::ymd(2026, 10, 5), Date::ymd(2026, 10, 12)]
        );
        assert_eq!(
            ledger.weeks("USD"),
            [Date::ymd(2026, 10, 5), Date::ymd(2026, 10, 12)]
        );
        assert_eq!(
            ledger.unit("USD").prices[1].close,
            "1.52".parse().expect("a decimal")
        );
    }

    #[test]
    fn a_custom_source_with_no_history_request_never_backfills() {
        let ledger = ledger(Vec::new());
        let plain = custom_source(&ledger, "Plain", None);
        ledger
            .ports()
            .borrow_mut()
            .units
            .units
            .push(on(plain, "EUR", "EUR"));
        ledger.edit_unit("EUR", |eur| eur.created_on = Some(Date::ymd(2026, 9, 30)));

        assert_eq!(backfill(&ledger), 0);

        assert!(ledger.urls().is_empty());
        assert!(
            !ledger
                .fetching()
                .borrow()
                .history_fetching(ledger.unit("EUR").id)
        );
    }

    #[test]
    fn a_unit_on_a_request_less_source_never_backfills() {
        let ledger = ledger(Vec::new());
        ledger
            .sources()
            .add_custom("House".into(), None, Updates::Daily);
        ledger
            .ports()
            .borrow_mut()
            .units
            .units
            .push(on("House", "EUR", "EUR"));
        ledger.edit_unit("EUR", |eur| eur.created_on = Some(Date::ymd(2026, 9, 30)));

        assert_eq!(backfill(&ledger), 0);
        assert!(ledger.urls().is_empty());
    }

    #[test]
    fn with_no_accounts_the_floor_is_the_units_creation_and_with_neither_nothing_is_asked() {
        let ledger = ledger(vec![currency("EUR"), currency("USD")]);
        ledger.edit_unit("EUR", |eur| eur.created_on = Some(Date::ymd(2026, 9, 30)));

        backfill(&ledger);

        assert_eq!(
            ledger.urls(),
            [
                "https://api.frankfurter.dev/v2/rates?base=EUR&quotes=AUD&from=2026-09-28&to=2026-10-18"
            ],
            "usd has no Accounts and no creation date"
        );
    }

    #[test]
    fn a_hand_set_week_and_one_synced_meanwhile_are_never_overwritten() {
        let mut ledger = ledger(vec![currency("EUR")]);
        ledger.opened("EUR", Date::ymd(2026, 9, 28));
        let hand_set = WeeklyPrice {
            week: Date::ymd(2026, 9, 28),
            close: "9.99".parse().expect("a decimal"),
            open: None,
            high: None,
            low: None,
            written_at: now() - Duration::from_hours(20 * 24),
        };
        ledger.edit_unit("EUR", |eur| eur.prices.push(hand_set.clone()));

        backfill(&ledger);
        assert_eq!(
            ledger.urls(),
            [
                "https://api.frankfurter.dev/v2/rates?base=EUR&quotes=AUD&from=2026-10-05&to=2026-10-18"
            ],
            "only the empty weeks are asked for"
        );
        let synced = WeeklyPrice {
            week: Date::ymd(2026, 10, 12),
            close: "8.88".parse().expect("a decimal"),
            ..hand_set.clone()
        };
        ledger.edit_unit("EUR", |eur| eur.prices.push(synced.clone()));
        ledger.answer_last(rates());

        let eur = ledger.unit("EUR");
        assert_eq!(eur.prices.len(), 3);
        assert!(eur.prices.contains(&hand_set), "the hand-set week stays");
        assert!(
            eur.prices.contains(&synced),
            "the week synced meanwhile wins"
        );
    }

    #[test]
    fn coingecko_asks_only_as_far_back_as_its_history_depth() {
        let mut eth = on(COINGECKO, "ETH", "ethereum");
        eth.kind = UnitKind::Crypto;
        let ledger = ledger(vec![eth]);
        ledger.opened("ETH", Date::ymd(2019, 6, 5));

        backfill(&ledger);

        let urls = ledger.urls();
        let eth: Vec<_> = urls.iter().filter(|url| url.contains("ethereum")).collect();
        assert_eq!(
            eth,
            [
                "https://api.coingecko.com/api/v3/coins/ethereum/market_chart/range?vs_currency=aud&from=2025-10-27&to=2026-10-18&interval=daily"
            ]
        );
    }

    #[test]
    fn a_unit_not_on_this_device_never_backfills_on_open() {
        let ledger = ledger(vec![on("Gone broker", "EUR", "EUR")]);
        ledger.opened("EUR", Date::ymd(2026, 9, 28));

        assert_eq!(backfill(&ledger), 0);
        assert_eq!(ledger.urls(), Vec::<String>::new());
        assert!(
            !ledger
                .fetching()
                .borrow()
                .history_fetching(ledger.unit("EUR").id)
        );
    }

    #[test]
    fn a_unit_with_no_link_is_never_planned_backfilled_or_out_of_date() {
        let mut by_hand = currency("NZD");
        by_hand.link = None;
        let a_year_ago = now() - Duration::from_hours(24 * 365);
        by_hand.record_price(
            "0.91".parse().expect("a decimal"),
            a_year_ago.date_utc(),
            a_year_ago,
        );
        let mut ledger = ledger(vec![by_hand]);
        ledger.opened("NZD", Date::ymd(2025, 9, 1));

        ledger.check();
        backfill(&ledger);

        let nzd = ledger.unit("NZD");
        assert!(
            ledger.urls().iter().all(|url| !url.contains("NZD")),
            "{:?}",
            ledger.urls()
        );
        assert!(!ledger.fetching().borrow().history_fetching(nzd.id));
        let catalogue = ledger.sources().catalogue();
        let updates = catalogue.linked_unit(&nzd).map(|source| source.updates);
        assert!(!nzd.is_out_of_date(updates, now()));
    }

    #[test]
    fn no_source_deactivated_base_and_manual_only_units_never_backfill_on_open() {
        let mut gone = currency("GBP");
        gone.is_active = false;
        let mut by_hand = currency("NZD");
        by_hand.link = None;
        let mut ledger = ledger(vec![gone, by_hand, on(YAHOO_FINANCE, "BHP", "BHP.AX")]);
        for code in ["GBP", "NZD", "AUD", "BHP"] {
            ledger.opened(code, Date::ymd(2026, 9, 28));
        }
        ledger
            .sources()
            .push(PriceSourceRecord::BuiltIn(BuiltInOverride {
                id: YAHOO_FINANCE,
                name: "Yahoo Finance".into(),
                updates: Updates::ManualOnly,
            }));

        backfill(&ledger);
        assert_eq!(ledger.urls(), Vec::<String>::new());

        FetchNow {
            id: ledger.unit("BHP").id,
        }
        .run(
            &*ledger.ports().borrow(),
            &mut ledger.fetching().borrow_mut(),
            now(),
        )
        .expect("sent");
        ledger.answer_last(ok(include_str!("../../fixtures/prices/yahoo_chart.json")));
        assert!(
            ledger
                .urls()
                .last()
                .is_some_and(|url| url.contains("period1=")),
            "a Manual only source backfills through fetch now"
        );
    }

    #[test]
    fn one_history_request_per_source_at_a_time_oldest_gap_first() {
        let mut ledger = ledger(vec![
            currency("EUR"),
            currency("USD"),
            on(COINGECKO, "ETH", "ethereum"),
        ]);
        ledger.opened("EUR", Date::ymd(2026, 9, 28));
        ledger.opened("USD", Date::ymd(2026, 9, 14));
        ledger.opened("ETH", Date::ymd(2026, 9, 28));

        assert_eq!(backfill(&ledger), 3);

        let urls = ledger.urls();
        assert_eq!(urls.len(), 2, "one to Frankfurter, one to CoinGecko");
        assert!(urls[0].contains("base=USD"), "usd's gap is the oldest");
        assert!(urls[1].contains("ethereum"), "sources run side by side");
        assert!(
            ledger
                .fetching()
                .borrow()
                .history_fetching(ledger.unit("USD").id)
        );

        let (usd, _) = ledger.transport().requests()[0].clone();
        ledger.land(ledger.transport().answer(usd, rates()));
        assert!(ledger.urls()[2].contains("base=EUR"), "then eur's");
    }

    /// The scheduled check, over the facade.
    mod check {
        use std::rc::Rc;
        use std::time::Duration;

        use lib_core::{PriceSourceId, UnitId};

        use super::*;
        use crate::fake::{FakeTransport, InMemoryPorts};
        use crate::fetching::Landing;
        use crate::{FRANKFURTER, Precision};

        fn today() -> Date {
            Date::ymd(2026, 10, 21)
        }

        fn unit(code: &str, kind: UnitKind, source: PriceSourceId, symbol: &str) -> UnitRow {
            use crate::entity::LinkKeyOf as _;
            UnitRow::new(
                code.into(),
                code.into(),
                kind,
                Precision::of_kind(kind),
                UnitId::SEED_AUD,
                Some(PriceLink {
                    source: source.link_key(),
                    symbol: symbol.into(),
                }),
            )
        }

        struct Check {
            ports: InMemoryPorts,
            sources: Rc<crate::fake::InMemoryPriceSourcesFile>,
            transport: FakeTransport,
            fetching: PriceFetching,
        }

        /// The sample, its btc priced five minutes before [`now`], with `units` added.
        fn on(units: Vec<UnitRow>) -> Check {
            let mut ports = InMemoryPorts::sample(now());
            ports.units.units.extend(units);
            let transport = FakeTransport::default();
            let sources = Rc::new(crate::fake::InMemoryPriceSourcesFile::default());
            let fetching = PriceFetching::new(Rc::new(transport.clone()), sources.clone());
            Check {
                ports,
                sources,
                transport,
                fetching,
            }
        }

        impl Check {
            fn run(&mut self) -> Vec<PriceSourceId> {
                self.fetching.check(&self.ports, today(), now())
            }
        }

        #[test]
        fn a_unit_not_on_this_device_is_never_planned_into_a_round() {
            let mut eur = unit("EUR", UnitKind::Currency, FRANKFURTER, "EUR");
            crate::fake::link_mut(&mut eur).source = "Gone broker".into();
            let mut check = on(vec![eur]);

            assert_eq!(check.run(), Vec::<PriceSourceId>::new());
            assert_eq!(check.transport.urls(), Vec::<String>::new());
        }

        #[test]
        fn a_unit_on_a_request_less_source_is_never_planned_into_a_round() {
            let mut house = unit("HOUSE", UnitKind::Custom, FRANKFURTER, "");
            crate::fake::link_mut(&mut house).source = "House".into();
            let mut check = on(vec![house]);
            check
                .sources
                .add_custom("House".into(), None, Updates::Every15Minutes);

            assert_eq!(check.run(), Vec::<PriceSourceId>::new());
            assert_eq!(check.transport.urls(), Vec::<String>::new());
        }

        #[test]
        fn every_due_unit_is_fetched_one_round_per_source() {
            let mut check = on(vec![
                unit("USD", UnitKind::Currency, FRANKFURTER, "USD"),
                unit("ETH", UnitKind::Crypto, COINGECKO, "ethereum"),
                unit("EUR", UnitKind::Currency, FRANKFURTER, "EUR"),
            ]);

            let started = check.run();

            assert_eq!(started, [COINGECKO, FRANKFURTER]);
            assert_eq!(
                check.transport.urls(),
                [
                    "https://api.coingecko.com/api/v3/simple/price?ids=ethereum&vs_currencies=aud",
                    "https://api.frankfurter.dev/v2/rate/EUR/AUD",
                    "https://api.frankfurter.dev/v2/rate/USD/AUD",
                ],
                "btc, priced five minutes ago on a 15-minute source, isn't due"
            );
            assert_eq!(check.fetching.in_flight(), 3);
        }

        #[test]
        fn coingeckos_due_units_go_out_in_one_batch() {
            let mut check = on(vec![
                unit("SOL", UnitKind::Crypto, COINGECKO, "solana"),
                unit("ETH", UnitKind::Crypto, COINGECKO, "ethereum"),
            ]);

            assert_eq!(check.run(), [COINGECKO]);

            assert_eq!(
                check.transport.urls(),
                [
                    "https://api.coingecko.com/api/v3/simple/price?ids=ethereum,solana&vs_currencies=aud"
                ],
                "btc, priced five minutes ago, isn't due"
            );
            assert_eq!(check.fetching.in_flight(), 1);
            let sol = check
                .ports
                .units
                .units
                .iter()
                .find(|unit| unit.code == "SOL")
                .expect("the Unit added under SOL")
                .id;
            assert!(check.fetching.fetching(sol));
        }

        #[test]
        fn a_round_queued_behind_the_call_rate_is_in_flight_so_the_next_check_skips_it() {
            let mut check = on(vec![unit("ETH", UnitKind::Crypto, COINGECKO, "ethereum")]);
            let btc = FetchNow {
                id: UnitId::SEED_BTC,
            };
            // CoinGecko keyless takes 5 calls a minute: five asked-for fetches fill the window.
            for _ in 0..5 {
                btc.run(&check.ports, &mut check.fetching, now())
                    .expect("sent");
                let answer = check.transport.answer_last(200, r#"{"bitcoin":{"aud":1}}"#);
                let landing = check.fetching.land(
                    answer,
                    now(),
                    &lib_core::Clock::fixed(today()),
                    &check.ports,
                );
                let Landing::Prices { prices, .. } = landing else {
                    panic!("a round of one lands its price");
                };
                crate::interactor::RecordFetchedPrices {
                    prices,
                    today: today(),
                    at: now(),
                }
                .run(&mut check.ports.units);
            }

            assert_eq!(check.run(), [COINGECKO], "eth's round starts, queued");
            assert_eq!(check.transport.urls().len(), 5, "and nothing more goes out");

            assert!(check.run().is_empty(), "the queued round is in flight");
            assert_eq!(check.transport.urls().len(), 5);
        }

        #[test]
        fn a_source_with_a_round_in_flight_is_skipped_and_the_others_still_fetch() {
            let mut check = on(vec![unit("EUR", UnitKind::Currency, FRANKFURTER, "EUR")]);
            check.run();
            check
                .ports
                .units
                .units
                .push(unit("ETH", UnitKind::Crypto, COINGECKO, "ethereum"));

            let started = check.run();

            assert_eq!(started, [COINGECKO]);
            assert_eq!(check.transport.urls().len(), 2, "eur's round is still out");
        }

        #[test]
        fn a_unit_on_a_fresh_price_is_left_until_its_interval_passes() {
            let mut eur = unit("EUR", UnitKind::Currency, FRANKFURTER, "EUR");
            eur.record_price(
                "1.65".parse().expect("a decimal"),
                today(),
                now() - Duration::from_hours(23),
            );
            let mut check = on(vec![eur]);

            assert!(check.run().is_empty());
            assert!(check.transport.requests().is_empty());
        }

        #[test]
        fn no_source_deactivated_manual_only_and_base_units_are_never_fetched() {
            let mut inactive = unit("EUR", UnitKind::Currency, FRANKFURTER, "EUR");
            inactive.is_active = false;
            let mut by_hand = unit("GOLD", UnitKind::Commodity, FRANKFURTER, "");
            by_hand.link = None;
            let mut check = on(vec![
                inactive,
                by_hand,
                unit("ETH", UnitKind::Crypto, COINGECKO, "ethereum"),
            ]);
            check
                .sources
                .push(PriceSourceRecord::BuiltIn(BuiltInOverride {
                    id: COINGECKO,
                    name: "CoinGecko".into(),
                    updates: Updates::ManualOnly,
                }));
            // The base, aud, linked to a fetching source it can't price itself on.
            let base = check
                .ports
                .units
                .units
                .iter_mut()
                .find(|unit| unit.id == UnitId::SEED_AUD)
                .expect("aud");
            base.link = Some(PriceLink {
                source: "frankfurter".into(),
                symbol: "AUD".into(),
            });

            assert!(check.run().is_empty());
            assert!(check.transport.requests().is_empty());
        }
    }
}
