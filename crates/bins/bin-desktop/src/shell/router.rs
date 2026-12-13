//! The Shell's root Router: [`Root`], the desktop window's root render tree
//! (`docs/ux/desktop-mockups/README.md`'s "Component tree"), and [`build`], which both the app and
//! the UI tests build it through. `Root` replaced the feasibility cycle's `TabBar`-driven screen
//! cycling as the real navigation entry point (ADR-0016).
//!
//! Assembles the static Shell from `docs/ux/desktop-mockups/01-shell/README.md`'s "1a"
//! spec (issue #148) and drives it with real keyboard interaction: `Tab`/`Shift-Tab`
//! focus-zone cycling and `j`/`k`/`Down`/`Up`/`gg`/`G`/`Ctrl-d`/`Ctrl-u`/`Enter` movement,
//! scoped strictly to whichever zone (`NavState::focus`) currently has it (issue #149); the
//! `g`-prefix jump chords (`g d`, `g t`, ...) and the `Normal`/`Insert`/`Command`/`Search`
//! mode transitions (issue #150); the command palette (issue #151); the collapsed rail, its
//! `b`-key/click toggle, and its hover tooltip (issue #152). `?`'s help overlay (issue #169, a
//! Dialog in `InputMode::Dialog`). One hosting trait (ADR-0016's #1079 update): `Root` reaches the
//! active View as a `dyn PageHandle` from `view::active::page`'s one match on the `ActiveView`, and
//! `render_view` in `router/render.rs` draws the Views with no handle (a placeholder, no Ledger
//! open).
//!
//! The file holds the `Root` struct, [`build`], construction, persisted setters, the accessor
//! surface, `impl Focusable`, per-domain wiring and the unit tests. Each cross-cutting concern
//! lives in a bare-named child file (`caret_blink`, `commands`, `dialogs`, `explorer`, `focus`,
//! `key_dispatch`, `log_feed`, `rail`, `render`, `root_router`, `status`, `toasts`) under `router/`
//! that is an `impl Root` block, not the real module of the same name; a `_ui` suffix
//! (`transactions_ui`) marks per-domain wiring. `open_ledger` is the exception: it holds
//! [`OpenLedger`], everything built on a Ledger, which `Root` keeps as an `Option` (#975). With no
//! Ledger open `Root` holds none, draws the Dashboard's no Ledger open content and Settings' This
//! device pages, and refuses every input that needs a Ledger on the status line (#977).
//!
//! `Root` holds exactly one `gpui::FocusHandle` for the whole window rather than one per
//! zone: the three `FocusZone`s are our own conceptual navigation state
//! (`NavState::focus`), not `gpui`'s native focus system, which we only need once, to receive
//! keystrokes at all.

mod assistant_uses;
mod assistant_writes;
mod caret_blink;
mod commands;
mod date_clock;
mod device_price_tests;
mod dialogs;
mod explorer;
mod focus;
mod history;
mod key_dispatch;
mod log_feed;
mod open_ledger;
mod palette;
mod price_responses;
mod rail;
mod render;
mod root_router;
mod snapshots;
mod status;
mod toasts;
mod transactions_ui;
mod view_events;
mod write_failures;

use crate::navigation::command;
use crate::navigation::nav::NounLabel;
/// The History row the pointer is over, which the UI tests read back through `Root::undo_hover`.
#[doc(hidden)]
pub use crate::shell::view::topbar::HistoryPick;
pub use date_clock::DATE_POLL;
pub use key_dispatch::PENDING_G_TIMEOUT;
use lib_core::configuration::KeyBindingConfig;
pub use log_feed::LOG_COALESCE;
pub use open_ledger::{LedgerFile, OpenLedger};
pub use price_responses::{PRICE_CHECK, PRICE_RESPONSE_POLL};
#[doc(hidden)]
pub use snapshots::{
    BillRowSnapshot, BillsSnapshot, BudgetRowSnapshot, BudgetsSnapshot, ChipSnapshot,
    DashboardBillSnapshot, DisplayDatesSnapshot, DocumentsSnapshot, HelpGroup, ImportRowSnapshot,
    ImportSnapshot, PageKeysSnapshot, PageSnapshot, PaletteDrawnSnapshot, PaletteSnapshot,
    SettingsAccountsSnapshot, SettingsAssistantsSnapshot, SettingsBackupsSnapshot,
    SettingsCategoriesSnapshot, SettingsDisplaySnapshot, SettingsDocumentTypesSnapshot,
    SettingsGeneralSnapshot, SettingsInstitutionsSnapshot, SettingsInventorySnapshot,
    SettingsLedgerSnapshot, SettingsLogsSnapshot, SettingsPayeesSnapshot,
    SettingsPermissionsSnapshot, SettingsPriceSourcesPageSnapshot, SettingsSnapshot,
    SettingsTagsSnapshot, SettingsUnitsSnapshot, StatusSnapshot, ToastSnapshot, ToastsSnapshot,
    TransactionsSnapshot, UnitPricesSnapshot,
};
pub use write_failures::WRITE_FAILURE_POLL;

