//! The served tool set: the Ledger's [`AssistantToolbox`] and the device's [`DeviceToolbox`] as one
//! list, built once when the server is (ADR-0071, ADR-0079). It is the one gate: given the whole
//! caller, it decides which tools are listed and what a call runs, reading the Open Ledger's
//! Assistant Permission itself (ADR-0076), so the handler only runs the decision.
//!
//! A caller sees the Ledger's tools first, as the Open Ledger's Permission allows, then the
//! device's, as its device settings allow, whatever the Permission says. A tool name is in at most
//! one toolbox: both lists are fixed at compile time, so building the set refuses a clash.
//!
//! The order a call is decided in is load-bearing. A device tool is decided first and reads no
//! Permission, so a device call reads no Ledger. A Permission that is Denied or Unread is answered
//! before a name is found unknown (#1982), and a tool withheld from the caller is answered exactly
//! as one that doesn't exist (ADR-0071).

use std::path::PathBuf;
use std::sync::{Arc, PoisonError, RwLock};

use lib_assistant::{Approval, AssistantPermission, PermissionReader, no_permission_message};
use lib_viper::assistant::{
    AssistantToolbox, DeviceToolbox, ToolAccess, ToolDescriptor, ToolFailure,
};

use crate::auth::Caller;

/// What the calling Assistant may do on this request, as the Open Ledger's Permission says.
enum Grant {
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
    fn sees(&self, tool: &ToolDescriptor) -> bool {
        match self {
            Self::NoLedger => true,
            Self::Permitted(_, permission) => {
                permission.levels.get(tool.domain).allows(tool.access)
            }
            Self::Denied | Self::Unread(_) => false,
        }
    }
}

/// What a call to a tool name runs, decided for its caller.
pub(crate) enum Decision<'a> {
    /// A device tool the caller's device settings let it see, run on the device's toolbox.
    Device {
        tool: &'a ToolDescriptor,
        toolbox: &'a Arc<dyn DeviceToolbox>,
    },
    /// A Ledger read tool, run on a snapshot of the Ledger file at `ledger`.
    Read {
        tool: &'a ToolDescriptor,
        ledger: PathBuf,
    },
    /// A Ledger write tool on the Ledger file at `ledger`, approved first as `approve` says.
    Write {
        tool: &'a ToolDescriptor,
        ledger: PathBuf,
        approve: Approval,
    },
    /// No tool runs, and the caller is told why.
    Refuse(Refusal),
    /// No tool the caller may use has the name: answered as one that doesn't exist (ADR-0071).
    Unknown,
}

/// Why a call is refused.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// The Open Ledger gives the caller no Permission; the handler words it with the caller's name.
    NoPermission,
    /// The call fails as this: no Ledger open, or a Permission that couldn't be read.
    Failed(ToolFailure),
}

/// The Ledger's toolbox and the device's, each with its tools listed once, the Permissions they
/// are gated by and the Ledger the Client has open.
#[derive(Clone)]
pub(crate) struct ServedTools {
    ledger_toolbox: Arc<dyn AssistantToolbox>,
    ledger_tools: Arc<[ToolDescriptor]>,
    device: Option<Device>,
    permissions: Arc<dyn PermissionReader>,
    ledger_slot: Arc<RwLock<Option<PathBuf>>>,
}

/// The device's toolbox and its tools as listed when the set was built.
#[derive(Clone)]
struct Device {
    toolbox: Arc<dyn DeviceToolbox>,
    tools: Arc<[ToolDescriptor]>,
}

impl Decision<'_> {
    /// The tool a call runs, none when it is refused or unknown.
    pub(crate) fn tool(&self) -> Option<&ToolDescriptor> {
        match self {
            Self::Device { tool, .. } | Self::Read { tool, .. } | Self::Write { tool, .. } => {
                Some(tool)
            }
            Self::Refuse(_) | Self::Unknown => None,
        }
    }
}

