//! Headless harness for the Desktop UI: repeats `lib::run`'s app-level setup, builds `Root`
//! through the lib's `shell::router::build` with a fixed date and the Sample Ledger (`FakeStores::sample`), and offers
//! key presses, selector clicks and read helpers. Nothing here opens a real window or touches the
//! real state file (a Shell's is in its tempdir, or one a smoke test names), so it runs in a
//! sandbox with no GPU.

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "test support: a failed lookup or invalid fixed date should fail the test loudly"
)]

use bin_desktop::{
    ConfiguredDevice, WindowSize, WindowSizeExt,
    locale::init_for_tests,
    navigation::nav::{Noun, RailMode},
    persistence::PersistedState,
    shell::router::{
        self, BillsSnapshot, BudgetsSnapshot, DashboardBillSnapshot, DocumentsSnapshot, HelpGroup,
        ImportSnapshot, PageSnapshot, PaletteDrawnSnapshot, Root, SettingsSnapshot,
        SettingsUnitsSnapshot, ShellBindings, ShellLogs, StatusSnapshot, ToastsSnapshot,
        TransactionsSnapshot,
    },
    theme,
};
use gpui::{
    App, Bounds, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point,
    ScrollDelta, ScrollWheelEvent, Size, TestAppContext, VisualTestContext,
};
use lib_colour_theme::ThemeOverrides;
use lib_core::Date;
use lib_core::configuration::KeyBindingConfig;
use lib_core::{AccountId, InstitutionId, UnitId};
use lib_database::{
    CountingCommit, FakeStores, FsLedgerFolders, LedgerCreationAdapter, SharedStores, Stores,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The status line's refusal for anything that needs a Ledger with none open (#977).
pub const NO_LEDGER: &str = "No Ledger open: :open or :new first";

/// Creates the Sample Ledger in a file at `path` (`seed::sample_ledger`: start-up never creates one,
/// and `:new` creates an empty one), and returns the configuration `main` would hold, pointed at
/// it, for a smoke test on the real start-up.
pub fn new_ledger(path: &std::path::Path) -> lib_config::Config {
    init_for_tests();
    lib_database::seed::sample_ledger(path, today()).expect("a new Ledger file");
    config_for(path)
}

/// The configuration `main` would hold, pointed at the Ledger file `path`, for a smoke test on
/// the real start-up.
pub fn config_for(path: &std::path::Path) -> lib_config::Config {
    let mut config = lib_config::Config::default();
    lib_config::ConfigArgs {
        file: Some(path.to_path_buf()),
        ..Default::default()
    }
    .apply_overrides(&mut config);
    config
}

/// `stores` with no file behind them, shared out here so the harness keeps a clone of them.
fn in_memory(stores: Stores) -> (router::LedgerFile, SharedStores) {
    let shared = stores.share();
    let kept = shared.stores.clone();
    (router::LedgerFile::in_memory(shared), kept)
}

/// `stores` with its commit counted, so a test asserts one per input.
fn counted(mut stores: Stores) -> (Stores, Rc<Cell<usize>>) {
    let commit = CountingCommit::new(stores.commit);
    let count = commit.count();
    stores.commit = Rc::new(commit);
    (stores, count)
}

/// Leaves no Unit in use, so a seeded Unit can be deleted rather than deactivated: no Account,
/// Bill Plan, Budget or Location names one. For [`Harness::arrange`].
pub fn no_unit_users(fakes: &mut FakeStores) {
    fakes.accounts.accounts.accounts.clear();
    fakes.bills.plans.clear();
    fakes.bills.entries.clear();
    fakes.budgets.budgets.clear();
    fakes.inventory.locations.clear();
    fakes.inventory.items.clear();
}

/// Empties the Inventory, so the Inventory page shows its empty state. For [`Harness::arrange`].
pub fn empty_inventory(fakes: &mut FakeStores) {
    fakes.inventory.locations.clear();
    fakes.inventory.items.clear();
}

/// Removes every Tag, and the Tags Splits carried, so the Tags page has nothing to select. For
/// [`Harness::arrange`].
pub fn empty_tags(fakes: &mut FakeStores) {
    fakes.tags.tags.tags.clear();
    for transaction in &mut fakes.transactions.transactions {
        for split in &mut transaction.splits {
            split.tag_ids.clear();
        }
    }
}

/// Adds a Location priced in `unit`, which then names it. For [`Harness::arrange`].
pub fn add_location_in(fakes: &mut FakeStores, unit: UnitId) {
    let mut scratch = lib_inventory::Inventory::default();
    let draft = lib_inventory::LocationDraft {
        name: "Beach shack".to_string(),
        ..lib_inventory::LocationDraft::default()
    };
    scratch
        .add_location(&draft, unit)
        .expect("a valid Location");
    fakes.inventory.locations.append(&mut scratch.locations);
}

/// Adds an empty default Budget in `unit`, which then names it. For [`Harness::arrange`].
pub fn add_budget_in(fakes: &mut FakeStores, unit: UnitId) {
    fakes
        .budgets
        .budgets
        .push(lib_budgets::personal_spending(unit, &[]));
}

/// Moves every Bill Plan to pay from Account `to`, so the Accounts they paid from can be deleted
/// rather than refused. For [`Harness::arrange`].
pub fn move_bill_plans(fakes: &mut FakeStores, to: AccountId) {
    for plan in &mut fakes.bills.plans {
        plan.account_id = to;
    }
}

/// Leaves no Unit quoted in another, so a seeded Unit can be deleted rather than refused. For
/// [`Harness::arrange`].
pub fn unquote_units(fakes: &mut FakeStores) {
    for unit in &mut fakes.units.units.units {
        unit.quote = unit.id;
    }
}

/// Gives Institution `id` Unit `unit` as its Usual unit. For [`Harness::arrange`].
pub fn name_usual_unit(fakes: &mut FakeStores, id: InstitutionId, unit: UnitId) {
    for institution in &mut fakes.institutions.institutions {
        if institution.id == id {
            institution.usual_unit = Some(unit);
        }
    }
}

/// A Data folder holding the folders `archive` and `finance`, a Ledger file and a CSV: the folder
/// picker lists `archive`, `finance`, `expenses.csv`, `teda.pldb`, in that order.
pub fn data_folder() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a temporary directory");
    for folder in ["archive", "finance"] {
        std::fs::create_dir(dir.path().join(folder)).expect("a folder");
    }
    for file in ["teda.pldb", "expenses.csv"] {
        std::fs::write(dir.path().join(file), b"stub").expect("a file");
    }
    dir
}

