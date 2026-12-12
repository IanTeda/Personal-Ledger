//! The device's Price Sources (ADR-0043's 2026-12-09 amendments): each one a
//! `[Price-Source-<slug>]` section of a configuration file, read here rather than by the `config`
//! crate, which never sees these sections (`LedgerConfig::normalise_text` drops them), so
//! environment variables can't define one. Kept as `crate::assistant_sections` keeps an Assistant:
//! the same layers, the same ownership check, the same whole-section merge.
//!
//! ```ini
//! [Price-Source-coingecko]
//! name = "CoinGecko"
//! updates = hourly
//! api_key = "abc"
//!
//! [Price-Source-my-feed]
//! name = "My feed"
//! updates = daily
//! note = "Their API docs: https://example.com/docs"
//! address = "https://example.com"
//! request = "/price?symbol={symbol}"
//! price_path = "/price"
//! key_placement = header
//! key_name = "X-Api-Key"
//! headers = "Accept: application/json\nX-One: 1"
//! history_request = "/history"
//! history_series_path = "/series"
//! history_date_path = "/d"
//! history_price_path = "/p"
//! history_shape = points
//! api_key = "secret"
//!
//! [Price-Source-house]
//! name = "House"
//! updates = manual_only
//! note = "The council's valuation notice"
//! ```
//!
//! A built-in's identity is its fixed key, the header's slug (`coingecko`, `yahoo-finance`,
//! `frankfurter`); a Custom source's is its `name`, trimmed and
//! case-folded. A built-in's section holds `name`, `updates` and an optional `api_key`; a Custom
//! source's adds an optional `note` and its optional request: none of the request's keys, for a
//! source priced by hand, or `address`, `request` and `price_path` with any of the rest. The keys
//! and their pairings are read here as refusals. A section is read strictly, as an Assistant's is:
//! a key it doesn't know, a key given twice, a stray line or a missing key refuses the file's
//! Price Sources, naming the line. `headers` is one value, its headers (`Name: value`) separated by a literal `\n`.

use std::collections::BTreeMap;
use std::path::PathBuf;

use lib_core::name_key::name_key;
use secrecy::{ExposeSecret, SecretString};

use crate::assistant_sections::unquoted;
use crate::layers::{ConfLayers, ConfRefusal, ConfRefusalKind, read_checked_if, refusal_kind};
use crate::writer::{Span, header_name, line_key, numbered_header};

/// The normalised prefix of a Price Source section's header, as `normalise_ini` reads it.
pub(crate) const SECTION_PREFIX: &str = "price_source_";

/// The header a Price Source section is written under, before its slug.
pub(crate) const HEADER_PREFIX: &str = "Price-Source-";

/// Whether a line is the header of a Price Source section.
pub(crate) fn is_price_source_header(line: &str) -> bool {
    header_name(line).is_some_and(|name| name.starts_with(SECTION_PREFIX))
}

/// A built-in source, named by a fixed key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfBuiltIn {
    CoinGecko,
    YahooFinance,
    Frankfurter,
}

impl ConfBuiltIn {
    /// The fixed key a Unit's link carries and the section's header slug.
    pub fn key(self) -> &'static str {
        match self {
            Self::CoinGecko => "coingecko",
            Self::YahooFinance => "yahoo-finance",
            Self::Frankfurter => "frankfurter",
        }
    }

    fn from_slug(slug: &str) -> Option<Self> {
        [Self::CoinGecko, Self::YahooFinance, Self::Frankfurter]
            .into_iter()
            .find(|built_in| built_in.key().replace('-', "_") == slug)
    }
}

/// How often a source is asked for prices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfUpdates {
    Every15Minutes,
    Hourly,
    Daily,
    ManualOnly,
}

impl ConfUpdates {
    fn key(self) -> &'static str {
        match self {
            Self::Every15Minutes => "every_15_minutes",
            Self::Hourly => "hourly",
            Self::Daily => "daily",
            Self::ManualOnly => "manual_only",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        [
            Self::Every15Minutes,
            Self::Hourly,
            Self::Daily,
            Self::ManualOnly,
        ]
        .into_iter()
        .find(|updates| updates.key() == text)
    }
}