use std::time::Duration;

use crate::persistence::PersistedState;

/// The Shell's Presenter over the Desktop's Settings pages, its History reversing the Desktop's
/// recorded changes.
type ShellPresenter = lib_shell::ShellPresenter<
    SettingsPage,
    lib_shell::ClientCommand<SettingsPage>,
    crate::reversal::Reversal,
>;

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, ScrollHandle, Subscription, Task,
};

use lib_documents::presenter::DocumentsPageEvent;
use lib_ledger_creation::presenter::SharedLedgerCreation;
use lib_shell::{LedgerFolders, NavInput, ToastInput};

use crate::shell::view::page_handle::PageHandle;
use crate::view::active;
use crate::{
    documents::{DocumentsMode, LibraryScope, LibrarySort},
    navigation::active_view::ActiveView,
    navigation::nav::{NavState, Noun, RailMode},
    settings::{SettingsPage, router::PageChanged, state::SettingsView},
    shell::state::ShellState,
    shell::view::window_size::WindowSize,
};
use lib_settings::{DevicePorts, DisplayOutput};
#[cfg(test)]
use lib_viper::keymap::PageBinding;
use std::rc::Rc;

/// The collapsed rail's own hover-reveal delay (`docs/ux/desktop-mockups/01-shell/README.md`'s
/// "1c" tooltip spec) -- deliberately the same 500ms `gpui`'s own built-in `.tooltip()` uses,
/// even though this tooltip is hand-rolled (row-anchored, not cursor-anchored -- see
/// `shell::view::rail::primary::collapsed_tooltip`'s doc) rather than that builtin.
const TOOLTIP_REVEAL_DELAY: Duration = Duration::from_millis(500);

/// Keybinding overrides from config that `Root` needs at construction.
pub struct ShellBindings {
    /// The whole `[keybindings]` section, which the Shell's global and Dialog keymaps and every
    /// VIPER module's keymap read their overrides from.
    pub keybindings: KeyBindingConfig,
}

/// The live log capture the Logs page shows, and the configured `log` level it opens on.
pub struct ShellLogs {
    pub buffer: lib_tracing::LogBuffer,
    pub configured_level: Option<lib_tracing::Levels>,
}

