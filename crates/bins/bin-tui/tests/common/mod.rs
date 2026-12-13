//! Shared harness for the TUI's in-process keyboard tests (ADR-0035). Each test builds a
//! hermetic `Shell`, feeds it key sequences the way the terminal would, and reads the drawn
//! screen back from ratatui's `TestBackend`. Nothing here touches the terminal or the user's
//! config, and only a test that runs `:open` or `:new` touches a Ledger file: [`shell`]'s Units sit
//! on `lib-units`' in-memory ports, beside the other domains' in-memory sample stores. What a test may assert on (screen text, Colour Roles, and when a
//! `#[doc(hidden)]` accessor is allowed) is set out in ADR-0035.

#![expect(
    clippy::panic,
    reason = "test support: an unknown key token is a typo in the test and should fail it loudly"
)]

use std::path::Path;
use std::rc::Rc;
use std::sync::mpsc;

use bin_tui::{Shell, build_shell, colours::Colours, event::Event, locale};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use lib_core::configuration::KeyBindingConfig;
use lib_database::{
    Commit, Domain, FakeStores, InMemoryCommit, Recorded, Stores, UnitsStore, WriteFailure, Written,
};
use lib_units::fake::InMemoryPorts;
use ratatui::{Terminal, backend::TestBackend};

/// The fixed terminal size every test draws at, so layouts never depend on the host.
pub const WIDTH: u16 = 96;
pub const HEIGHT: u16 = 30;

/// The day every test's Shell reads as today, so no test reads the real time.
pub const TODAY: lib_core::Date = lib_core::Date::ymd(2026, 10, 21);

/// The Clock every test's Shell reads: midday UTC on [`TODAY`].
pub fn clock() -> lib_core::Clock {
    lib_core::Clock::fixed(TODAY)
}

/// A `Shell` on the default key bindings and Colours, with the Locale pinned to `en-US` and a
/// Ledger open on the sample seed's Units in memory.
pub fn shell() -> Shell {
    shell_with_failures().0
}

/// [`shell`], with the sender of its writer failure channel, so a test can report a failed write.
pub fn shell_with_failures() -> (Shell, mpsc::Sender<WriteFailure>) {
    shell_on(
        Box::new(InMemoryPorts::sample(clock().now())),
        Rc::new(InMemoryCommit::default()),
    )
}

/// A `Shell` with a Ledger open whose Units are kept in `units`, committed through `commit`, and
/// every other domain's sample seed beside them, so the sample's Accounts and Locations use its Units.
pub fn shell_on(
    units: Box<dyn UnitsStore>,
    commit: Rc<dyn Commit>,
) -> (Shell, mpsc::Sender<WriteFailure>) {
    let (report, failures) = mpsc::channel();
    let (sample, _) = Stores::fake(FakeStores::sample(TODAY));
    let stores = Stores {
        // The test's own commit drains nothing these note, so a fresh set will do.
        units: Recorded::new(Domain::Units, Written::default(), units),
        commit,
        failures,
        ..sample
    };
    let shell = cold_shell(None).with_open_ledger("test.pldb", stores);
    (shell, report)
}

/// The Sample Ledger in a file at `path` (`seed::sample_ledger`), then changed by `edit` and saved.
pub fn ledger_file_with(path: &Path, edit: impl FnOnce(&mut lib_database::Storage)) {
    let created = lib_database::seed::sample_ledger(path, TODAY);
    assert!(created.is_ok(), "the Sample Ledger is created: {created:?}");
    let storage = lib_database::open_storage(path);
    assert!(storage.is_ok(), "a new Ledger opens");
    let Ok(mut storage) = storage else { return };
    edit(&mut storage);
    Commit::commit(&storage.pending);
    assert!(storage.writer.flush().is_ok(), "the writer is running");
    let failed = storage.failures.try_recv();
    assert!(failed.is_err(), "the edit was written: {failed:?}");
}

/// A `Shell` as `main` starts it: no Ledger open, and `file` the configured Ledger file a bare
/// `:open` opens, if any.
pub fn cold_shell(file: Option<&Path>) -> Shell {
    locale::init_for_tests();
    build_shell(
        KeyBindingConfig::default(),
        Colours::default(),
        file,
        clock(),
    )
}

