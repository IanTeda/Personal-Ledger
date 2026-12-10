//! The Settings pages: [`SettingsPages`], every page's Entity. Every page is a
//! [`ModulePage`](crate::shell::view::module_page::ModulePage) (#1100), and
//! [`SettingsPageHandle`], the one hosting trait `Root` reaches the active View through (#1101)
//! with the Settings body's own verbs on top (#1129), is its surface over the `Entity`, so
//! [`SettingsPages::get`] hands the Settings View the open page as one `dyn` handle and `get` is the
//! only match on the page. Each page is framed in the Window Size as it is built and as the Window
//! Size changes, and nothing else: the Window Size is the whole frame, and Display measures its own
//! Colour Theme grid as it paints (#1222).

use gpui::{App, AppContext as _, Context, Entity, Subscription};

use std::cell::RefCell;
use std::rc::Rc;

use lib_settings::{DevicePorts, DeviceSnapshot, LedgerCounts, LedgerSummaries};
use lib_viper::keymap::KeyBindingConfig;

use crate::{
    accounts::{AccountsPage, accounts_page},
    announcer::Announcer,
    assistant::{
        AssistantsPage, AssistantsSetup, PermissionsPage, assistants_page, permissions_page,
    },
    categories::{CategoriesPage, categories_page},
    dialog_keys::LiveDialogKeys,
    document_types::{DocumentTypesPage, document_types_page},
    institutions::{InstitutionsPage, institutions_page},
    inventory::{InventoryPage, inventory_page},
    payees::{PayeesPage, payees_page},
    price_sources::{
        CurrentPriceSourcesPage, PriceSourcesPage, PriceSourcesSetup, price_sources_page,
    },
    settings::{
        SettingsPage,
        about::{AboutPage, about_page},
        backups::{BackupsPage, backups_page},
        display::{DisplayPage, display_page},
        general::{GeneralPage, general_page},
        ledger::{LedgerPage, ledger_page},
        logs::{
            LogsPage,
            log::{CaptureLog, LogFeed},
            logs_page,
        },
        state::SettingsView,
        sync_server::{SyncServerPage, sync_server_page},
    },
    shell::view::{
        module_page::PageCue, page_handle::SettingsPageHandle, page_router::Built,
        window_size::WindowSize,
    },
    tags::{TagsPage, tags_page},
    units::{UnitsView, units_page},
};
use lib_accounts::presenter::AccountsPagePresenter;
use lib_categories::presenter::CategoriesPagePresenter;
use lib_documents::presenter::DocumentTypesPagePresenter;
use lib_institutions::presenter::InstitutionsPagePresenter;
use lib_inventory::presenter::InventoryPagePresenter;
use lib_payees::presenter::PayeesPagePresenter;
use lib_tags::presenter::TagsPagePresenter;
use lib_units::presenter::UnitsPagePresenter;

/// A click on a row of a Settings page, which hands the page keyboard focus. Every page with rows
/// emits it, and the Settings View, which owns the focus, follows it.
#[derive(Debug, Clone, Copy)]
pub struct PageRowClicked;

/// What `shell::router::build` hands the This Ledger pages: each domain page's Presenter, which
/// owns its keymap, beside its Setup ([`Built`]), and the Ledger page's reads.
pub struct SettingsSetup {
    pub units: Built<UnitsPagePresenter>,
    pub institutions: Built<InstitutionsPagePresenter>,
    pub payees: Built<PayeesPagePresenter>,
    pub document_types: Built<DocumentTypesPagePresenter>,
    pub accounts: Built<AccountsPagePresenter>,
    pub categories: Built<CategoriesPagePresenter>,
    pub tags: Built<TagsPagePresenter>,
    pub inventory: Built<InventoryPagePresenter>,
    pub permissions: Built<lib_assistant::presenter::PermissionsPagePresenter>,
    pub ledger: lib_settings::SettingsLedger,
}