/// A device's settings as start-up read them with `folder` the Data folder in force.
pub fn browsing(folder: &std::path::Path) -> lib_config::Config {
    let mut config = lib_config::Config::default();
    config.general.data = folder.to_path_buf();
    config
}

/// The device a Harness builds the Shell on, as `run` hands start-up's to `build`: a device's
/// settings as start-up read them, the `PERSONAL_LEDGER_` variables above the file, what the
/// Harness's own conf file holds before start-up reads it, and the file Settings writes.
#[derive(Default)]
pub struct Device<'c> {
    pub config: lib_config::Config,
    pub env: &'c [(&'c str, &'c str)],
    /// The conf file's text; empty for no file yet.
    pub conf: &'c str,
    /// The configuration file in place of the Harness's own, `Some(None)` for none. A file named
    /// here is only read, never written, by a test that only looks.
    pub file: Option<Option<std::path::PathBuf>>,
    /// A configuration file above the user's, as the system file is, holding this text, restricted
    /// as the ownership check wants; empty for none. Its Price Sources are Overrides. With one,
    /// `env` is not read.
    pub above: &'c str,
    /// Price Sources the user's file holds as start-up reads it, written there first (#1855).
    pub sources: Vec<lib_prices::PriceSourceRecord>,
    /// The state file the Shell writes, for a smoke test that restarts on it; `None` for one in
    /// the Harness's own tempdir. Never the real one.
    pub state_file: Option<std::path::PathBuf>,
}

/// `text` written as `personal-ledger.conf` in `folder`, the folder `0700` and the file `0600`, as
/// the ownership check wants a file holding Price Sources.
fn restricted(folder: &std::path::Path, text: &str) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt as _;

    std::fs::create_dir_all(folder).expect("the folder is made");
    let path = folder.join("personal-ledger.conf");
    std::fs::write(&path, text).expect("the file is written");
    std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700))
        .expect("the folder is restricted");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
        .expect("the file is restricted");
    path
}

/// The date every test is anchored to, so scopes and seeded relative dates never drift.
pub fn today() -> Date {
    Date::ymd(2026, 6, 15)
}

/// Settings › AI assistants over fakes, installed before the Shell is built, so no test binds a
/// socket or touches the device's configuration files (ADR-0071, ADR-0076): an in-memory file, a server that
/// only records (every Ledger path the page tells it, in order, among the rest), a switch that
/// keeps what it writes, and the server's end of the channel its writes reach the Shell on
/// (ADR-0074).
pub struct AssistantFakes {
    pub file: Rc<lib_assistant::fake::InMemoryAssistantsFile>,
    pub server: Rc<lib_assistant::fake::FakeServer>,
    pub switch: Rc<lib_assistant::fake::RecordingSwitch>,
    pub writes: lib_mcp::WriteSender,
    /// The server's end of the use channel, which a test sends an Assistant's request on.
    pub uses: lib_mcp::UseSender,
}

impl AssistantFakes {
    /// Installs the fakes in `app`, the user's file keeping an Assistant named each of `names`,
    /// added on [`today`], the switch as `enabled` and the port 7421.
    pub fn install(app: &mut TestAppContext, names: &[&str], enabled: bool) -> Self {
        Self::install_with(app, &[], names, enabled)
    }

    /// As [`Self::install`], with an Override named each of `overrides` first, set by
    /// [`OVERRIDE_FILE`].
    pub fn install_with(
        app: &mut TestAppContext,
        overrides: &[&str],
        names: &[&str],
        enabled: bool,
    ) -> Self {
        use lib_assistant::fake::{FakeServer, FixedMint, InMemoryAssistantsFile, RecordingSwitch};
        let clock = lib_core::Clock::fixed(today());
        let tools = Arc::new(lib_database::AssistantTools::bound(clock));
        let file = Rc::new(InMemoryAssistantsFile::holding(
            overrides
                .iter()
                .map(|name| lib_assistant::Assistant {
                    name: (*name).to_string(),
                    token_sha256: lib_assistant::TokenHash::of("plk_override"),
                    created: today(),
                    source: lib_assistant::AssistantSource::Override(OVERRIDE_FILE.into()),
                })
                .collect(),
        ));
        for (at, name) in names.iter().enumerate() {
            let at = u8::try_from(at).expect("a few Assistants");
            lib_assistant::AddAssistant {
                name: (*name).to_string(),
                today: today(),
            }
            .run(&*file, &FixedMint([at; 32]), &FakeServer::default())
            .expect("the in-memory file keeps it");
        }
        let server = Rc::new(FakeServer::default());
        let switch = Rc::new(RecordingSwitch::default());
        let (writes, calls) = lib_mcp::write_channel();
        let (uses, used) = lib_mcp::use_channel();
        let hosting = lib_mcp::AssistantHosting::detached()
            .with_file(file.clone())
            .with_server(server.clone())
            .with_switch(switch.clone())
            .with_mint(Rc::new(FixedMint([7; 32])))
            .with_enabled(enabled)
            .with_writes(calls, tools.clone())
            .with_used(used);
        app.update(|cx| bin_desktop::assistant::install(hosting, tools, cx));
        Self {
            file,
            server,
            switch,
            writes,
            uses,
        }
    }
}

/// The system file an Override in [`AssistantFakes::install_with`] comes from.
pub const OVERRIDE_FILE: &str = "/etc/personal-ledger/personal-ledger.conf";

/// Midday UTC on `day`, the moment the Shell's clock reads as now on that day.
fn midday(day: Date) -> lib_core::Timestamp {
    lib_core::Clock::fixed(day).now()
}

/// A `Root` in a headless window, with helpers to drive and read it.
pub struct Harness<'a> {
    pub shell: Entity<Root>,
    pub cx: &'a mut VisualTestContext,
    /// The Shell's live log capture: push entries here, then [`Harness::settle_logs`].
    pub logs: lib_tracing::LogBuffer,
    /// The moment the Shell's clock reads as now, in UTC: midday on [`today`] until
    /// [`Harness::turn_date_to`] or [`Harness::advance_now`] moves it.
    now: Arc<Mutex<lib_core::Timestamp>>,
    /// How many times the Shell has committed, once per input (`input::send`).
    commits: Rc<Cell<usize>>,
    /// A clone of the stores the Shell was built on, `None` with no Ledger open: what
    /// [`Harness::write_outside`] writes and [`Harness::stores`] reads (#1117).
    stores: Option<SharedStores>,
    /// Holds this Shell's own `personal-ledger.conf`, which Settings writes a device's settings to
    /// (ADR-0053), so no test writes the real one.
    conf_dir: tempfile::TempDir,
}

