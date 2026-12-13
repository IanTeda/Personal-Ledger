//! Price Sources (`GLOSSARY.md`'s Price Source): where a Unit's prices come from.
//!
//! The built-in sources are a `const` table here, referenced by id, so an app update that fixes a
//! provider's address fixes it on every Ledger at once (ADR-0043). A Ledger stores only what a
//! person changed: a built-in's name and Updates override, or a whole Custom source. A Unit with
//! no source is priced by hand and has no row here. API keys are
//! never stored here, only the name of the parameter or header that carries one.

use std::borrow::Cow;

use lib_core::{PriceSourceId, Timestamp, UnitKind};
use lib_units::{Grain, PricingSource, UnitRow, Updates, same_name};

use crate::fetching::CallRate;

/// The built-ins' ids. These ids are fixed for good, not sample seeds: a device refers to the
/// built-ins by them.
pub const COINGECKO: PriceSourceId = PriceSourceId::seed(1);
pub const YAHOO_FINANCE: PriceSourceId = PriceSourceId::seed(2);
pub const FRANKFURTER: PriceSourceId = PriceSourceId::seed(3);

/// Where a source's API key goes in the request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyPlacement {
    /// A query parameter.
    Param,
    /// A request header.
    Header,
}

/// How a source authenticates. Only the name the key travels under is stored here: the key itself
/// is kept apart from the source (ADR-0043).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PriceSourceAuth {
    None,
    ApiKey {
        placement: KeyPlacement,
        name: Cow<'static, str>,
        /// Whether the source answers without a key too, as CoinGecko does keyless: it is then
        /// asked keyless while no key is stored, rather than failing Key missing (ADR-0043).
        optional: bool,
    },
}

/// A fixed request header: a name and a value sent with every request to a source. Never secret,
/// since it is stored and shown in the clear: a key travels only through [`PriceSourceAuth`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestHeader {
    pub name: Cow<'static, str>,
    pub value: Cow<'static, str>,
}

/// How to ask a source for one price. `request` and `price_path` take the `{symbol}` and `{quote}`
/// placeholders, filled from the Unit's link, and their lower-case `{symbol_lower}` and
/// `{quote_lower}`, for a provider that keys its response in lower case. `Cow` lets the built-in
/// table borrow its strings in a `const` while a Custom source owns what a person typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    /// The base address, e.g. `https://api.coingecko.com/api/v3`.
    pub address: Cow<'static, str>,
    /// The path and query appended to the address.
    pub request: Cow<'static, str>,
    /// A JSON pointer to the price in the response.
    pub price_path: Cow<'static, str>,
    pub auth: PriceSourceAuth,
    /// Sent with every request, in this order.
    pub headers: Cow<'static, [RequestHeader]>,
    /// How to ask for several symbols' prices in one call, which a source that has one always
    /// uses, so one Unit is a batch of one. Only a built-in declares one (ADR-0043's batching
    /// amendment), so a Custom source's is `None`.
    pub batch: Option<BatchRequest>,
    /// How to ask for a symbol's past prices, which a Unit backfills its empty weeks from; `None`
    /// for a source that has none, whose Units never backfill (ADR-0043's backfill amendment). A
    /// built-in borrows its own from the `const` table; a Custom source owns what a person typed
    /// (ADR-0043's amendment "a Custom source's history request").
    pub history: Option<HistoryRef>,
}

/// A source's request for a symbol's daily prices over a range (ADR-0043's amendment "a Custom
/// source's history request"): `request` takes the link's placeholders and `{from}` and `{to}`,
/// filled as ISO dates, or `{from_unix}` and `{to_unix}`, as Unix seconds. Every request asks for
/// daily points, which `lib-units` folds into Weekly Prices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryEndpoint {
    /// The path and query appended to the source's address.
    pub request: Cow<'static, str>,
    /// A JSON pointer to the series in the reply; empty for the whole reply.
    pub series_path: Cow<'static, str>,
    /// A JSON pointer, relative to each point, to its date; empty, in a [`SeriesShape::Keyed`]
    /// series, for the key. A date is an ISO date or datetime (its date part), or a number of
    /// Unix seconds, or milliseconds above 10¹¹.
    pub date_path: Cow<'static, str>,
    /// A JSON pointer, relative to each point, to its close.
    pub price_path: Cow<'static, str>,
    pub shape: SeriesShape,
}

/// A source's history request as its [`Endpoint`] holds it: a built-in's borrowed from the `const`
/// table, a Custom source's boxed, so a stored Custom source's record stays small. Derefs to the
/// [`HistoryEndpoint`] either way, and compares by it.
#[derive(Debug, Clone)]
pub enum HistoryRef {
    BuiltIn(&'static HistoryEndpoint),
    Custom(Box<HistoryEndpoint>),
}

impl Endpoint {
    /// Whether the endpoint requires an API key: `ApiKey` with `optional: false`. An optional key,
    /// as CoinGecko's is, is asked without one.
    pub(crate) fn needs_key(&self) -> bool {
        matches!(
            self.auth,
            PriceSourceAuth::ApiKey {
                optional: false,
                ..
            }
        )
    }
}

impl std::ops::Deref for HistoryRef {
    type Target = HistoryEndpoint;

