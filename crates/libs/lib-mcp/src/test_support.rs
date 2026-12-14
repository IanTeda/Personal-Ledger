//! The fakes `lib-mcp`'s unit tests share.

use std::path::Path;
use std::sync::Arc;

use lib_viper::assistant::{
    AssistantToolbox, DeviceToolbox, ToolAccess, ToolAnnotations, ToolCall, ToolDescriptor,
    ToolFailure,
};
use serde_json::{Value, json};

/// A tool named `name` in `domain`, reading or writing by `access`, with empty schemas.
pub(crate) fn descriptor(
    name: &'static str,
    domain: &'static str,
    access: ToolAccess,
) -> ToolDescriptor {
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

/// The Ledger's tools: two domains, one with a write tool, every call an unknown tool.
pub(crate) struct LedgerTools;

impl AssistantToolbox for LedgerTools {
    fn tools(&self) -> Arc<[ToolDescriptor]> {
        Arc::new([
            descriptor("list_tags", "tags", ToolAccess::Read),
            descriptor("add_tag", "tags", ToolAccess::Write),
            descriptor("list_payees", "payees", ToolAccess::Read),
        ])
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

/// The device's tools, by default its log tool, every call an unknown tool.
pub(crate) struct DeviceTools(pub(crate) Vec<ToolDescriptor>);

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
