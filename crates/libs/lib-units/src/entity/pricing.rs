//! What `lib-units` sees of pricing (ADR-0077's amendment "what lib-units sees of pricing"): the
//! [`UnitPricing`](crate::UnitPricing) port's value types, which `lib-prices` builds from the
//! device's Price Sources and its fetching, and the few facts about a link every Client shares
//! (the built-ins' keys, how often a source updates, the grains a Unit's prices show at). The
//! sources themselves, and all fetching, are `lib-prices`'.

use std::time::Duration;

use lib_core::{Date, LocalDateTime, Money, PriceSourceId, Timestamp, UnitId, UnitKind};

use super::{PriceLink, UnitRow};

/// The fixed keys a link names the built-in sources by, which `lib-prices`' built-in table holds
/// and a test there keeps in step: a link naming one is never a Custom source's name. A link names
/// a built-in by its own fixed key and a Custom source by its name (ADR-0043's amendment "a Custom
/// source is named, and a Unit keeps a link to a source this device lacks"), never by a
/// [`PriceSourceId`], so it means the same source on every device.
pub const BUILT_IN_KEYS: &[&str] = &["coingecko", "yahoo-finance", "frankfurter"];

/// How often a source is asked for a new price.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Updates {
    Every15Minutes,
    Hourly,
    Daily,
    ManualOnly,
}

impl Updates {
    /// How long a fetched price stays fresh before the source is asked again; `None` for Manual
    /// only, which is never asked on schedule. Daily is 24 hours elapsed, not a calendar day.
    pub fn interval(self) -> Option<Duration> {
        match self {
            Self::Every15Minutes => Some(Duration::from_mins(15)),
            Self::Hourly => Some(Duration::from_hours(1)),
            Self::Daily => Some(Duration::from_hours(24)),
            Self::ManualOnly => None,
        }
    }
}

/// Whether two Custom source names are the same name: trimmed, ignoring case, by `lib_core`'s one rule.
pub fn same_name(a: &str, b: &str) -> bool {
    lib_core::name_key::same_name(a, b)
}

/// Whether a link naming `key` names the source called `link_key`: a fixed key exactly, a Custom
/// source's name trimmed and ignoring case, as its uniqueness is judged.
pub fn link_names(link_key: &str, key: &str) -> bool {
    if is_fixed_key(link_key) {
        link_key == key
    } else {
        same_name(link_key, key)
    }
}

/// Whether `key` is a built-in's fixed key, which a link names exactly.
pub fn is_fixed_key(key: &str) -> bool {
    BUILT_IN_KEYS.contains(&key)
}

/// How finely the Unit prices view shows a Unit's prices: its Weekly Prices from the Ledger, or
/// the Daily or Hourly Prices its source offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Grain {
    Week,
    Day,
    Hour,
}

impl Grain {
    /// The grain after this one among `offered`, Week → Day → Hour → Week, skipping the grains a
    /// source lacks; itself when it is the only one.
    pub fn next_in(self, offered: &[Grain]) -> Grain {
        let order = [Grain::Week, Grain::Day, Grain::Hour];
        let at = order.iter().position(|grain| *grain == self).unwrap_or(0);
        (1..=order.len())
            .map(|step| order[(at + step) % order.len()])
            .find(|grain| offered.contains(grain))
            .unwrap_or(self)
    }
}

/// The days a Day window holds: 13 weeks, about 3 months.
const DAY_WINDOW_DAYS: i32 = 91;
/// The days an Hour window holds.
const HOUR_WINDOW_DAYS: i32 = 7;

/// The first and last day of the Day or Hour window `steps` steps before the one ending `today`:
/// a Day window is 13 weeks stepped a week, an Hour window 7 days stepped a day. Week windows are
/// the Unit prices view's own.
pub fn window(grain: Grain, today: Date, steps: u32) -> (Date, Date) {
    let (days, step): (i32, i32) = match grain {
        Grain::Hour => (HOUR_WINDOW_DAYS, 1),
        Grain::Day | Grain::Week => (DAY_WINDOW_DAYS, 7),
    };
    let steps = i32::try_from(steps).unwrap_or(i32::MAX);
    let last = today.add_days(-step.saturating_mul(steps));
    (last.add_days(-(days - 1)), last)
}