/// A `Shell` as `main` starts it, keeping its state in the file at `state` (never the real
/// `tui-state.json`), then opening the Ledger On start names from what that file remembers: a
/// restart, as [`cold_shell`] is a first start.
pub fn restarted(state: &Path) -> Shell {
    let mut shell = cold_shell(None).with_state_file(Some(state.to_path_buf()));
    shell.open_on_start();
    shell
}

/// The TUI's state file in `dir`.
pub fn state_file(dir: &Path) -> std::path::PathBuf {
    dir.join(bin_tui::state::STATE_FILE_NAME)
}

/// A state file in `dir` holding `last_ledger` and `last_view`, as a last run left it.
pub fn remembering(
    dir: &Path,
    last_ledger: Option<&Path>,
    last_view: Option<&str>,
) -> std::path::PathBuf {
    let path = state_file(dir);
    let saved = bin_tui::state::save_to(
        &path,
        &bin_tui::state::TuiState {
            last_ledger: lib_core::LastLedger::at_start(last_ledger.map(Path::to_path_buf)),
            last_view: last_view.map(str::to_string),
        },
    );
    assert!(saved.is_ok(), "the state file is written: {saved:?}");
    path
}

/// The Ledger file the state file at `state` remembers, as the next start reads it.
pub fn remembered(state: &Path) -> Option<std::path::PathBuf> {
    bin_tui::state::load_from(state)
        .last_ledger
        .path()
        .map(Path::to_path_buf)
}

/// `shell`, its Settings writing Configuration to `personal-ledger.conf` in `dir` under the
/// `env` given, as the user's own file and environment, so a test reads back what was saved.
pub fn writing_config(
    shell: Shell,
    dir: &tempfile::TempDir,
    env: &[(&str, &str)],
) -> (Shell, std::path::PathBuf) {
    let path = dir.path().join("personal-ledger.conf");
    let writer = lib_config::ConfigWriter::new(
        Some(path.clone()),
        lib_config::Overrides::environment(
            env.iter()
                .map(|(name, value)| ((*name).to_string(), (*value).to_string())),
        ),
    );
    let shell = shell.with_configuration(&lib_config::Config::default(), writer);
    (shell, path)
}

/// What `path` holds, or nothing when it was never written.
pub fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

/// Sends a whitespace-separated key sequence, one key per token: a single character is that
/// character, and `Esc`, `Enter`, `Tab`, `Backspace`, `Left`, `Right`, `Up` or `Down` name the
/// special keys (e.g. `"g a"`, `": Esc"`).
pub fn press(shell: &mut Shell, keys: &str) {
    for token in keys.split_whitespace() {
        let code = match token {
            "Esc" => KeyCode::Esc,
            "Enter" => KeyCode::Enter,
            "Tab" => KeyCode::Tab,
            "Backspace" => KeyCode::Backspace,
            "Left" => KeyCode::Left,
            "Right" => KeyCode::Right,
            "Up" => KeyCode::Up,
            "Down" => KeyCode::Down,
            other => {
                let mut chars = other.chars();
                let (Some(c), None) = (chars.next(), chars.next()) else {
                    panic!("unknown key token `{other}`: use one character or a named key");
                };
                KeyCode::Char(c)
            }
        };
        shell.handle_event(Event::Key(KeyEvent::new(code, KeyModifiers::NONE)));
    }
}

/// Types `text` one character at a time, spaces included, as into a focused text field.
pub fn type_text(shell: &mut Shell, text: &str) {
    for c in text.chars() {
        shell.handle_event(Event::Key(KeyEvent::new(
            KeyCode::Char(c),
            KeyModifiers::NONE,
        )));
    }
}

/// Runs `command` through the command popup: `:`, the command as typed, then `Enter`.
pub fn run_command(shell: &mut Shell, command: &str) {
    press(shell, ":");
    type_text(shell, command);
    press(shell, "Enter");
}

/// `:open` on `path`: the palette's `:open` takes no path, so `path` is made the Shell's Ledger
/// file first, as `[General]`'s configures it.
pub fn open_file(shell: &mut Shell, path: &Path) {
    point_at(shell, path);
    run_command(shell, "open");
}

