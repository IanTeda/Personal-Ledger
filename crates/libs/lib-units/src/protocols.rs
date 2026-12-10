//! The ports the Units Interactors reach storage through. They are synchronous (ADR-0046): an
//! adapter serves reads from memory and queues each write, so a write never fails here; a failed
//! save is the adapter's to report. `fake` implements them in memory.
//!
//! The Presenters reach the ports together, through [`UnitsPorts`], and ask for navigation through
//! [`UnitsRouter`], which each Client implements.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use lib_core::{AccountType, Date, Money, PriceSourceId, UnitId};
use lib_toast::Notify;
use secrecy::{ExposeSecret, SecretString};

use crate::{
    PriceLink, PriceSource, PriceSourceRecord, Result, UnitRow, linked_source, price_source,
    price_sources,
};

/// The Units on the Ledger.
pub trait UnitRepository {
    /// Every Unit, in no particular order.
    fn units(&self) -> Vec<UnitRow>;

    /// How many Units there are. A store answers it from its row count; the default clones every
    /// row to count them, so a store that holds the rows overrides it.
    fn unit_count(&self) -> usize {
        self.units().len()
    }

    /// The Unit `id`. The default clones every row to find it, so a store that holds the rows
    /// overrides it.
    fn unit(&self, id: UnitId) -> Option<UnitRow> {
        self.units().into_iter().find(|unit| unit.id == id)
    }

    /// Writes `unit`, replacing the row with its id or adding it.
    fn upsert_unit(&mut self, unit: UnitRow);

    fn delete_unit(&mut self, id: UnitId);
}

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
/// write is the file's, not the Ledger's. Manual entry and the built-ins' endpoints are code, never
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

    /// The sources as the Presenters list them, read once.
    fn catalogue(&self) -> SourceCatalogue {
        SourceCatalogue::new(self.read())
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

/// Which Unit is the base: what new Accounts default to and what the net worth is figured in.
pub trait BaseUnitRepository {
    fn base_unit(&self) -> UnitId;

    fn set_base_unit(&mut self, id: UnitId);
}

/// How many rows in other domains name a Unit. A read port, so `lib-units` needn't depend on the
/// Accounts, Bills or Budgets crates to refuse deleting a Unit in use.
pub trait UnitUsage {
    fn unit_usage(&self, id: UnitId) -> UnitUse;
}

/// The Accounts held in a Unit, for the detail pane's ACCOUNTS group and its Used by count. A read
/// port, so `lib-units` needn't depend on the Accounts crate.
pub trait UnitHoldings {
    /// The Accounts whose Unit is `id`, in the Ledger's order.
    fn unit_holdings(&self, id: UnitId) -> Vec<Holding>;
}

/// When the Accounts held in a Unit were opened: how far back its history backfills (ADR-0043's
/// backfill amendment). A read port, so `lib-units` needn't depend on the Accounts crate.
pub trait UnitOpenings {
    /// The earliest Opened date of the Accounts whose Unit is `id`, deactivated ones included;
    /// `None` when no Account counts in it.
    fn earliest_opened(&self, id: UnitId) -> Option<Date>;
}

/// One Account held in a Unit, as the Units page shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Holding {
    pub name: String,
    pub kind: AccountType,
    pub balance: Money,
    pub transactions: u32,
}

/// How many rows name a Unit, carried by the delete refusal so a Dialog can say why and offer
/// Deactivate instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UnitUse {
    pub accounts: usize,
    pub bill_plans: usize,
    pub budgets: usize,
    pub locations: usize,
    /// Institutions naming the Unit as their Usual unit.
    pub institutions: usize,
}

impl UnitUse {
    pub fn is_used(self) -> bool {
        self.accounts + self.bill_plans + self.budgets + self.locations + self.institutions > 0
    }
}

/// One usage for every Unit: the usage a caller read for the one Unit it writes, copied out so no
/// borrow of the store it came from is held across the write, or none for a write that reads none.
impl UnitUsage for UnitUse {
    fn unit_usage(&self, _id: UnitId) -> UnitUse {
        *self
    }
}

/// Every Units port, as one value the Presenters share. An Interactor writes through several ports
/// at once, so [`Self::split_mut`] lends them out together rather than one `&mut` at a time.
pub trait UnitsPorts {
    fn units(&self) -> &dyn UnitRepository;

    fn base_unit(&self) -> &dyn BaseUnitRepository;

    fn usage(&self) -> &dyn UnitUsage;

    fn holdings(&self) -> &dyn UnitHoldings;

    fn openings(&self) -> &dyn UnitOpenings;

    fn split_mut(&mut self) -> PortsMut<'_>;
}

