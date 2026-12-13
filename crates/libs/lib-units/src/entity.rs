//! The Units Entities: a Unit, its link to a Price Source and its Weekly Prices, with the rules
//! about themselves only. What they see of the Price Sources that price them is in `pricing`.

mod precision;
pub(crate) mod pricing;

use bigdecimal::BigDecimal;
use std::time::Duration;

use lib_core::{Date, Money, TimeOfDay, Timestamp, UnitId, UnitKind};
pub use precision::{Precision, PrecisionStep};
pub use pricing::{
    BUILT_IN_KEYS, FetchFacts, FinePrice, FineState, Grain, LastFetched, PricingSource,
    PricingState, PricingStatus, UnitBackfill, UnitFetch, Updates, is_fixed_key, link_names,
    same_name, window,
};

/// One Unit. Owned `String` fields, since the Add unit dialog stores what a person typed. `kind` is
/// the [`UnitKind`] enum, never a display label: the label is read through `lib_locale::Label` at
/// render time, so a Locale switch can't change what an Edit then saves back.
#[derive(Debug, Clone)]
pub struct UnitRow {
    /// Addresses the row across edits; `code` can change, so nothing else holds it as a key.
    pub id: UnitId,
    /// Always upper case: [`UnitRow::new`] and [`UnitRow::edit`] uppercase what was typed, so `aud`
    /// and `AUD` can never be two Units.
    pub code: String,
    pub name: String,
    pub kind: UnitKind,
    /// The places its amounts, and the prices quoted in it, show at.
    pub precision: Precision,
    /// The Unit its price is quoted in, filling a request's `{quote}`; the base Unit unless a
    /// person picks another. On the Unit rather than its link, since a Unit with no Price Source
    /// keeps one (ADR-0078).
    pub quote: UnitId,
    /// Where its price comes from; `None` when it has no Price Source and is priced by hand
    /// (`GLOSSARY.md`), never fetched, backfilled or Out of date (ADR-0078).
    pub link: Option<PriceLink>,
    /// Its price history, oldest week first, at most one per week and kept forever (ADR-0052).
    /// On the row rather than a store of its own, since the Units page reads every Unit's last
    /// price and the Unit prices view one Unit's history, both from the Units it already holds.
    pub prices: Vec<WeeklyPrice>,
    /// A deactivated Unit stays on the Ledger and on whatever uses it, but is no longer offered to
    /// pick (the lifecycle Category, Payee and Account follow).
    pub is_active: bool,
    /// The day the Ledger first stored it, its history's floor when no Account counts in it
    /// (ADR-0043's backfill amendment); `None` until the Ledger has stored it.
    pub created_on: Option<Date>,
}

impl UnitRow {
    /// What its link calls it, filling a request's `{symbol}`; empty with no link.
    pub fn link_symbol(&self) -> &str {
        self.link.as_ref().map_or("", |link| link.symbol.as_str())
    }
}

/// Equal when every field but `created_on` is: that is the Ledger's stamp of when it first stored
/// the row, not part of the Unit, so a row built in memory equals the same row read back.
impl PartialEq for UnitRow {
    fn eq(&self, other: &Self) -> bool {
        let Self {
            id,
            code,
            name,
            kind,
            precision,
            quote,
            link,
            prices,
            is_active,
            created_on: _,
        } = self;
        *id == other.id
            && *code == other.code
            && *name == other.name
            && *kind == other.kind
            && *precision == other.precision
            && *quote == other.quote
            && *link == other.link
            && *prices == other.prices
            && *is_active == other.is_active
    }
}

impl Eq for UnitRow {}

impl UnitRow {
    /// A new Unit from the Add unit dialog: active, with no price yet. Which Unit is the base is
    /// the Ledger's, so a new Unit is never it.
    pub fn new(
        code: String,
        name: String,
        kind: UnitKind,
        precision: Precision,
        quote: UnitId,
        link: Option<PriceLink>,
    ) -> Self {
        Self {
            id: UnitId::new(),
            code: code.to_uppercase(),
            name,
            kind,
            precision,
            quote,
            link,
            prices: Vec::new(),
            is_active: true,
            created_on: None,
        }
    }