    fn deref(&self) -> &HistoryEndpoint {
        match self {
            Self::BuiltIn(history) => history,
            Self::Custom(history) => history,
        }
    }
}

impl PartialEq for HistoryRef {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl Eq for HistoryRef {}

impl From<HistoryEndpoint> for HistoryRef {
    fn from(history: HistoryEndpoint) -> Self {
        Self::Custom(Box::new(history))
    }
}

/// How a history reply lays out its points.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeriesShape {
    /// An array of points, each read at the date and price paths.
    Points,
    /// An object keyed by date, each value read at the price path.
    Keyed,
    /// Parallel arrays in one object, as Yahoo Finance's chart answers: the date path and price
    /// path point at the timestamps and the closes, and these at the opens, highs and lows and
    /// the exchange's offset from UTC in seconds, which dates each point by its trading day. Only
    /// the built-in table uses it; a person never types one.
    Columns {
        open_path: Cow<'static, str>,
        high_path: Cow<'static, str>,
        low_path: Cow<'static, str>,
        offset_path: Cow<'static, str>,
    },
}

/// A built-in's request for several Units at once: `request` takes the list placeholders
/// `{symbols}` and `{quotes}`, and their `{symbols_lower}` and `{quotes_lower}`, filled
/// comma-joined, and each Unit's price is read from the reply at the source's usual price path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchRequest {
    /// The path and query appended to the address, in place of the single request.
    pub request: Cow<'static, str>,
    /// The most distinct symbols one call carries.
    pub max_symbols: usize,
}

/// Yahoo Finance's `User-Agent`: its chart answers 429 to a request with none, so we name ourselves
/// rather than pose as a browser (ADR-0043).
const YAHOO_USER_AGENT: &str = concat!("Personal-Ledger/", env!("CARGO_PKG_VERSION"));

/// A source shipped in code.
#[derive(Debug, Clone)]
pub struct BuiltInSource {
    pub id: PriceSourceId,
    /// What a Unit's link names it by, fixed for good: the person's name for it is display text.
    pub key: &'static str,
    /// The provider's own name, which is not translated.
    pub name: &'static str,
    pub endpoint: Endpoint,
    /// Used until a person sets their own.
    pub updates: Updates,
    /// The Unit Kinds it can price.
    pub kinds: &'static [UnitKind],
    /// How many days back its history request reaches, where its provider stops (CoinGecko's
    /// free tiers at 365), so no request is sent that is bound to be refused; `None` for no limit.
    pub history_depth: Option<u32>,
    /// How to ask for a symbol's Hourly Prices over a range, which the Unit prices view shows and
    /// never stores; `None` for a source that offers none.
    pub hourly: Option<&'static HistoryEndpoint>,
    /// How many days back its hourly request reaches; `None` for no limit.
    pub hourly_depth: Option<u32>,
    /// How many calls a minute this Client sends it, from what the provider allows.
    pub call_rate: CallRate,
    /// The rate with an API key, where the provider raises it; `None` when a key changes nothing.
    pub keyed_call_rate: Option<CallRate>,
    /// The credit its provider asks shown with its prices, `None` for none.
    pub attribution: Option<fn() -> String>,
    /// Whether `attribution` shows on every Unit the source prices, rather than only on its own
    /// pane.
    pub attribution_everywhere: bool,
    /// How to get its API key, shown under the key field; `None` for a source that takes none.
    pub key_help: Option<KeyHelp>,
    /// Popular symbols a test of the source starts on, the first one that isn't the quote: a
    /// currency can't be priced in itself.
    pub test_symbols: &'static [&'static str],
}

impl BuiltInSource {
    /// The symbol the Test field starts on when the test is quoted in `quote`, a Unit's code.
    pub fn test_symbol(&self, quote: &str) -> &'static str {
        self.test_symbols
            .iter()
            .copied()
            .find(|symbol| !symbol.eq_ignore_ascii_case(quote))
            .unwrap_or_default()
    }
}

/// How a person gets a built-in source's API key: the steps, and the provider's page to take them
/// on, which the Edit price source Dialog opens as a link.
#[derive(Debug, Clone, Copy)]
pub struct KeyHelp {
    pub steps: fn() -> String,
    pub link: fn() -> String,
    pub url: &'static str,
}

// Hand-written so the text fns compare what they render, not their pointers.
impl PartialEq for KeyHelp {
    fn eq(&self, other: &Self) -> bool {
        (self.steps)() == (other.steps)()
            && (self.link)() == (other.link)()
            && self.url == other.url
    }
}

impl Eq for KeyHelp {}

// Hand-written so `attribution` compares the text it renders, not the fn pointer: the compiler
// warns that fn pointers have no stable address to compare.
impl PartialEq for BuiltInSource {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.key == other.key
            && self.name == other.name
            && self.endpoint == other.endpoint
            && self.updates == other.updates
            && self.kinds == other.kinds
            && self.history_depth == other.history_depth
            && self.hourly == other.hourly
            && self.hourly_depth == other.hourly_depth
            && self.call_rate == other.call_rate
            && self.keyed_call_rate == other.keyed_call_rate
            && self.attribution.map(|text| text()) == other.attribution.map(|text| text())
            && self.attribution_everywhere == other.attribution_everywhere
            && self.key_help == other.key_help
            && self.test_symbols == other.test_symbols
    }
}

impl Eq for BuiltInSource {}

