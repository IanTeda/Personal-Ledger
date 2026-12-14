//! The ports Assistant Access reaches the device through (ADR-0071). `lib-mcp`, the Assistant host,
//! answers them for both Clients: [`AssistantsFile`] over `lib-config`'s configuration files,
//! [`TokenMint`] over the OS random source, [`ServerSwitch`] over `lib-config`'s writer and
//! [`AssistantServer`] directly; each Client answers only [`Clipboard`], over its own. The domains
//! with tools are no port but data, fixed when the hosting is built from the bound tool list.
//! The page and its Dialogs share them as [`AssistantPorts`] and ask for navigation through
//! [`AssistantsRouter`].

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use lib_core::{Clock, Date};
use lib_toast::Notify;
use lib_viper::assistant::{DeviceToolbox, ToolAccess, ToolCall, ToolDescriptor};

use crate::Result;
use crate::entity::{Access, Approval, AssistantPermission, DeviceAssistants, Token, TokenHash};
use crate::msg;
use crate::server::{ServedAssistant, ServerStatus};

/// The device's Assistants (ADR-0076), each an Assistant section of a configuration file. A read
/// runs every file through the ownership check and merges the Assistants by name; a write changes
/// only the user's own file, its one section, keeping every other byte. Each name is matched by
/// [`crate::name_key`].
pub trait AssistantsFile {
    /// Every Assistant with its source, and every file refused with why.
    ///
    /// # Errors
    /// [`crate::Error::NoFile`] when the device has no configuration file for them.
    fn read(&self) -> Result<DeviceAssistants>;

    /// Adds `name`'s section to the user's file.
    ///
    /// # Errors
    /// [`crate::Error::NameInUse`] when an Assistant on the device has the name,
    /// [`crate::Error::Refused`] when the user's file fails its check, [`crate::Error::NoFile`],
    /// and [`crate::Error::WriteFailed`] when the file can't be written.
    fn add(&self, name: &str, token_sha256: &TokenHash, created: Date) -> Result<()>;

    /// Replaces the token hash of `name`'s section in the user's file.
    ///
    /// # Errors
    /// [`crate::Error::NotFound`] when the user's file has no such section, and as [`Self::add`].
    fn replace_token(&self, name: &str, token_sha256: &TokenHash) -> Result<()>;

    /// Sets the Log Access of `name`'s section in the user's file (ADR-0079).
    ///
    /// # Errors
    /// As [`Self::replace_token`].
    fn set_log_access(&self, name: &str, log_access: bool) -> Result<()>;

    /// Removes `name`'s section from the user's file.
    ///
    /// # Errors
    /// As [`Self::replace_token`].
    fn remove(&self, name: &str) -> Result<()>;
}

/// The Open Ledger's Assistant Permissions (ADR-0076), which `lib-database` answers over the
/// Ledger's store. Every name is matched by [`crate::name_key`], so " claude code " sets Claude
/// Code's Permission. A set on a name with no Permission creates one, every other domain Off and
/// Approve changes Ask. Infallible, as a Ledger port is (ADR-0046): a failed write reaches the
/// person through the writer's channel.
pub trait AssistantPermissions {
    /// Every Permission, by name key.
    fn list(&self) -> Vec<AssistantPermission>;

    /// Sets `name`'s level on `domain` (`AssistantTool::domain`, such as `tags`); Off forgets it.
    fn set_level(&mut self, name: &str, domain: &str, level: Access);

    fn set_approve(&mut self, name: &str, approve: Approval);

    /// Removes `name`'s Permission and its levels; nothing where it has none.
    fn remove(&mut self, name: &str);

    /// Notes `date` as the day `name` last used the Ledger, outside History. Nothing where it has no
    /// Permission: a use never grants one.
    fn record_use(&mut self, name: &str, date: Date);
}

/// How the MCP server reads the Open Ledger's Assistant Permission for the Assistant a request
/// came from (ADR-0076), afresh on each request, so a change on the Permissions page applies from
/// the next one. `lib-database` answers it over the server's read-only pool (ADR-0068). `Send` and
/// `Sync` with a runtime-free future, as [`lib_viper::assistant::AssistantToolbox`] is, since the
/// server reads it from its Tokio workers.
pub trait PermissionReader: Send + Sync {
    /// The Permission of the Assistant named `name`, matched by [`crate::name_key`], in the Ledger
    /// file at `ledger`; none where the Ledger gives it none. A Ledger that can't be read fails as
    /// [`lib_viper::assistant::ToolFailure::Failed`], the reader logging why.
    fn permission(&self, name: &str, ledger: &Path) -> ToolCall<Option<AssistantPermission>>;
}