    /// Rewrites the Unit from the Edit unit dialog, keeping its id and whether it is active. The
    /// Weekly Prices are kept unless the quote Unit changes, since a price in the old quote would
    /// read as one in the new. A Precision change keeps them: it only reformats, and so does a
    /// change of source, to or from none.
    pub fn edit(
        &mut self,
        code: String,
        name: String,
        kind: UnitKind,
        precision: Precision,
        quote: UnitId,
        link: Option<PriceLink>,
    ) {
        if self.quote != quote {
            self.prices.clear();
        }
        self.code = code.to_uppercase();
        self.name = name;
        self.kind = kind;
        self.precision = precision;
        self.quote = quote;
        self.link = link;
    }

    /// Whether it is on `link` now: a Unit with no source is on none, so a price, fetch or call
    /// asked on a link it has since left lands nowhere.
    pub fn links_to(&self, link: &PriceLink) -> bool {
        self.link.as_ref() == Some(link)
    }

    /// The newest Weekly Price, whose close is the Unit's last price, or `None` before its first.
    pub fn last_price(&self) -> Option<&WeeklyPrice> {
        self.prices.iter().max_by_key(|price| price.week)
    }

    /// Whether this Unit's last price, on a source updating every `updates`, is Out of date at
    /// `now` (`GLOSSARY.md`): written more than twice the interval ago. Never for Manual only, a
    /// Unit with no price or (with no `updates`) one priced by hand. Worked out from the Ledger,
    /// so every Client agrees.
    pub(crate) fn is_out_of_date(&self, updates: Option<Updates>, now: Timestamp) -> bool {
        let Some(interval) = updates.and_then(Updates::interval) else {
            return false;
        };
        self.last_price()
            .is_some_and(|price| price.written_at + interval * 2 < now)
    }

    /// Writes `close`, a price as of `at`, into the week holding `today`. A week with no entry yet
    /// starts with the close only; the current week's entry is provisional, so a new price
    /// overwrites its close and widens its high and low. `today` is the Clock's day rather than
    /// `at`'s, so the week is the one the person sees.
    pub fn record_price(&mut self, close: Money, today: Date, at: Timestamp) {
        let week = WeeklyPrice::week_of(today);
        if let Some(current) = self.prices.iter_mut().find(|price| price.week == week) {
            current.widen(close, at);
            return;
        }
        self.prices.push(WeeklyPrice {
            week,
            close,
            open: None,
            high: None,
            low: None,
            written_at: at,
        });
        self.prices.sort_by_key(|price| price.week);
    }

    /// Writes `close`, a price set by hand, into the week holding `day`. The week holding `today`
    /// is provisional, so it takes the price as [`Self::record_price`] does; an earlier week has
    /// ended, so the close alone replaces any entry it had, final.
    pub fn set_price(&mut self, close: Money, day: Date, today: Date, at: Timestamp) {
        let week = WeeklyPrice::week_of(day);
        if week == WeeklyPrice::week_of(today) {
            self.record_price(close, today, at);
            return;
        }
        self.prices.retain(|price| price.week != week);
        self.prices.push(WeeklyPrice {
            week,
            close,
            open: None,
            high: None,
            low: None,
            written_at: at,
        });
        self.prices.sort_by_key(|price| price.week);
    }
}

/// A Unit's link to its Price Source: what names the Unit to a source. The symbol lives here, not
/// on the source, since one source prices many Units (ADR-0043); the quote Unit is the Unit's own
/// (ADR-0078).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceLink {
    /// The source it names: a built-in's fixed key or a Custom source's name.
    /// Never rewritten because this device lacks that source, which the Unit then reads as Not on
    /// this device (ADR-0043's amendment "a Custom source is named, and a Unit keeps a link to a
    /// source this device lacks").
    pub source: String,
    /// What the source calls the Unit, filling a request's `{symbol}` (e.g. `bitcoin`).
    pub symbol: String,
}