/// The open Add or Edit account dialog's form: plain values, as `Harness::account_form` reads
/// them back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountFormSnapshot {
    /// The focused field, as its `AccountField` variant name.
    pub focused: String,
    pub name: String,
    pub institution: Option<String>,
    pub account_type: Option<String>,
    pub unit: Option<String>,
    pub opening_balance: String,
    /// An Edit's fixed balance, as shown; `None` on an Add.
    pub balance: Option<String>,
    pub account_number: String,
    /// Whether any select's option list is showing.
    pub select_open: bool,
    /// Whether the form would confirm.
    pub valid: bool,
}

impl<'a> Harness<'a> {
    /// Boots the app-level globals and a `Root` with default (nothing persisted) state.
    pub fn new(app: &'a mut TestAppContext) -> Self {
        Self::with_logs(
            app,
            lib_tracing::LogBuffer::new(lib_tracing::LOG_CAPACITY),
            None,
        )
    }

    /// As [`Harness::new`], with a log capture already holding entries and a configured `log`
    /// level, as the app would have at start.
    pub fn with_logs(
        app: &'a mut TestAppContext,
        logs: lib_tracing::LogBuffer,
        configured_level: Option<lib_tracing::Levels>,
    ) -> Self {
        Self::build(
            app,
            logs,
            configured_level,
            Stores::fake(FakeStores::sample(today())),
        )
    }

    /// As [`Harness::new`], on the Sample Ledger as `arrange` leaves it: the state a test needs set
    /// on the in-memory stores before the Shell is built on them.
    pub fn arrange(app: &'a mut TestAppContext, arrange: impl FnOnce(&mut FakeStores)) -> Self {
        Self::arrange_with(app, Vec::new(), arrange)
    }

    /// As [`Harness::arrange`], on a device whose `personal-ledger.conf` holds `sources`.
    pub fn arrange_with(
        app: &'a mut TestAppContext,
        sources: Vec<lib_prices::PriceSourceRecord>,
        arrange: impl FnOnce(&mut FakeStores),
    ) -> Self {
        let mut fakes = FakeStores::sample(today());
        arrange(&mut fakes);
        let (stores, commits) = Stores::fake(fakes);
        Self::build_on(
            app,
            lib_tracing::LogBuffer::new(lib_tracing::LOG_CAPACITY),
            None,
            (Some(in_memory(stores)), commits),
            KeyBindingConfig::default(),
            PersistedState::default(),
            Device {
                sources,
                ..Device::default()
            },
        )
    }

    /// As [`Harness::arrange`], with the Ledger fetching prices through `transport`, whose answers
    /// arrive on `responses` as the price feed's do.
    pub fn fetching(
        app: &'a mut TestAppContext,
        (transport, responses): (
            lib_prices::fake::FakeTransport,
            std::sync::mpsc::Receiver<lib_prices::PriceResponse>,
        ),
        arrange: impl FnOnce(&mut FakeStores),
    ) -> Self {
        Self::fetching_with(app, (transport, responses), Vec::new(), arrange)
    }

    /// As [`Harness::fetching`], on a device whose `personal-ledger.conf` holds `sources`.
    pub fn fetching_with(
        app: &'a mut TestAppContext,
        (transport, responses): (
            lib_prices::fake::FakeTransport,
            std::sync::mpsc::Receiver<lib_prices::PriceResponse>,
        ),
        sources: Vec<lib_prices::PriceSourceRecord>,
        arrange: impl FnOnce(&mut FakeStores),
    ) -> Self {
        Self::install_feeds(app, Some((transport, responses)), None);
        Self::arrange_with(app, sources, arrange)
    }

    /// Installs the price feeds: `ledger`'s channel goes to the one Ledger the Shell opens (a
    /// second would build no feed) and `device`'s to the device's Price Source tests (#1858), each
    /// through its own builder. A `None` builds no feed for it.
    pub fn install_feeds(
        app: &mut TestAppContext,
        ledger: Option<(
            lib_prices::fake::FakeTransport,
            std::sync::mpsc::Receiver<lib_prices::PriceResponse>,
        )>,
        device: Option<(
            lib_prices::fake::FakeTransport,
            std::sync::mpsc::Receiver<lib_prices::PriceResponse>,
        )>,
    ) {
        let ledger = RefCell::new(ledger);
        let device = RefCell::new(device);
        app.update(|cx| {
            bin_desktop::price_feed::install(
                move || {
                    let (transport, responses) = ledger.borrow_mut().take()?;
                    Some(bin_desktop::price_feed::Feed {
                        transport: Rc::new(transport),
                        responses,
                    })
                },
                cx,
            );
            bin_desktop::price_feed::install_device(
                move || {
                    let (transport, responses) = device.borrow_mut().take()?;
                    Some(bin_desktop::price_feed::Feed {
                        transport: Rc::new(transport),
                        responses,
                    })
                },
                cx,
            );
        });
    }

    /// Writes to the stores as something outside the app would, a sync or a second window: into
    /// memory, where the Shell reads, with no commit and no `LedgerChanged`, so nothing repaints
    /// until the test moves the Shell to read afresh.
    ///
    /// # Panics
    /// With no Ledger open, since there are no stores to write.
    pub fn write_outside(&mut self, write: impl FnOnce(&SharedStores)) {
        write(self.stores.as_ref().expect("a Ledger is open"));
    }

    /// Reads the stores the Shell was built on, as persisted state rather than as drawn.
    ///
    /// # Panics
    /// With no Ledger open, since there are no stores to read.
    pub fn stores<T>(&self, read: impl FnOnce(&SharedStores) -> T) -> T {
        read(self.stores.as_ref().expect("a Ledger is open"))
    }

    /// As [`Harness::new`], under `[keybindings]` overrides.
    pub fn with_keybindings(app: &'a mut TestAppContext, keybindings: KeyBindingConfig) -> Self {
        Self::build_with(
            app,
            lib_tracing::LogBuffer::new(lib_tracing::LOG_CAPACITY),
            None,
            Stores::fake(FakeStores::sample(today())),
            keybindings,
        )
    }

