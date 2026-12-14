//! Which pages Settings has: their index order, their This device and This Ledger grouping, and
//! their name, description, scope note and persisted id. Lifted from the Desktop unchanged but for
//! what is the toolkit's or another View's: a page's icon stays in the bin (ADR-0037, 2026-10-30),
//! and so does which page shows a revealed record, since `Reveal` is the Desktop's.

use lib_viper::view::count;

use crate::msg;

/// Which of Settings' two groups a page sits in (ADR-0051, `GLOSSARY.md` **Preference**): what
/// belongs to this device and works with no Ledger open, or what is stored in the Open Ledger or
/// acts on its file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopeGroup {
    ThisDevice,
    ThisLedger,
}

impl ScopeGroup {
    /// The groups, in index order.
    pub const ALL: [ScopeGroup; 2] = [Self::ThisDevice, Self::ThisLedger];

    /// The group's heading.
    pub fn label(self) -> String {
        match self {
            Self::ThisDevice => msg::settings_group_this_device(),
            Self::ThisLedger => msg::settings_group_this_ledger(),
        }
    }

    /// The group's pages, in index order.
    pub fn pages(self) -> impl Iterator<Item = SettingsPage> {
        SettingsPage::ALL
            .into_iter()
            .filter(move |page| page.scope_group() == self)
    }

    /// The right-aligned line beside the heading on the index page: its page count and whether
    /// it syncs.
    pub fn scope_line(self) -> String {
        let pages = count(self.pages().count());
        match self {
            Self::ThisDevice => msg::settings_group_this_device_scope(pages),
            Self::ThisLedger => msg::settings_group_this_ledger_scope(pages),
        }
    }

    /// The line under the heading on the index page, saying where the group's settings live.
    pub fn description(self) -> String {
        match self {
            Self::ThisDevice => msg::settings_group_this_device_description(),
            Self::ThisLedger => msg::settings_group_this_ledger_description(),
        }
    }
}

/// What a page's scope note reads that Settings doesn't own: how many entries the log capture
/// keeps is `lib-tracing`'s, which this crate may not depend on, so the Client hands it in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScopeFacts {
    pub log_capacity: usize,
}

/// The pages of Settings, in the settings index's own row order. Settings is paged, not one
/// continuous scroll: each entry swaps the body to its own page. The index groups them by
/// [`ScopeGroup`], this device's first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SettingsPage {
    #[default]
    General,
    Display,
    Ledger,
    Units,
    Institutions,
    Accounts,
    Categories,
    Tags,
    Payees,
    Documents,
    Inventory,
    /// `lib-assistant`'s Assistant Permissions on the Open Ledger (#1831, ADR-0076).
    Permissions,
    SyncServer,
    Backups,
    Logs,
    About,
    /// `lib-assistant`'s page, which the Desktop hosts (#1755).
    AiAssistants,
    /// `lib-prices`' page, which the Desktop hosts (#1858): the device's Price Sources.
    PriceSources,
    /// Not built in either Client: listed by `:settings history` so the Command exists, and left
    /// out of [`Self::ALL`], the index and the picker until a page is built.
    History,
}

impl SettingsPage {
    /// Every page, in index order: the mockups' THIS DEVICE group (`General · Display · AI
    /// assistants · Price sources · Logs · About`), then THIS LEDGER (`Ledger · Units · Institutions · Accounts ·
    /// Categories · Tags · Payees · Documents · Inventory · Permissions · Sync server · Backup`). The mockups'
    /// History has no page yet.
    pub const ALL: [SettingsPage; 18] = [
        SettingsPage::General,
        SettingsPage::Display,
        SettingsPage::AiAssistants,
        SettingsPage::PriceSources,
        SettingsPage::Logs,
        SettingsPage::About,
        SettingsPage::Ledger,
        SettingsPage::Units,
        SettingsPage::Institutions,
        SettingsPage::Accounts,
        SettingsPage::Categories,
        SettingsPage::Tags,
        SettingsPage::Payees,
        SettingsPage::Documents,
        SettingsPage::Inventory,
        SettingsPage::Permissions,
        SettingsPage::SyncServer,
        SettingsPage::Backups,
    ];

    /// The group the page sits in on the index. It stays with the page's identity rather than on
    /// a page (#933, ADR-0037).
    pub fn scope_group(self) -> ScopeGroup {
        match self {
            Self::General
            | Self::Display
            | Self::Logs
            | Self::About
            | Self::AiAssistants
            | Self::PriceSources => ScopeGroup::ThisDevice,
            Self::Ledger
            | Self::Units
            | Self::Institutions
            | Self::Accounts
            | Self::Categories
            | Self::Tags
            | Self::Payees
            | Self::Documents
            | Self::Inventory
            | Self::Permissions
            | Self::SyncServer
            | Self::Backups
            | Self::History => ScopeGroup::ThisLedger,
        }
    }

    /// Whether the page is built on a Ledger, so it is shown muted and refused with none open, and
    /// the palette lists its Commands Unavailable.
    pub fn needs_ledger(self) -> bool {
        self.scope_group() == ScopeGroup::ThisLedger
    }