/// One Daily or Hourly Price (`GLOSSARY.md`): the start of its day or hour, and a close with an
/// optional open, high and low, as a Weekly Price has. Shown, never stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinePrice {
    pub start: LocalDateTime,
    pub open: Option<Money>,
    pub high: Option<Money>,
    pub low: Option<Money>,
    pub close: Money,
}

/// A Price Source on this device as the Units Presenters read it: what a link names it by, what it
/// shows on a Unit's pane, and what it offers the Unit prices view. `lib-prices` builds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PricingSource {
    /// The source's id, the Unit form's Source select value.
    pub id: PriceSourceId,
    /// What a link names it by: a built-in's fixed key, a Custom source's name.
    pub link_key: String,
    pub name: String,
    /// The Unit Kinds it can price.
    pub kinds: Vec<UnitKind>,
    pub updates: Updates,
    /// The grains the Unit prices view can show its Units at, Week first.
    pub grains: Vec<Grain>,
    /// How many days back each of its finer grains reaches; a grain absent reaches without limit.
    pub reach: Vec<(Grain, u32)>,
    /// What its provider's terms ask shown on every Unit it prices.
    pub attribution: Option<String>,
    /// Where it is asked, the pane's URL fact; `None` for a source with no request.
    pub address: Option<String>,
    /// A Custom source's note, where a person looks its Units' hand prices up; `None` for a
    /// built-in or a Custom source with none.
    pub note: Option<String>,
    /// Whether it has a history request, without which a Unit on it never backfills.
    pub has_history: bool,
}

impl PricingSource {
    /// Whether it has a request at all; a Custom source with none is only ever priced by hand.
    pub fn has_request(&self) -> bool {
        self.address.is_some()
    }

    /// Whether a link naming `key` names this source: a fixed key exactly, a Custom source's name
    /// trimmed and ignoring case, as its uniqueness is judged.
    pub fn is_named_by(&self, key: &str) -> bool {
        link_names(&self.link_key, key)
    }

    /// Whether it can price a Unit of `kind`.
    pub fn prices(&self, kind: UnitKind) -> bool {
        self.kinds.contains(&kind)
    }

    /// How many days back its `grain` reaches; `None` for no limit.
    pub fn reach(&self, grain: Grain) -> Option<u32> {
        self.reach
            .iter()
            .find(|(reaching, _)| *reaching == grain)
            .map(|(_, days)| *days)
    }
}

/// How a Unit is priced on this device, its link resolved once: every check a Units Presenter
/// makes of a Unit's pricing reads it rather than looking the source up again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PricingState {
    /// No link: priced by hand.
    NoSource,
    /// A link to a source this device lacks: not priced by hand, nor fetched, until it is added.
    NotOnDevice,
    /// A link to a source on this device with no request, which never fetches.
    ByHand(PricingSource),
    /// A link to a source on this device with a request.
    Fetched(PricingSource),
}

/// The source among `sources` that `link` names.
pub(crate) fn find_linked(sources: &[PricingSource], link: &PriceLink) -> Option<PricingSource> {
    sources.iter().find(|source| link.names(source)).cloned()
}

impl PricingState {
    /// `unit`'s state, `linked` finding the source on this device its link names.
    pub(crate) fn resolve(
        unit: &UnitRow,
        linked: impl FnOnce(&PriceLink) -> Option<PricingSource>,
    ) -> Self {
        let Some(link) = unit.link.as_ref() else {
            return Self::NoSource;
        };
        linked(link).map_or(Self::NotOnDevice, Self::on_device)
    }

    /// The state of a link to `source`, a source on this device: fetched with a request, by hand
    /// without one.
    pub(crate) fn on_device(source: PricingSource) -> Self {
        if source.has_request() {
            Self::Fetched(source)
        } else {
            Self::ByHand(source)
        }
    }

    /// `unit`'s state among `sources`, the sources on this device a view already read.
    pub(crate) fn among(unit: &UnitRow, sources: &[PricingSource]) -> Self {
        Self::resolve(unit, |link| find_linked(sources, link))
    }

    /// Whether nothing but a person prices it: no source, or a source with no request.
    pub fn priced_by_hand(&self) -> bool {
        matches!(self, Self::NoSource | Self::ByHand(_))
    }