/// The Entity of every Settings page. Settings builds them and `Root` reaches them only through
/// [`SettingsView::page`], for a module Router's entry point and the test snapshots. The This
/// device pages stand with no Ledger open; the This Ledger pages are built on one, so they are
/// `None` until a Ledger opens (#977).
pub struct SettingsPages {
    pub general: Entity<GeneralPage>,
    pub display: Entity<DisplayPage>,
    pub tracing: Entity<LogsPage>,
    /// What the capture feed signals the Logs page through.
    pub log_feed: Entity<LogFeed>,
    pub about: Entity<AboutPage>,
    pub ai_assistants: Entity<AssistantsPage>,
    /// Settings › Price Sources, the device's: it stands with no Ledger open (#1858).
    pub price_sources: Entity<PriceSourcesPage>,
    /// Where the Units page's hand-offs find `price_sources`, set each time it is built (#1878).
    pub current_price_sources: CurrentPriceSourcesPage,
    /// The Dialog keys the This device pages' Dialogs read as they open, which a rebind replaces.
    pub dialog_keys: LiveDialogKeys,
    /// The This Ledger pages, `None` with no Ledger open.
    pub ledger: Option<LedgerPages>,
}

/// The This Ledger pages, built on the Open Ledger.
pub struct LedgerPages {
    pub ledger: Entity<LedgerPage>,
    pub units: Entity<UnitsView>,
    pub institutions: Entity<InstitutionsPage>,
    pub accounts: Entity<AccountsPage>,
    pub categories: Entity<CategoriesPage>,
    pub tags: Entity<TagsPage>,
    pub payees: Entity<PayeesPage>,
    pub documents: Entity<DocumentTypesPage>,
    pub inventory: Entity<InventoryPage>,
    pub permissions: Entity<PermissionsPage>,
    pub sync_server: Entity<SyncServerPage>,
    pub backups: Entity<BackupsPage>,
    /// The Open Ledger's counts, which the X-Large index pane quotes for a This Ledger page.
    pub summaries: CachedCounts,
    /// Drops the cached counts as a write lands, so the pane recounts once rather than every draw.
    _ledger_changed: Subscription,
}

/// The Open Ledger's [`LedgerCounts`], counted once and kept until a write lands: counting clones
/// every store and groups the Tags for likely duplicates, too much for every repaint of the X-Large
/// index pane. It lives in [`LedgerPages`], so opening or closing a Ledger starts it afresh.
pub struct CachedCounts {
    source: Rc<dyn LedgerSummaries>,
    counts: RefCell<Option<LedgerCounts>>,
}

impl CachedCounts {
    fn new(source: Rc<dyn LedgerSummaries>) -> Self {
        Self {
            source,
            counts: RefCell::new(None),
        }
    }

    /// Forgets the counts, so the next read recounts.
    pub(super) fn invalidate(&self) {
        self.counts.replace(None);
    }
}

impl LedgerSummaries for CachedCounts {
    fn counts(&self) -> LedgerCounts {
        self.counts
            .borrow_mut()
            .get_or_insert_with(|| self.source.counts())
            .clone()
    }

    /// Not cached: four row counts cost less than keeping them in step with every write.
    fn figures(&self) -> lib_settings::LedgerFigures {
        self.source.figures()
    }
}

impl LedgerPages {
    /// The This Ledger pages, the Ledger and info pages' keys built from `config`.
    pub fn new(
        announcer: &Entity<Announcer>,
        config: &KeyBindingConfig,
        setup: SettingsSetup,
        cx: &mut Context<'_, SettingsView>,
    ) -> Self {
        let SettingsSetup {
            units,
            institutions,
            payees,
            document_types,
            accounts,
            categories,
            tags,
            inventory,
            permissions,
            ledger,
        } = setup;
        let summaries = CachedCounts::new(ledger.summaries.clone());
        // Every domain's write can change a count, so any announcement drops them.
        let _ledger_changed = cx.subscribe(announcer, |view: &mut SettingsView, _, _, cx| {
            view.ledger_changed(cx);
        });
        Self {
            summaries,
            _ledger_changed,
            ledger: cx.new(|cx| ledger_page(ledger, config, announcer, cx)),
            units: units_page(units.0, units.1, announcer.clone(), cx),
            institutions: institutions_page(institutions.0, institutions.1, announcer.clone(), cx),
            accounts: accounts_page(accounts.0, accounts.1, announcer.clone(), cx),
            categories: categories_page(categories.0, categories.1, announcer.clone(), cx),
            tags: tags_page(tags.0, tags.1, announcer.clone(), cx),
            payees: payees_page(payees.0, payees.1, announcer.clone(), cx),
            documents: document_types_page(
                document_types.0,
                document_types.1,
                announcer.clone(),
                cx,
            ),
            inventory: inventory_page(inventory.0, inventory.1, announcer.clone(), cx),
            permissions: permissions_page(permissions, announcer, cx),
            sync_server: cx.new(|cx| sync_server_page(config, announcer, cx)),
            backups: cx.new(|cx| backups_page(config, announcer, cx)),
        }
    }
}