impl PriceLink {
    /// A link to `source`, as the Source select names it.
    pub fn to(source: &PricingSource, symbol: String) -> Self {
        Self {
            source: source.link_key.clone(),
            symbol,
        }
    }

    /// Whether it names `source`.
    pub fn names(&self, source: &PricingSource) -> bool {
        source.is_named_by(&self.source)
    }
}

/// A Unit's price for one ISO week, in its quote Unit (`GLOSSARY.md`'s Weekly Price). A
/// week with all four prices draws as a candle, any other as a close only, which is what a price
/// set by hand usually gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeeklyPrice {
    /// The Monday of its ISO week, Monday to Sunday in every Locale, so one Ledger buckets the same
    /// prices the same way on every machine.
    pub week: Date,
    pub close: Money,
    pub open: Option<Money>,
    pub high: Option<Money>,
    pub low: Option<Money>,
    /// When it was last written: the last price's age.
    pub written_at: Timestamp,
}

impl WeeklyPrice {
    /// The Monday starting `day`'s ISO week.
    pub fn week_of(day: Date) -> Date {
        day.start_of_week()
    }

    /// A balance of the Unit at this close, rounded to `precision`, the quote Unit's. It is in the
    /// Unit's quote Unit, not the base Unit: a Unit quoted in usd values in usd even on an aud
    /// Ledger.
    pub fn value(&self, balance: &Money, precision: Precision) -> Money {
        Money((&balance.0 * &self.close.0).round(i64::from(precision.get())))
    }

    /// Overwrites the close with `close` and widens the high and low to take it in. An absent high
    /// or low starts from the close it replaces, a price the week has already had.
    fn widen(&mut self, close: Money, at: Timestamp) {
        let high = self.high.take().unwrap_or_else(|| self.close.clone());
        let low = self.low.take().unwrap_or_else(|| self.close.clone());
        self.high = Some(high.max(close.clone()));
        self.low = Some(low.min(close.clone()));
        self.close = close;
        self.written_at = at;
    }
}

/// How many weeks of Weekly Prices [`seed_weekly_prices`] gives: a year, for the 52-week range.
const SEED_WEEKS: i32 = 52;

/// When a seeded Unit's newest price was written: `ago` before `now`, but never before the start
/// of `now`'s week. Without the clamp a Monday morning's seed would put the newest price in last
/// week, so the Unit wouldn't price the week the Ledger is in.
pub fn seed_written_at(now: Timestamp, ago: Duration) -> Timestamp {
    let week_start = Timestamp::at(WeeklyPrice::week_of(now.date_utc()), TimeOfDay::MIDNIGHT);
    (now - ago).max(week_start)
}

/// A year of deterministic Weekly Prices for a seeded Unit, ending with a close of `close_cents`
/// written at `written_at` in that day's week. The past weeks climb from about 70% of it with a
/// wobble `salt` varies, each with an open, high and low, so the Unit prices view has candles to
/// draw. The same arguments always give the same prices.
pub fn seed_weekly_prices(close_cents: i64, written_at: Timestamp, salt: u32) -> Vec<WeeklyPrice> {
    let money = |cents: i64| Money(BigDecimal::new(cents.into(), 2));
    let current = WeeklyPrice::week_of(written_at.date_utc());
    let mut open = close_cents * 68 / 100;
    (0..SEED_WEEKS)
        .map(|index| {
            let week = current.add_days(-7 * (SEED_WEEKS - 1 - index));
            let close = if index == SEED_WEEKS - 1 {
                close_cents
            } else {
                // A ±5% wobble on a climb from 70% to 100% of the close.
                let wobble = (i64::from(index) * 7 + i64::from(salt) * 13) % 11 - 5;
                close_cents * (70 + 30 * i64::from(index) / i64::from(SEED_WEEKS) + wobble) / 100
            };
            let price = WeeklyPrice {
                week,
                close: money(close),
                open: Some(money(open)),
                high: Some(money(open.max(close) * 103 / 100)),
                low: Some(money(open.min(close) * 97 / 100)),
                written_at: if index == SEED_WEEKS - 1 {
                    written_at
                } else {
                    Timestamp::at(week.add_days(6), TimeOfDay::MIDNIGHT)
                },
            };
            open = close;
            price
        })
        .collect()
}