/// Where a Custom source's API key travels in the request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfKeyPlacement {
    Param,
    Header,
}

impl ConfKeyPlacement {
    fn key(self) -> &'static str {
        match self {
            Self::Param => "param",
            Self::Header => "header",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        [Self::Param, Self::Header]
            .into_iter()
            .find(|placement| placement.key() == text)
    }
}

/// The shape of a Custom source's history series.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfHistoryShape {
    Points,
    Keyed,
}

impl ConfHistoryShape {
    fn key(self) -> &'static str {
        match self {
            Self::Points => "points",
            Self::Keyed => "keyed",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        [Self::Points, Self::Keyed]
            .into_iter()
            .find(|shape| shape.key() == text)
    }
}

/// A Custom source's key: where it goes and the name it travels under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfKeyField {
    pub placement: ConfKeyPlacement,
    pub name: String,
}

/// A Custom source's optional history request, which comes whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfHistory {
    pub request: String,
    pub series_path: String,
    pub date_path: String,
    pub price_path: String,
    pub shape: ConfHistoryShape,
}

/// A Custom source's whole request, which comes whole or not at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfCustomSource {
    pub address: String,
    pub request: String,
    pub price_path: String,
    pub key_field: Option<ConfKeyField>,
    /// Fixed request headers, one `Name: value` each, in the order sent.
    pub headers: Vec<String>,
    pub history: Option<ConfHistory>,
}

/// A built-in, whose fields are code, or a Custom source with its note and its request, `None`
/// for a source priced by hand, which never fetches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfSourceKind {
    BuiltIn(ConfBuiltIn),
    Custom {
        /// Where a person looks its price up, as text or a link.
        note: Option<String>,
        request: Option<Box<ConfCustomSource>>,
    },
}

/// What names a source: a built-in's fixed key, or a Custom source's name (matched trimmed and
/// case-folded).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfSourceId {
    BuiltIn(ConfBuiltIn),
    Custom(String),
}

impl ConfSourceId {
    /// The comparison key: equal for the same source.
    fn identity(&self) -> String {
        match self {
            Self::BuiltIn(built_in) => format!("built-in:{}", built_in.key()),
            Self::Custom(name) => format!("custom:{}", name_key(name)),
        }
    }
}

/// One Price Source as the layers give it. `api_key` is a `SecretString`, redacted in `Debug`.
#[derive(Debug, Clone)]
pub struct ConfPriceSource {
    /// As the file holds it, trimmed; a built-in's is display text only.
    pub name: String,
    pub updates: ConfUpdates,
    pub kind: ConfSourceKind,
    pub api_key: Option<SecretString>,
    /// `None` from the user's own file; else the file that set it, which Settings names as an
    /// Override.
    pub source: Option<PathBuf>,
}

impl ConfPriceSource {
    /// What names this source.
    pub fn id(&self) -> ConfSourceId {
        match &self.kind {
            ConfSourceKind::BuiltIn(built_in) => ConfSourceId::BuiltIn(*built_in),
            ConfSourceKind::Custom { .. } => ConfSourceId::Custom(self.name.clone()),
        }
    }
}

impl PartialEq for ConfPriceSource {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
            && self.updates == other.updates
            && self.kind == other.kind
            && self.source == other.source
            && self.api_key.as_ref().map(ExposeSecret::expose_secret)
                == other.api_key.as_ref().map(ExposeSecret::expose_secret)
    }
}

impl Eq for ConfPriceSource {}

/// Every Price Source the layers give, merged by identity, and every file refused.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConfPriceSources {
    /// In the order each source first appears, lowest layer first.
    pub sources: Vec<ConfPriceSource>,
    pub refused: Vec<ConfRefusal>,
}

