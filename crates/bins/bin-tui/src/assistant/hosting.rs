//! What the AI assistants page is hosted over (ADR-0068, ADR-0071): the device's ports, the MCP
//! server held beside `LedgerPorts` as the price feed is, how to tell that server which Ledger is
//! open, and `[AI-Assistants]` as start-up read it. `main` builds [`AssistantHosting::device`],
//! `lib-mcp`'s server on its Tokio runtime; a test builds one over a fake server, so none binds a
//! socket. A `Shell` given none stands [`AssistantHosting::detached`]: no file, and a server that
//! never runs. The bound tools and the channel the server sends writes on are here too, for the
//! Shell to run each write on the Open Ledger (ADR-0074).

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use lib_assistant::{
    AssistantDomains, AssistantId, AssistantServer, AssistantsFile, Reason, ServedAssistant,
    ServerStatus, ServerSwitch, TokenMint,
};
use lib_viper::assistant::AssistantToolbox;

use super::device::{AssistantsConfFile, ConfSwitch, OsTokenMint, ToolDomains};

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
    /// The Shell's end of the channel the server sends writes on, taken once by the Shell.
    pub calls: Rc<RefCell<Option<lib_mcp::WriteCalls>>>,
}

impl AssistantHosting {
    /// The device's: its `assistants.conf`, tokens from the OS random source, the switch written
    /// through `writer`, and `lib-mcp`'s server serving every bound tool on `runtime`.
    pub fn device(
        config: &lib_config::Config,
        writer: lib_config::ConfigWriter,
        runtime: tokio::runtime::Handle,
        clock: lib_core::Clock,
    ) -> Self {
        let section = config.ai_assistants_config();
        let tools = lib_database::AssistantTools::bound(clock);
        let domains = Rc::new(ToolDomains::of(&AssistantToolbox::tools(&tools)));
        let (writes, calls) = lib_mcp::write_channel();
        let server = Rc::new(lib_mcp::McpServer::new(
            Arc::new(tools.clone()),
            runtime,
            writes,
        ));
        let told = server.clone();
        Self {
            file: Rc::new(AssistantsConfFile::device()),
            mint: Rc::new(OsTokenMint),
            server,
            domains,
            switch: Rc::new(ConfSwitch::new(writer)),
            ledger: Rc::new(move |path: Option<&Path>| {
                told.set_ledger(path.map(PathBuf::from));
            }),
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
            calls: Rc::new(RefCell::new(None)),
        }
    }
}

/// The server where nothing can bind: a start is Not running, since there is no runtime to serve
/// on.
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