    /// Whether its link names a source this device lacks.
    pub fn not_on_device(&self) -> bool {
        matches!(self, Self::NotOnDevice)
    }

    /// The source on this device its link names.
    pub fn source(&self) -> Option<&PricingSource> {
        match self {
            Self::ByHand(source) | Self::Fetched(source) => Some(source),
            Self::NoSource | Self::NotOnDevice => None,
        }
    }

    /// The source on this device its link names, when that source has a request: the one a
    /// fetch, Fetch price now or a backfill asks.
    pub fn fetched(&self) -> Option<&PricingSource> {
        match self {
            Self::Fetched(source) => Some(source),
            Self::NoSource | Self::NotOnDevice | Self::ByHand(_) => None,
        }
    }
}

/// What a [`UnitPricing`](crate::UnitPricing) adapter knows of a Unit's fetching on this Client,
/// read only by [`PricingStatus`]'s constructor: whether its one fetchable rule fetches the Unit,
/// and its fetch and backfill.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FetchFacts {
    /// Whether the Unit can be fetched now: Fetch price now is offered on it.
    pub fetchable: bool,
    pub fetch: UnitFetch,
    pub backfill: UnitBackfill,
}

/// A Unit's pricing on this device, resolved once for every check a Units Presenter makes: which
/// actions it offers, whether its price is Out of date or due, and how its last fetch and backfill
/// went. Only `lib-units` builds it, through [`UnitPricing::status`](crate::UnitPricing::status),
/// and it holds fetch facts only for a fetched Unit that isn't the base Unit, which has no price.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PricingStatus {
    state: PricingState,
    is_base: bool,
    out_of_date: bool,
    fetchable: bool,
    facts: Option<(UnitFetch, UnitBackfill)>,
}

impl PricingStatus {
    /// `unit`'s status in `state`, with `base` the base Unit at `now`. `facts` is asked only of a
    /// fetched Unit that isn't the base, since no other Unit is ever fetched.
    pub(crate) fn resolve(
        unit: &UnitRow,
        base: UnitId,
        now: Timestamp,
        state: PricingState,
        facts: impl FnOnce() -> FetchFacts,
    ) -> Self {
        let is_base = unit.id == base;
        let out_of_date =
            !is_base && unit.is_out_of_date(state.source().map(|source| source.updates), now);
        let facts = (!is_base && state.fetched().is_some()).then(facts);
        Self {
            state,
            is_base,
            out_of_date,
            fetchable: facts.as_ref().is_some_and(|facts| facts.fetchable),
            facts: facts.map(|facts| (facts.fetch, facts.backfill)),
        }
    }

    /// How the Unit is priced on this device.
    pub fn state(&self) -> &PricingState {
        &self.state
    }

    /// Whether Set price is offered: nothing but a person prices it, and it isn't the base Unit,
    /// which has no price since everything is valued in it.
    pub fn offers_set_price(&self) -> bool {
        self.state.priced_by_hand() && !self.is_base
    }

    /// Whether Fetch price now is offered: the adapter's fetchable rule fetches it.
    pub fn offers_fetch(&self) -> bool {
        self.fetchable
    }

    /// Whether its last price is Out of date (`GLOSSARY.md`) on the source its link names; never
    /// for the base Unit, a Unit with no source or no price.
    pub fn out_of_date(&self) -> bool {
        self.out_of_date
    }

    /// Whether it is Out of date on a request-less source, which no fetch fails on: its price is
    /// due by hand.
    pub fn price_due(&self) -> bool {
        self.out_of_date && matches!(self.state, PricingState::ByHand(_))
    }

    /// Whether this Client's last fetch of it failed.
    pub fn fetch_failed(&self) -> bool {
        self.fetch().is_some_and(UnitFetch::failed)
    }

    /// Whether a fetch of it is asked for now.
    pub fn fetch_asked(&self) -> bool {
        self.fetch().is_some_and(|fetch| fetch.asked)
    }

    /// How this Client's last fetch of it went.
    pub fn last_fetch(&self) -> Option<&LastFetched> {
        self.fetch().and_then(|fetch| fetch.last.as_ref())
    }