/// Builds `Root` from persisted state the way the app does, so tests construct it identically.
/// `clock` is a parameter so tests can pin, and move, the date the seeded sample data and scopes hang
/// off. `ledger` is the Ledger file start-up opened (the app's SQLite adapters or a test's
/// in-memory ports), which the Shell opens as its Open Ledger through [`OpenLedger::build`]; `None`
/// starts with no Ledger open. `start_view` is where it lands (ADR-0053,
/// [`crate::start_view::landing`]): `last` reads the noun the state file remembers, and a noun that
/// needs a Ledger lands on the Dashboard with none open. `device` is the configuration file
/// start-up read (ADR-0053), which Settings › General and Display read once and write to, and whose
/// Data folder `:open` and `:new` start in. `creation` and `folders` are the no-Ledger adapters the
/// composition root built: the Create ledger Dialog writes through the one, the file explorer reads
/// the disk through the other. `state_file` is where the state file lives (the app's is
/// [`crate::persistence::state_file_path`], a test's in a tempdir), `None` for nowhere to save: the
/// Shell writes the last Ledger into it as a Ledger opens or closes, and the quit save the rest.
#[expect(
    clippy::too_many_arguments,
    reason = "each is a separate thing start-up read; bundling them would only rename the list"
)]
pub fn build(
    persisted: PersistedState,
    state_file: Option<std::path::PathBuf>,
    start_view: &lib_core::StartView,
    device: Rc<crate::ConfiguredDevice>,
    bindings: ShellBindings,
    logs: ShellLogs,
    ledger: Option<LedgerFile>,
    clock: lib_core::Clock,
    creation: SharedLedgerCreation,
    folders: Rc<dyn LedgerFolders>,
    focus_handle: FocusHandle,
    cx: &mut Context<'_, Root>,
) -> Root {
    crate::input::install(cx.weak_entity(), cx);
    let today = clock.today();
    let noun = crate::start_view::landing(start_view, persisted.noun, ledger.is_some());
    let nav = NavState::starting_at(noun);
    let settings_page = persisted
        .settings_page
        .as_deref()
        .map(SettingsPage::from_id)
        .unwrap_or_default();

    let configuration = device.journal();
    let mut shell = Root::with_clock(
        nav,
        focus_handle,
        clock,
        device.ports(),
        device.price_sources(),
        &bindings.keybindings,
        creation,
        folders,
        cx,
    );
    shell.configuration = configuration;
    shell.state_file = state_file;
    // What the state file already holds, so remembering the same file again writes nothing.
    shell.last_ledger = lib_core::LastLedger::at_start(persisted.last_ledger.clone());
    if let Some(ledger) = ledger {
        shell.open_ledger(ledger, cx);
    }
    // The file start-up opened; a file that failed to open opened nothing, so the one remembered
    // before stays, and is tried again at the next start.
    let opened = shell.ledger_path().map(std::path::Path::to_path_buf);
    shell.with_router(WindowSize::Large, cx, |_, router| match opened {
        Some(path) => router.ledger_opened(&path),
        None => router.show_last_ledger(),
    });
    shell.state.start_sidebar_minimised = shell.display_output(cx).start_sidebar_minimised;
    shell.restore_settings_page(settings_page, cx);
    shell.set_explorer_filters(persisted.explorer_filters);
    // A Financial Year scope is checked against the Open Ledger's start month, else the Locale's,
    // which a Ledger created later starts with; the page checks it again on the Ledger it opens.
    let fy_start = shell.open.as_ref().map_or_else(
        || lib_locale::locale().financial_year_start(),
        |open| open.ports.document_reads().document_financial_year_start(),
    );
    shell.set_documents_state(
        DocumentsMode::from_id(persisted.documents_mode.as_deref()),
        LibraryScope::from_id(
            persisted.documents_scope.as_deref().unwrap_or("all"),
            &crate::documents::types::default_types(),
            today,
            fy_start,
        ),
        LibrarySort::from_id(persisted.documents_sort.as_deref()),
        cx,
    );
    // Switched on, the Assistants' server comes up as the Client starts, a failure raising an Error
    // Toast (ADR-0068).
    shell
        .settings
        .update(cx, |view, cx| view.bring_up_assistants(cx));
    shell.remembered = persisted;
    shell.drain_notices(cx);
    shell.start_toast_clock(cx);
    shell.start_date_clock(cx);
    shell.start_assistant_uses(cx);
    shell.start_assistant_writes(cx);
    shell.start_caret_blink(cx);
    shell.set_log_capture(
        logs.buffer,
        crate::settings::logs::log::opening_level(logs.configured_level),
        cx,
    );
    shell
}

