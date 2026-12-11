//! The device's Price Sources (ADR-0043's amendment "Price Sources and their API keys belong to the
//! device", ADR-0062's amendment): [`ConfPriceSourcesFile`] answers `lib-prices`' `PriceSourcesFile`
//! over `lib_config`'s [`ConfigWriter`], which reads the `[Price-Source-<slug>]` sections of every
//! configuration file layer behind the ownership check and writes the user's own file. Only types
//! are mapped here; `lib_config` keeps the format, the merge, the writer and the check, as it does
//! for Assistants.

use std::cell::RefCell;
use std::rc::Rc;

use lib_config::{
    ConfBuiltIn, ConfCustomSource, ConfHistory, ConfHistoryShape, ConfKeyField, ConfKeyPlacement,
    ConfPriceSource, ConfRefusal, ConfRefusalKind, ConfSourceId, ConfSourceKind, ConfUpdates,
    ConfigWriter,
};
use lib_prices::{
    BUILT_IN_SOURCES, BuiltInOverride, CustomSource, DeviceSource, DeviceSources, Endpoint,
    HistoryEndpoint, HistoryRef, KeyPlacement, PriceSourceAuth, PriceSourceId, PriceSourceRecord,
    PriceSourcesFile, RefusedSourceFile, RequestHeader, SeriesShape, SourceCatalogue,
    SourceFileRefusal, SourceLayer, Updates, built_in, custom_source_id,
};
use secrecy::SecretString;

use crate::Result;

/// The device's Price Sources, as the configuration files `writer` reads give them, written to its
/// target, the user's `personal-ledger.conf`. With no target, as on a device with no configuration
/// folder, it reads none and refuses every write. A read, and the catalogue built from it, are
/// kept until this handle writes, so a page drawing every frame never reads the disk or rebuilds
/// the catalogue each time.
#[derive(Debug, Default)]
pub struct ConfPriceSourcesFile {
    writer: ConfigWriter,
    read: RefCell<Option<DeviceSources>>,
    catalogue: RefCell<Option<Rc<SourceCatalogue>>>,
}

impl ConfPriceSourcesFile {
    /// The Price Sources of `config`'s files, as start-up found them, written through its writer.
    pub fn device(config: &lib_config::Config) -> Self {
        Self::over(config.writer().clone())
    }

    pub fn over(writer: ConfigWriter) -> Self {
        Self {
            writer,
            read: RefCell::new(None),
            catalogue: RefCell::new(None),
        }
    }

    /// The files read afresh, mapped.
    fn read_files(&self) -> DeviceSources {
        if self.writer.target().is_none() {
            return DeviceSources::default();
        }
        let read = self.writer.price_sources();
        DeviceSources {
            sources: read.sources.into_iter().filter_map(device_source).collect(),
            refused: read.refused.into_iter().map(refused_file).collect(),
        }
    }

    /// Refuses a write to source `id` as the files stand: no user's file, a user's file that fails
    /// its check, or a source a file above the user's sets.
    fn writable(&self, id: PriceSourceId) -> Result<DeviceSources> {
        let target = self
            .writer
            .target()
            .ok_or(lib_prices::Error::NoSourcesFile)?;
        let device = self.read_files();
        if device.refused.iter().any(|refused| refused.path == target) {
            return Err(lib_prices::Error::SourcesFileRefused.into());
        }
        let overridden = device.sources.iter().any(|source| {
            source.record.id() == id && matches!(source.layer, SourceLayer::Override(_))
        });
        if overridden {
            return Err(lib_prices::Error::SourceOverridden.into());
        }
        Ok(device)
    }

    /// Runs `write`, then forgets the kept read and catalogue, whatever came of it.
    fn write(
        &self,
        id: PriceSourceId,
        write: impl FnOnce(&DeviceSources) -> Result<()>,
    ) -> Result<()> {
        let outcome = self.writable(id).and_then(|device| write(&device));
        self.read.replace(None);
        self.catalogue.replace(None);
        outcome
    }
}