/// The built-in sources, always listed.
pub const BUILT_IN_SOURCES: &[BuiltInSource] = &[
    BuiltInSource {
        id: COINGECKO,
        key: "coingecko",
        name: "CoinGecko",
        endpoint: Endpoint {
            address: Cow::Borrowed("https://api.coingecko.com/api/v3"),
            // CoinGecko keys its reply by the lower-case coin id and currency, `{"bitcoin":{"aud":…}}`.
            request: Cow::Borrowed("/simple/price?ids={symbol_lower}&vs_currencies={quote_lower}"),
            price_path: Cow::Borrowed("/{symbol_lower}/{quote_lower}"),
            // Keyless by default; a Demo key raises its call limit.
            auth: PriceSourceAuth::ApiKey {
                placement: KeyPlacement::Header,
                name: Cow::Borrowed("x-cg-demo-api-key"),
                optional: true,
            },
            headers: Cow::Borrowed(&[]),
            batch: Some(BatchRequest {
                request: Cow::Borrowed(
                    "/simple/price?ids={symbols_lower}&vs_currencies={quotes_lower}",
                ),
                max_symbols: 250,
            }),
            // `[ms, price]` pairs at 00:00 UTC, the day crypto trades by.
            history: Some(HistoryRef::BuiltIn(&HistoryEndpoint {
                request: Cow::Borrowed(
                    "/coins/{symbol_lower}/market_chart/range?vs_currency={quote_lower}&from={from}&to={to}&interval=daily",
                ),
                series_path: Cow::Borrowed("/prices"),
                date_path: Cow::Borrowed("/0"),
                price_path: Cow::Borrowed("/1"),
                shape: SeriesShape::Points,
            })),
        },
        updates: Updates::Every15Minutes,
        kinds: &[UnitKind::Crypto],
        history_depth: Some(365),
        // With no interval, a range of 2 to 90 days answers hourly points.
        hourly: Some(&HistoryEndpoint {
            request: Cow::Borrowed(
                "/coins/{symbol_lower}/market_chart/range?vs_currency={quote_lower}&from={from_unix}&to={to_unix}",
            ),
            series_path: Cow::Borrowed("/prices"),
            date_path: Cow::Borrowed("/0"),
            price_path: Cow::Borrowed("/1"),
            shape: SeriesShape::Points,
        }),
        // Hourly points answered 364 days back when checked on 2026-11-24 (#1400).
        hourly_depth: Some(364),
        // Keyless by default; a Demo key raises it to the Demo plan's 100 a minute
        // (docs.coingecko.com/docs/errors-and-rate-limits, checked 2026-11-26).
        call_rate: CallRate::per_minute(5),
        keyed_call_rate: Some(CallRate::per_minute(100)),
        attribution: Some(crate::msg::prices_pane_powered_by_coingecko),
        attribution_everywhere: true,
        // CoinGecko's setup guide, docs.coingecko.com/docs/setting-up-your-api-key.
        key_help: Some(KeyHelp {
            steps: crate::msg::prices_price_source_coingecko_key_steps,
            link: crate::msg::prices_price_source_coingecko_key_link,
            url: "https://www.coingecko.com/en/developers/dashboard",
        }),
        test_symbols: &["bitcoin"],
    },
    BuiltInSource {
        id: YAHOO_FINANCE,
        key: "yahoo-finance",
        name: "Yahoo Finance",
        endpoint: Endpoint {
            address: Cow::Borrowed("https://query1.finance.yahoo.com"),
            // One daily bar, not the default day of minutes, which the price never reads.
            request: Cow::Borrowed("/v8/finance/chart/{symbol}?interval=1d&range=1d"),
            price_path: Cow::Borrowed("/chart/result/0/meta/regularMarketPrice"),
            auth: PriceSourceAuth::None,
            headers: Cow::Borrowed(&[RequestHeader {
                name: Cow::Borrowed("User-Agent"),
                value: Cow::Borrowed(YAHOO_USER_AGENT),
            }]),
            // Its batch endpoint is undocumented, so one chart call per Unit.
            batch: None,
            // Daily bars, since its weekly ones don't start on Monday for every market (ADR-0043).
            history: Some(HistoryRef::BuiltIn(&HistoryEndpoint {
                request: Cow::Borrowed(
                    "/v8/finance/chart/{symbol}?period1={from_unix}&period2={to_unix}&interval=1d",
                ),
                series_path: Cow::Borrowed("/chart/result/0"),
                date_path: Cow::Borrowed("/timestamp"),
                price_path: Cow::Borrowed("/indicators/quote/0/close"),
                shape: SeriesShape::Columns {
                    open_path: Cow::Borrowed("/indicators/quote/0/open"),
                    high_path: Cow::Borrowed("/indicators/quote/0/high"),
                    low_path: Cow::Borrowed("/indicators/quote/0/low"),
                    offset_path: Cow::Borrowed("/meta/gmtoffset"),
                },
            })),
        },
        updates: Updates::Hourly,
        kinds: &[UnitKind::Equity, UnitKind::FixedIncome, UnitKind::Commodity],
        history_depth: None,
        hourly: Some(&HistoryEndpoint {
            request: Cow::Borrowed(
                "/v8/finance/chart/{symbol}?period1={from_unix}&period2={to_unix}&interval=1h",
            ),
            series_path: Cow::Borrowed("/chart/result/0"),
            date_path: Cow::Borrowed("/timestamp"),
            price_path: Cow::Borrowed("/indicators/quote/0/close"),
            shape: SeriesShape::Columns {
                open_path: Cow::Borrowed("/indicators/quote/0/open"),
                high_path: Cow::Borrowed("/indicators/quote/0/high"),
                low_path: Cow::Borrowed("/indicators/quote/0/low"),
                offset_path: Cow::Borrowed("/meta/gmtoffset"),
            },
        }),
        // Hourly bars answered 700 days back and were refused 730 back when checked on 2026-11-24 (#1400).
        hourly_depth: Some(700),
        call_rate: CallRate::per_minute(30),
        keyed_call_rate: None,
        attribution: Some(crate::msg::prices_pane_yahoo_unofficial),
        attribution_everywhere: false,
        key_help: None,
        test_symbols: &["AAPL"],
    },
    BuiltInSource {
        id: FRANKFURTER,
        key: "frankfurter",
        name: "Frankfurter",
        endpoint: Endpoint {
            address: Cow::Borrowed("https://api.frankfurter.dev"),
            request: Cow::Borrowed("/v2/rate/{symbol}/{quote}"),
            price_path: Cow::Borrowed("/rate"),
            auth: PriceSourceAuth::None,
            headers: Cow::Borrowed(&[]),
            // v2 batches only as an unordered array a price path can't read (ADR-0043).
            batch: None,
            // An array of `{"date", "base", "quote", "rate"}`, one a day.
            history: Some(HistoryRef::BuiltIn(&HistoryEndpoint {
                request: Cow::Borrowed(
                    "/v2/rates?base={symbol}&quotes={quote}&from={from}&to={to}",
                ),
                series_path: Cow::Borrowed(""),
                date_path: Cow::Borrowed("/date"),
                price_path: Cow::Borrowed("/rate"),
                shape: SeriesShape::Points,
            })),
        },
        // v2 blends its rates from several central banks, same day (ADR-0043).
        updates: Updates::Daily,
        kinds: &[UnitKind::Currency],
        history_depth: None,
        hourly: None,
        hourly_depth: None,
        call_rate: CallRate::per_minute(60),
        keyed_call_rate: None,
        attribution: None,
        attribution_everywhere: false,
        key_help: None,
        test_symbols: &["USD", "EUR"],
    },
];

