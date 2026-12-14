//! The served tool set: the Ledger's [`AssistantToolbox`] and the device's [`DeviceToolbox`] as one
//! list, built once when the server is (ADR-0071, ADR-0079). It answers the handler's two
//! questions, which tools a caller sees and which toolbox answers a name, so the gating and the
//! routing live in one place however many toolboxes the server comes to hold.
//!
//! A caller sees the Ledger's tools first, as the Open Ledger's Permission allows, then the
//! device's, as its device settings allow, whatever the Permission says. A tool name is in at most
//! one toolbox: both lists are fixed at compile time, so building the set refuses a clash.

use std::path::PathBuf;
use std::sync::Arc;

use lib_assistant::{AssistantPermission, DeviceAccess};
use lib_viper::assistant::{AssistantToolbox, DeviceToolbox, ToolDescriptor, ToolFailure};

/// What the calling Assistant may do on this request, as the Open Ledger's Permission says.
pub(crate) enum Grant {
    /// No Ledger is open, so there is no Permission to read: every tool is listed, and a call
    /// answers that no Ledger is open.
    NoLedger,
    /// The Open Ledger's Permission for the Assistant, read for this request.
    Permitted(PathBuf, AssistantPermission),
    /// The Open Ledger gives the Assistant no Permission: no tool, and the Message on every call.
    Denied,
    /// The Permission couldn't be read: no tool, and the failure on every call.
    Unread(ToolFailure),
}

impl Grant {
    /// Whether this grant lets its Assistant see the Ledger tool `tool`: every one with no Ledger
    /// open; with a Permission, a read tool of a domain at Read or Read & write and a write tool
    /// only at Read & write; none without one.
    pub(crate) fn sees(&self, tool: &ToolDescriptor) -> bool {
        match self {
            Self::NoLedger => true,
            Self::Permitted(_, permission) => {
                permission.levels.get(tool.domain).allows(tool.access)
            }
            Self::Denied | Self::Unread(_) => false,
        }
    }
}

/// Which toolbox answers a tool name.
pub(crate) enum Route<'a> {
    /// One of the Ledger's tools, gated by the Open Ledger's Permission.
    Ledger(&'a ToolDescriptor),
    /// One of the device's tools the caller's device settings let it see, and its toolbox.
    Device(&'a ToolDescriptor, &'a Arc<dyn DeviceToolbox>),
    /// One of the device's tools the caller's device settings withhold: answered as an unknown
    /// tool, with no Ledger read.
    Withheld,
    /// No toolbox has it.
    Unknown,
}

/// The Ledger's toolbox and the device's, each with its tools listed once.
#[derive(Clone)]
pub(crate) struct ServedTools {
    ledger: Arc<dyn AssistantToolbox>,
    ledger_tools: Arc<[ToolDescriptor]>,
    device: Option<Device>,
}

/// The device's toolbox and its tools as listed when the set was built.
#[derive(Clone)]
struct Device {
    toolbox: Arc<dyn DeviceToolbox>,
    tools: Arc<[ToolDescriptor]>,
}