/// The sample seed's three Units: aud and vas priced by hand, btc on CoinGecko with a year of
/// Weekly Prices, the newest written five minutes before `now`.
pub fn sample_units(now: Timestamp) -> Vec<UnitRow> {
    vec![
        UnitRow {
            id: UnitId::SEED_AUD,
            code: "AUD".to_string(),
            name: "Australian Dollar".to_string(),
            kind: UnitKind::Currency,
            precision: Precision::of_kind(UnitKind::Currency),
            quote: UnitId::SEED_AUD,
            link: None,
            prices: Vec::new(),
            is_active: true,
            created_on: None,
        },
        UnitRow {
            id: UnitId::SEED_BTC,
            code: "BTC".to_string(),
            name: "Bitcoin".to_string(),
            kind: UnitKind::Crypto,
            precision: Precision::of_kind(UnitKind::Crypto),
            quote: UnitId::SEED_AUD,
            link: Some(PriceLink {
                source: "coingecko".into(),
                symbol: "bitcoin".to_string(),
            }),
            prices: seed_weekly_prices(14_821_240, seed_written_at(now, Duration::from_mins(5)), 2),
            is_active: true,
            created_on: None,
        },
        UnitRow {
            id: UnitId::SEED_VAS,
            code: "VAS".to_string(),
            name: "Vanguard Aus Shares".to_string(),
            kind: UnitKind::Equity,
            precision: Precision::of_kind(UnitKind::Equity),
            quote: UnitId::SEED_AUD,
            link: None,
            prices: Vec::new(),
            is_active: true,
            created_on: None,
        },
    ]
}

/// The Units sorted by code, ignoring case.
pub fn units_by_code(units: &[UnitRow]) -> Vec<&UnitRow> {
    let mut sorted: Vec<_> = units.iter().collect();
    sorted.sort_by_cached_key(|unit| (unit.code.to_lowercase(), unit.id));
    sorted
}

/// Appends a Unit from the Add unit dialog (see [`UnitRow::new`]) and returns the row it appended.
pub fn add_unit(
    units: &mut Vec<UnitRow>,
    code: String,
    name: String,
    kind: UnitKind,
    precision: Precision,
    quote: UnitId,
    link: Option<PriceLink>,
) -> UnitRow {
    let row = UnitRow::new(code, name, kind, precision, quote, link);
    units.push(row.clone());
    row
}

/// Rewrites the row `id` from the Edit unit dialog (see [`UnitRow::edit`]). Returns the row it
/// wrote, or `None` when no row has `id`.
#[expect(
    clippy::too_many_arguments,
    reason = "the Edit unit dialog's fields, the rows and the id: a struct would only rename them"
)]
pub fn edit_unit(
    units: &mut [UnitRow],
    id: UnitId,
    code: String,
    name: String,
    kind: UnitKind,
    precision: Precision,
    quote: UnitId,
    link: Option<PriceLink>,
) -> Option<&UnitRow> {
    let existing = units.iter_mut().find(|row| row.id == id)?;
    existing.edit(code, name, kind, precision, quote, link);
    Some(existing)
}

/// Marks the row `id` active or deactivated and returns it, or `None` when no row has `id`.
pub fn set_unit_active(units: &mut [UnitRow], id: UnitId, is_active: bool) -> Option<&UnitRow> {
    let existing = units.iter_mut().find(|row| row.id == id)?;
    existing.is_active = is_active;
    Some(existing)
}