/// The built-in source `id`, if it is one.
pub fn built_in(id: PriceSourceId) -> Option<&'static BuiltInSource> {
    BUILT_IN_SOURCES.iter().find(|source| source.id == id)
}

/// A person's name and Updates for a built-in source: all the Ledger stores of one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuiltInOverride {
    pub id: PriceSourceId,
    pub name: String,
    pub updates: Updates,
}

/// A source a person added. It declares no Unit Kinds, so it is offered for every one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomSource {
    pub id: PriceSourceId,
    pub name: String,
    /// How it is asked for a price; `None` for a source whose Units are priced by hand, which
    /// never fetches and whose Updates only reminds a person to price them.
    pub endpoint: Option<Endpoint>,
    /// Where a person looks its price up, as text or a link.
    pub note: Option<String>,
    pub updates: Updates,
}

/// One stored Price Source row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PriceSourceRecord {
    BuiltIn(BuiltInOverride),
    Custom(CustomSource),
}

impl PriceSourceRecord {
    pub fn id(&self) -> PriceSourceId {
        match self {
            Self::BuiltIn(source) => source.id,
            Self::Custom(source) => source.id,
        }
    }
}

/// What a listed source is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceOrigin<'a> {
    BuiltIn(&'static BuiltInSource),
    Custom(&'a CustomSource),
}

/// What a listed source is and how its Units are priced, read as one answer rather than by
/// asking for its endpoint: a built-in, a Custom source with a request, or a Custom source priced
/// by hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceShape<'a> {
    /// Renamed and retimed, never deleted; it always has a request.
    BuiltIn(&'static BuiltInSource),
    /// A Custom source asked through `endpoint`.
    Requested {
        endpoint: &'a Endpoint,
        note: Option<&'a str>,
    },
    /// A Custom source with no request, which never fetches: `note` is where a person looks its
    /// price up.
    ByHand { note: Option<&'a str> },
}

impl<'a> SourceShape<'a> {
    /// How it is asked for a price; `None` priced by hand.
    pub fn endpoint(self) -> Option<&'a Endpoint> {
        match self {
            Self::BuiltIn(source) => Some(&source.endpoint),
            Self::Requested { endpoint, .. } => Some(endpoint),
            Self::ByHand { .. } => None,
        }
    }

    /// A Custom source's note; a built-in has none.
    pub fn note(self) -> Option<&'a str> {
        match self {
            Self::BuiltIn(_) => None,
            Self::Requested { note, .. } | Self::ByHand { note } => note,
        }
    }

    /// Whether a person added it, so it can be deleted.
    pub fn is_custom(self) -> bool {
        !matches!(self, Self::BuiltIn(_))
    }
}

/// A source as a Client lists it: a built-in with any override applied, or a Custom
/// source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PriceSource<'a> {
    pub id: PriceSourceId,
    pub name: &'a str,
    pub updates: Updates,
    pub origin: SourceOrigin<'a>,
}