impl PriceSourcesFile for ConfPriceSourcesFile {
    fn read(&self) -> DeviceSources {
        self.read
            .borrow_mut()
            .get_or_insert_with(|| self.read_files())
            .clone()
    }

    fn catalogue(&self) -> Rc<SourceCatalogue> {
        if let Some(kept) = self.catalogue.borrow().as_ref() {
            return Rc::clone(kept);
        }
        let built = Rc::new(SourceCatalogue::new(self.read()));
        self.catalogue.replace(Some(Rc::clone(&built)));
        built
    }

    fn add(&self, record: &PriceSourceRecord) -> lib_prices::Result<()> {
        Ok(self.write(record.id(), |device| {
            if device
                .sources
                .iter()
                .any(|source| source.record.id() == record.id())
            {
                return Err(lib_prices::Error::SourceNameTaken.into());
            }
            let source = conf_source(record, None)?;
            Ok(self
                .writer
                .add_price_source(&source)
                .map_err(write_refusal)?)
        })?)
    }

    fn replace(&self, record: &PriceSourceRecord) -> lib_prices::Result<()> {
        Ok(self.write(record.id(), |device| {
            let kept = users_source(device, record.id())?;
            let source = conf_source(record, kept.key.clone())?;
            Ok(self
                .writer
                .replace_price_source(&source)
                .map_err(write_refusal)?)
        })?)
    }

    fn remove(&self, id: PriceSourceId) -> lib_prices::Result<()> {
        Ok(self.write(id, |device| {
            let kept = users_source(device, id)?;
            Ok(self
                .writer
                .remove_price_source(&conf_id(&kept.record)?)
                .map_err(write_refusal)?)
        })?)
    }

    fn set_key(&self, id: PriceSourceId, key: SecretString) -> lib_prices::Result<()> {
        Ok(self.write(id, |device| {
            let record = match users_source(device, id) {
                Ok(kept) => kept.record.clone(),
                // A built-in on its defaults has no section yet: one is added holding them.
                Err(_) => {
                    let defaults = defaults(id).ok_or(lib_prices::Error::PriceSourceGone)?;
                    let source = conf_source(&defaults, None)?;
                    self.writer
                        .add_price_source(&source)
                        .map_err(write_refusal)?;
                    defaults
                }
            };
            Ok(self
                .writer
                .set_price_source_key(&conf_id(&record)?, &key)
                .map_err(write_refusal)?)
        })?)
    }

    fn remove_key(&self, id: PriceSourceId) -> lib_prices::Result<()> {
        Ok(self.write(id, |device| {
            let kept = users_source(device, id)?;
            if kept.key.is_none() {
                return Ok(());
            }
            Ok(self
                .writer
                .remove_price_source_key(&conf_id(&kept.record)?)
                .map_err(write_refusal)?)
        })?)
    }
}

/// Source `id` as the user's own file holds it.
fn users_source(device: &DeviceSources, id: PriceSourceId) -> Result<&DeviceSource> {
    Ok(device
        .sources
        .iter()
        .find(|source| source.record.id() == id && source.layer == SourceLayer::User)
        .ok_or(lib_prices::Error::PriceSourceGone)?)
}

/// Built-in `id`'s name and Updates as it ships.
fn defaults(id: PriceSourceId) -> Option<PriceSourceRecord> {
    let source = built_in(id)?;
    Some(PriceSourceRecord::BuiltIn(BuiltInOverride {
        id,
        name: source.name.to_string(),
        updates: source.updates,
    }))
}

/// The refusal a failed write is, its cause logged since the refusal names none.
fn write_refusal(error: lib_config::Error) -> lib_prices::Error {
    match error {
        lib_config::Error::PriceSourceInUse => lib_prices::Error::SourceNameTaken,
        lib_config::Error::NoSuchPriceSource => lib_prices::Error::PriceSourceGone,
        other => {
            tracing::error!(error = %other, "Couldn't write the device's Price Sources");
            lib_prices::Error::SourcesNotWritten
        }
    }
}