/// Removes the row `id` and returns it, or `None` when no row has `id`.
pub fn remove_unit(units: &mut Vec<UnitRow>, id: UnitId) -> Option<UnitRow> {
    let index = units.iter().position(|row| row.id == id)?;
    Some(units.remove(index))
}

#[cfg(test)]
mod tests {
    use super::*;

    mod out_of_date {
        use super::*;

        fn now() -> Timestamp {
            Timestamp::at(Date::ymd(2026, 10, 21), TimeOfDay::hms(9, 0, 0))
        }

        fn written(at: Timestamp) -> UnitRow {
            let mut unit = UnitRow::new(
                "EUR".into(),
                "Euro".into(),
                UnitKind::Currency,
                Precision::of_kind(UnitKind::Currency),
                UnitId::SEED_AUD,
                Some(PriceLink {
                    source: "frankfurter".into(),
                    symbol: "EUR".into(),
                }),
            );
            unit.record_price("1.65".parse().expect("a decimal"), at.date_utc(), at);
            unit
        }

        #[test]
        fn a_price_is_out_of_date_past_twice_its_sources_interval() {
            for (updates, twice) in [
                (Updates::Every15Minutes, Duration::from_mins(30)),
                (Updates::Hourly, Duration::from_hours(2)),
                (Updates::Daily, Duration::from_hours(48)),
            ] {
                let fresh = written(now() - twice);
                let old = written(now() - twice - Duration::from_secs(1));
                assert!(!fresh.is_out_of_date(Some(updates), now()), "{updates:?}");
                assert!(old.is_out_of_date(Some(updates), now()), "{updates:?}");
            }
        }

        #[test]
        fn manual_only_no_source_and_an_unpriced_unit_are_never_out_of_date() {
            let ancient = written(now() - Duration::from_hours(10 * 7 * 24));
            assert!(!ancient.is_out_of_date(Some(Updates::ManualOnly), now()));
            assert!(!ancient.is_out_of_date(None, now()));
            let mut unpriced = ancient;
            unpriced.prices.clear();
            assert!(!unpriced.is_out_of_date(Some(Updates::Daily), now()));
        }
    }

    fn seed() -> Vec<UnitRow> {
        sample_units(at(2026, 10, 21))
    }

    fn at(y: i32, m: u8, d: u8) -> Timestamp {
        Timestamp::at(Date::ymd(y, m, d), TimeOfDay::hms(9, 0, 0))
    }

    fn money(text: &str) -> Money {
        text.parse().expect("a decimal")
    }

    #[test]
    fn a_price_in_a_new_week_starts_that_weeks_entry_with_a_close_only() {
        let mut unit = UnitRow::new(
            "ETH".into(),
            "Ethereum".into(),
            UnitKind::Crypto,
            Precision::of_kind(UnitKind::Crypto),
            UnitId::SEED_AUD,
            None,
        );

        // Thursday 29 October 2026 is in the ISO week starting Monday 26 October.
        unit.record_price(money("4000.00"), Date::ymd(2026, 10, 29), at(2026, 10, 29));

        assert_eq!(
            unit.prices,
            vec![WeeklyPrice {
                week: Date::ymd(2026, 10, 26),
                close: money("4000.00"),
                open: None,
                high: None,
                low: None,
                written_at: at(2026, 10, 29),
            }]
        );
    }