/// Makes a new token, each one different (ADR-0067). The Client draws 32 bytes from the OS random
/// source and hands them to [`Token::from_bytes`]; a test mints a fixed one.
pub trait TokenMint {
    fn mint(&self) -> Token;
}

/// The loopback MCP server (ADR-0068). It never reads the configuration files: it serves exactly
/// the Assistants it was last handed, so [`Self::set_assistants`] follows every start, Add, Revoke
/// and Rotate token.
pub trait AssistantServer {
    /// Binds `127.0.0.1:port` and serves, returning the status that leaves: On, or Not running
    /// with why. Starting a server already on changes nothing.
    fn start(&self, port: u16) -> ServerStatus;

    /// Stops serving, giving in-flight responses about a second; the status is then Off.
    fn stop(&self);

    /// Moves a server that is On to `127.0.0.1:port`, binding it before the old port is released,
    /// so open requests on the old port end (ADR-0068). A server not On is left as it is.
    ///
    /// # Errors
    /// [`crate::Error::PortTaken`] when `port` can't be bound: the server stays on its old port.
    fn move_to(&self, port: u16) -> Result<()>;

    fn status(&self) -> ServerStatus;

    /// Replaces the Assistants served. One no longer handed over is cut off at once, its open
    /// requests included.
    fn set_assistants(&self, assistants: Vec<ServedAssistant>);

    /// The Ledger file the Client has open, or none: every tool call from now reads it, without a
    /// restart (ADR-0068). The page tells it on each
    /// [`AssistantsPageEvent::Ledger`](crate::presenter::AssistantsPageEvent::Ledger).
    fn set_ledger(&self, ledger: Option<PathBuf>);
}

/// One domain with Assistant Tools, as the page lists it (ADR-0070): its key
/// (`AssistantTool::domain`, such as `tags`) and whether it declares a write tool, without which
/// its Read & write is dim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantDomain {
    pub key: String,
    pub writes: bool,
}

impl AssistantDomain {
    /// The domains of `tools`, in the order each first appears, a domain writing when any of its
    /// tools writes: how the hosting fills [`AssistantPorts::domains`] from the bound tool list it
    /// serves, so the page and the server never disagree (ADR-0071).
    pub fn of_tools(tools: &[ToolDescriptor]) -> Vec<Self> {
        let mut domains: Vec<Self> = Vec::new();
        for tool in tools {
            let writes = tool.access == ToolAccess::Write;
            match domains.iter_mut().find(|domain| domain.key == tool.domain) {
                Some(domain) => domain.writes |= writes,
                None => domains.push(Self {
                    key: tool.domain.to_owned(),
                    writes,
                }),
            }
        }
        domains
    }
}

/// `personal-ledger.conf`'s `[AI-Assistants]`: `enabled`, which the page's switch writes, and
/// `port`, which Change port writes (ADR-0068). `lib-mcp` answers it over `lib-config`'s writer.
pub trait ServerSwitch {
    /// Writes whether the server is switched on, so a Client started later brings it up.
    ///
    /// # Errors
    /// [`crate::Error::WriteFailed`] when the configuration file can't be written.
    fn write_enabled(&self, enabled: bool) -> Result<()>;

    /// Writes the port the server binds.
    ///
    /// # Errors
    /// [`crate::Error::WriteFailed`] when the configuration file can't be written.
    fn write_port(&self, port: u16) -> Result<()>;

    /// The flag or environment variable that sets the port above the file, as Settings names it
    /// (`PERSONAL_LEDGER_AI_ASSISTANTS__PORT`), or `None` when a write of the port applies.
    fn port_override(&self) -> Option<String>;

    /// The flag or environment variable that sets whether the server is on above the file
    /// (`PERSONAL_LEDGER_AI_ASSISTANTS__ENABLED`), or `None` when a write of the switch applies.
    fn enabled_override(&self) -> Option<String>;
}

