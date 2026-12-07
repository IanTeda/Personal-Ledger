//! What the AI assistants page is hosted over, installed once by the composition root (ADR-0068,
//! ADR-0071): the device's ports, the MCP server held beside `LedgerPorts` as the price feed is,
//! how to tell that server which Ledger is open, and `[AI-Assistants]` as start-up read it. `run`
//! installs [`AssistantHosting::device`], `lib-mcp`'s server on `main`'s Tokio runtime; a UI test
//! installs one over a fake server, so no test binds a socket. With none installed the page stands
//! [`AssistantHosting::detached`]: no file, and a server that never runs. The bound tools and the
//! channel the server sends writes on are here too, for the Shell to run each write on the Open
//! Ledger (ADR-0074).

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{App, Entity, Global};
use lib_assistant::{
    AssistantDomains, AssistantId, AssistantServer, AssistantsFile, Reason, ServedAssistant,
    ServerStatus, ServerSwitch, TokenMint,
};
use lib_viper::assistant::AssistantToolbox;

use super::device::{AssistantsConfFile, ConfSwitch, OsTokenMint, ToolDomains};
use crate::settings::state::SettingsView;

/// Tells the server the Ledger file now open, or none.
pub type LedgerPath = Rc<dyn Fn(Option<&Path>)>;

/// How the page reaches the device and the server, and the switch as start-up read it.
#[derive(Clone)]
pub struct AssistantHosting {
    pub file: Rc<dyn AssistantsFile>,
    pub mint: Rc<dyn TokenMint>,
    pub server: Rc<dyn AssistantServer>,
    pub domains: Rc<dyn AssistantDomains>,
    pub switch: Rc<dyn ServerSwitch>,
    /// Tells the server the Ledger file now open, or none, on each open and close (ADR-0068).
    pub ledger: LedgerPath,
    /// `[AI-Assistants] enabled` and `port`, as start-up read them.
    pub enabled: bool,
    pub port: u16,
    /// Every bound tool, whose writes the Shell runs on the Open Ledger's ports.
    pub tools: lib_database::AssistantTools,
    /// The main thread's end of the channel the server sends writes on, taken once by the Shell.
    pub calls: Rc<RefCell<Option<lib_mcp::WriteCalls>>>,
}

struct Installed(AssistantHosting);

impl Global for Installed {}

/// Hosts the page over `hosting` from now on: call before the window opens.
pub fn install(hosting: AssistantHosting, cx: &mut App) {
    cx.set_global(Installed(hosting));
}

/// The hosting installed, or [`AssistantHosting::detached`] reading Today from `clock`.
pub(crate) fn hosting(clock: &lib_core::Clock, cx: &App) -> AssistantHosting {
    cx.try_global::<Installed>().map_or_else(
        || AssistantHosting::detached(clock.clone()),
        |installed| installed.0.clone(),
    )
}

/// A Ledger opened, at `path` (none for a test's in-memory stores), or closed (`open` false):
/// tells the installed server which file to read from now on, without a restart, and the page
/// whether a Ledger is open (ADR-0068).
pub(crate) fn ledger_opened(
    settings: &Entity<SettingsView>,
    path: Option<&Path>,
    open: bool,
    cx: &mut App,
) {
    if let Some(installed) = cx.try_global::<Installed>() {
        (installed.0.ledger)(path);
    }
    settings.update(cx, |view, cx| view.assistants_ledger_open(open, cx));
}

/// The Assistants a request has passed the installed server's bearer check as since the last
/// call, each once; none with no server installed (#1757).
pub(crate) fn take_uses(cx: &App) -> Vec<AssistantId> {
    cx.try_global::<Installed>()
        .map(|installed| installed.0.server.take_uses())
        .unwrap_or_default()
}

/// The installed hosting's write channel and bound tools, taken once by the Shell as it starts;
/// none with no hosting installed, or once taken.
pub(crate) fn take_writes(cx: &App) -> Option<(lib_mcp::WriteCalls, lib_database::AssistantTools)> {
    let installed = cx.try_global::<Installed>()?;
    let calls = installed.0.calls.borrow_mut().take()?;
    Some((calls, installed.0.tools.clone()))
}

/// Stops the installed server as the app quits.
pub(crate) fn stop(cx: &App) {
    if let Some(installed) = cx.try_global::<Installed>() {
        installed.0.server.stop();
    }
}