fn refused_file(refused: ConfRefusal) -> RefusedSourceFile {
    RefusedSourceFile {
        path: refused.path,
        refusal: match refused.kind {
            ConfRefusalKind::NotRestricted { file, folder } => {
                SourceFileRefusal::NotRestricted { file, folder }
            }
            ConfRefusalKind::Garbled { line } => SourceFileRefusal::Garbled { line },
            ConfRefusalKind::Unreadable => SourceFileRefusal::Unreadable,
        },
    }
}

/// The source `kept` is, or `None` for a built-in `lib-prices` doesn't ship, which is logged.
fn device_source(kept: ConfPriceSource) -> Option<DeviceSource> {
    let updates = updates(kept.updates);
    let record = match kept.kind {
        ConfSourceKind::BuiltIn(conf) => {
            let Some(source) = BUILT_IN_SOURCES
                .iter()
                .find(|source| source.key == conf.key())
            else {
                tracing::error!(
                    key = conf.key(),
                    "Read a built-in Price Source this Client lacks"
                );
                return None;
            };
            PriceSourceRecord::BuiltIn(BuiltInOverride {
                id: source.id,
                name: kept.name,
                updates,
            })
        }
        ConfSourceKind::Custom { note, request } => PriceSourceRecord::Custom(CustomSource {
            id: custom_source_id(&kept.name),
            name: kept.name,
            endpoint: request.map(|request| endpoint(*request)),
            note,
            updates,
        }),
    };
    Some(DeviceSource {
        record,
        layer: kept.source.map_or(SourceLayer::User, SourceLayer::Override),
        key: kept.api_key,
    })
}

fn endpoint(custom: ConfCustomSource) -> Endpoint {
    Endpoint {
        address: custom.address.into(),
        request: custom.request.into(),
        price_path: custom.price_path.into(),
        auth: custom
            .key_field
            .map_or(PriceSourceAuth::None, |field| PriceSourceAuth::ApiKey {
                placement: match field.placement {
                    ConfKeyPlacement::Param => KeyPlacement::Param,
                    ConfKeyPlacement::Header => KeyPlacement::Header,
                },
                name: field.name.into(),
                optional: false,
            }),
        headers: custom
            .headers
            .iter()
            .map(|header| {
                #[expect(
                    clippy::expect_used,
                    reason = "lib-config refuses a header without a colon, so every header has one"
                )]
                let (name, value) = header
                    .split_once(':')
                    .expect("lib-config refuses a header without a colon");
                RequestHeader {
                    name: name.trim().to_string().into(),
                    value: value.trim().to_string().into(),
                }
            })
            .collect::<Vec<_>>()
            .into(),
        batch: None,
        history: custom.history.map(|history| {
            HistoryRef::from(HistoryEndpoint {
                request: history.request.into(),
                series_path: history.series_path.into(),
                date_path: history.date_path.into(),
                price_path: history.price_path.into(),
                shape: match history.shape {
                    ConfHistoryShape::Points => SeriesShape::Points,
                    ConfHistoryShape::Keyed => SeriesShape::Keyed,
                },
            })
        }),
    }
}

/// `record` as its section, carrying `api_key`.
fn conf_source(
    record: &PriceSourceRecord,
    api_key: Option<SecretString>,
) -> Result<ConfPriceSource> {
    let (name, updates, kind) = match record {
        PriceSourceRecord::BuiltIn(source) => (
            source.name.clone(),
            source.updates,
            ConfSourceKind::BuiltIn(conf_built_in(source.id)?),
        ),
        PriceSourceRecord::Custom(source) => (
            source.name.clone(),
            source.updates,
            ConfSourceKind::Custom {
                note: source.note.clone(),
                request: source
                    .endpoint
                    .as_ref()
                    .map(|endpoint| Box::new(conf_custom(endpoint))),
            },
        ),
    };
    Ok(ConfPriceSource {
        name,
        updates: conf_updates(updates),
        kind,
        api_key,
        source: None,
    })
}