    #[test]
    fn a_price_in_the_current_week_overwrites_its_close_and_widens_its_high_and_low() {
        let mut unit = UnitRow::new(
            "ETH".into(),
            "Ethereum".into(),
            UnitKind::Crypto,
            Precision::of_kind(UnitKind::Crypto),
            UnitId::SEED_AUD,
            None,
        );
        let last_week = WeeklyPrice {
            week: Date::ymd(2026, 10, 19),
            close: money("3900.00"),
            open: Some(money("3800.00")),
            high: Some(money("3950.00")),
            low: Some(money("3700.00")),
            written_at: at(2026, 10, 25),
        };
        unit.prices.push(last_week.clone());
        unit.record_price(money("4000.00"), Date::ymd(2026, 10, 26), at(2026, 10, 26));

        // Absent, the high and low are set from the overwritten close and the new price.
        unit.record_price(money("4100.00"), Date::ymd(2026, 10, 28), at(2026, 10, 28));
        // A price inside the range moves only the close.
        unit.record_price(money("4050.00"), Date::ymd(2026, 11, 1), at(2026, 11, 1));
        // A price below the range widens the low.
        unit.record_price(money("3950.00"), Date::ymd(2026, 11, 1), at(2026, 11, 1));

        assert_eq!(unit.prices[0], last_week, "a past week is final");
        assert_eq!(
            unit.prices[1],
            WeeklyPrice {
                week: Date::ymd(2026, 10, 26),
                close: money("3950.00"),
                open: None,
                high: Some(money("4100.00")),
                low: Some(money("3950.00")),
                written_at: at(2026, 11, 1),
            }
        );
        assert_eq!(unit.prices.len(), 2, "one entry per week");
    }

    #[test]
    fn the_last_price_is_the_newest_weeks_close_and_its_age_when_that_was_written() {
        let mut unit = UnitRow::new(
            "ETH".into(),
            "Ethereum".into(),
            UnitKind::Crypto,
            Precision::of_kind(UnitKind::Crypto),
            UnitId::SEED_AUD,
            None,
        );
        assert_eq!(unit.last_price(), None);
        unit.record_price(money("3900.00"), Date::ymd(2026, 10, 20), at(2026, 10, 20));
        unit.record_price(money("4000.00"), Date::ymd(2026, 10, 27), at(2026, 10, 27));

        let last = unit.last_price().expect("two weeks are written");

        assert_eq!(
            (&last.close, last.written_at),
            (&money("4000.00"), at(2026, 10, 27))
        );
    }

    #[test]
    fn the_seed_gives_btc_52_weeks_ending_on_the_current_week_and_the_rest_none() {
        let now = at(2026, 10, 29);
        let units = sample_units(now);
        let btc = &units[1];

        let weeks: Vec<_> = btc.prices.iter().map(|price| price.week).collect();

        assert_eq!(weeks.len(), 52);
        assert_eq!(weeks.first(), Some(&Date::ymd(2025, 11, 3)));
        assert_eq!(weeks.last(), Some(&Date::ymd(2026, 10, 26)));
        assert!(
            weeks
                .windows(2)
                .all(|pair| pair[0].days_until(pair[1]) == 7)
        );
        for price in &btc.prices[..51] {
            let (open, high, low) = (
                price.open.as_ref().expect("a past week has an open"),
                price.high.as_ref().expect("and a high"),
                price.low.as_ref().expect("and a low"),
            );
            assert!(high >= open && high >= &price.close, "{price:?}");
            assert!(low <= open && low <= &price.close, "{price:?}");
        }
        assert_eq!(sample_units(now), units, "the seed is deterministic");
        assert!(units[0].prices.is_empty() && units[2].prices.is_empty());
    }

    #[test]
    fn the_seed_shows_aud_and_vas_to_two_places_and_btc_to_eight() {
        let places: Vec<_> = seed()
            .into_iter()
            .map(|unit| (unit.code, unit.precision.places()))
            .collect();
        assert_eq!(
            places,
            vec![
                ("AUD".to_string(), 2),
                ("BTC".to_string(), 8),
                ("VAS".to_string(), 2),
            ]
        );
    }

    #[test]
    fn editing_writes_the_precision_and_leaves_the_weekly_prices_as_stored() {
        let mut units = seed();
        let prices = units[1].prices.clone();
        let link = units[1].link.clone();
        let six = Precision::new(6).expect("in range");

        let edited = edit_unit(
            &mut units,
            UnitId::SEED_BTC,
            "BTC".into(),
            "Bitcoin".into(),
            UnitKind::Crypto,
            six,
            UnitId::SEED_AUD,
            link,
        )
        .expect("BTC is seeded");

        assert_eq!(edited.precision, six);
        assert_eq!(edited.prices, prices, "a Precision change only reformats");
    }