/// The Client's clipboard: Add assistant's one way to hand the token on besides the screen.
pub trait Clipboard {
    fn copy(&self, text: &str);
}

/// Every port the page and its Dialogs reach, shared, with the Clock that dates an Assistant's
/// Added and the server's port. Single-threaded, as both Clients' UI threads are.
#[derive(Clone)]
pub struct AssistantPorts {
    pub file: Rc<dyn AssistantsFile>,
    pub mint: Rc<dyn TokenMint>,
    pub server: Rc<dyn AssistantServer>,
    /// The domains with Assistant Tools, in the tool list's order (ADR-0071): fixed at start-up,
    /// from [`AssistantDomain::of_tools`] over the bound tool list.
    pub domains: Rc<[AssistantDomain]>,
    /// The device tools this Client serves, fixed at start-up (ADR-0079): with no `logs` among
    /// them the page shows no Log access and takes no event that sets it.
    pub device: DeviceOffering,
    pub switch: Rc<dyn ServerSwitch>,
    pub clipboard: Rc<dyn Clipboard>,
    pub clock: Clock,
    /// The port the server binds: `[AI-Assistants] port` as start-up read it, until Change port
    /// sets another. Shared by every clone, so the page, its Dialogs and the address Add and
    /// Rotate token show after a change all read the new one.
    pub port: Rc<Cell<u16>>,
}

/// What Settings › Permissions reads and writes (ADR-0076): the Open Ledger's Assistant
/// Permissions, and of the device only its Assistants' names and the domains with Assistant Tools,
/// so a Permission is set on exactly the domains the server serves.
#[derive(Clone)]
pub struct PermissionsPorts {
    pub permissions: Rc<RefCell<dyn AssistantPermissions>>,
    /// Read for the names of the device's Assistants, never written.
    pub file: Rc<dyn AssistantsFile>,
    pub domains: Rc<[AssistantDomain]>,
    /// The device tools this Client serves, as [`AssistantPorts::device`].
    pub device: DeviceOffering,
    /// The Open Ledger's file name, as Remove from this Ledger names it; `None` for a Ledger with
    /// no file, which is called "this Ledger".
    pub ledger: Option<String>,
}

/// The device tools a Client serves, derived once from its device toolbox (ADR-0079): what the
/// page and the Permissions page ask, so neither scans domain names. It holds no toolbox, so no
/// Presenter can reach one that runs tools.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeviceOffering {
    domains: Arc<[String]>,
}

impl DeviceOffering {
    /// The offering of `device`'s tools, each domain once in its list's order; none without a
    /// toolbox.
    pub fn of(device: Option<&dyn DeviceToolbox>) -> Self {
        Self::serving(
            device
                .map(|device| AssistantDomain::of_tools(&device.tools()))
                .unwrap_or_default()
                .into_iter()
                .map(|domain| domain.key),
        )
    }

    pub(crate) fn serving(domains: impl IntoIterator<Item = String>) -> Self {
        Self {
            domains: domains.into_iter().collect(),
        }
    }

    /// Whether the log's domain is served, so Log Access means something on this Client.
    pub fn serves_log(&self) -> bool {
        self.domains
            .iter()
            .any(|domain| domain == lib_viper::assistant::LOG_DOMAIN)
    }
}

impl PermissionsPorts {
    /// The Permissions page's ports over the AI assistants page's `device` ports and the Open
    /// Ledger's `permissions`, its file named `ledger`.
    pub fn over(
        device: &AssistantPorts,
        permissions: Rc<RefCell<dyn AssistantPermissions>>,
        ledger: Option<String>,
    ) -> Self {
        Self {
            permissions,
            file: Rc::clone(&device.file),
            domains: Rc::clone(&device.domains),
            device: device.device.clone(),
            ledger,
        }
    }

    /// The Open Ledger's name as the page and its Dialogs say it: its file name, or "this Ledger"
    /// with none.
    pub fn ledger_name(&self) -> String {
        self.ledger
            .clone()
            .unwrap_or_else(msg::assistant_permissions_this_ledger)
    }
}

/// What Remove from this Ledger did, handed to the Permissions page as it closes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PermissionsOutcome {
    /// The Assistant named `name` lost its Permission on this Ledger.
    Removed { name: String },
}

