//! What the AI assistants page is hosted over, for both Clients (ADR-0068, ADR-0071): the device's
//! ports, the MCP server each Client holds beside `LedgerPorts` as it holds the price feed, which
//! the page Presenter tells of each Ledger opened or closed, and `[AI-Assistants]` as start-up read
//! it. A Client builds
//! [`AssistantHosting::device`], this crate's server on its Tokio runtime, over the bound tools it
//! hands in as an [`AssistantToolbox`], the device's tools it hands in as a [`DeviceToolbox`], if
//! it offers any (ADR-0079), and the [`lib_assistant::PermissionReader`] each request's
//! Assistant Permission is read through (ADR-0076); a test builds one over a fake server, so none binds a
//! socket. A Client given none stands [`AssistantHosting::detached`]: no file, a server that never
//! runs and no tools bound, so it lists no domains. The channels the server sends writes and uses
//! on are here too: the write channel, whose calls the Client runs on its own tools over the Open
//! Ledger (ADR-0074), and the use channel, whose uses the Client dates on the Open Ledger's
//! Assistant Permission (#1787, ADR-0076).

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use lib_assistant::{
    AssistantDomain, AssistantPorts, AssistantServer, AssistantsFile, Clipboard, PermissionReader,
    Reason, ServedAssistant, ServerStatus, ServerSwitch, TokenMint,
};
use lib_viper::assistant::{AssistantToolbox, DeviceToolbox};

use crate::device::{ConfAssistantsFile, ConfSwitch, OsTokenMint};
use crate::{McpServer, Uses, WriteCalls, use_channel, write_channel};

/// How the page reaches the device and the server, and the switch as start-up read it.
#[derive(Clone)]
pub struct AssistantHosting {
    file: Rc<dyn AssistantsFile>,
    mint: Rc<dyn TokenMint>,
    server: Rc<dyn AssistantServer>,
    /// The domains of the tools served, so the page lists exactly what the server serves
    /// (ADR-0071).
    domains: Rc<[AssistantDomain]>,
    /// The domains of the device tools served, from `device`'s descriptors (ADR-0079).
    device_domains: Rc<[String]>,
    switch: Rc<dyn ServerSwitch>,
    /// `[AI-Assistants] enabled`, as start-up read it.
    enabled: bool,
    /// `[AI-Assistants] port`, as start-up read it until Change port sets another: one cell every
    /// clone and every [`Self::ports`] shares, so the page and its Dialogs read the same port.
    port: Rc<Cell<u16>>,
    /// The Client's end of the channel the server sends writes on, shared by every clone so
    /// [`Self::take_writes`] hands it out once.
    writes: Rc<RefCell<Option<WriteCalls>>>,
    /// The Client's end of the channel the server sends uses on, handed out once as `calls` is.
    uses: Rc<RefCell<Option<Uses>>>,
}

impl AssistantHosting {
    /// The device's: the Assistants of `config`'s configuration files (ADR-0076), tokens from the
    /// OS random source, the switch written through `config`'s writer, and the MCP server serving `tools` on `runtime`, each Assistant
    /// as the Assistant Permission `tools` reads from the Open Ledger allows (ADR-0076), and
    /// `device`'s tools as each Assistant's device settings allow (ADR-0079), or with no runtime a
    /// server that never runs.
    pub fn device<T>(
        config: &lib_config::Config,
        runtime: Option<tokio::runtime::Handle>,
        tools: Arc<T>,
        device: Option<Arc<dyn DeviceToolbox>>,
    ) -> Self
    where
        T: AssistantToolbox + PermissionReader + 'static,
    {
        let section = config.ai_assistants_config();
        let toolbox: Arc<dyn AssistantToolbox> = tools.clone();
        let permissions: Arc<dyn PermissionReader> = tools;
        let domains = domains_of(toolbox.as_ref());
        let device_domains = device_domains_of(device.as_deref());
        let (writes, calls) = write_channel();
        let (used, uses) = use_channel();
        let server: Rc<dyn AssistantServer> = match runtime {
            Some(runtime) => Rc::new(McpServer::new(
                toolbox,
                device,
                permissions,
                runtime,
                writes,
                used,
            )),
            None => Rc::new(Unserved::default()),
        };
        Self {
            file: Rc::new(ConfAssistantsFile::device(config)),
            mint: Rc::new(OsTokenMint),
            server,
            domains,
            device_domains,
            switch: Rc::new(ConfSwitch::new(config.writer().clone())),
            enabled: section.enabled(),
            port: Rc::new(Cell::new(section.port())),
            writes: Rc::new(RefCell::new(Some(calls))),
            uses: Rc::new(RefCell::new(Some(uses))),
        }
    }