impl<'a> PriceSource<'a> {
    /// What a Unit's link names it by: a built-in's fixed key, a Custom source's name.
    pub fn link_key(&self) -> &'a str {
        match self.origin {
            SourceOrigin::BuiltIn(source) => source.key,
            SourceOrigin::Custom(source) => source.name.as_str(),
        }
    }

    /// Whether a link naming `key` names this source: a fixed key exactly, a Custom source's name
    /// trimmed and ignoring case, as its uniqueness is judged.
    pub fn is_named_by(&self, key: &str) -> bool {
        lib_units::link_names(self.link_key(), key)
    }

    /// Whether `unit`'s link names this source; never for a Unit with no link.
    pub(crate) fn links(&self, unit: &UnitRow) -> bool {
        unit.link
            .as_ref()
            .is_some_and(|link| self.is_named_by(&link.source))
    }

    /// Whether it can price a Unit of `kind`: a built-in only its own Kinds, a Custom source
    /// every Kind.
    pub fn prices(&self, kind: UnitKind) -> bool {
        match self.origin {
            SourceOrigin::BuiltIn(source) => source.kinds.contains(&kind),
            SourceOrigin::Custom(_) => true,
        }
    }

    /// How many days back its history reaches: a built-in's depth, `None` for no limit.
    pub fn history_depth(&self) -> Option<u32> {
        match self.origin {
            SourceOrigin::BuiltIn(source) => source.history_depth,
            SourceOrigin::Custom(_) => None,
        }
    }

    /// The grains the Unit prices view can show its Units at: Week always, Day for a source with a
    /// history request, and Hour for a built-in with an hourly one.
    pub fn grains(&self) -> Vec<Grain> {
        [Grain::Week, Grain::Day, Grain::Hour]
            .into_iter()
            .filter(|grain| *grain == Grain::Week || self.fine_history(*grain).is_some())
            .collect()
    }

    /// The request for its Daily or Hourly Prices; `None` for Week, which reads the Ledger, and for
    /// a grain it doesn't offer.
    pub(crate) fn fine_history(&self, grain: Grain) -> Option<&HistoryEndpoint> {
        match (grain, self.origin) {
            (Grain::Week, _) => None,
            (Grain::Day, _) => self.endpoint()?.history.as_deref(),
            (Grain::Hour, SourceOrigin::BuiltIn(source)) => source.hourly,
            (Grain::Hour, SourceOrigin::Custom(_)) => None,
        }
    }

    /// How many days back its `grain` reaches; `None` for no limit.
    pub fn reach(&self, grain: Grain) -> Option<u32> {
        match (grain, self.origin) {
            (Grain::Hour, SourceOrigin::BuiltIn(source)) => source.hourly_depth,
            (Grain::Day, _) => self.history_depth(),
            (Grain::Week | Grain::Hour, _) => None,
        }
    }

    /// What it is and how its Units are priced.
    pub fn shape(&self) -> SourceShape<'a> {
        match self.origin {
            SourceOrigin::BuiltIn(source) => SourceShape::BuiltIn(source),
            SourceOrigin::Custom(source) => {
                let note = source.note.as_deref();
                match &source.endpoint {
                    Some(endpoint) => SourceShape::Requested { endpoint, note },
                    None => SourceShape::ByHand { note },
                }
            }
        }
    }

    /// How it is asked for a price; `None` for a request-less Custom source, which never fetches.
    pub fn endpoint(&self) -> Option<&'a Endpoint> {
        self.shape().endpoint()
    }

    /// Whether it has a request at all; a Custom source with none is only ever priced by hand.
    pub fn has_request(&self) -> bool {
        self.endpoint().is_some()
    }
}

/// `source` as the Units Presenters read it ([`PricingSource`]): its link key, name, Kinds and
/// Updates, the grains and reach it offers the Unit prices view, the credit its provider asks
/// shown on every Unit it prices, its address and whether it has a history request.
pub fn pricing_source(source: &PriceSource<'_>) -> PricingSource {
    let grains = source.grains();
    PricingSource {
        id: source.id,
        link_key: source.link_key().to_string(),
        name: source.name.to_string(),
        kinds: UnitKind::all()
            .iter()
            .copied()
            .filter(|kind| source.prices(*kind))
            .collect(),
        updates: source.updates,
        reach: grains
            .iter()
            .filter_map(|grain| source.reach(*grain).map(|days| (*grain, days)))
            .collect(),
        grains,
        attribution: match source.origin {
            SourceOrigin::BuiltIn(built_in) if built_in.attribution_everywhere => {
                built_in.attribution.map(|text| text())
            }
            SourceOrigin::BuiltIn(_) | SourceOrigin::Custom(_) => None,
        },
        address: source
            .endpoint()
            .map(|endpoint| endpoint.address.to_string()),
        note: source.shape().note().map(str::to_string),
        has_history: source
            .endpoint()
            .is_some_and(|endpoint| endpoint.history.is_some()),
    }
}

/// Every source, sorted by its current name ignoring case, with nothing pinned.
pub fn price_sources(records: &[PriceSourceRecord]) -> Vec<PriceSource<'_>> {
    let built_ins = BUILT_IN_SOURCES.iter().map(|source| {
        let stored = records.iter().find_map(|record| match record {
            PriceSourceRecord::BuiltIn(stored) if stored.id == source.id => Some(stored),
            _ => None,
        });
        PriceSource {
            id: source.id,
            name: stored.map_or(source.name, |stored| stored.name.as_str()),
            updates: stored.map_or(source.updates, |stored| stored.updates),
            origin: SourceOrigin::BuiltIn(source),
        }
    });
    let customs = records.iter().filter_map(|record| match record {
        PriceSourceRecord::Custom(source) => Some(PriceSource {
            id: source.id,
            name: source.name.as_str(),
            updates: source.updates,
            origin: SourceOrigin::Custom(source),
        }),
        PriceSourceRecord::BuiltIn(_) => None,
    });
    let mut sources: Vec<_> = built_ins.chain(customs).collect();
    sources.sort_by_cached_key(|source| (source.name.to_lowercase(), source.id));
    sources
}

