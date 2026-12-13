//! `Shell` — owns terminal lifecycle, the async event loop, and hosts one active `View`
//! (ADR-0013, `docs/adr/0013-shell-view-replaces-breadcrumb-app-screen-nav.md`). Replaces the
//! now-deleted breadcrumb-stack `App` (see the ADR, and Git history for the old code) for the
//! shell chrome and dashboard being rebuilt against `docs/ux/tui-mockups/01-shell/README.md`: a status line,
//! one full-bleed view region, and a keybind hint bar — no breadcrumb, no navigation stack.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use lib_colour_theme::ColourAppearance;
use lib_config::{ConfigValue, ConfigWriter};
use lib_core::Clock;
use lib_core::configuration::KeyBindingConfig;
use lib_database::{Domain, LedgerPorts, Stores, WriteFailure, Writer};
use lib_locale::format::upper;
use lib_prices::presenter::PRICE_CHECK;
use lib_shell::palette::{PaletteCommand, palette_keymap};
use lib_shell::window_size::{MIN_COLUMNS, MIN_ROWS};
use lib_shell::{ClientCommand, WindowSize};
use lib_shell::{
    DialogCommand, NotYetBuiltEvent, NotYetBuiltPresenter, Noun, PaletteEffect, PaletteOutcome,
    PaletteRun, ShellCommand, Verdict,
};
use lib_toast::{Display, Notice, ToastKind, Toasts};
use lib_tracing::{LOG_CAPACITY, LogBuffer};
use lib_viper::dialog::{DialogInput, DialogRouter};
use lib_viper::keymap::{ArgumentValue, Keymap};
use lib_viper::presenter::Presenter as _;
use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Direction, Layout},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use tokio::sync::mpsc;

use crate::assistant::{AssistantsHost, PermissionsHost, ShellClipboard};
use crate::link::{Outside, System};
use crate::{
    colours::Colours,
    event::{Event, EventHandler},
    payee::AliasSource,
    popup::{
        Dim,
        account::{
            AccountPopup, delete::DeleteAccountPopup, edit::EditAccountPopup, new::NewAccountPopup,
        },
        category::{
            CategoryPopup, edit_popup::EditPopup, move_popup::MovePopup, new_popup::NewPopup,
        },
        folder_picker::{self, FolderPickerPopup},
        payee::{
            PayeePopup, delete::DeleteCommit, delete::DeletePayeePopup, edit::EditPayeePopup,
            matches::ComposeCommit, matches::PayeeMatchesPopup, new::NewPayeePopup,
        },
        settings::{
            SettingsPopup,
            colour::{ColourPopup, ColourPreference},
            guard::{BaseUnitGuardPopup, Confirmed},
        },
        tag::{TagPopup, edit::EditTagPopup, new::NewTagPopup},
        toast_history::ToastHistoryPopup,
    },
    tui::Tui,
    units::{UnitsSetup, view::units::UnitsView},
    view::{
        Action, View, ViewId,
        accounts::AccountsView,
        balance_checks::BalanceChecksView,
        budgets::BudgetsView,
        categories::CategoriesView,
        dashboard::DashboardView,
        help::HelpView,
        payees::PayeesView,
        reports::ReportsView,
        settings::{
            BackupCommand, PageCommand, SettingsPage, SettingsView, SyncCommand,
            field::{
                Configuration, LedgerSave, SettingField, SettingsValues, month_from_key, on_off,
                save_ledger_preference,
            },
        },
        tags::TagsView,
        transactions::TransactionsView,
    },
};
use lib_mcp::AssistantHosting;

/// How often an [`Action::Tick`] fires in the absence of input.
const TICK_RATE: Duration = Duration::from_millis(250);

/// The command names the Ledger file messages point to. Command syntax the user types, so passed
/// into the Messages rather than translated.
pub(crate) const OPEN_COMMAND: &str = ":open";
pub(crate) const NEW_COMMAND: &str = ":new";

/// The first key of every `g` chord in `lib_shell::global_keymap`.
const LEADER: &str = "g";

/// What separates one hint item from the next in the footer bar.
const HINT_SEPARATOR: &str = " \u{b7} ";

/// The key the footer spells for `search`. Unlike `command` and `help` it has no entry in the
/// configured bindings, because there is no search surface to bind yet.
const SEARCH_KEY: &str = "/";

/// Owns terminal lifecycle and the single active `View`, and drives the async event loop.
pub struct Shell {
    view: Box<dyn View>,
    should_quit: bool,
    /// Where a view's `init()` (e.g. a background load) reports results back as an
    /// [`Action`].
    action_rx: mpsc::UnboundedReceiver<Action>,
    /// Kept so a view swap (e.g. [`Action::OpenUnits`]) can hand the freshly-hosted view its
    /// own clone, the same way `new()` hands one to the initial Dashboard view.
    action_tx: mpsc::UnboundedSender<Action>,
    /// The command palette (`docs/ux/tui-mockups/08-command-palette/README.md`), on `lib-shell`'s
    /// Presenter (ADR-0065): open while it holds a session. It floats over whatever View is on
    /// screen and takes every key before the View sees them. Its history outlives each opening.
    palette: crate::palette::Presenter,
    /// The palette's own keys and the Dialog keymap it reads the rest through, under
    /// `[keybindings]`.
    palette_keymap: Keymap<PaletteCommand>,
    dialog_keymap: Keymap<DialogCommand>,
    /// The Shell's global keymap under `[keybindings]`, read for the `g` leader's chords.
    global_keymap: Keymap<ShellCommand>,
    /// `lib-shell`'s "not yet built" Dialog, over the View, while a palette Command the TUI hasn't
    /// built and that belongs to no screen shows where it will be.
    not_yet_built: Option<NotYetBuiltPresenter>,
    /// The Category-domain popup (`crate::popup::category`) — `Some` while one is open. Owned
    /// here, even though the tree it acts on lives inside
    /// `CategoriesView`, not here; see `popup::category::move_popup`'s module doc for how it
    /// still reaches it. Mutually exclusive with the palette.
    category_popup: Option<CategoryPopup>,
    /// The Settings-domain popup (`crate::popup::settings`) — `Some` while one is open. Owned
    /// here, mirroring `category_popup`. Mutually exclusive with the palette/
    /// `category_popup`.
    settings_popup: Option<SettingsPopup>,
    /// The Settings page selected on the index, or open, shared with every `SettingsView` this
    /// session opens, so `g s` lands on the index with the page last left selected.
    settings_page: Rc<Cell<SettingsPage>>,
    /// The form values that hold for the session only, shared with every `SettingsView` as
    /// `settings_page` is.
    settings_values: Rc<RefCell<SettingsValues>>,
    /// Writes Display's Configuration rows to the user's `personal-ledger.conf`. A `Shell` built
    /// without one has nowhere to write, so those rows stay read-only.
    config_writer: ConfigWriter,
    /// The device's Price Sources and their API keys, in `personal-ledger.conf`, which each Ledger
    /// opened fetches with and which outlive it (#1855). A `Shell` built without Configuration
    /// reads none and writes none.
    price_sources: lib_prices::SharedPriceSources,
    /// The recent `tracing` events `main` captures, which Settings › Logs shows. A `Shell` built
    /// without one holds an empty buffer nothing feeds.
    logs: LogBuffer,
    /// The browser and clipboard Settings › About's links and Settings › Logs' lines go to.
    outside: Box<dyn Outside>,
    /// Settings › AI assistants' page Presenter and the Dialog open over it, held here for the
    /// session since each `:settings` builds a new Settings View (ADR-0068, ADR-0071).
    assistants: Rc<RefCell<AssistantsHost>>,
    /// Settings › Permissions' page Presenter over the Open Ledger's Assistant Permissions, built
    /// as a Ledger opens and dropped as it closes (#1831).
    permissions: Rc<RefCell<Option<PermissionsHost>>>,
    /// The channel the Assistants' server sends each write tool's call on, awaited beside the
    /// terminal's events (ADR-0074). `None` with no server.
    assistant_writes: Option<lib_mcp::WriteCalls>,
    /// The bound tools the server serves, which run each write call on the Open Ledger's ports
    /// (ADR-0074). `None` until [`Self::with_assistants`] hands them in.
    assistant_tools: Option<Arc<lib_database::AssistantTools>>,
    /// The channel the Assistants' server sends each use on, which the event loop awaits (#1787).
    assistant_uses: Option<lib_mcp::Uses>,
    /// The Account-domain popup (`crate::popup::account`) — `Some` while one is open. Owned
    /// here, mirroring `category_popup`: it acts on `AccountsView`'s own fixture, reached via
    /// `View::account_store`, not on anything `Shell` owns directly. Mutually exclusive with
    /// every other popup field.
    account_popup: Option<AccountPopup>,
    /// The Tag-domain popup (`crate::popup::tag`) — `Some` while one is open. Owned here,
    /// mirroring `account_popup`: it acts on `TagsView`'s own fixture, reached via
    /// `View::tag_store`, not on anything `Shell` owns directly. Mutually exclusive with every
    /// other popup field.
    tag_popup: Option<TagPopup>,
    /// The Payee-domain popup (`crate::popup::payee`) — `Some` while one is open. Owned here,
    /// mirroring `account_popup`/`tag_popup`: it acts on `PayeesView`'s own fixture, reached via
    /// `View::payee_store`, not on anything `Shell` owns directly. Mutually exclusive with
    /// every other popup field.
    payee_popup: Option<PayeePopup>,
    /// `true` after a lone `g` keypress with no completing chord yet — the leader half of the
    /// `g <letter>` jump chords in `docs/ux/tui-mockups/01-shell/README.md`'s "Jumps" table (e.g. `g d`
    /// dashboard). Cleared by the very next key regardless of whether it completed a known
    /// chord, so an aborted chord never leaks into later keypresses.
    pending_leader: bool,
    /// Every view displaced by an `Open*` action, most-recently-displaced last — `Esc` (when
    /// no popup is open) pops one off and makes it active again. Opening Dashboard clears
    /// this entirely rather than pushing onto it (it's the app's one home view); re-opening
    /// the already-active view leaves it untouched (`Shell::open`).
    view_stack: Vec<Box<dyn View>>,
    /// The status-line message, drawn in the hint bar's place: `:{noun} — not yet built` when a
    /// `g`-jump chord lands on a placeholder noun (issue #96), or why a Ledger command did nothing (#871). Cleared at the top of every
    /// subsequent keypress, mirroring `bin-desktop`'s own `status_message` -- "any keypress
    /// clears it, not just a timer".
    status_message: Option<String>,
    /// The truly-global key set's own bindings (`quit`/`back`/`help`/open-command-popup) --
    /// `docs/navigation-design.md`'s "What's actually configurable", read once at startup via
    /// `LedgerConfig::keybindings_config()` (`quit` isn't in this set at all -- see the
    /// doc's own "Quit" section -- so it's the only one of the four still hardcoded).
    /// Per-view/per-domain keys stay hardcoded too, out of scope for this map (#155).
    keybindings: KeyBindingConfig,
    /// The resolved Colour Theme every view and popup draws with, passed into each render
    /// rather than held in a global (ADR-0025).
    colours: Colours,
    /// The Toasts raised this session (`crate::toast` draws them), each stamped with the instant
    /// [`Self::clock`] read it at for the history. Advanced on each tick unless a popup is open.
    toasts: Toasts,
    /// What a Toast is stamped from and its history time read in local time through (ADR-0066).
    clock: Clock,
    /// The session Toast history popup (`crate::popup::toast_history`) — `Some` while open.
    /// Showing Toasts hide and their timers pause behind it. Mutually exclusive with every
    /// other popup field.
    toast_history: Option<ToastHistoryPopup>,
    /// The Data folder picker (`crate::popup::folder_picker`, TUI-064) — `Some` while open, over
    /// whichever View is showing, which it leaves as it was. Opened by `:data` and General's row,
    /// so it needs no `return_to`: closing it is returning.
    folder_picker: Option<FolderPickerPopup>,
    /// The Open Ledger (`docs/ux/tui-mockups/01-shell/README.md`'s 1a). `None` on cold start and
    /// after `:close`, when the Dashboard's place shows the "no Ledger open" note and only `:new`,
    /// `:open`, help and quit run.
    ledger: Option<OpenLedger>,
    /// The configured `file`, which a bare `:open` opens. `None` for a `Shell` built without one.
    ledger_file: Option<PathBuf>,
    /// How each Open Ledger builds its price feed; `None` fetches nothing (ADR-0062).
    price_feeds: Option<crate::price_feed::Feeds>,
    /// The Ledger file the state file remembers for On start (ADR-0051): the Open Ledger's, else
    /// the one remembered at start (kept when it failed to open), `None` after `:close`. Written
    /// into the state file each time it changes, so a crash still reopens it (#1928).
    last_ledger: lib_core::LastLedger,
    /// Where `tui-state.json` lives, `None` for nowhere to save: `main` hands it the platform's, a
    /// test one in a tempdir.
    state_file: Option<PathBuf>,
    /// Whether the terminal hung up or the TUI was asked to end ([`Action::HangUp`]), so `main`
    /// logs an error the gone terminal can't show.
    hung_up: bool,
    /// The View showing as the Shell quit, by the word Start view's `last` reads back (ADR-0053).
    /// `None` until then, and for a View Start view can't name.
    quit_view: Option<&'static str>,
}

/// The Open Ledger: its Ledger file, the Units built on the Stores opened from it, and the writer
/// that saves to it.
struct OpenLedger {
    path: PathBuf,
    /// The Units ports and keymap every Units View is built on, so each one shows the same rows.
    units: UnitsSetup,
    /// The Ledger's ports, which an Assistant's write runs on (ADR-0074).
    ports: LedgerPorts,
    /// The writer's failure reports, polled on each tick: a failed Units write puts the Units back
    /// as stored (ADR-0046). `None` once the writer has gone.
    failures: Option<std::sync::mpsc::Receiver<WriteFailure>>,
    /// Flushed as the Ledger closes, so its last writes land. `None` for Stores opened without a
    /// writer, a test's in-memory ones.
    writer: Option<Writer>,
    /// The Ledger's prices, whose responses are landed on each tick. Dropped with the Ledger, so
    /// in-flight work is dropped without writing (ADR-0062).
    prices: Option<lib_prices::presenter::LedgerPrices>,
    /// What is left until the next scheduled price check, counted down a tick at a time.
    price_check_in: Duration,
}

impl OpenLedger {
    /// The Ledger file's name, as the hint bar and the Toasts name it.
    fn name(&self) -> String {
        file_name(&self.path)
    }
}

impl Shell {
    /// Creates the shell with the placeholder Dashboard as its active view and the default
    /// key bindings, reading now and today from `clock`. Most callers should use
    /// [`Shell::with_keybindings`] instead; this exists so the tests that don't care about
    /// keybinding configuration don't all need to thread one through.
    pub fn new(clock: Clock) -> Self {
        Self::with_keybindings(KeyBindingConfig::default(), clock)
    }

    /// Creates the shell with the placeholder Dashboard as its active view, reading the
    /// truly-global key set from `keybindings` instead of assuming the defaults. `clock` is the
    /// one every Open Ledger, View and Toast reads now and today from: `main` builds the system
    /// one, a test a fixed one (ADR-0066).
    pub fn with_keybindings(keybindings: KeyBindingConfig, clock: Clock) -> Self {
        let (action_tx, action_rx) = mpsc::unbounded_channel();

        let mut view: Box<dyn View> = Box::new(DashboardView::new());
        view.init(action_tx.clone());

        let mut shell = Self {
            view,
            should_quit: false,
            action_rx,
            action_tx,
            palette: crate::palette::presenter(),
            palette_keymap: palette_keymap(&keybindings),
            dialog_keymap: lib_shell::dialog_keymap(&keybindings),
            global_keymap: lib_shell::global_keymap(&keybindings),
            not_yet_built: None,
            category_popup: None,
            settings_popup: None,
            settings_page: Rc::default(),
            settings_values: Rc::default(),
            config_writer: ConfigWriter::default(),
            price_sources: Rc::new(lib_prices_fetch::ConfPriceSourcesFile::default()),
            logs: LogBuffer::new(LOG_CAPACITY),
            outside: Box::new(System),
            assistants: Rc::new(RefCell::new(AssistantsHost::detached(
                clock.clone(),
                &keybindings,
            ))),
            permissions: Rc::default(),
            assistant_writes: None,
            assistant_tools: None,
            assistant_uses: None,
            account_popup: None,
            tag_popup: None,
            payee_popup: None,
            pending_leader: false,
            view_stack: Vec::new(),
            status_message: None,
            colours: Colours::default(),
            toasts: Toasts::default(),
            clock,
            toast_history: None,
            folder_picker: None,
            ledger: None,
            ledger_file: None,
            price_feeds: None,
            last_ledger: lib_core::LastLedger::default(),
            state_file: None,
            hung_up: false,
            quit_view: None,
            keybindings,
        };
        shell.refresh_palette_entries();
        shell
    }

    /// Sets the configured `file`, which a bare `:open` opens.
    pub fn with_ledger_file(mut self, path: impl Into<PathBuf>) -> Self {
        self.ledger_file = Some(path.into());
        self
    }

    /// Keeps the TUI's state in the file at `path` (`main`'s is [`crate::state::state_file_path`]),
    /// or nowhere with `None`, as a Shell built without one: the last Ledger is written there as a
    /// Ledger opens or closes, and the quit saves the View too.
    pub fn with_state_file(mut self, path: Option<PathBuf>) -> Self {
        self.state_file = path;
        self
    }

    /// Starts with a Ledger open on `stores`, named `path`, with no writer to flush: for a test that
    /// needs an Open Ledger but not a Ledger file.
    pub fn with_open_ledger(mut self, path: impl Into<PathBuf>, stores: Stores) -> Self {
        let ledger = self.open_ledger_on(path.into(), stores, None);
        self.ledger_opened(&ledger.path);
        self.ledger = Some(ledger);
        self.refresh_palette_entries();
        self.tell_assistants();
        self
    }

    /// Opens the Ledger file On start names, as `:open <path>` would: the configured `file` if
    /// there is one, else, under Reopen last Ledger, `remembered`, the one open at the last quit.
    /// A file that won't open raises the Error Toast and leaves no Ledger open, and `remembered`
    /// stays remembered, so the next start tries it again.
    pub fn open_on_start(&mut self, remembered: Option<&Path>) {
        // Already in the state file, so only shown, not written again.
        self.last_ledger = lib_core::LastLedger::at_start(remembered.map(Path::to_path_buf));
        self.remember_ledger(false);
        let on_start = self.settings_values.borrow().configuration.on_start;
        if let Some(path) = self
            .last_ledger
            .to_open(on_start, self.ledger_file.as_deref())
        {
            self.open_ledger(Some(path));
        }
    }

    /// The Ledger file the state file remembers for On start: the Open Ledger's, else the one
    /// remembered at start, `None` after `:close`.
    pub fn last_ledger(&self) -> Option<&Path> {
        self.last_ledger.path()
    }

    /// Whether the terminal hung up or the TUI was asked to end.
    pub fn hung_up(&self) -> bool {
        self.hung_up
    }

    /// The Ledger file at `path` is now open, so it is the one On start reopens.
    fn ledger_opened(&mut self, path: &Path) {
        let changed = self.last_ledger.opened(path);
        self.remember_ledger(changed);
    }

    /// Shows the Last Ledger on Settings › General and, when it `changed`, writes it into the
    /// state file now, not only at quit (#1928). A failed write is logged; the quit save tries
    /// again.
    fn remember_ledger(&mut self, changed: bool) {
        self.settings_values.borrow_mut().last_ledger =
            self.last_ledger.path().map(Path::to_path_buf);
        if !changed {
            return;
        }
        if let Err(error) =
            crate::state::remember_ledger(self.state_file.as_deref(), self.last_ledger.path())
        {
            tracing::warn!(%error, "Failed to remember the last Ledger in the TUI's state file");
        }
    }

    /// Lands on the View Start view names, after [`Self::open_on_start`]: `last` reads
    /// `remembered`, the View showing at the last quit. A View that needs a Ledger, with none
    /// open, lands on the Dashboard's no Ledger open note.
    pub fn land_on_start(&mut self, remembered: Option<&str>) {
        let start_view = self
            .settings_values
            .borrow()
            .configuration
            .start_view
            .clone();
        let action = crate::start_view::landing(&start_view, remembered, self.ledger.is_some());
        self.update(action);
    }

    /// The View showing as the Shell quit, by the word Start view's `last` reads, or `None` for one
    /// it can't name.
    pub fn quit_view(&self) -> Option<&'static str> {
        self.quit_view
    }

    /// Whether the Shell has stopped: a quit key or command ran.
    #[doc(hidden)]
    pub fn should_quit(&self) -> bool {
        self.should_quit
    }

    /// Shows `logs`, the buffer `lib_tracing::init` feeds, on Settings › Logs.
    pub fn with_log_buffer(mut self, logs: LogBuffer) -> Self {
        self.logs = logs;
        self
    }

    /// Hosts Settings › AI assistants over `hosting`, whose server `main` runs on its Tokio runtime
    /// over `tools`, which the Shell runs each write through: each Ledger opened or closed from now
    /// on is told to it (ADR-0068), and a token copied goes through the Shell's own copy. Call
    /// [`Self::bring_up_assistants`] once the start-up Ledger is open.
    pub fn with_assistants(
        mut self,
        hosting: AssistantHosting,
        tools: Arc<lib_database::AssistantTools>,
    ) -> Self {
        self.assistant_writes = hosting.take_writes();
        self.assistant_tools = Some(tools);
        self.assistant_uses = hosting.take_used();
        let clipboard = Rc::new(ShellClipboard(self.action_tx.clone()));
        let host = AssistantsHost::new(
            hosting,
            clipboard,
            self.clock.clone(),
            &self.keybindings,
            lib_assistant::presenter::LedgerState::from(self.ledger.is_some()),
        );
        self.assistants = Rc::new(RefCell::new(host));
        self.tell_assistants();
        self
    }

    /// Starts the Assistants' server at launch when `[AI-Assistants] enabled` is on, after the
    /// Ledger On start names is open (ADR-0068). A failure raises an Error Toast.
    pub fn bring_up_assistants(&mut self) {
        self.assistants.borrow_mut().bring_up();
        self.raise_assistant_toasts();
    }

    /// Dates the Last used of the Assistant Permission the Open Ledger gives the Assistant named
    /// `used`, whose request passed the server's bearer check, at most once a day, committing only
    /// when it wrote (ADR-0076). With no Ledger open, or no Permission for the name, nothing is
    /// written: a use never grants one.
    pub fn record_assistant_use(&mut self, used: String) {
        let Some(ledger) = &self.ledger else {
            return;
        };
        let today = self.clock.today();
        let permissions = ledger.ports.assistant_permissions();
        let wrote = lib_assistant::RecordUses { used, today }.run(&mut *permissions.borrow_mut());
        if wrote {
            ledger.ports.commit().commit();
        }
    }

    /// Runs one write tool's call from the Assistants' server on the Open Ledger's stores, as one
    /// input with one commit, and raises its Info Toast naming the Assistant (ADR-0074). The TUI
    /// keeps no History, so its label goes nowhere else (ADR-0075); the Views still drawing
    /// fixtures show the change once they run on `LedgerPorts`.
    pub fn run_assistant_write(&mut self, call: lib_mcp::WriteCall) {
        let Some(tools) = &self.assistant_tools else {
            return;
        };
        let open = self
            .ledger
            .as_ref()
            .map(|ledger| (ledger.path.as_path(), ledger));
        let mut notices: Vec<Notice> = Vec::new();
        call.answer(open, |ledger, tool, arguments, assistant| {
            let answer = tools.write(
                &ledger.ports,
                tool,
                arguments,
                assistant,
                &ledger.path,
                &mut notices,
            );
            ledger.ports.commit().commit();
            answer
        });
        self.land_notices(notices);
    }

    /// Lands the Notices of work that runs outside any page (an Assistant's write, the price
    /// feed, `:new`): a Toast is raised, and a status reaches the status line, since no page
    /// Router is there to turn it into a Toast. The TUI keeps no History, so `Changed` is dropped.
    fn land_notices(&mut self, notices: Vec<Notice>) {
        for notice in notices {
            match notice {
                Notice::Toast(kind, text) => self.raise_toast(kind, text),
                Notice::Status(text) => self.status_message = Some(text),
                Notice::Changed(_) => {}
            }
        }
    }

    /// Tells the Assistants' server and page which Ledger, if any, is open now.
    fn tell_assistants(&self) {
        let path = self.ledger.as_ref().map(|ledger| ledger.path.clone());
        self.assistants.borrow_mut().ledger_opened(path.as_deref());
        let host = self.ledger.as_ref().map(|ledger| {
            let ports = self
                .assistants
                .borrow()
                .permissions_ports(ledger.ports.assistant_permissions(), Some(ledger.name()));
            PermissionsHost::new(ports, ledger.ports.commit(), &self.keybindings)
        });
        *self.permissions.borrow_mut() = host;
    }

    /// Raises the Toasts the Assistants' page Presenters raised since the last call.
    fn raise_assistant_toasts(&mut self) {
        let mut toasts = self.assistants.borrow_mut().take_toasts();
        if let Some(host) = self.permissions.borrow_mut().as_mut() {
            toasts.extend(host.take_toasts());
        }
        for (kind, text) in toasts {
            self.raise_toast(kind, text);
        }
    }

    /// Sends links and copied text to `outside` instead of the real browser and clipboard.
    pub fn with_outside(mut self, outside: impl Outside + 'static) -> Self {
        self.outside = Box::new(outside);
        self
    }

    /// Applies `config`'s `[General]` and `[Display]` values, a device's settings among them (ADR-0053):
    /// Toasts, the Colour Theme and Appearance, the date style and On start. Settings › General
    /// and Display show them and write their rows through `writer` (#904). Call it after
    /// [`Self::with_colours`], whose `Colours` it sets the colour keys on.
    pub fn with_configuration(mut self, config: &lib_config::Config, writer: ConfigWriter) -> Self {
        self.toasts.set_display(Display {
            toasts_on: config.general.toasts(),
        });
        self.colours
            .set_colour_theme(config.display.colour_theme().map(str::to_string));
        self.colours
            .set_colour_appearance(Some(config.display.colour_appearance()));
        let mut values = self.settings_values.borrow_mut();
        values.configuration = Configuration::from_config(config, &writer);
        values.ledger_folder = config.general.data().to_path_buf();
        drop(values);
        self.price_sources = Rc::new(lib_prices_fetch::ConfPriceSourcesFile::over(writer.clone()));
        self.config_writer = writer;
        self
    }

    /// Replaces the default `Colours` with ones built from Configuration.
    pub fn with_colours(mut self, colours: Colours) -> Self {
        self.colours = colours;
        self
    }

    /// Raises a Toast whose Message the caller has already resolved to text.
    pub fn raise_toast(&mut self, kind: ToastKind, text: impl Into<String>) {
        self.toasts.raise(kind, text, self.clock.now());
    }

    /// The Open Ledger on `LedgerPorts` over `stores`, its Units under the key bindings already
    /// set.
    fn open_ledger_on(&self, path: PathBuf, stores: Stores, writer: Option<Writer>) -> OpenLedger {
        // The Shell's Clock, for the Ledger's ports, its price fetching and its Units.
        let clock = self.clock.clone();
        let (mut units, ports, failures) = UnitsSetup::on(
            stores,
            clock.clone(),
            &self.keybindings,
            self.price_sources.clone(),
        );
        // The Units' price fetching, on a feed of this Ledger's own, dropped with it (ADR-0062).
        let feed = self.price_feeds.as_ref().and_then(|feeds| feeds());
        let prices = feed.map(|feed| {
            let prices = lib_prices::presenter::LedgerPrices::open(
                units.ports.clone(),
                units.sources.clone(),
                feed.transport,
                feed.responses,
                clock,
            );
            units.fetching = Some(prices.fetching());
            units.pricing = prices.pricing();
            prices
        });
        OpenLedger {
            path,
            units,
            ports,
            failures: Some(failures),
            writer,
            prices,
            price_check_in: PRICE_CHECK,
        }
    }

    /// Builds every Ledger opened from now on a price feed from `feeds`.
    pub fn with_price_feeds(mut self, feeds: crate::price_feed::Feeds) -> Self {
        self.price_feeds = Some(feeds);
        self
    }

    /// Counts a tick off the minute to the next scheduled price check, and runs it when the minute
    /// is up, whatever View is showing. It only sends requests, so there is nothing to commit:
    /// each round is written as its last response arrives through [`Self::receive_prices`].
    fn check_prices(&mut self) {
        let Some(ledger) = &mut self.ledger else {
            return;
        };
        let Some(prices) = &mut ledger.prices else {
            return;
        };
        ledger.price_check_in = ledger.price_check_in.saturating_sub(TICK_RATE);
        if !ledger.price_check_in.is_zero() {
            return;
        }
        ledger.price_check_in = PRICE_CHECK;
        prices.check();
    }

    /// Lands each price response that has arrived through the Open Ledger's prices as one input,
    /// committing what it wrote and raising its Toasts, then pumps out the calls waiting their
    /// source's call rate or `Retry-After`. A fetched price is never undoable, and the TUI keeps no
    /// History.
    fn receive_prices(&mut self) {
        let Some(ledger) = &mut self.ledger else {
            return;
        };
        let Some(prices) = &mut ledger.prices else {
            return;
        };
        let mut notices: Vec<Notice> = Vec::new();
        // Each response is its own input, so a Unit's backfilled weeks are one commit.
        while prices.land_next(&mut notices) == lib_prices::presenter::Received::Landed {
            ledger.units.commit();
        }
        prices.pump(&mut notices);
        self.land_notices(notices);
    }

    /// `:open`: opens the configured Ledger file (the palette gives no path, so `path` is `None`).
    /// A path with no file there raises the Error Toast without creating one.
    fn open_ledger(&mut self, path: Option<PathBuf>) {
        let Some(path) = path.or_else(|| self.ledger_file.clone()) else {
            self.status_message = Some(crate::msg::tui_status_no_ledger_file(OPEN_COMMAND));
            return;
        };
        if !path.is_file() {
            tracing::warn!(path = %path.display(), "No Ledger file to open");
            let reason = crate::msg::tui_ledger_file_missing();
            self.raise_toast(
                ToastKind::Error,
                lib_locale::msg::toast_ledger_open_failed(&file_name(&path), &reason),
            );
            return;
        }
        if let Some(name) = self.open_ledger_file(path) {
            self.raise_toast(
                ToastKind::Success,
                lib_locale::msg::toast_ledger_opened(&name),
            );
        }
    }

    /// `:new`: creates a Ledger file at `path`, the configured Ledger file when none is given, with what every new Ledger starts with, the
    /// Locale's Currency as its base Unit (ADR-0054), the file name as its name, no Owner and the
    /// Locale's Financial year start (ADR-0061), asking nothing (#758), and opens it. A
    /// path that already exists is refused on the status line, and nothing is written to it; a
    /// create that fails raises its Error Toast.
    fn new_ledger(&mut self, path: Option<PathBuf>) {
        let Some(path) = path.or_else(|| self.ledger_file.clone()) else {
            self.status_message = Some(crate::msg::tui_status_new_needs_path(NEW_COMMAND));
            return;
        };
        if path.exists() {
            self.status_message = Some(crate::msg::tui_status_ledger_file_exists(
                &path.display().to_string(),
                OPEN_COMMAND,
            ));
            return;
        }
        let mut notices = Vec::new();
        let created = lib_ledger_creation::interactor::CreateLedger {
            path: path.clone(),
            base_unit: lib_ledger_creation::interactor::base_unit_for(
                lib_locale::locale().currency(),
                self.clock.today(),
            ),
            personal: lib_locale::msg::institution_personal(),
            name: lib_ledger_creation::interactor::name_for(&path),
            owner: None,
            financial_year_start: lib_locale::locale().financial_year_start(),
        }
        .run(
            &mut lib_database::LedgerCreationAdapter::new(),
            &mut notices,
        );
        self.land_notices(notices);
        if created.is_err() {
            return;
        }
        if let Some(name) = self.open_ledger_file(path) {
            self.raise_toast(
                ToastKind::Success,
                lib_locale::msg::toast_ledger_created(&name),
            );
        }
    }

    /// Opens the Ledger file at `path`, migrating it if need be, in place of the Open Ledger, and
    /// lands on the Dashboard. Returns the file's name, or `None` once the Error Toast
    /// is raised for a file that won't open, which leaves the Open Ledger as it was.
    fn open_ledger_file(&mut self, path: PathBuf) -> Option<String> {
        let name = file_name(&path);
        // The Open Ledger's writes land first, so reopening its own file reads them back.
        self.flush_ledger();
        match lib_database::open_storage(&path) {
            Ok(storage) => {
                let writer = storage.writer.clone();
                let ledger = self.open_ledger_on(path, Stores::from(storage), Some(writer));
                // The palette's entries are set once, below, once the new Ledger is in place.
                self.end_ledger();
                tracing::info!(path = %ledger.path.display(), "Opened the Ledger file");
                self.ledger_opened(&ledger.path);
                self.ledger = Some(ledger);
                self.refresh_palette_entries();
                self.tell_assistants();
                Some(name)
            }
            Err(error) => {
                tracing::error!(%error, path = %path.display(), "Failed to open the Ledger file");
                // The error's own text is for the log, never spliced into a Message.
                let reason = match error {
                    lib_database::Error::LedgerOutOfDate(_) => {
                        crate::msg::tui_ledger_file_out_of_date()
                    }
                    lib_database::Error::IncompleteLedger => {
                        crate::msg::tui_ledger_file_incomplete()
                    }
                    _ => crate::msg::tui_ledger_file_unreadable(),
                };
                self.raise_toast(
                    ToastKind::Error,
                    lib_locale::msg::toast_ledger_open_failed(&name, &reason),
                );
                None
            }
        }
    }

    /// Returns to the Dashboard, closing every view that shows the Open Ledger, then flushes the
    /// Ledger's writes and drops it, so its last writes land and no Ledger is open. A write that
    /// failed since the last tick raises the Error Toast; on quit the log is all that reports it.
    fn close_ledger(&mut self) {
        self.end_ledger();
        self.refresh_palette_entries();
    }

    /// Closes the Open Ledger as `close_ledger` does, but leaves the palette's entries to the
    /// caller, which sets them once the next Ledger is in place (`open_ledger_file`).
    fn end_ledger(&mut self) {
        self.view_stack.clear();
        self.open(DashboardView::new());
        self.flush_ledger();
        if let Some(ledger) = self.ledger.take() {
            self.report_last_failed_writes(&ledger);
            tracing::info!(path = %ledger.path.display(), "Closed the Ledger file");
        }
        self.tell_assistants();
    }

    /// Raises one Error Toast if any write the closing `ledger` sent failed after the last tick
    /// polled its failures. Nothing is rolled back: the Ledger is about to be dropped, so all
    /// that's left is to say its last change wasn't saved.
    fn report_last_failed_writes(&mut self, ledger: &OpenLedger) {
        let Some(failures) = &ledger.failures else {
            return;
        };
        let mut failed = false;
        for failure in failures.try_iter() {
            tracing::error!(
                error = %failure.error,
                domains = ?failure.domains,
                path = %ledger.path.display(),
                "A write failed as the Ledger closed"
            );
            failed = true;
        }
        if failed {
            self.raise_toast(
                ToastKind::Error,
                crate::msg::tui_toast_write_failed_on_close(&ledger.name()),
            );
        }
    }

    /// Blocks until every write the Open Ledger has sent has landed or failed.
    fn flush_ledger(&self) {
        if let Some(writer) = self
            .ledger
            .as_ref()
            .and_then(|ledger| ledger.writer.as_ref())
            && let Err(error) = writer.flush()
        {
            tracing::error!(%error, "Failed to flush the Ledger's last writes");
        }
    }

    /// Puts the Units back as stored for each failed write that names them, and raises an error
    /// Toast saying so. If they can't be read back either, the rows in memory stand and the Toast
    /// says they aren't saved. The Units View redraws from the ports on the next frame.
    fn roll_back_failed_writes(&mut self) {
        let Some(ledger) = &mut self.ledger else {
            return;
        };
        let Some(failures) = &ledger.failures else {
            return;
        };
        let mut failed = Vec::new();
        loop {
            match failures.try_recv() {
                Ok(failure) => failed.push(failure),
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    ledger.failures = None;
                    break;
                }
            }
        }
        let stores = ledger.units.stores.clone();
        // Units is the only domain an adapter saves so far; later ones join here.
        for failure in failed {
            if !failure.domains.contains(&Domain::Units) {
                continue;
            }
            tracing::warn!(error = %failure.error, "A Units write failed; reloading the Units");
            let text = match stores.reload(Domain::Units) {
                Ok(()) => crate::msg::tui_toast_write_failed_units(),
                Err(error) => {
                    tracing::error!(%error, "Failed to reload the Units after a failed write");
                    crate::msg::tui_toast_write_failed_units_unsaved()
                }
            };
            self.raise_toast(ToastKind::Error, text);
        }
    }

    /// Whether any popup is open: the view behind is inert and Toast timers pause.
    fn popup_open(&self) -> bool {
        self.palette.is_open()
            || self.not_yet_built.is_some()
            || self.view.dialog_open()
            || self.view.popup_open()
            || self.category_popup.is_some()
            || self.settings_popup.is_some()
            || self.account_popup.is_some()
            || self.tag_popup.is_some()
            || self.payee_popup.is_some()
            || self.toast_history.is_some()
            || self.folder_picker.is_some()
    }

    /// Runs the shell until the user quits, then closes the Open Ledger.
    pub async fn run(&mut self) -> crate::Result<()> {
        let ran = self.event_loop().await;
        self.quit();
        ran
    }

    /// The quit: closes the Open Ledger, so its last writes land before the writer's thread dies
    /// with the process, then saves the View showing for Start view and the last Ledger for On
    /// start to the state file, from the one value the Ledger's opening and closing kept. `run`
    /// calls it however the event loop ended, a hang-up or an error included; a test calls it in
    /// place of `run`. A write that failed since the last tick is reported in the log alone.
    #[doc(hidden)]
    pub fn quit(&mut self) {
        self.quit_view = crate::start_view::noun(self.view.id());
        self.close_ledger();
        // Cancels the Assistants' server, giving in-flight responses its grace (ADR-0068).
        self.assistants.borrow().stop();
        let state = crate::state::TuiState {
            last_ledger: self.last_ledger.path().map(Path::to_path_buf),
            last_view: self.quit_view.map(str::to_string),
        };
        if let Err(error) = crate::state::save(self.state_file.as_deref(), &state) {
            tracing::error!(%error, "Failed to save the TUI's state at quit");
        }
    }

    /// Sends [`Action::HangUp`] through the Shell's action channel, as the event loop's signal
    /// listener does on `SIGHUP` or `SIGTERM`.
    #[doc(hidden)]
    pub fn hang_up(&self) {
        // The receiver is the Shell's own, so this fails only on a bug; the quit then never runs,
        // which the log must say.
        if let Err(error) = self.action_tx.send(Action::HangUp) {
            tracing::error!(%error, "The hang-up couldn't reach the Shell; it won't quit cleanly");
        }
    }

    /// Runs every Action waiting on the Shell's action channel, as the event loop takes them, for
    /// a test that sent one without a terminal.
    #[doc(hidden)]
    pub fn handle_pending_actions(&mut self) {
        while let Ok(action) = self.action_rx.try_recv() {
            self.update(action);
        }
    }

    async fn event_loop(&mut self) -> crate::Result<()> {
        let mut tui = Tui::new()?;
        let mut events = EventHandler::new(TICK_RATE);
        let mut hang_ups = HangUps::listen();

        tui.draw(|frame| self.draw(frame))?;

        loop {
            let action = tokio::select! {
                event = events.next() => match event {
                    // A resize can reveal rows the terminal emulator never had ratatui-drawn
                    // content in; fit and clear, then redraw at once rather than wait a tick.
                    Some(Event::Resize) => {
                        tui.resize()?;
                        tui.draw(|frame| self.draw(frame))?;
                        continue;
                    }
                    Some(event) => match self.map_event(event) {
                        Some(action) => action,
                        None => continue,
                    },
                    None => continue,
                },
                () = hang_ups.next() => {
                    // Noted now, not when the Action is taken: a draw on the gone terminal can end
                    // the loop first, and `main` must still log that error rather than show it.
                    self.hung_up = true;
                    // Through the action channel, as every other quit reaches `update`.
                    self.hang_up();
                    continue;
                }
                Some(action) = self.action_rx.recv() => action,
                Some(call) = next_write(self.assistant_writes.as_mut()) => {
                    self.run_assistant_write(call);
                    tui.draw(|frame| self.draw(frame))?;
                    continue;
                }
                Some(used) = next_use(&mut self.assistant_uses) => {
                    self.record_assistant_use(used);
                    continue;
                }
            };
            self.update(action);
            if self.should_quit {
                break;
            }
            tui.draw(|frame| self.draw(frame))?;
        }

        Ok(())
    }

    /// Feeds one terminal event through the same translation and update `run` uses, so a test
    /// can drive the shell without a terminal. `Event::Resize` is handled by `run` alone.
    pub fn handle_event(&mut self, event: Event) {
        if let Some(action) = self.map_event(event) {
            self.update(action);
        }
    }

    /// Translates a raw terminal event into an [`Action`]. Precedence: `Ctrl+C` always quits,
    /// even mid-chord; then, while the palette, a unit form, the Category popup, or a
    /// settings popup is open, it takes every other key over the active view (per §3a, the view
    /// behind it is inert while it's up); then a pending `g` leader consumes the very next key
    /// as its chord
    /// completion (or aborts
    /// silently if it doesn't complete one); otherwise the configured `open_command_popup`
    /// binding (`self.keybindings`, `:` by default per `docs/navigation-design.md`) opens the
    /// palette, the configured `help`
    /// binding (`?` by default) opens the placeholder Help view, the configured `back` binding
    /// (`Esc` by default) pops the view-navigation stack ([`Action::PopView`]), `Q` (shift)
    /// quits, `q` (lowercase) also quits via its own [`Action::GracefulQuit`], a lone `g` arms
    /// the leader, and anything left falls to the active view's own `handle_key`. A view with a
    /// Dialog open (the Units View's) takes every key but `Ctrl+C`, as a popup does. `quit`, unlike the other
    /// three, is deliberately not part of `self.keybindings` at all (`docs/navigation-design.md`'s own
    /// "Quit" section) — `Ctrl+C`/`Q`/`q` stay hardcoded. `Event::Resize` never reaches here —
    /// `run` intercepts it directly to clear the terminal, since that's a `Tui`-level concern
    /// with no `Action` of its own.
    fn map_event(&mut self, event: Event) -> Option<Action> {
        match event {
            Event::Tick => Some(Action::Tick),
            Event::Key(key) => {
                // Any keypress clears a status-line message, not just a timer -- mirrors
                // `bin-desktop`'s own `status_message` precedent. Below, landing on a
                // still-placeholder noun sets it fresh within this same keypress.
                self.status_message = None;
                if is_hard_quit(key) {
                    return Some(Action::Quit);
                }
                if self.palette.is_open() {
                    return self.palette_key(key);
                }
                if let Some(dialog) = self.not_yet_built.as_mut() {
                    return not_yet_built_key(dialog, key, &self.dialog_keymap).then(|| {
                        self.not_yet_built = None;
                        Action::NoOp
                    });
                }
                if self.view.dialog_open() || self.view.popup_open() {
                    return self.view.handle_key(key);
                }
                if self.category_popup.is_some() {
                    return self.map_category_popup_key(key);
                }
                if let Some(SettingsPopup::Colour(_)) = self.settings_popup {
                    return map_colour_popup_key(key);
                }
                if self.settings_popup.is_some() {
                    return map_settings_popup_key(key);
                }
                if self.account_popup.is_some() {
                    return self.map_account_popup_key(key);
                }
                if self.tag_popup.is_some() {
                    return self.map_tag_popup_key(key);
                }
                if self.payee_popup.is_some() {
                    return self.map_payee_popup_key(key);
                }
                if self.toast_history.is_some() {
                    return map_toast_history_key(key);
                }
                if self.folder_picker.is_some() {
                    return Some(Action::FolderPickerKey(key));
                }
                if self.pending_leader {
                    self.pending_leader = false;
                    return self.leader_chord(key);
                }
                match self.global_key(key) {
                    Some(GlobalKey::Action(action)) => Some(action),
                    Some(GlobalKey::ArmLeader) => {
                        self.pending_leader = true;
                        None
                    }
                    None => self
                        .blocked_module_key(key)
                        .or_else(|| self.view.handle_key(key)),
                }
            }
            Event::Resize => None,
        }
    }

    /// The Action for a module key on the active View whose Command can't run now, by the
    /// palette's verdict for it with the key's binding: what [`Self::run_effect`] makes of it, so
    /// the key and Enter on its row agree. `None` for any other key, which the View handles.
    fn blocked_module_key(&mut self, key: KeyEvent) -> Option<Action> {
        let (page, binding) = self.view.module_binding(key)?;
        self.unavailable(self.palette.module_key_verdict(page, &binding))
    }

    /// What `key` after the `g` leader runs, through `lib_shell::global_keymap`'s `g` chords, as
    /// the Desktop reads them: a jump, or `g g`'s move to the first row. A key that completes no
    /// chord does nothing.
    fn leader_chord(&mut self, key: KeyEvent) -> Option<Action> {
        let chord = format!("{LEADER} {}", crate::keys::chord(key)?);
        let keymap = &self.global_keymap;
        match keymap.event(&chord)? {
            ShellCommand::Move(lib_list_cursor::Step::First) => self
                .view
                .handle_key(KeyEvent::new(KeyCode::Home, KeyModifiers::NONE)),
            command => {
                let effect = PaletteEffect::Shell(command);
                let verdict = self.palette.verdict(&effect, None);
                self.run_effect(effect, &[], verdict)
            }
        }
    }

    /// What the Shell's global keys make of `key` in NORMAL mode, ahead of the active view, or
    /// `None` to leave it to the view. NORMAL mode only: every popup returned earlier, so a sticky
    /// Error can't vanish on a key meant for a form, and `dismiss_toasts` isn't `Esc`, which pops
    /// the view stack. A VIPER module's default chord must not be one of these
    /// (`docs/development/viper-architecture.md`, Input).
    fn global_key(&self, key: KeyEvent) -> Option<GlobalKey> {
        let action = if self.matches_binding(key, "dismiss_toasts", "ctrl+l") {
            Action::DismissAllToasts
        } else if self
            .keybindings
            .key_for("toast_history")
            .is_some_and(|spec| key_binding_matches(key, spec))
        {
            // Unbound by default: the `toasts` command opens the history.
            Action::OpenToastHistory
        } else if self.is_open_command_popup(key) {
            Action::OpenCommandPopup
        } else if self.is_open_help(key) {
            Action::OpenHelp
        } else if self.is_back(key) {
            Action::PopView
        } else if is_quit(key) {
            Action::Quit
        } else if is_graceful_quit(key) {
            Action::GracefulQuit
        } else if crate::keys::chord(key).as_deref() == Some(LEADER)
            && self.global_keymap.is_prefix(LEADER)
        {
            return Some(GlobalKey::ArmLeader);
        } else {
            return None;
        };
        Some(GlobalKey::Action(action))
    }

    /// Offers `key` to the open palette: its chord through the palette's and the Dialog keymap,
    /// else typed into its input. A Command chosen runs ([`Shell::palette_action`]).
    fn palette_key(&mut self, key: KeyEvent) -> Option<Action> {
        let outcome = crate::keys::chord(key)
            .map(|chord| {
                self.palette
                    .key(&chord, &self.palette_keymap, &self.dialog_keymap)
            })
            .filter(|outcome| !matches!(outcome, PaletteOutcome::Ignored))
            .or_else(|| crate::keys::edited(key).map(|edit| self.palette.edit(edit)))?;
        match outcome {
            PaletteOutcome::Run(run) => self.palette_action(run),
            PaletteOutcome::Changed | PaletteOutcome::Closed => Some(Action::NoOp),
            PaletteOutcome::Ignored => None,
        }
    }

    /// Sets the palette's listings and its records as the Ledger is now: as the Shell starts and
    /// as a Ledger opens or closes, so opening the palette sets nothing.
    fn refresh_palette_entries(&mut self) {
        let listings = crate::palette::listings(&self.keybindings);
        self.palette.set_listings(&listings, self.ledger.is_some());
        self.palette.set_records(
            self.ledger
                .as_ref()
                .map(|ledger| ledger.units.records.clone()),
        );
    }

    /// What running the palette's chosen Command does: what its key does, and a module Command's
    /// Arguments handed to its keymap.
    fn palette_action(&mut self, run: PaletteRun<crate::palette::Effect>) -> Option<Action> {
        self.run_effect(run.effect, &run.arguments, run.verdict)
    }

    /// What a Command does, by its key or the palette: the global keymap's event, or a module
    /// keymap's event on its page. `verdict` is the palette's for the effect (its key's, or the
    /// run's), the one answer for keys and runs: a run acts only on the verdict it is given. One the
    /// TUI hasn't built sends nothing and shows where it will be, its screen's placeholder View or
    /// the "not yet built" Dialog over this one; one needing a Ledger with none open says so.
    fn run_effect(
        &mut self,
        effect: crate::palette::Effect,
        arguments: &[ArgumentValue],
        verdict: Verdict,
    ) -> Option<Action> {
        if verdict != Verdict::Run {
            return self.unavailable(verdict);
        }
        match run_table(&effect, arguments, &self.keybindings) {
            TuiRun::Action(action) => Some(action),
            TuiRun::NotBuilt | TuiRun::Kept => None,
        }
    }

    /// What an Unavailable Command does, by its `verdict`: refused with no Ledger open, its
    /// screen's placeholder, or the "not yet built" Dialog. `None` for [`Verdict::Run`], which the
    /// caller runs.
    fn unavailable(&mut self, verdict: Verdict) -> Option<Action> {
        match verdict {
            Verdict::Run => None,
            Verdict::Refuse => Some(Action::NoLedgerOpen),
            Verdict::Placeholder(noun) => placeholder_view(noun).or(Some(Action::NoOp)),
            Verdict::NotYetBuilt { title } => {
                self.not_yet_built = Some(NotYetBuiltPresenter::open(&title));
                Some(Action::NoOp)
            }
        }
    }

    /// Whether `key` matches the configured `back` binding (`Esc` by default) -- pops the
    /// view-navigation stack ([`Action::PopView`]).
    fn is_back(&self, key: KeyEvent) -> bool {
        self.matches_binding(key, "back", "esc")
    }

    /// Whether `key` matches the configured `help` binding (`?` by default) -- opens the
    /// placeholder Help view.
    fn is_open_help(&self, key: KeyEvent) -> bool {
        self.matches_binding(key, "help", "?")
    }

    /// Whether `key` matches the configured `open_command_popup` binding (bare `:` by
    /// default, per `docs/navigation-design.md`) -- opens the palette. Only consulted while it
    /// isn't already open; while it is, `palette_key` hands every key to the palette instead,
    /// deliberately *not* re-checking this binding (a bare, printable default key must still be
    /// typeable as ordinary input once the palette has focus).
    fn is_open_command_popup(&self, key: KeyEvent) -> bool {
        self.matches_binding(key, "open_command_popup", ":")
    }

    /// The key spec configured for `command`, or `default_spec` if the config layer has no entry
    /// for it -- the display half of [`Shell::matches_binding`], so a hint always names the key
    /// that actually works.
    fn key_token<'a>(&'a self, command: &str, default_spec: &'a str) -> &'a str {
        self.keybindings.key_for(command).unwrap_or(default_spec)
    }

    /// The footer's resting hint items, each a key token and its label Message, in the order the
    /// bar shows them.
    fn footer_hints(&self) -> Vec<(&str, String)> {
        let mut hints = vec![(
            self.key_token("open_command_popup", ":"),
            crate::msg::tui_hint_command(),
        )];
        // Nothing to search with no Ledger open, so 1a's hints are only `: command · ? help`.
        if self.ledger.is_some() {
            hints.push((SEARCH_KEY, crate::msg::tui_hint_search()));
        }
        hints.push((self.key_token("help", "?"), crate::msg::tui_hint_help()));
        hints
    }

    /// Matches `key` against `command`'s configured key spec, falling back to `default_spec`
    /// if `command` isn't present in `self.keybindings` at all -- shouldn't happen in practice
    /// (`KeyBindingConfig::default_config_values` always seeds every truly-global command), but
    /// keeps this identical to the hardcoded default it replaces even if a future config layer
    /// ever strips a key out entirely rather than just overriding it.
    fn matches_binding(&self, key: KeyEvent, command: &str, default_spec: &str) -> bool {
        let spec = self.keybindings.key_for(command).unwrap_or(default_spec);
        key_binding_matches(key, spec)
    }

    /// Routes a key while a Category popup is open, resolving it into a concrete `Action`
    /// right here against the active view's `CategoryStore` (`View::category_store`) rather
    /// than carrying raw typed text any further — see `popup::category::move_popup`'s module
    /// doc for why. `Esc` closes either popup; otherwise the two have different field sets, so
    /// each gets its own arm. A create/move that doesn't yet validate resolves to `None` (a
    /// no-op) rather than a doomed `Action`.
    fn map_category_popup_key(&self, key: KeyEvent) -> Option<Action> {
        let store = self.view.category_store()?;
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);

        match &self.category_popup {
            Some(CategoryPopup::Move(popup)) => match key.code {
                KeyCode::Esc => Some(Action::CloseCategoryPopup),
                KeyCode::Backspace => Some(Action::CategoryMovePopupBackspace),
                KeyCode::Tab => Some(Action::CategoryMovePopupTab),
                KeyCode::Char('n') if ctrl => popup
                    .creatable(store)
                    .map(|(parent, name)| Action::CreateCategoryChild { parent, name }),
                KeyCode::Char('s') if ctrl => popup
                    .resolved_parent(store)
                    .filter(|new_parent| {
                        store.validate_move(popup.moving_id(), *new_parent).is_ok()
                    })
                    .map(|new_parent| Action::MoveCategory {
                        id: popup.moving_id(),
                        new_parent,
                    }),
                KeyCode::Char(c) if !ctrl => Some(Action::CategoryMovePopupInput(c)),
                _ => None,
            },
            Some(CategoryPopup::New(popup)) => match key.code {
                KeyCode::Esc => Some(Action::CloseCategoryPopup),
                KeyCode::Backspace => Some(Action::CategoryNewPopupBackspace),
                KeyCode::Tab => Some(Action::CategoryNewPopupTab),
                KeyCode::Char('s') if ctrl => {
                    popup
                        .create_fields(store)
                        .map(|(parent, name, note, active)| Action::CreateCategory {
                            parent,
                            name,
                            note,
                            active,
                            close_after: true,
                        })
                }
                KeyCode::Char('a') if ctrl => {
                    popup
                        .create_fields(store)
                        .map(|(parent, name, note, active)| Action::CreateCategory {
                            parent,
                            name,
                            note,
                            active,
                            close_after: false,
                        })
                }
                KeyCode::Char(c) if !ctrl => Some(Action::CategoryNewPopupInput(c)),
                _ => None,
            },
            Some(CategoryPopup::Edit(popup)) => match key.code {
                KeyCode::Esc => Some(Action::CloseCategoryPopup),
                KeyCode::Backspace => Some(Action::CategoryEditPopupBackspace),
                KeyCode::Tab => Some(Action::CategoryEditPopupTab),
                KeyCode::Char('s') if ctrl => {
                    popup.save_fields(store).map(|(id, name, note, active)| {
                        Action::UpdateCategory {
                            id,
                            name,
                            note,
                            active,
                        }
                    })
                }
                KeyCode::Char('a') if ctrl => {
                    popup.archive_fields(store).map(|(id, name, note, active)| {
                        Action::UpdateCategory {
                            id,
                            name,
                            note,
                            active,
                        }
                    })
                }
                // `X` (no `Ctrl`, matching the handoff's own bare key) — merge sample.
                KeyCode::Char('X') if !ctrl => Some(Action::CategoryMerge),
                KeyCode::Char(c) if !ctrl => Some(Action::CategoryEditPopupInput(c)),
                _ => None,
            },
            None => None,
        }
    }

    /// Routes a key while the Account popup is open, resolving it into a concrete `Action`
    /// right here against the active view's `AccountStore` (`View::account_store`) — mirrors
    /// `map_category_popup_key`. A create that doesn't yet validate resolves to `None` (a
    /// no-op) rather than a doomed `Action`.
    fn map_account_popup_key(&self, key: KeyEvent) -> Option<Action> {
        let store = self.view.account_store()?;
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);

        match &self.account_popup {
            Some(AccountPopup::New(popup)) => match key.code {
                KeyCode::Esc => Some(Action::CloseAccountPopup),
                KeyCode::Backspace => Some(Action::AccountNewPopupBackspace),
                KeyCode::Tab => Some(Action::AccountNewPopupTab),
                KeyCode::Char('h') if !ctrl && popup.type_field_focused() => {
                    Some(Action::AccountNewPopupTypeLeft)
                }
                KeyCode::Char('l') if !ctrl && popup.type_field_focused() => {
                    Some(Action::AccountNewPopupTypeRight)
                }
                KeyCode::Char('s') if ctrl => popup.create_fields(store).map(
                    |(name, account_type, unit, starting_balance, active)| Action::CreateAccount {
                        name,
                        account_type: account_type.as_str().to_string(),
                        unit_code: unit.code,
                        unit_decimal_places: unit.decimal_places,
                        starting_balance,
                        active,
                        close_after: true,
                    },
                ),
                KeyCode::Char('a') if ctrl => popup.create_fields(store).map(
                    |(name, account_type, unit, starting_balance, active)| Action::CreateAccount {
                        name,
                        account_type: account_type.as_str().to_string(),
                        unit_code: unit.code,
                        unit_decimal_places: unit.decimal_places,
                        starting_balance,
                        active,
                        close_after: false,
                    },
                ),
                KeyCode::Char(c) if !ctrl => Some(Action::AccountNewPopupInput(c)),
                _ => None,
            },
            Some(AccountPopup::Edit(popup)) => match key.code {
                KeyCode::Esc => Some(Action::CloseAccountPopup),
                KeyCode::Backspace => Some(Action::AccountEditPopupBackspace),
                KeyCode::Tab => Some(Action::AccountEditPopupTab),
                KeyCode::Char('h') if !ctrl && popup.type_field_focused() => {
                    Some(Action::AccountEditPopupTypeLeft)
                }
                KeyCode::Char('l') if !ctrl && popup.type_field_focused() => {
                    Some(Action::AccountEditPopupTypeRight)
                }
                KeyCode::Char('s') if ctrl => {
                    popup.save_fields().map(|(id, name, account_type, active)| {
                        Action::UpdateAccount {
                            id,
                            name,
                            account_type: account_type.as_str().to_string(),
                            active,
                        }
                    })
                }
                KeyCode::Char('a') if ctrl => {
                    popup
                        .deactivate_fields()
                        .map(|(id, name, account_type, active)| Action::UpdateAccount {
                            id,
                            name,
                            account_type: account_type.as_str().to_string(),
                            active,
                        })
                }
                KeyCode::Char('d') if ctrl => {
                    Some(Action::OpenAccountDeletePopup(popup.editing_id()))
                }
                KeyCode::Char(c) if !ctrl => Some(Action::AccountEditPopupInput(c)),
                _ => None,
            },
            Some(AccountPopup::Delete(popup)) => match key.code {
                KeyCode::Esc => Some(Action::CloseAccountPopup),
                KeyCode::Backspace => Some(Action::AccountDeletePopupBackspace),
                KeyCode::Tab => Some(Action::AccountDeletePopupTab),
                KeyCode::Char('s') if ctrl => popup
                    .delete_fields(store)
                    .map(|(id, target)| Action::DeleteAccount { id, target }),
                KeyCode::Char('a') if ctrl => {
                    popup
                        .deactivate_fields(store)
                        .map(|(id, name, account_type, active)| Action::UpdateAccount {
                            id,
                            name,
                            account_type: account_type.as_str().to_string(),
                            active,
                        })
                }
                KeyCode::Char(c) if !ctrl => Some(Action::AccountDeletePopupInput(c)),
                _ => None,
            },
            None => None,
        }
    }

    /// Routes a key while the Tag popup is open, resolving it into a concrete `Action` right
    /// here against the active view's `TagStore` (`View::tag_store`) — mirrors
    /// `map_account_popup_key`. A create that doesn't yet validate resolves to `None` (a
    /// no-op) rather than a doomed `Action`.
    fn map_tag_popup_key(&self, key: KeyEvent) -> Option<Action> {
        let store = self.view.tag_store()?;
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);

        match &self.tag_popup {
            Some(TagPopup::New(popup)) => match key.code {
                KeyCode::Esc => Some(Action::CloseTagPopup),
                KeyCode::Backspace => Some(Action::TagNewPopupBackspace),
                KeyCode::Tab => Some(Action::TagNewPopupTab),
                KeyCode::Char('s') if ctrl => {
                    popup
                        .create_fields(store)
                        .map(|(name, color, active)| Action::CreateTag {
                            name,
                            color,
                            active,
                            close_after: true,
                        })
                }
                KeyCode::Char('a') if ctrl => {
                    popup
                        .create_fields(store)
                        .map(|(name, color, active)| Action::CreateTag {
                            name,
                            color,
                            active,
                            close_after: false,
                        })
                }
                KeyCode::Char(c) if !ctrl => Some(Action::TagNewPopupInput(c)),
                _ => None,
            },
            Some(TagPopup::Edit(popup)) => match key.code {
                KeyCode::Esc => Some(Action::CloseTagPopup),
                KeyCode::Backspace => Some(Action::TagEditPopupBackspace),
                KeyCode::Tab => Some(Action::TagEditPopupTab),
                KeyCode::Char('s') if ctrl => {
                    popup
                        .save_fields(store)
                        .map(|(id, name, color, active)| Action::UpdateTag {
                            id,
                            name,
                            color,
                            active,
                        })
                }
                KeyCode::Char('a') if ctrl => {
                    popup
                        .deactivate_fields(store)
                        .map(|(id, name, color, active)| Action::UpdateTag {
                            id,
                            name,
                            color,
                            active,
                        })
                }
                KeyCode::Char(c) if !ctrl => Some(Action::TagEditPopupInput(c)),
                _ => None,
            },
            None => None,
        }
    }

    /// Routes a key while the Payee popup is open, resolving it into a concrete `Action` right
    /// here against the active view's `PayeeStore` (`View::payee_store`) — mirrors
    /// `map_account_popup_key`/`map_tag_popup_key`. A create that doesn't yet validate resolves
    /// to `None` (a no-op) rather than a doomed `Action`.
    fn map_payee_popup_key(&self, key: KeyEvent) -> Option<Action> {
        let store = self.view.payee_store()?;
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);

        match &self.payee_popup {
            Some(PayeePopup::New(popup)) => match key.code {
                KeyCode::Esc => Some(Action::ClosePayeePopup),
                KeyCode::Backspace => Some(Action::PayeeNewPopupBackspace),
                KeyCode::Tab => Some(Action::PayeeNewPopupTab),
                KeyCode::Char('s') if ctrl => popup.create_fields(store).map(
                    |(name, website, icon_url, icon_derived, default_category_path, active)| {
                        Action::CreatePayee {
                            name,
                            website,
                            icon_url,
                            icon_derived,
                            default_category_path,
                            active,
                            close_after: true,
                        }
                    },
                ),
                KeyCode::Char('a') if ctrl => popup.create_fields(store).map(
                    |(name, website, icon_url, icon_derived, default_category_path, active)| {
                        Action::CreatePayee {
                            name,
                            website,
                            icon_url,
                            icon_derived,
                            default_category_path,
                            active,
                            close_after: false,
                        }
                    },
                ),
                KeyCode::Char(c) if !ctrl => Some(Action::PayeeNewPopupInput(c)),
                _ => None,
            },
            Some(PayeePopup::Edit(popup)) => match key.code {
                KeyCode::Esc => Some(Action::ClosePayeePopup),
                KeyCode::Backspace => Some(Action::PayeeEditPopupBackspace),
                KeyCode::Tab => Some(Action::PayeeEditPopupTab),
                KeyCode::Char('s') if ctrl => popup.save_fields(store).map(
                    |(id, name, website, icon_url, icon_derived, default_category_path, active)| {
                        Action::UpdatePayee {
                            id,
                            name,
                            website,
                            icon_url,
                            icon_derived,
                            default_category_path,
                            active,
                        }
                    },
                ),
                KeyCode::Char('a') if ctrl => popup.deactivate_fields(store).map(
                    |(id, name, website, icon_url, icon_derived, default_category_path, active)| {
                        Action::UpdatePayee {
                            id,
                            name,
                            website,
                            icon_url,
                            icon_derived,
                            default_category_path,
                            active,
                        }
                    },
                ),
                // `m`/`^d` jump to the rename-matches (8d) / delete (8e) popups, mirroring
                // `popup::account::edit`'s own `^d` hand-off to its delete popup.
                KeyCode::Char('m') if !ctrl => {
                    Some(Action::OpenPayeeMatchesPopup(popup.editing_id()))
                }
                KeyCode::Char('d') if ctrl => {
                    Some(Action::OpenPayeeDeletePopup(popup.editing_id()))
                }
                KeyCode::Char(c) if !ctrl => Some(Action::PayeeEditPopupInput(c)),
                _ => None,
            },
            Some(PayeePopup::Matches(popup)) => {
                if popup.is_composing() {
                    match key.code {
                        KeyCode::Esc => Some(Action::PayeeMatchesPopupCancelCompose),
                        KeyCode::Backspace => Some(Action::PayeeMatchesPopupBackspace),
                        KeyCode::Tab => Some(Action::PayeeMatchesPopupToggleMode),
                        KeyCode::Char('s') if ctrl => {
                            popup.commit(store).map(|commit| match commit {
                                ComposeCommit::Add {
                                    payee_id,
                                    typed,
                                    mode,
                                } => Action::AddPayeeAlias {
                                    payee_id,
                                    typed,
                                    mode,
                                },
                                ComposeCommit::Replace {
                                    old_alias_id,
                                    payee_id,
                                    typed,
                                    mode,
                                } => Action::ReplacePayeeAlias {
                                    old_alias_id,
                                    payee_id,
                                    typed,
                                    mode,
                                },
                            })
                        }
                        KeyCode::Char(c) if !ctrl => Some(Action::PayeeMatchesPopupInput(c)),
                        _ => None,
                    }
                } else {
                    match key.code {
                        KeyCode::Esc => Some(Action::ClosePayeePopup),
                        KeyCode::Char('j') | KeyCode::Down => {
                            Some(Action::PayeeMatchesPopupMoveDown)
                        }
                        KeyCode::Char('k') | KeyCode::Up => Some(Action::PayeeMatchesPopupMoveUp),
                        KeyCode::Char('a') => Some(Action::PayeeMatchesPopupBeginAdd),
                        KeyCode::Char('t') => Some(Action::PayeeMatchesPopupBeginTest),
                        // `e`/`d` only ever produce an action for a `source = Manual` row —
                        // a `source = Rename` row's protection is stated once, permanently, in
                        // the popup's own closing note rather than a per-keypress refusal (see
                        // `popup::payee::matches`'s own module doc).
                        KeyCode::Char('e') => popup
                            .selected_alias(store)
                            .filter(|alias| alias.source == AliasSource::Manual)
                            .map(|_| Action::PayeeMatchesPopupBeginEdit),
                        KeyCode::Char('d') => popup
                            .selected_alias(store)
                            .filter(|alias| alias.source == AliasSource::Manual)
                            .map(|alias| Action::RemovePayeeAlias(alias.id)),
                        _ => None,
                    }
                }
            }
            Some(PayeePopup::Delete(popup)) => match key.code {
                KeyCode::Esc => Some(Action::ClosePayeePopup),
                KeyCode::Backspace => Some(Action::PayeeDeletePopupBackspace),
                KeyCode::Tab => Some(Action::PayeeDeletePopupTab),
                KeyCode::Char('m') if !ctrl && !popup.confirm_field_focused() => {
                    Some(Action::OpenPayeeMatchesPopup(popup.editing_id()))
                }
                KeyCode::Char('s') if ctrl => popup.commit(store).map(|commit| match commit {
                    DeleteCommit::Deactivate(id) => Action::SetPayeeActive { id, active: false },
                    DeleteCommit::Delete(id) => Action::DeletePayee(id),
                }),
                KeyCode::Char(c) if !ctrl => Some(Action::PayeeDeletePopupInput(c)),
                _ => None,
            },
            None => None,
        }
    }

    /// Applies an [`Action`] to shell state, then raises any Toasts the view queued while
    /// handling it (or the key that produced it).
    fn update(&mut self, action: Action) {
        self.apply(action);
        for (kind, text) in self.view.take_toasts() {
            self.raise_toast(kind, text);
        }
        self.raise_assistant_toasts();
    }

    fn apply(&mut self, action: Action) {
        match action {
            Action::Quit => self.should_quit = true,
            Action::GracefulQuit => self.should_quit = true,
            // `hung_up` is noted as the signal arrives, before this is taken (`event_loop`).
            Action::HangUp => self.should_quit = true,
            Action::Tick => {
                if self.popup_open() {
                    self.toasts.pause();
                } else {
                    self.toasts.resume();
                }
                self.toasts.advance(TICK_RATE);
                self.receive_prices();
                self.check_prices();
                self.roll_back_failed_writes();
                self.view.update(&action);
            }
            Action::DismissAllToasts => {
                self.toasts.dismiss_all();
            }
            Action::SetToasts(on) => {
                self.set_toasts(on);
            }
            Action::ToggleToasts => {
                self.set_toasts(!self.toasts.display().toasts_on);
            }
            Action::TestToasts => {
                self.toasts
                    .raise_test(lib_toast::test_text, self.clock.now());
            }
            Action::OpenToastHistory => {
                self.toast_history = Some(ToastHistoryPopup::new());
            }
            Action::CloseToastHistory => self.toast_history = None,
            Action::FolderPickerKey(key) => self.folder_picker_key(key),
            Action::ToastHistoryScroll(down) => {
                let len = self.toasts.history().len();
                if let Some(popup) = &mut self.toast_history {
                    popup.scroll(down, len);
                }
            }
            Action::OpenCommandPopup => self.palette.open(),
            Action::NotYetBuilt(command) => {
                self.not_yet_built = Some(NotYetBuiltPresenter::open(command));
            }
            Action::OpenLink(url) => {
                if let Err(error) = self.outside.open(url) {
                    tracing::warn!(%error, url, "Could not open a link in the browser");
                    self.raise_toast(ToastKind::Error, crate::msg::tui_toast_link_not_opened(url));
                }
            }
            Action::CopyText(text) => match self.outside.copy(&text) {
                Ok(()) => self.raise_toast(ToastKind::Success, crate::msg::tui_toast_copied()),
                Err(error) => {
                    tracing::warn!(%error, "Could not copy to the clipboard");
                    self.raise_toast(ToastKind::Error, crate::msg::tui_toast_not_copied());
                }
            },
            Action::PopView => {
                if !self.view.back()
                    && let Some(previous) = self.view_stack.pop()
                {
                    self.view = previous;
                }
            }
            Action::OpenNewUnitPopup | Action::RunUnitsCommand(_) => {
                if let Some(ledger) = &self.ledger {
                    self.open(UnitsView::new(&ledger.units));
                    self.view.update(&action);
                }
            }
            Action::RunAssistantsCommand(event) => {
                self.apply(Action::OpenSettingsPage(SettingsPage::AiAssistants));
                self.assistants.borrow_mut().send(event);
            }
            Action::RunPermissionsCommand(event) => {
                if self.ledger.is_none() {
                    return self.apply(Action::NoLedgerOpen);
                }
                self.apply(Action::OpenSettingsPage(SettingsPage::Permissions));
                if let Some(host) = self.permissions.borrow_mut().as_mut() {
                    host.send(event);
                }
            }
            Action::SetSetting(field, value) => self.set_setting(field, value),
            Action::RunSettingsCommand(command) => {
                if self.view.id() != ViewId::Settings {
                    self.apply(Action::OpenSettingsPage(command.page()));
                }
                if let Some(action) = self.view.run_page_command(command) {
                    self.apply(action);
                }
            }
            Action::BaseUnitGuardInput(ch) => {
                if let Some(SettingsPopup::BaseUnitGuard(guard)) = &mut self.settings_popup {
                    guard.push(ch);
                }
            }
            Action::BaseUnitGuardBackspace => {
                if let Some(SettingsPopup::BaseUnitGuard(guard)) = &mut self.settings_popup {
                    guard.backspace();
                }
            }
            Action::ConfirmBaseUnit => self.confirm_base_unit(),
            Action::CloseSettingsPopup => self.settings_popup = None,
            Action::OpenColourThemePopup => {
                self.settings_popup =
                    Some(SettingsPopup::Colour(ColourPopup::theme(&self.colours)));
            }
            Action::OpenColourAppearancePopup => {
                self.settings_popup = Some(SettingsPopup::Colour(ColourPopup::appearance(
                    &self.colours,
                )));
            }
            Action::ColourPopupDown | Action::ColourPopupUp => {
                if let Some(SettingsPopup::Colour(popup)) = &mut self.settings_popup {
                    let preview = popup.step(action == Action::ColourPopupDown);
                    self.set_colour_preference(preview);
                }
            }
            Action::ColourPopupKeep => self.keep_colour_preference(),
            Action::ColourPopupRevert => {
                if let Some(SettingsPopup::Colour(popup)) = self.settings_popup.take() {
                    self.set_colour_preference(popup.original());
                }
            }
            Action::OpenUnits => {
                if let Some(ledger) = &self.ledger {
                    self.open(UnitsView::new(&ledger.units));
                }
            }
            Action::OpenDashboard => self.open(DashboardView::new()),
            // Each lands on the Dashboard with the view stack cleared when it changes the Open
            // Ledger, so no view shows a Ledger that has closed.
            Action::OpenLedger(path) => self.open_ledger(path),
            Action::NewLedger(path) => self.new_ledger(path),
            // `:close` leaves no Ledger to remember, so the next start opens none.
            Action::CloseLedger => {
                self.close_ledger();
                let changed = self.last_ledger.closed();
                self.remember_ledger(changed);
            }
            Action::NoLedgerOpen => {
                self.status_message = Some(crate::msg::tui_status_no_ledger_open(
                    OPEN_COMMAND,
                    NEW_COMMAND,
                ));
            }
            Action::OpenAccounts => self.open(AccountsView::new()),
            Action::OpenBalanceChecks => self.open(BalanceChecksView::new()),
            Action::OpenBudgets => self.open(BudgetsView::new()),
            Action::OpenCategories => self.open(CategoriesView::new()),
            Action::OpenHelp => self.open(HelpView::new()),
            Action::OpenPayees => self.open(PayeesView::new()),
            Action::OpenReports => self.open(ReportsView::new()),
            Action::OpenSettings | Action::OpenSettingsPage(_) => {
                let settings = SettingsView::remembering(
                    Rc::clone(&self.settings_page),
                    Rc::clone(&self.settings_values),
                    self.ledger.as_ref().map(|ledger| &ledger.units),
                    self.logs.clone(),
                    self.clock.clone(),
                )
                .with_assistants(Rc::clone(&self.assistants))
                .with_permissions(Rc::clone(&self.permissions));
                self.open(if self.ledger.is_some() {
                    settings
                } else {
                    settings.without_ledger()
                });
                self.view.update(&action);
            }
            Action::OpenTransactions => self.open(TransactionsView::new()),
            Action::NoOp => {}
            Action::SetColourTheme(colour_theme) => self.colours.set_colour_theme(colour_theme),
            Action::SetColourAppearance(colour_appearance) => {
                self.colours.set_colour_appearance(colour_appearance)
            }
            Action::OpenCategoryMovePopup(id) => {
                if let Some(store) = self.view.category_store() {
                    self.category_popup = Some(CategoryPopup::Move(MovePopup::new(store, id)));
                }
                self.settings_popup = None;
            }
            Action::CloseCategoryPopup => self.category_popup = None,
            Action::CategoryMovePopupInput(c) => {
                if let Some(CategoryPopup::Move(popup)) = &mut self.category_popup {
                    popup.push_char(c);
                }
            }
            Action::CategoryMovePopupBackspace => {
                if let Some(CategoryPopup::Move(popup)) = &mut self.category_popup {
                    popup.backspace();
                }
            }
            Action::CategoryMovePopupTab => {
                if let Some(store) = self.view.category_store()
                    && let Some(CategoryPopup::Move(popup)) = &mut self.category_popup
                {
                    popup.tab_complete(store);
                }
            }
            // `MoveCategory`/`CreateCategoryChild`/`CreateCategory` were already validated in
            // `map_category_popup_key` against the store `Shell` itself has no other access
            // to — relaying to the active `View`'s own `update` is where the mutation actually
            // happens (`CategoriesView::update`, "Categories: fixture data seam and mutable
            // View state pattern"'s state-ownership decision).
            Action::MoveCategory { .. } => {
                self.view.update(&action);
                self.category_popup = None;
            }
            Action::CreateCategoryChild { .. } => self.view.update(&action),
            Action::OpenCategoryNewPopup(id) => {
                if let Some(store) = self.view.category_store() {
                    self.category_popup = Some(CategoryPopup::New(NewPopup::new(store, id)));
                }
                self.settings_popup = None;
            }
            Action::CategoryNewPopupInput(c) => {
                if let Some(CategoryPopup::New(popup)) = &mut self.category_popup {
                    popup.push_char(c);
                }
            }
            Action::CategoryNewPopupBackspace => {
                if let Some(CategoryPopup::New(popup)) = &mut self.category_popup {
                    popup.backspace();
                }
            }
            Action::CategoryNewPopupTab => {
                if let Some(store) = self.view.category_store()
                    && let Some(CategoryPopup::New(popup)) = &mut self.category_popup
                {
                    popup.tab(store);
                }
            }
            Action::CreateCategory { close_after, .. } => {
                self.view.update(&action);
                if close_after {
                    self.category_popup = None;
                } else if let Some(CategoryPopup::New(popup)) = &mut self.category_popup {
                    popup.reset_for_next_sibling();
                }
            }
            Action::OpenCategoryEditPopup(id) => {
                if let Some(store) = self.view.category_store() {
                    self.category_popup = Some(CategoryPopup::Edit(EditPopup::new(store, id)));
                }
                self.settings_popup = None;
            }
            Action::CategoryEditPopupInput(c) => {
                if let Some(CategoryPopup::Edit(popup)) = &mut self.category_popup {
                    popup.push_char(c);
                }
            }
            Action::CategoryEditPopupBackspace => {
                if let Some(CategoryPopup::Edit(popup)) = &mut self.category_popup {
                    popup.backspace();
                }
            }
            Action::CategoryEditPopupTab => {
                if let Some(CategoryPopup::Edit(popup)) = &mut self.category_popup {
                    popup.tab();
                }
            }
            Action::CategoryMerge => {
                if let Some(CategoryPopup::Edit(popup)) = &mut self.category_popup {
                    popup.trigger_not_yet_built();
                }
                // The tree screen's own bare `X` never reaches `Shell` at all — `CategoriesView
                // ::handle_key` sets its `merge_hint` directly and returns `Action::NoOp`
                // instead, since it already owns the state that needs to change. This arm only
                // exists for the Edit popup's `X`, which `Shell` (not `CategoriesView`) owns.
            }
            Action::UpdateCategory { .. } => {
                self.view.update(&action);
                self.category_popup = None;
            }
            Action::OpenAccountNewPopup => {
                self.account_popup = Some(AccountPopup::New(NewAccountPopup::new()));
                self.category_popup = None;
                self.settings_popup = None;
            }
            Action::CloseAccountPopup => self.account_popup = None,
            Action::AccountNewPopupInput(c) => {
                if let Some(AccountPopup::New(popup)) = &mut self.account_popup {
                    popup.push_char(c);
                }
            }
            Action::AccountNewPopupBackspace => {
                if let Some(AccountPopup::New(popup)) = &mut self.account_popup {
                    popup.backspace();
                }
            }
            Action::AccountNewPopupTab => {
                if let Some(store) = self.view.account_store()
                    && let Some(AccountPopup::New(popup)) = &mut self.account_popup
                {
                    popup.tab(store);
                }
            }
            Action::AccountNewPopupTypeLeft => {
                if let Some(AccountPopup::New(popup)) = &mut self.account_popup {
                    popup.type_left();
                }
            }
            Action::AccountNewPopupTypeRight => {
                if let Some(AccountPopup::New(popup)) = &mut self.account_popup {
                    popup.type_right();
                }
            }
            Action::CreateAccount { close_after, .. } => {
                self.view.update(&action);
                if close_after {
                    self.account_popup = None;
                } else if let Some(AccountPopup::New(popup)) = &mut self.account_popup {
                    popup.reset_for_next_account();
                }
            }
            Action::OpenAccountEditPopup(id) => {
                if let Some(store) = self.view.account_store() {
                    self.account_popup = Some(AccountPopup::Edit(EditAccountPopup::new(store, id)));
                }
                self.category_popup = None;
                self.settings_popup = None;
            }
            Action::AccountEditPopupInput(c) => {
                if let Some(AccountPopup::Edit(popup)) = &mut self.account_popup {
                    popup.push_char(c);
                }
            }
            Action::AccountEditPopupBackspace => {
                if let Some(AccountPopup::Edit(popup)) = &mut self.account_popup {
                    popup.backspace();
                }
            }
            Action::AccountEditPopupTab => {
                if let Some(AccountPopup::Edit(popup)) = &mut self.account_popup {
                    popup.tab();
                }
            }
            Action::AccountEditPopupTypeLeft => {
                if let Some(AccountPopup::Edit(popup)) = &mut self.account_popup {
                    popup.type_left();
                }
            }
            Action::AccountEditPopupTypeRight => {
                if let Some(AccountPopup::Edit(popup)) = &mut self.account_popup {
                    popup.type_right();
                }
            }
            Action::UpdateAccount { .. } => {
                self.view.update(&action);
                self.account_popup = None;
            }
            Action::OpenAccountDeletePopup(id) => {
                if let Some(store) = self.view.account_store() {
                    self.account_popup =
                        Some(AccountPopup::Delete(DeleteAccountPopup::new(store, id)));
                }
                self.category_popup = None;
                self.settings_popup = None;
            }
            Action::AccountDeletePopupInput(c) => {
                if let Some(AccountPopup::Delete(popup)) = &mut self.account_popup {
                    popup.push_char(c);
                }
            }
            Action::AccountDeletePopupBackspace => {
                if let Some(AccountPopup::Delete(popup)) = &mut self.account_popup {
                    popup.backspace();
                }
            }
            Action::AccountDeletePopupTab => {
                if let Some(store) = self.view.account_store()
                    && let Some(AccountPopup::Delete(popup)) = &mut self.account_popup
                {
                    popup.tab(store);
                }
            }
            Action::DeleteAccount { .. } => {
                self.view.update(&action);
                self.account_popup = None;
            }
            // No popup involved — `a` on the list and `:account off`/`on` both just relay
            // straight through to `AccountsView::update`.
            Action::SetAccountActive { .. } => self.view.update(&action),
            Action::OpenTags => self.open(TagsView::new()),
            Action::OpenTagNewPopup => {
                self.tag_popup = Some(TagPopup::New(NewTagPopup::new()));
                self.category_popup = None;
                self.settings_popup = None;
                self.account_popup = None;
            }
            Action::CloseTagPopup => self.tag_popup = None,
            Action::TagNewPopupInput(c) => {
                if let Some(TagPopup::New(popup)) = &mut self.tag_popup {
                    popup.push_char(c);
                }
            }
            Action::TagNewPopupBackspace => {
                if let Some(TagPopup::New(popup)) = &mut self.tag_popup {
                    popup.backspace();
                }
            }
            Action::TagNewPopupTab => {
                if let Some(TagPopup::New(popup)) = &mut self.tag_popup {
                    popup.tab();
                }
            }
            Action::CreateTag { close_after, .. } => {
                self.view.update(&action);
                if close_after {
                    self.tag_popup = None;
                } else if let Some(TagPopup::New(popup)) = &mut self.tag_popup {
                    popup.reset_for_next_tag();
                }
            }
            Action::OpenTagEditPopup(id) => {
                if let Some(store) = self.view.tag_store() {
                    self.tag_popup = Some(TagPopup::Edit(EditTagPopup::new(store, id)));
                }
                self.category_popup = None;
                self.settings_popup = None;
                self.account_popup = None;
            }
            Action::TagEditPopupInput(c) => {
                if let Some(TagPopup::Edit(popup)) = &mut self.tag_popup {
                    popup.push_char(c);
                }
            }
            Action::TagEditPopupBackspace => {
                if let Some(TagPopup::Edit(popup)) = &mut self.tag_popup {
                    popup.backspace();
                }
            }
            Action::TagEditPopupTab => {
                if let Some(TagPopup::Edit(popup)) = &mut self.tag_popup {
                    popup.tab();
                }
            }
            Action::UpdateTag { .. } => {
                self.view.update(&action);
                self.tag_popup = None;
            }
            // No popup involved — both relay straight through to `TagsView::update`, mirroring
            // `Action::SetAccountActive` above.
            Action::SetTagActive { .. } => self.view.update(&action),
            Action::ArmTagDelete => self.view.update(&action),
            Action::OpenPayeeNewPopup => {
                self.payee_popup = Some(PayeePopup::New(NewPayeePopup::new()));
                self.category_popup = None;
                self.settings_popup = None;
                self.account_popup = None;
                self.tag_popup = None;
            }
            Action::ClosePayeePopup => self.payee_popup = None,
            Action::PayeeNewPopupInput(c) => {
                if let Some(PayeePopup::New(popup)) = &mut self.payee_popup {
                    popup.push_char(c);
                }
            }
            Action::PayeeNewPopupBackspace => {
                if let Some(PayeePopup::New(popup)) = &mut self.payee_popup {
                    popup.backspace();
                }
            }
            Action::PayeeNewPopupTab => {
                if let Some(store) = self.view.payee_store()
                    && let Some(PayeePopup::New(popup)) = &mut self.payee_popup
                {
                    popup.tab(store);
                }
            }
            Action::CreatePayee { close_after, .. } => {
                self.view.update(&action);
                if close_after {
                    self.payee_popup = None;
                } else if let Some(PayeePopup::New(popup)) = &mut self.payee_popup {
                    popup.reset_for_next_payee();
                }
            }
            Action::OpenPayeeEditPopup(id) => {
                if let Some(store) = self.view.payee_store() {
                    self.payee_popup = Some(PayeePopup::Edit(EditPayeePopup::new(store, id)));
                }
                self.category_popup = None;
                self.settings_popup = None;
                self.account_popup = None;
                self.tag_popup = None;
            }
            Action::PayeeEditPopupInput(c) => {
                if let Some(PayeePopup::Edit(popup)) = &mut self.payee_popup {
                    popup.push_char(c);
                }
            }
            Action::PayeeEditPopupBackspace => {
                if let Some(PayeePopup::Edit(popup)) = &mut self.payee_popup {
                    popup.backspace();
                }
            }
            Action::PayeeEditPopupTab => {
                if let Some(store) = self.view.payee_store()
                    && let Some(PayeePopup::Edit(popup)) = &mut self.payee_popup
                {
                    popup.tab(store);
                }
            }
            Action::UpdatePayee { .. } => {
                self.view.update(&action);
                self.payee_popup = None;
            }
            Action::OpenPayeeMatchesPopup(id) => {
                self.payee_popup = Some(PayeePopup::Matches(PayeeMatchesPopup::new(id)));
                self.category_popup = None;
                self.settings_popup = None;
                self.account_popup = None;
                self.tag_popup = None;
            }
            Action::PayeeMatchesPopupMoveUp => {
                if let Some(store) = self.view.payee_store()
                    && let Some(PayeePopup::Matches(popup)) = &mut self.payee_popup
                {
                    popup.move_up(store);
                }
            }
            Action::PayeeMatchesPopupMoveDown => {
                if let Some(store) = self.view.payee_store()
                    && let Some(PayeePopup::Matches(popup)) = &mut self.payee_popup
                {
                    popup.move_down(store);
                }
            }
            Action::PayeeMatchesPopupBeginAdd => {
                if let Some(PayeePopup::Matches(popup)) = &mut self.payee_popup {
                    popup.begin_add();
                }
            }
            Action::PayeeMatchesPopupBeginEdit => {
                if let Some(store) = self.view.payee_store()
                    && let Some(PayeePopup::Matches(popup)) = &mut self.payee_popup
                {
                    popup.begin_edit(store);
                }
            }
            Action::PayeeMatchesPopupBeginTest => {
                if let Some(PayeePopup::Matches(popup)) = &mut self.payee_popup {
                    popup.begin_test();
                }
            }
            Action::PayeeMatchesPopupCancelCompose => {
                if let Some(PayeePopup::Matches(popup)) = &mut self.payee_popup {
                    popup.cancel_compose();
                }
            }
            Action::PayeeMatchesPopupInput(c) => {
                if let Some(PayeePopup::Matches(popup)) = &mut self.payee_popup {
                    popup.push_char(c);
                }
            }
            Action::PayeeMatchesPopupBackspace => {
                if let Some(PayeePopup::Matches(popup)) = &mut self.payee_popup {
                    popup.backspace();
                }
            }
            Action::PayeeMatchesPopupToggleMode => {
                if let Some(PayeePopup::Matches(popup)) = &mut self.payee_popup {
                    popup.toggle_mode();
                }
            }
            // `RemovePayeeAlias`/`AddPayeeAlias`/`ReplacePayeeAlias` were already validated in
            // `map_payee_popup_key` against the store `Shell` itself has no other access to —
            // relaying to the active `View`'s own `update` is where the mutation actually
            // happens, mirroring `Action::MoveCategory`'s own identical pattern. The popup
            // itself only needs its compose slot cleared afterwards; its list re-reads the
            // store fresh on the very next render.
            Action::RemovePayeeAlias(_) => self.view.update(&action),
            Action::AddPayeeAlias { .. } | Action::ReplacePayeeAlias { .. } => {
                self.view.update(&action);
                if let Some(PayeePopup::Matches(popup)) = &mut self.payee_popup {
                    popup.cancel_compose();
                }
            }
            Action::OpenPayeeDeletePopup(id) => {
                if let Some(store) = self.view.payee_store() {
                    self.payee_popup = Some(PayeePopup::Delete(DeletePayeePopup::new(store, id)));
                }
                self.category_popup = None;
                self.settings_popup = None;
                self.account_popup = None;
                self.tag_popup = None;
            }
            Action::PayeeDeletePopupInput(c) => {
                if let Some(PayeePopup::Delete(popup)) = &mut self.payee_popup {
                    popup.push_char(c);
                }
            }
            Action::PayeeDeletePopupBackspace => {
                if let Some(PayeePopup::Delete(popup)) = &mut self.payee_popup {
                    popup.backspace();
                }
            }
            Action::PayeeDeletePopupTab => {
                if let Some(PayeePopup::Delete(popup)) = &mut self.payee_popup {
                    popup.tab();
                }
            }
            // No popup involved when dispatched from the list's own bare `a` — relays
            // straight through to `PayeesView::update`, mirroring `Action::SetAccountActive`.
            // When dispatched from the delete popup's own `^s`, also closes it.
            Action::SetPayeeActive { .. } => {
                self.view.update(&action);
                self.payee_popup = None;
            }
            Action::DeletePayee(_) => {
                self.view.update(&action);
                self.payee_popup = None;
            }
        }
    }

    /// Swaps the active view, hands it a fresh clone of `action_tx` (as `new()` does for the
    /// initial Dashboard), and closes both popups — the common tail of every `Open*` action.
    /// Also drives `view_stack`: opening the already-active view (compared by `View::id()`, a
    /// stable id rather than the Locale-dependent title)
    /// is a no-op for the stack and the view itself; opening Dashboard clears the stack
    /// entirely, since it's the app's one home view and going there always resets navigation;
    /// opening anything else pushes the outgoing view onto the stack first, so `Esc`
    /// ([`Action::PopView`]) can return to it.
    fn open<V: View + 'static>(&mut self, view: V) {
        let mut view: Box<dyn View> = Box::new(view);

        if view.id() == self.view.id() {
            self.category_popup = None;
            self.settings_popup = None;
            return;
        }

        view.init(self.action_tx.clone());

        if view.id() == ViewId::Dashboard {
            self.view_stack.clear();
            self.view = view;
        } else {
            let previous = std::mem::replace(&mut self.view, view);
            self.view_stack.push(previous);
        }

        self.category_popup = None;
        self.settings_popup = None;
        self.account_popup = None;
        self.tag_popup = None;
        self.payee_popup = None;
        self.folder_picker = None;
    }

    /// Opens a Settings field in place, or saves a value to it ([`Action::SetSetting`]). A
    /// read-only field is refused with its reason on the status line, as is a Configuration row it
    /// can't save. What `Shell` owns it keeps: Toasts, the colour rows' list popups and saving
    /// every Configuration row to the user's file, and the base unit guard, which
    /// a new base opens rather than saving, and the Ledger's Preferences, each saved as one write
    /// and one status line ([`Self::save_ledger_preference`]). Everything else, opening a field
    /// and saving the session's values, is the Settings View's, opened on the field's page first.
    fn set_setting(&mut self, field: SettingField, value: Option<String>) {
        let refusal = self.settings_values.borrow().configuration.refusal(field);
        if let Some(reason) = refusal {
            self.status_message = Some(reason);
            return;
        }
        let preference = matches!(
            field,
            SettingField::LedgerName | SettingField::Owner | SettingField::FinancialYearStart
        );
        if preference && self.ledger.is_none() {
            self.apply(Action::NoLedgerOpen);
            return;
        }
        if let Some(value) = value.as_deref()
            && !self.takes(field, value)
        {
            self.status_message = Some(crate::msg::tui_settings_set_bad_value(
                value,
                field.command_name(),
            ));
            return;
        }
        // The Data folder is chosen in the picker, over the View showing; it takes no typed path.
        if field == SettingField::LedgerFolder && value.is_none() {
            self.open_folder_picker();
            return;
        }
        // A refused Preference writes nothing and leaves the View as it was, an open field with
        // its typed text.
        let saved = match value.as_deref() {
            Some(value) if preference => match self.save_ledger_preference(field, value) {
                Some(LedgerSave::Refused(reason)) => {
                    self.status_message = Some(reason);
                    return;
                }
                saved => saved,
            },
            _ => None,
        };
        if self.view.id() != ViewId::Settings {
            self.apply(Action::OpenSettingsPage(field.page()));
        }
        let action = Action::SetSetting(field, value.clone());
        if let Some(saved) = saved {
            // Closes the open field; the page reads the stored value on its next draw.
            self.view.update(&action);
            if let LedgerSave::Saved(said) = saved {
                self.status_message = Some(said);
            }
            return;
        }
        match (field, value.as_deref()) {
            (SettingField::ColourTheme, None) => self.apply(Action::OpenColourThemePopup),
            (SettingField::Appearance, None) => self.apply(Action::OpenColourAppearancePopup),
            (SettingField::ColourTheme, Some(id)) => {
                if self.save_configuration(field, id) {
                    self.apply(Action::SetColourTheme(
                        colour_theme_id(id).map(str::to_string),
                    ));
                }
            }
            (SettingField::Appearance, Some(key)) => {
                if self.save_configuration(field, key) {
                    self.apply(Action::SetColourAppearance(ColourAppearance::from_key(key)));
                }
            }
            (SettingField::Toasts, Some(on)) => {
                if matches!(on, "on" | "off") && self.set_toasts(on == "on") {
                    self.view.update(&action);
                }
            }
            (SettingField::BaseUnit, Some(code)) => {
                self.view.update(&action);
                let guard = self
                    .ledger
                    .as_ref()
                    .and_then(|ledger| BaseUnitGuardPopup::open(&ledger.units, code));
                if let Some(guard) = guard {
                    self.settings_popup = Some(SettingsPopup::BaseUnitGuard(guard));
                }
            }
            (field, Some(value)) if field.config_key().is_some() => {
                self.write_configuration(field, value, &action);
            }
            _ => self.view.update(&action),
        }
    }

    /// Writes `value` to one of the Open Ledger's Preferences and ends the input's one commit.
    /// `None` with no Ledger open, or for any other field.
    fn save_ledger_preference(&mut self, field: SettingField, value: &str) -> Option<LedgerSave> {
        let units = &self.ledger.as_ref()?.units;
        let saved = save_ledger_preference(&units.settings, field, value)?;
        if matches!(saved, LedgerSave::Saved(_)) {
            units.commit();
        }
        Some(saved)
    }

    /// Saves a Configuration row's `value` to the user's file, then shows it: terminal colours
    /// redraws in the other mode at once, and the hint bar's footer and the rows read the session's
    /// copy. Status glyphs is written and shown on its row, but the TUI draws Unicode either way
    /// until it reads the key. A failed write leaves the field open with the reason.
    fn write_configuration(&mut self, field: SettingField, value: &str, action: &Action) {
        if !self.save_configuration(field, value) {
            return;
        }
        self.view.update(action);
        if field == SettingField::TerminalColours {
            self.colours.set_terminal_colours(value == "on");
        }
    }

    /// `:data`, or `enter` on General's data folder: opens the Data folder picker over the View
    /// showing, in the current Data folder. Refused on the status line, opening nothing, when
    /// there is no configuration file to write the choice to.
    fn open_folder_picker(&mut self) {
        let (refusal, current) = {
            let values = self.settings_values.borrow();
            let refusal = values.configuration.refusal(SettingField::LedgerFolder);
            let current = values
                .configuration
                .data
                .clone()
                .unwrap_or_else(|| values.ledger_folder.clone());
            (refusal, current)
        };
        if let Some(reason) = refusal {
            self.status_message = Some(reason);
            return;
        }
        self.folder_picker = Some(FolderPickerPopup::open(
            current,
            dirs::home_dir(),
            &self.keybindings,
        ));
    }

    /// A key in the Data folder picker: `esc` closes it with nothing changed, and `u` uses the
    /// folder shown.
    fn folder_picker_key(&mut self, key: KeyEvent) {
        let Some(picker) = self.folder_picker.as_mut() else {
            return;
        };
        match picker.handle_key(key) {
            folder_picker::Outcome::Stay => {}
            folder_picker::Outcome::Close => self.folder_picker = None,
            folder_picker::Outcome::Use(folder) => {
                self.folder_picker = None;
                self.use_data_folder(folder);
            }
        }
    }

    /// Writes `[General] data` by the Desktop's rule,
    /// `lib_settings::GeneralPresenter::set_data_folder` and its `DataFolderOutcome`, matching its
    /// cases in its order: the TUI can't depend on `lib-settings` until #805, so a change to that
    /// rule changes this too.
    fn use_data_folder(&mut self, folder: PathBuf) {
        let current = {
            let values = self.settings_values.borrow();
            values
                .configuration
                .data
                .clone()
                .unwrap_or_else(|| values.ledger_folder.clone())
        };
        if folder == current {
            return;
        }
        let Some(key) = SettingField::LedgerFolder.config_key() else {
            return;
        };
        let shadowed = self
            .settings_values
            .borrow()
            .configuration
            .shadow(key)
            .is_some();
        match self.config_writer.set(ConfigValue::Data(folder.clone())) {
            Ok(()) if !shadowed => {
                {
                    let mut values = self.settings_values.borrow_mut();
                    values.configuration.data = Some(folder.clone());
                    values.ledger_folder = folder.clone();
                }
                let home = dirs::home_dir();
                self.raise_toast(
                    ToastKind::Success,
                    crate::msg::tui_settings_data_folder_now(&lib_shell::explorer::under_home(
                        &folder,
                        home.as_deref(),
                    )),
                );
            }
            Ok(()) => {
                self.settings_values.borrow_mut().configuration.data = Some(folder);
                if let Some(path) = self.config_writer.target() {
                    self.status_message = Some(crate::msg::tui_settings_config_saved(
                        SettingField::LedgerFolder.command_name(),
                        &path.display().to_string(),
                    ));
                }
            }
            Err(error) => {
                tracing::warn!(%error, key = key.name(), "couldn't write Configuration");
                self.status_message = Some(crate::msg::tui_settings_config_write_failed(
                    SettingField::LedgerFolder.command_name(),
                    &error.to_string(),
                ));
            }
        }
    }

    /// Writes `field`'s `value`, as `:set` takes it, to its key in the user's file, saying on the
    /// status line where it went. `false`, with the reason there instead, when there's no file to
    /// write, a source above it sets the key, or the write fails: the caller then changes nothing.
    fn save_configuration(&mut self, field: SettingField, value: &str) -> bool {
        if let Some(reason) = self.settings_values.borrow().configuration.refusal(field) {
            self.status_message = Some(reason);
            return false;
        }
        let Some(key) = field.config_key() else {
            return false;
        };
        // **System** takes the Locale's key out, so the sources below it decide at next start.
        let written =
            if field == SettingField::Locale && Configuration::locale_choice(value) == Some(None) {
                self.config_writer.remove(key)
            } else {
                let Some(config_value) = Configuration::config_value(field, value) else {
                    return false;
                };
                self.config_writer.set(config_value)
            };
        if let Err(error) = written {
            tracing::warn!(%error, key = key.name(), "couldn't write Configuration");
            self.status_message = Some(crate::msg::tui_settings_config_write_failed(
                field.command_name(),
                &error.to_string(),
            ));
            return false;
        }
        if let Some(path) = self.config_writer.target() {
            self.status_message = Some(crate::msg::tui_settings_config_saved(
                field.command_name(),
                &path.display().to_string(),
            ));
        }
        true
    }

    /// Turns non-Error Toasts on or off, saving it first: `:toasts on|off` and the Toasts row both
    /// come here. `false` when it couldn't be saved, which leaves Toasts as they were.
    fn set_toasts(&mut self, on: bool) -> bool {
        if !self.save_configuration(SettingField::Toasts, on_off(on)) {
            return false;
        }
        self.toasts.set_display(Display { toasts_on: on });
        self.view.set_toasts_on(on);
        true
    }

    /// `enter` in a colour popup: saves the Colour Theme or Appearance it previewed and closes it.
    /// An unmoved choice saves nothing, so a Colour Theme id this release doesn't know, which
    /// draws as Modernist, survives a look at the list (ADR-0023). One that can't be saved goes
    /// back to what it was before the popup opened.
    fn keep_colour_preference(&mut self) {
        let Some(SettingsPopup::Colour(popup)) = self.settings_popup.take() else {
            return;
        };
        let original = popup.original();
        let (field, chosen) = match &original {
            ColourPreference::Theme(_) => (
                SettingField::ColourTheme,
                ColourPreference::Theme(self.colours.colour_theme().map(str::to_string)),
            ),
            ColourPreference::Appearance(_) => (
                SettingField::Appearance,
                ColourPreference::Appearance(self.colours.colour_appearance()),
            ),
        };
        let value = match &chosen {
            _ if chosen == original => return,
            ColourPreference::Theme(theme) => theme.clone().unwrap_or_default(),
            ColourPreference::Appearance(appearance) => {
                appearance.unwrap_or_default().key().to_string()
            }
        };
        if !self.save_configuration(field, &value) {
            self.set_colour_preference(original);
        }
    }

    /// Whether `field` takes `value`, so `:set` can refuse one it doesn't rather than drop it.
    /// The base unit's guard checks its own code, as it does for the field's `enter`.
    fn takes(&self, field: SettingField, value: &str) -> bool {
        match field {
            SettingField::ColourTheme => colour_theme_id(value).is_some(),
            SettingField::Appearance => ColourAppearance::from_key(value).is_some(),
            SettingField::Toasts => matches!(value, "on" | "off"),
            // Saving refuses what the Ledger's Preferences don't take, with their own Messages.
            SettingField::BaseUnit | SettingField::LedgerName | SettingField::Owner => true,
            SettingField::FinancialYearStart => month_from_key(value).is_some(),
            SettingField::LedgerFolder => false,
            _ => self.settings_values.borrow().clone().set(field, value),
        }
    }

    /// `enter` in the base unit guard: once the typed code matches, sets the base and closes it.
    /// A refusal stays in the guard, which shows it.
    fn confirm_base_unit(&mut self) {
        let Some(SettingsPopup::BaseUnitGuard(guard)) = &mut self.settings_popup else {
            return;
        };
        if let Confirmed::Set(code) = guard.confirm() {
            self.settings_popup = None;
            self.raise_toast(
                ToastKind::Success,
                crate::msg::tui_settings_toast_base_set(&code),
            );
        }
    }

    fn set_colour_preference(&mut self, preference: ColourPreference) {
        match preference {
            ColourPreference::Theme(theme) => self.colours.set_colour_theme(theme),
            ColourPreference::Appearance(appearance) => {
                self.colours.set_colour_appearance(appearance)
            }
        }
    }

    /// Draws the shell chrome — status line, full-bleed view region, then the keybind hint bar —
    /// around the active view, per `docs/ux/tui-mockups/01-shell/README.md`. `run`
    /// calls this on every change, and tests call it to read the frame back.
    pub fn draw(&mut self, frame: &mut Frame<'_>) {
        let area = frame.area();
        // Read on every draw and never stored: a resize redraws, which reads the new width.
        let size = WindowSize::from_columns(area.width);
        if area.width < MIN_COLUMNS || area.height < MIN_ROWS {
            draw_too_small(frame, &self.colours);
            return;
        }

        self.view.set_toasts_on(self.toasts.display().toasts_on);
        self.view.set_window_size(size);

        let c = &self.colours;
        let rows = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(1), // status line
                Constraint::Min(0),    // view
                Constraint::Length(1), // footer, the only row under the view
            ])
            .split(frame.area());

        let command_popup_open = self.palette.is_open();
        let unit_dialog_open = self.view.dialog_open();
        let category_popup_open = self.category_popup.is_some();
        let editing = self.view.editing();
        let base_unit_guard_popup_open =
            matches!(self.settings_popup, Some(SettingsPopup::BaseUnitGuard(_)));
        let colour_popup_open = matches!(self.settings_popup, Some(SettingsPopup::Colour(_)));
        let toast_history_open = self.toast_history.is_some();
        let account_popup_open = self.account_popup.is_some();
        let tag_popup_open = self.tag_popup.is_some();
        let payee_popup_open = self.payee_popup.is_some();

        // Header Frame — the status line names the mode whenever it isn't the resting
        // NORMAL state, per `docs/ux/tui-mockups/01-shell/README.md`'s "show the mode ... whenever it is not
        // NORMAL" — `COMMAND` for the command popup, `INSERT` for a unit form or the Category
        // popup (it has a text field too), per "Modal, vim-flavoured ... INSERT only inside
        // forms ... COMMAND while the palette is open", and for a Settings field open in place
        // (TUI-020). `EDIT` while a colour list previews, `CONFIRM` for the base unit guard
        // (TUI-021).
        let mode = if command_popup_open {
            Some(crate::msg::tui_mode_command())
        } else if unit_dialog_open
            || category_popup_open
            || account_popup_open
            || tag_popup_open
            || payee_popup_open
            || editing
        {
            Some(crate::msg::tui_mode_insert())
        } else if colour_popup_open {
            Some(crate::msg::tui_mode_edit())
        } else if base_unit_guard_popup_open {
            Some(crate::msg::tui_mode_confirm())
        } else {
            None
        };
        let name = lib_locale::msg::app_name();
        let status = match &mode {
            Some(mode) => crate::msg::tui_status_line_with_mode(&name, &upper(mode)),
            None => name,
        };
        // Nothing syncs until a Sync Server is set up, so an open Ledger has never synced; the
        // time of the last sync lands with the sync ticket. Blank with no Ledger open.
        let synced = if self.ledger.is_some() {
            format!(" {} ", crate::msg::tui_status_never_synced())
        } else {
            String::new()
        };
        let synced_width = u16::try_from(synced.chars().count()).unwrap_or(0);
        let [left, right] = Layout::horizontal([
            Constraint::Min(0),
            Constraint::Length(synced_width.min(rows[0].width)),
        ])
        .areas(rows[0]);
        frame.render_widget(
            Paragraph::new(Line::from(format!(" {status} "))).style(c.status_bar()),
            left,
        );
        frame.render_widget(Paragraph::new(synced).style(c.status_bar()), right);

        // Screen Frame / View — with no ledger loaded, the Dashboard's place holds the 1a note.
        if self.ledger.is_none() && self.view.id() == ViewId::Dashboard {
            crate::view::dashboard::render_no_ledger(frame, rows[1], c);
        } else {
            self.view.view(frame, rows[1], size, c);
        }

        // Footer Frame — each keybind's key is bolded to stand out from its label. While a
        // popup is open the whole bar greys out and gains its own close hint: §3a for the
        // command popup, "The forms" ("the app's footer greyed to `esc close unit form`") for
        // a unit form.
        let back_key = self.key_token("back", "esc");
        // Generic across every form variant — the Category popup's Move/New/Edit share one
        // hint, as the unit form's own footer already did, rather than tailoring the wording
        // per variant.
        let close_form_noun = if unit_dialog_open {
            Some(crate::msg::tui_form_noun_unit())
        } else if category_popup_open {
            Some(crate::msg::tui_form_noun_category())
        } else if account_popup_open {
            Some(crate::msg::tui_form_noun_account())
        } else if tag_popup_open {
            Some(crate::msg::tui_form_noun_tag())
        } else if payee_popup_open {
            Some(crate::msg::tui_form_noun_payee())
        } else {
            None
        };

        let dim = c.muted();
        let footer = if command_popup_open {
            let hints = hint_text(&self.footer_hints());
            let close = crate::msg::tui_footer_close_command_window(back_key);
            Line::from(format!(" {hints}{HINT_SEPARATOR}{close} ")).style(dim)
        } else if let Some(noun) = close_form_noun {
            Line::from(format!(
                " {} ",
                crate::msg::tui_footer_close_form(back_key, &noun)
            ))
            .style(dim)
        } else if base_unit_guard_popup_open || toast_history_open || self.not_yet_built.is_some() {
            Line::from(format!(
                " {} ",
                crate::msg::tui_footer_close_dialog(back_key)
            ))
            .style(dim)
        } else if let Some(picker) = &self.folder_picker {
            // The mode stays NORMAL, so the footer still names it ahead of the picker's keys.
            Line::from(format!(
                " {}{HINT_SEPARATOR}{} ",
                upper(&crate::msg::tui_mode_normal()),
                picker.footer(back_key)
            ))
            .style(dim)
        } else if colour_popup_open {
            Line::from(format!(
                " {} ",
                crate::msg::tui_footer_colour_popup(back_key)
            ))
            .style(dim)
        } else if let Some(message) = &self.status_message {
            // Plain (not dimmed) styling: it reads as a real message, not secondary chrome the way
            // the popup-close hints above do.
            Line::from(format!(" {message} "))
        } else if let Some(toast) = self.toasts.echo() {
            // The status-line echo (ADR-0027): below a status-line message, above the hints.
            Line::from(vec![
                Span::raw(" "),
                Span::styled(toast.kind().glyph().to_string(), c.toast_mark(toast.kind())),
                Span::raw(format!(" {} ", toast.text())),
            ])
        } else {
            let key = Style::default().add_modifier(Modifier::BOLD);
            let mut spans = vec![Span::raw(" ")];
            let mode = if editing {
                crate::msg::tui_mode_insert()
            } else {
                crate::msg::tui_mode_normal()
            };
            spans.push(Span::styled(upper(&mode), key));
            // The view's own keys take the place of the Shell's resting hints. With the hint bar
            // off (`hint_bar` Configuration) only the mode is left.
            let hints = if self.settings_values.borrow().configuration.hint_bar {
                self.view.hints(back_key).unwrap_or_else(|| {
                    self.footer_hints()
                        .into_iter()
                        .map(|(token, label)| (token.to_string(), label))
                        .collect()
                })
            } else {
                Vec::new()
            };
            for (token, label) in hints {
                spans.push(Span::raw(HINT_SEPARATOR));
                spans.push(Span::styled(token, key));
                spans.push(Span::raw(format!(" {label}")));
            }
            spans.push(Span::raw(" "));
            Line::from(spans)
        };
        let footer_width = footer.width();
        frame.render_widget(Paragraph::new(footer), rows[2]);
        // The right-aligned Ledger file label, drawn after the hints so a narrow frame keeps it.
        let label = if self.view.names_configuration_file() {
            let room = usize::from(rows[2].width).saturating_sub(footer_width);
            let path = self.settings_values.borrow().configuration.path.clone();
            match path {
                Some(path) => format!(
                    " {} ",
                    fit_configuration_path(
                        &path,
                        dirs::home_dir().as_deref(),
                        room.saturating_sub(2)
                    )
                ),
                None => format!(" {} ", crate::msg::tui_footer_no_configuration_file()),
            }
        } else {
            match &self.ledger {
                Some(ledger) => format!(" {} ", ledger.name()),
                None => format!(" {} ", crate::msg::tui_footer_no_ledger()),
            }
        };
        let width = u16::try_from(label.chars().count()).unwrap_or(0);
        let [_, right] = Layout::horizontal([
            Constraint::Min(0),
            Constraint::Length(width.min(rows[2].width)),
        ])
        .areas(rows[2]);
        frame.render_widget(Paragraph::new(label).style(dim), right);

        // Popup overlays — dim the view behind them (never hide it) and float over the whole
        // frame, per §3a. Mutually exclusive: only one is ever `Some` at a time.
        if command_popup_open {
            frame.render_widget(Dim, rows[1]);
            crate::palette::render(
                frame,
                frame.area(),
                &mut self.palette,
                &self.palette_keymap,
                &self.dialog_keymap,
                c,
            );
        } else if let Some(dialog) = &self.not_yet_built {
            frame.render_widget(Dim, rows[1]);
            crate::palette::render_not_yet_built(frame, frame.area(), &dialog.view_model());
        } else if unit_dialog_open {
            frame.render_widget(Dim, rows[1]);
            self.view.render_dialog(frame, frame.area(), c);
        } else if let Some(popup) = &self.category_popup {
            frame.render_widget(Dim, rows[1]);
            if let Some(store) = self.view.category_store() {
                popup.render(frame, frame.area(), store, c);
            }
        } else if let Some(popup) = &self.settings_popup {
            frame.render_widget(Dim, rows[1]);
            popup.render(frame, frame.area(), c);
        } else if let Some(popup) = &self.account_popup {
            frame.render_widget(Dim, rows[1]);
            if let Some(store) = self.view.account_store() {
                popup.render(frame, frame.area(), store, c);
            }
        } else if let Some(popup) = &self.tag_popup {
            frame.render_widget(Dim, rows[1]);
            if let Some(store) = self.view.tag_store() {
                popup.render(frame, frame.area(), store, c);
            }
        } else if let Some(popup) = &self.payee_popup {
            frame.render_widget(Dim, rows[1]);
            if let Some(store) = self.view.payee_store() {
                popup.render(frame, frame.area(), store, c);
            }
        } else if let Some(popup) = &self.toast_history {
            frame.render_widget(Dim, rows[1]);
            popup.render(frame, frame.area(), self.toasts.history(), &self.clock, c);
        } else if let Some(popup) = &self.folder_picker {
            frame.render_widget(Dim, rows[1]);
            popup.render(frame, frame.area(), c);
        }

        // Above every popup and its `Dim`, confined to the view region so never over the footer.
        // Hidden while the history is open, which lists them in full.
        if self.toast_history.is_none() {
            crate::toast::render(frame, rows[1], &self.toasts, c);
        }

        // Last, so cells a popup `Clear`ed also land on the Colour Theme.
        c.paint_base(frame.buffer_mut());
    }
}

/// The screen drawn in place of the whole Shell while the frame is under the 96 × 24 floor
/// (ADR-0050): the title and the current and minimum size, centred, and nothing else. No View
/// has a layout narrower than Medium, so there is nothing smaller to fall back to.
fn draw_too_small(frame: &mut Frame<'_>, c: &Colours) {
    let area = frame.area();
    let size = crate::msg::tui_too_small_size(
        &area.width.to_string(),
        &area.height.to_string(),
        &MIN_COLUMNS.to_string(),
        &MIN_ROWS.to_string(),
    );
    let lines = vec![
        Line::from(crate::msg::tui_too_small_title())
            .style(Style::default().add_modifier(Modifier::BOLD)),
        Line::from(size).style(c.muted()),
    ];
    let [_, middle, _] = Layout::vertical([
        Constraint::Min(0),
        Constraint::Length(2),
        Constraint::Min(0),
    ])
    .areas(area);
    frame.render_widget(Paragraph::new(lines).alignment(Alignment::Center), middle);
    c.paint_base(frame.buffer_mut());
}

/// The configuration file's `path` fitted to `room` columns: the full path with `home` as `~`
/// when it fits, else as many trailing folders as fit behind `\u{2026}/`, and never less than
/// `\u{2026}/<file name>`, which wins over the hints when even that is too long.
fn fit_configuration_path(path: &Path, home: Option<&Path>, room: usize) -> String {
    let full = lib_shell::explorer::under_home(path, home);
    if full.chars().count() <= room {
        return full;
    }
    let parts: Vec<_> = path
        .components()
        .filter_map(|part| match part {
            std::path::Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    let name = parts.last().cloned().unwrap_or_default();
    for kept in (1..parts.len()).rev() {
        let tail = parts[parts.len() - kept..].join("/");
        let candidate = format!("\u{2026}/{tail}");
        if candidate.chars().count() <= room {
            return candidate;
        }
    }
    format!("\u{2026}/{name}")
}

/// The name of the file at `path`, or the whole path if it names none.
fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// Joins hint items into one flat string, for the dimmed footer a popup shows (which styles the
/// whole bar the same, so it needs no per-key spans).
fn hint_text(hints: &[(&str, String)]) -> String {
    hints
        .iter()
        .map(|(key, label)| format!("{key} {label}"))
        .collect::<Vec<_>>()
        .join(HINT_SEPARATOR)
}

/// Routes a key while the Toast history popup is open: it only scrolls and closes.
fn map_toast_history_key(key: KeyEvent) -> Option<Action> {
    match key.code {
        KeyCode::Esc => Some(Action::CloseToastHistory),
        KeyCode::Down | KeyCode::Char('j') => Some(Action::ToastHistoryScroll(true)),
        KeyCode::Up | KeyCode::Char('k') => Some(Action::ToastHistoryScroll(false)),
        _ => None,
    }
}

/// The built-in Colour Theme `id` names, ignoring case.
fn colour_theme_id(id: &str) -> Option<&'static str> {
    lib_colour_theme::ColourTheme::built_in()
        .iter()
        .map(|theme| theme.id)
        .find(|known| known.eq_ignore_ascii_case(id))
}

/// What the TUI does with a palette effect once its gate lets it through: [`run_table`]'s answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TuiRun {
    /// It runs this Action.
    Action(Action),
    /// The TUI has no run for it yet (#805).
    NotBuilt,
    /// A key the TUI keeps that the palette never runs: it moves focus, enters a mode or acts on
    /// the input.
    Kept,
}

/// The event loop's signal listener: `SIGHUP`, which the terminal sends as its window closes or
/// its session logs out, and `SIGTERM`, which a shutdown or `kill` sends. Either ends the TUI as
/// `:exit` does (#1928); without it the default action ends the process before the quit runs.
struct HangUps {
    #[cfg(unix)]
    hangup: Option<tokio::signal::unix::Signal>,
    #[cfg(unix)]
    terminate: Option<tokio::signal::unix::Signal>,
}

impl HangUps {
    /// Listens for both signals. One that can't be listened for is logged and left to its default.
    fn listen() -> Self {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{SignalKind, signal};
            let listen = |kind: SignalKind| {
                signal(kind)
                    .inspect_err(|error| {
                        tracing::warn!(%error, ?kind, "Can't listen for a signal; it ends the TUI unsaved");
                    })
                    .ok()
            };
            Self {
                hangup: listen(SignalKind::hangup()),
                terminate: listen(SignalKind::terminate()),
            }
        }
        #[cfg(not(unix))]
        Self {}
    }

    /// Waits for the next hang-up or termination; never, with nothing listened for.
    async fn next(&mut self) {
        #[cfg(unix)]
        {
            async fn received(signal: Option<&mut tokio::signal::unix::Signal>) -> Option<()> {
                match signal {
                    Some(signal) => signal.recv().await,
                    None => std::future::pending().await,
                }
            }
            tokio::select! {
                Some(()) = received(self.hangup.as_mut()) => return,
                Some(()) = received(self.terminate.as_mut()) => return,
                else => {}
            }
        }
        std::future::pending::<()>().await;
    }
}

/// What `effect` runs, with the palette's `arguments` and under `config`: the one table both the
/// palette's run ([`Shell::run_effect`], after its gate) and its "not yet built" answer
/// (`crate::palette::not_yet_built`) read, so what the palette lists can't drift from what runs.
/// A module Command is found by its command name, never its chord, so `config` changes only the
/// Units keymap's Arguments, not the answer's kind.
pub(crate) fn run_table(
    effect: &crate::palette::Effect,
    arguments: &[ArgumentValue],
    config: &KeyBindingConfig,
) -> TuiRun {
    let run = |action: Option<Action>| action.map_or(TuiRun::NotBuilt, TuiRun::Action);
    match effect {
        PaletteEffect::Shell(command) => match command {
            ShellCommand::Open => TuiRun::Action(Action::OpenLedger(None)),
            ShellCommand::New => TuiRun::Action(Action::NewLedger(None)),
            ShellCommand::Close => TuiRun::Action(Action::CloseLedger),
            ShellCommand::Exit => TuiRun::Action(Action::GracefulQuit),
            ShellCommand::Help => TuiRun::Action(Action::OpenHelp),
            ShellCommand::ToastHistory => TuiRun::Action(Action::OpenToastHistory),
            ShellCommand::ToastsToggle => TuiRun::Action(Action::ToggleToasts),
            ShellCommand::ToastsTest => TuiRun::Action(Action::TestToasts),
            ShellCommand::Jump(noun) => run(built_view(*noun)),
            // The TUI has no sidebar.
            ShellCommand::ToggleRail => TuiRun::NotBuilt,
            // Written out so a new Shell Command can't fall through unrun.
            ShellCommand::Command
            | ShellCommand::FocusPrevious
            | ShellCommand::FocusNext
            | ShellCommand::Back
            | ShellCommand::Undo
            | ShellCommand::Redo
            | ShellCommand::ChangeDataFolder
            | ShellCommand::Insert
            | ShellCommand::Move(_)
            | ShellCommand::Select => TuiRun::Kept,
        },
        PaletteEffect::Client { effect, .. } => match effect {
            ClientCommand::OpenSettingsPage(page) => {
                TuiRun::Action(Action::OpenSettingsPage(SettingsPage::from(*page)))
            }
            ClientCommand::Module { page, command } => {
                run(module_action(*page, command, arguments, config))
            }
            ClientCommand::Colour { .. } => TuiRun::NotBuilt,
        },
    }
}

/// The View a jump to `noun` opens, for the screens the TUI draws.
fn built_view(noun: Noun) -> Option<Action> {
    match noun {
        Noun::Dashboard => Some(Action::OpenDashboard),
        Noun::Settings => Some(Action::OpenSettings),
        Noun::Accounts => Some(Action::OpenAccounts),
        Noun::Categories => Some(Action::OpenCategories),
        _ => None,
    }
}

/// Whether the TUI draws `noun` as a placeholder ([`placeholder_view`]), which a Command not yet
/// built that shows it shows (`lib_shell::Verdict::Placeholder`): the palette is built with it.
pub(crate) fn placeholder(noun: Noun) -> bool {
    placeholder_view(noun).is_some()
}

/// The View standing in for a screen the TUI hasn't built, for the ones it has a View for: a
/// placeholder box, or the wireframe Tags and Payees Views. `None` for the rest, which show the
/// "not yet built" Dialog instead.
fn placeholder_view(noun: Noun) -> Option<Action> {
    match noun {
        Noun::Transactions => Some(Action::OpenTransactions),
        Noun::Budgets => Some(Action::OpenBudgets),
        Noun::Reports => Some(Action::OpenReports),
        Noun::BalanceChecks => Some(Action::OpenBalanceChecks),
        Noun::Tags => Some(Action::OpenTags),
        Noun::Payees => Some(Action::OpenPayees),
        _ => None,
    }
}

/// What a module Command the TUI hosts runs: a Units Command on the Units View, as its key there
/// does or with the Unit the palette named, an AI assistants Command on its page, as its key there
/// does or with the Assistant named (#1794), and the Sync server and Backups keys on their pages
/// (#898). A key's command has no `arguments`.
fn module_action(
    page: crate::palette::ModulePage,
    command: &str,
    arguments: &[ArgumentValue],
    config: &KeyBindingConfig,
) -> Option<Action> {
    use lib_settings::{BackupsEvent, SyncServerEvent, keymap as settings_keymap};
    let lib_shell::ActiveView::Settings(page) = page else {
        return None;
    };
    let page_command = match page {
        lib_settings::SettingsPage::Units => {
            let event =
                lib_units::keymap::units_page_keymap(config).palette_event(command, arguments)?;
            return Some(match event {
                // The palette's `units new` adds a Unit whatever is selected, as before.
                lib_units::presenter::UnitsPageEvent::New => Action::OpenNewUnitPopup,
                event => Action::RunUnitsCommand(event),
            });
        }
        lib_settings::SettingsPage::AiAssistants => {
            let event = lib_assistant::keymap::assistants_page_keymap(config)
                .palette_event(command, arguments)?;
            return Some(Action::RunAssistantsCommand(event));
        }
        lib_settings::SettingsPage::Permissions => {
            let event = lib_assistant::keymap::permissions_page_keymap(config)
                .palette_event(command, arguments)?;
            return Some(Action::RunPermissionsCommand(event));
        }
        lib_settings::SettingsPage::SyncServer => PageCommand::Sync(
            match settings_keymap::sync_server_keymap(config).event_for(command)? {
                // Sync now has no run yet: its page's own key says so.
                SyncServerEvent::SyncNow => return None,
                SyncServerEvent::Edit => SyncCommand::Edit,
            },
        ),
        lib_settings::SettingsPage::Backups => PageCommand::Backup(
            match settings_keymap::backups_keymap(config).event_for(command)? {
                BackupsEvent::EditGit => BackupCommand::Git,
                // No run yet: their page's own keys say so.
                BackupsEvent::BackupNow | BackupsEvent::ExportLedger => return None,
            },
        ),
        _ => return None,
    };
    Some(Action::RunSettingsCommand(page_command))
}

/// Offers `key` to the "not yet built" Dialog, through the Dialog keymap; whether it closed.
fn not_yet_built_key(
    dialog: &mut NotYetBuiltPresenter,
    key: KeyEvent,
    keymap: &Keymap<DialogCommand>,
) -> bool {
    let event = match crate::keys::chord(key).and_then(|chord| keymap.event(&chord)) {
        Some(DialogCommand::Select) => NotYetBuiltEvent::Input(DialogInput::Select),
        Some(DialogCommand::Back) => NotYetBuiltEvent::Cancel,
        _ => return false,
    };
    let mut router = Closing(false);
    dialog.handle(event, &mut router);
    router.0
}

/// Notes whether the "not yet built" Dialog asked to close.
struct Closing(bool);

impl lib_toast::Notify for Closing {
    fn notify(&mut self, _notice: Notice) {}
}

impl DialogRouter<()> for Closing {
    fn close(&mut self, _outcome: Option<()>) {
        self.0 = true;
    }
}

/// A key the Shell keeps in NORMAL mode ([`Shell::global_key`]).
#[derive(Debug, Clone, PartialEq)]
enum GlobalKey {
    Action(Action),
    /// A lone `g` arms the View-jump leader.
    ArmLeader,
}

/// `Ctrl+C` — the one key that always quits immediately, regardless of the active view.
fn is_hard_quit(key: KeyEvent) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL) && matches!(key.code, KeyCode::Char('c'))
}

/// Parses the base-key token of a `KeyBindingConfig` key spec (case-insensitive). A single
/// Unicode character is taken literally (`"?"`, `":"`, `"c"`); anything else must name one of
/// the small set of non-printable keys the truly-global set actually uses.
fn key_code_for_token(token: &str) -> Option<KeyCode> {
    let mut chars = token.chars();
    if let (Some(only), None) = (chars.next(), chars.next()) {
        return Some(KeyCode::Char(only));
    }
    match token.to_ascii_lowercase().as_str() {
        "esc" | "escape" => Some(KeyCode::Esc),
        "enter" | "return" => Some(KeyCode::Enter),
        "tab" => Some(KeyCode::Tab),
        "backspace" => Some(KeyCode::Backspace),
        "up" => Some(KeyCode::Up),
        "down" => Some(KeyCode::Down),
        "left" => Some(KeyCode::Left),
        "right" => Some(KeyCode::Right),
        "home" => Some(KeyCode::Home),
        "end" => Some(KeyCode::End),
        "pagedown" => Some(KeyCode::PageDown),
        "pageup" => Some(KeyCode::PageUp),
        _ => None,
    }
}

/// Parses one modifier token of a `KeyBindingConfig` key spec (case-insensitive).
fn key_modifier_for_token(token: &str) -> Option<KeyModifiers> {
    match token.to_ascii_lowercase().as_str() {
        "ctrl" | "control" => Some(KeyModifiers::CONTROL),
        "alt" => Some(KeyModifiers::ALT),
        "shift" => Some(KeyModifiers::SHIFT),
        "super" | "cmd" => Some(KeyModifiers::SUPER),
        _ => None,
    }
}

/// Whether `key` matches a `KeyBindingConfig` key-spec string (e.g. `"esc"`, `"?"`,
/// `"ctrl+c"`) -- the string format `KeyBindingConfig`'s own doc leaves opaque, parsed here
/// since `bin-tui` is the consumer that owns a `crossterm::event::KeyEvent` to compare
/// against. Segments before the last `+` name modifiers, which `key` must *contain* (extra
/// held modifiers are tolerated, matching every hardcoded check this replaces, e.g.
/// `is_hard_quit`'s own `.contains(CONTROL)`); the last segment names the base key. A spec
/// with no modifier segments ignores `key`'s own modifiers entirely -- a shifted character
/// (`?`, `:`) already encodes its own shift-ness in `KeyCode::Char`, so also requiring
/// `KeyModifiers::SHIFT` would double up (the previous hardcoded `is_open_help`/`Esc` checks
/// worked the same way). An unparseable spec (an empty string, an unknown named key) matches
/// nothing rather than panicking -- `KeyBindingConfig::validate` doesn't check key strings
/// are parseable, only that `super_key` is recognised and no two commands share a key.
fn key_binding_matches(key: KeyEvent, spec: &str) -> bool {
    let mut tokens: Vec<&str> = spec.split('+').map(str::trim).collect();
    let Some(base_token) = tokens.pop() else {
        return false;
    };
    let Some(base) = key_code_for_token(base_token) else {
        return false;
    };
    if key.code != base {
        return false;
    }
    tokens
        .into_iter()
        .all(|token| key_modifier_for_token(token).is_some_and(|m| key.modifiers.contains(m)))
}

/// `Q` — quits the app from anywhere the command popup/unit forms aren't intercepting keys,
/// matching the footer's `docs/ux/tui-mockups/01-shell/README.md` global keybind table (`Q` quit, distinct from
/// its still-unbuilt lowercase `q` "close view" sibling) and the popup's own `quit` command.
/// Unlike [`is_hard_quit`] (`Ctrl+C`), this doesn't fire mid-chord or while a popup is open —
/// there, `Q` is ordinary filter/chord input instead.
fn is_quit(key: KeyEvent) -> bool {
    matches!(key.code, KeyCode::Char('Q'))
}

/// `q` (lowercase) — quits the app from anywhere the command popup/unit forms aren't
/// intercepting keys, identically to [`is_quit`]'s `Q` today, but through its own
/// [`Action::GracefulQuit`] so a future confirm-before-quit check only needs to change that
/// one match arm. Distinct from [`is_quit`] since crossterm reports `Shift+q` as `Char('Q')`
/// regardless of which one physically fired.
fn is_graceful_quit(key: KeyEvent) -> bool {
    matches!(key.code, KeyCode::Char('q'))
}

/// Routes a key while the base unit guard is open: typing goes to its confirmation, `enter`
/// confirms, `ctrl p` goes to Settings › Units' price sources instead, and `esc` cancels.
fn map_settings_popup_key(key: KeyEvent) -> Option<Action> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    match key.code {
        KeyCode::Esc => Some(Action::CloseSettingsPopup),
        KeyCode::Enter => Some(Action::ConfirmBaseUnit),
        KeyCode::Backspace => Some(Action::BaseUnitGuardBackspace),
        KeyCode::Char('p') if ctrl => Some(Action::OpenSettingsPage(SettingsPage::Units)),
        KeyCode::Char(ch) if !ctrl => Some(Action::BaseUnitGuardInput(ch)),
        _ => None,
    }
}

/// Routes a key while the colour list popup is open: `j`/`k` preview, `Enter` keeps, `Esc`
/// reverts.
fn map_colour_popup_key(key: KeyEvent) -> Option<Action> {
    match key.code {
        KeyCode::Char('j') | KeyCode::Down => Some(Action::ColourPopupDown),
        KeyCode::Char('k') | KeyCode::Up => Some(Action::ColourPopupUp),
        KeyCode::Enter => Some(Action::ColourPopupKeep),
        KeyCode::Esc => Some(Action::ColourPopupRevert),
        _ => None,
    }
}

/// The next write call the Assistants' server sends; `None`, which disables the event loop's
/// branch, with no server or once it has gone.
async fn next_write(writes: Option<&mut lib_mcp::WriteCalls>) -> Option<lib_mcp::WriteCall> {
    writes?.recv().await
}

/// The name of the next Assistant the Assistants' server sends a use of; `None`, which disables
/// the event loop's branch, with no server or once it has gone.
async fn next_use(uses: &mut Option<lib_mcp::Uses>) -> Option<String> {
    uses.as_mut()?.recv().await
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_configuration_path_fits_the_room_the_hints_leave() {
        let home = Path::new("/home/ian");
        let file = Path::new("/home/ian/.config/personal-ledger/personal-ledger.conf");
        let fit = |room| fit_configuration_path(file, Some(home), room);
        let full = "~/.config/personal-ledger/personal-ledger.conf";
        assert_eq!(fit(full.chars().count()), full);
        assert_eq!(fit(200), full);
        // `~/` and `…/` are as long, so the first fall is to the last folder and the file.
        assert_eq!(
            fit(full.chars().count() - 1),
            "\u{2026}/personal-ledger/personal-ledger.conf"
        );
        assert_eq!(fit(38), "\u{2026}/personal-ledger/personal-ledger.conf");
        let deep = Path::new("/home/ian/a/bb/ccc/personal-ledger.conf");
        assert_eq!(
            fit_configuration_path(deep, Some(home), 29),
            "\u{2026}/bb/ccc/personal-ledger.conf"
        );
        assert_eq!(
            fit_configuration_path(deep, Some(home), 26),
            "\u{2026}/ccc/personal-ledger.conf"
        );
        assert_eq!(fit(26), "\u{2026}/personal-ledger.conf");
        assert_eq!(fit(5), "\u{2026}/personal-ledger.conf");
    }

    use lib_toast::Toast;
    use ratatui::{Terminal, backend::TestBackend};

    use super::*;
    use crate::units::SAMPLE_DAY;
    use lib_viper::assistant::{ToolFailure, WriteAnswer};

    /// The Clock every test's Shell reads: the sample seed's day, so no test reads the real time.
    fn test_clock() -> Clock {
        Clock::fixed(SAMPLE_DAY)
    }

    /// A `Shell` with a Ledger open on the sample seed's Units in memory, as most tests need.
    fn opened() -> Shell {
        opened_with(KeyBindingConfig::default())
    }

    /// How many Commands `docs/commands.md` lists: its table rows with a Command, not a key alone.
    fn reference_command_total() -> usize {
        lib_commands::reference::reference().commands.len()
    }

    #[test]
    fn at_rest_the_palette_lists_every_command_of_the_reference_with_or_without_a_ledger() {
        crate::locale::init_for_tests();
        for (mut shell, ledger) in [
            (Shell::new(test_clock()), "no Ledger open"),
            (opened(), "a Ledger open"),
        ] {
            press(&mut shell, &[KeyCode::Char(':')]);
            let model = shell
                .palette
                .view_model(&shell.palette_keymap, &shell.dialog_keymap)
                .expect("`:` opens the palette");
            assert_eq!(model.input.text, "", "{ledger}");
            let listed = model
                .rows
                .iter()
                .filter(|row| matches!(row, lib_shell::PaletteRow::Entry(_)))
                .count();
            assert_eq!(listed, reference_command_total(), "{ledger}");
        }
    }

    /// The palette lists the Commands that need a Ledger as Unavailable while none is open, and
    /// shows them available once a Ledger opens, across repeated opens, replacing one Ledger with
    /// another, and closing the Ledger again.
    #[test]
    fn the_palette_follows_the_open_ledger_across_opens_and_replacements() {
        crate::locale::init_for_tests();
        let dir = tempfile::TempDir::new().unwrap();
        let first = dir.path().join("household.pldb");
        let second = dir.path().join("other.pldb");
        let mut shell = Shell::new(test_clock());

        for _ in 0..2 {
            assert!(
                needing_a_ledger(&mut shell) > 0,
                "no Ledger open, yet no module Command needs one"
            );
        }

        shell.update(Action::NewLedger(Some(first)));
        assert_eq!(
            needing_a_ledger(&mut shell),
            0,
            "a Ledger is open, yet Commands need one"
        );

        shell.update(Action::NewLedger(Some(second)));
        assert_eq!(
            needing_a_ledger(&mut shell),
            0,
            "a Ledger replaced another, yet Commands need one"
        );

        shell.update(Action::CloseLedger);
        assert!(
            needing_a_ledger(&mut shell) > 0,
            "the Ledger is closed, yet no module Command needs one"
        );
    }

    /// How many palette rows are Unavailable for want of an Open Ledger, as the palette opens now.
    fn needing_a_ledger(shell: &mut Shell) -> usize {
        shell.update(Action::OpenCommandPopup);
        let model = shell
            .palette
            .view_model(&shell.palette_keymap, &shell.dialog_keymap)
            .expect("`:` opens the palette");
        shell.palette.close();
        model
            .rows
            .iter()
            .filter(|row| {
                matches!(row, lib_shell::PaletteRow::Entry(entry)
                    if entry.unavailable == Some(lib_shell::Unavailable::NoOpenLedger))
            })
            .count()
    }

    /// `:new` asks nothing, so the Ledger is named for its file, has no Owner and starts its
    /// Financial Year in the Locale's month, January in en-US (ADR-0061).
    #[test]
    fn new_names_the_ledger_for_its_file_with_no_owner_and_the_locales_year() {
        crate::locale::init_for_tests();
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("household.pldb");
        let mut shell = opened();

        shell.update(Action::NewLedger(Some(path.clone())));

        let storage = lib_database::open_storage(&path).expect("the new Ledger opens");
        let row = storage.ledger.row();
        assert_eq!(row.name.as_str(), "household");
        assert_eq!(row.owner, None);
        assert_eq!(
            row.financial_year_start,
            lib_core::FinancialYearStart::JANUARY
        );
    }

    /// The bound Assistant Tools, whose domains a test hosting lists.
    fn assistant_tools() -> Arc<lib_database::AssistantTools> {
        Arc::new(lib_database::AssistantTools::bound(test_clock()))
    }

    /// Hosting over a fake server and file that record which Ledger the server was told of, and
    /// the bound tools, whose domains it lists.
    fn recording_hosting(enabled: bool) -> (AssistantHosting, Rc<lib_assistant::fake::FakeServer>) {
        use lib_assistant::fake::{FakeServer, FixedMint, InMemoryAssistantsFile, RecordingSwitch};
        let server = Rc::new(FakeServer::default());
        let (_writes, calls) = lib_mcp::write_channel();
        let hosting = AssistantHosting::detached()
            .with_file(Rc::new(InMemoryAssistantsFile::holding(Vec::new())))
            .with_mint(Rc::new(FixedMint([7; 32])))
            .with_server(server.clone())
            .with_writes(calls, assistant_tools())
            .with_switch(Rc::new(RecordingSwitch::default()))
            .with_enabled(enabled);
        (hosting, server)
    }

    /// An Assistant's `add_tag` for the Ledger open, as the server sends it, with the reply.
    fn assistant_add(
        ledger: &str,
        name: &str,
    ) -> (
        lib_mcp::WriteCall,
        tokio::sync::oneshot::Receiver<WriteAnswer>,
    ) {
        lib_mcp::WriteCall::new(
            "add_tag",
            serde_json::json!({ "name": name }),
            PathBuf::from(ledger),
            "Claude Code",
        )
    }

    /// A Shell on the sample stores as `test.pldb`, hosting Assistants whose writes it runs.
    fn writing_shell() -> (Shell, lib_database::SharedStores) {
        crate::locale::init_for_tests();
        let (hosting, _server) = recording_hosting(false);
        let (_writes, calls) = lib_mcp::write_channel();
        let hosting = hosting.with_writes(calls, assistant_tools());
        let (stores, _) = Stores::fake(lib_database::FakeStores::sample(SAMPLE_DAY));
        let shell = Shell::new(test_clock())
            .with_assistants(hosting, assistant_tools())
            .with_open_ledger("test.pldb", stores);
        let shared = shell
            .ledger
            .as_ref()
            .map(|ledger| ledger.units.stores.clone())
            .expect("a Ledger is open");
        (shell, shared)
    }

    fn stored_tag_names(stores: &lib_database::SharedStores) -> Vec<String> {
        stores
            .tags
            .borrow()
            .tags()
            .tags()
            .into_iter()
            .map(|tag| tag.name)
            .collect()
    }

    #[test]
    fn an_assistants_write_runs_on_the_ledgers_stores_and_toasts_naming_the_assistant() {
        let (mut shell, stores) = writing_shell();
        let (call, mut answer) = assistant_add("test.pldb", "holiday");

        shell.run_assistant_write(call);

        let Ok(Ok(row)) = answer.try_recv() else {
            panic!("the add is answered as written");
        };
        assert_eq!(row["name"], serde_json::json!("holiday"));
        assert!(stored_tag_names(&stores).contains(&"holiday".to_string()));
        assert!(
            toasts(&shell)
                .contains(&(ToastKind::Info, "Claude Code added Tag holiday".to_string())),
            "{:?}",
            toasts(&shell)
        );
    }

    #[test]
    fn an_assistants_write_for_another_ledger_is_refused_and_writes_nothing() {
        let (mut shell, stores) = writing_shell();
        let before = stored_tag_names(&stores);
        let (call, mut answer) = assistant_add("other.pldb", "holiday");

        shell.run_assistant_write(call);

        assert_eq!(
            answer.try_recv().ok(),
            Some(Err(ToolFailure::LedgerChanged))
        );
        assert_eq!(stored_tag_names(&stores), before);
        assert!(
            toasts(&shell).is_empty(),
            "a refused change raises no Toast"
        );
    }

    #[test]
    fn the_palettes_assistants_rotate_opens_rotate_token_on_the_assistant_named() {
        use lib_assistant::fake::{FakeServer, FixedMint, InMemoryAssistantsFile, RecordingSwitch};
        crate::locale::init_for_tests();
        let file = Rc::new(InMemoryAssistantsFile::default());
        for name in ["Claude Code", "Desk"] {
            lib_assistant::AddAssistant {
                name: name.into(),
                today: SAMPLE_DAY,
            }
            .run(&*file, &FixedMint([1; 32]), &FakeServer::default())
            .expect("the in-memory file keeps it");
        }
        let hosting = AssistantHosting::detached()
            .with_file(file)
            .with_mint(Rc::new(FixedMint([7; 32])))
            .with_server(Rc::new(FakeServer::default()))
            .with_writes(lib_mcp::write_channel().1, assistant_tools())
            .with_switch(Rc::new(RecordingSwitch::default()))
            .with_enabled(false);
        let (stores, _) = Stores::fake(lib_database::FakeStores::sample(SAMPLE_DAY));
        let mut shell = Shell::new(test_clock())
            .with_assistants(hosting, assistant_tools())
            .with_open_ledger("test.pldb", stores);

        let action = ran(&mut shell, "assistants rotate desk").expect("the Command runs");
        shell.update(action);

        assert!(shell.assistants.borrow().dialog_open());
        let frame = drawn(&mut shell);
        assert!(frame.contains("Rotate token for Desk?"), "{frame}");
    }

    /// A Shell on the Sample Ledger as `test.pldb`, whose Claude Code reads every served domain,
    /// on a device that knows only `names`.
    fn permissions_shell(names: &[&str]) -> Shell {
        permissions_shell_counted(names).0
    }

    /// `permissions_shell` and the count of the Ledger's commits.
    fn permissions_shell_counted(names: &[&str]) -> (Shell, Rc<Cell<usize>>) {
        use lib_assistant::fake::{FakeServer, FixedMint, InMemoryAssistantsFile, RecordingSwitch};
        crate::locale::init_for_tests();
        let file = Rc::new(InMemoryAssistantsFile::default());
        for name in names {
            lib_assistant::AddAssistant {
                name: (*name).into(),
                today: SAMPLE_DAY,
            }
            .run(&*file, &FixedMint([1; 32]), &FakeServer::default())
            .expect("the in-memory file keeps it");
        }
        let hosting = AssistantHosting::detached()
            .with_file(file)
            .with_mint(Rc::new(FixedMint([7; 32])))
            .with_server(Rc::new(FakeServer::default()))
            .with_writes(lib_mcp::write_channel().1, assistant_tools())
            .with_switch(Rc::new(RecordingSwitch::default()))
            .with_enabled(false);
        let (stores, commits) = Stores::fake(lib_database::FakeStores::sample(SAMPLE_DAY));
        let shell = Shell::new(test_clock())
            .with_assistants(hosting, assistant_tools())
            .with_open_ledger("test.pldb", stores);
        (shell, commits)
    }

    /// Settings › Permissions open with the page focused.
    fn on_permissions(shell: &mut Shell) {
        let action = ran(shell, "settings permissions").expect("the Command runs");
        shell.update(action);
        if !drawn(shell).contains("ON THIS LEDGER") {
            press(shell, &[KeyCode::Enter]);
        }
    }

    /// The Open Ledger's Permissions, as stored.
    fn stored_permissions(shell: &Shell) -> Vec<lib_assistant::AssistantPermission> {
        shell
            .ledger
            .as_ref()
            .map(|ledger| ledger.ports.assistant_permissions().borrow().list())
            .unwrap_or_default()
    }

    #[test]
    fn settings_permissions_lists_the_devices_assistants_and_a_name_it_doesnt_know() {
        let mut shell = permissions_shell(&["Desk"]);
        on_permissions(&mut shell);

        let frame = drawn(&mut shell);
        assert!(
            row_of(&frame, "Claude Code").contains("not on this device"),
            "{frame}"
        );
        assert!(row_of(&frame, "Desk").contains("no access"), "{frame}");
        assert!(frame.contains("CLAUDE CODE ON THIS LEDGER"), "{frame}");
    }

    #[test]
    fn a_level_set_on_an_assistant_with_no_permission_creates_it() {
        let mut shell = permissions_shell(&["Claude Code", "Desk"]);
        on_permissions(&mut shell);
        assert_eq!(stored_permissions(&shell).len(), 1);

        press(
            &mut shell,
            &[KeyCode::Char('j'), KeyCode::Tab, KeyCode::Char('l')],
        );

        let stored = stored_permissions(&shell);
        assert_eq!(stored.len(), 2, "Desk has a Permission now");
        assert!(stored.iter().any(|permission| permission.name == "Desk"));
        assert!(row_of(&drawn(&mut shell), "Desk").contains("read"));
    }

    #[test]
    fn approve_changes_is_refused_until_a_domain_is_read_and_write() {
        let mut shell = permissions_shell(&["Claude Code"]);
        on_permissions(&mut shell);

        press(&mut shell, &[KeyCode::Char('a')]);
        assert!(
            toasts(&shell)
                .iter()
                .any(|(_, text)| text.contains("Read & write")),
            "{:?}",
            toasts(&shell)
        );
        assert_eq!(
            stored_permissions(&shell)[0].approve,
            lib_assistant::Approval::Ask
        );
    }

    #[test]
    fn x_removes_the_selected_permission_through_its_dialog() {
        let mut shell = permissions_shell(&["Claude Code"]);
        on_permissions(&mut shell);

        press(&mut shell, &[KeyCode::Char('x')]);
        let frame = drawn(&mut shell);
        assert!(frame.contains("Remove"), "{frame}");
        press(&mut shell, &[KeyCode::Esc]);
        assert_eq!(stored_permissions(&shell).len(), 1, "Esc keeps it");

        press(&mut shell, &[KeyCode::Char('x'), KeyCode::Enter]);
        assert!(stored_permissions(&shell).is_empty());
        assert!(
            toasts(&shell)
                .iter()
                .any(|(_, text)| text == "Removed Claude Code from test.pldb"),
            "{:?}",
            toasts(&shell)
        );
    }

    #[test]
    fn removing_a_permission_is_one_commit() {
        let (mut shell, commits) = permissions_shell_counted(&["Claude Code"]);
        on_permissions(&mut shell);
        press(&mut shell, &[KeyCode::Char('x')]);
        let before = commits.get();

        press(&mut shell, &[KeyCode::Enter]);

        assert_eq!(commits.get(), before + 1);
    }

    #[test]
    fn the_palettes_permissions_remove_opens_the_dialog_on_the_assistant_named() {
        let mut shell = permissions_shell(&["Desk"]);
        let action = ran(&mut shell, "permissions remove claude code").expect("the Command runs");
        shell.update(action);
        press(&mut shell, &[KeyCode::Enter]);
        assert!(stored_permissions(&shell).is_empty());
    }

    #[test]
    fn with_no_ledger_open_a_permissions_command_is_refused() {
        crate::locale::init_for_tests();
        let mut shell = Shell::new(test_clock());
        shell.update(Action::RunPermissionsCommand(
            lib_assistant::presenter::PermissionsPageEvent::Remove,
        ));
        assert_ne!(shell.view.id(), ViewId::Settings);
    }

    #[test]
    fn the_assistants_server_is_told_each_ledger_opened_and_closed_and_stops_on_quit() {
        crate::locale::init_for_tests();
        let (hosting, server) = recording_hosting(true);
        let (stores, _) = Stores::fake(lib_database::FakeStores::sample(SAMPLE_DAY));
        let mut shell = Shell::new(test_clock())
            .with_assistants(hosting, assistant_tools())
            .with_open_ledger("test.pldb", stores);
        shell.bring_up_assistants();
        assert!(matches!(
            lib_assistant::AssistantServer::status(&*server),
            lib_assistant::ServerStatus::On { .. }
        ));

        shell.update(Action::CloseLedger);
        shell.quit();

        assert_eq!(
            server.ledgers(),
            [None, Some(PathBuf::from("test.pldb")), None, None]
        );
        assert_eq!(
            lib_assistant::AssistantServer::status(&*server),
            lib_assistant::ServerStatus::Off
        );
    }

    #[tokio::test]
    async fn a_use_the_server_sends_dates_the_open_ledgers_permission_once_a_day() {
        crate::locale::init_for_tests();
        let (hosting, _server) = recording_hosting(true);
        let (sender, uses) = lib_mcp::use_channel();
        let hosting = hosting.with_used(uses);
        let (stores, commits) = Stores::fake(lib_database::FakeStores::sample(SAMPLE_DAY));
        let mut shell = Shell::new(test_clock())
            .with_assistants(hosting, assistant_tools())
            .with_open_ledger("test.pldb", stores);
        let permissions = shell
            .ledger
            .as_ref()
            .map(|ledger| ledger.ports.assistant_permissions())
            .expect("a Ledger is open");
        let before = commits.get();

        for name in ["Claude Code", "Claude Code", "Desk"] {
            sender.used(name);
            let used = next_use(&mut shell.assistant_uses)
                .await
                .expect("the server sends the use");
            shell.record_assistant_use(used);
        }

        let kept = permissions.borrow().list();
        assert_eq!(kept.len(), 1, "a use never grants a Permission");
        assert_eq!(kept[0].name, "Claude Code");
        assert_eq!(kept[0].last_used, Some(test_clock().today()));
        assert_eq!(
            commits.get(),
            before + 1,
            "a second use the same day, and one with no Permission, write nothing"
        );
    }

    #[test]
    fn with_no_ledger_open_a_use_writes_nothing() {
        crate::locale::init_for_tests();
        let mut shell = Shell::new(test_clock());

        shell.record_assistant_use("Claude Code".to_string());

        assert!(shell.ledger.is_none());
    }

    #[test]
    fn a_switched_off_server_is_not_started_at_launch() {
        crate::locale::init_for_tests();
        let (hosting, server) = recording_hosting(false);
        let mut shell = Shell::new(test_clock()).with_assistants(hosting, assistant_tools());

        shell.bring_up_assistants();

        assert_eq!(
            lib_assistant::AssistantServer::status(&*server),
            lib_assistant::ServerStatus::Off
        );
    }

    #[test]
    fn a_failed_launch_start_raises_an_error_toast() {
        crate::locale::init_for_tests();
        let (hosting, server) = recording_hosting(true);
        server.answer(Some(lib_assistant::Reason::AddrInUse));
        let mut shell = Shell::new(test_clock()).with_assistants(hosting, assistant_tools());

        shell.bring_up_assistants();

        assert!(
            shell
                .toasts
                .visible()
                .iter()
                .any(|toast| toast.kind() == ToastKind::Error)
        );
    }

    #[test]
    fn a_hang_up_quits_through_the_action_channel() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.hang_up();
        assert!(
            !shell.should_quit,
            "nothing runs until the event loop takes it"
        );
        shell.handle_pending_actions();
        assert!(shell.should_quit);
    }

    #[test]
    fn quitting_remembers_the_open_ledger_and_close_then_quit_forgets_it() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.quit();
        assert_eq!(shell.last_ledger(), Some(Path::new("test.pldb")));

        let mut shell = opened();
        shell.update(Action::CloseLedger);
        shell.quit();
        assert_eq!(shell.last_ledger(), None);
    }

    #[test]
    fn quitting_remembers_the_view_showing_by_its_start_view_word() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.update(Action::OpenPayees);
        shell.quit();
        assert_eq!(shell.quit_view(), Some("payees"));

        let mut shell = opened();
        shell.update(Action::OpenSettings);
        shell.quit();
        assert_eq!(shell.quit_view(), Some("settings"));

        let mut shell = opened();
        shell.update(Action::OpenHelp);
        shell.quit();
        assert_eq!(shell.quit_view(), None, "Help is no Start view");
    }

    #[test]
    fn a_devices_settings_apply_at_start_from_configuration() {
        let mut config = lib_config::Config::default();
        config.general.toasts = false;
        config.display.colour_theme = Some("nord".into());
        config.display.colour_appearance = ColourAppearance::Light;
        config.display.date_style = Some(lib_core::DateStyle::Iso);
        config.general.on_start = lib_core::OnStart::NoLedger;
        config.general.start_view = lib_core::StartView::Last;
        let shell = Shell::new(test_clock()).with_configuration(&config, ConfigWriter::default());
        assert!(!shell.toasts.display().toasts_on);
        assert_eq!(shell.colours.colour_theme(), Some("nord"));
        assert_eq!(
            shell.colours.colour_appearance(),
            Some(ColourAppearance::Light)
        );
        let values = shell.settings_values.borrow();
        assert_eq!(
            values.configuration.date_style,
            Some(lib_core::DateStyle::Iso)
        );
        assert_eq!(values.configuration.on_start, lib_core::OnStart::NoLedger);
        assert_eq!(values.configuration.start_view, lib_core::StartView::Last);
    }

    /// Turns Toasts on or off as a saved `:toasts` would, without the save's status line, for a
    /// test of how Toasts show rather than of the save.
    fn show_toasts(shell: &mut Shell, on: bool) {
        shell.toasts.set_display(Display { toasts_on: on });
        shell.view.set_toasts_on(on);
    }

    /// [`opened`], reading the global keys from `keybindings`.
    fn opened_with(keybindings: KeyBindingConfig) -> Shell {
        let (stores, _) = Stores::fake(lib_database::FakeStores::sample(SAMPLE_DAY));
        Shell::with_keybindings(keybindings, test_clock()).with_open_ledger("test.pldb", stores)
    }

    /// What `Enter` on `command`, typed into the palette, does.
    fn ran(shell: &mut Shell, command: &str) -> Option<Action> {
        shell.update(Action::OpenCommandPopup);
        for c in command.chars() {
            shell.handle_event(Event::Key(KeyEvent::new(
                KeyCode::Char(c),
                KeyModifiers::NONE,
            )));
        }
        shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Enter,
            KeyModifiers::NONE,
        )))
    }

    #[test]
    fn the_commands_the_tui_hosts_run_their_actions() {
        let cases = [
            ("units new", Action::OpenNewUnitPopup),
            (
                "units fetch-all",
                Action::RunUnitsCommand(lib_units::presenter::UnitsPageEvent::FetchAll),
            ),
            ("dashboard", Action::OpenDashboard),
            ("settings", Action::OpenSettings),
            ("categories", Action::OpenCategories),
            ("accounts", Action::OpenAccounts),
            ("help", Action::OpenHelp),
            ("toasts", Action::OpenToastHistory),
            ("toasts test", Action::TestToasts),
            ("toasts toggle", Action::ToggleToasts),
            ("close", Action::CloseLedger),
            (
                "settings history",
                Action::OpenSettingsPage(SettingsPage::History),
            ),
            (
                "backups edit-git",
                Action::RunSettingsCommand(PageCommand::Backup(BackupCommand::Git)),
            ),
            (
                "assistants rotate",
                Action::RunAssistantsCommand(lib_assistant::presenter::AssistantsPageEvent::Rotate),
            ),
            (
                "assistants port",
                Action::RunAssistantsCommand(
                    lib_assistant::presenter::AssistantsPageEvent::ChangePort,
                ),
            ),
            (
                "assistants rotate claude code",
                Action::RunAssistantsCommand(
                    lib_assistant::presenter::AssistantsPageEvent::RotateNamed(
                        "claude code".into(),
                    ),
                ),
            ),
        ];
        for (command, expected) in cases {
            let mut shell = opened();
            assert_eq!(ran(&mut shell, command), Some(expected), "{command}");
            assert!(!shell.palette.is_open(), "{command} left the palette open");
        }
    }

    #[test]
    fn a_screen_not_yet_built_opens_its_view_and_any_other_command_the_dialog() {
        let mut shell = opened();
        assert_eq!(ran(&mut shell, "budgets"), Some(Action::OpenBudgets));

        let mut shell = opened();
        assert_eq!(ran(&mut shell, "logs clear"), Some(Action::NoOp));
        assert_eq!(
            shell
                .not_yet_built
                .as_ref()
                .map(|dialog| dialog.view_model().title),
            Some("logs clear".to_string())
        );
        shell.handle_event(Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)));
        assert!(shell.not_yet_built.is_none());
    }

    #[test]
    fn enter_on_a_command_needing_a_ledger_with_none_open_does_nothing() {
        let mut shell = Shell::new(test_clock());
        assert_eq!(ran(&mut shell, "close"), None);
        assert!(shell.palette.is_open());
    }

    #[test]
    fn exit_quits_with_or_without_a_ledger() {
        for mut shell in [opened(), Shell::new(test_clock())] {
            assert_eq!(ran(&mut shell, "exit"), Some(Action::GracefulQuit));
        }
    }

    /// Every row of a drawn frame as one string, for asserting on what the chrome actually shows.
    fn drawn(shell: &mut Shell) -> String {
        drawn_at(shell, 96, 30)
    }

    fn drawn_at(shell: &mut Shell, width: u16, height: u16) -> String {
        let backend = TestBackend::new(width, height);
        let mut terminal = Terminal::new(backend).expect("test backend should initialise");
        terminal
            .draw(|frame| shell.draw(frame))
            .expect("drawing the shell should not error");

        buffer_text(terminal.backend().buffer())
    }

    fn buffer_text(buffer: &ratatui::buffer::Buffer) -> String {
        let mut text = String::new();
        for y in 0..buffer.area.height {
            for x in 0..buffer.area.width {
                text.push_str(buffer[(x, y)].symbol());
            }
            text.push('\n');
        }
        text
    }

    fn ctrl_l() -> Event {
        Event::Key(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::CONTROL))
    }

    fn lines(text: &str) -> Vec<&str> {
        text.lines().collect()
    }

    #[test]
    fn deleting_a_tag_raises_a_success_toast_naming_it() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.update(Action::OpenTags);
        let name = {
            let store = shell.view.tag_store().expect("the Tags view has a store");
            let selected = shell
                .view
                .tag_selection()
                .expect("the Tags view has a selection");
            store
                .find(selected)
                .expect("the selection exists")
                .name
                .clone()
        };
        shell.update(Action::ArmTagDelete);
        let key = Event::Key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
        let action = shell.map_event(key).expect("`y` confirms the armed delete");
        shell.update(action);
        let raised: Vec<_> = shell
            .toasts
            .visible()
            .iter()
            .map(|t| (t.kind(), t.text()))
            .collect();
        assert_eq!(
            raised,
            [(
                ToastKind::Success,
                lib_locale::msg::toast_tag_deleted(&name).as_str()
            )]
        );
    }

    #[test]
    fn a_refused_account_write_raises_an_error_toast() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.update(Action::OpenAccounts);
        shell.update(Action::SetAccountActive {
            id: lib_core::RowID::new(),
            active: false,
        });
        let visible = shell.toasts.visible();
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].kind(), ToastKind::Error);
        assert!(
            visible[0].text().starts_with("Couldn't save account: "),
            "unexpected text: {}",
            visible[0].text()
        );
    }

    #[test]
    fn one_toast_draws_bottom_right_above_the_footer() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.raise_toast(ToastKind::Success, "Deleted tag Food");
        let text = drawn(&mut shell);
        let rows = lines(&text);
        // Bottom up: footer, the box's bottom border, then its content row.
        let toast_row = rows[rows.len() - 3];
        assert!(
            toast_row.ends_with("│▌ ✓ Deleted tag Food │"),
            "toast content row wrong:\n{text}"
        );
        assert!(
            rows[rows.len() - 2].ends_with('┘'),
            "bottom border not above the footer:\n{text}"
        );
        assert!(
            !rows[rows.len() - 1].contains('┘'),
            "toast drew over the footer:\n{text}"
        );
    }

    #[test]
    fn three_toasts_stack_newest_nearest_the_footer() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.raise_toast(ToastKind::Info, "first");
        shell.raise_toast(ToastKind::Warning, "second");
        shell.raise_toast(ToastKind::Error, "third");
        let text = drawn(&mut shell);
        let rows = lines(&text);
        let n = rows.len();
        assert!(rows[n - 3].contains("▌ ✗ third"), "{text}");
        assert!(rows[n - 6].contains("▌ ! second"), "{text}");
        assert!(rows[n - 9].contains("▌ i first"), "{text}");
        assert!(!text.contains("more"), "{text}");
    }

    #[test]
    fn held_back_errors_show_a_more_line_above_the_stack() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        for i in 0..5 {
            shell.raise_toast(ToastKind::Error, format!("failure {i}"));
        }
        let text = drawn(&mut shell);
        let rows = lines(&text);
        let n = rows.len();
        assert!(rows[n - 3].contains("failure 4"), "{text}");
        assert!(rows[n - 9].contains("failure 2"), "{text}");
        assert!(rows[n - 11].trim_end().ends_with("+2 more"), "{text}");
        assert!(!text.contains("failure 1"), "{text}");
    }

    #[test]
    fn stacking_stops_at_what_fits_and_counts_the_rest() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        for i in 0..3 {
            shell.raise_toast(ToastKind::Error, format!("failure {i}"));
        }
        // The Shell never draws a view region this short (the floor is 96 × 24), so the overlay is
        // drawn straight into a 60 × 8 area: it fits two boxes and the more line.
        let mut terminal =
            Terminal::new(TestBackend::new(60, 8)).expect("test backend should initialise");
        terminal
            .draw(|frame| {
                crate::toast::render(frame, frame.area(), &shell.toasts, &shell.colours);
            })
            .expect("drawing the Toasts should not error");
        let text = buffer_text(terminal.backend().buffer());
        assert!(
            text.contains("failure 2") && text.contains("failure 1"),
            "{text}"
        );
        assert!(!text.contains("failure 0"), "{text}");
        assert!(text.contains("+1 more"), "{text}");
    }

    #[test]
    fn long_text_truncates_and_keeps_its_badge() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        let long = "Couldn't save account: the store refused it because the name is taken";
        shell.raise_toast(ToastKind::Error, long);
        shell.raise_toast(ToastKind::Error, long);
        let text = drawn(&mut shell);
        let row = lines(&text)[lines(&text).len() - 3];
        assert!(row.ends_with("… ×2 │"), "badge cut or no ellipsis:\n{text}");
        let start = row.find("│▌").unwrap_or(0);
        assert_eq!(
            row[start..].chars().count(),
            48,
            "box wider than 48 columns:\n{text}"
        );
    }

    /// Under the floor the too-small screen hides the Toasts with everything else; they are
    /// still there when the terminal grows back.
    #[test]
    fn under_the_floor_no_toast_draws_and_it_returns_over_it() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.raise_toast(ToastKind::Error, "hidden");
        let text = drawn_at(&mut shell, 95, 30);
        assert!(!text.contains("hidden"), "a Toast drew:\n{text}");
        let text = drawn_at(&mut shell, 96, 24);
        assert!(text.contains("│▌ ✗ hidden"), "no Toast box:\n{text}");
    }

    fn footer(shell: &mut Shell) -> String {
        drawn(shell).lines().last().unwrap_or_default().to_string()
    }

    /// An [`Outside`] that records what it was handed, or refuses everything.
    #[derive(Clone, Default)]
    struct Recorded {
        sent: Rc<RefCell<Vec<String>>>,
        refuse: bool,
    }

    impl Outside for Recorded {
        fn open(&self, url: &str) -> crate::Result<()> {
            self.record(format!("open {url}"))
        }

        fn copy(&self, text: &str) -> crate::Result<()> {
            self.record(format!("copy {text}"))
        }
    }

    impl Recorded {
        fn record(&self, what: String) -> crate::Result<()> {
            if self.refuse {
                return Err(std::io::Error::other("refused").into());
            }
            self.sent.borrow_mut().push(what);
            Ok(())
        }
    }

    fn toasts(shell: &Shell) -> Vec<(ToastKind, String)> {
        shell
            .toasts
            .visible()
            .iter()
            .map(|toast| (toast.kind(), toast.text().to_string()))
            .collect()
    }

    #[test]
    fn links_open_and_text_copies_through_the_outside_seam() {
        crate::locale::init_for_tests();
        let outside = Recorded::default();
        let mut shell = Shell::new(test_clock()).with_outside(outside.clone());
        shell.update(Action::OpenLink("https://example.com"));
        shell.update(Action::CopyText("a line".into()));
        assert_eq!(
            *outside.sent.borrow(),
            ["open https://example.com", "copy a line"]
        );
        assert_eq!(
            toasts(&shell),
            [(ToastKind::Success, "Copied to the clipboard".to_string())],
            "opening a link raises no Toast; copying does"
        );
    }

    #[test]
    fn a_link_or_copy_the_outside_refuses_raises_an_error_toast() {
        crate::locale::init_for_tests();
        let mut shell = Shell::new(test_clock()).with_outside(Recorded {
            refuse: true,
            ..Recorded::default()
        });
        shell.update(Action::OpenLink("https://example.com"));
        shell.update(Action::CopyText("a line".into()));
        let kinds: Vec<ToastKind> = toasts(&shell).into_iter().map(|(kind, _)| kind).collect();
        assert_eq!(kinds, [ToastKind::Error, ToastKind::Error]);
    }

    #[test]
    fn settings_logs_shows_the_buffer_the_shell_was_handed() {
        crate::locale::init_for_tests();
        let logs = LogBuffer::new(8);
        let mut shell = opened().with_log_buffer(logs.clone());
        shell.update(Action::OpenSettingsPage(SettingsPage::Logs));
        logs.push(lib_tracing::LogEntry {
            seq: 0,
            time: lib_core::Timestamp::at(
                lib_core::Date::ymd(2026, 9, 28),
                lib_core::TimeOfDay::hms(15, 4, 5),
            ),
            level: tracing::Level::INFO,
            target: std::borrow::Cow::Borrowed("bin_tui::shell"),
            message: "raised after start-up".into(),
            fields: Vec::new(),
        });
        assert!(drawn(&mut shell).contains("shell: raised after start-up"));
    }

    #[test]
    fn toasts_off_echoes_on_the_footer_but_an_error_still_toasts() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        let action = ran(&mut shell, "toasts toggle");
        assert_eq!(action, Some(Action::ToggleToasts));
        show_toasts(&mut shell, false);

        shell.raise_toast(ToastKind::Success, "Deleted tag Food");
        let text = drawn(&mut shell);
        assert!(!text.contains("│▌"), "a Toast box drew while off:\n{text}");
        assert!(footer(&mut shell).starts_with(" ✓ Deleted tag Food"));

        shell.raise_toast(ToastKind::Error, "Couldn't save tag");
        let text = drawn(&mut shell);
        assert!(text.contains("│▌ ✗ Couldn't save tag"), "{text}");
        assert!(footer(&mut shell).starts_with(" ✓ Deleted tag Food"));
    }

    #[test]
    fn turning_toasts_off_moves_the_newest_to_the_echo() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.raise_toast(ToastKind::Info, "older");
        shell.raise_toast(ToastKind::Warning, "newer");
        show_toasts(&mut shell, false);
        assert!(shell.toasts.visible().is_empty());
        assert!(footer(&mut shell).starts_with(" ! newer"));
        show_toasts(&mut shell, true);
        assert!(footer(&mut shell).contains(&crate::msg::tui_hint_help()));
    }

    #[test]
    fn a_status_line_message_outranks_the_echo_which_outranks_the_hints() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        show_toasts(&mut shell, false);
        let hints = crate::msg::tui_hint_help();
        assert!(footer(&mut shell).contains(&hints));

        shell.raise_toast(ToastKind::Info, "echoed");
        let line = footer(&mut shell);
        assert!(
            line.starts_with(" i echoed") && !line.contains(&hints),
            "{line}"
        );

        shell.status_message = Some(":report".to_string());
        let line = footer(&mut shell);
        assert!(
            line.contains(":report") && !line.contains("echoed"),
            "{line}"
        );

        shell.update(Action::OpenCommandPopup);
        let line = footer(&mut shell);
        assert!(
            !line.contains(":report") && !line.contains("echoed"),
            "{line}"
        );
    }

    #[test]
    fn the_toasts_command_opens_the_history() {
        let mut shell = opened();
        assert_eq!(ran(&mut shell, "toasts"), Some(Action::OpenToastHistory));
    }

    #[test]
    fn the_history_hides_showing_toasts_and_pauses_them_without_dismissing() {
        let mut shell = opened();
        shell.raise_toast(ToastKind::Error, "sticky failure");
        shell.raise_toast(ToastKind::Info, "timed note");
        shell.update(Action::OpenToastHistory);
        let text = drawn(&mut shell);
        assert!(
            !text.contains("│▌"),
            "a Toast box drew behind the history:\n{text}"
        );
        assert!(
            text.contains("sticky failure"),
            "history missing an entry:\n{text}"
        );

        // Far past the Info lifetime: paused, so it survives.
        for _ in 0..40 {
            shell.update(Action::Tick);
        }
        shell.update(Action::CloseToastHistory);
        assert_eq!(shell.toasts.visible().len(), 2);
        let text = drawn(&mut shell);
        assert!(
            text.contains("│▌ ✗ sticky failure"),
            "Toasts did not return:\n{text}"
        );
    }

    #[test]
    fn toasts_draw_above_an_open_popup() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.update(Action::OpenCommandPopup);
        shell.raise_toast(ToastKind::Success, "Deleted tag Food");
        assert!(drawn(&mut shell).contains("✓ Deleted tag Food"));
    }

    #[test]
    fn ticks_expire_timed_toasts_and_pause_while_a_popup_is_open() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.raise_toast(ToastKind::Info, "info");
        shell.raise_toast(ToastKind::Error, "error");
        shell.update(Action::OpenCommandPopup);
        for _ in 0..40 {
            shell.update(Action::Tick);
        }
        assert_eq!(shell.toasts.visible().len(), 2, "timers ran under a popup");
        shell.palette.close();
        for _ in 0..16 {
            shell.update(Action::Tick);
        }
        let left: Vec<_> = shell.toasts.visible().iter().map(Toast::text).collect();
        assert_eq!(left, vec!["error"], "4 s Info should expire, Error stay");
    }

    #[test]
    fn ctrl_l_dismisses_every_toast_in_normal_mode() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.raise_toast(ToastKind::Error, "error");
        assert_eq!(shell.map_event(ctrl_l()), Some(Action::DismissAllToasts));
        shell.update(Action::DismissAllToasts);
        assert!(shell.toasts.visible().is_empty());
    }

    #[test]
    fn ctrl_l_is_inert_while_a_popup_is_open() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.update(Action::OpenCommandPopup);
        assert_ne!(shell.map_event(ctrl_l()), Some(Action::DismissAllToasts));
        let mut shell = opened();
        shell.update(Action::OpenNewUnitPopup);
        assert_ne!(shell.map_event(ctrl_l()), Some(Action::DismissAllToasts));
    }

    #[test]
    fn dismiss_toasts_is_remappable() {
        let mut keybindings = KeyBindingConfig::default();
        keybindings
            .bindings
            .insert("dismiss_toasts".into(), "ctrl+k".into());
        let mut shell = opened_with(keybindings);
        assert_ne!(shell.map_event(ctrl_l()), Some(Action::DismissAllToasts));
        let ctrl_k = Event::Key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
        assert_eq!(shell.map_event(ctrl_k), Some(Action::DismissAllToasts));
    }

    #[test]
    fn the_status_line_names_the_product_and_the_last_sync() {
        crate::locale::init_for_tests();
        let text = drawn(&mut opened());
        let status = lines(&text)[0];
        assert!(
            status.starts_with(" Personal Ledger "),
            "status line missing:\n{text}"
        );
        assert!(!status.contains("Dashboard"), "{status}");
        assert!(status.trim_end().ends_with("Never synced"), "{status}");
    }

    #[test]
    fn the_status_line_names_the_mode_upper_cased_while_a_popup_is_open() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.update(Action::OpenCommandPopup);
        assert!(
            drawn(&mut shell).contains(" Personal Ledger \u{b7} COMMAND"),
            "command mode missing from the status line"
        );

        let mut shell = opened();
        shell.update(Action::OpenNewUnitPopup);
        assert!(
            drawn(&mut shell).contains("\u{b7} INSERT"),
            "insert mode missing from the status line"
        );
    }

    #[test]
    fn the_resting_footer_names_each_configured_key_with_its_label() {
        crate::locale::init_for_tests();
        let text = drawn(&mut opened());
        assert!(
            text.contains(" NORMAL \u{b7} : command \u{b7} / search \u{b7} ? help"),
            "resting hints missing:\n{text}"
        );
        assert!(
            lines(&text)
                .last()
                .unwrap_or(&"")
                .trim_end()
                .ends_with("test.pldb"),
            "the Ledger file isn't named:\n{text}"
        );
    }

    #[test]
    fn the_footer_hints_follow_a_rebound_key() {
        crate::locale::init_for_tests();
        let keybindings = KeyBindingConfig::overriding("help", "F1");
        let text = drawn(&mut opened_with(keybindings));
        assert!(
            text.contains("F1 help"),
            "the hint should name the rebound key:\n{text}"
        );
    }

    #[test]
    fn every_overlay_footer_names_its_own_close_hint() {
        crate::locale::init_for_tests();
        let cases: &[(Action, &str)] = &[
            (Action::OpenCommandPopup, "esc close command window"),
            (Action::OpenNewUnitPopup, "esc close unit form"),
            (
                Action::SetSetting(SettingField::BaseUnit, Some("BTC".into())),
                "esc close dialog",
            ),
        ];
        for (action, hint) in cases {
            let mut shell = opened();
            shell.update(action.clone());
            let text = drawn(&mut shell);
            assert!(text.contains(hint), "{hint} missing:\n{text}");
        }
    }

    #[test]
    fn a_key_with_nothing_behind_it_opens_the_not_yet_built_dialog_titled_by_its_command() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.update(Action::NotYetBuilt("backups create"));
        assert!(shell.not_yet_built.is_some());
        let text = drawn(&mut shell);
        assert!(
            text.contains("backups create"),
            "the not-yet-built Dialog should name the command:\n{text}"
        );
    }

    /// The pseudo-Locale sweep: every piece of chrome the shell draws is a Message, so under
    /// `en-XA` none of the source wording survives and each part is bracketed.
    #[test]
    fn the_chrome_is_fully_pseudo_localised() {
        crate::locale::init_for_tests();
        lib_locale::with_locale(lib_locale::Locale::EnXa, || {
            let mut shell = opened();
            shell.update(Action::OpenCommandPopup);
            let text = drawn(&mut shell);

            for word in [
                "Personal Ledger",
                "Dashboard",
                "COMMAND",
                "command window",
                "search",
                // The palette's rows show Command names, which are syntax, so its sweep is the
                // chrome around them.
                "more below",
                "LEDGER",
            ] {
                assert!(
                    !text.contains(word),
                    "`{word}` is not a Message -- it survived en-XA:\n{text}"
                );
            }
            assert!(text.contains('['), "nothing was pseudo-localised:\n{text}");
        });
    }

    #[test]
    fn renders_the_shell_layout_without_panicking() {
        let mut shell = opened();
        let backend = TestBackend::new(96, 30);
        let mut terminal = Terminal::new(backend).expect("test backend should initialise");

        terminal
            .draw(|frame| shell.draw(frame))
            .expect("drawing the shell should not error");
    }

    /// Below the 96 × 24 floor on either axis the frame holds the too-small screen alone, naming
    /// the current size: no status line, View or hint bar.
    #[test]
    fn under_the_floor_draws_only_the_too_small_screen() {
        for (width, height) in [(95, 30), (120, 23)] {
            let mut shell = opened();
            let text = drawn_at(&mut shell, width, height);
            assert!(
                text.contains("Terminal too small"),
                "{width} × {height}:\n{text}"
            );
            assert!(
                text.contains(&format!("{width} × {height} · needs 96 × 24")),
                "{width} × {height}:\n{text}"
            );
            assert!(
                !text.contains("Personal Ledger"),
                "no status line at {width} × {height}"
            );
            assert!(
                !text.contains("NORMAL"),
                "no hint bar at {width} × {height}"
            );
        }
    }

    #[test]
    fn at_the_floor_the_shell_draws_normally() {
        let mut shell = opened();
        let text = drawn_at(&mut shell, 96, 24);
        assert!(!text.contains("Terminal too small"));
        assert!(text.contains("Personal Ledger"));
        assert!(text.contains("NORMAL"));
    }

    /// Growing back over the floor redraws exactly what was showing: the size is read per draw,
    /// so dropping under it touches no View, selection or mode.
    #[test]
    fn a_resize_back_over_the_floor_redraws_the_same_view_selection_and_mode() {
        let mut shell = opened();
        shell.update(Action::OpenUnits);
        let down = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('j'),
                KeyModifiers::NONE,
            )))
            .expect("j moves the Units selection");
        shell.update(down);
        shell.update(Action::OpenCommandPopup);
        let before = drawn_at(&mut shell, 96, 24);

        let too_small = drawn_at(&mut shell, 95, 24);
        assert!(too_small.contains("Terminal too small"));

        assert_eq!(drawn_at(&mut shell, 96, 24), before);
        assert_eq!(shell.view.id(), ViewId::Units);
        assert!(shell.palette.is_open());
    }

    /// Every View is handed the Window Size and draws at each Window Size's reference frame.
    #[test]
    fn every_view_draws_at_each_window_size_reference_frame() {
        let opens = [
            Action::OpenDashboard,
            Action::OpenAccounts,
            Action::OpenBalanceChecks,
            Action::OpenBudgets,
            Action::OpenCategories,
            Action::OpenHelp,
            Action::OpenPayees,
            Action::OpenReports,
            Action::OpenSettings,
            Action::OpenTags,
            Action::OpenTransactions,
            Action::OpenUnits,
        ];
        for size in [WindowSize::Medium, WindowSize::Large, WindowSize::XLarge] {
            let (width, height) = size.reference_frame_cells();
            assert_eq!(WindowSize::from_columns(width), size);
            for open in &opens {
                let mut shell = opened();
                shell.update(open.clone());
                let text = drawn_at(&mut shell, width, height);
                assert!(
                    text.contains("Personal Ledger"),
                    "{open:?} at {width} × {height}"
                );
            }
        }
    }

    #[test]
    fn the_colour_popup_previews_on_j_and_esc_restores_the_prior_theme_exactly() {
        let mut shell = opened();
        shell.update(Action::SetColourTheme(Some("gruvbox".to_string())));
        shell.update(Action::OpenColourThemePopup);
        shell.update(Action::ColourPopupDown);
        assert_ne!(shell.colours.resolved().theme_id, "gruvbox", "j previews");
        shell.update(Action::ColourPopupUp);
        shell.update(Action::ColourPopupUp);
        shell.update(Action::ColourPopupRevert);
        assert!(shell.settings_popup.is_none());
        assert_eq!(shell.colours.colour_theme(), Some("gruvbox"));
    }

    #[test]
    fn esc_restores_a_null_colour_theme_as_null() {
        let mut shell = opened();
        shell.update(Action::OpenColourThemePopup);
        shell.update(Action::ColourPopupDown);
        assert!(shell.colours.colour_theme().is_some());
        shell.update(Action::ColourPopupRevert);
        assert_eq!(shell.colours.colour_theme(), None);
    }

    #[test]
    fn enter_keeps_the_previewed_colour_appearance() {
        let dir = tempfile::TempDir::new().unwrap();
        let (mut shell, _) = writing_to(&dir, &[]);
        shell.update(Action::OpenColourAppearancePopup);
        shell.update(Action::ColourPopupUp);
        shell.update(Action::ColourPopupKeep);
        assert!(shell.settings_popup.is_none());
        assert_eq!(
            shell.colours.colour_appearance(),
            Some(ColourAppearance::Dark)
        );
    }

    #[test]
    fn colour_popup_keys_map_to_preview_keep_and_revert() {
        let key = |code| KeyEvent::new(code, KeyModifiers::NONE);
        assert_eq!(
            map_colour_popup_key(key(KeyCode::Char('j'))),
            Some(Action::ColourPopupDown)
        );
        assert_eq!(
            map_colour_popup_key(key(KeyCode::Char('k'))),
            Some(Action::ColourPopupUp)
        );
        assert_eq!(
            map_colour_popup_key(key(KeyCode::Enter)),
            Some(Action::ColourPopupKeep)
        );
        assert_eq!(
            map_colour_popup_key(key(KeyCode::Esc)),
            Some(Action::ColourPopupRevert)
        );
    }

    #[test]
    fn changing_the_colour_preferences_re_resolves_and_redraws() {
        let draw = |shell: &mut Shell| {
            let mut terminal =
                Terminal::new(TestBackend::new(96, 30)).expect("test backend should initialise");
            terminal
                .draw(|frame| shell.draw(frame))
                .expect("drawing the shell should not error");
            terminal.backend().buffer()[(0, 0)].bg
        };
        let mut shell = opened();
        let before = draw(&mut shell);
        shell.update(Action::SetColourTheme(Some("nord".to_string())));
        shell.update(Action::SetColourAppearance(Some(ColourAppearance::Light)));
        assert_eq!(shell.colours.resolved().theme_id, "nord");
        assert_ne!(
            draw(&mut shell),
            before,
            "the status line should redraw in Nord light"
        );
    }

    #[test]
    fn footer_has_no_background_and_no_rule_above_it() {
        let mut shell = Shell::new(test_clock());
        let backend = TestBackend::new(96, 30);
        let mut terminal = Terminal::new(backend).expect("test backend should initialise");
        terminal
            .draw(|frame| shell.draw(frame))
            .expect("drawing the shell should not error");

        let buffer = terminal.backend().buffer();
        let last = buffer.area.height - 1;
        let above = last - 1;

        let base = buffer[(0, above)].bg;
        assert!(
            (0..buffer.area.width).all(|x| buffer[(x, last)].bg == base),
            "footer row should carry no background fill beyond the Colour Theme's own"
        );
        assert!(
            (0..buffer.area.width).all(|x| buffer[(x, above)].symbol() == " "),
            "the footer is the only row under the view, with no rule above it"
        );
    }

    #[test]
    fn ctrl_c_is_recognised_as_a_hard_quit() {
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert!(is_hard_quit(ctrl_c));

        let plain_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE);
        assert!(!is_hard_quit(plain_c));
    }

    #[test]
    fn ctrl_c_quits_the_shell() {
        let mut shell = opened();
        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('c'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+c always maps to an action");
        shell.update(action);
        assert!(shell.should_quit);
    }

    #[test]
    fn tick_reaches_the_active_view() {
        let mut shell = opened();
        let action = shell
            .map_event(Event::Tick)
            .expect("a tick always maps to an action");
        assert_eq!(action, Action::Tick);
        shell.update(action);
        assert!(!shell.should_quit);
    }

    #[test]
    fn resize_maps_to_no_action() {
        // `run` intercepts `Event::Resize` directly to clear the terminal, before it would
        // ever reach `map_event` — this just documents that `map_event` itself treats it as
        // unmapped, keeping the match exhaustive without inventing a `Resize` action.
        let mut shell = opened();
        assert_eq!(shell.map_event(Event::Resize), None);
    }

    #[test]
    fn key_binding_matches_a_bare_character_regardless_of_modifiers() {
        // A bare spec ignores the event's own modifiers — a shifted character (`?`, `:`)
        // already encodes its own shift-ness in `KeyCode::Char`.
        assert!(key_binding_matches(
            KeyEvent::new(KeyCode::Char(':'), KeyModifiers::NONE),
            ":"
        ));
        assert!(key_binding_matches(
            KeyEvent::new(KeyCode::Char(':'), KeyModifiers::SHIFT),
            ":"
        ));
        assert!(!key_binding_matches(
            KeyEvent::new(KeyCode::Char(';'), KeyModifiers::NONE),
            ":"
        ));
    }

    #[test]
    fn key_binding_matches_a_named_key() {
        assert!(key_binding_matches(
            KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
            "esc"
        ));
        assert!(!key_binding_matches(
            KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
            "esc"
        ));
    }

    #[test]
    fn key_binding_matches_a_modifier_chord_and_tolerates_extra_modifiers() {
        assert!(key_binding_matches(
            KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
            "ctrl+c"
        ));
        assert!(key_binding_matches(
            KeyEvent::new(
                KeyCode::Char('c'),
                KeyModifiers::CONTROL | KeyModifiers::SHIFT
            ),
            "ctrl+c"
        ));
        assert!(!key_binding_matches(
            KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE),
            "ctrl+c"
        ));
    }

    #[test]
    fn key_binding_matches_nothing_for_an_unparseable_spec() {
        assert!(!key_binding_matches(
            KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE),
            ""
        ));
        assert!(!key_binding_matches(
            KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE),
            "not_a_real_key"
        ));
    }

    #[test]
    fn bare_colon_opens_the_command_popup() {
        let mut shell = opened();
        assert!(!shell.palette.is_open());

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char(':'),
                KeyModifiers::NONE,
            )))
            .expect("the default open_command_popup binding always maps to an action");
        shell.update(action);

        assert!(shell.palette.is_open());
    }

    #[test]
    fn colon_while_the_popup_is_already_open_types_a_literal_colon() {
        // The old `Ctrl+;` toggle-closed on a second press; the new default (a bare,
        // printable `:`) must instead reach the input buffer as ordinary typed text once the
        // palette already has focus.
        let mut shell = opened();
        shell.update(Action::OpenCommandPopup);

        let action = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char(':'),
            KeyModifiers::NONE,
        )));

        assert_eq!(action, Some(Action::NoOp));
        assert_eq!(shell.palette.input(), Some(":"));
    }

    #[test]
    fn remapped_open_command_popup_binding_changes_the_key_the_shell_responds_to() {
        let keybindings = KeyBindingConfig {
            bindings: {
                let mut bindings = KeyBindingConfig::default().bindings;
                bindings.insert("open_command_popup".to_string(), "ctrl+p".to_string());
                bindings
            },
            ..KeyBindingConfig::default()
        };
        let mut shell = opened_with(keybindings);

        // The old default (bare `:`) no longer opens it once remapped away.
        assert_eq!(
            shell.map_event(Event::Key(KeyEvent::new(
                KeyCode::Char(':'),
                KeyModifiers::NONE,
            ))),
            None
        );

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('p'),
                KeyModifiers::CONTROL,
            )))
            .expect("the remapped binding always maps to an action");
        assert_eq!(action, Action::OpenCommandPopup);
    }

    #[test]
    fn esc_closes_an_open_command_popup() {
        let mut shell = opened();
        shell.update(Action::OpenCommandPopup);

        let action = shell
            .map_event(Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)))
            .expect("esc while open always maps to an action");
        shell.update(action);

        assert!(!shell.palette.is_open());
    }

    #[test]
    fn typing_while_the_command_popup_is_open_never_reaches_the_view() {
        let mut shell = opened();
        shell.update(Action::OpenCommandPopup);

        let action = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('b'),
            KeyModifiers::NONE,
        )));
        assert_eq!(action, Some(Action::NoOp));
        assert_eq!(shell.palette.input(), Some("b"));
    }

    #[test]
    fn ctrl_c_still_quits_while_the_command_popup_is_open() {
        let mut shell = opened();
        shell.update(Action::OpenCommandPopup);

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('c'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+c always maps to an action");
        shell.update(action);

        assert!(shell.should_quit);
    }

    // Module default keys

    /// Every migrated module's default bindings, as `(command, chord)`. A new VIPER module adds
    /// its keymap here.
    fn module_defaults() -> Vec<(&'static str, &'static str)> {
        let units = lib_units::keymap::UNITS_PAGE_BINDINGS
            .iter()
            .map(|binding| (binding.command, binding.chord));
        let unit_prices = lib_units::keymap::UNIT_PRICES_BINDINGS
            .iter()
            .map(|binding| (binding.command, binding.chord));
        let bills = lib_bills::keymap::BILLS_PAGE_BINDINGS
            .iter()
            .map(|binding| (binding.command, binding.chord));
        let payees = lib_payees::keymap::PAYEES_PAGE_BINDINGS
            .iter()
            .map(|binding| (binding.command, binding.chord));
        let budgets = lib_budgets::keymap::BUDGETS_PAGE_BINDINGS
            .iter()
            .map(|binding| (binding.command, binding.chord));
        units
            .chain(unit_prices)
            .chain(bills)
            .chain(payees)
            .chain(budgets)
            .collect()
    }

    /// A default kept on a global key on purpose: `g` is the View-jump leader, so `g g` opens Tags
    /// rather than `move_first`, which the Units View reaches by `Home`.
    const KEPT_CLASHES: &[(&str, &str)] = &[(lib_viper::keymap::MOVE_FIRST, "g g")];

    /// A `[keybindings]` chord's keystrokes as crossterm reports them: a capital letter with
    /// Shift, `shift+tab` as `BackTab`.
    fn keystrokes(chord: &str) -> Vec<KeyEvent> {
        chord
            .split_whitespace()
            .map(|stroke| {
                let mut parts: Vec<&str> = stroke.split('+').collect();
                let key = parts.pop().expect("split always yields one part");
                let mut modifiers = KeyModifiers::NONE;
                for part in parts {
                    modifiers |= key_modifier_for_token(part)
                        .unwrap_or_else(|| panic!("unknown modifier `{part}` in `{chord}`"));
                }
                let code = match key {
                    "tab" if modifiers.contains(KeyModifiers::SHIFT) => KeyCode::BackTab,
                    other => key_code_for_token(other)
                        .unwrap_or_else(|| panic!("unknown key `{other}` in `{chord}`")),
                };
                if matches!(code, KeyCode::Char(ch) if ch.is_ascii_uppercase()) {
                    modifiers |= KeyModifiers::SHIFT;
                }
                KeyEvent::new(code, modifiers)
            })
            .collect()
    }

    /// Whether the Shell takes any keystroke of `chord` before the active view sees it.
    fn shell_takes(shell: &Shell, chord: &str) -> bool {
        keystrokes(chord)
            .into_iter()
            .any(|key| is_hard_quit(key) || shell.global_key(key).is_some())
    }

    /// The defaults among `bindings` the Shell's global keys take, less the kept ones.
    fn clashes(bindings: &[(&'static str, &'static str)]) -> Vec<(&'static str, &'static str)> {
        let shell = opened();
        bindings
            .iter()
            .copied()
            .filter(|binding| !KEPT_CLASHES.contains(binding) && shell_takes(&shell, binding.1))
            .collect()
    }

    #[test]
    fn no_module_default_chord_is_a_global_key() {
        assert_eq!(clashes(&module_defaults()), []);
    }

    #[test]
    fn a_default_on_a_global_key_is_a_clash() {
        let defaults = [
            ("demo.quit", "q"),
            ("demo.hard_quit", "ctrl+c"),
            ("demo.dismiss", "ctrl+l"),
            ("demo.command", ":"),
            ("demo.back", "esc"),
            ("demo.jump", "g x"),
            ("demo.free", "B"),
            ("demo.page", "ctrl+u"),
            (lib_viper::keymap::MOVE_FIRST, "g g"),
        ];
        assert_eq!(
            clashes(&defaults),
            [
                ("demo.quit", "q"),
                ("demo.hard_quit", "ctrl+c"),
                ("demo.dismiss", "ctrl+l"),
                ("demo.command", ":"),
                ("demo.back", "esc"),
                ("demo.jump", "g x"),
            ]
        );
    }

    #[test]
    fn selecting_settings_units_and_pressing_enter_opens_the_units_page() {
        let mut shell = opened();
        shell.update(Action::OpenCommandPopup);
        for c in "settings units".chars() {
            let action = shell
                .map_event(Event::Key(KeyEvent::new(
                    KeyCode::Char(c),
                    KeyModifiers::NONE,
                )))
                .expect("typing a filter character always maps to an action");
            shell.update(action);
        }

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Enter,
                KeyModifiers::NONE,
            )))
            .expect("enter on the `settings units` command always maps to an action");
        shell.update(action);

        assert_eq!(shell.settings_page.get(), SettingsPage::Units);
        assert!(!shell.palette.is_open());
    }

    #[test]
    fn selecting_the_dashboard_command_and_pressing_enter_opens_the_dashboard_view() {
        let mut shell = opened();
        shell.update(Action::OpenUnits);
        assert_eq!(shell.view.id(), ViewId::Units);

        shell.update(Action::OpenCommandPopup);
        for c in "dashboard".chars() {
            let action = shell
                .map_event(Event::Key(KeyEvent::new(
                    KeyCode::Char(c),
                    KeyModifiers::NONE,
                )))
                .expect("typing a filter character always maps to an action");
            shell.update(action);
        }

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Enter,
                KeyModifiers::NONE,
            )))
            .expect("enter on the `dashboard` command always maps to an action");
        shell.update(action);

        assert_eq!(shell.view.id(), ViewId::Dashboard);
        assert!(!shell.palette.is_open());
    }

    #[test]
    fn g_then_d_opens_the_dashboard_view() {
        let mut shell = opened();
        shell.update(Action::OpenUnits);
        assert_eq!(shell.view.id(), ViewId::Units);

        let armed = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('g'),
            KeyModifiers::NONE,
        )));
        assert_eq!(armed, None, "a lone `g` arms the leader without an action");
        assert!(shell.pending_leader);

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('d'),
                KeyModifiers::NONE,
            )))
            .expect("`d` completing the `g d` chord always maps to an action");
        shell.update(action);

        assert_eq!(shell.view.id(), ViewId::Dashboard);
        assert!(!shell.pending_leader);
    }

    #[test]
    fn g_then_an_unknown_letter_aborts_the_chord_without_an_action() {
        let mut shell = opened();
        let _ = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('g'),
            KeyModifiers::NONE,
        )));
        assert!(shell.pending_leader);

        let action = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('z'),
            KeyModifiers::NONE,
        )));
        assert_eq!(action, None);
        assert!(!shell.pending_leader);
    }

    #[test]
    fn ctrl_c_still_quits_mid_chord() {
        let mut shell = opened();
        let _ = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('g'),
            KeyModifiers::NONE,
        )));

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('c'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+c always maps to an action, even mid-chord");
        shell.update(action);

        assert!(shell.should_quit);
    }

    /// Presses `g` then `letter` on `shell`, as the person types the chord.
    fn leader(shell: &mut Shell, letter: char) -> Option<Action> {
        let armed = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('g'),
            KeyModifiers::NONE,
        )));
        assert_eq!(armed, None, "a lone `g` arms the leader without an action");
        assert!(shell.pending_leader);
        shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char(letter),
            KeyModifiers::NONE,
        )))
    }

    #[test]
    fn g_then_g_moves_to_the_first_row() {
        let mut shell = opened();
        shell.update(Action::OpenSettings);
        for _ in 0..3 {
            shell.handle_event(Event::Key(KeyEvent::new(
                KeyCode::Char('j'),
                KeyModifiers::NONE,
            )));
        }
        assert_ne!(shell.settings_page.get(), SettingsPage::ALL[0]);

        leader(&mut shell, 'g');

        assert_eq!(shell.view.id(), ViewId::Settings);
        assert_eq!(shell.settings_page.get(), SettingsPage::ALL[0]);
        assert!(!shell.pending_leader);
    }

    #[test]
    fn g_then_letter_opens_the_matching_view() {
        let cases: &[(char, ViewId)] = &[
            ('a', ViewId::Accounts),
            ('c', ViewId::Categories),
            ('d', ViewId::Dashboard),
            ('s', ViewId::Settings),
        ];

        for (letter, expected_view) in cases {
            let mut shell = opened();
            let action = leader(&mut shell, *letter)
                .unwrap_or_else(|| panic!("g {letter} should complete a known chord"));
            shell.update(action);

            assert_eq!(shell.view.id(), *expected_view, "g {letter}");
            assert!(!shell.pending_leader, "g {letter}");
        }
    }

    #[test]
    fn g_keys_with_no_ledger_open_refuse_a_noun_needing_one_and_show_the_dashboard() {
        crate::locale::init_for_tests();
        let mut shell = Shell::new(test_clock());
        assert_eq!(leader(&mut shell, 'a'), Some(Action::NoLedgerOpen));
        assert_eq!(leader(&mut shell, 'd'), Some(Action::OpenDashboard));

        let mut shell = opened();
        shell.update(Action::CloseLedger);
        assert_eq!(leader(&mut shell, 'a'), Some(Action::NoLedgerOpen));
    }

    #[test]
    fn g_then_letter_opens_the_placeholder_or_the_dialog_for_a_screen_not_yet_built() {
        let screens: &[(char, ViewId)] = &[
            ('b', ViewId::Budgets),
            ('k', ViewId::BalanceChecks),
            ('t', ViewId::Transactions),
        ];
        for (letter, expected_view) in screens {
            let mut shell = opened();
            let action = leader(&mut shell, *letter)
                .unwrap_or_else(|| panic!("g {letter} should complete a known chord"));
            shell.update(action);

            assert_eq!(shell.view.id(), *expected_view, "g {letter}");
            assert_eq!(shell.status_message, None, "g {letter}: no flash");
            assert!(shell.not_yet_built.is_none(), "g {letter}");
        }

        for (letter, command) in [('w', "bills"), ('f', "documents")] {
            let mut shell = opened();
            let action = leader(&mut shell, letter);
            assert_eq!(action, Some(Action::NoOp), "g {letter}");
            assert_eq!(
                shell
                    .not_yet_built
                    .as_ref()
                    .map(|dialog| dialog.view_model().title),
                Some(command.to_string()),
                "g {letter}"
            );
            assert_eq!(shell.view.id(), ViewId::Dashboard, "g {letter}");
        }
    }

    #[test]
    fn g_then_a_letter_the_global_keymap_does_not_bind_does_nothing() {
        for letter in ['p', 'u', 'r'] {
            let mut shell = opened();
            assert_eq!(leader(&mut shell, letter), None, "g {letter}");
            assert_eq!(shell.view.id(), ViewId::Dashboard, "g {letter}");
            assert!(shell.not_yet_built.is_none(), "g {letter}");
            assert!(!shell.pending_leader, "g {letter}");
        }
    }

    #[test]
    fn a_status_line_message_clears_on_the_next_keypress() {
        let mut shell = opened();
        shell.update(Action::NoLedgerOpen);
        assert!(shell.status_message.is_some());

        shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('x'),
            KeyModifiers::NONE,
        )));

        assert_eq!(shell.status_message, None);
    }

    #[test]
    fn question_mark_opens_the_help_view() {
        let mut shell = opened();
        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('?'),
                KeyModifiers::NONE,
            )))
            .expect("? always maps to an action while no popup is open");
        shell.update(action);

        assert_eq!(shell.view.id(), ViewId::Help);
    }

    #[test]
    fn shift_q_quits_the_shell() {
        let mut shell = opened();
        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('Q'),
                KeyModifiers::NONE,
            )))
            .expect("Q always maps to an action while no popup is open");
        shell.update(action);

        assert!(shell.should_quit);
    }

    #[test]
    fn shift_q_is_swallowed_while_the_command_popup_is_open() {
        let mut shell = opened();
        shell.update(Action::OpenCommandPopup);

        let action = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('Q'),
            KeyModifiers::NONE,
        )));
        assert_eq!(action, Some(Action::NoOp));
        assert_eq!(shell.palette.input(), Some("Q"));
        assert!(!shell.should_quit);
    }

    #[test]
    fn selecting_the_exit_command_and_pressing_enter_quits() {
        let mut shell = opened();
        shell.update(Action::OpenCommandPopup);
        type_into_popup(&mut shell, "exit");

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Enter,
                KeyModifiers::NONE,
            )))
            .expect("enter on `exit` maps to an action");
        shell.update(action);

        assert!(shell.should_quit);
    }

    /// Types every character of `text` into an open command popup via the real `map_event`/
    /// `update` round trip, mirroring how a key actually reaches the popup.
    fn type_into_popup(shell: &mut Shell, text: &str) {
        for c in text.chars() {
            let action = shell
                .map_event(Event::Key(KeyEvent::new(
                    KeyCode::Char(c),
                    KeyModifiers::NONE,
                )))
                .expect("typing a filter character always maps to an action");
            shell.update(action);
        }
    }

    #[test]
    fn question_mark_is_swallowed_while_the_command_popup_is_open() {
        let mut shell = opened();
        shell.update(Action::OpenCommandPopup);

        let action = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('?'),
            KeyModifiers::NONE,
        )));
        assert_eq!(action, Some(Action::NoOp));
        assert_eq!(shell.palette.input(), Some("?"));
    }

    #[test]
    fn renders_the_open_command_popup_without_panicking() {
        let mut shell = opened();
        shell.update(Action::OpenCommandPopup);

        let backend = TestBackend::new(96, 30);
        let mut terminal = Terminal::new(backend).expect("test backend should initialise");

        terminal
            .draw(|frame| shell.draw(frame))
            .expect("drawing the shell with the popup open should not error");
    }

    #[test]
    fn n_on_the_units_view_opens_a_units_dialog() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.update(Action::OpenUnits);
        assert!(!shell.view.dialog_open());

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('n'),
                KeyModifiers::NONE,
            )))
            .expect("n on the units view always maps to an action");
        shell.update(action);

        assert!(shell.view.dialog_open());
        assert!(shell.popup_open(), "an open Dialog counts as a popup");
    }

    /// An open Ledger on the Units View whose palette lists `units new` marked not yet built.
    fn units_with_new_marked() -> Shell {
        crate::locale::init_for_tests();
        let mut shell = opened();
        let mut listings = crate::palette::listings(&shell.keybindings);
        let listing = listings
            .iter_mut()
            .find(|listing| {
                matches!(
                    listing.binding.palette,
                    lib_viper::keymap::Palette::Listed {
                        name: "units new",
                        ..
                    }
                )
            })
            .expect("units new is listed");
        listing.binding.not_yet_built = true;
        shell.palette.set_listings(&listings, true);
        shell.update(Action::OpenUnits);
        shell
    }

    #[test]
    fn enter_on_a_marked_units_command_opens_the_not_yet_built_dialog_and_sends_no_event() {
        let mut shell = units_with_new_marked();
        assert_eq!(ran(&mut shell, "units new"), Some(Action::NoOp));
        assert_eq!(
            shell
                .not_yet_built
                .as_ref()
                .map(|dialog| dialog.view_model().title),
            Some("units new".to_string())
        );
        assert!(!shell.view.dialog_open());
    }

    #[test]
    fn a_marked_units_key_opens_the_not_yet_built_dialog_and_sends_no_event() {
        let mut shell = units_with_new_marked();
        let action = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('n'),
            KeyModifiers::NONE,
        )));
        assert_eq!(action, Some(Action::NoOp));
        assert_eq!(
            shell
                .not_yet_built
                .as_ref()
                .map(|dialog| dialog.view_model().title),
            Some("units new".to_string())
        );
        assert!(!shell.view.dialog_open());
    }

    #[test]
    fn esc_closes_an_open_units_dialog() {
        crate::locale::init_for_tests();
        for open in [
            Action::OpenNewUnitPopup,
            Action::RunUnitsCommand(lib_units::presenter::UnitsPageEvent::Edit(None)),
            Action::RunUnitsCommand(lib_units::presenter::UnitsPageEvent::Delete(None)),
        ] {
            let mut shell = opened();
            shell.update(open.clone());
            assert!(shell.view.dialog_open(), "{open:?} opens a Dialog");

            let action = shell
                .map_event(Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)))
                .expect("esc while open always maps to an action");
            shell.update(action);

            assert!(!shell.view.dialog_open());
            assert_eq!(
                shell.view.id(),
                ViewId::Units,
                "Esc closed the Dialog, not the view"
            );
        }
    }

    #[test]
    fn an_open_units_dialog_takes_the_shells_global_keys() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.update(Action::OpenNewUnitPopup);

        for key in ['q', ':', '?', 'g'] {
            let action = shell.map_event(Event::Key(KeyEvent::new(
                KeyCode::Char(key),
                KeyModifiers::NONE,
            )));
            assert_eq!(action, Some(Action::NoOp), "{key} is typed into the Dialog");
        }
        assert!(!shell.should_quit);
        assert!(!shell.palette.is_open());
        assert!(shell.view.dialog_open());
    }

    /// Presses each key through `map_event` and `update`, as the event loop does.
    fn press(shell: &mut Shell, codes: &[KeyCode]) {
        for code in codes {
            shell.handle_event(Event::Key(KeyEvent::new(*code, KeyModifiers::NONE)));
        }
    }

    /// The row of `text` holding `label`.
    fn row_of<'a>(text: &'a str, label: &str) -> &'a str {
        text.lines()
            .find(|line| line.contains(label))
            .unwrap_or_else(|| panic!("no {label} row:\n{text}"))
    }

    fn type_text(shell: &mut Shell, text: &str) {
        for ch in text.chars() {
            press(shell, &[KeyCode::Char(ch)]);
        }
    }

    /// The guard on making btc the base, opened as committing it on Ledger does.
    fn guarded() -> Shell {
        let mut shell = opened();
        shell.update(Action::OpenSettingsPage(SettingsPage::Ledger));
        shell.update(Action::SetSetting(
            SettingField::BaseUnit,
            Some("BTC".into()),
        ));
        assert!(matches!(
            shell.settings_popup,
            Some(SettingsPopup::BaseUnitGuard(_))
        ));
        shell
    }

    #[test]
    fn enter_opens_a_ledger_field_in_place_with_insert_showing_and_enter_saves_it() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.update(Action::OpenSettingsPage(SettingsPage::Ledger));
        press(&mut shell, &[KeyCode::Char('j'), KeyCode::Enter]);
        let text = drawn(&mut shell);
        assert!(lines(&text)[0].contains("INSERT"), "{text}");
        let footer = lines(&text).last().copied().unwrap_or_default();
        assert!(
            footer.contains("INSERT") && footer.contains("esc keep Sam Sample"),
            "{text}"
        );

        // Every plain key is typed, the Shell's `g` and `q` included.
        press(&mut shell, &[KeyCode::Backspace; 8]);
        type_text(&mut shell, "gq Alex");
        press(&mut shell, &[KeyCode::Enter]);
        let text = drawn(&mut shell);
        assert!(!lines(&text)[0].contains("INSERT"), "{text}");
        assert!(row_of(&text, "owner").contains("gq Alex"), "{text}");
        assert_eq!(shell.view.id(), ViewId::Settings);
    }

    #[test]
    fn esc_closes_an_open_field_keeping_its_value_before_it_leaves_the_page() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.update(Action::OpenSettingsPage(SettingsPage::Ledger));
        press(
            &mut shell,
            &[KeyCode::Enter, KeyCode::Char('x'), KeyCode::Esc],
        );
        let text = drawn(&mut shell);
        assert!(
            text.contains("Settings › Ledger"),
            "still on the page:\n{text}"
        );
        assert!(!lines(&text)[0].contains("INSERT"), "{text}");
        assert!(
            row_of(&text, "ledger name").contains("Sample Ledger"),
            "{text}"
        );
        assert!(!text.contains("Sample Ledgerx"), "{text}");

        press(&mut shell, &[KeyCode::Esc]);
        assert!(
            !drawn(&mut shell).contains("Settings ›"),
            "back on the index"
        );
    }

    #[test]
    fn tab_saves_the_open_field_and_selects_the_next() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.update(Action::OpenSettingsPage(SettingsPage::Ledger));
        press(
            &mut shell,
            &[KeyCode::Char('j'), KeyCode::Char('j'), KeyCode::Enter],
        );
        // Up the list from July to January.
        press(&mut shell, &[KeyCode::Char('k'); 6]);
        press(&mut shell, &[KeyCode::Tab]);
        let text = drawn(&mut shell);
        assert!(
            row_of(&text, "financial year starts").contains("January"),
            "{text}"
        );
        assert_eq!(
            shell
                .view
                .handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
            Some(Action::SetSetting(SettingField::BaseUnit, None)),
            "the base unit, the next field, is selected"
        );
    }

    #[test]
    fn the_financial_year_shows_the_year_it_would_run_and_the_one_it_was() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.update(Action::SetSetting(SettingField::FinancialYearStart, None));
        press(&mut shell, &[KeyCode::Char('j')]);
        let text = drawn(&mut shell);
        for needle in [
            "this year runs",
            "was",
            "July ·",
            "budget years",
            "January",
            "December",
        ] {
            assert!(text.contains(needle), "{needle} missing:\n{text}");
        }
        let footer = lines(&text).last().copied().unwrap_or_default();
        assert!(
            footer.contains("j/k choose") && footer.contains("esc keep July"),
            "{text}"
        );
    }

    #[test]
    fn the_financial_year_range_is_read_from_the_shells_clock() {
        crate::locale::init_for_tests();
        // A day whose July financial year, 1 Jul 2029 to 30 Jun 2030, no real today shares.
        let clock = Clock::fixed(lib_core::Date::ymd(2030, 3, 10));
        let (stores, _) = Stores::fake(lib_database::FakeStores::sample(SAMPLE_DAY));
        let mut shell = Shell::new(clock).with_open_ledger("test.pldb", stores);
        shell.update(Action::SetSetting(SettingField::FinancialYearStart, None));
        let text = drawn(&mut shell);
        let range = row_of(&text, "this year runs");
        assert!(
            range.contains("2029") && range.contains("2030"),
            "{range}\n{text}"
        );
    }

    #[test]
    fn date_style_cycles_through_all_five_choices_in_place_and_is_saved() {
        crate::locale::init_for_tests();
        let dir = tempfile::TempDir::new().unwrap();
        let (mut shell, _) = writing_to(&dir, &[]);
        shell.update(Action::OpenSettingsPage(SettingsPage::Display));
        press(&mut shell, &[KeyCode::Char('j'), KeyCode::Char('j')]);
        for label in ["short", "medium", "long", "iso", "locale default", "short"] {
            press(
                &mut shell,
                &[KeyCode::Enter, KeyCode::Right, KeyCode::Enter],
            );
            let text = drawn(&mut shell);
            assert!(
                row_of(&text, "date style").contains(label),
                "{label}:\n{text}"
            );
        }

        press(&mut shell, &[KeyCode::Char('g'), KeyCode::Char('d')]);
        shell.update(Action::OpenSettingsPage(SettingsPage::Display));
        let text = drawn(&mut shell);
        assert!(row_of(&text, "date style").contains("short"), "{text}");
    }

    #[test]
    fn space_toggles_toasts_at_rest_and_in_place() {
        let dir = tempfile::TempDir::new().unwrap();
        let (mut shell, _) = writing_to(&dir, &[]);
        shell.update(Action::OpenSettingsPage(SettingsPage::General));
        press(
            &mut shell,
            &[KeyCode::Char('j'), KeyCode::Char('j'), KeyCode::Char(' ')],
        );
        assert!(!shell.toasts.display().toasts_on);

        // Opened by its Action, as `:set toasts` will, it's a checkbox `enter` saves.
        shell.update(Action::SetSetting(SettingField::Toasts, None));
        assert!(shell.view.editing());
        press(&mut shell, &[KeyCode::Char(' '), KeyCode::Enter]);
        assert!(shell.toasts.display().toasts_on);
        assert!(!shell.view.editing());
    }

    #[test]
    fn a_field_with_no_file_to_write_says_why_on_the_status_line() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.update(Action::OpenSettingsPage(SettingsPage::General));
        press(
            &mut shell,
            &[
                KeyCode::Char('j'),
                KeyCode::Char('j'),
                KeyCode::Char('j'),
                KeyCode::Char('j'),
            ],
        );
        press(&mut shell, &[KeyCode::Enter]);
        assert!(!shell.view.editing());
        assert!(
            drawn(&mut shell).contains("data is in personal-ledger.conf"),
            "the data folder names why it opens no picker"
        );
        shell.update(Action::OpenSettingsPage(SettingsPage::Display));
        press(
            &mut shell,
            &[
                KeyCode::Char('j'),
                KeyCode::Char('j'),
                KeyCode::Char('j'),
                KeyCode::Enter,
            ],
        );
        assert!(
            drawn_at(&mut shell, 140, 30).contains("no user config directory"),
            "a Shell with nowhere to write keeps the Configuration rows read-only"
        );
    }

    /// [`opened`], writing Configuration to `personal-ledger.conf` in `dir` under `env`.
    fn writing_to(dir: &tempfile::TempDir, env: &[(&str, &str)]) -> (Shell, PathBuf) {
        let path = dir
            .path()
            .join("personal-ledger")
            .join("personal-ledger.conf");
        let writer = ConfigWriter::new(
            Some(path.clone()),
            lib_config::Overrides::environment(
                env.iter()
                    .map(|(k, v)| ((*k).to_string(), (*v).to_string())),
            ),
        );
        let shell = opened().with_configuration(&lib_config::Config::default(), writer);
        (shell, path)
    }

    #[test]
    fn terminal_colours_opens_in_place_saves_to_the_file_and_redraws_at_once() {
        crate::locale::init_for_tests();
        let dir = tempfile::TempDir::new().unwrap();
        let (mut shell, path) = writing_to(&dir, &[]);
        shell.update(Action::OpenSettingsPage(SettingsPage::Display));
        shell.update(Action::SetSetting(SettingField::TerminalColours, None));
        assert!(shell.view.editing());
        press(&mut shell, &[KeyCode::Right, KeyCode::Enter]);
        assert!(!shell.view.editing());
        assert!(
            shell.colours.terminal_colours(),
            "applies without a restart"
        );
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "[Display]\nterminal_colours = true\n"
        );
        let text = drawn(&mut shell);
        assert!(text.contains("terminal palette"), "{text}");
        assert!(text.contains("terminal-colours saved to"), "{text}");
    }

    #[test]
    fn set_glyphs_writes_the_file_and_refuses_a_value_it_doesnt_take() {
        crate::locale::init_for_tests();
        let dir = tempfile::TempDir::new().unwrap();
        let (mut shell, path) = writing_to(&dir, &[]);
        set(&mut shell, "glyphs braille");
        assert!(!path.exists());
        assert!(drawn(&mut shell).contains("braille isn't a value glyphs takes"));
        set(&mut shell, "glyphs ascii");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "[Display]\nstatus_glyphs = ascii\n"
        );
        let text = drawn(&mut shell);
        assert!(row_of(&text, "status glyphs").contains("ascii"), "{text}");
    }

    #[test]
    fn space_on_the_hint_bar_hides_the_footer_hints_and_saves() {
        crate::locale::init_for_tests();
        let dir = tempfile::TempDir::new().unwrap();
        let (mut shell, path) = writing_to(&dir, &[]);
        shell.update(Action::OpenSettingsPage(SettingsPage::Display));
        assert!(footer(&mut shell).contains("j/k"));
        press(&mut shell, &[KeyCode::End, KeyCode::Char(' ')]);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "[Display]\nhint_bar = false\n"
        );
        // The save's status message holds the footer until the next key.
        press(&mut shell, &[KeyCode::Char('k')]);
        let footer = footer(&mut shell);
        assert!(footer.contains("NORMAL"), "{footer}");
        assert!(!footer.contains("j/k"), "{footer}");
        assert!(row_of(&drawn(&mut shell), "hint bar").contains("[ ] show key hints"));
    }

    #[test]
    fn a_key_an_environment_variable_sets_says_so_rather_than_saving() {
        crate::locale::init_for_tests();
        let dir = tempfile::TempDir::new().unwrap();
        let (mut shell, path) = writing_to(&dir, &[("PERSONAL_LEDGER_DISPLAY__HINT_BAR", "true")]);
        shell.update(Action::OpenSettingsPage(SettingsPage::Display));
        let text = drawn_at(&mut shell, 140, 30);
        assert!(
            row_of(&text, "hint bar").contains("set by PERSONAL_LEDGER_DISPLAY__HINT_BAR"),
            "{text}"
        );
        press(&mut shell, &[KeyCode::End, KeyCode::Enter]);
        assert!(!path.exists(), "nothing is written");
        assert!(
            drawn_at(&mut shell, 160, 30).contains("which outranks your personal-ledger.conf"),
            "the status line says why"
        );
    }

    #[test]
    fn committing_a_new_base_unit_opens_the_guard_whose_confirm_sets_the_base() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.update(Action::OpenSettingsPage(SettingsPage::Ledger));
        // The same base commits nothing, so no guard opens.
        press(&mut shell, &[KeyCode::End, KeyCode::Enter, KeyCode::Enter]);
        assert!(shell.settings_popup.is_none());
        assert!(!shell.view.editing());

        press(
            &mut shell,
            &[KeyCode::Enter, KeyCode::Right, KeyCode::Enter],
        );
        assert!(!shell.view.editing(), "the field closes as the guard opens");
        let text = drawn(&mut shell);
        assert!(lines(&text)[0].contains("CONFIRM"), "{text}");
        assert!(text.contains("AUD → BTC"), "{text}");

        type_text(&mut shell, "bt");
        press(&mut shell, &[KeyCode::Enter]);
        assert!(shell.settings_popup.is_some(), "bt isn't BTC");
        type_text(&mut shell, "c");
        press(&mut shell, &[KeyCode::Enter]);
        assert!(shell.settings_popup.is_none());
        let text = drawn(&mut shell);
        assert!(
            row_of(&text, "base unit").contains("BTC — Bitcoin"),
            "{text}"
        );
        assert!(text.contains("BTC is now the base unit"), "{text}");

        shell.update(Action::OpenUnits);
        let text = drawn(&mut shell);
        assert!(row_of(&text, "BTC    Crypto").contains("base"), "{text}");
        assert!(!row_of(&text, "AUD    Currency").contains("base"), "{text}");
    }

    #[test]
    fn the_guard_takes_every_plain_key_and_esc_cancels_it() {
        let mut shell = guarded();
        for (code, typed) in [('g', 'g'), (':', ':'), ('q', 'q')] {
            let action = shell.map_event(Event::Key(KeyEvent::new(
                KeyCode::Char(code),
                KeyModifiers::NONE,
            )));
            assert_eq!(action, Some(Action::BaseUnitGuardInput(typed)));
        }
        press(&mut shell, &[KeyCode::Esc]);
        assert!(shell.settings_popup.is_none());
        let base = shell
            .ledger
            .as_ref()
            .map(|ledger| ledger.units.ports.borrow().base_unit().base_unit());
        assert_eq!(base, Some(lib_core::UnitId::SEED_AUD), "cancelled");
    }

    #[test]
    fn ctrl_p_in_the_guard_goes_to_settings_units() {
        crate::locale::init_for_tests();
        let mut shell = guarded();
        shell.handle_event(Event::Key(KeyEvent::new(
            KeyCode::Char('p'),
            KeyModifiers::CONTROL,
        )));
        assert!(shell.settings_popup.is_none());
        assert!(drawn(&mut shell).contains("Settings › Units"));
    }

    #[test]
    fn leaving_settings_closes_the_guard() {
        let mut shell = opened();
        shell.update(Action::SetSetting(
            SettingField::BaseUnit,
            Some("BTC".into()),
        ));
        assert!(shell.settings_popup.is_some());

        shell.update(Action::OpenDashboard);
        assert!(shell.settings_popup.is_none());
    }

    #[test]
    fn o_on_settings_units_opens_the_units_view_and_esc_lands_on_the_same_page_and_row() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.update(Action::OpenSettingsPage(SettingsPage::Units));
        press(&mut shell, &[KeyCode::Char('j'), KeyCode::Char('o')]);
        assert_eq!(shell.view.id(), ViewId::Units);

        press(&mut shell, &[KeyCode::Esc]);
        assert_eq!(shell.view.id(), ViewId::Settings);
        let text = drawn(&mut shell);
        assert!(text.contains("Settings › Units"), "{text}");
        assert!(
            text.contains("BTC is used by"),
            "the second row, BTC, is still selected:\n{text}"
        );
    }

    #[test]
    fn a_units_dialog_opened_from_settings_draws_over_it_in_insert() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.update(Action::OpenSettingsPage(SettingsPage::Units));
        press(&mut shell, &[KeyCode::Char('n')]);
        let text = drawn(&mut shell);
        assert!(lines(&text)[0].contains("INSERT"), "{text}");
        assert!(text.contains("Add unit"), "{text}");

        press(&mut shell, &[KeyCode::Esc]);
        let text = drawn(&mut shell);
        assert!(!lines(&text)[0].contains("INSERT"), "{text}");
        assert!(
            text.contains("Settings › Units"),
            "esc closes only the Dialog:\n{text}"
        );
    }

    #[test]
    fn the_unit_form_offers_none_priced_by_hand_first_and_hides_the_symbol_on_it() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.update(Action::OpenSettingsPage(SettingsPage::Units));
        press(&mut shell, &[KeyCode::Char('n')]);
        press(&mut shell, &[KeyCode::Tab; 4]);
        let text = drawn(&mut shell);
        assert!(
            text.contains("None (priced by hand)"),
            "the default:\n{text}"
        );
        assert!(!text.contains("Symbol"), "{text}");

        press(&mut shell, &[KeyCode::Left]);
        let text = drawn(&mut shell);
        assert!(
            text.contains("None (priced by hand)"),
            "it is first:\n{text}"
        );

        press(&mut shell, &[KeyCode::Right]);
        let text = drawn(&mut shell);
        assert!(!text.contains("None (priced by hand)"), "{text}");
        assert!(
            text.contains("Symbol"),
            "a source shows the symbol:\n{text}"
        );
    }

    #[test]
    fn a_request_less_custom_source_is_added_through_the_units_price_sources_table() {
        crate::locale::init_for_tests();
        let dir = tempfile::TempDir::new().unwrap();
        // The folder holding Price Sources must be the user's alone, as the ownership check wants.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        let path = dir.path().join("personal-ledger.conf");
        let writer = ConfigWriter::new(Some(path.clone()), lib_config::Overrides::default());
        let (stores, _) = Stores::fake(lib_database::FakeStores::sample(SAMPLE_DAY));
        // Configured before the Ledger opens, so its Units read this device's Price Sources.
        let mut shell = Shell::with_keybindings(KeyBindingConfig::default(), test_clock())
            .with_configuration(&lib_config::Config::default(), writer)
            .with_open_ledger("test.pldb", stores);
        shell.update(Action::OpenSettingsPage(SettingsPage::Units));
        press(
            &mut shell,
            &[KeyCode::Char('o'), KeyCode::Tab, KeyCode::Char('n')],
        );
        type_text(&mut shell, "House");
        press(&mut shell, &[KeyCode::Tab]);
        type_text(&mut shell, "Council valuation");
        press(&mut shell, &[KeyCode::Enter]);

        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "[Price-Source-house]\nname = \"House\"\nupdates = daily\nnote = \"Council valuation\"\n"
        );
        let text = drawn_at(&mut shell, 160, 40);
        assert!(!text.contains("Add price source"), "it closed:\n{text}");
        assert!(
            row_of(&text, "House").contains('—'),
            "its SOURCE is a dash:\n{text}"
        );
    }

    #[test]
    fn settings_accounts_keys_open_the_not_yet_built_dialog() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.update(Action::OpenSettingsPage(SettingsPage::Accounts));
        press(&mut shell, &[KeyCode::Char('e')]);
        let text = drawn(&mut shell);
        assert!(text.contains("accounts edit"), "{text}");
        assert!(shell.not_yet_built.is_some());
        assert_eq!(shell.status_message, None);
        assert_eq!(shell.view.id(), ViewId::Settings);
    }

    #[test]
    fn esc_on_a_settings_page_returns_to_the_index_then_leaves_settings() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.update(Action::OpenSettings);
        assert_eq!(shell.view_stack.len(), 1);
        press(
            &mut shell,
            &[
                KeyCode::Char('j'),
                KeyCode::Enter,
                KeyCode::Char(']'),
                KeyCode::Char('p'),
            ],
        );
        press(&mut shell, &[KeyCode::Down, KeyCode::Enter]);
        assert_eq!(
            shell.view_stack.len(),
            1,
            "paging pushed onto the view stack"
        );
        assert!(drawn(&mut shell).contains("Settings › Logs"));

        press(&mut shell, &[KeyCode::Esc]);
        assert_eq!(shell.view.id(), ViewId::Settings);
        assert!(!drawn(&mut shell).contains("Settings ›"), "still on a page");

        press(&mut shell, &[KeyCode::Esc]);
        assert_eq!(shell.view.id(), ViewId::Dashboard);
        assert_eq!(shell.settings_page.get(), SettingsPage::Logs);
    }

    #[test]
    fn esc_closes_a_colour_popup_before_it_leaves_the_display_page() {
        let dir = tempfile::TempDir::new().unwrap();
        let (mut shell, _) = writing_to(&dir, &[]);
        shell.update(Action::OpenSettingsPage(SettingsPage::Display));
        press(&mut shell, &[KeyCode::Enter]);
        assert!(matches!(
            shell.settings_popup,
            Some(SettingsPopup::Colour(_))
        ));
        press(&mut shell, &[KeyCode::Esc]);
        assert!(shell.settings_popup.is_none());
        assert!(
            shell
                .view
                .hints("esc")
                .is_some_and(|hints| hints.iter().any(|(key, _)| key == "[/]"))
        );
    }

    #[test]
    fn g_s_lands_on_the_index_with_the_page_last_left_selected() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.update(Action::OpenSettingsPage(SettingsPage::Backup));
        press(&mut shell, &[KeyCode::Char('g'), KeyCode::Char('d')]);
        assert_eq!(shell.view.id(), ViewId::Dashboard);

        press(&mut shell, &[KeyCode::Char('g'), KeyCode::Char('s')]);
        assert_eq!(shell.view.id(), ViewId::Settings);
        let text = drawn(&mut shell);
        assert!(
            text.contains("18 pages") && !text.contains("Settings ›"),
            "{text}"
        );
        assert_eq!(shell.settings_page.get(), SettingsPage::Backup);

        // From a page of the open Settings, too.
        press(
            &mut shell,
            &[KeyCode::Enter, KeyCode::Char('g'), KeyCode::Char('s')],
        );
        assert!(!drawn(&mut shell).contains("Settings ›"));
    }

    #[test]
    fn the_settings_command_opens_a_page_by_name_and_tab_completes_it() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.update(Action::OpenCommandPopup);
        for c in "settings SY".chars() {
            shell.handle_event(Event::Key(KeyEvent::new(
                KeyCode::Char(c),
                KeyModifiers::NONE,
            )));
        }
        press(&mut shell, &[KeyCode::Tab]);
        assert_eq!(shell.palette.input(), Some("settings sync-server"));
        press(&mut shell, &[KeyCode::Enter]);
        assert_eq!(shell.view.id(), ViewId::Settings);
        assert!(drawn(&mut shell).contains("Settings › Sync server"));

        press(&mut shell, &[KeyCode::Esc]);
        assert_eq!(shell.settings_page.get(), SettingsPage::SyncServer);
        assert_eq!(shell.view.id(), ViewId::Settings);
    }

    /// Opens the palette and types `text` into it.
    fn type_command(shell: &mut Shell, text: &str) {
        shell.update(Action::OpenCommandPopup);
        for c in text.chars() {
            shell.handle_event(Event::Key(KeyEvent::new(
                KeyCode::Char(c),
                KeyModifiers::NONE,
            )));
        }
    }

    /// `field [value]` sent as the field's [`Action::SetSetting`], as its row's `enter` sends it.
    fn set(shell: &mut Shell, text: &str) {
        let (name, value) = text
            .split_once(char::is_whitespace)
            .map_or((text, None), |(name, value)| (name, Some(value.trim())));
        let field = SettingField::from_command_name(name).expect("a Settings field");
        shell.update(Action::SetSetting(
            field,
            value.filter(|value| !value.is_empty()).map(str::to_string),
        ));
    }

    fn run_command(shell: &mut Shell, text: &str) {
        type_command(shell, text);
        press(shell, &[KeyCode::Enter]);
    }

    #[test]
    fn set_date_style_and_the_rows_enter_land_on_the_same_preference() {
        crate::locale::init_for_tests();
        let by_command_dir = tempfile::TempDir::new().unwrap();
        let (mut by_command, _) = writing_to(&by_command_dir, &[]);
        set(&mut by_command, "date-style iso");
        assert_eq!(
            by_command.settings_values.borrow().configuration.date_style,
            Some(lib_core::DateStyle::Iso)
        );
        assert_eq!(by_command.settings_page.get(), SettingsPage::Display);

        // The Date style row, opened with `enter`, moved one segment back from the Locale's
        // default to iso, and saved with `enter`.
        let (mut by_key, _) = writing_to(&by_command_dir, &[]);
        by_key.update(Action::OpenSettingsPage(SettingsPage::Display));
        press(
            &mut by_key,
            &[
                KeyCode::Char('j'),
                KeyCode::Char('j'),
                KeyCode::Enter,
                KeyCode::Left,
                KeyCode::Enter,
            ],
        );
        assert_eq!(
            *by_key.settings_values.borrow(),
            *by_command.settings_values.borrow()
        );
    }

    #[test]
    fn set_with_no_value_opens_the_field_in_place_and_echoes_it_as_the_command() {
        crate::locale::init_for_tests();
        let dir = tempfile::TempDir::new().unwrap();
        let (mut shell, _) = writing_to(&dir, &[]);
        set(&mut shell, "date-style");
        assert!(shell.view.editing(), "the field is open in place");
        let text = drawn(&mut shell);
        assert!(lines(&text)[0].contains("INSERT"), "{text}");
        assert!(
            text.contains(":set date-style default▌  — the same edit as a command"),
            "{text}"
        );

        press(&mut shell, &[KeyCode::Right]);
        assert!(drawn(&mut shell).contains(":set date-style short▌"));
        press(&mut shell, &[KeyCode::Esc]);
        assert!(!drawn(&mut shell).contains(":set date-style"));
    }

    #[test]
    fn set_refuses_an_unknown_field_a_value_it_doesnt_take_and_a_read_only_field() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        set(&mut shell, "fy-start smarch");
        assert_eq!(
            shell.status_message.as_deref(),
            Some("smarch isn't a value fy-start takes")
        );
        assert_eq!(stored(&shell).2, lib_core::FinancialYearStart::JULY);

        set(&mut shell, "glyphs ascii");
        assert!(
            shell
                .status_message
                .as_deref()
                .is_some_and(|message| message.contains("personal-ledger.conf")),
            "{:?}",
            shell.status_message
        );
    }

    #[test]
    fn set_saves_a_ledger_name_with_spaces_and_the_colour_preferences() {
        crate::locale::init_for_tests();
        let dir = tempfile::TempDir::new().unwrap();
        let (mut shell, _) = writing_to(&dir, &[]);
        set(&mut shell, "ledger-name The Teda house");
        assert_eq!(stored(&shell).0, "The Teda house");

        set(&mut shell, "appearance light");
        assert_eq!(
            shell.colours.colour_appearance(),
            Some(ColourAppearance::Light)
        );
        set(&mut shell, "colour-theme NORD");
        assert_eq!(shell.colours.colour_theme(), Some("nord"));
    }

    /// The Open Ledger's stored Ledger name, Owner and Financial year start.
    fn stored(shell: &Shell) -> (String, Option<String>, lib_core::FinancialYearStart) {
        let reads = &shell
            .ledger
            .as_ref()
            .expect("a test Ledger is open")
            .units
            .settings
            .ledger;
        (
            reads.ledger_name().as_str().to_string(),
            reads.ledger_owner().map(|owner| owner.as_str().to_string()),
            reads.ledger_financial_year_start(),
        )
    }

    #[test]
    fn set_saves_a_ledger_preference_once_and_says_so_like_the_desktop() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        set(&mut shell, "ledger-name   Teda house  ");
        assert_eq!(stored(&shell).0, "Teda house", "saved trimmed");
        assert_eq!(
            shell.status_message.as_deref(),
            Some("ledger name changed to Teda house")
        );
        assert_eq!(shell.settings_page.get(), SettingsPage::Ledger);

        set(&mut shell, "owner Alex Teda");
        assert_eq!(stored(&shell).1.as_deref(), Some("Alex Teda"));
        assert_eq!(
            shell.status_message.as_deref(),
            Some("owner changed to Alex Teda")
        );

        set(&mut shell, "fy-start OCTOBER");
        assert_eq!(stored(&shell).2.month(), 10);
        assert_eq!(
            shell.status_message.as_deref(),
            Some("financial year starts changed to October")
        );
        let text = drawn(&mut shell);
        assert!(
            row_of(&text, "ledger name").contains("Teda house"),
            "{text}"
        );
        assert!(
            row_of(&text, "financial year starts").contains("October"),
            "{text}"
        );
    }

    #[test]
    fn set_fy_start_takes_every_month_by_its_full_english_name() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        for (month, name) in crate::view::settings::field::MONTHS.iter().enumerate() {
            set(&mut shell, &format!("fy-start {}", name.to_uppercase()));
            assert_eq!(
                stored(&shell).2.month(),
                u8::try_from(month + 1).unwrap(),
                "{name}"
            );
        }
        set(&mut shell, "fy-start oct");
        assert_eq!(
            shell.status_message.as_deref(),
            Some("oct isn't a value fy-start takes")
        );
        assert_eq!(
            stored(&shell).2.month(),
            12,
            "an abbreviation writes nothing"
        );
    }

    #[test]
    fn a_blank_or_over_long_ledger_name_is_refused_and_writes_nothing() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        let long = "x".repeat(lib_core::LedgerName::NAME_MAX + 1);
        set(&mut shell, &format!("ledger-name {long}"));
        assert_eq!(
            shell.status_message.as_deref(),
            Some("A ledger name is at most 60 characters")
        );
        assert_eq!(stored(&shell).0, "Sample Ledger");

        // In place: emptied and saved, the field stays open on the refusal.
        shell.update(Action::SetSetting(SettingField::LedgerName, None));
        press(&mut shell, &[KeyCode::Backspace; 13]);
        press(&mut shell, &[KeyCode::Char(' '), KeyCode::Enter]);
        assert_eq!(
            shell.status_message.as_deref(),
            Some("A Ledger needs a name")
        );
        assert!(shell.view.editing(), "the typed text is kept open");
        assert_eq!(stored(&shell).0, "Sample Ledger");
    }

    #[test]
    fn a_value_equal_to_whats_stored_once_trimmed_writes_and_says_nothing() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.status_message = None;
        set(&mut shell, "ledger-name  Sample Ledger ");
        set(&mut shell, "owner Sam Sample");
        set(&mut shell, "fy-start july");
        assert_eq!(shell.status_message, None);

        // In place, the field closes with nothing said.
        shell.update(Action::SetSetting(SettingField::Owner, None));
        press(&mut shell, &[KeyCode::Char(' '), KeyCode::Enter]);
        assert!(!shell.view.editing());
        assert_eq!(shell.status_message, None);
    }

    #[test]
    fn set_owner_with_no_value_opens_the_field_and_emptying_it_clears_the_owner() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        set(&mut shell, "owner");
        assert!(shell.view.editing(), "the owner is open in place");
        press(&mut shell, &[KeyCode::Backspace; 10]);
        press(&mut shell, &[KeyCode::Enter]);
        assert_eq!(stored(&shell).1, None);
        assert_eq!(shell.status_message.as_deref(), Some("owner cleared"));
        assert!(row_of(&drawn(&mut shell), "owner").contains("none"));

        set(&mut shell, "ledger-name");
        assert!(shell.view.editing(), "the ledger name is open in place");
    }

    #[test]
    fn the_financial_year_list_saves_on_enter_and_esc_discards() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.update(Action::SetSetting(SettingField::FinancialYearStart, None));
        press(&mut shell, &[KeyCode::Char('j'), KeyCode::Esc]);
        assert_eq!(stored(&shell).2, lib_core::FinancialYearStart::JULY);
        shell.update(Action::SetSetting(SettingField::FinancialYearStart, None));
        press(
            &mut shell,
            &[KeyCode::Char('k'), KeyCode::Char('k'), KeyCode::Enter],
        );
        assert_eq!(stored(&shell).2.month(), 5);
        assert_eq!(
            shell.status_message.as_deref(),
            Some("financial year starts changed to May")
        );
    }

    #[test]
    fn set_on_a_ledger_preference_with_no_ledger_open_is_refused() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.update(Action::CloseLedger);
        for field in [
            SettingField::LedgerName,
            SettingField::Owner,
            SettingField::FinancialYearStart,
        ] {
            shell.status_message = None;
            shell.update(Action::SetSetting(field, Some("january".into())));
            assert!(
                shell
                    .status_message
                    .as_deref()
                    .is_some_and(|message| message.contains(OPEN_COMMAND)),
                "{field:?}: {:?}",
                shell.status_message
            );
        }
    }

    #[test]
    fn tab_completes_the_sync_server_and_backups_commands() {
        crate::locale::init_for_tests();
        for (typed, completed) in [
            ("sync-server e", "sync-server edit"),
            ("sync-server s", "sync-server sync"),
            ("backups edit", "backups edit-git"),
            ("backups ex", "backups export"),
        ] {
            let mut shell = opened();
            type_command(&mut shell, typed);
            press(&mut shell, &[KeyCode::Tab]);
            assert_eq!(shell.palette.input(), Some(completed), "{typed}");
        }
    }

    #[test]
    fn sync_edit_opens_the_sync_server_page_with_its_edit_overlay() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        run_command(&mut shell, "sync-server edit");
        assert_eq!(shell.view.id(), ViewId::Settings);
        assert_eq!(shell.settings_page.get(), SettingsPage::SyncServer);
        let text = drawn(&mut shell);
        assert!(text.contains("edit sync server"), "{text}");
        assert!(lines(&text)[0].contains("INSERT"), "{text}");

        // `esc` closes the overlay, then returns to the index with the page selected.
        press(&mut shell, &[KeyCode::Esc, KeyCode::Esc]);
        assert_eq!(shell.view.id(), ViewId::Settings);
        assert!(!drawn(&mut shell).contains("Settings ›"));
        assert_eq!(shell.settings_page.get(), SettingsPage::SyncServer);
    }

    #[test]
    fn sync_now_and_backup_now_open_the_not_yet_built_dialog() {
        crate::locale::init_for_tests();
        for command in ["sync-server sync", "backups create", "backups export"] {
            let mut shell = opened();
            run_command(&mut shell, command);
            assert_eq!(
                shell
                    .not_yet_built
                    .as_ref()
                    .map(|dialog| dialog.view_model().title),
                Some(command.to_string()),
                "{command}"
            );
            assert_eq!(shell.status_message, None, "{command}");
        }

        // The page's own key does the same.
        let mut shell = opened();
        shell.update(Action::OpenSettingsPage(SettingsPage::SyncServer));
        press(&mut shell, &[KeyCode::Char('s')]);
        assert_eq!(
            shell
                .not_yet_built
                .as_ref()
                .map(|dialog| dialog.view_model().title),
            Some("sync-server sync".to_string())
        );

        // From a page of an open Settings, too, without stacking a second Settings.
        let mut shell = opened();
        shell.update(Action::OpenSettingsPage(SettingsPage::General));
        let depth = shell.view_stack.len();
        run_command(&mut shell, "backups edit-git");
        assert_eq!(shell.view_stack.len(), depth);
        assert!(drawn(&mut shell).contains("set up git backup"));
    }

    #[test]
    fn the_page_picker_keeps_normal_mode_and_shows_its_own_hints() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.update(Action::OpenSettingsPage(SettingsPage::General));
        // Wide enough for the configuration file label beside the hints.
        let page_footer = drawn_at(&mut shell, 140, 30)
            .lines()
            .last()
            .unwrap_or_default()
            .to_string();
        assert!(
            page_footer.contains("[/] pages · p picker · esc settings"),
            "{page_footer}"
        );

        press(&mut shell, &[KeyCode::Char('p')]);
        let text = drawn(&mut shell);
        assert!(text.contains("Go to Settings Page"), "{text}");
        assert!(!lines(&text)[0].contains("INSERT"), "{text}");
        let picker_footer = footer(&mut shell);
        assert!(picker_footer.contains("NORMAL"), "{picker_footer}");
        assert!(picker_footer.contains("esc close"), "{picker_footer}");

        // `g` reaches the picker rather than arming the jump leader.
        press(
            &mut shell,
            &[
                KeyCode::Char('G'),
                KeyCode::Char('g'),
                KeyCode::Char('j'),
                KeyCode::Enter,
            ],
        );
        assert!(!shell.pending_leader);
        assert_eq!(shell.view.id(), ViewId::Settings);
        assert!(drawn(&mut shell).contains("Settings › Display"));
    }

    #[test]
    fn settings_draws_at_96_by_30_and_on_a_taller_terminal() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.update(Action::OpenSettings);
        for (width, height) in [(96, 30), (96, 50)] {
            let text = drawn_at(&mut shell, width, height);
            for page in SettingsPage::ALL {
                assert!(
                    text.contains(&page.label()),
                    "{page:?} at {height}:\n{text}"
                );
            }
            assert!(text.contains("this device \u{2500}"), "{text}");
            assert!(text.contains("this ledger \u{2500}"), "{text}");
        }
    }

    #[test]
    fn settings_docks_its_index_at_large_and_keeps_the_page_and_focus_across_a_resize() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.update(Action::OpenSettingsPage(SettingsPage::Display));

        let text = drawn_at(&mut shell, 171, 53);
        assert!(!text.contains("Settings ›"), "{text}");
        assert!(text.contains("this device \u{2500}"), "{text}");
        let footer = lines(&text).last().copied().unwrap_or_default().to_string();
        assert!(footer.contains("[/] pages · esc index"), "{footer}");

        // Docked, `p` does nothing: no picker opens.
        press(&mut shell, &[KeyCode::Char('p')]);
        assert!(!drawn_at(&mut shell, 171, 53).contains("Go to Settings Page"));

        // Back at Medium the same page shows under its breadcrumb, and `p` is the picker again.
        assert!(drawn_at(&mut shell, 128, 69).contains("Settings › Display"));
        press(&mut shell, &[KeyCode::Char('p')]);
        assert!(drawn_at(&mut shell, 128, 69).contains("Go to Settings Page"));
    }

    #[test]
    fn units_docks_its_detail_pane_at_x_large_and_an_outcome_raises_no_toast_there() {
        crate::locale::init_for_tests();
        let mut shell = opened();
        shell.update(Action::OpenUnits);

        assert!(!drawn_at(&mut shell, 213, 53).contains("ACTIVITY"));
        assert!(drawn_at(&mut shell, 256, 72).contains("ACTIVITY"));

        // btc, the second Unit, is held by an Account, so `d` deactivates it on `enter`.
        press(
            &mut shell,
            &[KeyCode::Char('j'), KeyCode::Char('d'), KeyCode::Enter],
        );
        assert!(!shell.view.dialog_open());
        assert!(shell.toasts.visible().is_empty(), "it went to ACTIVITY");
        assert!(drawn_at(&mut shell, 256, 72).contains("Deactivated"));

        assert!(!drawn_at(&mut shell, 213, 53).contains("ACTIVITY"));
    }

    #[test]
    fn selecting_the_unit_new_command_and_pressing_enter_opens_the_new_unit_popup() {
        let mut shell = opened();
        shell.update(Action::OpenCommandPopup);
        for c in "units new".chars() {
            let action = shell
                .map_event(Event::Key(KeyEvent::new(
                    KeyCode::Char(c),
                    KeyModifiers::NONE,
                )))
                .expect("typing a filter character always maps to an action");
            shell.update(action);
        }

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Enter,
                KeyModifiers::NONE,
            )))
            .expect("enter on the `unit new` command always maps to an action");
        shell.update(action);

        assert!(shell.view.dialog_open());
        assert!(!shell.palette.is_open());
    }

    #[test]
    fn selecting_the_unit_edit_command_and_pressing_enter_opens_the_edit_unit_popup() {
        let mut shell = opened();
        shell.update(Action::OpenCommandPopup);
        for c in "units edit".chars() {
            let action = shell
                .map_event(Event::Key(KeyEvent::new(
                    KeyCode::Char(c),
                    KeyModifiers::NONE,
                )))
                .expect("typing a filter character always maps to an action");
            shell.update(action);
        }

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Enter,
                KeyModifiers::NONE,
            )))
            .expect("enter on the `unit edit` command always maps to an action");
        shell.update(action);

        assert!(shell.view.dialog_open());
        assert!(!shell.palette.is_open());
    }

    #[test]
    fn selecting_the_unit_delete_command_and_pressing_enter_opens_the_delete_unit_popup() {
        let mut shell = opened();
        shell.update(Action::OpenCommandPopup);
        for c in "units delete".chars() {
            let action = shell
                .map_event(Event::Key(KeyEvent::new(
                    KeyCode::Char(c),
                    KeyModifiers::NONE,
                )))
                .expect("typing a filter character always maps to an action");
            shell.update(action);
        }

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Enter,
                KeyModifiers::NONE,
            )))
            .expect("enter on the `unit delete` command always maps to an action");
        shell.update(action);

        assert!(shell.view.dialog_open());
        assert!(!shell.palette.is_open());
    }

    #[test]
    fn renders_the_open_new_unit_popup_without_panicking() {
        let mut shell = opened();
        shell.update(Action::OpenNewUnitPopup);

        let backend = TestBackend::new(96, 30);
        let mut terminal = Terminal::new(backend).expect("test backend should initialise");

        terminal
            .draw(|frame| shell.draw(frame))
            .expect("drawing the shell with the new unit popup open should not error");
    }

    #[test]
    fn renders_the_open_edit_unit_popup_without_panicking() {
        let mut shell = opened();
        shell.update(Action::RunUnitsCommand(
            lib_units::presenter::UnitsPageEvent::Edit(None),
        ));

        let backend = TestBackend::new(96, 30);
        let mut terminal = Terminal::new(backend).expect("test backend should initialise");

        terminal
            .draw(|frame| shell.draw(frame))
            .expect("drawing the shell with the edit unit popup open should not error");
    }

    #[test]
    fn renders_the_open_delete_unit_popup_without_panicking() {
        let mut shell = opened();
        shell.update(Action::RunUnitsCommand(
            lib_units::presenter::UnitsPageEvent::Delete(None),
        ));

        let backend = TestBackend::new(96, 30);
        let mut terminal = Terminal::new(backend).expect("test backend should initialise");

        terminal
            .draw(|frame| shell.draw(frame))
            .expect("drawing the shell with the delete unit popup open should not error");
    }

    #[test]
    fn selecting_the_settings_command_and_pressing_enter_opens_the_settings_view() {
        // `settings` is real content (`docs/ux/tui-mockups/05-settings/README.md`), so it's
        // dispatched from `Enter` alongside `unit`/`dashboard`, unlike the 8 empty placeholder
        // boxes.
        let mut shell = opened();
        shell.update(Action::OpenCommandPopup);
        for c in "settings".chars() {
            let action = shell
                .map_event(Event::Key(KeyEvent::new(
                    KeyCode::Char(c),
                    KeyModifiers::NONE,
                )))
                .expect("typing a filter character always maps to an action");
            shell.update(action);
        }

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Enter,
                KeyModifiers::NONE,
            )))
            .expect("enter on the `settings` command always maps to an action");
        shell.update(action);

        assert_eq!(shell.view.id(), ViewId::Settings);
        assert!(!shell.palette.is_open());
    }

    #[test]
    fn esc_at_rest_is_a_no_op_with_an_empty_view_stack() {
        let mut shell = opened();
        assert!(shell.view_stack.is_empty());

        let action = shell
            .map_event(Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)))
            .expect("esc while no popup is open always maps to an action");
        assert_eq!(action, Action::PopView);
        shell.update(action);

        assert_eq!(shell.view.id(), ViewId::Dashboard);
        assert!(shell.view_stack.is_empty());
    }

    #[test]
    fn opening_a_new_view_pushes_the_outgoing_one_and_esc_pops_back_to_it() {
        let mut shell = opened();
        shell.update(Action::OpenUnits);
        assert_eq!(shell.view.id(), ViewId::Units);
        assert_eq!(shell.view_stack.len(), 1);

        shell.update(Action::OpenAccounts);
        assert_eq!(shell.view.id(), ViewId::Accounts);
        assert_eq!(shell.view_stack.len(), 2);

        let action = shell
            .map_event(Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)))
            .expect("esc while no popup is open always maps to an action");
        shell.update(action);

        assert_eq!(shell.view.id(), ViewId::Units);
        assert_eq!(shell.view_stack.len(), 1);
    }

    #[test]
    fn opening_dashboard_clears_the_view_stack() {
        let mut shell = opened();
        shell.update(Action::OpenUnits);
        shell.update(Action::OpenAccounts);
        assert_eq!(shell.view_stack.len(), 2);

        shell.update(Action::OpenDashboard);

        assert_eq!(shell.view.id(), ViewId::Dashboard);
        assert!(shell.view_stack.is_empty());
    }

    #[test]
    fn reopening_the_already_active_view_is_a_no_op() {
        let mut shell = opened();
        shell.update(Action::OpenUnits);
        assert_eq!(shell.view_stack.len(), 1);

        shell.update(Action::OpenUnits);

        assert_eq!(shell.view.id(), ViewId::Units);
        assert_eq!(
            shell.view_stack.len(),
            1,
            "the stack should stay untouched when re-opening the active view"
        );
    }

    #[test]
    fn lowercase_q_quits_the_shell_at_rest() {
        let mut shell = opened();
        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('q'),
                KeyModifiers::NONE,
            )))
            .expect("q always maps to an action while no popup is open");
        assert_eq!(action, Action::GracefulQuit);
        shell.update(action);

        assert!(shell.should_quit);
    }

    #[test]
    fn lowercase_q_is_ordinary_input_while_the_command_popup_is_open() {
        let mut shell = opened();
        shell.update(Action::OpenCommandPopup);

        let action = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('q'),
            KeyModifiers::NONE,
        )));
        assert_eq!(action, Some(Action::NoOp));
        assert_eq!(shell.palette.input(), Some("q"));
        assert!(!shell.should_quit);
    }

    fn category_id_by_name(shell: &Shell, name: &str) -> lib_core::RowID {
        shell
            .view
            .category_store()
            .expect("Categories view should expose its store")
            .nodes()
            .iter()
            .find(|node| node.name == name)
            .unwrap_or_else(|| panic!("fixture should seed a category named {name}"))
            .id
    }

    fn tag_exists(shell: &Shell, name: &str) -> bool {
        shell
            .view
            .tag_store()
            .expect("Tags view should expose its store")
            .tags()
            .iter()
            .any(|tag| tag.name == name)
    }

    fn tag_id_by_name(shell: &Shell, name: &str) -> lib_core::RowID {
        shell
            .view
            .tag_store()
            .expect("Tags view should expose its store")
            .tags()
            .iter()
            .find(|tag| tag.name == name)
            .unwrap_or_else(|| panic!("fixture should seed a tag named {name}"))
            .id
    }

    fn account_exists(shell: &Shell, name: &str) -> bool {
        shell
            .view
            .account_store()
            .expect("Accounts view should expose its store")
            .accounts()
            .iter()
            .any(|account| account.name == name)
    }

    fn payee_exists(shell: &Shell, name: &str) -> bool {
        shell
            .view
            .payee_store()
            .expect("Payees view should expose its store")
            .payees()
            .iter()
            .any(|payee| payee.name == name)
    }

    fn account_id_by_name(shell: &Shell, name: &str) -> lib_core::RowID {
        shell
            .view
            .account_store()
            .expect("Accounts view should expose its store")
            .accounts()
            .iter()
            .find(|account| account.name == name)
            .unwrap_or_else(|| panic!("fixture should seed an account named {name}"))
            .id
    }

    fn payee_id_by_name(shell: &Shell, name: &str) -> lib_core::RowID {
        shell
            .view
            .payee_store()
            .expect("Payees view should expose its store")
            .payees()
            .iter()
            .find(|payee| payee.name == name)
            .unwrap_or_else(|| panic!("fixture should seed a payee named {name}"))
            .id
    }

    #[test]
    fn m_on_the_categories_view_opens_the_move_popup() {
        let mut shell = opened();
        shell.update(Action::OpenCategories);
        assert!(shell.category_popup.is_none());

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('m'),
                KeyModifiers::NONE,
            )))
            .expect("m on the categories view always maps to an action");
        shell.update(action);

        assert!(matches!(shell.category_popup, Some(CategoryPopup::Move(_))));
    }

    #[test]
    fn esc_closes_an_open_category_popup() {
        let mut shell = opened();
        shell.update(Action::OpenCategories);
        let groceries = category_id_by_name(&shell, "Groceries");
        shell.update(Action::OpenCategoryMovePopup(groceries));
        assert!(shell.category_popup.is_some());

        let action = shell
            .map_event(Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)))
            .expect("esc while open always maps to an action");
        shell.update(action);

        assert!(shell.category_popup.is_none());
    }

    #[test]
    fn other_keys_become_typed_input_while_the_move_popup_is_open() {
        let mut shell = opened();
        shell.update(Action::OpenCategories);
        let groceries = category_id_by_name(&shell, "Groceries");
        shell.update(Action::OpenCategoryMovePopup(groceries));

        // 'j' moves the tree selection on the bare view; while the popup is open it's typed
        // input for the `new parent` field instead.
        let action = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('j'),
            KeyModifiers::NONE,
        )));
        assert_eq!(action, Some(Action::CategoryMovePopupInput('j')));
    }

    #[test]
    fn typing_a_valid_path_and_ctrl_s_moves_the_category_and_closes_the_popup() {
        let mut shell = opened();
        shell.update(Action::OpenCategories);
        let groceries = category_id_by_name(&shell, "Groceries");
        let transport = category_id_by_name(&shell, "Transport");

        shell.update(Action::OpenCategoryMovePopup(groceries));
        // Clear the prefilled "expenses/food" and type a different, valid existing path.
        for _ in 0.."expenses/food".chars().count() {
            shell.update(Action::CategoryMovePopupBackspace);
        }
        for c in "expenses/transport".chars() {
            shell.update(Action::CategoryMovePopupInput(c));
        }

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('s'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+s with a valid resolved path always maps to an action");
        shell.update(action);

        assert!(
            shell.category_popup.is_none(),
            "popup should close after a successful move"
        );
        let store = shell.view.category_store().unwrap();
        assert_eq!(store.find(groceries).unwrap().parent_id, Some(transport));
    }

    #[test]
    fn ctrl_s_does_nothing_while_the_path_is_unresolved() {
        let mut shell = opened();
        shell.update(Action::OpenCategories);
        let groceries = category_id_by_name(&shell, "Groceries");
        shell.update(Action::OpenCategoryMovePopup(groceries));
        for _ in 0.."expenses/food".chars().count() {
            shell.update(Action::CategoryMovePopupBackspace);
        }
        for c in "not/a/real/path".chars() {
            shell.update(Action::CategoryMovePopupInput(c));
        }

        let action = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('s'),
            KeyModifiers::CONTROL,
        )));
        assert_eq!(action, None);
        assert!(shell.category_popup.is_some(), "popup should stay open");
    }

    #[test]
    fn ctrl_s_refuses_a_cycle_even_when_the_path_resolves() {
        let mut shell = opened();
        shell.update(Action::OpenCategories);
        let food = category_id_by_name(&shell, "Food");
        shell.update(Action::OpenCategoryMovePopup(food));
        // Food's prefilled input is its current parent's path ("expenses"); replace it with
        // its own descendant Groceries' path — a cycle.
        for _ in 0.."expenses".chars().count() {
            shell.update(Action::CategoryMovePopupBackspace);
        }
        for c in "expenses/food/groceries".chars() {
            shell.update(Action::CategoryMovePopupInput(c));
        }

        let action = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('s'),
            KeyModifiers::CONTROL,
        )));
        assert_eq!(
            action, None,
            "a cycle should never resolve to a MoveCategory action"
        );
    }

    #[test]
    fn ctrl_n_creates_the_missing_segment_then_ctrl_s_moves_into_it() {
        let mut shell = opened();
        shell.update(Action::OpenCategories);
        let groceries = category_id_by_name(&shell, "Groceries");
        let food = category_id_by_name(&shell, "Food");
        let original_count = shell.view.category_store().unwrap().nodes().len();

        shell.update(Action::OpenCategoryMovePopup(groceries));
        for _ in 0.."expenses/food".chars().count() {
            shell.update(Action::CategoryMovePopupBackspace);
        }
        for c in "expenses/food/daily".chars() {
            shell.update(Action::CategoryMovePopupInput(c));
        }

        let create_action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('n'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+n with a creatable path always maps to an action");
        shell.update(create_action);

        let daily_id = {
            let store = shell.view.category_store().unwrap();
            assert_eq!(
                store.nodes().len(),
                original_count + 1,
                "daily should now exist"
            );
            let daily = store
                .nodes()
                .iter()
                .find(|node| node.name == "daily")
                .expect("ctrl+n should have created daily");
            assert_eq!(daily.parent_id, Some(food));
            daily.id
        };
        assert!(
            shell.category_popup.is_some(),
            "popup should stay open after ^n"
        );

        let move_action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('s'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+s now resolves since daily exists");
        shell.update(move_action);

        let store = shell.view.category_store().unwrap();
        assert_eq!(store.find(groceries).unwrap().parent_id, Some(daily_id));
    }

    #[test]
    fn renders_the_open_category_move_popup_without_panicking() {
        let mut shell = opened();
        shell.update(Action::OpenCategories);
        let groceries = category_id_by_name(&shell, "Groceries");
        shell.update(Action::OpenCategoryMovePopup(groceries));

        let backend = TestBackend::new(96, 30);
        let mut terminal = Terminal::new(backend).expect("test backend should initialise");

        terminal
            .draw(|frame| shell.draw(frame))
            .expect("drawing the shell with the move popup open should not error");
    }

    #[test]
    fn n_on_the_categories_view_opens_the_new_popup_for_a_child_of_the_selection() {
        let mut shell = opened();
        shell.update(Action::OpenCategories);
        assert!(shell.category_popup.is_none());

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('n'),
                KeyModifiers::NONE,
            )))
            .expect("n on the categories view always maps to an action");
        shell.update(action);

        assert!(matches!(shell.category_popup, Some(CategoryPopup::New(_))));
    }

    #[test]
    fn shift_n_on_a_root_selection_does_nothing() {
        // The default selection is the Income root, which has no parent for a sibling to
        // attach under.
        let mut shell = opened();
        shell.update(Action::OpenCategories);

        let action = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('N'),
            KeyModifiers::NONE,
        )));
        assert_eq!(action, None);
        assert!(shell.category_popup.is_none());
    }

    #[test]
    fn typing_a_name_and_ctrl_s_creates_the_category_and_closes_the_popup() {
        let mut shell = opened();
        shell.update(Action::OpenCategories);
        let food = category_id_by_name(&shell, "Food");
        let original_count = shell.view.category_store().unwrap().nodes().len();

        shell.update(Action::OpenCategoryNewPopup(food));
        for c in "Snacks".chars() {
            shell.update(Action::CategoryNewPopupInput(c));
        }

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('s'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+s with a valid draft always maps to an action");
        shell.update(action);

        assert!(
            shell.category_popup.is_none(),
            "popup should close after ctrl+s"
        );
        let store = shell.view.category_store().unwrap();
        assert_eq!(store.nodes().len(), original_count + 1);
        let snacks = store
            .nodes()
            .iter()
            .find(|node| node.name == "Snacks")
            .expect("Snacks should now exist");
        assert_eq!(snacks.parent_id, Some(food));
    }

    #[test]
    fn ctrl_s_does_nothing_while_the_name_is_empty() {
        let mut shell = opened();
        shell.update(Action::OpenCategories);
        let food = category_id_by_name(&shell, "Food");
        shell.update(Action::OpenCategoryNewPopup(food));

        let action = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('s'),
            KeyModifiers::CONTROL,
        )));
        assert_eq!(action, None);
        assert!(shell.category_popup.is_some(), "popup should stay open");
    }

    #[test]
    fn ctrl_s_does_nothing_on_a_case_insensitive_sibling_clash() {
        let mut shell = opened();
        shell.update(Action::OpenCategories);
        let food = category_id_by_name(&shell, "Food");
        shell.update(Action::OpenCategoryNewPopup(food));
        for c in "groceries".chars() {
            // Food already has "Groceries".
            shell.update(Action::CategoryNewPopupInput(c));
        }

        let action = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('s'),
            KeyModifiers::CONTROL,
        )));
        assert_eq!(action, None);
    }

    #[test]
    fn ctrl_a_creates_and_keeps_the_popup_open_reset_for_another_sibling() {
        let mut shell = opened();
        shell.update(Action::OpenCategories);
        let food = category_id_by_name(&shell, "Food");

        shell.update(Action::OpenCategoryNewPopup(food));
        for c in "Snacks".chars() {
            shell.update(Action::CategoryNewPopupInput(c));
        }
        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('a'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+a with a valid draft always maps to an action");
        shell.update(action);

        assert!(
            shell.category_popup.is_some(),
            "popup should stay open after ctrl+a"
        );
        let store = shell.view.category_store().unwrap();
        assert!(store.nodes().iter().any(|node| node.name == "Snacks"));

        // The popup should be reset (name cleared) but still targeting Food, so a second
        // sibling can be typed straight away.
        for c in "Drinks".chars() {
            shell.update(Action::CategoryNewPopupInput(c));
        }
        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('s'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+s with the second sibling's valid draft always maps to an action");
        shell.update(action);

        let store = shell.view.category_store().unwrap();
        let drinks = store
            .nodes()
            .iter()
            .find(|node| node.name == "Drinks")
            .expect("Drinks should now exist");
        assert_eq!(drinks.parent_id, Some(food));
        assert!(shell.category_popup.is_none());
    }

    #[test]
    fn n_on_the_accounts_view_opens_the_new_popup() {
        let mut shell = opened();
        shell.update(Action::OpenAccounts);
        assert!(shell.account_popup.is_none());

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('n'),
                KeyModifiers::NONE,
            )))
            .expect("n on the accounts view always maps to an action");
        shell.update(action);

        assert!(matches!(shell.account_popup, Some(AccountPopup::New(_))));
    }

    #[test]
    fn esc_closes_the_account_popup_without_creating_anything() {
        let mut shell = opened();
        shell.update(Action::OpenAccounts);
        let original_count = shell.view.account_store().unwrap().accounts().len();

        shell.update(Action::OpenAccountNewPopup);
        for c in "Side Hustle".chars() {
            shell.update(Action::AccountNewPopupInput(c));
        }
        let action = shell.map_event(Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)));
        shell.update(action.expect("esc always maps to an action while the popup is open"));

        assert!(shell.account_popup.is_none());
        assert_eq!(
            shell.view.account_store().unwrap().accounts().len(),
            original_count
        );
        assert!(!account_exists(&shell, "Side Hustle"));
    }

    #[test]
    fn typing_a_name_and_unit_then_ctrl_s_creates_the_account_and_closes_the_popup() {
        let mut shell = opened();
        shell.update(Action::OpenAccounts);
        let original_count = shell.view.account_store().unwrap().accounts().len();

        shell.update(Action::OpenAccountNewPopup);
        // Focus starts on `type` (the handoff's own default); cycle is type -> unit ->
        // starting bal -> active -> name.
        shell.update(Action::AccountNewPopupTab); // type -> unit
        for c in "AUD".chars() {
            shell.update(Action::AccountNewPopupInput(c));
        }
        shell.update(Action::AccountNewPopupTab); // unit -> starting bal (exact match, advances)
        shell.update(Action::AccountNewPopupTab); // starting bal -> active
        shell.update(Action::AccountNewPopupTab); // active -> name
        for c in "Side Hustle".chars() {
            shell.update(Action::AccountNewPopupInput(c));
        }

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('s'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+s with a valid draft always maps to an action");
        shell.update(action);

        assert!(
            shell.account_popup.is_none(),
            "popup should close after ctrl+s"
        );
        let store = shell.view.account_store().unwrap();
        assert_eq!(store.accounts().len(), original_count + 1);
        assert!(account_exists(&shell, "Side Hustle"));
    }

    #[test]
    fn account_ctrl_s_does_nothing_while_the_name_is_empty() {
        let mut shell = opened();
        shell.update(Action::OpenAccounts);
        shell.update(Action::OpenAccountNewPopup);
        shell.update(Action::AccountNewPopupTab); // off `type`, onto `unit`
        for c in "AUD".chars() {
            shell.update(Action::AccountNewPopupInput(c));
        }

        let action = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('s'),
            KeyModifiers::CONTROL,
        )));
        assert_eq!(action, None);
        assert!(shell.account_popup.is_some(), "popup should stay open");
    }

    #[test]
    fn ctrl_s_does_nothing_while_the_unit_is_unresolved() {
        let mut shell = opened();
        shell.update(Action::OpenAccounts);
        shell.update(Action::OpenAccountNewPopup);
        shell.update(Action::AccountNewPopupTab); // type -> unit
        for c in "ZZZ".chars() {
            // No known Unit matches "ZZZ" — unlike an empty `unit_input` (which `tab()`
            // would auto-complete to the alphabetically-first known Unit, since every string
            // starts with ""), this stays genuinely unresolved across the tabs below.
            shell.update(Action::AccountNewPopupInput(c));
        }
        shell.update(Action::AccountNewPopupTab); // unit (unresolved) -> starting bal
        shell.update(Action::AccountNewPopupTab); // starting bal -> active
        shell.update(Action::AccountNewPopupTab); // active -> name
        for c in "New Account".chars() {
            shell.update(Action::AccountNewPopupInput(c));
        }

        let action = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('s'),
            KeyModifiers::CONTROL,
        )));
        assert_eq!(action, None, "an unresolved unit should never validate");
    }

    #[test]
    fn ctrl_a_creates_and_keeps_the_popup_open_reset_for_another_account() {
        let mut shell = opened();
        shell.update(Action::OpenAccounts);

        shell.update(Action::OpenAccountNewPopup);
        shell.update(Action::AccountNewPopupTab); // type -> unit
        for c in "AUD".chars() {
            shell.update(Action::AccountNewPopupInput(c));
        }
        shell.update(Action::AccountNewPopupTab); // unit -> starting bal
        shell.update(Action::AccountNewPopupTab); // starting bal -> active
        shell.update(Action::AccountNewPopupTab); // active -> name
        for c in "First".chars() {
            shell.update(Action::AccountNewPopupInput(c));
        }

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('a'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+a with a valid draft always maps to an action");
        shell.update(action);

        assert!(
            shell.account_popup.is_some(),
            "popup should stay open after ctrl+a"
        );
        assert!(account_exists(&shell, "First"));

        // The popup should be reset — name cleared, unit kept, but focus back on `type` (its
        // own initial-focus convention) — so tab back to `name` before typing the next one.
        shell.update(Action::AccountNewPopupTab); // type -> unit
        shell.update(Action::AccountNewPopupTab); // unit (AUD, exact match) -> starting bal
        shell.update(Action::AccountNewPopupTab); // starting bal -> active
        shell.update(Action::AccountNewPopupTab); // active -> name
        for c in "Second".chars() {
            shell.update(Action::AccountNewPopupInput(c));
        }
        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('s'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+s with the second account's valid draft always maps to an action");
        shell.update(action);

        assert!(account_exists(&shell, "Second"));
        assert!(shell.account_popup.is_none());
    }

    #[test]
    fn renders_the_open_account_new_popup_without_panicking() {
        let mut shell = opened();
        shell.update(Action::OpenAccounts);
        shell.update(Action::OpenAccountNewPopup);

        let backend = TestBackend::new(96, 30);
        let mut terminal = Terminal::new(backend).expect("test backend should initialise");
        terminal
            .draw(|frame| shell.draw(frame))
            .expect("drawing the shell with the account popup open should not error");
    }

    #[test]
    fn e_on_the_accounts_view_opens_the_edit_popup_for_the_selection() {
        let mut shell = opened();
        shell.update(Action::OpenAccounts);
        assert!(shell.account_popup.is_none());

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('e'),
                KeyModifiers::NONE,
            )))
            .expect("e on the accounts view always maps to an action");
        shell.update(action);

        assert!(matches!(shell.account_popup, Some(AccountPopup::Edit(_))));
    }

    #[test]
    fn esc_closes_the_account_edit_popup_without_changing_anything() {
        let mut shell = opened();
        shell.update(Action::OpenAccounts);
        let wallet = account_id_by_name(&shell, "Wallet");

        shell.update(Action::OpenAccountEditPopup(wallet));
        for c in "!!!".chars() {
            shell.update(Action::AccountEditPopupInput(c));
        }
        let action = shell.map_event(Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)));
        shell.update(action.expect("esc always maps to an action while the popup is open"));

        assert!(shell.account_popup.is_none());
        let store = shell.view.account_store().unwrap();
        assert_eq!(store.find(wallet).unwrap().name, "Wallet");
    }

    #[test]
    fn typing_a_new_name_and_ctrl_s_renames_the_account_and_closes_the_popup() {
        let mut shell = opened();
        shell.update(Action::OpenAccounts);
        let wallet = account_id_by_name(&shell, "Wallet");

        shell.update(Action::OpenAccountEditPopup(wallet));
        for c in " Renamed".chars() {
            shell.update(Action::AccountEditPopupInput(c));
        }

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('s'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+s with a valid draft always maps to an action");
        shell.update(action);

        assert!(
            shell.account_popup.is_none(),
            "popup should close after ctrl+s"
        );
        let store = shell.view.account_store().unwrap();
        assert_eq!(store.find(wallet).unwrap().name, "Wallet Renamed");
    }

    #[test]
    fn edit_ctrl_s_does_nothing_while_the_name_is_empty() {
        let mut shell = opened();
        shell.update(Action::OpenAccounts);
        let wallet = account_id_by_name(&shell, "Wallet");
        shell.update(Action::OpenAccountEditPopup(wallet));
        for _ in 0.."Wallet".chars().count() {
            shell.update(Action::AccountEditPopupBackspace);
        }

        let action = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('s'),
            KeyModifiers::CONTROL,
        )));
        assert_eq!(action, None);
        assert!(shell.account_popup.is_some(), "popup should stay open");
    }

    #[test]
    fn h_on_the_type_field_steps_the_account_type_pick() {
        let mut shell = opened();
        shell.update(Action::OpenAccounts);
        let everyday = account_id_by_name(&shell, "Everyday Spending"); // Bank
        shell.update(Action::OpenAccountEditPopup(everyday));
        shell.update(Action::AccountEditPopupTab); // name -> type

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('l'),
                KeyModifiers::NONE,
            )))
            .expect("l on a focused type field always maps to an action");
        shell.update(action);

        let ctrl_s = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('s'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+s with a valid draft always maps to an action");
        shell.update(ctrl_s);

        let store = shell.view.account_store().unwrap();
        assert_eq!(
            store.find(everyday).unwrap().account_type,
            lib_core::AccountType::CreditCard
        );
    }

    #[test]
    fn ctrl_a_deactivates_the_account_and_closes_the_popup() {
        let mut shell = opened();
        shell.update(Action::OpenAccounts);
        let wallet = account_id_by_name(&shell, "Wallet");
        assert!(
            shell
                .view
                .account_store()
                .unwrap()
                .find(wallet)
                .unwrap()
                .is_active
        );

        shell.update(Action::OpenAccountEditPopup(wallet));
        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('a'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+a with a valid draft always maps to an action");
        shell.update(action);

        assert!(shell.account_popup.is_none());
        let store = shell.view.account_store().unwrap();
        assert!(!store.find(wallet).unwrap().is_active);
    }

    #[test]
    fn renders_the_open_account_edit_popup_without_panicking() {
        let mut shell = opened();
        shell.update(Action::OpenAccounts);
        let wallet = account_id_by_name(&shell, "Wallet");
        shell.update(Action::OpenAccountEditPopup(wallet));

        let backend = TestBackend::new(96, 30);
        let mut terminal = Terminal::new(backend).expect("test backend should initialise");
        terminal
            .draw(|frame| shell.draw(frame))
            .expect("drawing the shell with the account edit popup open should not error");
    }

    #[test]
    fn d_on_the_accounts_view_opens_the_delete_popup() {
        let mut shell = opened();
        shell.update(Action::OpenAccounts);
        assert!(shell.account_popup.is_none());

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('d'),
                KeyModifiers::NONE,
            )))
            .expect("d on the accounts view always maps to an action");
        shell.update(action);

        assert!(matches!(shell.account_popup, Some(AccountPopup::Delete(_))));
    }

    #[test]
    fn ctrl_d_from_the_edit_popup_swaps_to_the_delete_popup_for_the_same_account() {
        let mut shell = opened();
        shell.update(Action::OpenAccounts);
        let wallet = account_id_by_name(&shell, "Wallet");
        shell.update(Action::OpenAccountEditPopup(wallet));

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('d'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+d from the edit popup always maps to an action");
        shell.update(action);

        assert!(matches!(shell.account_popup, Some(AccountPopup::Delete(_))));
    }

    #[test]
    fn esc_closes_the_delete_popup_without_deleting_anything() {
        let mut shell = opened();
        shell.update(Action::OpenAccounts);
        let wallet = account_id_by_name(&shell, "Wallet");
        shell.update(Action::OpenAccountDeletePopup(wallet));
        for c in "Wallet".chars() {
            shell.update(Action::AccountDeletePopupInput(c));
        }

        let action = shell.map_event(Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)));
        shell.update(action.expect("esc always maps to an action while the popup is open"));

        assert!(shell.account_popup.is_none());
        assert!(account_exists(&shell, "Wallet"));
    }

    #[test]
    fn typing_the_exact_name_and_ctrl_s_deletes_an_empty_account() {
        let mut shell = opened();
        shell.update(Action::OpenAccounts);
        let wallet = account_id_by_name(&shell, "Wallet");
        let original_count = shell.view.account_store().unwrap().accounts().len();

        shell.update(Action::OpenAccountDeletePopup(wallet));
        for c in "Wallet".chars() {
            shell.update(Action::AccountDeletePopupInput(c));
        }
        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('s'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+s with a valid draft always maps to an action");
        shell.update(action);

        assert!(shell.account_popup.is_none());
        let store = shell.view.account_store().unwrap();
        assert_eq!(store.accounts().len(), original_count - 1);
        assert!(!account_exists(&shell, "Wallet"));
    }

    #[test]
    fn delete_ctrl_s_does_nothing_on_a_non_empty_account_without_a_transfer_target() {
        let mut shell = opened();
        shell.update(Action::OpenAccounts);
        let everyday = account_id_by_name(&shell, "Everyday Spending");
        shell.update(Action::OpenAccountDeletePopup(everyday));
        for c in "Everyday Spending".chars() {
            shell.update(Action::AccountDeletePopupInput(c));
        }

        let action = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('s'),
            KeyModifiers::CONTROL,
        )));
        assert_eq!(action, None, "no transfer target resolved yet");
        assert!(account_exists(&shell, "Everyday Spending"));
    }

    #[test]
    fn typing_a_target_and_the_exact_name_transfers_then_deletes_a_non_empty_account() {
        let mut shell = opened();
        shell.update(Action::OpenAccounts);
        let everyday = account_id_by_name(&shell, "Everyday Spending");
        let mortgage_offset = account_id_by_name(&shell, "Mortgage Offset");

        shell.update(Action::OpenAccountDeletePopup(everyday));
        for c in "Mortgage Offset".chars() {
            shell.update(Action::AccountDeletePopupInput(c));
        }
        shell.update(Action::AccountDeletePopupTab); // move to -> confirm
        for c in "Everyday Spending".chars() {
            shell.update(Action::AccountDeletePopupInput(c));
        }

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('s'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+s with a valid draft and resolved target always maps to an action");
        shell.update(action);

        assert!(shell.account_popup.is_none());
        let store = shell.view.account_store().unwrap();
        assert!(store.find(everyday).is_none());
        let target = store.find(mortgage_offset).expect("target survives");
        assert_eq!(target.transaction_count, 60 + 1_284);
    }

    #[test]
    fn ctrl_a_from_the_delete_popup_deactivates_instead_of_deleting() {
        let mut shell = opened();
        shell.update(Action::OpenAccounts);
        let wallet = account_id_by_name(&shell, "Wallet");
        shell.update(Action::OpenAccountDeletePopup(wallet));

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('a'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+a always maps to an action while the delete popup is open");
        shell.update(action);

        assert!(shell.account_popup.is_none());
        let store = shell.view.account_store().unwrap();
        assert!(account_exists(&shell, "Wallet"), "deactivated, not deleted");
        assert!(!store.find(wallet).unwrap().is_active);
    }

    #[test]
    fn renders_the_open_account_delete_popup_without_panicking() {
        let mut shell = opened();
        shell.update(Action::OpenAccounts);
        let everyday = account_id_by_name(&shell, "Everyday Spending");
        shell.update(Action::OpenAccountDeletePopup(everyday));

        let backend = TestBackend::new(96, 30);
        let mut terminal = Terminal::new(backend).expect("test backend should initialise");
        terminal
            .draw(|frame| shell.draw(frame))
            .expect("drawing the shell with the account delete popup open should not error");
    }

    #[test]
    fn renders_the_open_category_new_popup_without_panicking() {
        let mut shell = opened();
        shell.update(Action::OpenCategories);
        let food = category_id_by_name(&shell, "Food");
        shell.update(Action::OpenCategoryNewPopup(food));

        let backend = TestBackend::new(96, 30);
        let mut terminal = Terminal::new(backend).expect("test backend should initialise");

        terminal
            .draw(|frame| shell.draw(frame))
            .expect("drawing the shell with the new popup open should not error");
    }

    #[test]
    fn e_on_the_categories_view_opens_the_edit_popup() {
        let mut shell = opened();
        shell.update(Action::OpenCategories);
        assert!(shell.category_popup.is_none());

        // The default selection is the Income root, which `e` refuses (no editable name/
        // note/active) — move onto one of its children first.
        let move_down = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('j'),
                KeyModifiers::NONE,
            )))
            .expect("j always maps to an action");
        shell.update(move_down);

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('e'),
                KeyModifiers::NONE,
            )))
            .expect("e on a non-root category always maps to an action");
        shell.update(action);

        assert!(matches!(shell.category_popup, Some(CategoryPopup::Edit(_))));
    }

    #[test]
    fn typing_a_new_name_and_ctrl_s_renames_the_category_and_closes_the_popup() {
        let mut shell = opened();
        shell.update(Action::OpenCategories);
        let groceries = category_id_by_name(&shell, "Groceries");

        shell.update(Action::OpenCategoryEditPopup(groceries));
        for _ in 0.."Groceries".chars().count() {
            shell.update(Action::CategoryEditPopupBackspace);
        }
        for c in "Fresh Food".chars() {
            shell.update(Action::CategoryEditPopupInput(c));
        }

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('s'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+s with a valid draft always maps to an action");
        shell.update(action);

        assert!(
            shell.category_popup.is_none(),
            "popup should close after ctrl+s"
        );
        let store = shell.view.category_store().unwrap();
        assert_eq!(store.find(groceries).unwrap().name, "Fresh Food");
        assert_eq!(
            store.find(groceries).unwrap().note.as_deref(),
            Some("supermarket, greengrocer"),
            "note should be preserved, not cleared, by an unrelated rename"
        );
    }

    #[test]
    fn ctrl_s_does_nothing_while_the_edit_name_is_empty() {
        let mut shell = opened();
        shell.update(Action::OpenCategories);
        let groceries = category_id_by_name(&shell, "Groceries");
        shell.update(Action::OpenCategoryEditPopup(groceries));
        for _ in 0.."Groceries".chars().count() {
            shell.update(Action::CategoryEditPopupBackspace);
        }

        let action = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('s'),
            KeyModifiers::CONTROL,
        )));
        assert_eq!(action, None);
        assert!(shell.category_popup.is_some(), "popup should stay open");
    }

    #[test]
    fn ctrl_a_archives_the_category_keeping_the_typed_name_and_closes_the_popup() {
        let mut shell = opened();
        shell.update(Action::OpenCategories);
        let groceries = category_id_by_name(&shell, "Groceries");
        shell.update(Action::OpenCategoryEditPopup(groceries));
        assert!(
            shell
                .view
                .category_store()
                .unwrap()
                .find(groceries)
                .unwrap()
                .active
        );

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('a'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+a with a valid draft always maps to an action");
        shell.update(action);

        assert!(shell.category_popup.is_none());
        let store = shell.view.category_store().unwrap();
        assert_eq!(store.find(groceries).unwrap().name, "Groceries");
        assert!(!store.find(groceries).unwrap().active);
    }

    #[test]
    fn capital_x_on_the_edit_popup_shows_a_not_yet_built_hint_and_does_not_mutate() {
        let mut shell = opened();
        shell.update(Action::OpenCategories);
        let groceries = category_id_by_name(&shell, "Groceries");
        shell.update(Action::OpenCategoryEditPopup(groceries));

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('X'),
                KeyModifiers::NONE,
            )))
            .expect("X on the edit popup always maps to an action");
        shell.update(action);

        assert!(
            shell.category_popup.is_some(),
            "the not-yet-built fallback shouldn't close the popup"
        );
        let store = shell.view.category_store().unwrap();
        assert!(store.find(groceries).unwrap().active);
    }

    #[test]
    fn renders_the_open_category_edit_popup_without_panicking() {
        let mut shell = opened();
        shell.update(Action::OpenCategories);
        let groceries = category_id_by_name(&shell, "Groceries");
        shell.update(Action::OpenCategoryEditPopup(groceries));

        let backend = TestBackend::new(96, 30);
        let mut terminal = Terminal::new(backend).expect("test backend should initialise");

        terminal
            .draw(|frame| shell.draw(frame))
            .expect("drawing the shell with the edit popup open should not error");
    }

    /// Filters the open command popup down to `filter`, then presses `Enter` — the action
    /// dispatching whatever's now highlighted.
    fn select_and_enter(shell: &mut Shell, filter: &str) -> Action {
        for c in filter.chars() {
            let action = shell
                .map_event(Event::Key(KeyEvent::new(
                    KeyCode::Char(c),
                    KeyModifiers::NONE,
                )))
                .expect("typing a filter character always maps to an action");
            shell.update(action);
        }
        shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Enter,
                KeyModifiers::NONE,
            )))
            .expect("enter on a filtered-to-one command always maps to an action")
    }

    #[test]
    fn selecting_the_category_command_and_pressing_enter_opens_the_categories_view() {
        let mut shell = opened();
        shell.update(Action::OpenCommandPopup);
        // "category" alone is ambiguous (it also substring-matches e.g. `budget new
        // <category> <limit>`) — "categories" (the domain name) narrows to just this domain's
        // own eight commands, with the bare `category` first among them.
        let action = select_and_enter(&mut shell, "categories");
        assert_eq!(action, Action::OpenCategories);
    }

    #[test]
    fn selecting_the_account_command_and_pressing_enter_opens_the_accounts_view() {
        let mut shell = opened();
        shell.update(Action::OpenCommandPopup);
        // "account" alone is ambiguous too (e.g. it substring-matches "account new <name>
        // <type> <unit>" before the bare "account" entry) — "accounts" narrows to just this
        // domain's own seven commands, with the bare "account" entry first among them.
        let action = select_and_enter(&mut shell, "accounts");
        assert_eq!(action, Action::OpenAccounts);
    }

    #[test]
    fn n_on_the_tags_view_opens_the_new_popup() {
        let mut shell = opened();
        shell.update(Action::OpenTags);
        assert!(shell.tag_popup.is_none());

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('n'),
                KeyModifiers::NONE,
            )))
            .expect("n on the tags view always maps to an action");
        shell.update(action);

        assert!(matches!(shell.tag_popup, Some(TagPopup::New(_))));
    }

    #[test]
    fn esc_closes_the_tag_popup_without_creating_anything() {
        let mut shell = opened();
        shell.update(Action::OpenTags);
        let original_count = shell.view.tag_store().unwrap().tags().len();

        shell.update(Action::OpenTagNewPopup);
        for c in "Side Project".chars() {
            shell.update(Action::TagNewPopupInput(c));
        }
        let action = shell.map_event(Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)));
        shell.update(action.expect("esc always maps to an action while the popup is open"));

        assert!(shell.tag_popup.is_none());
        assert_eq!(shell.view.tag_store().unwrap().tags().len(), original_count);
        assert!(!tag_exists(&shell, "Side Project"));
    }

    #[test]
    fn typing_a_name_then_ctrl_s_creates_the_tag_and_closes_the_popup() {
        let mut shell = opened();
        shell.update(Action::OpenTags);
        let original_count = shell.view.tag_store().unwrap().tags().len();

        shell.update(Action::OpenTagNewPopup);
        for c in "Side Project".chars() {
            shell.update(Action::TagNewPopupInput(c));
        }

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('s'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+s with a valid draft always maps to an action");
        shell.update(action);

        assert!(shell.tag_popup.is_none(), "popup should close after ctrl+s");
        let store = shell.view.tag_store().unwrap();
        assert_eq!(store.tags().len(), original_count + 1);
        assert!(tag_exists(&shell, "Side Project"));
    }

    #[test]
    fn tag_ctrl_s_does_nothing_while_the_name_is_empty() {
        let mut shell = opened();
        shell.update(Action::OpenTags);
        shell.update(Action::OpenTagNewPopup);

        let action = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('s'),
            KeyModifiers::CONTROL,
        )));
        assert_eq!(action, None);
        assert!(shell.tag_popup.is_some(), "popup should stay open");
    }

    #[test]
    fn tag_ctrl_s_does_nothing_while_the_name_clashes_case_insensitively() {
        let mut shell = opened();
        shell.update(Action::OpenTags);
        shell.update(Action::OpenTagNewPopup);
        // The fixture seeds "Japan Trip 2026" — a clash regardless of case.
        for c in "japan trip 2026".chars() {
            shell.update(Action::TagNewPopupInput(c));
        }

        let action = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('s'),
            KeyModifiers::CONTROL,
        )));
        assert_eq!(
            action, None,
            "a case-insensitive clash should never validate"
        );
    }

    #[test]
    fn ctrl_a_creates_and_keeps_the_tag_popup_open_reset_for_another_tag() {
        let mut shell = opened();
        shell.update(Action::OpenTags);

        shell.update(Action::OpenTagNewPopup);
        for c in "First".chars() {
            shell.update(Action::TagNewPopupInput(c));
        }

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('a'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+a with a valid draft always maps to an action");
        shell.update(action);

        assert!(
            shell.tag_popup.is_some(),
            "popup should stay open after ctrl+a"
        );
        assert!(tag_exists(&shell, "First"));

        for c in "Second".chars() {
            shell.update(Action::TagNewPopupInput(c));
        }
        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('s'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+s with the second tag's valid draft always maps to an action");
        shell.update(action);

        assert!(tag_exists(&shell, "Second"));
        assert!(shell.tag_popup.is_none());
    }

    #[test]
    fn renders_the_open_tag_new_popup_without_panicking() {
        let mut shell = opened();
        shell.update(Action::OpenTags);
        shell.update(Action::OpenTagNewPopup);

        let backend = TestBackend::new(96, 30);
        let mut terminal = Terminal::new(backend).expect("test backend should initialise");
        terminal
            .draw(|frame| shell.draw(frame))
            .expect("drawing the shell with the tag popup open should not error");
    }

    #[test]
    fn e_on_the_tags_view_opens_the_edit_popup_for_the_selection() {
        let mut shell = opened();
        shell.update(Action::OpenTags);
        assert!(shell.tag_popup.is_none());

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('e'),
                KeyModifiers::NONE,
            )))
            .expect("e on the tags view always maps to an action");
        shell.update(action);

        assert!(matches!(shell.tag_popup, Some(TagPopup::Edit(_))));
    }

    #[test]
    fn esc_closes_the_tag_edit_popup_without_changing_anything() {
        let mut shell = opened();
        shell.update(Action::OpenTags);
        let home_renovation = tag_id_by_name(&shell, "Home Renovation");

        shell.update(Action::OpenTagEditPopup(home_renovation));
        for c in "!!!".chars() {
            shell.update(Action::TagEditPopupInput(c));
        }
        let action = shell.map_event(Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)));
        shell.update(action.expect("esc always maps to an action while the popup is open"));

        assert!(shell.tag_popup.is_none());
        let store = shell.view.tag_store().unwrap();
        assert_eq!(store.find(home_renovation).unwrap().name, "Home Renovation");
    }

    #[test]
    fn typing_a_new_name_and_ctrl_s_renames_the_tag_and_closes_the_popup() {
        let mut shell = opened();
        shell.update(Action::OpenTags);
        let home_renovation = tag_id_by_name(&shell, "Home Renovation");

        shell.update(Action::OpenTagEditPopup(home_renovation));
        for c in " Reno".chars() {
            shell.update(Action::TagEditPopupInput(c));
        }

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('s'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+s with a valid draft always maps to an action");
        shell.update(action);

        assert!(shell.tag_popup.is_none(), "popup should close after ctrl+s");
        let store = shell.view.tag_store().unwrap();
        assert_eq!(
            store.find(home_renovation).unwrap().name,
            "Home Renovation Reno"
        );
    }

    #[test]
    fn tag_edit_ctrl_s_does_nothing_while_the_name_is_empty() {
        let mut shell = opened();
        shell.update(Action::OpenTags);
        let home_renovation = tag_id_by_name(&shell, "Home Renovation");
        shell.update(Action::OpenTagEditPopup(home_renovation));
        for _ in 0.."Home Renovation".chars().count() {
            shell.update(Action::TagEditPopupBackspace);
        }

        let action = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('s'),
            KeyModifiers::CONTROL,
        )));
        assert_eq!(action, None);
        assert!(shell.tag_popup.is_some(), "popup should stay open");
    }

    #[test]
    fn tag_edit_ctrl_s_does_nothing_while_the_rename_clashes_case_insensitively() {
        let mut shell = opened();
        shell.update(Action::OpenTags);
        let home_renovation = tag_id_by_name(&shell, "Home Renovation");
        shell.update(Action::OpenTagEditPopup(home_renovation));
        for _ in 0.."Home Renovation".chars().count() {
            shell.update(Action::TagEditPopupBackspace);
        }
        // The fixture seeds "Tax Deductible" — a clash regardless of case.
        for c in "tax deductible".chars() {
            shell.update(Action::TagEditPopupInput(c));
        }

        let action = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('s'),
            KeyModifiers::CONTROL,
        )));
        assert_eq!(
            action, None,
            "a case-insensitive clash should never validate"
        );
    }

    #[test]
    fn ctrl_a_deactivates_the_tag_without_toggling_the_checkbox_first_and_closes_the_popup() {
        let mut shell = opened();
        shell.update(Action::OpenTags);
        let home_renovation = tag_id_by_name(&shell, "Home Renovation");
        assert!(
            shell
                .view
                .tag_store()
                .unwrap()
                .find(home_renovation)
                .unwrap()
                .is_active
        );

        shell.update(Action::OpenTagEditPopup(home_renovation));
        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('a'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+a with a valid draft always maps to an action");
        shell.update(action);

        assert!(shell.tag_popup.is_none());
        let store = shell.view.tag_store().unwrap();
        assert!(!store.find(home_renovation).unwrap().is_active);
    }

    #[test]
    fn renders_the_open_tag_edit_popup_without_panicking() {
        let mut shell = opened();
        shell.update(Action::OpenTags);
        let home_renovation = tag_id_by_name(&shell, "Home Renovation");
        shell.update(Action::OpenTagEditPopup(home_renovation));

        let backend = TestBackend::new(96, 30);
        let mut terminal = Terminal::new(backend).expect("test backend should initialise");
        terminal
            .draw(|frame| shell.draw(frame))
            .expect("drawing the shell with the tag edit popup open should not error");
    }

    #[test]
    fn selecting_tag_opens_the_tags_view() {
        let mut shell = opened();
        shell.update(Action::OpenCommandPopup);
        let action = select_and_enter(&mut shell, "tags");
        assert_eq!(action, Action::OpenTags);
    }

    #[test]
    fn n_on_the_payees_view_opens_the_new_popup() {
        let mut shell = opened();
        shell.update(Action::OpenPayees);
        assert!(shell.payee_popup.is_none());

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('n'),
                KeyModifiers::NONE,
            )))
            .expect("n on the payees view always maps to an action");
        shell.update(action);

        assert!(matches!(shell.payee_popup, Some(PayeePopup::New(_))));
    }

    #[test]
    fn esc_closes_the_payee_popup_without_creating_anything() {
        let mut shell = opened();
        shell.update(Action::OpenPayees);
        let original_count = shell.view.payee_store().unwrap().payees().len();

        shell.update(Action::OpenPayeeNewPopup);
        for c in "New Vendor".chars() {
            shell.update(Action::PayeeNewPopupInput(c));
        }
        let action = shell.map_event(Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)));
        shell.update(action.expect("esc always maps to an action while the popup is open"));

        assert!(shell.payee_popup.is_none());
        assert_eq!(
            shell.view.payee_store().unwrap().payees().len(),
            original_count
        );
        assert!(!payee_exists(&shell, "New Vendor"));
    }

    #[test]
    fn typing_a_name_then_ctrl_s_creates_the_payee_and_closes_the_popup() {
        let mut shell = opened();
        shell.update(Action::OpenPayees);
        let original_count = shell.view.payee_store().unwrap().payees().len();

        shell.update(Action::OpenPayeeNewPopup);
        for c in "New Vendor".chars() {
            shell.update(Action::PayeeNewPopupInput(c));
        }

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('s'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+s with a valid draft always maps to an action");
        shell.update(action);

        assert!(
            shell.payee_popup.is_none(),
            "popup should close after ctrl+s"
        );
        let store = shell.view.payee_store().unwrap();
        assert_eq!(store.payees().len(), original_count + 1);
        assert!(payee_exists(&shell, "New Vendor"));
    }

    #[test]
    fn payee_ctrl_s_does_nothing_while_the_name_is_empty() {
        let mut shell = opened();
        shell.update(Action::OpenPayees);
        shell.update(Action::OpenPayeeNewPopup);

        let action = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('s'),
            KeyModifiers::CONTROL,
        )));
        assert_eq!(action, None);
        assert!(shell.payee_popup.is_some(), "popup should stay open");
    }

    #[test]
    fn payee_ctrl_s_does_nothing_while_the_name_collides() {
        let mut shell = opened();
        shell.update(Action::OpenPayees);
        shell.update(Action::OpenPayeeNewPopup);
        // "Woolworths" is one of `PayeeFixture`'s own seeded payees.
        for c in "Woolworths".chars() {
            shell.update(Action::PayeeNewPopupInput(c));
        }

        let action = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('s'),
            KeyModifiers::CONTROL,
        )));
        assert_eq!(action, None, "a colliding name should never validate");
        assert!(shell.payee_popup.is_some(), "popup should stay open");
    }

    #[test]
    fn ctrl_a_creates_and_keeps_the_payee_popup_open_reset_for_another_payee() {
        let mut shell = opened();
        shell.update(Action::OpenPayees);

        shell.update(Action::OpenPayeeNewPopup);
        for c in "First Vendor".chars() {
            shell.update(Action::PayeeNewPopupInput(c));
        }

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('a'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+a with a valid draft always maps to an action");
        shell.update(action);

        assert!(
            shell.payee_popup.is_some(),
            "popup should stay open after ctrl+a"
        );
        assert!(payee_exists(&shell, "First Vendor"));

        for c in "Second Vendor".chars() {
            shell.update(Action::PayeeNewPopupInput(c));
        }
        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('s'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+s with a valid draft always maps to an action");
        shell.update(action);

        assert!(shell.payee_popup.is_none());
        assert!(payee_exists(&shell, "Second Vendor"));
    }

    #[test]
    fn e_on_the_payees_view_opens_the_edit_popup() {
        let mut shell = opened();
        shell.update(Action::OpenPayees);
        assert!(shell.payee_popup.is_none());

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('e'),
                KeyModifiers::NONE,
            )))
            .expect("e on the payees view always maps to an action");
        shell.update(action);

        assert!(matches!(shell.payee_popup, Some(PayeePopup::Edit(_))));
    }

    #[test]
    fn esc_closes_the_payee_edit_popup_without_saving_anything() {
        let mut shell = opened();
        shell.update(Action::OpenPayees);
        let woolworths = payee_id_by_name(&shell, "Woolworths");

        shell.update(Action::OpenPayeeEditPopup(woolworths));
        for c in " Renamed".chars() {
            shell.update(Action::PayeeEditPopupInput(c));
        }
        let action = shell.map_event(Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)));
        shell.update(action.expect("esc always maps to an action while the popup is open"));

        assert!(shell.payee_popup.is_none());
        let store = shell.view.payee_store().unwrap();
        assert_eq!(store.find(woolworths).unwrap().name, "Woolworths");
    }

    #[test]
    fn typing_a_new_name_and_ctrl_s_renames_the_payee_and_closes_the_popup() {
        let mut shell = opened();
        shell.update(Action::OpenPayees);
        let woolworths = payee_id_by_name(&shell, "Woolworths");
        let aliases_before = shell.view.payee_store().unwrap().aliases(woolworths).len();

        shell.update(Action::OpenPayeeEditPopup(woolworths));
        for c in " Group".chars() {
            shell.update(Action::PayeeEditPopupInput(c));
        }

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('s'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+s with a valid draft always maps to an action");
        shell.update(action);

        assert!(
            shell.payee_popup.is_none(),
            "popup should close after ctrl+s"
        );
        let store = shell.view.payee_store().unwrap();
        assert_eq!(store.find(woolworths).unwrap().name, "Woolworths Group");
        // The rename should have left a fresh alias behind for the prior name.
        assert_eq!(store.aliases(woolworths).len(), aliases_before + 1);
    }

    #[test]
    fn payee_edit_ctrl_s_does_nothing_while_the_name_is_empty() {
        let mut shell = opened();
        shell.update(Action::OpenPayees);
        let woolworths = payee_id_by_name(&shell, "Woolworths");
        shell.update(Action::OpenPayeeEditPopup(woolworths));
        for _ in 0.."Woolworths".chars().count() {
            shell.update(Action::PayeeEditPopupBackspace);
        }

        let action = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('s'),
            KeyModifiers::CONTROL,
        )));
        assert_eq!(action, None);
        assert!(shell.payee_popup.is_some(), "popup should stay open");
    }

    #[test]
    fn payee_edit_ctrl_s_does_nothing_while_the_new_name_collides() {
        let mut shell = opened();
        shell.update(Action::OpenPayees);
        let coles_central = payee_id_by_name(&shell, "Coles Central");
        shell.update(Action::OpenPayeeEditPopup(coles_central));
        for _ in 0.."Coles Central".chars().count() {
            shell.update(Action::PayeeEditPopupBackspace);
        }
        for c in "Woolworths".chars() {
            shell.update(Action::PayeeEditPopupInput(c));
        }

        let action = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('s'),
            KeyModifiers::CONTROL,
        )));
        assert_eq!(action, None, "a colliding name should never validate");
        assert!(shell.payee_popup.is_some(), "popup should stay open");
    }

    #[test]
    fn payee_edit_ctrl_a_deactivates_the_payee_and_closes_the_popup() {
        let mut shell = opened();
        shell.update(Action::OpenPayees);
        let woolworths = payee_id_by_name(&shell, "Woolworths");
        shell.update(Action::OpenPayeeEditPopup(woolworths));

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('a'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+a with a valid draft always maps to an action");
        shell.update(action);

        assert!(shell.payee_popup.is_none());
        let store = shell.view.payee_store().unwrap();
        assert!(!store.find(woolworths).unwrap().is_active);
    }

    #[test]
    fn m_on_the_payees_view_opens_the_matches_popup() {
        let mut shell = opened();
        shell.update(Action::OpenPayees);
        assert!(shell.payee_popup.is_none());

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('m'),
                KeyModifiers::NONE,
            )))
            .expect("m on the payees view always maps to an action");
        shell.update(action);

        assert!(matches!(shell.payee_popup, Some(PayeePopup::Matches(_))));
    }

    #[test]
    fn m_on_the_payee_edit_popup_jumps_to_the_matches_popup() {
        let mut shell = opened();
        shell.update(Action::OpenPayees);
        let woolworths = payee_id_by_name(&shell, "Woolworths");
        shell.update(Action::OpenPayeeEditPopup(woolworths));

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('m'),
                KeyModifiers::NONE,
            )))
            .expect("m always maps to an action while the edit popup is open");
        shell.update(action);

        assert!(matches!(shell.payee_popup, Some(PayeePopup::Matches(_))));
    }

    #[test]
    fn adding_a_fresh_pattern_saves_it_as_a_manual_alias_and_returns_to_the_list() {
        let mut shell = opened();
        shell.update(Action::OpenPayees);
        let coles_central = payee_id_by_name(&shell, "Coles Central");
        let aliases_before = shell
            .view
            .payee_store()
            .unwrap()
            .aliases(coles_central)
            .len();

        shell.update(Action::OpenPayeeMatchesPopup(coles_central));
        shell.update(Action::PayeeMatchesPopupBeginAdd);
        for c in "Coles Supermarket".chars() {
            shell.update(Action::PayeeMatchesPopupInput(c));
        }

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('s'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+s with a valid draft always maps to an action");
        shell.update(action);

        let store = shell.view.payee_store().unwrap();
        let aliases = store.aliases(coles_central);
        assert_eq!(aliases.len(), aliases_before + 1);
        assert!(
            aliases
                .iter()
                .any(|alias| alias.pattern == "(?i)^Coles Supermarket$")
        );
        // The popup stays open (list mode), just with its compose slot cleared.
        assert!(matches!(shell.payee_popup, Some(PayeePopup::Matches(_))));
    }

    #[test]
    fn adding_a_colliding_pattern_does_nothing() {
        let mut shell = opened();
        shell.update(Action::OpenPayees);
        let coles_central = payee_id_by_name(&shell, "Coles Central");

        shell.update(Action::OpenPayeeMatchesPopup(coles_central));
        shell.update(Action::PayeeMatchesPopupBeginAdd);
        for c in "Woolworths".chars() {
            shell.update(Action::PayeeMatchesPopupInput(c));
        }

        let action = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('s'),
            KeyModifiers::CONTROL,
        )));
        assert_eq!(action, None, "a colliding pattern should never validate");
    }

    #[test]
    fn d_removes_a_manual_alias_but_refuses_on_a_rename_sourced_one() {
        let mut shell = opened();
        shell.update(Action::OpenPayees);
        let woolworths = payee_id_by_name(&shell, "Woolworths");
        let aliases_before = shell.view.payee_store().unwrap().aliases(woolworths).len();

        shell.update(Action::OpenPayeeMatchesPopup(woolworths));
        // Selection starts on index 0 — the seeded rename alias.
        let action = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('d'),
            KeyModifiers::NONE,
        )));
        assert_eq!(
            action, None,
            "removing a rename-sourced alias should refuse"
        );
        assert_eq!(
            shell.view.payee_store().unwrap().aliases(woolworths).len(),
            aliases_before
        );

        // Move to index 1 — the seeded manual alias — and remove it for real.
        shell.update(Action::PayeeMatchesPopupMoveDown);
        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('d'),
                KeyModifiers::NONE,
            )))
            .expect("removing a manual alias always maps to an action");
        shell.update(action);

        assert_eq!(
            shell.view.payee_store().unwrap().aliases(woolworths).len(),
            aliases_before - 1
        );
    }

    #[test]
    fn e_refuses_on_a_rename_sourced_alias_and_edits_a_manual_one() {
        let mut shell = opened();
        shell.update(Action::OpenPayees);
        let woolworths = payee_id_by_name(&shell, "Woolworths");

        shell.update(Action::OpenPayeeMatchesPopup(woolworths));
        let action = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('e'),
            KeyModifiers::NONE,
        )));
        assert_eq!(action, None, "editing a rename-sourced alias should refuse");

        shell.update(Action::PayeeMatchesPopupMoveDown); // onto the manual alias
        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('e'),
                KeyModifiers::NONE,
            )))
            .expect("editing a manual alias always maps to an action");
        shell.update(action);

        let Some(PayeePopup::Matches(popup)) = &shell.payee_popup else {
            panic!("expected the matches popup to still be open, composing");
        };
        assert!(popup.is_composing());
    }

    #[test]
    fn esc_cancels_the_compose_draft_without_closing_the_popup() {
        let mut shell = opened();
        shell.update(Action::OpenPayees);
        let woolworths = payee_id_by_name(&shell, "Woolworths");
        shell.update(Action::OpenPayeeMatchesPopup(woolworths));
        shell.update(Action::PayeeMatchesPopupBeginAdd);
        shell.update(Action::PayeeMatchesPopupInput('x'));

        let action = shell.map_event(Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)));
        shell.update(action.expect("esc always maps to an action while composing"));

        let Some(PayeePopup::Matches(popup)) = &shell.payee_popup else {
            panic!("expected the matches popup to still be open");
        };
        assert!(!popup.is_composing());

        // A second `Esc`, with nothing composing, closes the popup itself.
        let action = shell.map_event(Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)));
        shell.update(action.expect("esc always maps to an action"));
        assert!(shell.payee_popup.is_none());
    }

    #[test]
    fn bare_a_on_the_payees_view_deactivates_the_selection_directly() {
        let mut shell = opened();
        shell.update(Action::OpenPayees);
        let selected = shell
            .view
            .payee_selection()
            .expect("the payees view always starts with a selection");
        assert!(
            shell
                .view
                .payee_store()
                .unwrap()
                .find(selected)
                .unwrap()
                .is_active
        );

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('a'),
                KeyModifiers::NONE,
            )))
            .expect("a on the payees view always maps to an action");
        shell.update(action);

        assert!(shell.payee_popup.is_none(), "no popup involved");
        assert!(
            !shell
                .view
                .payee_store()
                .unwrap()
                .find(selected)
                .unwrap()
                .is_active
        );
    }

    #[test]
    fn d_on_the_payees_view_opens_the_delete_popup() {
        let mut shell = opened();
        shell.update(Action::OpenPayees);
        assert!(shell.payee_popup.is_none());

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('d'),
                KeyModifiers::NONE,
            )))
            .expect("d on the payees view always maps to an action");
        shell.update(action);

        assert!(matches!(shell.payee_popup, Some(PayeePopup::Delete(_))));
    }

    #[test]
    fn ctrl_d_on_the_payee_edit_popup_jumps_to_the_delete_popup() {
        let mut shell = opened();
        shell.update(Action::OpenPayees);
        let woolworths = payee_id_by_name(&shell, "Woolworths");
        shell.update(Action::OpenPayeeEditPopup(woolworths));

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('d'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+d always maps to an action while the edit popup is open");
        shell.update(action);

        assert!(matches!(shell.payee_popup, Some(PayeePopup::Delete(_))));
    }

    #[test]
    fn ctrl_s_on_the_delete_popup_deactivates_by_default() {
        let mut shell = opened();
        shell.update(Action::OpenPayees);
        let woolworths = payee_id_by_name(&shell, "Woolworths");
        shell.update(Action::OpenPayeeDeletePopup(woolworths));

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('s'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+s with deactivate preselected always maps to an action");
        shell.update(action);

        assert!(shell.payee_popup.is_none());
        assert!(
            !shell
                .view
                .payee_store()
                .unwrap()
                .find(woolworths)
                .unwrap()
                .is_active
        );
    }

    #[test]
    fn a_referenced_payee_can_never_be_switched_to_delete_via_the_popup() {
        let mut shell = opened();
        shell.update(Action::OpenPayees);
        let woolworths = payee_id_by_name(&shell, "Woolworths");
        shell.update(Action::OpenPayeeDeletePopup(woolworths));

        // Space on the `action` field would normally toggle the radio, but a referenced
        // payee can never select `delete` — the popup itself refuses the switch.
        shell.update(Action::PayeeDeletePopupInput(' '));
        shell.update(Action::PayeeDeletePopupTab); // action -> confirm
        for c in "Woolworths".chars() {
            shell.update(Action::PayeeDeletePopupInput(c));
        }

        // Even with the exact name typed, ctrl+s never deletes it — deactivate is still the
        // only thing selected.
        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('s'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+s with deactivate selected always maps to an action");
        shell.update(action);

        let store = shell.view.payee_store().unwrap();
        assert!(store.find(woolworths).is_some(), "still there, not deleted");
        assert!(
            !store.find(woolworths).unwrap().is_active,
            "deactivated instead"
        );
    }

    #[test]
    fn deleting_an_unreferenced_payee_requires_the_exact_name_and_removes_it() {
        let mut shell = opened();
        shell.update(Action::OpenPayees);

        // "Old Vendor" is inactive and hidden by default — reveal it with `za` before it can
        // be found by name.
        // The lone `z` only arms the chord (`PayeesView::handle_key` mutates its own
        // `pending_z` in place and returns `None` — there's nothing for `Shell` to dispatch
        // yet); the following `a` completes it and does map to an action.
        shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('z'),
            KeyModifiers::NONE,
        )));
        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('a'),
                KeyModifiers::NONE,
            )))
            .expect("completing the za chord always maps to an action");
        shell.update(action);

        let old_vendor = payee_id_by_name(&shell, "Old Vendor");
        shell.update(Action::OpenPayeeDeletePopup(old_vendor));
        shell.update(Action::PayeeDeletePopupInput(' ')); // select delete — now allowed
        shell.update(Action::PayeeDeletePopupTab); // action -> confirm
        for c in "Old Vendor".chars() {
            shell.update(Action::PayeeDeletePopupInput(c));
        }

        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('s'),
                KeyModifiers::CONTROL,
            )))
            .expect("ctrl+s with a valid delete draft always maps to an action");
        shell.update(action);

        assert!(shell.payee_popup.is_none());
        assert!(shell.view.payee_store().unwrap().find(old_vendor).is_none());
    }

    #[test]
    fn m_on_the_delete_popup_jumps_to_the_matches_popup_but_not_while_typing_confirm() {
        let mut shell = opened();
        shell.update(Action::OpenPayees);
        let woolworths = payee_id_by_name(&shell, "Woolworths");
        shell.update(Action::OpenPayeeDeletePopup(woolworths));
        shell.update(Action::PayeeDeletePopupTab); // action -> confirm

        // `m` while `confirm` has focus must be typed, not hijacked — "Woolworths" itself
        // has no `m`, but a future Payee name could, so this proves the guard rather than
        // relying on the fixture's own names never containing one.
        let action = shell.map_event(Event::Key(KeyEvent::new(
            KeyCode::Char('m'),
            KeyModifiers::NONE,
        )));
        assert_eq!(action, Some(Action::PayeeDeletePopupInput('m')));

        shell.update(Action::PayeeDeletePopupTab); // confirm -> action
        let action = shell
            .map_event(Event::Key(KeyEvent::new(
                KeyCode::Char('m'),
                KeyModifiers::NONE,
            )))
            .expect("m on the action field always maps to an action");
        shell.update(action);
        assert!(matches!(shell.payee_popup, Some(PayeePopup::Matches(_))));
    }

    #[test]
    fn esc_closes_the_delete_popup_without_mutating_anything() {
        let mut shell = opened();
        shell.update(Action::OpenPayees);
        let woolworths = payee_id_by_name(&shell, "Woolworths");
        shell.update(Action::OpenPayeeDeletePopup(woolworths));

        let action = shell.map_event(Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)));
        shell.update(action.expect("esc always maps to an action while the popup is open"));

        assert!(shell.payee_popup.is_none());
        assert!(
            shell
                .view
                .payee_store()
                .unwrap()
                .find(woolworths)
                .unwrap()
                .is_active
        );
    }

    #[test]
    fn selecting_the_payee_command_and_pressing_enter_opens_the_payees_view() {
        let mut shell = opened();
        shell.update(Action::OpenCommandPopup);
        // "payee" alone is ambiguous (it substring-matches "payee new <name>" etc. before the
        // bare "payee" entry) — "payees" narrows to just this domain's own commands, with the
        // bare "payee" entry first among them.
        let action = select_and_enter(&mut shell, "payees");
        assert_eq!(action, Action::OpenPayees);
    }

    mod scheduled_prices {
        use super::*;

        fn on_frankfurter(code: &str) -> lib_units::UnitRow {
            lib_units::UnitRow::new(
                code.into(),
                code.into(),
                lib_core::UnitKind::Currency,
                lib_units::Precision::of_kind(lib_core::UnitKind::Currency),
                lib_core::UnitId::SEED_AUD,
                Some(lib_units::PriceLink {
                    source: "frankfurter".into(),
                    symbol: code.into(),
                }),
            )
        }

        /// The sample with btc priced just now, so only what a test adds is due, and EUR with no
        /// price, open on a fake feed.
        fn fetching() -> (Shell, lib_prices::fake::FakeTransport) {
            let (transport, responses) = lib_prices::fake::FakeTransport::channel();
            // The Shell's Ledger reads the Shell's Clock, so btc is priced by it too.
            let clock = test_clock();
            let mut fakes = lib_database::FakeStores::sample(clock.today());
            for unit in &mut fakes.units.units.units {
                if let Some(newest) = unit.prices.last_mut() {
                    newest.written_at = clock.now();
                }
            }
            fakes.units.units.units.push(on_frankfurter("EUR"));
            let (stores, _) = Stores::fake(fakes);
            let responses = RefCell::new(Some(responses));
            let feed = transport.clone();
            let shell = Shell::new(test_clock())
                .with_price_feeds(Rc::new(move || {
                    Some(crate::price_feed::Feed {
                        transport: Rc::new(feed.clone()),
                        responses: responses.borrow_mut().take()?,
                    })
                }))
                .with_open_ledger("test.pldb", stores);
            (shell, transport)
        }

        fn tick(shell: &mut Shell, times: u32) {
            for _ in 0..times {
                shell.update(Action::Tick);
            }
        }

        #[test]
        fn opening_fetches_a_due_unit_silently_and_each_minute_the_check_reaches_the_presenter() {
            let (mut shell, transport) = fetching();
            assert_eq!(
                transport.urls(),
                ["https://api.frankfurter.dev/v2/rate/EUR/AUD"],
                "the check on open asked for eur, with no price this week"
            );

            transport.answer_last(200, r#"{"base":"EUR","quote":"AUD","rate":1.6512}"#);
            tick(&mut shell, 1);
            let ledger = shell.ledger.as_ref().expect("a Ledger is open");
            let eur = ledger
                .units
                .ports
                .borrow()
                .units()
                .units()
                .into_iter()
                .find(|unit| unit.code == "EUR")
                .expect("eur");
            assert_eq!(eur.prices.len(), 1, "the round wrote eur's price");
            assert!(
                shell.toasts.history().is_empty(),
                "a scheduled round raises no Toast"
            );
            assert_eq!(shell.status_message, None, "nor a status-line message");

            // A Unit that falls due between checks, as one added on another device would.
            ledger
                .units
                .ports
                .borrow_mut()
                .split_mut()
                .units
                .upsert_unit(on_frankfurter("USD"));
            let minute = u32::try_from(PRICE_CHECK.as_millis() / TICK_RATE.as_millis())
                .expect("a minute is a few hundred ticks");
            tick(&mut shell, minute - 2);
            assert_eq!(transport.requests().len(), 1, "not until the minute is up");

            tick(&mut shell, 1);
            assert_eq!(
                transport.urls()[1..],
                ["https://api.frankfurter.dev/v2/rate/USD/AUD"],
                "eur is fresh; usd is due"
            );
        }
    }
}
