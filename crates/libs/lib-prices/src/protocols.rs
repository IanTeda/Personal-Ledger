//! The ports `lib-prices` reaches the device through, its Router, and its Dialogs and their
//! outcomes. The device's Price Sources and their API keys are [`PriceSourcesFile`], which
//! `lib-prices-fetch` answers over `lib-config`; the transport is
//! [`PriceTransport`](crate::PriceTransport). The Ledger's Units it reads and writes through
//! `lib-units`' ports (ADR-0077).

use std::path::PathBuf;
use std::rc::Rc;

use lib_core::{PriceSourceId, UnitId};
use lib_toast::Notify;
use lib_units::{PriceLink, UnitRow};
use secrecy::{ExposeSecret, SecretString};

use crate::{
    Endpoint, Error, PriceSource, PriceSourceRecord, Result, linked_source, price_source,
    price_sources,
};

// `lib-units`' ports the moved rules name, in scope as `crate::protocols::` paths.
pub(crate) use lib_units::{SharedPorts, UnitRepository, UnitsPorts};

/// Where a device's Price Source comes from: the user's own `personal-ledger.conf`, which Settings
/// writes, or a file above it, an Override, whose source is refused Edit and Delete (ADR-0043's
/// amendment "Price Sources and their API keys belong to the device").
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceLayer {
    User,
    /// Set by this file, never written here.
    Override(PathBuf),
}

/// One source the device's configuration files hold: a built-in's name and Updates or a whole
/// Custom source, with its layer and any API key.
#[derive(Clone)]
pub struct DeviceSource {
    pub record: PriceSourceRecord,
    pub layer: SourceLayer,
    pub key: Option<SecretString>,
}

/// Never the key itself.
impl std::fmt::Debug for DeviceSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeviceSource")
            .field("record", &self.record)
            .field("layer", &self.layer)
            .field("key", &self.key.as_ref().map(|_| "[redacted]"))
            .finish()
    }
}

impl PartialEq for DeviceSource {
    fn eq(&self, other: &Self) -> bool {
        self.record == other.record
            && self.layer == other.layer
            && self.key.as_ref().map(ExposeSecret::expose_secret)
                == other.key.as_ref().map(ExposeSecret::expose_secret)
    }
}

impl Eq for DeviceSource {}

/// Why a configuration file's Price Sources weren't read, as Assistants' files are refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceFileRefusal {
    /// Others can read the file (`file`) or write its folder (`folder`).
    NotRestricted {
        file: bool,
        folder: bool,
    },
    /// A Price Source section the reader can't take, at this line.
    Garbled {
        line: usize,
    },
    Unreadable,
}

/// A configuration file whose Price Sources are missing, with why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefusedSourceFile {
    pub path: PathBuf,
    pub refusal: SourceFileRefusal,
}

impl RefusedSourceFile {
    /// The commands that restrict the file and its folder, the file's first: `chmod 600 <file>`,
    /// `chmod 700 <folder>`. None for a file refused another way.
    pub fn fixes(&self) -> Vec<String> {
        let SourceFileRefusal::NotRestricted { file, folder } = self.refusal else {
            return Vec::new();
        };
        let mut fixes = Vec::new();
        if file {
            fixes.push(format!("chmod 600 {}", self.path.display()));
        }
        if folder && let Some(parent) = self.path.parent() {
            fixes.push(format!("chmod 700 {}", parent.display()));
        }
        fixes
    }
}

/// Every Price Source the device's configuration files hold, merged across their layers, and every
/// file refused.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeviceSources {
    pub sources: Vec<DeviceSource>,
    pub refused: Vec<RefusedSourceFile>,
}

/// The device's Price Sources and their API keys (ADR-0043's amendment "Price Sources and their API
/// keys belong to the device"), each a section of a configuration file. A read merges every layer;
/// a write changes only the user's own file, its one section. Never undoable and never History: a
/// write is the file's, not the Ledger's. The built-ins' endpoints are code, never
/// written.
pub trait PriceSourcesFile {
    /// Every source the files hold, with its layer and key, and every file refused. A device with
    /// no configuration folder reads none.
    fn read(&self) -> DeviceSources;