    /// As [`Harness::new`], on the `storage` the Desktop's real start-up opened, its failure
    /// channel included.
    pub fn with_storage(app: &'a mut TestAppContext, storage: lib_database::Storage) -> Self {
        Self::build(
            app,
            lib_tracing::LogBuffer::new(lib_tracing::LOG_CAPACITY),
            None,
            counted(Stores::from(storage)),
        )
    }

    /// The Shell on `stores`, whose commits `commits` counts.
    fn build(
        app: &'a mut TestAppContext,
        logs: lib_tracing::LogBuffer,
        configured_level: Option<lib_tracing::Levels>,
        stores: (Stores, Rc<Cell<usize>>),
    ) -> Self {
        Self::build_with(
            app,
            logs,
            configured_level,
            stores,
            KeyBindingConfig::default(),
        )
    }

    /// As [`Harness::build`], under `keybindings`.
    fn build_with(
        app: &'a mut TestAppContext,
        logs: lib_tracing::LogBuffer,
        configured_level: Option<lib_tracing::Levels>,
        (stores, commits): (Stores, Rc<Cell<usize>>),
        keybindings: KeyBindingConfig,
    ) -> Self {
        Self::build_on(
            app,
            logs,
            configured_level,
            (Some(in_memory(stores)), commits),
            keybindings,
            PersistedState::default(),
            Device::default(),
        )
    }

    /// As [`Harness::new`], on `device`.
    pub fn on_device(app: &'a mut TestAppContext, device: Device<'_>) -> Self {
        let (stores, commits) = Stores::fake(FakeStores::sample(today()));
        Self::build_on(
            app,
            lib_tracing::LogBuffer::new(lib_tracing::LOG_CAPACITY),
            None,
            (Some(in_memory(stores)), commits),
            KeyBindingConfig::default(),
            PersistedState::default(),
            device,
        )
    }

    /// What the file explorer draws, `None` while it is closed.
    pub fn explorer(&mut self) -> Option<lib_shell::ExplorerViewModel> {
        self.read(|shell| shell.explorer_snapshot())
    }

    /// Points `:open`, `:new` and `:data`'s file explorer at `folder`, a folder made after the
    /// Shell was built, leaving the Data folder the device read as it is. A test that needs
    /// Settings › General to show the same folder builds on it ([`browsing`]).
    pub fn browse_from(&mut self, folder: &std::path::Path) {
        let folder = folder.to_path_buf();
        self.shell
            .update(self.cx, |shell, _| shell.browse_from_for_test(folder));
    }

    /// The open palette as the window draws it now: each signature, cut or whole, and its status
    /// line. `None` while it is closed.
    pub fn palette_drawn(&mut self) -> Option<PaletteDrawnSnapshot> {
        let shell = self.shell.clone();
        self.cx
            .update(|window, cx| shell.read(cx).palette_drawn_snapshot(window))
    }

    /// The status line's right-hand side as drawn at `size`.
    pub fn status_right(&mut self, size: WindowSize) -> String {
        self.read_app(|shell, cx| shell.status_right_snapshot(size, cx))
    }

    /// The Open Ledger's file, `None` with none open.
    pub fn ledger_path(&mut self) -> Option<std::path::PathBuf> {
        self.read(|shell| shell.ledger_path().map(std::path::Path::to_path_buf))
    }

    /// Whether the status line shows the refusal for something that needs a Ledger with none open.
    pub fn refused_without_ledger(&mut self) -> bool {
        self.read(Root::status_message).as_deref() == Some(NO_LEDGER)
    }

    /// The Shell as start-up leaves it with no Ledger named: no Ledger open, nothing persisted.
    pub fn without_ledger(app: &'a mut TestAppContext) -> Self {
        Self::starting(
            app,
            bin_desktop::Started::NoLedger,
            PersistedState::default(),
        )
    }

    /// The Shell as `run` builds it on what start-up made of the Ledger file, from `persisted`
    /// state: on the Ledger `started` opened, or with none open, raising the Toast a failed open
    /// raises.
    pub fn starting(
        app: &'a mut TestAppContext,
        started: bin_desktop::Started,
        persisted: PersistedState,
    ) -> Self {
        Self::starting_with(app, started, persisted, &lib_config::Config::default())
    }

    /// As [`Harness::starting`], on a device's settings as start-up read them from `config`, so
    /// the Shell lands where its Start view says.
    pub fn starting_with(
        app: &'a mut TestAppContext,
        started: bin_desktop::Started,
        persisted: PersistedState,
        config: &lib_config::Config,
    ) -> Self {
        Self::starting_on(
            app,
            started,
            persisted,
            Device {
                config: config.clone(),
                ..Device::default()
            },
        )
    }

    /// The Shell as `run` builds it on a restart: on what start-up made of the Ledger file
    /// (`bin_desktop::start_on` on `state_file`), from the state file at `state_file`, which the
    /// Shell then writes.
    pub fn starting_from(
        app: &'a mut TestAppContext,
        started: bin_desktop::Started,
        state_file: &std::path::Path,
    ) -> Self {
        let persisted = bin_desktop::persistence::load_from(state_file);
        Self::starting_on(
            app,
            started,
            persisted,
            Device {
                state_file: Some(state_file.to_path_buf()),
                ..Device::default()
            },
        )
    }

    /// As [`Harness::starting`], on `device`.
    pub fn starting_on(
        app: &'a mut TestAppContext,
        started: bin_desktop::Started,
        persisted: PersistedState,
        device: Device<'_>,
    ) -> Self {
        let (stores, commits, failure) = match started {
            bin_desktop::Started::Opened { path, storage } => {
                let writer = storage.writer.clone();
                let (stores, commits) = counted(Stores::from(*storage));
                let shared = stores.share();
                let kept = shared.stores.clone();
                (
                    Some((router::LedgerFile::on(path, writer, shared), kept)),
                    commits,
                    None,
                )
            }
            bin_desktop::Started::Failed { path, error } => {
                (None, Rc::new(Cell::new(0)), Some((path, error)))
            }
            bin_desktop::Started::NoLedger => (None, Rc::new(Cell::new(0)), None),
        };
        let ui = Self::build_on(
            app,
            lib_tracing::LogBuffer::new(lib_tracing::LOG_CAPACITY),
            None,
            (stores, commits),
            KeyBindingConfig::default(),
            persisted,
            device,
        );
        if let Some((path, error)) = failure {
            ui.shell
                .update(ui.cx, |shell, _| shell.ledger_open_failed(&path, &error));
        }
        ui
    }