impl ConfLayers {
    /// Reads every layer afresh for Price Sources, running the ownership check on the user's file
    /// whatever it holds and on every other file that holds one.
    pub(crate) fn read_price_sources(&self) -> ConfPriceSources {
        let mut read = ConfPriceSources::default();
        for (path, user) in self.files() {
            let sections = match read_checked_if(path, *user, is_price_source_header)
                .and_then(|text| text.map_or(Ok(Vec::new()), |text| parse(&text)))
            {
                Ok(sections) => sections,
                Err(error) => {
                    let kind = refusal_kind(error);
                    tracing::warn!(path = %path.display(), refusal = ?kind, "Read no Price Sources from a configuration file");
                    read.refused.push(ConfRefusal {
                        path: path.clone(),
                        kind,
                    });
                    continue;
                }
            };
            let origin = (!*user).then(|| path.clone());
            for mut section in sections {
                section.source = origin.clone();
                let identity = section.id().identity();
                match read
                    .sources
                    .iter_mut()
                    .find(|kept| kept.id().identity() == identity)
                {
                    Some(kept) => *kept = section,
                    None => read.sources.push(section),
                }
            }
        }
        read
    }
}

/// Every key a section may hold.
const KEYS: [&str; 15] = [
    "name",
    "updates",
    "note",
    "address",
    "request",
    "price_path",
    "key_placement",
    "key_name",
    "headers",
    "history_request",
    "history_series_path",
    "history_date_path",
    "history_price_path",
    "history_shape",
    "api_key",
];

/// The keys only a Custom source has.
const CUSTOM_KEYS: [&str; 12] = [
    "note",
    "address",
    "request",
    "price_path",
    "key_placement",
    "key_name",
    "headers",
    "history_request",
    "history_series_path",
    "history_date_path",
    "history_price_path",
    "history_shape",
];

/// The keys of a Custom source's request.
const REQUEST_KEYS: [&str; 11] = [
    "address",
    "request",
    "price_path",
    "key_placement",
    "key_name",
    "headers",
    "history_request",
    "history_series_path",
    "history_date_path",
    "history_price_path",
    "history_shape",
];

/// A section unreadable at `line`.
fn garbled(line: usize) -> crate::Error {
    ConfRefusalKind::Garbled { line }.into()
}

/// One section's keys, each with the line it is on.
struct Entry {
    opened: usize,
    slug: String,
    fields: BTreeMap<&'static str, (String, usize)>,
}

impl Entry {
    /// The line of the first of `keys` the section holds.
    fn first_line(&self, keys: &[&str]) -> Option<usize> {
        keys.iter()
            .filter_map(|key| self.fields.get(key).map(|(_, line)| *line))
            .min()
    }

    fn text(&self, key: &str) -> Option<&str> {
        self.fields.get(key).map(|(value, _)| value.as_str())
    }

    fn line(&self, key: &str) -> usize {
        self.fields.get(key).map_or(self.opened, |(_, line)| *line)
    }

    /// The section read, or the line it can't be read at.
    fn finish(&self) -> crate::Result<ConfPriceSource> {
        let required = |key: &str| self.text(key).ok_or(garbled(self.opened));
        let name = required("name")?.to_owned();
        let updates =
            ConfUpdates::parse(required("updates")?).ok_or(garbled(self.line("updates")))?;
        let api_key = self.text("api_key").map(SecretString::from);
        let built_in = ConfBuiltIn::from_slug(&self.slug);
        let kind = if let Some(built_in) = built_in {
            if let Some(line) = self.first_line(&CUSTOM_KEYS) {
                return Err(garbled(line));
            }
            ConfSourceKind::BuiltIn(built_in)
        } else {
            if self.slug.is_empty() {
                return Err(garbled(self.opened));
            }
            let note = self.text("note").map(str::to_owned);
            let request = if self.first_line(&REQUEST_KEYS).is_some() {
                Some(Box::new(self.request()?))
            } else {
                None
            };
            ConfSourceKind::Custom { note, request }
        };
        Ok(ConfPriceSource {
            name,
            updates,
            kind,
            api_key,
            source: None,
        })
    }