/// Navigation out of the Permissions page's Presenter, implemented by each Client.
pub trait PermissionsRouter: Notify {
    /// Builds Remove from this Ledger's Presenter on the Assistant named `name` and hosts its
    /// View. Returns whether it opened: a name with no Permission has nothing to remove.
    fn open_remove(&mut self, name: &str) -> bool;
}

/// An AI assistants Dialog, as the page asks the Router to open it. An Assistant is named, its
/// identity (ADR-0076).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssistantsDialog {
    /// Add assistant, its token step naming the Open Ledger `ledger` (its file name, or `this
    /// Ledger`), `None` with none open (16y).
    AddAssistant {
        ledger: Option<String>,
    },
    RevokeAssistant(String),
    RotateToken(String),
    /// Change port: the port the server binds.
    ChangePort,
}

/// What a Dialog did to an Assistant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssistantChange {
    Added,
    Revoked,
    /// Its token was rotated: only the kept hash changed.
    Rotated,
}

/// What a confirmed Dialog did, handed to the page when the Dialog closes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssistantsOutcome {
    /// Add, Revoke assistant or Rotate token, on the Assistant named `name`.
    Assistant {
        change: AssistantChange,
        name: String,
    },
    /// Change port wrote `port`, and `moved` the server there when it was on.
    PortChanged { port: u16, moved: bool },
}

/// Navigation out of the page's Presenter, implemented by each Client and lent to each `handle`
/// call. A Toast or status-line message goes to the Shell through [`Notify`] (ADR-0048).
pub trait AssistantsRouter: Notify {
    /// Builds `dialog`'s Presenter and hosts its View. Returns whether it opened: a Dialog on an
    /// Assistant revoked since it was asked for has no Presenter to build.
    fn open_dialog(&mut self, dialog: AssistantsDialog) -> bool;
}

#[cfg(test)]
mod tests {
    use lib_viper::assistant::ToolAnnotations;
    use serde_json::Value;

    use super::*;

    fn tool(name: &'static str, domain: &'static str, access: ToolAccess) -> ToolDescriptor {
        ToolDescriptor {
            name,
            description: "",
            domain,
            access,
            input_schema: Value::Null,
            output_schema: Value::Null,
            annotations: ToolAnnotations::READ,
        }
    }

    #[test]
    fn the_domains_are_the_tool_lists_in_order_writing_when_any_tool_writes() {
        let tools = [
            tool("ledger_overview", "accounts", ToolAccess::Read),
            tool("list_tags", "tags", ToolAccess::Read),
            tool("list_accounts", "accounts", ToolAccess::Read),
            tool("add_tag", "tags", ToolAccess::Write),
        ];

        let domain = |key: &str, writes| AssistantDomain {
            key: key.into(),
            writes,
        };
        assert_eq!(
            AssistantDomain::of_tools(&tools),
            [domain("accounts", false), domain("tags", true)]
        );
    }

    struct Device(Vec<ToolDescriptor>);

    impl DeviceToolbox for Device {
        fn tools(&self) -> Arc<[ToolDescriptor]> {
            self.0.clone().into()
        }

        fn call(&self, _name: &str, _arguments: Value) -> ToolCall {
            unreachable!("the offering never runs a tool")
        }
    }

    #[test]
    fn the_offering_lists_each_device_domain_once_in_order_and_none_without_a_toolbox() {
        let device = Device(vec![
            tool("read_more", "other", ToolAccess::Read),
            tool("read_log", "logs", ToolAccess::Read),
            tool("read_again", "other", ToolAccess::Read),
        ]);

        assert_eq!(
            DeviceOffering::of(Some(&device)),
            DeviceOffering::serving(["other".to_owned(), "logs".to_owned()])
        );
        assert_eq!(DeviceOffering::of(None), DeviceOffering::default());
    }

    #[test]
    fn the_log_is_served_only_with_the_logs_domain() {
        let with = Device(vec![tool("read_log", "logs", ToolAccess::Read)]);
        let without = Device(vec![tool("read_x", "other", ToolAccess::Read)]);

        assert!(DeviceOffering::of(Some(&with)).serves_log());
        assert!(!DeviceOffering::of(Some(&without)).serves_log());
        assert!(!DeviceOffering::of(None).serves_log());
    }
}