    /// Adds `record`'s section to the user's file.
    ///
    /// # Errors
    /// [`crate::Error::SourceNameTaken`] when the device already has the source,
    /// [`crate::Error::SourceOverridden`] when a file above the user's sets it,
    /// [`crate::Error::SourcesFileRefused`] when the user's file fails its check,
    /// [`crate::Error::NoSourcesFile`] with no user's file, and
    /// [`crate::Error::SourcesNotWritten`] when the file can't be written.
    fn add(&self, record: &PriceSourceRecord) -> Result<()>;

    /// Replaces `record`'s section in the user's file, keeping its key.
    ///
    /// # Errors
    /// [`crate::Error::PriceSourceGone`] when the user's file has no such section, and as
    /// [`Self::add`].
    fn replace(&self, record: &PriceSourceRecord) -> Result<()>;

    /// Removes source `id`'s section, its key with it.
    ///
    /// # Errors
    /// As [`Self::replace`].
    fn remove(&self, id: PriceSourceId) -> Result<()>;

    /// Stores `key` for source `id`, replacing any. A built-in with no section gets one, holding
    /// its default name and Updates.
    ///
    /// # Errors
    /// As [`Self::replace`].
    fn set_key(&self, id: PriceSourceId, key: SecretString) -> Result<()>;

    /// Removes source `id`'s key; nothing when it has none.
    ///
    /// # Errors
    /// As [`Self::replace`].
    fn remove_key(&self, id: PriceSourceId) -> Result<()>;

    /// The records of every source read, without their layers or keys.
    fn price_source_records(&self) -> Vec<PriceSourceRecord> {
        self.read()
            .sources
            .into_iter()
            .map(|source| source.record)
            .collect()
    }

    /// The sources as the Presenters list them, shared. A handle that keeps its read keeps this
    /// too, so a page asking several times a key press and on every render builds it once per
    /// read; this default builds it afresh.
    fn catalogue(&self) -> Rc<SourceCatalogue> {
        Rc::new(SourceCatalogue::new(self.read()))
    }
}

/// The device's Price Sources as one handle, built once by each Client and held beside its
/// `LedgerPorts`, so it outlives a Ledger closing.
pub type SharedPriceSources = Rc<dyn PriceSourcesFile>;

/// Whether the device holds an API key for a Price Source: the pane's API key fact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyState {
    NotSet,
    Saved,
}

/// The device's Price Source records which make the
/// sources ([`price_sources`]): owned, so the sources can borrow from it.
#[derive(Debug, Clone)]
pub struct SourceCatalogue {
    records: Vec<PriceSourceRecord>,
    device: DeviceSources,
}

impl SourceCatalogue {
    pub fn new(device: DeviceSources) -> Self {
        Self {
            records: device
                .sources
                .iter()
                .map(|source| source.record.clone())
                .collect(),
            device,
        }
    }

    /// The file layer source `id` comes from; `None` for one no file holds and a
    /// built-in on its defaults, which are the user's to change.
    pub fn layer(&self, id: PriceSourceId) -> Option<&SourceLayer> {
        self.device_source(id).map(|source| &source.layer)
    }

    /// The file that sets source `id` above the user's, which refuses its Edit and Delete.
    pub fn overridden_by(&self, id: PriceSourceId) -> Option<&std::path::Path> {
        match self.layer(id)? {
            SourceLayer::Override(path) => Some(path),
            SourceLayer::User => None,
        }
    }

    /// Source `id`'s API key, if the device holds one.
    pub fn key(&self, id: PriceSourceId) -> Option<SecretString> {
        self.device_source(id)?.key.clone()
    }

    pub fn key_state(&self, id: PriceSourceId) -> KeyState {
        if self
            .device_source(id)
            .is_some_and(|source| source.key.is_some())
        {
            KeyState::Saved
        } else {
            KeyState::NotSet
        }
    }

    /// The files whose Price Sources are missing.
    pub fn refused(&self) -> &[RefusedSourceFile] {
        &self.device.refused
    }

    fn device_source(&self, id: PriceSourceId) -> Option<&DeviceSource> {
        self.device
            .sources
            .iter()
            .find(|source| source.record.id() == id)
    }