    /// Its backfill on this Client, `None` when it is never fetched.
    pub fn backfill(&self) -> Option<&UnitBackfill> {
        self.facts.as_ref().map(|(_, backfill)| backfill)
    }

    /// The source fetching it when that source has no history request, so it never backfills
    /// (ADR-0043's amendment "a Custom source's history request"); `None` for the base Unit and a
    /// Unit on a source with one. A Unit on a source with no request is priced by hand, every week
    /// alike, so it has none to name.
    pub fn no_history(&self) -> Option<&PricingSource> {
        self.facts
            .as_ref()
            .and(self.state.fetched())
            .filter(|source| !source.has_history)
    }

    fn fetch(&self) -> Option<&UnitFetch> {
        self.facts.as_ref().map(|(fetch, _)| fetch)
    }
}

/// How this Client's last fetch of a Unit went, with times, so the Units Presenters render "… ago"
/// and "tries again in …" at each redraw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LastFetched {
    Fetched {
        at: Timestamp,
    },
    Failed {
        at: Timestamp,
        /// The failure's name and detail, rendered by `lib-prices`: `Not found: Yahoo Finance has
        /// no BHP.AX in AUD`.
        reason: String,
        retry_at: Timestamp,
    },
}

/// A Unit's fetch on this Client: whether one is asked for now, and how the last one went.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnitFetch {
    pub asked: bool,
    pub last: Option<LastFetched>,
}

impl UnitFetch {
    /// Whether the last fetch failed.
    pub fn failed(&self) -> bool {
        matches!(self.last, Some(LastFetched::Failed { .. }))
    }
}

/// A Unit's backfill on this Client: whether its history request is out, and why the last one
/// failed with when it is tried again.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnitBackfill {
    pub asked: bool,
    /// The failure's name, rendered by `lib-prices`, and when it is tried again.
    pub failed: Option<(String, Timestamp)>,
}