/// Owns the shell's render tree, and the Shell's Presenter with where the person is.
pub struct Root {
    focus_handle: FocusHandle,
    /// The View area's sideways scroll, for a View wider than the space the Shell leaves it
    /// (ADR-0042). The Shell itself never scrolls sideways.
    view_x_scroll_handle: ScrollHandle,
    /// The timer of a pressed prefix (`g`) -- `Some` while the Shell's Presenter waits for the
    /// key that finishes the sequence (`g g`, or `g` and a jump key). Dropped by the next keypress
    /// regardless of outcome, which cancels it, or run out once [`PENDING_G_TIMEOUT`] passes,
    /// which sends the Presenter `PrefixExpired`. The executor's clock, not the wall clock, so a
    /// loaded test run can't lapse a `g` between two simulated keys.
    prefix_timer: Option<Task<()>>,
    /// The Create ledger Dialog's creation port and the file explorer's folder reads, handed in by
    /// the composition root: the one place that names their adapters.
    creation: SharedLedgerCreation,
    folders: Rc<dyn LedgerFolders>,
    /// The Shell's own state (the palette's scroll, the Dialog and the rail tooltip), see [`ShellState`] and
    /// ADR-0032. The status message and Toasts are the Presenter's.
    state: ShellState,
    /// Debug builds only: the Kind `F9` raises next, so each can be eyeballed.
    #[cfg(debug_assertions)]
    debug_toast_kind: usize,
    /// The `[keybindings]` in effect, which a Ledger opened at run time builds its keymaps from.
    keybindings: KeyBindingConfig,
    /// The device's Price Sources and their API keys, in `personal-ledger.conf`: held here, not
    /// on the Open Ledger, so they outlive it (#1855).
    price_sources: lib_prices::SharedPriceSources,
    /// The device's Price Source tests, which every Test on Settings › Price Sources runs
    /// through, `None` with no price feed (#1858).
    device_tests: Option<device_price_tests::DeviceTests>,
    /// The configuration file Settings writes, which a THIS DEVICE page names on the status line.
    configuration_file: Option<std::path::PathBuf>,
    /// Everything built on the Ledger file, `None` with no Ledger open: the one source of truth
    /// for whether one is (#975).
    open: Option<OpenLedger>,
    /// The Configuration changes the running input made, shared with the device Settings writes
    /// through, which `send` closes into the input's History entry with the Open Ledger's (#1277).
    /// An empty journal of its own when built on another device, as a test's.
    configuration: crate::reversal::ConfigJournal,
    /// The Ledger file the state file remembers for On start: the Open Ledger's, else the one
    /// remembered at start (kept when it failed to open), `None` after `:close`. Written into
    /// the state file each time it changes, so a crash still reopens it (#1928).
    last_ledger: lib_core::LastLedger,
    /// Where the state file lives, `None` for nowhere to save.
    state_file: Option<std::path::PathBuf>,
    /// The state file as start-up read it: the noun, Settings page and Documents state the quit
    /// save keeps where the Shell has nothing of its own to say (no Documents page with no Ledger
    /// open, say). Its `last_ledger` is only start-up's; [`Self::last_ledger`] is the live one.
    remembered: PersistedState,
    /// The Documents mode, Library scope and sort the state file remembers, or the last Ledger
    /// closed left: put on each Ledger's Documents page as it opens, so one opened while the app
    /// runs gets them back too.
    documents_state: Option<(DocumentsMode, LibraryScope, LibrarySort)>,
    /// The Settings View, which stands with no Ledger open for its This device pages; the Open
    /// Ledger gives it its This Ledger pages (#977).
    settings: Entity<SettingsView>,
    /// Keeps the Settings View's events reaching `Root` and its changes repainting it.
    _settings_subscriptions: Vec<Subscription>,
    /// The Shell as a `lib-shell` module: the status line, the Toasts, where the person is (the
    /// noun, focus and mode), the global keymap, and the Clock (the local date, or a test's pinned
    /// day; every View is built with it), whose month turn it notices.
    presenter: ShellPresenter,
}