fn conf_id(record: &PriceSourceRecord) -> Result<ConfSourceId> {
    Ok(match record {
        PriceSourceRecord::BuiltIn(source) => ConfSourceId::BuiltIn(conf_built_in(source.id)?),
        PriceSourceRecord::Custom(source) => ConfSourceId::Custom(source.name.clone()),
    })
}

/// Built-in `id`'s section key; an unknown id has none, which is never written.
fn conf_built_in(id: PriceSourceId) -> Result<ConfBuiltIn> {
    let key = built_in(id).map(|source| source.key);
    [
        ConfBuiltIn::CoinGecko,
        ConfBuiltIn::YahooFinance,
        ConfBuiltIn::Frankfurter,
    ]
    .into_iter()
    .find(|conf| Some(conf.key()) == key)
    .ok_or_else(|| {
        tracing::error!(price_source_id = %id, "A Price Source with no section was written");
        lib_prices::Error::PriceSourceGone.into()
    })
}

fn conf_custom(endpoint: &Endpoint) -> ConfCustomSource {
    ConfCustomSource {
        address: endpoint.address.to_string(),
        request: endpoint.request.to_string(),
        price_path: endpoint.price_path.to_string(),
        key_field: match &endpoint.auth {
            PriceSourceAuth::None => None,
            PriceSourceAuth::ApiKey {
                placement, name, ..
            } => Some(ConfKeyField {
                placement: match placement {
                    KeyPlacement::Param => ConfKeyPlacement::Param,
                    KeyPlacement::Header => ConfKeyPlacement::Header,
                },
                name: name.to_string(),
            }),
        },
        headers: endpoint
            .headers
            .iter()
            .map(|header| format!("{}: {}", header.name, header.value))
            .collect(),
        history: endpoint.history.as_deref().map(|history| ConfHistory {
            request: history.request.to_string(),
            series_path: history.series_path.to_string(),
            date_path: history.date_path.to_string(),
            price_path: history.price_path.to_string(),
            // A Custom source never holds the columns shape, which only the built-in table uses.
            shape: match history.shape {
                SeriesShape::Keyed => ConfHistoryShape::Keyed,
                SeriesShape::Points | SeriesShape::Columns { .. } => ConfHistoryShape::Points,
            },
        }),
    }
}

fn updates(updates: ConfUpdates) -> Updates {
    match updates {
        ConfUpdates::Every15Minutes => Updates::Every15Minutes,
        ConfUpdates::Hourly => Updates::Hourly,
        ConfUpdates::Daily => Updates::Daily,
        ConfUpdates::ManualOnly => Updates::ManualOnly,
    }
}