    /// A Custom section's request, from a section holding at least one of its keys: refused at the
    /// header when a required key is missing, as a section missing its name is.
    fn request(&self) -> crate::Result<ConfCustomSource> {
        let required = |key: &str| self.text(key).ok_or(garbled(self.opened));
        let key_field = match (self.text("key_placement"), self.text("key_name")) {
            (None, None) => None,
            (Some(placement), Some(name)) => Some(ConfKeyField {
                placement: ConfKeyPlacement::parse(placement)
                    .ok_or(garbled(self.line("key_placement")))?,
                name: name.to_owned(),
            }),
            _ => {
                return Err(garbled(
                    self.first_line(&["key_placement", "key_name"]).unwrap_or(0),
                ));
            }
        };
        let history_keys = [
            "history_request",
            "history_series_path",
            "history_date_path",
            "history_price_path",
            "history_shape",
        ];
        let present = history_keys
            .iter()
            .filter(|key| self.fields.contains_key(*key))
            .count();
        let history = match present {
            0 => None,
            5 => Some(ConfHistory {
                request: required("history_request")?.to_owned(),
                series_path: required("history_series_path")?.to_owned(),
                date_path: required("history_date_path")?.to_owned(),
                price_path: required("history_price_path")?.to_owned(),
                shape: ConfHistoryShape::parse(required("history_shape")?)
                    .ok_or(garbled(self.line("history_shape")))?,
            }),
            _ => {
                return Err(garbled(
                    self.first_line(&history_keys).unwrap_or(self.opened),
                ));
            }
        };
        Ok(ConfCustomSource {
            address: required("address")?.to_owned(),
            request: required("request")?.to_owned(),
            price_path: required("price_path")?.to_owned(),
            key_field,
            headers: match self.text("headers") {
                Some(headers) => {
                    let headers: Vec<String> = headers.split("\\n").map(str::to_owned).collect();
                    if headers.iter().any(|header| !well_formed_header(header)) {
                        return Err(garbled(self.line("headers")));
                    }
                    headers
                }
                None => Vec::new(),
            },
            history,
        })
    }
}

/// The Price Source sections of a whole file's `text`, every other section passed over, or the
/// refusal for the first it can't read.
pub(crate) fn parse(text: &str) -> crate::Result<Vec<ConfPriceSource>> {
    let mut sections: Vec<ConfPriceSource> = Vec::new();
    let mut entry: Option<Entry> = None;
    let mut close = |entry: Option<Entry>| -> crate::Result<()> {
        let Some(entry) = entry else { return Ok(()) };
        let section = entry.finish()?;
        let identity = section.id().identity();
        if sections.iter().any(|kept| kept.id().identity() == identity) {
            return Err(garbled(entry.opened));
        }
        sections.push(section);
        Ok(())
    };
    for (at, line) in text.lines().enumerate() {
        let number = at + 1;
        if let Some(header) = header_name(line) {
            close(entry.take())?;
            if let Some(slug) = header.strip_prefix(SECTION_PREFIX) {
                entry = Some(Entry {
                    opened: number,
                    slug: slug.to_owned(),
                    fields: BTreeMap::new(),
                });
            }
            continue;
        }
        let Some(current) = entry.as_mut() else {
            continue;
        };
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with(['#', ';']) {
            continue;
        }
        let (key, value) = trimmed.split_once('=').ok_or(garbled(number))?;
        let key = key.trim();
        let known = KEYS
            .iter()
            .copied()
            .find(|known| *known == key)
            .ok_or(garbled(number))?;
        let value = unquoted(value).trim();
        // A history series or date path may be the answer's root, a blank pointer.
        let may_be_blank = matches!(known, "history_series_path" | "history_date_path");
        if (value.is_empty() && !may_be_blank) || current.fields.contains_key(known) {
            return Err(garbled(number));
        }
        // `name` is held trimmed; every value is.
        current.fields.insert(known, (value.to_owned(), number));
    }
    close(entry)?;
    Ok(sections)
}

// ---- writing -------------------------------------------------------------------------------