    /// The index-rail label / section heading text.
    pub fn label(self) -> String {
        match self {
            Self::General => msg::settings_section_general(),
            Self::Display => msg::settings_section_display(),
            Self::Ledger => msg::settings_section_ledger(),
            Self::Units => msg::settings_section_units(),
            Self::Institutions => msg::settings_section_institutions(),
            Self::Accounts => msg::settings_section_accounts(),
            Self::Categories => msg::settings_section_categories(),
            Self::Tags => msg::settings_section_tags(),
            Self::Payees => msg::settings_section_payees(),
            Self::Documents => msg::settings_section_documents(),
            Self::Inventory => msg::settings_section_inventory(),
            Self::Permissions => msg::settings_section_permissions(),
            Self::SyncServer => msg::settings_section_sync_server(),
            Self::Backups => msg::settings_section_backups(),
            Self::Logs => msg::settings_section_logs(),
            Self::About => msg::settings_section_about(),
            Self::AiAssistants => msg::settings_section_ai_assistants(),
            Self::PriceSources => msg::settings_section_price_sources(),
            Self::History => msg::settings_section_history(),
        }
    }

    /// The one-line description under the page's name on the Medium index page (DESKTOP-119).
    pub fn description(self) -> String {
        match self {
            Self::General => msg::settings_description_general(),
            Self::Display => msg::settings_description_display(),
            Self::Ledger => msg::settings_description_ledger(),
            Self::Units => msg::settings_description_units(),
            Self::Institutions => msg::settings_description_institutions(),
            Self::Accounts => msg::settings_description_accounts(),
            Self::Categories => msg::settings_description_categories(),
            Self::Tags => msg::settings_description_tags(),
            Self::Payees => msg::settings_description_payees(),
            Self::Documents => msg::settings_description_documents(),
            Self::Inventory => msg::settings_description_inventory(),
            Self::Permissions => msg::settings_description_permissions(),
            Self::SyncServer => msg::settings_description_sync_server(),
            Self::Backups => msg::settings_description_backups(),
            Self::Logs => msg::settings_description_logs(),
            Self::About => msg::settings_description_about(),
            Self::AiAssistants => msg::settings_description_ai_assistants(),
            Self::PriceSources => msg::settings_description_price_sources(),
            Self::History => msg::settings_description_history(),
        }
    }

    /// The section heading's right-aligned scope note: the Configuration-vs-Preferences
    /// distinction the README says the UI must make legible (#63, #101, ADR-0014).
    pub fn scope_note(self, facts: ScopeFacts) -> String {
        match self {
            Self::General | Self::Display | Self::AiAssistants | Self::PriceSources => {
                msg::settings_scope_this_device()
            }
            Self::Ledger | Self::History => msg::settings_scope_ledger(),
            Self::Units | Self::Institutions => msg::settings_scope_synced_change_sets(),
            Self::Accounts
            | Self::Categories
            | Self::Tags
            | Self::Payees
            | Self::Documents
            | Self::Inventory
            | Self::Permissions => msg::settings_scope_ledger_data(),
            Self::SyncServer => msg::settings_scope_sync_server(),
            Self::Backups => msg::settings_scope_backups(),
            Self::Logs => msg::settings_scope_logs(count(facts.log_capacity)),
            Self::About => msg::settings_scope_about(),
        }
    }

    /// This page's position among [`Self::ALL`]; a page not built is past the end.
    pub fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|page| *page == self)
            .unwrap_or(Self::ALL.len())
    }

    /// A stable id for persistence, never translated and never reused: a renamed label must not
    /// orphan a saved last-visited page.
    pub fn id(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::Display => "display",
            Self::Ledger => "ledger",
            Self::Units => "units",
            Self::Institutions => "institutions",
            Self::Accounts => "accounts",
            Self::Categories => "categories",
            Self::Tags => "tags",
            Self::Payees => "payees",
            Self::Documents => "documents",
            Self::Inventory => "inventory",
            Self::Permissions => "permissions",
            Self::SyncServer => "sync-server",
            Self::Backups => "backups",
            Self::Logs => "logs",
            Self::About => "about",
            Self::AiAssistants => "ai-assistants",
            Self::PriceSources => "price-sources",
            Self::History => "history",
        }
    }

    /// The page for a persisted id. An unknown id (a page since removed, a hand-edited file)
    /// falls back to the default page rather than failing the load.
    pub fn from_id(id: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|page| page.id() == id)
            .unwrap_or_default()
    }
}

/// Where Settings is, as one Back/Forward place: the index with its cursor on a page, or a page on
/// show (#1948). The frame owns it; the Shell's history holds snapshots of it (#1954). `Default` is the index on General, where Settings starts with no page saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingsPlace {
    /// The Settings index shows, its cursor on the page.
    Index(SettingsPage),
    /// The page shows.
    Page(SettingsPage),
}

impl SettingsPlace {
    /// The page the place is on: the one on show, or the index's cursor. Only it is saved between
    /// runs, since a start on Settings resumes a page.
    pub fn page(self) -> SettingsPage {
        match self {
            Self::Index(page) | Self::Page(page) => page,
        }
    }
}