impl ServedTools {
    /// The set over `ledger` and the `device` toolbox, none on a Client that offers none, each
    /// request's Permission read through `permissions` from the open Ledger, none while no Ledger is
    /// open.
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
        permissions: Arc<dyn PermissionReader>,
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
            ledger_toolbox: ledger,
            ledger_tools,
            device,
            permissions,
            ledger_slot: Arc::default(),
        }
    }

    /// The Ledger's toolbox, which runs a [`Decision::Read`] or [`Decision::Write`] tool.
    pub(crate) fn ledger_toolbox(&self) -> &Arc<dyn AssistantToolbox> {
        &self.ledger_toolbox
    }

    /// The tools `caller` sees: the Ledger's first, in their toolbox's order, then the device's, in
    /// theirs. The Permission is read only when there is a Ledger tool to gate.
    pub(crate) async fn visible(&self, caller: &Caller) -> Vec<&ToolDescriptor> {
        let ledger_tools: Vec<&ToolDescriptor> = if self.ledger_tools.is_empty() {
            Vec::new()
        } else {
            let grant = self.grant(caller).await;
            self.ledger_tools
                .iter()
                .filter(|tool| grant.sees(tool))
                .collect()
        };
        ledger_tools
            .into_iter()
            .chain(self.device_tools().filter(|tool| caller.device.sees(tool)))
            .collect()
    }

    /// What a call by `caller` to the tool `name` runs. A device tool the caller sees is decided
    /// before the Permission is read, so a device call reads no Ledger. A device tool it doesn't
    /// see goes on as a name no toolbox has, so a Permission that is Denied or Unread is answered
    /// for it as for any name before it is found unknown (#1982).
    pub(crate) async fn decide(&self, caller: &Caller, name: &str) -> Decision<'_> {
        if let Some(Device { toolbox, tools }) = &self.device
            && let Some(tool) = tools.iter().find(|tool| tool.name == name)
            && caller.device.sees(tool)
        {
            return Decision::Device { tool, toolbox };
        }
        let found = self.ledger_tools.iter().find(|tool| tool.name == name);
        let grant = self.grant(caller).await;
        let tool = found.filter(|tool| grant.sees(tool));
        let (ledger, permission) = match grant {
            Grant::Denied => return Decision::Refuse(Refusal::NoPermission),
            Grant::Unread(failure) => return Decision::Refuse(Refusal::Failed(failure)),
            Grant::NoLedger => {
                return if tool.is_some() {
                    Decision::Refuse(Refusal::Failed(ToolFailure::NoLedgerOpen))
                } else {
                    Decision::Unknown
                };
            }
            Grant::Permitted(ledger, permission) => (ledger, permission),
        };
        let Some(tool) = tool else {
            return Decision::Unknown;
        };
        match tool.access {
            ToolAccess::Read => Decision::Read { tool, ledger },
            ToolAccess::Write => Decision::Write {
                tool,
                ledger,
                approve: permission.approve,
            },
        }
    }

    /// The `initialize` instructions for `caller`: why it sees no Ledger tool when the Open
    /// Ledger gives it no Permission, so its host can tell the person rather than show an empty
    /// tool list (ADR-0076); none otherwise.
    pub(crate) async fn instructions(&self, caller: &Caller) -> Option<String> {
        match self.grant(caller).await {
            Grant::Denied => Some(no_permission_message(&caller.name)),
            Grant::NoLedger | Grant::Permitted(..) | Grant::Unread(_) => None,
        }
    }

    /// Notes the Ledger the Client has open, none on a close.
    pub(crate) fn set_ledger(&self, ledger: Option<PathBuf>) {
        *self
            .ledger_slot
            .write()
            .unwrap_or_else(PoisonError::into_inner) = ledger;
    }

    /// What `caller` may do on this request: the Open Ledger's Permission for its name, read now,
    /// so a change the Permissions page made applies from the next request.
    async fn grant(&self, caller: &Caller) -> Grant {
        let ledger = self
            .ledger_slot
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let Some(ledger) = ledger else {
            return Grant::NoLedger;
        };
        match self.permissions.permission(&caller.name, &ledger).await {
            Ok(Some(permission)) => Grant::Permitted(ledger, permission),
            Ok(None) => {
                tracing::debug!("The Open Ledger gives an Assistant no Permission");
                Grant::Denied
            }
            Err(failure) => Grant::Unread(failure),
        }
    }

    fn device_tools(&self) -> impl Iterator<Item = &ToolDescriptor> {
        self.device.iter().flat_map(|device| device.tools.iter())
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Mutex;

    use lib_assistant::{Access, DeviceAccess};
    use lib_viper::assistant::ToolCall;

    use super::*;
    use crate::test_support::{DeviceTools, LedgerTools, descriptor};

    const LOG_ON: DeviceAccess = DeviceAccess { log_access: true };
    const LOG_OFF: DeviceAccess = DeviceAccess { log_access: false };

    /// A Permission reader answering every read with one answer, counting the reads.
    struct Permissions {
        answer: Result<Option<AssistantPermission>, ToolFailure>,
        reads: Mutex<usize>,
    }

    impl Permissions {
        fn answering(answer: Result<Option<AssistantPermission>, ToolFailure>) -> Arc<Self> {
            Arc::new(Self {
                answer,
                reads: Mutex::new(0),
            })
        }

        fn reads(&self) -> usize {
            *self.reads.lock().unwrap_or_else(PoisonError::into_inner)
        }
    }

    impl PermissionReader for Permissions {
        fn permission(&self, _name: &str, _ledger: &Path) -> ToolCall<Option<AssistantPermission>> {
            *self.reads.lock().unwrap_or_else(PoisonError::into_inner) += 1;
            let answer = self.answer.clone();
            ToolCall::new(async move { answer })
        }
    }

    fn permission(levels: &[(&str, Access)], approve: Approval) -> AssistantPermission {
        let mut permission = AssistantPermission::new("Claude");
        permission.levels = levels.iter().copied().collect();
        permission.approve = approve;
        permission
    }

    /// The set with the device's log tool over `permissions`, with the Ledger `ledger.plg` open.
    fn served(permissions: &Arc<Permissions>) -> ServedTools {
        let served = ServedTools::new(
            Arc::new(LedgerTools),
            Some(Arc::new(DeviceTools::default())),
            Arc::clone(permissions) as Arc<dyn PermissionReader>,
        );
        served.set_ledger(Some(PathBuf::from("ledger.plg")));
        served
    }

    fn closed(permissions: &Arc<Permissions>) -> ServedTools {
        let served = served(permissions);
        served.set_ledger(None);
        served
    }

    fn permitted(levels: &[(&str, Access)]) -> Arc<Permissions> {
        Permissions::answering(Ok(Some(permission(levels, Approval::Ask))))
    }

    fn denied() -> Arc<Permissions> {
        Permissions::answering(Ok(None))
    }

    fn unread() -> Arc<Permissions> {
        Permissions::answering(Err(ToolFailure::Failed))
    }

    fn caller(device: DeviceAccess) -> Caller {
        Caller::named("Claude", device)
    }

    fn names(tools: &[&ToolDescriptor]) -> Vec<&'static str> {
        tools.iter().map(|tool| tool.name).collect()
    }

    /// The decision's shape, with its tool's name, for an assertion.
    fn shape(decision: Decision<'_>) -> String {
        match decision {
            Decision::Device { tool, .. } => format!("device {}", tool.name),
            Decision::Read { tool, ledger } => {
                format!("read {} on {}", tool.name, ledger.display())
            }
            Decision::Write {
                tool,
                ledger,
                approve,
            } => format!("write {} on {} {approve:?}", tool.name, ledger.display()),
            Decision::Refuse(refusal) => format!("refuse {refusal:?}"),
            Decision::Unknown => "unknown".to_owned(),
        }
    }

    #[tokio::test]
    async fn with_no_ledger_open_every_ledger_tool_is_seen_then_the_log_on_log_access() {
        let permissions = denied();
        let served = closed(&permissions);
        assert_eq!(
            names(&served.visible(&caller(LOG_ON)).await),
            ["list_tags", "add_tag", "list_payees", "read_log"]
        );
        assert_eq!(
            names(&served.visible(&caller(LOG_OFF)).await),
            ["list_tags", "add_tag", "list_payees"]
        );
        assert_eq!(permissions.reads(), 0);
    }

    #[tokio::test]
    async fn a_read_only_permission_sees_its_domains_read_tools() {
        let served = served(&permitted(&[("tags", Access::Read)]));
        assert_eq!(
            names(&served.visible(&caller(LOG_ON)).await),
            ["list_tags", "read_log"]
        );
        assert_eq!(
            names(&served.visible(&caller(LOG_OFF)).await),
            ["list_tags"]
        );
    }

    #[tokio::test]
    async fn a_read_and_write_permission_sees_its_domains_write_tools_too() {
        let served = served(&permitted(&[
            ("tags", Access::ReadWrite),
            ("payees", Access::Read),
        ]));
        assert_eq!(
            names(&served.visible(&caller(LOG_ON)).await),
            ["list_tags", "add_tag", "list_payees", "read_log"]
        );
        assert_eq!(
            names(&served.visible(&caller(LOG_OFF)).await),
            ["list_tags", "add_tag", "list_payees"]
        );
    }

    #[tokio::test]
    async fn denied_or_unread_sees_no_ledger_tool_but_still_the_log_on_log_access() {
        for permissions in [denied(), unread()] {
            let served = served(&permissions);
            assert_eq!(names(&served.visible(&caller(LOG_ON)).await), ["read_log"]);
            assert!(served.visible(&caller(LOG_OFF)).await.is_empty());
        }
    }

    #[tokio::test]
    async fn with_no_device_toolbox_only_the_ledgers_tools_are_seen() {
        let served = ServedTools::new(Arc::new(LedgerTools), None, denied());
        assert_eq!(
            names(&served.visible(&caller(LOG_ON)).await),
            ["list_tags", "add_tag", "list_payees"]
        );
    }

    #[tokio::test]
    async fn a_device_call_reads_no_permission() {
        let permissions = denied();
        let served = served(&permissions);
        assert_eq!(
            shape(served.decide(&caller(LOG_ON), "read_log").await),
            "device read_log"
        );
        assert_eq!(permissions.reads(), 0);
    }

    #[tokio::test]
    async fn a_withheld_device_tool_is_unknown_whatever_the_permission() {
        let served = served(&permitted(&[("tags", Access::ReadWrite)]));
        assert_eq!(
            shape(served.decide(&caller(LOG_OFF), "read_log").await),
            "unknown"
        );
        let served = closed(&denied());
        assert_eq!(
            shape(served.decide(&caller(LOG_OFF), "read_log").await),
            "unknown"
        );
    }

    #[tokio::test]
    async fn denied_is_answered_before_unknown() {
        let served = served(&denied());
        for name in ["list_tags", "drop_ledger", "read_log"] {
            assert_eq!(
                shape(served.decide(&caller(LOG_OFF), name).await),
                "refuse NoPermission"
            );
        }
    }

    #[tokio::test]
    async fn unread_is_answered_before_unknown() {
        let served = served(&unread());
        for name in ["list_tags", "drop_ledger", "read_log"] {
            assert_eq!(
                shape(served.decide(&caller(LOG_OFF), name).await),
                "refuse Failed(Failed)"
            );
        }
    }

    #[tokio::test]
    async fn with_no_ledger_open_a_read_and_a_write_are_refused_and_an_unknown_name_is_unknown() {
        let served = closed(&denied());
        for name in ["list_tags", "add_tag"] {
            assert_eq!(
                shape(served.decide(&caller(LOG_ON), name).await),
                "refuse Failed(NoLedgerOpen)"
            );
        }
        assert_eq!(
            shape(served.decide(&caller(LOG_ON), "drop_ledger").await),
            "unknown"
        );
    }

    #[tokio::test]
    async fn a_ledger_tool_the_grant_does_not_see_is_unknown() {
        let served = served(&permitted(&[("tags", Access::Read)]));
        for name in ["add_tag", "list_payees", "drop_ledger"] {
            assert_eq!(shape(served.decide(&caller(LOG_ON), name).await), "unknown");
        }
    }

    #[tokio::test]
    async fn a_seen_ledger_tool_runs_as_a_read_or_a_write_on_the_open_ledger() {
        let served = served(&Permissions::answering(Ok(Some(permission(
            &[("tags", Access::ReadWrite)],
            Approval::Auto,
        )))));
        assert_eq!(
            shape(served.decide(&caller(LOG_OFF), "list_tags").await),
            "read list_tags on ledger.plg"
        );
        assert_eq!(
            shape(served.decide(&caller(LOG_OFF), "add_tag").await),
            "write add_tag on ledger.plg Auto"
        );
    }

    #[tokio::test]
    async fn only_a_denied_caller_is_given_instructions() {
        assert!(
            served(&denied())
                .instructions(&caller(LOG_ON))
                .await
                .is_some()
        );
        assert!(
            closed(&denied())
                .instructions(&caller(LOG_ON))
                .await
                .is_none()
        );
        assert!(
            served(&permitted(&[]))
                .instructions(&caller(LOG_ON))
                .await
                .is_none()
        );
    }

    #[test]
    #[should_panic(expected = "the tool `list_tags` is in both")]
    fn a_name_in_both_toolboxes_is_refused() {
        ServedTools::new(
            Arc::new(LedgerTools),
            Some(Arc::new(DeviceTools(vec![descriptor(
                "list_tags",
                "logs",
                ToolAccess::Read,
            )]))),
            denied(),
        );
    }
}