/// The span of the section naming `id`, or `None`.
pub(crate) fn find_span(text: &str, id: &ConfSourceId) -> Option<Span> {
    let wanted = id.identity();
    let mut open: Option<(Span, String, Option<String>)> = None;
    let mut found: Option<Span> = None;
    let mut settle = |open: Option<(Span, String, Option<String>)>| {
        let Some((span, slug, name)) = open else {
            return;
        };
        let identity = match ConfBuiltIn::from_slug(&slug) {
            Some(built_in) => ConfSourceId::BuiltIn(built_in).identity(),
            None => match name {
                Some(name) => ConfSourceId::Custom(name).identity(),
                None => return,
            },
        };
        if identity == wanted && found.is_none() {
            found = Some(span);
        }
    };
    for (at, line) in text.split_inclusive('\n').enumerate() {
        if let Some(header) = header_name(line) {
            settle(open.take());
            open = header.strip_prefix(SECTION_PREFIX).map(|slug| {
                (
                    Span {
                        header: at,
                        end: at + 1,
                    },
                    slug.to_owned(),
                    None,
                )
            });
            continue;
        }
        let Some((span, _, name)) = open.as_mut() else {
            continue;
        };
        if let Some(key) = line_key(line) {
            span.end = at + 1;
            if key == "name"
                && let Some((_, value)) = line.split_once(['=', ':'])
            {
                *name = Some(unquoted(value).trim().to_owned());
            }
        }
    }
    settle(open);
    found
}

/// One line of a value: no line break, not blank.
fn one_line(what: &str, value: &str) -> crate::Result<()> {
    if value.trim().is_empty() || value.contains(['\n', '\r']) {
        return Err(crate::Error::Validation(format!(
            "a Price Source's {what} must be one line of text"
        )));
    }
    Ok(())
}

/// A header as the Headers field reads one: `Name: value`, the name neither blank nor holding a
/// space, so a hand-written header without its colon is refused rather than sent with no value.
fn well_formed_header(header: &str) -> bool {
    header.split_once(':').is_some_and(|(name, _)| {
        let name = name.trim();
        !name.is_empty() && !name.contains(char::is_whitespace)
    })
}

/// Refuses a value that would break its line, letting a blank one through.
fn no_break(what: &str, value: &str) -> crate::Result<()> {
    if value.contains(['\n', '\r']) {
        return Err(crate::Error::Validation(format!(
            "a Price Source's {what} can't hold a line break"
        )));
    }
    Ok(())
}

/// Refuses a source the file couldn't hold, before any file is read or written.
pub(crate) fn validate(source: &ConfPriceSource) -> crate::Result<()> {
    one_line("name", &source.name)?;
    if let Some(key) = &source.api_key {
        one_line("API key", key.expose_secret())?;
    }
    if let ConfSourceKind::Custom { note, request } = &source.kind {
        if let Some(note) = note {
            one_line("note", note)?;
        }
        let Some(custom) = request else {
            return Ok(());
        };
        one_line("address", &custom.address)?;
        one_line("request", &custom.request)?;
        one_line("price path", &custom.price_path)?;
        if let Some(field) = &custom.key_field {
            one_line("key name", &field.name)?;
        }
        for header in &custom.headers {
            one_line("header", header)?;
            if header.contains("\\n") {
                return Err(crate::Error::Validation(
                    "a Price Source's header can't hold a literal \\n".into(),
                ));
            }
            if !well_formed_header(header) {
                return Err(crate::Error::Validation(
                    "a Price Source's header must be `Name: value`, its name not blank".into(),
                ));
            }
        }
        if let Some(history) = &custom.history {
            one_line("history request", &history.request)?;
            // A blank pointer is the document's root, as a keyed series' dates are its keys.
            no_break("history series path", &history.series_path)?;
            no_break("history date path", &history.date_path)?;
            one_line("history price path", &history.price_path)?;
        }
    }
    Ok(())
}

/// The section's text, header included, ending in a newline.
pub(crate) fn render(source: &ConfPriceSource, header: &str) -> String {
    let mut out = format!(
        "[{header}]\nname = \"{}\"\nupdates = {}\n",
        source.name.trim(),
        source.updates.key()
    );
    if let ConfSourceKind::Custom {
        note: Some(note), ..
    } = &source.kind
    {
        out.push_str(&format!("note = \"{note}\"\n"));
    }
    if let ConfSourceKind::Custom {
        request: Some(custom),
        ..
    } = &source.kind
    {
        out.push_str(&format!(
            "address = \"{}\"\nrequest = \"{}\"\nprice_path = \"{}\"\n",
            custom.address, custom.request, custom.price_path
        ));
        if let Some(field) = &custom.key_field {
            out.push_str(&format!(
                "key_placement = {}\nkey_name = \"{}\"\n",
                field.placement.key(),
                field.name
            ));
        }
        if !custom.headers.is_empty() {
            out.push_str(&format!("headers = \"{}\"\n", custom.headers.join("\\n")));
        }
        if let Some(history) = &custom.history {
            out.push_str(&format!(
                "history_request = \"{}\"\nhistory_series_path = \"{}\"\nhistory_date_path = \"{}\"\nhistory_price_path = \"{}\"\nhistory_shape = {}\n",
                history.request,
                history.series_path,
                history.date_path,
                history.price_path,
                history.shape.key()
            ));
        }
    }
    if let Some(key) = &source.api_key {
        out.push_str(&format!("api_key = \"{}\"\n", key.expose_secret()));
    }
    out
}