/// Whether a link naming `key` finds its source on this device: a built-in or a
/// stored Custom source. A link that doesn't reads Not on this device.
pub fn price_source_exists(records: &[PriceSourceRecord], key: &str) -> bool {
    linked_source(records, key).is_some()
}

/// The source a link naming `key` names, or `None` when this device lacks it: the Unit then reads
/// Not on this device, kept as it is and never fetched (`GLOSSARY.md`'s Price Source).
pub fn linked_source<'a>(records: &'a [PriceSourceRecord], key: &str) -> Option<PriceSource<'a>> {
    price_sources(records)
        .into_iter()
        .find(|source| source.is_named_by(key))
}

/// Why `name` can't name a new Custom source, or `None` when it can. A name is the source's
/// identity on every device, so it is unique trimmed and ignoring case, and never a built-in's
/// default name or a link's fixed key, which would name two sources at once.
pub fn custom_name_refusal(records: &[PriceSourceRecord], name: &str) -> Option<crate::Error> {
    let reserved = BUILT_IN_SOURCES
        .iter()
        .flat_map(|source| [source.name, source.key]);
    if reserved
        .into_iter()
        .any(|reserved| same_name(reserved, name))
    {
        return Some(crate::Error::SourceNameBuiltIn);
    }
    records
        .iter()
        .any(|record| matches!(record, PriceSourceRecord::Custom(source) if same_name(&source.name, name)))
        .then_some(crate::Error::SourceNameTaken)
}

/// The source `id`, if it exists.
pub fn price_source<'a>(
    records: &'a [PriceSourceRecord],
    id: PriceSourceId,
) -> Option<PriceSource<'a>> {
    price_sources(records)
        .into_iter()
        .find(|source| source.id == id)
}

/// The sources able to price a Unit of `kind`, in [`price_sources`]' order: the built-ins for that
/// Kind and every Custom source.
pub fn sources_for_kind<'a>(
    records: &'a [PriceSourceRecord],
    kind: UnitKind,
) -> Vec<PriceSource<'a>> {
    price_sources(records)
        .into_iter()
        .filter(|source| source.prices(kind))
        .collect()
}

/// When `source` last fetched a price for any of its Units, or `None` when it has not fetched
/// yet.
pub fn last_fetched(units: &[UnitRow], source: &PriceSource<'_>) -> Option<Timestamp> {
    units
        .iter()
        .filter(|unit| source.links(unit))
        .filter_map(UnitRow::last_price)
        .map(|price| price.written_at)
        .max()
}

/// A Custom source's id, made from its name: the name is its identity on every device (ADR-0043's
/// amendment "a Custom source is named"), so the same name, trimmed and ignoring case, is the same
/// id on every read of the device's configuration files. FNV-1a over the name, kept to a UUIDv8's
/// layout.
pub fn custom_source_id(name: &str) -> PriceSourceId {
    const OFFSET: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    const PRIME: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;
    let hash = lib_core::name_key::name_key(name)
        .bytes()
        .fold(OFFSET, |hash, byte| {
            (hash ^ u128::from(byte)).wrapping_mul(PRIME)
        });
    let version = (hash & !(0xF << 76)) | (0x8 << 76);
    let variant = (version & !(0b11 << 62)) | (0b10 << 62);
    PriceSourceId::from_uuid(uuid::Uuid::from_u128(variant))
}

/// Appends a Custom source with no note, and `None` for no request, and returns it.
pub fn add_custom_source(
    records: &mut Vec<PriceSourceRecord>,
    name: String,
    endpoint: impl Into<Option<Endpoint>>,
    updates: Updates,
) -> CustomSource {
    let source = CustomSource {
        id: custom_source_id(&name),
        name,
        endpoint: endpoint.into(),
        note: None,
        updates,
    };
    records.push(PriceSourceRecord::Custom(source.clone()));
    source
}

/// Stores a person's name and Updates for built-in `id`, replacing any earlier override, and
/// returns the record written.
pub fn override_built_in(
    records: &mut Vec<PriceSourceRecord>,
    id: PriceSourceId,
    name: String,
    updates: Updates,
) -> PriceSourceRecord {
    let record = PriceSourceRecord::BuiltIn(BuiltInOverride { id, name, updates });
    match records.iter_mut().find(|stored| stored.id() == id) {
        Some(stored) => *stored = record.clone(),
        None => records.push(record.clone()),
    }
    record
}

/// Removes Custom source `id` and returns it, or `None` when no Custom source has `id`.
pub fn remove_custom_source(
    records: &mut Vec<PriceSourceRecord>,
    id: PriceSourceId,
) -> Option<CustomSource> {
    let index = records.iter().position(
        |record| matches!(record, PriceSourceRecord::Custom(source) if source.id == id),
    )?;
    match records.remove(index) {
        PriceSourceRecord::Custom(source) => Some(source),
        PriceSourceRecord::BuiltIn(_) => unreachable!("the position matched a Custom source"),
    }
}

/// What a test's link names a source by: a built-in's id, or a Custom source's
/// name.
#[cfg(test)]
pub(crate) trait LinkKeyOf {
    fn link_key(self) -> String;
}

#[cfg(test)]
impl LinkKeyOf for PriceSourceId {
    fn link_key(self) -> String {
        built_in(self)
            .map(|source| source.key.to_string())
            .unwrap_or_else(|| panic!("a test names a Custom source by its name, not {self}"))
    }
}