impl Root {
    /// Builds the Shell on `clock`, which dates the seeded sample data from the day it reads now, so
    /// tests pin it rather than live at the mercy of the wall clock. Builds no Ledger: that is
    /// [`Self::open_ledger`]'s. Settings comes up with its This device pages on `device`, and the
    /// Toasts, the file explorer's start and the configuration file the status line names follow
    /// what it reads. The global keys, the palette's and Settings' are built from `keybindings`,
    /// which a Ledger opened later builds its Views on. The Display output reaches the Views as a
    /// Ledger opens.
    #[expect(
        clippy::too_many_arguments,
        reason = "each is a separate thing the Shell is built on; bundling them would only rename the list"
    )]
    pub fn with_clock(
        nav: NavState,
        focus_handle: FocusHandle,
        clock: lib_core::Clock,
        device: DevicePorts,
        price_sources: lib_prices::SharedPriceSources,
        keybindings: &KeyBindingConfig,
        creation: SharedLedgerCreation,
        folders: Rc<dyn LedgerFolders>,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let snapshot = device.snapshot();
        // Before Settings, whose Price Sources page runs every Test through them.
        let device_tests = Self::device_tests(price_sources.clone(), &clock, cx);
        let tests = device_tests
            .as_ref()
            .map(device_price_tests::DeviceTests::fetching);
        let settings = cx.new(|cx| {
            SettingsView::new(
                device,
                &snapshot,
                keybindings,
                clock.clone(),
                crate::price_sources::DevicePriceSources {
                    sources: price_sources.clone(),
                    tests,
                },
                cx,
            )
        });
        let mut _settings_subscriptions = settings.subscribe(&Self::page_signals(cx), cx);
        // The frame's Router says which page the person moved to, for Back and Forward.
        _settings_subscriptions.push(cx.subscribe(&settings, |shell, _, PageChanged(page), cx| {
            shell.navigate(NavInput::SettingsPage(*page));
            cx.notify();
        }));
        let mut root = Self {
            focus_handle,
            view_x_scroll_handle: ScrollHandle::new(),
            prefix_timer: None,
            state: ShellState {
                explorer_scroll: ScrollHandle::new(),
                explorer_folder: None,
                collapsed_rail_tooltip: None,
                hover_generation: 0,
                start_sidebar_minimised: false,
                hosted: None,
                undo_menu_open: false,
                undo_hover: None,
            },
            #[cfg(debug_assertions)]
            debug_toast_kind: 0,
            keybindings: keybindings.clone(),
            price_sources,
            device_tests,
            creation,
            folders,
            configuration_file: snapshot.file.clone(),
            last_ledger: lib_core::LastLedger::default(),
            state_file: None,
            remembered: PersistedState::default(),
            documents_state: None,
            open: None,
            configuration: crate::reversal::ConfigJournal::default(),
            settings,
            _settings_subscriptions,
            presenter: {
                let mut presenter = ShellPresenter::new(clock, nav, command::availability());
                presenter.set_keymap(keybindings);
                presenter.set_palette_capacity(crate::shell::view::palette::VISIBLE_ROWS);
                presenter.set_noun_label(NounLabel::label);
                presenter.set_explorer_start(
                    snapshot.data_folder().map(std::path::Path::to_path_buf),
                    dirs::home_dir(),
                );
                presenter
            },
        };
        root.push_toasts_on(snapshot.toasts_on());
        root.refresh_palette_entries();
        root
    }

    /// Opens `ledger` as the Open Ledger, building everything on it under the `[keybindings]` in
    /// effect, in place of any Ledger open before, which is dropped once the new one is built.
    /// Start-up calls it on the file it opened; `:open` on the file picked, once it opened.
    /// The root Router does it inside the input of `:open` or `:new`; a Toast this raises (a
    /// replaced Ledger's lost write) shows at once.
    pub fn open_ledger(&mut self, ledger: LedgerFile, cx: &mut Context<'_, Self>) {
        self.with_router(WindowSize::Large, cx, |_, router| {
            router.install_ledger(ledger);
        });
        self.refresh_rail_counts(true, cx);
        self.drain_notices(cx);
    }

    /// Reads the rail's badge counts into the Shell's Presenter from the Open Ledger's stores, or
    /// drops them with none open. `send` calls it once each input is committed, and the Ledger
    /// opening and closing do, `changed` because the Ledger itself is new or gone. The counts are
    /// read again only when the Ledger announced a change since the last read (or the day moved),
    /// so a cursor move costs no read.
    pub(crate) fn refresh_rail_counts(&mut self, changed: bool, cx: &mut App) {
        let announced = self.open.as_ref().is_some_and(|open| {
            let announcements = open.announcer.read(cx).announcements();
            open.rail_counted_at.replace(announcements) != announcements
        });
        let reads = self.open.as_ref().map(|open| open.ports.shell_rail());
        self.presenter
            .refresh_rail_counts(reads.as_deref(), changed || announced);
    }

    /// Whether a Ledger is open: whether `Root` holds an Open Ledger.
    pub fn ledger_open(&self) -> bool {
        self.open.is_some()
    }

    /// The Open Ledger's file, which the status line shows and the state file remembers at quit;
    /// `None` with no Ledger open, or on a test's in-memory stores.
    pub fn ledger_path(&self) -> Option<&std::path::Path> {
        self.open.as_ref()?.path()
    }

    /// The Ledger file the state file remembers for On start: the Open Ledger's, else the one
    /// remembered at start, `None` after `:close`.
    pub fn last_ledger(&self) -> Option<&std::path::Path> {
        self.last_ledger.path()
    }

    /// Where the state file lives, `None` for nowhere to save.
    pub fn state_file(&self) -> Option<&std::path::Path> {
        self.state_file.as_deref()
    }

    /// The state the quit save writes, the window at `window`: where the person is, and what the
    /// state file held at start where the Shell has nothing of its own (with no Ledger open there
    /// is no Documents page, so the Documents state stays, and so does the noun unless Settings is
    /// showing, `start_view::noun_at_quit`, for Start view's `last`).
    pub fn persisted_at_quit(
        &self,
        window: crate::persistence::WindowGeometry,
        cx: &App,
    ) -> PersistedState {
        let remembered = &self.remembered;
        let (noun, documents_mode, documents_scope, documents_sort) =
            match self.documents_persisted(cx) {
                Some((mode, scope, sort)) => (
                    self.nav().noun(),
                    Some(mode.id().to_string()),
                    Some(scope.id()),
                    Some(sort.id().to_string()),
                ),
                None => (
                    crate::start_view::noun_at_quit(
                        self.ledger_open(),
                        self.nav().noun(),
                        remembered.noun,
                    ),
                    remembered.documents_mode.clone(),
                    remembered.documents_scope.clone(),
                    remembered.documents_sort.clone(),
                ),
            };
        PersistedState {
            noun,
            settings_page: Some(crate::settings_page_at_quit(
                self.ledger_open(),
                self.settings_page(cx),
                remembered.settings_page.as_deref(),
            )),
            explorer_filters: self.explorer_filters(),
            documents_mode,
            documents_scope,
            documents_sort,
            window: Some(window),
            last_ledger: self.last_ledger.path().map(std::path::Path::to_path_buf),
        }
    }

    /// The quit save: waits for the Open Ledger's writes to land, since the writer thread dies with
    /// the process, then writes [`Self::persisted_at_quit`] to the state file. A failure is logged.
    pub fn save_at_quit(&self, window: crate::persistence::WindowGeometry, cx: &App) {
        self.flush_ledger();
        let state = self.persisted_at_quit(window, cx);
        if let Err(error) = crate::persistence::save(self.state_file(), &state) {
            tracing::error!(%error, "Failed to save the Desktop's state at quit");
        }
    }

    /// Waits for the Open Ledger's writes to land in its file, as the app quits or before another
    /// file is opened in its place.
    pub fn flush_ledger(&self) {
        if let Some(open) = &self.open {
            open.flush();
        }
    }

    /// Refuses an input that needs a Ledger while none is open, saying so on the status line.
    /// Whether it refused.
    fn refuse_without_ledger(&mut self) -> bool {
        if self.ledger_open() {
            return false;
        }
        self.set_status(crate::msg::desktop_status_refused_no_ledger(
            ":open", ":new",
        ));
        true
    }

    /// Refuses showing `noun` while no Ledger is open, unless it stands without one
    /// ([`Noun::needs_ledger`]). Whether it refused.
    fn refuse_noun_without_ledger(&mut self, noun: Noun) -> bool {
        noun.needs_ledger() && self.refuse_without_ledger()
    }

    /// The Open Ledger, for the test support and snapshots, which a test reads only on a Shell
    /// built on a Ledger. Everything else asks `self.open` and has a no Ledger open path.
    #[expect(
        clippy::expect_used,
        reason = "test support only: a test reading Ledger state builds its Shell on a Ledger"
    )]
    fn open(&self) -> &OpenLedger {
        self.open
            .as_ref()
            .expect("a test reading Ledger state builds its Shell on a Ledger")
    }

    /// Restores the Documents mode, Library scope and sort from the last run, onto the Open
    /// Ledger's Documents page, and keeps them for any Ledger opened later.
    pub fn set_documents_state(
        &mut self,
        mode: DocumentsMode,
        scope: LibraryScope,
        sort: LibrarySort,
        cx: &mut App,
    ) {
        self.documents_state = Some((mode, scope, sort));
        if let Some(open) = &self.open {
            open.views.documents.update(cx, |page, cx| {
                page.send(DocumentsPageEvent::Restore { mode, scope, sort }, cx);
            });
        }
    }

    /// The Documents mode, Library scope and sort, for persistence; `None` with no Ledger open,
    /// which leaves the state file's as they were.
    pub fn documents_persisted(
        &self,
        cx: &App,
    ) -> Option<(DocumentsMode, LibraryScope, LibrarySort)> {
        let open = self.open.as_ref()?;
        Some(open.views.documents.read(cx).presenter().persisted())
    }

    /// Files dropped anywhere on the window land in the Inbox like `Import…`, but the page stays
    /// where it is: the Toast and the rail badge say what arrived. With no Ledger open there is no
    /// Inbox, so the drop is refused.
    pub fn drop_documents(&mut self, paths: &[std::path::PathBuf], cx: &mut App) {
        let Some(open) = &self.open else {
            self.refuse_without_ledger();
            return;
        };
        open.views.documents.update(cx, |page, cx| {
            let typed = paths
                .iter()
                .map(|path| path.display().to_string())
                .collect();
            page.send(DocumentsPageEvent::Drop(typed), cx);
        });
    }

    /// The last-visited Settings page, for persistence.
    pub fn settings_page(&self, cx: &App) -> SettingsPage {
        self.settings.read(cx).selected_section()
    }

    /// Restores the last-visited Settings page at launch, through the frame's Presenter, as the
    /// index's cursor: a start on Settings lands on the index, its resting view. A This Ledger page
    /// with no Ledger open restores General instead.
    fn restore_settings_page(&mut self, section: SettingsPage, cx: &mut App) {
        let restored = self.settings.update(cx, |view, cx| {
            view.restore(section, cx);
            view.on_enter(cx);
            view.selected_section()
        });
        self.navigate(NavInput::RestoreSettingsPage(restored));
    }

    pub fn explorer_filters(&self) -> lib_shell::ExplorerFilters {
        self.presenter.explorer_filters()
    }

    pub fn set_explorer_filters(&mut self, filters: lib_shell::ExplorerFilters) {
        self.presenter.set_explorer_filters(filters);
    }

    /// The primary rail drawn at `window_size`: a `b` override made at that Window Size, or the
    /// Window Size's own default.
    pub fn primary_rail(&self, window_size: WindowSize) -> RailMode {
        self.presenter
            .rail_mode(window_size, self.start_sidebar_minimised())
    }

    /// Whether the primary rail starts collapsed: `[Display]`'s `start_sidebar_minimised` as the
    /// configuration held it at launch, not what Settings has written since.
    pub fn start_sidebar_minimised(&self) -> bool {
        self.state.start_sidebar_minimised
    }

    /// Points the file explorer at `folder` in place of the Data folder the device read, for a UI
    /// test whose folder is made after the Shell is built.
    #[doc(hidden)]
    pub fn browse_from_for_test(&mut self, folder: std::path::PathBuf) {
        self.presenter
            .set_explorer_start(Some(folder), dirs::home_dir());
    }

    /// The rail's badge counts the Shell's Presenter holds, which the rail draws; `None` with no
    /// Ledger open.
    #[doc(hidden)]
    pub fn rail_counts(&self) -> Option<lib_shell::RailCounts> {
        self.presenter.view_model().rail_counts
    }

    /// The Display output, which Settings › Display's Presenter holds.
    fn display_output(&self, cx: &App) -> DisplayOutput {
        self.settings.read(cx).display_output(cx)
    }

    /// The global keys and the keys every module Dialog shares, under `config`'s overrides, which
    /// the palette's key column reads too, and the keys of Settings and the Open Ledger's Views.
    pub fn set_keymaps(&mut self, config: &KeyBindingConfig, cx: &mut App) {
        self.keybindings = config.clone();
        self.presenter.set_keymap(config);
        root_router::set_view_keymaps(&self.settings, self.open.as_ref(), config, cx);
        self.refresh_palette_entries();
    }

    /// The palette's Commands under the `[keybindings]` in effect, every page's whether hosted or
    /// not, and which are Unavailable: on start-up, after a rebind and as a Ledger opens or closes.
    pub(crate) fn refresh_palette_entries(&mut self) {
        self.presenter.set_palette_listings(
            &lib_commands::listings(&self.keybindings),
            self.open.is_some(),
        );
        self.presenter
            .set_palette_records(self.open.as_ref().map(|open| open.ports.palette_records()));
    }

    /// Each page `Root` hosts now (the Open Ledger's Views, then the Settings pages) with the keys
    /// it holds. Key dispatch reads only the active page's keys, so this is test-only: the
    /// `every_hosted_page_lists_the_commands_its_module_page_keymaps_do` check in `view_events.rs`
    /// reads every page's keys to hold the palette's listed Commands to them.
    #[cfg(test)]
    pub(crate) fn hosted_page_keys(&self, cx: &App) -> Vec<(ActiveView, Vec<PageBinding>)> {
        let views = self.open.as_ref().map(|open| open.views.each());
        let settings = self.settings.read(cx).pages().each();
        views
            .into_iter()
            .flatten()
            .chain(
                settings
                    .map(|(page, handle)| (ActiveView::Settings(page), handle as &dyn PageHandle)),
            )
            .map(|(view, handle)| (view, handle.keys(cx)))
            .collect()
    }

    /// The status line's flash message (e.g. "not yet built"), if one is showing.
    #[doc(hidden)]
    pub fn status_message(&self) -> Option<String> {
        self.presenter.view_model().status
    }

    /// Previously run palette commands, most recent first.
    #[doc(hidden)]
    pub fn command_history(&self) -> &[String] {
        self.presenter.palette_history()
    }

    pub fn nav(&self) -> &NavState {
        self.presenter.nav()
    }

    /// Moves the person to another View, zone or mode, through the Shell's Presenter.
    fn navigate(&mut self, input: NavInput<SettingsPage>) {
        self.presenter.navigate(input);
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus_handle
    }

    /// Which View owns the keyboard, page status and main pane right now.
    fn active_view(&self, cx: &App) -> ActiveView {
        ActiveView::derive(
            self.nav().noun(),
            self.settings.read(cx).selected_section(),
            self.open
                .as_ref()
                .is_some_and(|open| open.views.import.read(cx).presenter().is_open()),
        )
    }

    /// The active View as `Root` hosts it, through the one hosting trait: `None` for a View `Root`
    /// still draws (a placeholder, or with no Ledger open the no Ledger open content).
    fn active_page<'a>(&'a self, cx: &App) -> Option<&'a dyn PageHandle> {
        active::page(
            self.active_view(cx),
            self.open.as_ref().map(|open| &open.views),
            &self.settings,
        )
    }

    /// Hands the Toasts Preference to the Toasts: as the window opens, and after a change on
    /// Settings › General or `:toasts`.
    fn push_toasts_on(&mut self, toasts_on: bool) {
        self.presenter
            .toast(ToastInput::Display(lib_toast::Display { toasts_on }));
    }

    /// Hands the Display output to the Views that read it, after a Settings change; with no Ledger
    /// open there are none, and opening one hands it over.
    fn push_display_preferences(&mut self, display: DisplayOutput, cx: &mut App) {
        root_router::push_display_preferences(&self.settings, self.open.as_ref(), display, cx);
    }
}