/// What the Unit prices view has of a Unit's Daily or Hourly Prices in a window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FineState {
    /// Never asked on this link.
    Unasked,
    /// Asked and not yet back: waiting out a `Retry-After` for so many whole seconds, else 0.
    Fetching {
        waiting: i64,
    },
    /// Why it failed, rendered by `lib-prices`: `Yahoo Finance has no BHP.AX in AUD`.
    Failed {
        reason: String,
    },
    Shown(Vec<FinePrice>),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_names_matches_a_fixed_key_exactly_and_a_custom_name_loosely() {
        let fixed = "yahoo-finance";
        assert!(is_fixed_key(fixed));
        assert!(link_names(fixed, fixed));
        assert!(!link_names(fixed, " Yahoo-Finance "));
        assert!(link_names("Ölbot", " ölBOT "));
        assert!(!link_names("Broker", "Brokers"));
    }

    #[test]
    fn same_name_folds_unicode_and_trims_but_not_plurals() {
        assert!(same_name("Ölbot", " ölbot "));
        assert!(!same_name("Broker", "Brokers"));
    }

    #[test]
    fn z_cycles_week_day_hour_skipping_what_a_source_lacks() {
        let all = [Grain::Week, Grain::Day, Grain::Hour];
        assert_eq!(Grain::Week.next_in(&all), Grain::Day);
        assert_eq!(Grain::Day.next_in(&all), Grain::Hour);
        assert_eq!(Grain::Hour.next_in(&all), Grain::Week);
        let daily = [Grain::Week, Grain::Day];
        assert_eq!(Grain::Day.next_in(&daily), Grain::Week);
        assert_eq!(Grain::Week.next_in(&[Grain::Week]), Grain::Week);
    }

    #[test]
    fn a_day_window_is_13_weeks_stepped_a_week_and_an_hour_window_7_days_stepped_a_day() {
        let today = Date::ymd(2026, 10, 21);
        assert_eq!(
            window(Grain::Day, today, 0),
            (Date::ymd(2026, 7, 23), Date::ymd(2026, 10, 21))
        );
        assert_eq!(
            window(Grain::Day, today, 1),
            (Date::ymd(2026, 7, 16), Date::ymd(2026, 10, 14))
        );
        assert_eq!(
            window(Grain::Hour, today, 0),
            (Date::ymd(2026, 10, 15), Date::ymd(2026, 10, 21))
        );
        assert_eq!(
            window(Grain::Hour, today, 2),
            (Date::ymd(2026, 10, 13), Date::ymd(2026, 10, 19))
        );
    }

    #[test]
    fn a_fixed_key_is_named_exactly_and_a_custom_name_trimmed_ignoring_case() {
        let source = |link_key: &str| PricingSource {
            id: PriceSourceId::new(),
            link_key: link_key.to_string(),
            name: link_key.to_string(),
            kinds: Vec::new(),
            updates: Updates::Daily,
            grains: vec![Grain::Week],
            note: None,
            reach: Vec::new(),
            attribution: None,
            address: None,
            has_history: false,
        };
        assert!(source("coingecko").is_named_by("coingecko"));
        assert!(!source("coingecko").is_named_by(" CoinGecko"));
        assert!(source("My broker").is_named_by(" my BROKER "));
    }

    mod status {
        //! A Unit's pricing status, one case each, through the port's provided `status`.

        use lib_core::{Money, TimeOfDay};

        use super::*;
        use crate::fake::{FakeUnitPricing, custom_source, request_less_source};
        use crate::{Precision, UnitPricing as _};

        fn now() -> Timestamp {
            Timestamp::at(Date::ymd(2026, 12, 9), TimeOfDay::hms(12, 0, 0))
        }

        fn hours_ago(hours: u64) -> Timestamp {
            now() - Duration::from_hours(hours)
        }

        /// The device's sources: a request-less one updating `updates`, and one with a request.
        fn pricing(updates: Updates) -> FakeUnitPricing {
            FakeUnitPricing::holding(vec![
                PricingSource {
                    updates,
                    ..request_less_source("Ledger book")
                },
                custom_source("My broker", "https://broker.example"),
            ])
            .fetching()
        }

        /// A Unit on the source `source` names, last priced at `priced`, or never.
        fn unit(source: Option<&str>, priced: Option<Timestamp>) -> UnitRow {
            let mut unit = UnitRow::new(
                "XYZ".into(),
                "Xyz".into(),
                UnitKind::Equity,
                Precision::of_kind(UnitKind::Equity),
                UnitId::SEED_AUD,
                source.map(|source| PriceLink {
                    source: source.to_string(),
                    symbol: "XYZ".to_string(),
                }),
            );
            if let Some(at) = priced {
                unit.record_price(
                    Money("1".parse().expect("a decimal")),
                    Date::ymd(2026, 12, 9),
                    at,
                );
            }
            unit
        }

        /// What the status says, in one tuple a case compares whole.
        fn reads(status: &PricingStatus) -> (bool, bool, bool, bool, bool) {
            (
                status.offers_set_price(),
                status.offers_fetch(),
                status.out_of_date(),
                status.price_due(),
                status.fetch_failed(),
            )
        }

        #[test]
        fn a_unit_with_no_source_offers_set_price_and_is_never_out_of_date() {
            let status = pricing(Updates::Daily).status(
                &unit(None, Some(hours_ago(24 * 365))),
                UnitId::SEED_AUD,
                now(),
            );
            assert_eq!(status.state(), &PricingState::NoSource);
            assert_eq!(reads(&status), (true, false, false, false, false));
            assert_eq!(status.backfill(), None);
        }

        #[test]
        fn a_unit_not_on_this_device_offers_neither_set_price_nor_fetch() {
            let status = pricing(Updates::Daily).status(
                &unit(Some("Gone broker"), Some(hours_ago(24 * 365))),
                UnitId::SEED_AUD,
                now(),
            );
            assert!(status.state().not_on_device());
            assert_eq!(reads(&status), (false, false, false, false, false));
        }

        #[test]
        fn a_request_less_source_fresh_offers_set_price_with_no_reminder() {
            let status = pricing(Updates::Daily).status(
                &unit(Some("Ledger book"), Some(hours_ago(47))),
                UnitId::SEED_AUD,
                now(),
            );
            assert_eq!(reads(&status), (true, false, false, false, false));
        }

        #[test]
        fn a_request_less_source_past_twice_its_interval_is_out_of_date_and_its_price_due() {
            let status = pricing(Updates::Daily).status(
                &unit(Some("Ledger book"), Some(hours_ago(49))),
                UnitId::SEED_AUD,
                now(),
            );
            assert_eq!(reads(&status), (true, false, true, true, false));
        }

        #[test]
        fn a_request_less_source_updating_manual_only_is_never_due() {
            let status = pricing(Updates::ManualOnly).status(
                &unit(Some("Ledger book"), Some(hours_ago(24 * 365))),
                UnitId::SEED_AUD,
                now(),
            );
            assert_eq!(reads(&status), (true, false, false, false, false));
        }

        #[test]
        fn a_fetched_source_fresh_offers_fetch_now_with_its_last_fetch() {
            let pricing = pricing(Updates::Daily);
            let unit = unit(Some("My broker"), Some(hours_ago(47)));
            let fetched = UnitFetch {
                asked: false,
                last: Some(LastFetched::Fetched { at: hours_ago(47) }),
            };
            pricing.set_fetch(unit.id, fetched.clone());

            let status = pricing.status(&unit, UnitId::SEED_AUD, now());

            assert_eq!(reads(&status), (false, true, false, false, false));
            assert_eq!(status.last_fetch(), fetched.last.as_ref());
            assert_eq!(status.backfill(), Some(&UnitBackfill::default()));
        }

        #[test]
        fn a_fetched_source_past_twice_its_interval_is_out_of_date_but_no_price_is_due() {
            let status = pricing(Updates::Daily).status(
                &unit(Some("My broker"), Some(hours_ago(49))),
                UnitId::SEED_AUD,
                now(),
            );
            assert_eq!(reads(&status), (false, true, true, false, false));
        }

        #[test]
        fn a_fetched_source_whose_last_fetch_failed_says_so() {
            let pricing = pricing(Updates::Daily);
            let unit = unit(Some("My broker"), Some(hours_ago(1)));
            pricing.set_fetch(
                unit.id,
                UnitFetch {
                    asked: false,
                    last: Some(LastFetched::Failed {
                        at: hours_ago(1),
                        reason: "Offline".to_string(),
                        retry_at: now(),
                    }),
                },
            );

            let status = pricing.status(&unit, UnitId::SEED_AUD, now());

            assert_eq!(reads(&status), (false, true, false, false, true));
        }

        #[test]
        fn a_unit_never_priced_is_never_reminded() {
            let pricing = pricing(Updates::Every15Minutes);
            for source in [None, Some("Ledger book"), Some("My broker")] {
                let status = pricing.status(&unit(source, None), UnitId::SEED_AUD, now());
                assert!(!status.out_of_date(), "{source:?}");
                assert!(!status.price_due(), "{source:?}");
            }
        }

        #[test]
        fn the_base_unit_offers_no_price_and_carries_no_fetch_facts() {
            let pricing = pricing(Updates::Daily);
            for source in [None, Some("Ledger book"), Some("My broker")] {
                let base = unit(source, Some(hours_ago(24 * 365)));
                pricing.set_fetch(
                    base.id,
                    UnitFetch {
                        asked: true,
                        last: Some(LastFetched::Failed {
                            at: hours_ago(1),
                            reason: "Offline".to_string(),
                            retry_at: now(),
                        }),
                    },
                );

                let status = pricing.status(&base, base.id, now());

                assert_eq!(
                    reads(&status),
                    (false, false, false, false, false),
                    "{source:?}"
                );
                assert!(!status.fetch_asked(), "{source:?}");
                assert_eq!(status.last_fetch(), None, "{source:?}");
                assert_eq!(status.backfill(), None, "{source:?}");
            }
        }

        #[test]
        fn a_unit_off_its_fetched_source_carries_no_fetch_facts() {
            let pricing = pricing(Updates::Daily);
            let unit = unit(Some("Ledger book"), Some(hours_ago(1)));
            pricing.set_fetch(
                unit.id,
                UnitFetch {
                    asked: true,
                    last: Some(LastFetched::Fetched { at: hours_ago(1) }),
                },
            );

            let status = pricing.status(&unit, UnitId::SEED_AUD, now());

            assert!(!status.fetch_asked());
            assert_eq!(status.last_fetch(), None);
            assert_eq!(pricing.fetch_asks(), Vec::<UnitId>::new());
        }
    }
}
