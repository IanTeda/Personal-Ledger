//! The contract every [`PriceSourcesFile`] keeps, run against both the in-memory files here and
//! `lib-prices-fetch`'s `ConfPriceSourcesFile`, so the fake the Presenter tests use can be trusted.
//! Each check is a function a consumer runs from its own test.

use std::path::PathBuf;

use crate::fake::InMemoryPriceSourcesFile;
use crate::interactor::AddPriceSource;
use crate::protocols::{PriceSourcesFile, SourceLayer};
use crate::{
    COINGECKO, Endpoint, Error, KeyPlacement, PriceSourceAuth, PriceSourceRecord, Updates,
};

/// A Custom source whose key travels in a header, that sends a fixed header and that has a keyed
/// history request, so its auth, headers and history round-trip too.
fn custom_source(name: &str) -> AddPriceSource {
    AddPriceSource {
        name: name.into(),
        note: None,
        endpoint: Some(Endpoint {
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
        }),
        updates: Updates::Hourly,
    }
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
    a_request_less_source_reads_back_with_its_note(&factory.empty());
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
        note: source.note,
        updates: source.updates,
    })
}

/// A Custom source with no request and a note, priced by hand.
fn request_less_record(name: &str) -> PriceSourceRecord {
    PriceSourceRecord::Custom(crate::CustomSource {
        id: crate::custom_source_id(name),
        name: name.into(),
        endpoint: None,
        note: Some("https://valuer.example.com/house".into()),
        updates: Updates::ManualOnly,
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

/// A Custom source with no request reads back request-less, its note kept, and a request edited
/// into it reads back too.
pub fn a_request_less_source_reads_back_with_its_note(file: &impl PriceSourcesFile) {
    let house = request_less_record("House");
    file.add(&house).expect("no source has the name");
    assert_eq!(sorted(file), vec![mine(house.clone(), None)]);

    let PriceSourceRecord::Custom(mut fetching) = house else {
        unreachable!("a Custom record");
    };
    let PriceSourceRecord::Custom(requested) = custom_record("House") else {
        unreachable!("a Custom record");
    };
    fetching.endpoint = requested.endpoint;
    let fetching = PriceSourceRecord::Custom(fetching);
    file.replace(&fetching).expect("the source is the user's");
    assert_eq!(sorted(file), vec![mine(fetching, None)]);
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
    edited
        .endpoint
        .as_mut()
        .expect("the source has a request")
        .address = "https://elsewhere.example.com".into();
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
    fn the_in_memory_price_sources_file_keeps_the_contract() {
        price_sources_file_run_all(&mut InMemorySourcesFactory);
    }
}