/// The header a new section goes under: a built-in's fixed key, or the slug of a Custom source's
/// name, numbered when another section already normalises the same or the slug is a built-in's.
pub(crate) fn header_for(text: &str, source: &ConfPriceSource, slug: &str) -> String {
    if let ConfSourceKind::BuiltIn(built_in) = &source.kind {
        return format!("{HEADER_PREFIX}{}", built_in.key());
    }
    numbered_header(text, HEADER_PREFIX, slug, |normal| {
        normal
            .strip_prefix(SECTION_PREFIX)
            .is_none_or(|rest| ConfBuiltIn::from_slug(rest).is_none())
    })
}

/// Whether `text` has the `key` line of the section at `span`, as its line index.
pub(crate) fn key_line(text: &str, span: &Span, key: &str) -> Option<usize> {
    text.split_inclusive('\n')
        .enumerate()
        .take(span.end)
        .skip(span.header + 1)
        .find(|(_, line)| line_key(line) == Some(key))
        .map(|(at, _)| at)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    const BUILT_IN: &str = "[Price-Source-coingecko]\nname = \"Gecko\"\nupdates = hourly\n";

    const CUSTOM: &str = "[Price-Source-my-feed]\nname = \"My feed\"\nupdates = daily\naddress = \"https://example.com\"\nrequest = \"/price?s={symbol}\"\nprice_path = \"/price\"\n";

    fn refusal(text: &str) -> Result<Vec<ConfPriceSource>, ConfRefusalKind> {
        parse(text).map_err(|error| match error {
            crate::Error::FileRefused(kind) => kind,
            other => panic!("parse refuses only as a kind: {other}"),
        })
    }

    #[test]
    fn a_built_in_and_a_full_custom_source_are_read_and_other_sections_passed_over() {
        let text = format!(
            "[General]\ntoasts = false\n\n[Price-Sources]\nx = y\n\n{BUILT_IN}api_key = \"k1\"\n\n{CUSTOM}key_placement = header\nkey_name = \"X-Key\"\nheaders = \"A: 1\\nB: 2\"\nhistory_request = /h\nhistory_series_path = /s\nhistory_date_path = /d\nhistory_price_path = /p\nhistory_shape = keyed\napi_key = k2\n"
        );

        let read = parse(&text).unwrap();

        assert_eq!(read.len(), 2);
        assert_eq!(read[0].id(), ConfSourceId::BuiltIn(ConfBuiltIn::CoinGecko));
        assert_eq!(read[0].name, "Gecko");
        assert_eq!(read[0].updates, ConfUpdates::Hourly);
        assert_eq!(read[0].api_key.as_ref().unwrap().expose_secret(), "k1");
        let ConfSourceKind::Custom {
            request: Some(custom),
            ..
        } = &read[1].kind
        else {
            panic!("a custom source with a request");
        };
        assert_eq!(custom.address, "https://example.com");
        assert_eq!(
            custom.key_field,
            Some(ConfKeyField {
                placement: ConfKeyPlacement::Header,
                name: "X-Key".into()
            })
        );
        assert_eq!(custom.headers, ["A: 1", "B: 2"]);
        assert_eq!(
            custom.history.as_ref().unwrap().shape,
            ConfHistoryShape::Keyed
        );
        assert_eq!(read[1].api_key.as_ref().unwrap().expose_secret(), "k2");
    }

    #[test]
    fn every_refusal_names_its_line() {
        let history = "history_request = /h\nhistory_series_path = /s\nhistory_date_path = /d\nhistory_price_path = /p\nhistory_shape = points\n";
        let cases: Vec<(String, usize)> = vec![
            // An unknown key, a repeat, a stray line.
            (format!("{CUSTOM}colour = red\n"), 7),
            (format!("{CUSTOM}name = again\n"), 7),
            (format!("{CUSTOM}just words\n"), 7),
            // Missing or unreadable required values.
            (CUSTOM.replace("name = \"My feed\"\n", ""), 1),
            (CUSTOM.replace("daily", "weekly"), 3),
            (CUSTOM.replace("updates = daily\n", ""), 1),
            (CUSTOM.replace("address = \"https://example.com\"\n", ""), 1),
            (CUSTOM.replace("request = \"/price?s={symbol}\"\n", ""), 1),
            (CUSTOM.replace("price_path = \"/price\"\n", ""), 1),
            (CUSTOM.replace("name = \"My feed\"", "name = \"  \""), 2),
            // The key's placement and name come together, and the placement is one of two.
            (format!("{CUSTOM}key_placement = header\n"), 7),
            (format!("{CUSTOM}key_name = X\n"), 7),
            (format!("{CUSTOM}key_placement = body\nkey_name = X\n"), 7),
            // A history request comes whole.
            (format!("{CUSTOM}history_request = /h\n"), 7),
            (format!("{CUSTOM}{}", history.replace("points", "grid")), 11),
            // A built-in holds no endpoint.
            (format!("{BUILT_IN}address = x\n"), 4),
            (format!("{BUILT_IN}headers = x\n"), 4),
            (format!("{BUILT_IN}key_name = x\n"), 4),
            (format!("{BUILT_IN}note = x\n"), 4),
            ("[Price-Source-]\nname = M\nupdates = daily\n".into(), 1),
            // Two sections for one source.
            (
                format!(
                    "{CUSTOM}\n{}",
                    CUSTOM
                        .replace("my-feed", "other")
                        .replace("My feed", " MY FEED ")
                ),
                8,
            ),
            (
                format!("{BUILT_IN}\n{}", BUILT_IN.replace("Gecko", "Two")),
                5,
            ),
            (format!("{BUILT_IN}api_key = \" \"\n"), 4),
        ];
        for (text, line) in cases {
            assert_eq!(
                refusal(&text),
                Err(ConfRefusalKind::Garbled { line }),
                "{text}"
            );
        }
    }

    const HOUSE: &str = "[Price-Source-house]\nname = \"House\"\nupdates = manual_only\n";

    #[test]
    fn a_section_keyed_manual_is_an_ordinary_custom_source_and_its_header_is_unnumbered() {
        let text = "[Price-Source-manual]\nname = \"Manual\"\nupdates = manual_only\n";
        let read = parse(text).unwrap();
        assert_eq!(read.len(), 1);
        assert!(matches!(read[0].kind, ConfSourceKind::Custom { .. }));
        let slug = text.split(['-', ']']).nth(2).unwrap();
        assert_eq!(header_for("", &read[0], slug), "Price-Source-manual");
    }

    #[test]
    fn a_custom_section_with_no_request_keys_reads_as_a_request_less_source_with_its_note() {
        let read = parse(&format!("{HOUSE}note = \"The council's valuation\"\n")).unwrap();
        assert_eq!(
            read[0].kind,
            ConfSourceKind::Custom {
                note: Some("The council's valuation".into()),
                request: None,
            }
        );
        let bare = parse(HOUSE).unwrap();
        assert_eq!(
            bare[0].kind,
            ConfSourceKind::Custom {
                note: None,
                request: None,
            }
        );
    }

    #[test]
    fn some_request_keys_without_the_required_ones_refuse_the_sources() {
        for part in [
            "address = \"https://example.com\"\n",
            "request = /p\n",
            "price_path = /p\n",
            "headers = \"A: 1\"\n",
            "key_placement = header\nkey_name = X\n",
        ] {
            assert_eq!(
                refusal(&format!("{HOUSE}{part}")),
                Err(ConfRefusalKind::Garbled { line: 1 }),
                "{part}"
            );
        }
    }

    #[test]
    fn a_header_without_a_colon_or_a_name_refuses_the_sources_at_its_line() {
        // The header line is line 7, after CUSTOM's six lines.
        let colonless = format!("{CUSTOM}headers = \"Accept: application/json\\nX-Token\"\n");
        assert_eq!(
            refusal(&colonless),
            Err(ConfRefusalKind::Garbled { line: 7 })
        );
        let blank_name = format!("{CUSTOM}headers = \": x\"\n");
        assert_eq!(
            refusal(&blank_name),
            Err(ConfRefusalKind::Garbled { line: 7 })
        );
        let spaced_name = format!("{CUSTOM}headers = \"X Token: x\"\n");
        assert_eq!(
            refusal(&spaced_name),
            Err(ConfRefusalKind::Garbled { line: 7 })
        );
    }

    #[test]
    fn debug_never_prints_the_key() {
        let read = parse(&format!("{BUILT_IN}api_key = \"hunter2\"\n")).unwrap();
        assert!(!format!("{:?}", read[0]).contains("hunter2"));
    }

    fn layer(home: &Path, folder: &str, text: &str) -> PathBuf {
        let dir = home.join(folder);
        std::fs::create_dir(&dir).expect("the folder is made");
        let path = dir.join("personal-ledger.conf");
        std::fs::write(&path, text).expect("the file is written");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        path
    }

    fn names(read: &ConfPriceSources) -> Vec<(String, ConfUpdates, Option<PathBuf>)> {
        read.sources
            .iter()
            .map(|kept| (kept.name.clone(), kept.updates, kept.source.clone()))
            .collect()
    }

    #[test]
    fn a_higher_layer_replaces_the_whole_section_by_folded_identity_and_records_the_override() {
        let home = tempfile::tempdir().unwrap();
        let system = layer(
            home.path(),
            "system",
            &format!("{CUSTOM}api_key = low\n\n{BUILT_IN}"),
        );
        let user = layer(
            home.path(),
            "user",
            &CUSTOM
                .replace("My feed", " my FEED ")
                .replace("daily", "hourly"),
        );
        let above = layer(
            home.path(),
            "cwd",
            &BUILT_IN
                .replace("Gecko", "Elsewhere")
                .replace("hourly", "manual_only"),
        );

        let read = ConfLayers::new(vec![
            (system.clone(), false),
            (user, true),
            (above.clone(), false),
            (home.path().join("missing.conf"), false),
        ])
        .read_price_sources();

        assert_eq!(read.refused, Vec::new());
        assert_eq!(
            names(&read),
            [
                ("my FEED".into(), ConfUpdates::Hourly, None),
                ("Elsewhere".into(), ConfUpdates::ManualOnly, Some(above)),
            ]
        );
        assert!(
            read.sources[0].api_key.is_none(),
            "the whole section is replaced, key included"
        );
    }

    #[test]
    fn a_refused_file_costs_only_its_sources() {
        let home = tempfile::tempdir().unwrap();
        let user = layer(home.path(), "user", CUSTOM);
        let bad = layer(home.path(), "cwd", &format!("{BUILT_IN}colour = red\n"));

        let read = ConfLayers::new(vec![(user, true), (bad.clone(), false)]).read_price_sources();

        assert_eq!(names(&read), [("My feed".into(), ConfUpdates::Daily, None)]);
        assert_eq!(
            read.refused,
            [ConfRefusal {
                path: bad,
                kind: ConfRefusalKind::Garbled { line: 4 }
            }]
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_loose_file_holding_a_source_is_refused_and_one_without_is_not_checked() {
        use std::os::unix::fs::PermissionsExt as _;
        let home = tempfile::tempdir().unwrap();
        let user = layer(home.path(), "user", CUSTOM);
        let loose = layer(home.path(), "cwd", BUILT_IN);
        let plain = layer(home.path(), "other", "[General]\ntoasts = true\n");
        for file in [&loose, &plain] {
            std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o644)).unwrap();
        }

        let read = ConfLayers::new(vec![(user, true), (loose.clone(), false), (plain, false)])
            .read_price_sources();

        assert_eq!(read.sources.len(), 1);
        assert_eq!(read.refused.len(), 1);
        assert_eq!(read.refused[0].path, loose);
    }
}