#[cfg(test)]
impl LinkKeyOf for &str {
    fn link_key(self) -> String {
        self.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample_units;

    #[test]
    fn the_built_ins_keys_are_the_fixed_keys_lib_units_names_exactly() {
        let keys: Vec<&str> = BUILT_IN_SOURCES.iter().map(|source| source.key).collect();
        assert_eq!(keys, lib_units::BUILT_IN_KEYS);
    }

    #[test]
    fn the_sources_read_as_lib_units_fake_pricing_holds_them() {
        crate::presenter::test_support::locale();
        let sources: Vec<PricingSource> = price_sources(&[]).iter().map(pricing_source).collect();
        assert_eq!(sources, lib_units::fake::sample_sources());
    }

    fn endpoint() -> Endpoint {
        Endpoint {
            address: "https://prices.example".to_string().into(),
            request: "/{symbol}".to_string().into(),
            price_path: "/price".to_string().into(),
            auth: PriceSourceAuth::ApiKey {
                placement: KeyPlacement::Header,
                name: "x-api-key".to_string().into(),
                optional: false,
            },
            headers: Vec::new().into(),
            batch: None,
            history: None,
        }
    }

    #[test]
    fn a_required_key_is_needed_but_an_optional_one_is_not() {
        let keyed = |optional| Endpoint {
            auth: PriceSourceAuth::ApiKey {
                placement: KeyPlacement::Header,
                name: "x-api-key".to_string().into(),
                optional,
            },
            ..endpoint()
        };
        assert!(keyed(false).needs_key());
        assert!(!keyed(true).needs_key());
        assert!(
            !built_in(COINGECKO)
                .expect("a built-in")
                .endpoint
                .needs_key()
        );
    }

    fn names(sources: &[PriceSource<'_>]) -> Vec<String> {
        sources
            .iter()
            .map(|source| source.name.to_string())
            .collect()
    }

    #[test]
    fn the_built_in_table_holds_coingecko_yahoo_and_frankfurter_with_their_kinds() {
        let table: Vec<_> = BUILT_IN_SOURCES
            .iter()
            .map(|source| (source.name, source.kinds))
            .collect();
        assert_eq!(
            table,
            vec![
                ("CoinGecko", &[UnitKind::Crypto][..]),
                (
                    "Yahoo Finance",
                    &[UnitKind::Equity, UnitKind::FixedIncome, UnitKind::Commodity][..]
                ),
                ("Frankfurter", &[UnitKind::Currency][..]),
            ]
        );
    }

    #[test]
    fn built_in_ids_are_distinct() {
        let mut ids: Vec<_> = BUILT_IN_SOURCES.iter().map(|source| source.id).collect();
        let count = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), count);
    }

    #[test]
    fn every_built_in_request_names_its_symbol() {
        for source in BUILT_IN_SOURCES {
            assert!(
                source.endpoint.request.contains("{symbol}")
                    || source.endpoint.request.contains("{symbol_lower}"),
                "{}",
                source.name
            );
            assert!(
                source.endpoint.price_path.starts_with('/'),
                "{}",
                source.name
            );
        }
    }

    #[test]
    fn with_nothing_stored_the_built_ins_are_listed_by_name() {
        assert_eq!(
            names(&price_sources(&[])),
            vec!["CoinGecko", "Frankfurter", "Yahoo Finance"]
        );
    }

    #[test]
    fn sources_sort_by_current_name_ignoring_case_with_nothing_pinned() {
        let mut records = Vec::new();
        add_custom_source(&mut records, "alpha".into(), endpoint(), Updates::Daily);
        add_custom_source(&mut records, "Zeta".into(), endpoint(), Updates::Daily);
        override_built_in(&mut records, COINGECKO, "my coins".into(), Updates::Hourly);
        assert_eq!(
            names(&price_sources(&records)),
            vec!["alpha", "Frankfurter", "my coins", "Yahoo Finance", "Zeta"]
        );
    }

    #[test]
    fn an_override_renames_and_retimes_a_built_in_but_keeps_its_endpoint() {
        let mut records = Vec::new();
        override_built_in(&mut records, COINGECKO, "Coins".into(), Updates::Daily);
        override_built_in(&mut records, COINGECKO, "Gecko".into(), Updates::Hourly);
        assert_eq!(records.len(), 1, "a second override replaces the first");
        let source = price_source(&records, COINGECKO).unwrap();
        assert_eq!((source.name, source.updates), ("Gecko", Updates::Hourly));
        assert_eq!(
            source.endpoint(),
            Some(&built_in(COINGECKO).unwrap().endpoint)
        );
    }

    #[test]
    fn a_kind_is_offered_its_built_ins_and_every_custom_source() {
        let mut records = Vec::new();
        add_custom_source(&mut records, "Mine".into(), endpoint(), Updates::Daily);
        assert_eq!(
            names(&sources_for_kind(&records, UnitKind::Crypto)),
            vec!["CoinGecko", "Mine"]
        );
        assert_eq!(
            names(&sources_for_kind(&records, UnitKind::Commodity)),
            vec!["Mine", "Yahoo Finance"]
        );
        assert_eq!(
            names(&sources_for_kind(&records, UnitKind::Custom)),
            vec!["Mine"]
        );
    }