impl SettingsPages {
    /// The This device pages, with no Ledger open, General and Display writing to `device` and
    /// showing `snapshot`, what it read as the window opened, Logs reading local time through
    /// `clock`, their keys built from `config`, each framed in `window_size`.
    pub fn new(
        device: DevicePorts,
        snapshot: &DeviceSnapshot,
        config: &KeyBindingConfig,
        clock: lib_core::Clock,
        window_size: WindowSize,
        cx: &mut Context<'_, SettingsView>,
    ) -> Self {
        let log_feed = cx.new(|_| LogFeed);
        let dialog_keys = LiveDialogKeys::new(lib_viper::dialog::DialogKeys::of(
            &lib_shell::dialog_keymap(config),
        ));
        let ai_assistants = ai_assistants_page(&clock, config, dialog_keys.clone(), cx);
        // No Price Sources until the composition root hands over the device's (`host_price_sources`).
        let price_sources = price_sources_page_over(
            lib_prices::fake::no_sources(),
            None,
            &clock,
            config,
            dialog_keys.clone(),
            cx,
        );
        let pages = Self {
            general: cx.new(|cx| general_page(device.clone(), snapshot.clone(), config, cx)),
            display: cx.new(|cx| display_page(device, snapshot.clone(), config, cx)),
            // A private, empty capture until `set_log_capture` hands over the real one.
            tracing: cx.new(|cx| {
                logs_page(
                    Rc::new(CaptureLog::new(lib_tracing::LogBuffer::new(
                        lib_tracing::LOG_CAPACITY,
                    ))),
                    lib_settings::LogsLevel::default(),
                    clock,
                    config,
                    log_feed.clone(),
                    cx,
                )
            }),
            log_feed,
            about: cx.new(|cx| about_page(env!("CARGO_PKG_VERSION"), config, cx)),
            ai_assistants,
            current_price_sources: {
                let current = CurrentPriceSourcesPage::default();
                current.set(&price_sources);
                current
            },
            price_sources,
            dialog_keys,
            ledger: None,
        };
        pages.frame(window_size, cx);
        pages
    }

    /// Adds the This Ledger pages built on an Open Ledger, in place of any built before, each
    /// framed in `window_size`, so a palette Command reaching one before its first draw sees it.
    pub fn open_ledger(&mut self, pages: LedgerPages, window_size: WindowSize, cx: &mut App) {
        self.ledger = Some(pages);
        self.frame(window_size, cx);
    }

    /// Tells every page built the Window Size it is drawn at.
    pub fn frame(&self, window_size: WindowSize, cx: &mut App) {
        for page in self.all() {
            page.cue(PageCue::Framed(window_size), cx);
        }
    }

    /// The page's handle, `None` for a This Ledger page with no Ledger open and for a page not built. The one match on the
    /// page: a new page fails to compile here.
    pub fn get(&self, page: SettingsPage) -> Option<&dyn SettingsPageHandle> {
        let ledger = self.ledger.as_ref();
        match page {
            SettingsPage::General => Some(&self.general),
            SettingsPage::Display => Some(&self.display),
            SettingsPage::Logs => Some(&self.tracing),
            SettingsPage::About => Some(&self.about),
            SettingsPage::AiAssistants => Some(&self.ai_assistants),
            SettingsPage::PriceSources => Some(&self.price_sources),
            SettingsPage::Ledger => ledger.map(|pages| &pages.ledger as &dyn SettingsPageHandle),
            SettingsPage::Units => ledger.map(|pages| &pages.units as &dyn SettingsPageHandle),
            SettingsPage::Institutions => {
                ledger.map(|pages| &pages.institutions as &dyn SettingsPageHandle)
            }
            SettingsPage::Accounts => {
                ledger.map(|pages| &pages.accounts as &dyn SettingsPageHandle)
            }
            SettingsPage::Categories => {
                ledger.map(|pages| &pages.categories as &dyn SettingsPageHandle)
            }
            SettingsPage::Tags => ledger.map(|pages| &pages.tags as &dyn SettingsPageHandle),
            SettingsPage::Payees => ledger.map(|pages| &pages.payees as &dyn SettingsPageHandle),
            SettingsPage::Documents => {
                ledger.map(|pages| &pages.documents as &dyn SettingsPageHandle)
            }
            SettingsPage::Inventory => {
                ledger.map(|pages| &pages.inventory as &dyn SettingsPageHandle)
            }
            SettingsPage::Permissions => {
                ledger.map(|pages| &pages.permissions as &dyn SettingsPageHandle)
            }
            SettingsPage::SyncServer => {
                ledger.map(|pages| &pages.sync_server as &dyn SettingsPageHandle)
            }
            SettingsPage::Backups => ledger.map(|pages| &pages.backups as &dyn SettingsPageHandle),
            // Not built in either Client.
            SettingsPage::History => None,
        }
    }

