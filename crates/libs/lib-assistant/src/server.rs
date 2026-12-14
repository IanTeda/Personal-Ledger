//! What the MCP server is told and reports through the [`crate::AssistantServer`] port (ADR-0068,
//! ADR-0071): its status, the Assistants it serves, and the Message an Assistant's model reads for
//! a tool call that didn't answer.

use lib_viper::assistant::{LOG_DOMAIN, ToolDescriptor, ToolFailure};

use crate::entity::TokenHash;
use crate::msg;

/// Whether the MCP server is serving (ADR-0068). A configuration file failing its ownership check
/// isn't here: the server is never started then, and the page shows that state itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerStatus {
    /// Switched off, or never started.
    Off,
    /// Serving `127.0.0.1:<port>`.
    On { port: u16 },
    /// Switched on but not serving. Nothing retries: switching off and on again does.
    NotRunning(Reason),
}

/// Why a server switched on isn't running.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// Another program has the port, most likely another Personal Ledger Client.
    AddrInUse,
    /// The port couldn't be bound some other way.
    BindFailed,
}

/// One Assistant as the server checks a request against it: the hash its bearer token must have,
/// the name its changes' Toasts and History entries are labelled by as it is now (ADR-0075),
/// which also finds its Assistant Permission in the Open Ledger, and its device settings, which
/// gate the device's tools (ADR-0079). What it may do in a Ledger is not here: the server reads
/// that from the Permission on each request (ADR-0076).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServedAssistant {
    pub name: String,
    pub token_hash: TokenHash,
    pub device: DeviceAccess,
}

/// What an Assistant's device settings let it read of the device, never of a Ledger (ADR-0079).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DeviceAccess {
    /// Its Log Access: whether it may read the device's log.
    pub log_access: bool,
}

impl DeviceAccess {
    /// Whether these settings let the Assistant see the device tool `tool`: one of the log's
    /// (domain `logs`) on its Log Access, and no other.
    pub fn sees(self, tool: &ToolDescriptor) -> bool {
        match tool.domain {
            LOG_DOMAIN => self.log_access,
            _ => false,
        }
    }
}

/// The Message an Assistant named `name` is told when the Open Ledger has no Assistant Permission
/// for it (ADR-0076): its MCP `initialize` instructions and the tool error of any call it makes.
pub fn no_permission_message(name: &str) -> String {
    msg::assistant_no_permission(name)
}

/// The Message an Assistant's model reads for a tool call that ended in `failure`, the text of
/// its MCP tool error. An unknown or withheld tool is a protocol error with no Message, so it
/// never reaches here.
pub fn tool_failure_message(failure: &ToolFailure) -> String {
    match failure {
        ToolFailure::NoLedgerOpen => msg::assistant_tool_no_ledger(),
        ToolFailure::BadArguments(detail) => msg::assistant_tool_bad_arguments(detail),
        ToolFailure::Failed => msg::assistant_tool_failed(),
        ToolFailure::Busy => msg::assistant_tool_busy(),
        // The Interactor's refusal is already its domain's Message (ADR-0072).
        ToolFailure::Refused(message) => message.clone(),
        ToolFailure::NotAnswered => msg::assistant_tool_not_answered(),
        ToolFailure::LedgerChanged => msg::assistant_tool_ledger_changed(),
        ToolFailure::Declined => msg::assistant_tool_declined(),
        ToolFailure::ApprovalExpired => msg::assistant_tool_approval_expired(),
        ToolFailure::CantApprove => msg::assistant_tool_cant_approve(),
        unreachable @ ToolFailure::UnknownTool => {
            debug_assert!(
                false,
                "an unknown tool is a protocol error, not a tool error: {unreachable:?}"
            );
            tracing::error!(
                error = ?unreachable,
                "A tool error's Message was asked for a failure that never has one"
            );
            msg::assistant_tool_failed()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_tool_error_has_its_own_message() {
        lib_locale::init_with_layers("en-US", &[msg::LAYER]);

        assert_eq!(
            tool_failure_message(&ToolFailure::NoLedgerOpen),
            "No Ledger is open in Personal Ledger. Ask the person to open one there, then call \
             the tool again."
        );
        assert_eq!(
            tool_failure_message(&ToolFailure::BadArguments("unknown field `x`".into())),
            "The arguments don't match this tool's input schema: unknown field `x`"
        );
        assert!(tool_failure_message(&ToolFailure::Busy).starts_with("Personal Ledger is busy"));
        assert!(tool_failure_message(&ToolFailure::Failed).contains("couldn't read the Ledger"));
        assert_eq!(
            tool_failure_message(&ToolFailure::Refused("gift already exists".into())),
            "gift already exists"
        );
        assert!(
            tool_failure_message(&ToolFailure::NotAnswered)
                .starts_with("Personal Ledger didn't answer, so the change wasn't made.")
        );
        assert!(
            tool_failure_message(&ToolFailure::LedgerChanged)
                .starts_with("The Ledger this change was for isn't open")
        );
        assert!(
            tool_failure_message(&ToolFailure::Declined)
                .starts_with("The person declined this change")
        );
        assert!(
            tool_failure_message(&ToolFailure::ApprovalExpired)
                .starts_with("This change's approval has expired or was already used")
        );
        assert!(
            tool_failure_message(&ToolFailure::CantApprove).contains("Don't ask"),
            "it names the setting that lets the Assistant write"
        );
    }

    #[test]
    fn log_access_lets_an_assistant_see_the_logs_device_tools_and_no_other() {
        let tool = |domain| ToolDescriptor {
            name: "read_log",
            description: "Reads the log.",
            domain,
            access: lib_viper::assistant::ToolAccess::Read,
            input_schema: serde_json::json!({ "type": "object" }),
            output_schema: serde_json::json!({ "type": "object" }),
            annotations: lib_viper::assistant::ToolAnnotations::READ,
        };
        let on = DeviceAccess { log_access: true };

        assert!(on.sees(&tool("logs")));
        assert!(
            !DeviceAccess::default().sees(&tool("logs")),
            "off by default"
        );
        assert!(
            !on.sees(&tool("tags")),
            "Log Access gates only the log's tools"
        );
    }

    #[test]
    fn an_assistant_with_no_permission_is_told_where_to_set_one() {
        lib_locale::init_with_layers("en-US", &[msg::LAYER]);

        assert_eq!(
            no_permission_message("Claude Code"),
            "This Ledger hasn't given Claude Code access. Set it in Personal Ledger's Settings › \
             Permissions."
        );
    }
}