impl Focusable for Root {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

#[cfg(test)]
mod tests {
    use crate::transactions;
    use lib_accounts::Account;
    use lib_categories::Category;
    use lib_settings::keymap::settings_plain_page_legend;
    use lib_transactions::Transaction;
    use lib_viper::keymap::KeyBindingConfig;

    fn seeded_ledger() -> (Vec<Account>, Vec<Category>, Vec<Transaction>) {
        let accounts = lib_accounts::sample_accounts();
        let categories = lib_categories::sample_categories();
        let transactions = transactions::sample_transaction_history(
            &accounts,
            &categories,
            &lib_payees::sample_payees(),
            &lib_tags::sample_tags(),
            lib_core::Date::ymd(2026, 9, 19),
        );
        (accounts, categories, transactions)
    }

    #[test]
    fn a_plain_settings_page_has_its_own_legend() {
        crate::locale::init_for_tests();
        let hints = settings_plain_page_legend(&KeyBindingConfig::default());
        let keys: Vec<&str> = hints.iter().map(|hint| hint.chord.as_str()).collect();
        assert_eq!(keys, ["j/k", "h"]);
        assert!(hints.iter().all(|hint| !hint.action.is_empty()));
    }

    #[test]
    fn the_category_deleted_toast_names_the_category() {
        crate::locale::init_for_tests();
        let text = lib_locale::msg::toast_category_deleted("Rent", 3);
        assert!(text.starts_with("Deleted category Rent · "), "{text}");
    }