    #[test]
    fn the_seed_is_aud_currency_btc_crypto_and_vas_equity() {
        let units: Vec<_> = seed()
            .into_iter()
            .map(|unit| (unit.code, unit.kind))
            .collect();
        assert_eq!(
            units,
            vec![
                ("AUD".to_string(), UnitKind::Currency),
                ("BTC".to_string(), UnitKind::Crypto),
                ("VAS".to_string(), UnitKind::Equity),
            ]
        );
    }

    #[test]
    fn the_seed_links_btc_to_coingecko_in_aud_and_prices_the_rest_by_hand_in_aud() {
        let now = at(2026, 10, 21);
        let units = sample_units(now);
        let btc = &units[1];
        assert_eq!(
            (btc.quote, &btc.link),
            (
                UnitId::SEED_AUD,
                &Some(PriceLink {
                    source: "coingecko".into(),
                    symbol: "bitcoin".into(),
                })
            )
        );
        let last = btc.last_price().expect("BTC is seeded with prices");
        assert_eq!(
            (&last.close, last.written_at),
            (&"148212.40".parse().unwrap(), now - Duration::from_mins(5))
        );
        for unit in [&units[0], &units[2]] {
            assert_eq!(
                (unit.quote, &unit.link),
                (UnitId::SEED_AUD, &None),
                "{}",
                unit.code
            );
            assert_eq!(unit.last_price(), None);
        }
    }

    #[test]
    fn a_balance_is_valued_at_the_last_price_in_the_quote_unit_to_its_precision() {
        let btc = &seed()[1];
        let price = btc.last_price().expect("BTC is seeded with a price");
        let aud = Precision::of_kind(UnitKind::Currency);

        let value = price.value(&"0.4120".parse().unwrap(), aud);

        // 0.4120 × 148,212.40 = 61,063.50888, quoted in btc's quote Unit (aud).
        assert_eq!(value, "61063.51".parse().unwrap());
        assert_eq!(btc.quote, UnitId::SEED_AUD);
    }

    #[test]
    fn units_sort_by_code_ignoring_case() {
        let mut units = seed();
        add_unit(
            &mut units,
            "ETH".into(),
            "Ethereum".into(),
            UnitKind::Crypto,
            Precision::of_kind(UnitKind::Crypto),
            UnitId::SEED_AUD,
            None,
        );
        add_unit(
            &mut units,
            "Ada".into(),
            "Cardano".into(),
            UnitKind::Crypto,
            Precision::of_kind(UnitKind::Crypto),
            UnitId::SEED_AUD,
            None,
        );
        let codes: Vec<_> = units_by_code(&units)
            .into_iter()
            .map(|unit| unit.code.as_str())
            .collect();
        assert_eq!(codes, vec!["ADA", "AUD", "BTC", "ETH", "VAS"]);
    }

    #[test]
    fn a_dialog_added_unit_has_its_link_and_no_price() {
        let mut units = seed();
        let link = Some(PriceLink {
            source: "coingecko".into(),
            symbol: "ethereum".into(),
        });
        let added = add_unit(
            &mut units,
            "ETH".into(),
            "Ethereum".into(),
            UnitKind::Crypto,
            Precision::of_kind(UnitKind::Crypto),
            UnitId::SEED_AUD,
            link.clone(),
        );
        assert_eq!(added.code, "ETH");
        assert_eq!(added.link, link);
        assert!(added.prices.is_empty());
        assert_eq!(units.len(), 4);
    }

    #[test]
    fn editing_writes_the_link_and_keeps_the_weekly_prices_in_the_same_quote() {
        let mut units = seed();
        let prices = units[1].prices.clone();
        let link = None;
        let edited = edit_unit(
            &mut units,
            UnitId::SEED_BTC,
            "XBT".into(),
            "Bitcoin".into(),
            UnitKind::Crypto,
            Precision::of_kind(UnitKind::Crypto),
            UnitId::SEED_AUD,
            link.clone(),
        )
        .expect("BTC is seeded");
        assert_eq!(edited.code, "XBT");
        assert_eq!(edited.link, link);
        assert_eq!(edited.prices, prices);
        assert!(!prices.is_empty());
    }