/// `:new` on `path`, the Shell's Ledger file made it first, as [`open_file`] does.
pub fn new_file(shell: &mut Shell, path: &Path) {
    point_at(shell, path);
    run_command(shell, "new");
}

fn point_at(shell: &mut Shell, path: &Path) {
    let current = std::mem::replace(shell, cold_shell(None));
    *shell = current.with_ledger_file(path);
}

/// Every row of the frame as one string, drawn at [`WIDTH`] by [`HEIGHT`].
pub fn screen(shell: &mut Shell) -> String {
    screen_at(shell, WIDTH)
}

/// [`screen`] at `width` columns.
pub fn screen_at(shell: &mut Shell, width: u16) -> String {
    screen_sized(shell, width, HEIGHT)
}

/// [`screen`] at `width` columns and `height` rows.
pub fn screen_sized(shell: &mut Shell, width: u16, height: u16) -> String {
    let mut terminal =
        Terminal::new(TestBackend::new(width, height)).expect("test backend should initialise");
    terminal
        .draw(|frame| shell.draw(frame))
        .expect("drawing the shell should not error");

    let buffer = terminal.backend().buffer();
    let mut text = String::new();
    for y in 0..buffer.area.height {
        for x in 0..buffer.area.width {
            text.push_str(buffer[(x, y)].symbol());
        }
        text.push('\n');
    }
    text
}

/// A `Shell` whose Open Ledger holds EUR (quoted in AUD) on Frankfurter and fetches through
/// `transport`, whose answers arrive on `responses` as the price feed's do. The one Ledger the
/// Shell opens takes the channel. Every fetching Unit is priced just now, so the check on open
/// asks for nothing and the requests a test sees are its own.
pub fn fetching_shell(
    transport: lib_prices::fake::FakeTransport,
    responses: mpsc::Receiver<lib_prices::PriceResponse>,
) -> Shell {
    fetching_shell_with(transport, responses, |_| {})
}

/// As [`fetching_shell`], with `arrange` adding to the sample first; any fetching Unit it adds is
/// priced just now too.
pub fn fetching_shell_with(
    transport: lib_prices::fake::FakeTransport,
    responses: mpsc::Receiver<lib_prices::PriceResponse>,
    arrange: impl FnOnce(&mut FakeStores),
) -> Shell {
    fetching_shell_on(clock(), transport, responses, arrange)
}

/// As [`fetching_shell_with`], on `clock` in place of [`clock`], for a test that moves time on.
pub fn fetching_shell_on(
    clock: lib_core::Clock,
    transport: lib_prices::fake::FakeTransport,
    responses: mpsc::Receiver<lib_prices::PriceResponse>,
    arrange: impl FnOnce(&mut FakeStores),
) -> Shell {
    fetching_shell_configured(clock, transport, responses, None, arrange)
}

/// As [`fetching_shell_with`], on a device whose `personal-ledger.conf` in `dir` holds `sources`,
/// configured before the Ledger opens as `main` does, with the file's path.
pub fn fetching_shell_on_device(
    transport: lib_prices::fake::FakeTransport,
    responses: mpsc::Receiver<lib_prices::PriceResponse>,
    dir: &tempfile::TempDir,
    sources: &[lib_prices::PriceSourceRecord],
    arrange: impl FnOnce(&mut FakeStores),
) -> (Shell, std::path::PathBuf) {
    let (writer, path) = device_writer(dir, sources, "");
    let shell = fetching_shell_configured(clock(), transport, responses, Some(writer), arrange);
    (shell, path)
}

/// A `Shell` on the sample seed in memory, on a device whose `personal-ledger.conf` in `dir` holds
/// `sources`, under a file above it holding `above` (none when empty), as the system file is;
/// configured before the Ledger opens, as `main` does. Returns the user's file's path.
pub fn device_shell(
    dir: &tempfile::TempDir,
    sources: &[lib_prices::PriceSourceRecord],
    above: &str,
) -> (Shell, std::path::PathBuf) {
    device_shell_with(dir, sources, above, |_| {})
}