fn conf_updates(updates: Updates) -> ConfUpdates {
    match updates {
        Updates::Every15Minutes => ConfUpdates::Every15Minutes,
        Updates::Hourly => ConfUpdates::Hourly,
        Updates::Daily => ConfUpdates::Daily,
        Updates::ManualOnly => ConfUpdates::ManualOnly,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use lib_prices::KeyState;

    use lib_prices::contract::{self, PriceSourcesFileFactory};

    use super::*;

    /// Each check's files in a folder of their own under one temporary home, each restricted as
    /// the ownership check wants.
    struct ConfFiles {
        home: tempfile::TempDir,
        made: usize,
    }

    impl ConfFiles {
        fn new() -> Self {
            Self {
                home: tempfile::tempdir().expect("a temporary directory"),
                made: 0,
            }
        }

        /// A new `personal-ledger.conf` path in a folder of its own, not yet made.
        fn path(&mut self, folder: &str) -> PathBuf {
            self.made += 1;
            self.home
                .path()
                .join(self.made.to_string())
                .join(folder)
                .join("personal-ledger.conf")
        }
    }

    impl PriceSourcesFileFactory for ConfFiles {
        type File = ConfPriceSourcesFile;

        fn empty(&mut self) -> ConfPriceSourcesFile {
            let user = self.path("personal-ledger");
            ConfPriceSourcesFile::over(ConfigWriter::with_layer_files(
                Some(user.clone()),
                vec![(user, true)],
            ))
        }

        fn overriding(&mut self, record: &PriceSourceRecord) -> (ConfPriceSourcesFile, PathBuf) {
            let user = self.path("personal-ledger");
            let system = self.path("etc");
            // Written as an administrator's file would be, restricted.
            let writer = ConfigWriter::with_layer_files(Some(system.clone()), Vec::new());
            writer
                .add_price_source(&conf_source(record, None).expect("a written source"))
                .expect("the system file writes");
            let file = ConfPriceSourcesFile::over(ConfigWriter::with_layer_files(
                Some(user.clone()),
                vec![(system.clone(), false), (user, true)],
            ));
            (file, system)
        }
    }

    #[test]
    fn the_conf_file_keeps_the_price_sources_file_contract() {
        contract::price_sources_file_run_all(&mut ConfFiles::new());
    }

    #[test]
    fn the_catalogue_is_built_once_per_read_and_again_after_a_write() {
        let mut files = ConfFiles::new();
        let file = files.empty();

        let first = file.catalogue();
        let again = file.catalogue();
        assert!(Rc::ptr_eq(&first, &again), "no write between: one build");

        file.set_key(lib_prices::COINGECKO, "CG-1".to_string().into())
            .expect("a built-in takes a key");
        let after = file.catalogue();
        assert!(
            !Rc::ptr_eq(&first, &after),
            "a write between: a second build"
        );
        assert_eq!(after.key_state(lib_prices::COINGECKO), KeyState::Saved);
        assert_eq!(first.key_state(lib_prices::COINGECKO), KeyState::NotSet);
    }

    #[test]
    fn with_no_local_configuration_folder_none_are_read_and_every_write_is_refused() {
        let file = ConfPriceSourcesFile::default();
        assert_eq!(file.read(), DeviceSources::default());
        assert_eq!(
            file.set_key(lib_prices::COINGECKO, "k".to_string().into()),
            Err(lib_prices::Error::NoSourcesFile)
        );
    }

    #[test]
    fn a_key_is_written_into_its_sources_section_and_never_into_the_ledger() {
        let mut files = ConfFiles::new();
        let file = files.empty();
        file.set_key(lib_prices::COINGECKO, "CG-1".to_string().into())
            .expect("a built-in takes a key");

        let path = file.writer.target().expect("a target").to_path_buf();
        let text = std::fs::read_to_string(path).expect("the file reads");
        assert!(text.contains("[Price-Source-coingecko]"), "{text}");
        assert!(text.contains("api_key = \"CG-1\""), "{text}");
    }

    #[cfg(unix)]
    #[test]
    fn a_loose_users_file_is_refused_naming_its_fix_and_never_written() {
        use std::os::unix::fs::PermissionsExt as _;

        let mut files = ConfFiles::new();
        let file = files.empty();
        file.set_key(lib_prices::COINGECKO, "CG-1".to_string().into())
            .expect("a built-in takes a key");
        let path = file.writer.target().expect("a target").to_path_buf();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644))
            .expect("the file is loosened");
        let before = std::fs::read_to_string(&path).expect("the file reads");

        let fresh = ConfPriceSourcesFile::over(file.writer.clone());
        let read = fresh.read();
        assert_eq!(read.sources, Vec::new(), "its sources aren't read");
        let loose = RefusedSourceFile {
            path: path.clone(),
            refusal: SourceFileRefusal::NotRestricted {
                file: true,
                folder: false,
            },
        };
        assert_eq!(read.refused, std::slice::from_ref(&loose));
        assert_eq!(loose.fixes(), [format!("chmod 600 {}", path.display())]);
        assert_eq!(
            fresh.remove_key(lib_prices::COINGECKO),
            Err(lib_prices::Error::SourcesFileRefused)
        );
        assert_eq!(
            std::fs::read_to_string(&path).expect("the file reads"),
            before
        );
    }
}