    #[test]
    fn last_fetched_is_the_newest_price_among_a_sources_units() {
        let now = crate::presenter::test_support::now();
        let units = sample_units(now);
        let source = |id| price_source(&[], id).unwrap();
        assert_eq!(
            last_fetched(&units, &source(COINGECKO)),
            Some(now - std::time::Duration::from_mins(5))
        );
        assert_eq!(last_fetched(&units, &source(FRANKFURTER)), None);
    }

    #[test]
    fn removing_takes_only_a_custom_source() {
        let mut records = Vec::new();
        override_built_in(&mut records, COINGECKO, "Coins".into(), Updates::Daily);
        let added = add_custom_source(&mut records, "Mine".into(), endpoint(), Updates::Daily);
        assert!(remove_custom_source(&mut records, COINGECKO).is_none());
        assert_eq!(remove_custom_source(&mut records, added.id), Some(added));
        assert_eq!(records.len(), 1);
    }

    #[test]
    fn a_link_names_a_built_in_by_key_and_a_custom_source_by_name() {
        let mut records = Vec::new();
        let custom = add_custom_source(&mut records, "Broker".into(), endpoint(), Updates::Daily);
        override_built_in(&mut records, COINGECKO, "My coins".into(), Updates::Daily);
        let linked = |key| linked_source(&records, key).map(|source| source.id);

        assert_eq!(linked("manual"), None, "no source is named manual");
        assert_eq!(
            linked("coingecko"),
            Some(COINGECKO),
            "a rename is display text"
        );
        assert_eq!(linked("yahoo-finance"), Some(YAHOO_FINANCE));
        assert_eq!(linked("frankfurter"), Some(FRANKFURTER));
        assert_eq!(linked("Broker"), Some(custom.id));
        assert_eq!(
            linked(" broker "),
            Some(custom.id),
            "trimmed, ignoring case"
        );
        assert_eq!(
            linked("My coins"),
            None,
            "a built-in is never named by its name"
        );
        assert_eq!(linked("Other broker"), None, "not on this device");
    }

    #[test]
    fn every_source_links_back_by_its_own_key() {
        let mut records = Vec::new();
        add_custom_source(&mut records, "Broker".into(), endpoint(), Updates::Daily);
        for source in price_sources(&records) {
            assert_eq!(
                linked_source(&records, source.link_key()).map(|found| found.id),
                Some(source.id),
                "{}",
                source.name
            );
        }
        let keys: Vec<_> = BUILT_IN_SOURCES.iter().map(|source| source.key).collect();
        assert_eq!(keys, ["coingecko", "yahoo-finance", "frankfurter"]);
    }

    #[test]
    fn the_pricing_source_carries_a_custom_sources_note_and_none_for_a_built_in() {
        crate::presenter::test_support::locale();
        let records = [custom("Ledgerbook", None, Some("Ask the broker"))];
        let sources = price_sources(&records);
        let read = |name: &str| {
            pricing_source(
                sources
                    .iter()
                    .find(|source| source.name == name)
                    .expect("listed"),
            )
        };
        assert_eq!(read("Ledgerbook").note.as_deref(), Some("Ask the broker"));
        assert_eq!(read("CoinGecko").note, None);
    }

    fn custom(name: &str, endpoint: Option<Endpoint>, note: Option<&str>) -> PriceSourceRecord {
        PriceSourceRecord::Custom(CustomSource {
            id: PriceSourceId::new(),
            name: name.to_string(),
            endpoint,
            note: note.map(str::to_string),
            updates: Updates::Daily,
        })
    }

    #[test]
    fn a_built_in_is_shaped_as_a_built_in() {
        let sources = price_sources(&[]);
        let coingecko = sources
            .iter()
            .find(|source| source.id == COINGECKO)
            .expect("CoinGecko is built in");
        assert!(
            matches!(coingecko.shape(), SourceShape::BuiltIn(built_in) if built_in.key == "coingecko")
        );
    }

    #[test]
    fn a_custom_source_with_a_request_is_shaped_by_its_request_and_note() {
        let records = [custom("Broker", Some(endpoint()), Some("broker.example"))];
        let sources = price_sources(&records);
        let broker = sources
            .iter()
            .find(|source| source.name == "Broker")
            .expect("Broker is listed");
        assert_eq!(
            broker.shape(),
            SourceShape::Requested {
                endpoint: &endpoint(),
                note: Some("broker.example"),
            }
        );
    }

    #[test]
    fn a_custom_source_with_no_request_is_priced_by_hand_with_its_note() {
        let records = [custom("House", None, Some("Ask the agent"))];
        let sources = price_sources(&records);
        let house = sources
            .iter()
            .find(|source| source.name == "House")
            .expect("House is listed");
        assert_eq!(
            house.shape(),
            SourceShape::ByHand {
                note: Some("Ask the agent")
            }
        );
    }

    #[test]
    fn a_custom_name_is_refused_when_taken_or_a_built_ins_and_allowed_otherwise() {
        let mut records = Vec::new();
        add_custom_source(&mut records, "Broker".into(), endpoint(), Updates::Daily);
        assert_eq!(
            custom_name_refusal(&records, " BROKER"),
            Some(crate::Error::SourceNameTaken)
        );
        for name in ["coingecko", "Yahoo Finance", "frankfurter"] {
            assert_eq!(
                custom_name_refusal(&records, name),
                Some(crate::Error::SourceNameBuiltIn),
                "{name}"
            );
        }
        assert_eq!(custom_name_refusal(&records, "Other broker"), None);
        assert_eq!(
            custom_name_refusal(&records, "Manual"),
            None,
            "Manual is no longer reserved"
        );
    }
}