/// The device's Price Source records with Manual entry's localised name, which together make the
/// sources ([`price_sources`]): owned, so the sources can borrow from it.
#[derive(Debug, Clone)]
pub struct SourceCatalogue {
    records: Vec<PriceSourceRecord>,
    device: DeviceSources,
    manual: String,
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
            manual: lib_locale::msg::price_source_manual_entry(),
        }
    }

    /// The file layer source `id` comes from; `None` for one no file holds, Manual entry and a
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
        if self.key(id).is_some() {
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
        price_sources(&self.records, &self.manual)
    }

    pub fn source(&self, id: PriceSourceId) -> Option<PriceSource<'_>> {
        price_source(&self.records, &self.manual, id)
    }

    /// The source `link` names, or `None` when this device lacks it: the Unit reads Not on this
    /// device.
    pub fn linked(&self, link: &PriceLink) -> Option<PriceSource<'_>> {
        linked_source(&self.records, &self.manual, &link.source)
    }

    /// The stored records, for a rule that reads them beside the sources.
    pub fn records(&self) -> &[PriceSourceRecord] {
        &self.records
    }

    /// Manual entry's name in the Locale.
    pub fn manual_name(&self) -> &str {
        &self.manual
    }
}

/// The ports borrowed together for one Interactor call.
pub struct PortsMut<'a> {
    pub units: &'a mut dyn UnitRepository,
    pub base_unit: &'a mut dyn BaseUnitRepository,
    pub usage: &'a dyn UnitUsage,
}

/// The ports as the page and its Dialogs hold them: one set, shared, so a Unit a Dialog adds is in
/// the page's table as soon as the Dialog closes. Single-threaded, as both Clients' UI threads are.
pub type SharedPorts = Rc<RefCell<dyn UnitsPorts>>;

/// What a Dialog did to a Unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitChange {
    /// Added or edited.
    Saved,
    Deleted,
    Deactivated,
    Reactivated,
    BaseSet,
}

/// What a confirmed Units Dialog did, handed to the page when the Dialog closes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnitsOutcome {
    /// What a Dialog did to the Unit `code`.
    Unit { change: UnitChange, code: String },
    /// A price was set by hand for the Unit `code`, in the week starting `week`.
    PriceSet { code: String, week: Date },
    SourceSaved {
        name: String,
        /// The source, when the save stored a key for it: its Key missing and Key rejected
        /// failures clear.
        key_stored: Option<PriceSourceId>,
    },
    /// `stranded` Units' links name the deleted source, so they read Not on this device.
    SourceDeleted { name: String, stranded: usize },
}

/// A Units Dialog, as the page asks the Router to open it and as its view model names the one
/// open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitsDialog {
    AddUnit,
    EditUnit(UnitId),
    DeleteUnit(UnitId),
    /// With the Unit the palette named chosen, else the base Unit, which the Dialog opens on.
    SetBaseUnit(Option<UnitId>),
    SetPrice(UnitId),
    AddPriceSource,
    /// Add price source… for the Unit whose link names a source this device lacks: the Add Dialog
    /// with that name filled in and read-only.
    AddPriceSourceFor(UnitId),
    EditPriceSource(PriceSourceId),
    DeletePriceSource(PriceSourceId),
}

/// Navigation out of the Units Presenters, implemented by each Client. The Client passes it into
/// each `handle` call rather than the Presenter holding it, since the Desktop can only open a
/// Dialog with the gpui context that call runs in. A Toast or status-line message goes to the
/// Shell through [`Notify`] (ADR-0048).
///
/// A Unit's pricing actions leave the page here, as Bills hands off Pay (ADR-0077's amendment
/// "what lib-units sees of pricing"): the Units page asks, and the Client answers over the Price
/// Sources table it hosts beside it.
pub trait UnitsRouter: Notify {
    /// Builds `dialog`'s Presenter on the shared ports and hosts its View. Returns whether it
    /// opened: a Dialog on a row removed since it was asked for has no Presenter to build.
    fn open_dialog(&mut self, dialog: UnitsDialog) -> bool;
    /// `f` on a Unit whose source fetches: asks that source for the Unit's price now.
    fn fetch_unit(&mut self, unit: UnitId);
    /// The palette's `units fetch-all`: every fetching source's Units, one round per source.
    fn fetch_all(&mut self);
    /// `t` on a Unit off Manual entry: tests its link on its source, writing nothing.
    fn test_link(&mut self, unit: UnitId);
    /// `p` or Add price source… on a Unit whose link names a source this device lacks: the Add
    /// price source Dialog with that name filled in, the Unit fetched once it is saved.
    fn add_linked_source(&mut self, unit: UnitId);
    /// `o` or the pane's Open source on a Unit whose source this device has: that source, shown
    /// where the Client lists the Price Sources.
    fn open_source(&mut self, unit: UnitId);
}

/// Navigation out of the Price Sources table's Presenter, implemented by each Client: its Dialogs,
/// and its Toasts through [`Notify`].
pub trait PriceSourcesRouter: Notify {
    /// Builds `dialog`'s Presenter and hosts its View, as [`UnitsRouter::open_dialog`] does.
    fn open_dialog(&mut self, dialog: UnitsDialog) -> bool;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_unit_use_answers_itself_for_every_unit() {
        let uses = UnitUse {
            accounts: 2,
            ..UnitUse::default()
        };

        assert_eq!(uses.unit_usage(UnitId::SEED_BTC), uses);
        assert_eq!(uses.unit_usage(UnitId::new()), uses);
        assert!(!UnitUse::default().unit_usage(UnitId::SEED_AUD).is_used());
    }
}