    #[test]
    fn the_no_ledger_hint_tags_both_commands_as_clickable_spans() {
        crate::locale::init_for_tests();
        let tagged: Vec<(Option<String>, String)> =
            crate::msg::desktop_no_ledger_hint(":open", ":new")
                .into_iter()
                .filter(|segment| segment.tag.is_some())
                .map(|segment| (segment.tag, segment.text))
                .collect();
        assert_eq!(
            tagged,
            vec![
                (Some("open".to_string()), ":open".to_string()),
                (Some("new".to_string()), ":new".to_string()),
            ]
        );
    }

    #[test]
    fn the_no_ledger_content_and_hint_strips_render_in_the_pseudo_locale() {
        crate::locale::init_for_tests();
        lib_locale::with_locale(lib_locale::Locale::EnXa, || {
            assert!(crate::msg::desktop_no_ledger_title().starts_with('['));
            let hint = crate::msg::desktop_no_ledger_hint(":open", ":new");
            assert!(hint.iter().any(|s| s.tag.as_deref() == Some("open")));
            assert!(hint.iter().any(|s| s.tag.as_deref() == Some("new")));
            for hint in settings_plain_page_legend(&KeyBindingConfig::default()) {
                assert!(hint.action.starts_with('['), "{}", hint.action);
            }
        });
    }
}