    #[test]
    fn changing_the_quote_clears_the_weekly_prices() {
        let mut units = seed();
        let link = units[1].link.clone();
        let edited = edit_unit(
            &mut units,
            UnitId::SEED_BTC,
            "BTC".into(),
            "Bitcoin".into(),
            UnitKind::Crypto,
            Precision::of_kind(UnitKind::Crypto),
            UnitId::SEED_VAS,
            link,
        )
        .expect("BTC is seeded");
        assert!(edited.prices.is_empty());
    }

    #[test]
    fn a_unit_kind_survives_an_edit_round_trip() {
        let mut units = seed();
        for kind in UnitKind::all() {
            let link = units[1].link.clone();
            let edited = edit_unit(
                &mut units,
                UnitId::SEED_BTC,
                "BTC".into(),
                "Bitcoin".into(),
                *kind,
                Precision::of_kind(*kind),
                UnitId::SEED_AUD,
                link,
            )
            .expect("BTC is seeded");
            assert_eq!(edited.kind, *kind);
        }
    }

    #[test]
    fn editing_an_unknown_id_changes_nothing() {
        let mut units = seed();
        let before = units.clone();
        assert!(
            edit_unit(
                &mut units,
                UnitId::new(),
                "x".into(),
                "x".into(),
                UnitKind::Currency,
                Precision::of_kind(UnitKind::Currency),
                UnitId::SEED_AUD,
                None,
            )
            .is_none()
        );
        assert_eq!(units, before);
    }

    #[test]
    fn removing_takes_the_row_with_that_id() {
        let mut units = seed();
        assert!(remove_unit(&mut units, UnitId::new()).is_none());
        assert_eq!(units.len(), 3);
        let removed = remove_unit(&mut units, UnitId::SEED_BTC).expect("BTC is seeded");
        assert_eq!(removed.code, "BTC");
        assert_eq!(units.len(), 2);
    }

    #[test]
    fn editing_the_code_keeps_the_id() {
        let mut units = seed();
        let link = units[1].link.clone();
        let edited = edit_unit(
            &mut units,
            UnitId::SEED_BTC,
            "XBT".into(),
            "Bitcoin".into(),
            UnitKind::Crypto,
            Precision::of_kind(UnitKind::Crypto),
            UnitId::SEED_AUD,
            link,
        )
        .expect("BTC is seeded");
        assert_eq!(edited.id, UnitId::SEED_BTC);
    }

    #[test]
    fn every_new_unit_starts_active_and_set_unit_active_flips_only_that_row() {
        let mut units = seed();
        assert!(units.iter().all(|unit| unit.is_active));
        let added = add_unit(
            &mut units,
            "ETH".into(),
            "Ethereum".into(),
            UnitKind::Crypto,
            Precision::of_kind(UnitKind::Crypto),
            UnitId::SEED_AUD,
            None,
        );
        assert!(added.is_active);

        let flipped = set_unit_active(&mut units, UnitId::SEED_BTC, false).map(|u| u.is_active);

        assert_eq!(flipped, Some(false));
        assert_eq!(units.iter().filter(|unit| !unit.is_active).count(), 1);
        assert!(set_unit_active(&mut units, UnitId::new(), false).is_none());
    }

    #[test]
    fn editing_a_deactivated_unit_keeps_it_deactivated() {
        let mut units = seed();
        set_unit_active(&mut units, UnitId::SEED_VAS, false);
        let link = units[2].link.clone();

        edit_unit(
            &mut units,
            UnitId::SEED_VAS,
            "VAS".into(),
            "Vanguard".into(),
            UnitKind::Equity,
            Precision::of_kind(UnitKind::Equity),
            UnitId::SEED_AUD,
            link,
        );

        assert!(!units[2].is_active);
    }
}