impl ServedTools {
    /// The set over `ledger` and the `device` toolbox, none on a Client that offers none.
    ///
    /// # Panics
    ///
    /// When a tool name is in both toolboxes: a device tool would otherwise hide the Ledger's.
    #[expect(
        clippy::panic,
        reason = "both tool lists are fixed at compile time, so a clash is a programming error"
    )]
    pub(crate) fn new(
        ledger: Arc<dyn AssistantToolbox>,
        device: Option<Arc<dyn DeviceToolbox>>,
    ) -> Self {
        let ledger_tools = ledger.tools();
        let device = device.map(|toolbox| Device {
            tools: toolbox.tools(),
            toolbox,
        });
        if let Some(Device {
            tools: device_tools,
            ..
        }) = &device
            && let Some(clash) = device_tools
                .iter()
                .find(|tool| ledger_tools.iter().any(|other| other.name == tool.name))
        {
            panic!(
                "the tool `{}` is in both the Ledger's toolbox and the device's: each tool name \
                 must be in one toolbox",
                clash.name
            );
        }
        Self {
            ledger,
            ledger_tools,
            device,
        }
    }

    /// The Ledger's toolbox, which runs a [`Route::Ledger`] tool.
    pub(crate) fn ledger(&self) -> &Arc<dyn AssistantToolbox> {
        &self.ledger
    }

    /// The tools a caller with `grant` and device settings `device` sees: the Ledger's first, in
    /// their toolbox's order, then the device's, in theirs.
    pub(crate) fn visible(&self, grant: &Grant, device: DeviceAccess) -> Vec<&ToolDescriptor> {
        self.ledger_tools
            .iter()
            .filter(|tool| grant.sees(tool))
            .chain(self.device_tools().filter(|tool| device.sees(tool)))
            .collect()
    }

    /// Which toolbox answers `name` for a caller with device settings `device`. A Ledger tool's
    /// Permission is read only once it is routed, so a device call reads no Ledger.
    pub(crate) fn route(&self, name: &str, device: DeviceAccess) -> Route<'_> {
        if let Some(Device { toolbox, tools }) = &self.device
            && let Some(tool) = tools.iter().find(|tool| tool.name == name)
        {
            return if device.sees(tool) {
                Route::Device(tool, toolbox)
            } else {
                Route::Withheld
            };
        }
        self.ledger_tools
            .iter()
            .find(|tool| tool.name == name)
            .map_or(Route::Unknown, Route::Ledger)
    }

    fn device_tools(&self) -> impl Iterator<Item = &ToolDescriptor> {
        self.device.iter().flat_map(|device| device.tools.iter())
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use lib_assistant::Access;
    use lib_viper::assistant::{ToolAccess, ToolAnnotations, ToolCall};
    use serde_json::{Value, json};

    use super::*;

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

    /// Two Ledger domains, one with a write tool.
    struct LedgerTools(Vec<ToolDescriptor>);

    impl Default for LedgerTools {
        fn default() -> Self {
            Self(vec![
                descriptor("list_tags", "tags", ToolAccess::Read),
                descriptor("add_tag", "tags", ToolAccess::Write),
                descriptor("list_payees", "payees", ToolAccess::Read),
            ])
        }
    }

    impl AssistantToolbox for LedgerTools {
        fn tools(&self) -> Arc<[ToolDescriptor]> {
            self.0.clone().into()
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

    /// The device's log tool.
    struct DeviceTools(Vec<ToolDescriptor>);

    impl Default for DeviceTools {
        fn default() -> Self {
            Self(vec![descriptor("read_log", "logs", ToolAccess::Read)])
        }
    }

    impl DeviceToolbox for DeviceTools {
        fn tools(&self) -> Arc<[ToolDescriptor]> {
            self.0.clone().into()
        }

        fn call(&self, _name: &str, _arguments: Value) -> ToolCall {
            ToolCall::new(async { Err(ToolFailure::UnknownTool) })
        }
    }

    fn served() -> ServedTools {
        ServedTools::new(
            Arc::new(LedgerTools::default()),
            Some(Arc::new(DeviceTools::default())),
        )
    }

    const LOG_ON: DeviceAccess = DeviceAccess { log_access: true };
    const LOG_OFF: DeviceAccess = DeviceAccess { log_access: false };

    fn permitted(levels: &[(&str, Access)]) -> Grant {
        let mut permission = AssistantPermission::new("Claude");
        permission.levels = levels.iter().copied().collect();
        Grant::Permitted(PathBuf::from("ledger.plg"), permission)
    }

    fn names(tools: &[&ToolDescriptor]) -> Vec<&'static str> {
        tools.iter().map(|tool| tool.name).collect()
    }

    #[test]
    fn with_no_ledger_open_every_ledger_tool_is_seen_then_the_log_on_log_access() {
        let served = served();
        assert_eq!(
            names(&served.visible(&Grant::NoLedger, LOG_ON)),
            ["list_tags", "add_tag", "list_payees", "read_log"]
        );
        assert_eq!(
            names(&served.visible(&Grant::NoLedger, LOG_OFF)),
            ["list_tags", "add_tag", "list_payees"]
        );
    }

    #[test]
    fn a_read_only_permission_sees_its_domains_read_tools() {
        let served = served();
        let grant = permitted(&[("tags", Access::Read)]);
        assert_eq!(
            names(&served.visible(&grant, LOG_ON)),
            ["list_tags", "read_log"]
        );
        assert_eq!(names(&served.visible(&grant, LOG_OFF)), ["list_tags"]);
    }

    #[test]
    fn a_read_and_write_permission_sees_its_domains_write_tools_too() {
        let served = served();
        let grant = permitted(&[("tags", Access::ReadWrite), ("payees", Access::Read)]);
        assert_eq!(
            names(&served.visible(&grant, LOG_ON)),
            ["list_tags", "add_tag", "list_payees", "read_log"]
        );
        assert_eq!(
            names(&served.visible(&grant, LOG_OFF)),
            ["list_tags", "add_tag", "list_payees"]
        );
    }

    #[test]
    fn denied_or_unread_sees_no_ledger_tool_but_still_the_log_on_log_access() {
        let served = served();
        for grant in [Grant::Denied, Grant::Unread(ToolFailure::Failed)] {
            assert_eq!(names(&served.visible(&grant, LOG_ON)), ["read_log"]);
            assert!(served.visible(&grant, LOG_OFF).is_empty());
        }
    }

    #[test]
    fn with_no_device_toolbox_only_the_ledgers_tools_are_seen() {
        let served = ServedTools::new(Arc::new(LedgerTools::default()), None);
        assert_eq!(
            names(&served.visible(&Grant::NoLedger, LOG_ON)),
            ["list_tags", "add_tag", "list_payees"]
        );
    }

    #[test]
    fn a_ledger_name_routes_to_the_ledgers_toolbox() {
        let served = served();
        assert!(matches!(
            served.route("add_tag", LOG_OFF),
            Route::Ledger(tool) if tool.name == "add_tag"
        ));
    }

    #[test]
    fn a_device_name_routes_to_the_device_toolbox_on_log_access_and_is_withheld_off_it() {
        let served = served();
        assert!(matches!(
            served.route("read_log", LOG_ON),
            Route::Device(tool, _) if tool.name == "read_log"
        ));
        assert!(matches!(served.route("read_log", LOG_OFF), Route::Withheld));
    }

    #[test]
    fn an_unknown_name_routes_nowhere() {
        let served = served();
        assert!(matches!(
            served.route("drop_ledger", LOG_ON),
            Route::Unknown
        ));
    }

    #[test]
    #[should_panic(expected = "the tool `list_tags` is in both")]
    fn a_name_in_both_toolboxes_is_refused() {
        ServedTools::new(
            Arc::new(LedgerTools::default()),
            Some(Arc::new(DeviceTools(vec![descriptor(
                "list_tags",
                "logs",
                ToolAccess::Read,
            )]))),
        );
    }
}