impl Default for SettingsPlace {
    fn default() -> Self {
        Self::Index(SettingsPage::default())
    }
}

/// A page named on its own, by the palette's `:settings <page>`, is the page on show.
impl From<SettingsPage> for SettingsPlace {
    fn from(page: SettingsPage) -> Self {
        Self::Page(page)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_starts_on_the_index_at_general() {
        assert_eq!(
            SettingsPlace::default(),
            SettingsPlace::Index(SettingsPage::General)
        );
    }

    #[test]
    fn a_page_named_alone_is_the_page_on_show() {
        assert_eq!(
            SettingsPlace::from(SettingsPage::Tags),
            SettingsPlace::Page(SettingsPage::Tags)
        );
    }

    #[test]
    fn a_place_is_on_its_page_whether_shown_or_under_the_cursor() {
        assert_eq!(
            SettingsPlace::Index(SettingsPage::Units).page(),
            SettingsPage::Units
        );
        assert_eq!(
            SettingsPlace::Page(SettingsPage::Tags).page(),
            SettingsPage::Tags
        );
    }

    fn locale() {
        lib_locale::init_with_layers("en-US", &[msg::LAYER]);
    }

    #[test]
    fn index_round_trips_every_page() {
        for (index, page) in SettingsPage::ALL.into_iter().enumerate() {
            assert_eq!(page.index(), index, "{page:?} is listed more than once");
        }
    }

    #[test]
    fn every_page_id_round_trips_and_is_unique() {
        let ids: std::collections::HashSet<_> =
            SettingsPage::ALL.iter().map(|page| page.id()).collect();
        assert_eq!(ids.len(), SettingsPage::ALL.len());
        for page in SettingsPage::ALL {
            assert_eq!(SettingsPage::from_id(page.id()), page);
        }
    }

    #[test]
    fn the_page_not_built_has_an_id_but_no_place_in_the_index() {
        assert_eq!(SettingsPage::History.id(), "history");
        assert!(!SettingsPage::ALL.contains(&SettingsPage::History));
        assert_eq!(SettingsPage::from_id("history"), SettingsPage::General);
        assert!(SettingsPage::History.needs_ledger());
        assert!(!SettingsPage::AiAssistants.needs_ledger());
    }

    #[test]
    fn an_unknown_id_falls_back_to_general() {
        assert_eq!(SettingsPage::from_id("nope"), SettingsPage::General);
        assert_eq!(SettingsPage::default(), SettingsPage::General);
    }

    #[test]
    fn the_index_runs_in_the_handoffs_canonical_order() {
        let ids: Vec<_> = SettingsPage::ALL.iter().map(|page| page.id()).collect();
        assert_eq!(
            ids,
            [
                "general",
                "display",
                "ai-assistants",
                "price-sources",
                "logs",
                "about",
                "ledger",
                "units",
                "institutions",
                "accounts",
                "categories",
                "tags",
                "payees",
                "documents",
                "inventory",
                "permissions",
                "sync-server",
                "backups",
            ]
        );
    }

    #[test]
    fn this_device_holds_the_first_pages_and_this_ledger_the_rest() {
        let groups: Vec<_> = SettingsPage::ALL
            .iter()
            .map(|page| page.scope_group())
            .collect();
        let split = groups
            .iter()
            .position(|group| *group == ScopeGroup::ThisLedger)
            .expect("THIS LEDGER has pages");
        assert_eq!(split, 6);
        assert!(groups[..split].iter().all(|g| *g == ScopeGroup::ThisDevice));
        assert!(groups[split..].iter().all(|g| *g == ScopeGroup::ThisLedger));
        assert!(SettingsPage::ALL[split..].iter().all(|p| p.needs_ledger()));
        assert!(!SettingsPage::ALL[..split].iter().any(|p| p.needs_ledger()));
    }

    #[test]
    fn each_group_counts_its_own_pages_in_its_scope_line() {
        locale();
        assert_eq!(ScopeGroup::ThisDevice.scope_line(), "6 pages");
        assert_eq!(
            ScopeGroup::ThisLedger.scope_line(),
            "12 pages · synced with the Ledger"
        );
    }

    #[test]
    fn scope_notes_keep_the_configuration_and_preference_terms_and_pluralise() {
        locale();
        let facts = ScopeFacts { log_capacity: 500 };
        assert_eq!(SettingsPage::Display.scope_note(facts), "this device");
        assert_eq!(
            SettingsPage::Units.scope_note(facts),
            "synced · change sets"
        );
        assert_eq!(
            SettingsPage::SyncServer.scope_note(facts),
            "synced",
            "no interval until the Sync server has one"
        );
        assert_eq!(
            SettingsPage::Backups.scope_note(facts),
            "local files",
            "no size until Backups reads one"
        );
        assert_eq!(
            SettingsPage::Logs.scope_note(ScopeFacts { log_capacity: 1 }),
            "this device · diagnostic · last 1 entry"
        );
    }
}