    /// The pages a composite page hosts inside it, each its own `ModulePage`: the Units page's
    /// table (#1869). Empty for every other page, and for a page not built.
    pub fn hosted(&self, page: SettingsPage, cx: &App) -> Vec<gpui::AnyView> {
        match (page, self.ledger.as_ref()) {
            (SettingsPage::Units, Some(pages)) => {
                let view = pages.units.read(cx);
                vec![view.units().clone().into()]
            }
            _ => Vec::new(),
        }
    }

    /// Every page built, with which page it is, in index order.
    pub fn each(&self) -> impl Iterator<Item = (SettingsPage, &dyn SettingsPageHandle)> {
        SettingsPage::ALL
            .into_iter()
            .filter_map(|page| self.get(page).map(|handle| (page, handle)))
    }

    /// Every page built, in index order.
    pub fn all(&self) -> impl Iterator<Item = &dyn SettingsPageHandle> {
        self.each().map(|(_, handle)| handle)
    }
}

/// Settings › Price Sources over the device's `sources`, a Dialog's Test running through `tests`
/// (`None` with no price feed), its keys from `config`, and no Ledger open yet.
pub(super) fn price_sources_page_over(
    sources: lib_prices::SharedPriceSources,
    tests: Option<lib_prices::SharedFetching>,
    clock: &lib_core::Clock,
    config: &KeyBindingConfig,
    dialog_keys: LiveDialogKeys,
    cx: &mut Context<'_, SettingsView>,
) -> Entity<PriceSourcesPage> {
    let presenter = lib_prices::presenter::PriceSourcesPagePresenter::new(
        sources.clone(),
        tests.clone(),
        clock.clone(),
        config,
    );
    price_sources_page(
        presenter,
        PriceSourcesSetup {
            sources,
            tests,
            clock: clock.clone(),
            dialog_keys,
        },
        cx,
    )
}

/// Settings › AI assistants over the hosting the composition root installed, its keys from
/// `config`, dating an Assistant's Added from `clock`. It reads the configuration files'
/// Assistants and starts nothing: the Shell brings the server up once it is built.
fn ai_assistants_page(
    clock: &lib_core::Clock,
    config: &KeyBindingConfig,
    dialog_keys: LiveDialogKeys,
    cx: &mut Context<'_, SettingsView>,
) -> Entity<AssistantsPage> {
    let hosting = crate::assistant::hosting(cx);
    let ports = hosting.ports(
        Rc::new(crate::assistant::DesktopClipboard(cx.to_async())),
        clock.clone(),
    );
    let presenter = lib_assistant::presenter::AssistantsPagePresenter::new(
        ports.clone(),
        hosting.enabled(),
        lib_assistant::presenter::LedgerState::Closed,
        config,
    );
    assistants_page(presenter, AssistantsSetup { ports, dialog_keys }, cx)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    /// Counts how often it is asked, so the cache's recounts show.
    #[derive(Default)]
    struct Counting {
        asked: Cell<usize>,
    }

    impl LedgerSummaries for Counting {
        fn counts(&self) -> LedgerCounts {
            self.asked.set(self.asked.get() + 1);
            LedgerCounts {
                tags: self.asked.get(),
                ..LedgerCounts::default()
            }
        }
    }

    #[test]
    fn the_counts_are_counted_once_until_a_write_drops_them() {
        let source = Rc::new(Counting::default());
        let cached = CachedCounts::new(source.clone());

        assert_eq!(cached.counts().tags, 1);
        assert_eq!(cached.counts().tags, 1, "a repaint reads the cache");
        assert_eq!(source.asked.get(), 1);

        cached.invalidate();
        assert_eq!(cached.counts().tags, 2, "the next read recounts");
        assert_eq!(source.asked.get(), 2);
    }
}