    /// No device to keep Assistants on: no file, a server that never runs, a switch with no file
    /// to write, and no tools bound, so no domains to list (#1788).
    pub fn detached() -> Self {
        Self {
            domains: Rc::new([]),
            device_domains: Rc::new([]),
            file: Rc::new(ConfAssistantsFile::absent()),
            mint: Rc::new(OsTokenMint),
            server: Rc::new(Unserved::default()),
            switch: Rc::new(ConfSwitch::new(lib_config::ConfigWriter::default())),
            enabled: false,
            port: Rc::new(Cell::new(lib_config::AiAssistantsConfig::default().port())),
            // No server, so no writes or uses to wait for.
            writes: Rc::new(RefCell::new(None)),
            uses: Rc::new(RefCell::new(None)),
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
            device_domains: self.device_domains.clone(),
            switch: self.switch.clone(),
            clipboard,
            clock,
            port: Rc::clone(&self.port),
        }
    }

    /// Settings › Permissions' ports over the Open Ledger's `permissions`, its file named `ledger`:
    /// this hosting's file for the device's Assistants and the domains it serves (ADR-0076).
    pub fn permissions(
        &self,
        permissions: Rc<RefCell<dyn lib_assistant::AssistantPermissions>>,
        ledger: Option<String>,
    ) -> lib_assistant::PermissionsPorts {
        lib_assistant::PermissionsPorts {
            permissions,
            file: self.file.clone(),
            domains: self.domains.clone(),
            device_domains: self.device_domains.clone(),
            ledger,
        }
    }

    /// The server the page starts and stops, which the Client also stops as it quits.
    pub fn server(&self) -> Rc<dyn AssistantServer> {
        self.server.clone()
    }

    /// `[AI-Assistants] enabled`, as start-up read it.
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// The port the server binds: `[AI-Assistants] port` as start-up read it, or the one Change
    /// port set since.
    pub fn port(&self) -> u16 {
        self.port.get()
    }

    /// The Client's end of the channel the server sends writes on, which the Client runs on its
    /// own `lib_database::AssistantTools` (ADR-0074): the first call on this hosting or any clone
    /// of it has it, every later one `None`, so only one Shell runs the writes.
    pub fn take_writes(&self) -> Option<WriteCalls> {
        self.writes.borrow_mut().take()
    }

    /// The Client's end of the channel the server sends uses on: the first call on this hosting or
    /// any clone of it has it, every later one `None`, so only one Shell dates them.
    pub fn take_used(&self) -> Option<Uses> {
        self.uses.borrow_mut().take()
    }
}

/// Substituted parts, so a test hosts the page over fakes and binds no socket.
#[cfg(any(test, feature = "test-support"))]
impl AssistantHosting {
    #[must_use]
    pub fn with_file(mut self, file: Rc<dyn AssistantsFile>) -> Self {
        self.file = file;
        self
    }

    #[must_use]
    pub fn with_mint(mut self, mint: Rc<dyn TokenMint>) -> Self {
        self.mint = mint;
        self
    }

    #[must_use]
    pub fn with_server(mut self, server: Rc<dyn AssistantServer>) -> Self {
        self.server = server;
        self
    }

    #[must_use]
    pub fn with_switch(mut self, switch: Rc<dyn ServerSwitch>) -> Self {
        self.switch = switch;
        self
    }

    #[must_use]
    pub fn with_enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// A fresh write channel end, so this hosting no longer shares its writes with earlier clones.
    /// It also lists `toolbox`'s domains, as [`Self::device`] does, so a test's page lists the
    /// domains of the tools it hands in.
    #[must_use]
    pub fn with_writes(mut self, calls: WriteCalls, toolbox: Arc<dyn AssistantToolbox>) -> Self {
        self.domains = domains_of(toolbox.as_ref());
        self.writes = Rc::new(RefCell::new(Some(calls)));
        self
    }

    /// Lists `toolbox`'s domains as the device's, as [`Self::device`] does, so a test's page
    /// shows what a Client serving those device tools shows.
    #[must_use]
    pub fn with_device(mut self, toolbox: Arc<dyn DeviceToolbox>) -> Self {
        self.device_domains = device_domains_of(Some(toolbox.as_ref()));
        self
    }

    /// A fresh use channel end, so this hosting no longer shares its uses with earlier clones.
    #[must_use]
    pub fn with_used(mut self, uses: Uses) -> Self {
        self.uses = Rc::new(RefCell::new(Some(uses)));
        self
    }
}

/// The domains of `toolbox`'s tools, in its list's order.
fn domains_of(toolbox: &dyn AssistantToolbox) -> Rc<[AssistantDomain]> {
    AssistantDomain::of_tools(&toolbox.tools()).into()
}

