//! What the AI assistants page is hosted over, for both Clients (ADR-0068, ADR-0071): the device's
//! ports, the MCP server each Client holds beside `LedgerPorts` as it holds the price feed, how to
//! tell that server which Ledger is open, and `[AI-Assistants]` as start-up read it. A Client builds
//! [`AssistantHosting::device`], this crate's server on its Tokio runtime, over the bound tools it
//! hands in as an [`AssistantToolbox`]; a test builds one over a fake server, so none binds a
//! socket. A Client given none stands [`AssistantHosting::detached`]: no file, and a server that
//! never runs. The channel the server sends writes on is here too; the Client keeps the concrete
//! tools beside the hosting, to run each write on the Open Ledger (ADR-0074).

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use lib_assistant::{
    AssistantDomains, AssistantId, AssistantPorts, AssistantServer, AssistantsFile, Clipboard,
    Reason, ServedAssistant, ServerStatus, ServerSwitch, TokenMint,
};
use lib_viper::assistant::AssistantToolbox;

use crate::device::{AssistantsConfFile, ConfSwitch, OsTokenMint, ToolDomains};
use crate::{McpServer, WriteCalls, write_channel};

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
    /// The Client's end of the channel the server sends writes on, taken once by its Shell.
    pub calls: Rc<RefCell<Option<WriteCalls>>>,
}

impl AssistantHosting {
    /// The device's: its `assistants.conf`, tokens from the OS random source, the switch written
    /// through `writer`, and the MCP server serving `toolbox` on `runtime`, or with no runtime a
    /// server that never runs.
    pub fn device(
        config: &lib_config::Config,
        writer: lib_config::ConfigWriter,
        runtime: Option<tokio::runtime::Handle>,
        toolbox: Arc<dyn AssistantToolbox>,
    ) -> Self {
        let section = config.ai_assistants_config();
        let domains = Rc::new(ToolDomains::of(&toolbox.tools()));
        let (writes, calls) = write_channel();
        let (server, ledger): (Rc<dyn AssistantServer>, LedgerPath) = match runtime {
            Some(runtime) => {
                let server = Rc::new(McpServer::new(toolbox, runtime, writes));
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
            calls: Rc::new(RefCell::new(Some(calls))),
        }
    }

    /// No device to keep Assistants on: no file, a server that never runs and a switch with no
    /// file to write, over `toolbox`'s domains.
    pub fn detached(toolbox: &dyn AssistantToolbox) -> Self {
        Self {
            domains: Rc::new(ToolDomains::of(&toolbox.tools())),
            file: Rc::new(AssistantsConfFile::absent()),
            mint: Rc::new(OsTokenMint),
            server: Rc::new(Unserved::default()),
            switch: Rc::new(ConfSwitch::new(lib_config::ConfigWriter::default())),
            ledger: Rc::new(|_: Option<&Path>| {}),
            enabled: false,
            port: lib_config::AiAssistantsConfig::default().port(),
            // No server, so no writes to wait for.
            calls: Rc::new(RefCell::new(None)),
        }
    }

    /// The ports the page's Presenters share: this hosting's, copying through the Client's
    /// `clipboard` and dating each Assistant from `clock`.
    pub fn ports(&self, clipboard: Rc<dyn Clipboard>, clock: lib_core::Clock) -> AssistantPorts {
        AssistantPorts {
            file: self.file.clone(),
            mint: self.mint.clone(),
            server: self.server.clone(),
            domains: self.domains.clone(),
            switch: self.switch.clone(),
            clipboard,
            clock,
        }
    }
}

/// The server where there is no Tokio runtime to serve on: a start is Not running, since nothing
/// can bind.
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
    use std::path::Path;

    use lib_viper::assistant::{
        ToolAccess, ToolAnnotations, ToolCall, ToolDescriptor, ToolFailure,
    };
    use serde_json::{Value, json};

    use super::*;

    /// Two domains, one with a write tool.
    struct Tools;

    fn descriptor(name: &'static str, domain: &'static str, access: ToolAccess) -> ToolDescriptor {
        ToolDescriptor {
            name,
            description: "A fake tool.",
            domain,
            access,
            input_schema: json!({ "type": "object" }),
            output_schema: json!({ "type": "object" }),
            annotations: ToolAnnotations::READ,
        }
    }

    impl AssistantToolbox for Tools {
        fn tools(&self) -> Vec<ToolDescriptor> {
            vec![
                descriptor("list_tags", "tags", ToolAccess::Read),
                descriptor("add_tag", "tags", ToolAccess::Write),
                descriptor("list_payees", "payees", ToolAccess::Read),
            ]
        }

        fn call(&self, _name: &str, _arguments: Value, _ledger: Option<&Path>) -> ToolCall {
            ToolCall::new(async { Err(ToolFailure::UnknownTool) })
        }

        fn preview(
            &self,
            _name: &str,
            _arguments: Value,
            _ledger: &Path,
            _assistant: &str,
        ) -> ToolCall<Option<String>> {
            ToolCall::new(async { Err(ToolFailure::UnknownTool) })
        }
    }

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
    fn detached_hosting_lists_the_toolbox_domains_and_keeps_no_file() {
        let hosting = AssistantHosting::detached(&Tools);
        let domains: Vec<(String, bool)> = hosting
            .domains
            .domains()
            .into_iter()
            .map(|domain| (domain.key, domain.writes))
            .collect();
        assert_eq!(
            domains,
            [("tags".to_string(), true), ("payees".to_string(), false)],
            "Read & write is offered for the domains with a write tool"
        );
        assert_eq!(hosting.file.read(), Err(lib_assistant::Error::NoFile));
        assert!(hosting.switch.write_enabled(true).is_err());
        assert!(!hosting.enabled);
        assert_eq!(hosting.port, 7421);
        assert!(hosting.calls.borrow().is_none(), "no server, so no writes");
    }

    #[test]
    fn the_ports_copy_through_the_clipboard_handed_in() {
        let clipboard = Rc::new(lib_assistant::fake::RecordingClipboard::default());
        let ports = AssistantHosting::detached(&Tools).ports(
            clipboard.clone(),
            lib_core::Clock::fixed(lib_core::Date::ymd(2026, 12, 8)),
        );
        ports.clipboard.copy("plk_secret");
        assert_eq!(clipboard.copied(), ["plk_secret"]);
    }
}