impl AssistantHosting {
    /// The device's: its `assistants.conf`, tokens from the OS random source, the switch written
    /// through `writer`, and `lib-mcp`'s server serving every bound tool on `runtime`, or with no
    /// runtime a server that never runs.
    pub fn device(
        config: &lib_config::Config,
        writer: lib_config::ConfigWriter,
        runtime: Option<tokio::runtime::Handle>,
        clock: lib_core::Clock,
    ) -> Self {
        let section = config.ai_assistants_config();
        let tools = lib_database::AssistantTools::bound(clock);
        let domains = Rc::new(ToolDomains::of(&AssistantToolbox::tools(&tools)));
        let (writes, calls) = lib_mcp::write_channel();
        let (server, ledger): (Rc<dyn AssistantServer>, LedgerPath) = match runtime {
            Some(runtime) => {
                let server = Rc::new(lib_mcp::McpServer::new(
                    Arc::new(tools.clone()),
                    runtime,
                    writes,
                ));
                let told = server.clone();
                (
                    server,
                    Rc::new(move |path: Option<&Path>| {
                        told.set_ledger(path.map(Path::to_path_buf));
                    }),
                )
            }
            None => (Rc::new(Unserved::default()), Rc::new(|_: Option<&Path>| {})),
        };
        Self {
            file: Rc::new(AssistantsConfFile::device()),
            mint: Rc::new(OsTokenMint),
            server,
            domains,
            switch: Rc::new(ConfSwitch::new(writer)),
            ledger,
            enabled: section.enabled(),
            port: section.port(),
            tools,
            calls: Rc::new(RefCell::new(Some(calls))),
        }
    }

    /// No device to keep Assistants on: no file, a server that never runs and a switch with no
    /// file to write, over every bound tool's domains.
    pub fn detached(clock: lib_core::Clock) -> Self {
        let tools = lib_database::AssistantTools::bound(clock);
        Self {
            domains: Rc::new(ToolDomains::of(&AssistantToolbox::tools(&tools))),
            file: Rc::new(AssistantsConfFile::absent()),
            mint: Rc::new(OsTokenMint),
            server: Rc::new(Unserved::default()),
            switch: Rc::new(ConfSwitch::new(lib_config::ConfigWriter::default())),
            ledger: Rc::new(|_: Option<&Path>| {}),
            enabled: false,
            port: lib_config::AiAssistantsConfig::default().port(),
            tools,
            // No server, so no writes to wait for.
            calls: Rc::new(RefCell::new(None)),
        }
    }
}

/// The server where the Desktop has no Tokio runtime to serve on: a start is Not running, since
/// nothing can bind.
#[derive(Debug, Default)]
struct Unserved {
    status: Cell<Option<Reason>>,
}

impl AssistantServer for Unserved {
    fn start(&self, _port: u16) -> ServerStatus {
        self.status.set(Some(Reason::BindFailed));
        self.status()
    }

    fn stop(&self) {
        self.status.set(None);
    }

    fn status(&self) -> ServerStatus {
        self.status
            .get()
            .map_or(ServerStatus::Off, ServerStatus::NotRunning)
    }

    fn set_assistants(&self, _assistants: Vec<ServedAssistant>) {}

    fn take_uses(&self) -> Vec<AssistantId> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_no_runtime_a_start_is_not_running_until_stopped() {
        let server = Unserved::default();
        assert_eq!(server.status(), ServerStatus::Off);
        assert_eq!(
            server.start(7421),
            ServerStatus::NotRunning(Reason::BindFailed)
        );
        server.stop();
        assert_eq!(server.status(), ServerStatus::Off);
    }

    #[test]
    fn detached_hosting_lists_every_bound_domain_and_keeps_no_file() {
        let hosting =
            AssistantHosting::detached(lib_core::Clock::fixed(lib_core::Date::ymd(2026, 12, 7)));
        let keys: Vec<String> = hosting
            .domains
            .domains()
            .into_iter()
            .map(|domain| domain.key)
            .collect();
        assert!(keys.contains(&"tags".to_string()), "{keys:?}");
        let writable: Vec<String> = hosting
            .domains
            .domains()
            .into_iter()
            .filter(|domain| domain.writes)
            .map(|domain| domain.key)
            .collect();
        assert_eq!(
            writable,
            ["categories", "payees", "tags", "budgets", "bills"],
            "Read & write is offered for the domains with a write tool"
        );
        assert_eq!(hosting.file.read(), Err(lib_assistant::Error::NoFile));
        assert!(hosting.switch.write_enabled(true).is_err());
        assert!(!hosting.enabled);
        assert_eq!(hosting.port, 7421);
    }
}