/// The domains of `device`'s tools, each once, in its list's order; none without a toolbox.
fn device_domains_of(device: Option<&dyn DeviceToolbox>) -> Rc<[String]> {
    let mut domains: Vec<String> = Vec::new();
    for tool in device
        .map(DeviceToolbox::tools)
        .iter()
        .flat_map(|tools| tools.iter())
    {
        if !domains.iter().any(|domain| domain == tool.domain) {
            domains.push(tool.domain.to_owned());
        }
    }
    domains.into()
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

    /// Never On, so there is nothing to move.
    fn move_to(&self, _port: u16) -> lib_assistant::Result<()> {
        Ok(())
    }

    fn status(&self) -> ServerStatus {
        self.status
            .get()
            .map_or(ServerStatus::Off, ServerStatus::NotRunning)
    }

    fn set_assistants(&self, _assistants: Vec<ServedAssistant>) {}

    /// Nothing serves, so no tool reads the Ledger.
    fn set_ledger(&self, _ledger: Option<PathBuf>) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::LedgerTools;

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
    fn the_device_domains_are_those_of_the_device_toolbox_each_once() {
        struct Device;
        impl DeviceToolbox for Device {
            fn tools(&self) -> Arc<[lib_viper::assistant::ToolDescriptor]> {
                use lib_viper::assistant::ToolAccess::Read;
                Arc::new([
                    crate::test_support::descriptor("read_log", "logs", Read),
                    crate::test_support::descriptor("read_more", "logs", Read),
                ])
            }

            fn call(
                &self,
                _name: &str,
                _arguments: serde_json::Value,
            ) -> lib_viper::assistant::ToolCall {
                lib_viper::assistant::ToolCall::new(async {
                    Err(lib_viper::assistant::ToolFailure::UnknownTool)
                })
            }
        }

        assert_eq!(*device_domains_of(Some(&Device)), ["logs".to_owned()]);
        assert!(device_domains_of(None).is_empty());
        let hosting = AssistantHosting::detached().with_device(Arc::new(Device));
        assert_eq!(*hosting.device_domains, ["logs".to_owned()]);
    }

    #[test]
    fn detached_hosting_binds_no_tools_and_keeps_no_file() {
        let hosting = AssistantHosting::detached();
        assert!(hosting.domains.is_empty(), "no tools, so no domains");
        assert!(hosting.device_domains.is_empty(), "no device tools");
        assert_eq!(hosting.file.read(), Err(lib_assistant::Error::NoFile));
        assert!(hosting.switch.write_enabled(true).is_err());
        assert!(!hosting.enabled());
        assert_eq!(hosting.port(), 7421);
        assert!(hosting.take_writes().is_none(), "no server, so no writes");
        assert!(hosting.take_used().is_none(), "no server, so no uses");
    }

    #[test]
    fn the_write_channel_is_taken_once_across_clones() {
        let (_writes, calls) = write_channel();
        let hosting = AssistantHosting::detached().with_writes(calls, Arc::new(LedgerTools));
        let clone = hosting.clone();
        assert!(
            clone.take_writes().is_some(),
            "the first take has the channel"
        );
        assert!(hosting.take_writes().is_none(), "every later take has none");
        assert!(clone.take_writes().is_none());
    }

    #[test]
    fn a_hosting_with_writes_lists_its_toolboxs_domains() {
        let (_writes, calls) = write_channel();
        let hosting = AssistantHosting::detached().with_writes(calls, Arc::new(LedgerTools));
        let domain = |key: &str, writes| AssistantDomain {
            key: key.into(),
            writes,
        };
        assert_eq!(
            *hosting.domains,
            [domain("tags", true), domain("payees", false)]
        );
    }

    #[test]
    fn the_use_channel_is_taken_once_across_clones() {
        let (_used, uses) = use_channel();
        let hosting = AssistantHosting::detached().with_used(uses);
        let clone = hosting.clone();
        assert!(
            clone.take_used().is_some(),
            "the first take has the channel"
        );
        assert!(hosting.take_used().is_none(), "every later take has none");
    }

    #[test]
    fn every_ports_of_a_hosting_and_its_clones_shares_one_port() {
        let hosting = AssistantHosting::detached();
        let clock = lib_core::Clock::fixed(lib_core::Date::ymd(2026, 12, 9));
        let page = hosting.ports(
            Rc::new(lib_assistant::fake::RecordingClipboard::default()),
            clock.clone(),
        );
        let dialogs = hosting.clone().ports(
            Rc::new(lib_assistant::fake::RecordingClipboard::default()),
            clock,
        );

        page.port.set(7430);

        assert_eq!(dialogs.port.get(), 7430);
        assert_eq!(hosting.port(), 7430);
    }

    #[test]
    fn the_ports_copy_through_the_clipboard_handed_in() {
        let clipboard = Rc::new(lib_assistant::fake::RecordingClipboard::default());
        let ports = AssistantHosting::detached().ports(
            clipboard.clone(),
            lib_core::Clock::fixed(lib_core::Date::ymd(2026, 12, 8)),
        );
        ports.clipboard.copy("plk_secret");
        assert_eq!(clipboard.copied(), ["plk_secret"]);
    }
}