    /// Every source, in [`price_sources`]' order.
    pub fn sources(&self) -> Vec<PriceSource<'_>> {
        price_sources(&self.records)
    }

    pub fn source(&self, id: PriceSourceId) -> Option<PriceSource<'_>> {
        price_source(&self.records, id)
    }

    /// The source `link` names, or `None` when this device lacks it: the Unit reads Not on this
    /// device.
    pub fn linked(&self, link: &PriceLink) -> Option<PriceSource<'_>> {
        linked_source(&self.records, &link.source)
    }

    /// The source `unit`'s link names; `None` with no link, or when this device lacks the source.
    pub fn linked_unit(&self, unit: &UnitRow) -> Option<PriceSource<'_>> {
        self.linked(unit.link.as_ref()?)
    }

    /// Whether `unit` can be fetched, with `base` the Ledger's base Unit: the one rule every
    /// fetch, scheduled, asked for or backfilled, reads. A deactivated Unit, the base Unit (which
    /// has no price, since everything is valued in it), a Unit with no link (priced by hand), one
    /// whose source this device lacks and one on a source with no request are never fetched.
    pub(crate) fn fetching(&self, unit: &UnitRow, base: UnitId) -> Fetching<'_> {
        if !unit.is_active {
            return Fetching::Not(Unfetched::Inactive);
        }
        if unit.id == base {
            return Fetching::Not(Unfetched::BaseUnit);
        }
        let Some(link) = &unit.link else {
            return Fetching::Not(Unfetched::NoLink);
        };
        let Some(source) = self.linked(link) else {
            return Fetching::Not(Unfetched::NotOnDevice);
        };
        match source.endpoint() {
            Some(endpoint) => Fetching::By { source, endpoint },
            None => Fetching::Not(Unfetched::NoRequest),
        }
    }

    /// The stored records, for a rule that reads them beside the sources.
    pub fn records(&self) -> &[PriceSourceRecord] {
        &self.records
    }
}

/// What [`SourceCatalogue::fetching`] answers for a Unit: the source that fetches it and the
/// request it is asked with, or why it isn't fetched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fetching<'a> {
    By {
        source: PriceSource<'a>,
        endpoint: &'a Endpoint,
    },
    Not(Unfetched),
}

impl<'a> Fetching<'a> {
    /// The source fetching the Unit; `None` when it isn't fetched.
    pub(crate) fn source(self) -> Option<PriceSource<'a>> {
        match self {
            Self::By { source, .. } => Some(source),
            Self::Not(_) => None,
        }
    }
}

/// Why a Unit isn't fetched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unfetched {
    Inactive,
    BaseUnit,
    NoLink,
    NotOnDevice,
    NoRequest,
}

impl Unfetched {
    /// The refusal a person's fetch of the Unit meets: a source this device lacks is gone, which
    /// a person can add back; every other reason is a Unit that is never fetched.
    pub(crate) fn refusal(self) -> Error {
        match self {
            Self::NotOnDevice => Error::PriceSourceGone,
            Self::Inactive | Self::BaseUnit | Self::NoLink | Self::NoRequest => Error::NotFetched,
        }
    }
}

/// What a confirmed price source Dialog did, handed to the Price Sources table when it closes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PriceSourcesOutcome {
    SourceSaved {
        name: String,
        /// The source, when the save stored a key for it: its Key missing and Key rejected
        /// failures clear.
        key_stored: Option<PriceSourceId>,
    },
    /// `stranded` Units' links name the deleted source, so they read Not on this device.
    SourceDeleted { name: String, stranded: usize },
}

/// A price source Dialog, as the Price Sources table asks the Router to open it and as its view
/// model names the one open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PriceSourcesDialog {
    AddPriceSource,
    /// Add price source… for the Unit whose link names a source this device lacks: the Add Dialog
    /// with that name filled in and read-only.
    AddPriceSourceFor(UnitId),
    EditPriceSource(PriceSourceId),
    DeletePriceSource(PriceSourceId),
}

/// Navigation out of the Price Sources table's Presenter, implemented by each Client: its Dialogs,
/// and its Toasts through [`Notify`].
pub trait PriceSourcesRouter: Notify {
    /// Builds `dialog`'s Presenter and hosts its View. Returns whether it opened: a Dialog on a
    /// row removed since it was asked for has no Presenter to build.
    fn open_dialog(&mut self, dialog: PriceSourcesDialog) -> bool;

    /// The Edit price source Dialog on source `id` with its Symbol focused: Settings › Price
    /// Sources' `t` on a Custom source no Unit of the Open Ledger uses, whose test needs a symbol
    /// typed (#1872). A Client that can't focus a field opens the Edit Dialog as it is.
    fn open_symbol_test(&mut self, id: PriceSourceId) -> bool {
        self.open_dialog(PriceSourcesDialog::EditPriceSource(id))
    }
}
