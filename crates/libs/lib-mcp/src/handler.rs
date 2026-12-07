//! The MCP tools an Assistant is shown and calls (ADR-0071): `tools/list` and `tools/call` over the
//! [`AssistantToolbox`], each filtered by the calling Assistant's access per domain (ADR-0070).
//! A tool it can't see is answered exactly as one that doesn't exist, a `-32602` protocol error;
//! every other failure is a tool error whose text is a `lib-assistant` Message, so the model can
//! correct its call.

use std::path::PathBuf;
use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

use axum::http::request::Parts;
use lib_assistant::{Access, tool_failure_message};
use lib_viper::assistant::{AssistantToolbox, ToolAccess, ToolDescriptor, ToolFailure};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    JsonObject, ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
    ToolAnnotations,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler};
use serde_json::Value;
use tokio::sync::Semaphore;

use crate::auth::Caller;

/// How many tool calls may load a snapshot at once, server-wide (#1767).
pub(crate) const SNAPSHOT_SLOTS: usize = 4;

/// How long a call waits for a snapshot slot before it is refused as busy (#1767).
pub(crate) const SLOT_WAIT: Duration = Duration::from_secs(10);

/// What every request's handler shares: the tools, the open Ledger and the snapshot slots.
pub(crate) struct Tools {
    pub(crate) toolbox: Arc<dyn AssistantToolbox>,
    pub(crate) ledger: RwLock<Option<PathBuf>>,
    pub(crate) slots: Arc<Semaphore>,
    pub(crate) slot_wait: Duration,
}

/// The `rmcp` handler, built afresh for each request.
#[derive(Clone)]
pub(crate) struct Handler(pub(crate) Arc<Tools>);

impl Handler {
    /// The tools `caller` may see: a read tool of a domain at Read or Read & write, a write tool
    /// only at Read & write.
    fn visible(&self, caller: &Caller) -> Vec<ToolDescriptor> {
        self.0
            .toolbox
            .tools()
            .into_iter()
            .filter(|tool| match (caller.access.get(tool.domain), tool.access) {
                (Access::Off, _) | (Access::Read, ToolAccess::Write) => false,
                (Access::Read, ToolAccess::Read) | (Access::ReadWrite, _) => true,
            })
            .collect()
    }

    /// The tool's result, or none when the toolbox doesn't know it, which is answered as for a
    /// tool not on the list.
    async fn call(
        &self,
        caller: &Caller,
        tool: &ToolDescriptor,
        arguments: Value,
    ) -> Option<CallToolResult> {
        tracing::debug!(assistant_id = %caller.id, tool = tool.name, "An Assistant called a tool");
        // A write waits on approval and the Client's main thread, not a snapshot, so it holds no
        // slot (ADR-0071).
        let _slot = match tool.access {
            ToolAccess::Read => match self.slot(caller, tool).await {
                Some(slot) => Some(slot),
                None => return Some(failed(&ToolFailure::Busy)),
            },
            ToolAccess::Write => None,
        };
        let ledger = self
            .0
            .ledger
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        match self
            .0
            .toolbox
            .call(tool.name, arguments, ledger.as_deref())
            .await
        {
            Ok(result) => Some(CallToolResult::structured(result)),
            Err(ToolFailure::UnknownTool) => None,
            Err(failure) => Some(failed(&failure)),
        }
    }

    /// A snapshot slot, waiting up to the slot wait for one; none when the wait runs out.
    async fn slot(
        &self,
        caller: &Caller,
        tool: &ToolDescriptor,
    ) -> Option<tokio::sync::OwnedSemaphorePermit> {
        let slots = Arc::clone(&self.0.slots);
        if let Ok(slot) = Arc::clone(&slots).try_acquire_owned() {
            return Some(slot);
        }
        tracing::debug!(assistant_id = %caller.id, tool = tool.name, "A tool call waits for a snapshot slot");
        match tokio::time::timeout(self.0.slot_wait, slots.acquire_owned()).await {
            Ok(Ok(slot)) => Some(slot),
            Ok(Err(_)) | Err(_) => {
                tracing::warn!(
                    assistant_id = %caller.id,
                    tool = tool.name,
                    "Refused a tool call: every snapshot slot stayed taken"
                );
                None
            }
        }
    }
}

/// The tool error an Assistant's model reads for `failure`.
fn failed(failure: &ToolFailure) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(tool_failure_message(failure))])
}

/// The answer for a tool that isn't on the list or that the Assistant's access withholds: the same
/// for both, so an Assistant can't tell them apart (ADR-0071).
fn unknown_tool() -> ErrorData {
    ErrorData::invalid_params("Unknown tool", None)
}

/// The Assistant the bearer check let the request through as. Every request passes it before
/// reaching a handler, so none is a request that bypassed it, answered as if no tool exists.
fn caller(context: &RequestContext<RoleServer>) -> Option<Caller> {
    context
        .extensions
        .get::<Parts>()
        .and_then(|parts| parts.extensions.get::<Caller>())
        .cloned()
}

fn tool(descriptor: &ToolDescriptor) -> Tool {
    let mut tool = Tool::new(
        descriptor.name,
        descriptor.description,
        object(&descriptor.input_schema),
    );
    tool.output_schema = Some(Arc::new(object(&descriptor.output_schema)));
    tool.annotations = Some(ToolAnnotations::from_raw(
        None,
        Some(descriptor.annotations.read_only),
        descriptor.annotations.destructive,
        descriptor.annotations.idempotent,
        descriptor.annotations.open_world,
    ));
    tool
}

/// A schema as the object MCP asks for; a schema is always one, so anything else is empty.
fn object(schema: &Value) -> JsonObject {
    schema.as_object().cloned().unwrap_or_default()
}

impl ServerHandler for Handler {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build()).with_server_info(
            Implementation::new("personal-ledger", env!("CARGO_PKG_VERSION")),
        )
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let tools = caller(&context)
            .map(|caller| self.visible(&caller).iter().map(tool).collect())
            .unwrap_or_default();
        Ok(ListToolsResult::with_all_items(tools))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let caller = caller(&context).ok_or_else(unknown_tool)?;
        let tool = self
            .visible(&caller)
            .into_iter()
            .find(|tool| tool.name == request.name)
            .ok_or_else(unknown_tool)?;
        let arguments = request.arguments.map_or(Value::Null, Value::Object);
        self.call(&caller, &tool, arguments)
            .await
            .map(Into::into)
            .ok_or_else(unknown_tool)
    }
}