    /// The Shell on `stores`, or with no Ledger open, from `persisted` state, built on `device` as
    /// `run` builds it on start-up's.
    fn build_on(
        app: &'a mut TestAppContext,
        logs: lib_tracing::LogBuffer,
        configured_level: Option<lib_tracing::Levels>,
        (ledger, commits): (Option<(router::LedgerFile, SharedStores)>, Rc<Cell<usize>>),
        keybindings: KeyBindingConfig,
        persisted: PersistedState,
        device: Device<'_>,
    ) -> Self {
        // Pins the process-wide Locale to en-US (and loads this bin's Messages), so rendered text
        // never depends on the host; `main` is never run in a test.
        init_for_tests();
        let Device {
            config,
            env,
            conf,
            file,
            above,
            sources,
            state_file,
        } = device;
        let conf_dir = tempfile::tempdir().expect("a temporary directory");
        // Restricted as a configuration folder is, so the Price Sources written there are read.
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(conf_dir.path(), std::fs::Permissions::from_mode(0o700))
                .expect("the folder is restricted");
        }
        let conf_path = conf_dir.path().join("personal-ledger.conf");
        if !conf.is_empty() {
            std::fs::write(&conf_path, conf).expect("the conf file is written");
        }
        let writer = if above.is_empty() {
            lib_config::ConfigWriter::new(
                file.unwrap_or(Some(conf_path)),
                lib_config::Overrides::environment(
                    env.iter()
                        .map(|(name, value)| ((*name).to_string(), (*value).to_string())),
                ),
            )
        } else {
            let above_path = restricted(&conf_dir.path().join("etc"), above);
            lib_config::ConfigWriter::with_layer_files(
                Some(conf_path.clone()),
                vec![(above_path, false), (conf_path, true)],
            )
        };
        let device_sources = lib_prices_fetch::ConfPriceSourcesFile::over(writer.clone());
        for source in &sources {
            lib_prices::PriceSourcesFile::add(&device_sources, source)
                .expect("the user's file takes the source");
        }
        app.update(|cx| {
            gpui_component::init(cx);
            theme::colours::init(ThemeOverrides::default(), cx);
            theme::colours::set_device_colours(&config, cx);
        });
        // Now reads midday UTC on the day, as `Clock::settable`'s does, until a test moves it on.
        let now = Arc::new(Mutex::new(midday(today())));
        let clock = {
            let now = now.clone();
            lib_core::Clock::east_of_utc(move || *now.lock().expect("the test's clock lock"), 0)
        };
        let (stores, shared) = ledger.unzip();
        // A restart reads the state file it names as the app would; otherwise `persisted` is
        // written to one in the Harness's own tempdir first, so the Shell reads it from there.
        let state_file = state_file.unwrap_or_else(|| {
            let path = conf_dir
                .path()
                .join(bin_desktop::persistence::STATE_FILE_NAME);
            bin_desktop::persistence::save_to(&path, &persisted)
                .expect("the Harness's state file is written");
            path
        });
        let state_file = bin_desktop::persistence::StateFile::load(Some(state_file));
        let window_handle = Rc::new(Cell::new(None));
        let (shell, cx) = app.add_window_view(|window, cx| {
            let focus_handle = cx.focus_handle();
            window.focus(&focus_handle);
            bin_desktop::close_quits(window, cx);
            window_handle.set(window.window_handle().downcast::<Root>());
            router::build(
                state_file,
                config.general.start_view(),
                Rc::new(ConfiguredDevice::new(&config, writer)),
                ShellBindings { keybindings },
                ShellLogs {
                    buffer: logs.clone(),
                    configured_level,
                },
                stores,
                clock,
                Rc::new(RefCell::new(LedgerCreationAdapter::new())),
                Rc::new(FsLedgerFolders),
                focus_handle,
                cx,
            )
        });
        // A test platform's `quit` does nothing, so this stands in for `run`'s: the quit save, as
        // the app's quit hook runs it. Deferred, since an action is dispatched inside the window.
        let window_handle = window_handle.get().expect("the window's root is the Shell");
        cx.update(|_, cx| {
            cx.on_action(move |_: &bin_desktop::shell::Quit, cx| {
                cx.defer(move |cx| bin_desktop::save_at_quit(window_handle, cx));
            });
        });
        cx.run_until_parked();
        Self {
            shell,
            cx,
            logs,
            now,
            commits,
            stores: shared,
            conf_dir,
        }
    }

    /// As [`Harness::new`], on a device's settings as start-up read them from `config`, under
    /// `env`'s `PERSONAL_LEDGER_` variables.
    pub fn with_configuration(
        app: &'a mut TestAppContext,
        config: &lib_config::Config,
        env: &[(&str, &str)],
    ) -> Self {
        Self::on_device(
            app,
            Device {
                config: config.clone(),
                env,
                ..Device::default()
            },
        )
    }

    /// As [`Harness::new`], with the conf file holding `text` before start-up reads it.
    pub fn with_conf_file(app: &'a mut TestAppContext, text: &str) -> Self {
        Self::on_device(
            app,
            Device {
                conf: text,
                ..Device::default()
            },
        )
    }

    /// The `personal-ledger.conf` Settings writes a device's settings to.
    pub fn conf_path(&self) -> std::path::PathBuf {
        self.conf_dir.path().join("personal-ledger.conf")
    }

    /// What Settings has written to [`Harness::conf_path`]; empty before the first write.
    pub fn conf(&self) -> String {
        std::fs::read_to_string(self.conf_path()).unwrap_or_default()
    }

    /// How many times the Shell has committed since it was built: once per input.
    pub fn commits(&self) -> usize {
        self.commits.get()
    }

    /// Moves the Shell's clock's now on by `by`, as time passing would, without running any
    /// timer: a test advances the executor after to let the Shell notice.
    pub fn advance_now(&mut self, by: Duration) {
        let mut now = self.now.lock().expect("the test's clock lock");
        *now = *now + by;
    }

    /// Moves the Shell's clock to midday UTC on `day`, dropping any earlier
    /// [`Harness::advance_now`], then lets the Shell notice: past one poll of its clock.
    pub fn turn_date_to(&mut self, day: Date) {
        *self.now.lock().expect("the test's clock lock") = midday(day);
        self.advance_clock(router::DATE_POLL);
    }

    /// Lets the Shell hear of a failed write: past one poll of the writer's failure channel.
    pub fn settle_writes(&mut self) {
        self.advance_clock(router::WRITE_FAILURE_POLL);
    }

    /// Lets the Logs page's live feed pull what was pushed: past its coalescing window.
    pub fn settle_logs(&mut self) {
        self.cx.run_until_parked();
        self.cx.executor().advance_clock(router::LOG_COALESCE * 2);
        self.cx.run_until_parked();
    }

    /// Resizes the window to `window_size`'s reference frame (ADR-0042) and lets it redraw. The
    /// window opens maximised on the test display, 1920 × 1080, which is X-Large.
    pub fn resize_to(&mut self, window_size: WindowSize) {
        self.resize(window_size.reference_frame());
    }

    /// Resizes the window to `size` and lets it redraw: for a case a reference frame doesn't
    /// reach, such as Medium's 720px floor.
    pub fn resize(&mut self, size: Size<Pixels>) {
        self.cx.simulate_resize(size);
        self.cx.run_until_parked();
    }

    /// Where the element tagged `debug_selector(selector)` was drawn in the last frame.
    pub fn bounds(&mut self, selector: &str) -> Bounds<Pixels> {
        let key: &'static str = Box::leak(selector.to_string().into_boxed_str());
        self.cx
            .debug_bounds(key)
            .unwrap_or_else(|| panic!("no element tagged `{selector}` was drawn"))
    }

    /// The point just right of the boundary before character `index` of `drawn`, the text of the
    /// 13px text box tagged `id`, on its text's row: where a click puts the caret at `index`. The
    /// x is the text shaped by the window's text system, so no width is hard-coded.
    pub fn text_point(&mut self, id: &str, drawn: &str, index: usize) -> Point<Pixels> {
        self.text_point_styled(&format!("{id}-text"), drawn, index, gpui::px(13.0), |_| {})
    }

    /// `text_point` for text drawn in another style: `selector` is the drawn text element's full
    /// debug selector, `size` its font size, and `style` adjusts the window's text style (family,
    /// weight) before the text is shaped.
    pub fn text_point_styled(
        &mut self,
        selector: &str,
        drawn: &str,
        index: usize,
        size: Pixels,
        style: impl FnOnce(&mut gpui::TextStyle),
    ) -> Point<Pixels> {
        let text = self.bounds(selector);
        let offset = drawn
            .char_indices()
            .nth(index)
            .map_or(drawn.len(), |(at, _)| at);
        let x = self.cx.update(|window, _| {
            let mut text_style = window.text_style();
            style(&mut text_style);
            let run = text_style.to_run(drawn.len());
            window
                .text_system()
                .shape_line(drawn.to_string().into(), size, &[run], None)
                .x_for_index(offset)
        });
        gpui::point(text.origin.x + x + gpui::px(1.0), text.center().y)
    }

    /// A single left press at `position`, then its release.
    pub fn press_at(&mut self, position: Point<Pixels>) {
        self.mouse_press(position, MouseButton::Left, Modifiers::none(), 1);
    }

    /// A `button` press at `position` with `modifiers`, reporting `click_count`, then its
    /// release and a redraw.
    pub fn mouse_press(
        &mut self,
        position: Point<Pixels>,
        button: MouseButton,
        modifiers: Modifiers,
        click_count: usize,
    ) {
        self.cx.simulate_event(MouseDownEvent {
            button,
            position,
            modifiers,
            click_count,
            first_mouse: false,
        });
        self.cx.simulate_event(MouseUpEvent {
            button,
            position,
            modifiers,
            click_count,
        });
        self.cx.run_until_parked();
    }

    /// A left drag from `from` to `to`, the button held through the move.
    pub fn drag(&mut self, from: Point<Pixels>, to: Point<Pixels>) {
        let none = Modifiers::none();
        self.cx.simulate_mouse_down(from, MouseButton::Left, none);
        self.cx.simulate_mouse_move(to, MouseButton::Left, none);
        self.cx.simulate_mouse_up(to, MouseButton::Left, none);
        self.cx.run_until_parked();
    }

    /// Scrolls the wheel by `delta` over `position`, then lets the window redraw.
    pub fn scroll_at(&mut self, position: Point<Pixels>, delta: Point<Pixels>) {
        self.wheel_at(position, ScrollDelta::Pixels(delta));
    }

    /// Turns the wheel by `delta`, a notch's lines or a trackpad's pixels, over `position`, then
    /// lets the window redraw.
    pub fn wheel_at(&mut self, position: Point<Pixels>, delta: ScrollDelta) {
        self.cx.simulate_event(ScrollWheelEvent {
            position,
            delta,
            ..Default::default()
        });
        self.cx.run_until_parked();
    }

    /// The primary rail as the window is drawn now.
    pub fn rail(&mut self) -> RailMode {
        let shell = self.shell.clone();
        self.cx
            .update(|window, cx| shell.read(cx).primary_rail(WindowSize::of(window)))
    }

    /// Moves the executor's clock on, firing any timer it passes (a pending `g`'s timeout).
    pub fn advance_clock(&mut self, by: Duration) {
        self.cx.executor().advance_clock(by);
        self.cx.run_until_parked();
    }

    /// Answers the platform's open save dialog with `path`, `None` cancelling it, then lets what
    /// waits on the answer run.
    pub fn answer_save_dialog(&mut self, path: Option<std::path::PathBuf>) {
        self.cx.simulate_new_path_selection(|_| path);
        self.cx.run_until_parked();
    }

    /// Presses a space-separated keystroke sequence, e.g. `press("g f")`.
    pub fn press(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
        self.cx.run_until_parked();
    }

    /// Presses each character of `word` as its own key.
    pub fn type_word(&mut self, word: &str) {
        let keys: Vec<String> = word.chars().map(|ch| ch.to_string()).collect();
        self.press(&keys.join(" "));
    }

    /// Clicks the centre of the element tagged `debug_selector(selector)`.
    pub fn click(&mut self, selector: &str) {
        // gpui's `debug_bounds` wants a `'static` key and index-tagged selectors are built at run
        // time; leaking a handful of short strings per test process is the cheap way through.
        let key: &'static str = Box::leak(selector.to_string().into_boxed_str());
        let bounds = self
            .cx
            .debug_bounds(key)
            .unwrap_or_else(|| panic!("no element tagged `{selector}` was drawn"));
        self.cx.simulate_click(bounds.center(), Modifiers::none());
        self.cx.run_until_parked();
    }

    /// Moves the pointer onto the centre of the element tagged `debug_selector(selector)`.
    pub fn hover(&mut self, selector: &str) {
        let position = self.bounds(selector).center();
        self.cx
            .simulate_mouse_move(position, None, Modifiers::none());
        self.cx.run_until_parked();
    }

    /// Right-clicks the centre of the element tagged `debug_selector(selector)`, as opening a
    /// row's context menu does.
    pub fn right_click(&mut self, selector: &str) {
        let position = self.bounds(selector).center();
        self.mouse_press(position, MouseButton::Right, Modifiers::none(), 1);
    }

    /// Double-clicks the centre of the element tagged `debug_selector(selector)`: two presses, the
    /// second reporting a click count of 2, as the platform does.
    pub fn double_click(&mut self, selector: &str) {
        let position = self.bounds(selector).center();
        for click_count in [1, 2] {
            self.mouse_press(position, MouseButton::Left, Modifiers::none(), click_count);
        }
    }

    /// Applies `config` while the app runs, as saving `[keybindings]` in Settings does.
    pub fn rebind(&mut self, config: &KeyBindingConfig) {
        self.shell.update(self.cx, |shell, cx| {
            shell.set_keymaps(config, cx);
            cx.notify();
        });
        self.cx.run_until_parked();
    }

    /// The code of Institution `id`'s Usual unit, read through the stores; `None` for none.
    pub fn usual_unit_code(&mut self, id: InstitutionId) -> Option<String> {
        self.stores(|stores| {
            let unit = stores
                .institutions
                .borrow()
                .institutions()
                .institution(id)?
                .usual_unit?;
            Some(stores.units.borrow().units().unit(unit)?.code)
        })
    }

    /// The Noun the Shell is showing.
    pub fn noun(&mut self) -> Noun {
        self.read(|shell| shell.nav().noun())
    }

    /// The Documents page's state, read back for assertions.
    pub fn documents(&mut self) -> DocumentsSnapshot {
        self.read_app(Root::documents_snapshot)
    }

    /// The Bills page's state, read back for assertions.
    pub fn bills(&mut self) -> BillsSnapshot {
        self.read_app(Root::bills_snapshot)
    }

    /// The Budgets page's state, read back for assertions.
    pub fn budgets(&mut self) -> BudgetsSnapshot {
        self.read_app(Root::budgets_snapshot)
    }

    /// The Settings shell's state (page and open dialog), read back for assertions.
    pub fn settings_frame(&mut self) -> SettingsSnapshot {
        self.read_app(Root::settings_snapshot)
    }

    /// The open hosted Dialog's kind (`AddTag`, `DeleteCategory`), read back through the Dialog
    /// itself; `None` when none is open.
    pub fn dialog(&mut self) -> Option<&'static str> {
        self.read_app(Root::dialog_readback)
            .map(|readback| readback.kind)
    }

    /// The open hosted Dialog's value labelled `label` (`name`, `confirm`), if it shows one.
    pub fn dialog_value(&mut self, label: &str) -> Option<String> {
        self.read_app(Root::dialog_readback)?
            .value(label)
            .map(str::to_string)
    }

    /// A Settings page's state, read back for assertions: `h.settings::<SettingsTagsSnapshot>()`,
    /// or `Option<UnitPricesSnapshot>` for the Unit prices view, `None` while it is closed.
    pub fn settings<S: PageSnapshot>(&mut self) -> S {
        self.read_app(Root::settings_page_snapshot::<S>)
    }

    /// The Units table's rows as `(code, name, type)`, as drawn.
    pub fn unit_rows(&mut self) -> Vec<(String, String, String)> {
        self.settings::<SettingsUnitsSnapshot>()
            .units
            .into_iter()
            .map(|unit| (unit.code, unit.name, unit.kind))
            .collect()
    }

    /// The Units' codes in table order.
    pub fn unit_codes(&mut self) -> Vec<String> {
        self.unit_rows()
            .into_iter()
            .map(|(code, ..)| code)
            .collect()
    }

    /// The code of the Unit the ◆ marks: the base Unit.
    pub fn base_unit_code(&mut self) -> Option<String> {
        self.settings::<SettingsUnitsSnapshot>()
            .units
            .into_iter()
            .find(|unit| unit.is_base)
            .map(|unit| unit.code)
    }

    /// The codes of the deactivated Units, drawn dimmed and tagged.
    pub fn inactive_unit_codes(&mut self) -> Vec<String> {
        self.settings::<SettingsUnitsSnapshot>()
            .units
            .into_iter()
            .filter(|unit| unit.inactive_tag.is_some())
            .map(|unit| unit.code)
            .collect()
    }

    /// The open Add or Edit account dialog's form, read back through the Dialog itself; panics if
    /// none is open.
    pub fn account_form(&mut self) -> AccountFormSnapshot {
        let readback = self
            .read_app(Root::dialog_readback)
            .filter(|readback| matches!(readback.kind, "AddAccount" | "EditAccount"))
            .expect("an Add or Edit account dialog is open");
        let text = |label: &str| readback.value(label).unwrap_or_default().to_string();
        let choice = |label: &str| Some(text(label)).filter(|value| !value.is_empty());
        AccountFormSnapshot {
            focused: text("focused"),
            name: text("name"),
            institution: choice("institution"),
            account_type: choice("type"),
            unit: choice("unit"),
            opening_balance: text("opening_balance"),
            balance: choice("balance"),
            account_number: text("account_number"),
            select_open: text("select_open") == "true",
            valid: text("valid") == "true",
        }
    }

    /// The Colour Theme id and Appearance now chosen, read from the colours Global.
    pub fn colour_choice(&mut self) -> (Option<String>, Option<String>) {
        self.cx.read(|cx| {
            let state = theme::colours::colours(cx);
            (
                state.colour_theme().map(str::to_string),
                state.colour_appearance().map(|a| format!("{a:?}")),
            )
        })
    }

    /// The Transactions page's state, read back for assertions.
    pub fn transactions(&mut self) -> TransactionsSnapshot {
        self.read_app(Root::transactions_snapshot)
    }

    /// The status line's hints and right-hand text for the View on show (or the open Dialog's
    /// hints); `None` when there are none.
    pub fn status(&mut self) -> Option<StatusSnapshot> {
        self.read_app(Root::status_snapshot)
    }

    /// The open `?` Help Dialog's page group; `None` while it is not open or the View on show
    /// has no group.
    pub fn help_group(&mut self) -> Option<HelpGroup> {
        self.read_app(Root::help_group)
    }

    /// The status line's hints as the `?` cheat sheet words them, `(action, keys)`; empty when
    /// the line has no page content.
    pub fn status_as_shortcuts(&mut self) -> Vec<(String, String)> {
        self.status()
            .map(|status| {
                status
                    .hints
                    .into_iter()
                    .map(|(keys, action)| (action, keys))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Opens `?` and asserts its page group is headed `heading` and lists every hint the status
    /// line showed before it.
    #[expect(
        clippy::expect_used,
        reason = "test support: a `?` that opens no page group should fail the test loudly"
    )]
    pub fn assert_cheat_sheet_matches_status(&mut self, heading: &str) {
        let legend = self.status_as_shortcuts();
        assert!(!legend.is_empty(), "the page shows a legend");
        self.press("?");
        assert!(self.read(Root::help_open), "`?` opens the Help Dialog");
        let group = self
            .help_group()
            .expect("the View on show has a page group");
        assert_eq!(group.heading, heading);
        for hint in &legend {
            assert!(
                group.keys.contains(hint),
                "{hint:?} is on the status line but not in {:?}",
                group.keys
            );
        }
    }

    /// The Toast layer and its history, read back for assertions.
    pub fn toasts(&mut self) -> ToastsSnapshot {
        self.read(Root::toasts_snapshot)
    }

    /// The Import step's state; `None` while it is not showing.
    pub fn import(&mut self) -> Option<ImportSnapshot> {
        self.read_app(Root::import_snapshot)
    }

    /// The Dashboard's Needs Attention Bill rows.
    pub fn dashboard_bills(&mut self) -> Vec<DashboardBillSnapshot> {
        self.read_app(Root::dashboard_bills_snapshot)
    }

    /// A count of the Dashboard's redraws from now on, wherever the Shell is showing.
    pub fn count_dashboard_redraws(&mut self) -> Rc<Cell<usize>> {
        self.shell
            .update(self.cx, |shell, cx| shell.count_dashboard_redraws(cx))
    }

    /// Queues `notice` as a module Router does from inside a Presenter's `handle`. Nothing shows
    /// until `Root` drains the queue, after the next key or Dialog click.
    pub fn queue_notice(&mut self, notice: lib_toast::Notice) {
        use lib_toast::Notify as _;
        bin_desktop::notices::Queue.notify(notice);
    }

    /// The visible Toasts as (kind, text), oldest first.
    pub fn visible_toasts(&mut self) -> Vec<(String, String)> {
        self.toasts()
            .visible
            .into_iter()
            .map(|toast| (toast.kind, toast.text))
            .collect()
    }

    /// The visible Toasts' text, oldest first.
    pub fn toast_texts(&mut self) -> Vec<String> {
        self.toasts()
            .visible
            .into_iter()
            .map(|toast| toast.text)
            .collect()
    }

    /// Raises a Toast the way a call site would, then settles.
    pub fn raise_toast(&mut self, kind: lib_toast::ToastKind, text: &str) {
        self.shell.update(self.cx, |shell, cx| {
            shell.raise_toast(kind, text);
            cx.notify();
        });
        self.cx.run_until_parked();
    }

    /// Whether an element tagged `debug_selector(selector)` was drawn in the last frame.
    pub fn is_drawn(&mut self, selector: &str) -> bool {
        let key: &'static str = Box::leak(selector.to_string().into_boxed_str());
        self.cx.debug_bounds(key).is_some()
    }

    /// Closes the window as the window manager would (`xdg_toplevel.close`), not through `:exit`,
    /// then lets the `Quit` it asks for run the quit save. Whether the platform closed the window.
    pub fn close_window(&mut self) -> bool {
        let closed = self.cx.simulate_close();
        self.cx.run_until_parked();
        closed
    }

    /// The state file this Shell writes.
    pub fn state_file(&mut self) -> std::path::PathBuf {
        self.read(|shell| shell.state_file().map(std::path::Path::to_path_buf))
            .expect("a Harness's Shell always has a state file")
    }

    /// What the state file holds now, as the next start would read it.
    pub fn persisted(&mut self) -> PersistedState {
        bin_desktop::persistence::load_from(&self.state_file())
    }

    /// Counts each `Quit` the app is asked to quit with from now on. A test platform's `quit` does
    /// nothing, so this listener stands in for `run`'s, which quits; read it after the input.
    pub fn count_quits(&mut self) -> Rc<Cell<usize>> {
        let quits = Rc::new(Cell::new(0));
        let counted = quits.clone();
        self.cx.update(|_, cx| {
            cx.on_action(move |_: &bin_desktop::shell::Quit, cx| {
                counted.set(counted.get() + 1);
                // The quit save the Harness stands in for `run`'s quit still runs.
                cx.propagate();
            });
        });
        quits
    }

    pub fn read<T>(&mut self, f: impl FnOnce(&Root) -> T) -> T {
        self.shell.read_with(self.cx, |shell, _| f(shell))
    }

    /// As [`Self::read`], for the snapshots that read Entities (ADR-0032) and so need the `App`.
    pub fn read_app<T>(&mut self, f: impl FnOnce(&Root, &App) -> T) -> T {
        self.shell.read_with(self.cx, |shell, cx| f(shell, cx))
    }
}

/// A captured log entry, as the capture layer would record it.
pub fn log_entry(
    level: tracing::Level,
    target: &'static str,
    message: &str,
) -> lib_tracing::LogEntry {
    lib_tracing::LogEntry {
        seq: 0,
        time: lib_core::Timestamp::at(Date::ymd(2026, 9, 28), lib_core::TimeOfDay::hms(15, 4, 5)),
        level,
        target: std::borrow::Cow::Borrowed(target),
        message: message.to_string(),
        fields: Vec::new(),
    }
}