/// As [`device_shell`], with `arrange` adding to the sample first, its prices left as written.
pub fn device_shell_with(
    dir: &tempfile::TempDir,
    sources: &[lib_prices::PriceSourceRecord],
    above: &str,
    arrange: impl FnOnce(&mut FakeStores),
) -> (Shell, std::path::PathBuf) {
    let (writer, path) = device_writer(dir, sources, above);
    let mut fakes = FakeStores::sample(TODAY);
    arrange(&mut fakes);
    let (stores, _) = Stores::fake(fakes);
    let shell = cold_shell(None)
        .with_configuration(&lib_config::Config::default(), writer)
        .with_open_ledger("test.pldb", stores);
    (shell, path)
}

/// The writer of `personal-ledger.conf` in `dir`, which holds `sources`, under a file above it
/// holding `above` when it isn't empty, each restricted as the ownership check wants.
#[expect(
    clippy::expect_used,
    reason = "test setup: a failed write should fail the test"
)]
fn device_writer(
    dir: &tempfile::TempDir,
    sources: &[lib_prices::PriceSourceRecord],
    above: &str,
) -> (lib_config::ConfigWriter, std::path::PathBuf) {
    use std::os::unix::fs::PermissionsExt as _;

    // The folder holding Price Sources must be the user's alone, as a configuration folder is.
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700))
        .expect("the folder is restricted");
    let path = dir.path().join("personal-ledger.conf");
    let writer = if above.is_empty() {
        lib_config::ConfigWriter::new(Some(path.clone()), lib_config::Overrides::default())
    } else {
        let folder = dir.path().join("etc");
        std::fs::create_dir_all(&folder).expect("the folder is made");
        let system = folder.join("personal-ledger.conf");
        std::fs::write(&system, above).expect("the file above is written");
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700))
            .expect("the folder is restricted");
        std::fs::set_permissions(&system, std::fs::Permissions::from_mode(0o600))
            .expect("the file is restricted");
        lib_config::ConfigWriter::with_layer_files(
            Some(path.clone()),
            vec![(system, false), (path.clone(), true)],
        )
    };
    let file = lib_prices_fetch::ConfPriceSourcesFile::over(writer.clone());
    for source in sources {
        lib_prices::PriceSourcesFile::add(&file, source).expect("the user's file takes it");
    }
    (writer, path)
}

/// As [`fetching_shell_on`], configured through `writer` before the Ledger opens, when given.
#[expect(clippy::expect_used, reason = "a literal decimal always parses")]
fn fetching_shell_configured(
    clock: lib_core::Clock,
    transport: lib_prices::fake::FakeTransport,
    responses: mpsc::Receiver<lib_prices::PriceResponse>,
    writer: Option<lib_config::ConfigWriter>,
    arrange: impl FnOnce(&mut FakeStores),
) -> Shell {
    // The Shell's Ledger reads its Clock, so the prices are written by it too.
    let today = clock.today();
    let mut fakes = FakeStores::sample(today);
    arrange(&mut fakes);
    fakes.units.units.units.push(lib_units::UnitRow::new(
        "EUR".into(),
        "Euro".into(),
        lib_core::UnitKind::Currency,
        lib_units::Precision::of_kind(lib_core::UnitKind::Currency),
        lib_core::UnitId::SEED_AUD,
        Some(lib_units::PriceLink {
            source: "frankfurter".into(),
            symbol: "EUR".into(),
        }),
    ));
    let now = clock.now();
    for unit in &mut fakes.units.units.units {
        if unit.link.is_some() {
            unit.record_price("1.6".parse().expect("a decimal"), today, now);
        }
    }
    let (stores, _) = Stores::fake(fakes);
    let responses = std::cell::RefCell::new(Some(responses));
    locale::init_for_tests();
    let shell = build_shell(KeyBindingConfig::default(), Colours::default(), None, clock);
    let shell = match writer {
        Some(writer) => shell.with_configuration(&lib_config::Config::default(), writer),
        None => shell,
    };
    shell
        .with_price_feeds(Rc::new(move || {
            Some(bin_tui::price_feed::Feed {
                transport: Rc::new(transport.clone()),
                responses: responses.borrow_mut().take()?,
            })
        }))
        .with_open_ledger("test.pldb", stores)
}
