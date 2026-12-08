//! The MCP tools an Assistant is shown and calls (ADR-0071): `tools/list` and `tools/call` over the
//! [`AssistantToolbox`], each filtered by the calling Assistant's access per domain (ADR-0070).
//! A tool it can't see is answered exactly as one that doesn't exist, a `-32602` protocol error;
//! every other failure is a tool error whose text is a `lib-assistant` Message, so the model can
//! correct its call. A write by an Assistant on Ask each time is approved first (ADR-0073,
//! [`crate::approval`]).

use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

use axum::http::request::Parts;
use lib_assistant::{Access, Approval, tool_failure_message};
use lib_viper::assistant::{AssistantToolbox, ToolAccess, ToolDescriptor, ToolFailure};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    InputResponses, JsonObject, ListToolsResult, PaginatedRequestParams, ServerCapabilities,
    ServerConfig, Tool, ToolAnnotations,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler};
use serde_json::Value;
use tokio::sync::Semaphore;

use crate::approval::{Approvals, Retry, can_elicit};
use crate::auth::Caller;
use crate::write::{WriteCall, WriteSender};

/// How many tool calls may load a snapshot at once, server-wide (#1767).
pub(crate) const SNAPSHOT_SLOTS: usize = 4;

/// How long a call waits for a snapshot slot before it is refused as busy (#1767).
pub(crate) const SLOT_WAIT: Duration = Duration::from_secs(10);

/// What every request's handler shares: the tools, the open Ledger, the snapshot slots and the
/// channel writes go to the Client's main thread on.
pub(crate) struct Tools {
    pub(crate) toolbox: Arc<dyn AssistantToolbox>,
    pub(crate) ledger: RwLock<Option<PathBuf>>,
    pub(crate) slots: Arc<Semaphore>,
    pub(crate) slot_wait: Duration,
    pub(crate) writes: WriteSender,
    /// How long a write waits for the main thread's answer (ADR-0074).
    pub(crate) write_wait: Duration,
    pub(crate) approvals: Approvals,
}

/// Where a write by an Assistant on Ask each time goes next.
enum Gate {
    /// It was approved: make the change.
    Write,
    /// A first call from a host that can show an approval: ask for one.
    Ask,
    /// It wasn't approved, and why.
    Refuse(ToolFailure),
}

/// What a write's request carries for its approval (ADR-0073): whether its host can show one, and
/// on a retry the state and the answer.
pub(crate) struct Asking {
    pub(crate) can_elicit: bool,
    pub(crate) state: Option<String>,
    pub(crate) responses: Option<InputResponses>,
}

/// The `rmcp` handler, built afresh for each request.
#[derive(Clone)]
pub(crate) struct Handler(pub(crate) Arc<Tools>);

impl Handler {
    /// Whether `caller` may see `tool`: a read tool of a domain at Read or Read & write, a write
    /// tool only at Read & write.
    fn sees(caller: &Caller, tool: &ToolDescriptor) -> bool {
        match (caller.access.get(tool.domain), tool.access) {
            (Access::Off, _) | (Access::Read, ToolAccess::Write) => false,
            (Access::Read, ToolAccess::Read) | (Access::ReadWrite, _) => true,
        }
    }

    /// The tool's result, or none when the toolbox doesn't know it, which is answered as for a
    /// tool not on the list.
    async fn call(
        &self,
        caller: &Caller,
        tool: &ToolDescriptor,
        arguments: Value,
        asking: Asking,
    ) -> Option<CallToolResponse> {
        tracing::debug!(assistant_id = %caller.id, tool = tool.name, "An Assistant called a tool");
        let ledger = self
            .0
            .ledger
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        // A write runs on the Client's main thread, not a snapshot, so it holds no slot
        // (ADR-0071, ADR-0074).
        match tool.access {
            ToolAccess::Read => self.read(caller, tool, arguments, ledger).await,
            ToolAccess::Write => {
                self.gated_write(caller, tool, arguments, ledger, asking)
                    .await
            }
        }
    }

    /// A read tool's result, run on a snapshot while holding a slot.
    async fn read(
        &self,
        caller: &Caller,
        tool: &ToolDescriptor,
        arguments: Value,
        ledger: Option<PathBuf>,
    ) -> Option<CallToolResponse> {
        let Some(_slot) = self.slot(caller, tool).await else {
            return Some(failed(&ToolFailure::Busy).into());
        };
        match self
            .0
            .toolbox
            .call(tool.name, arguments, ledger.as_deref())
            .await
        {
            Ok(result) => Some(CallToolResult::structured(result).into()),
            Err(ToolFailure::UnknownTool) => None,
            Err(failure) => Some(failed(&failure).into()),
        }
    }

    /// A write tool's result, or the approval its Assistant's host is asked for first.
    async fn gated_write(
        &self,
        caller: &Caller,
        tool: &ToolDescriptor,
        arguments: Value,
        ledger: Option<PathBuf>,
        asking: Asking,
    ) -> Option<CallToolResponse> {
        let Some(ledger) = ledger else {
            return Some(failed(&ToolFailure::NoLedgerOpen).into());
        };
        if caller.approve == Approval::Ask {
            match self.gate(caller, tool, &arguments, &ledger, asking) {
                Gate::Write => {}
                Gate::Refuse(failure) => return Some(failed(&failure).into()),
                Gate::Ask => {
                    if let ControlFlow::Break(answer) =
                        self.ask(caller, tool, &arguments, &ledger).await
                    {
                        return answer;
                    }
                }
            }
        }
        self.write(caller, tool, arguments, ledger)
            .await
            .map(Into::into)
    }

    /// Asks the Assistant's host to approve a write, worded by a dry run holding a snapshot slot as
    /// a read does (ADR-0073): `Break` with the call's answer (the question, a failure, or none for
    /// a tool not on the list), or `Continue` when the change is of nothing, which asks nothing and
    /// runs, answering `changed: false`.
    async fn ask(
        &self,
        caller: &Caller,
        tool: &ToolDescriptor,
        arguments: &Value,
        ledger: &Path,
    ) -> ControlFlow<Option<CallToolResponse>> {
        let previewed = match self.slot(caller, tool).await {
            None => Err(ToolFailure::Busy),
            Some(_slot) => {
                self.0
                    .toolbox
                    .preview(tool.name, arguments.clone(), ledger, &caller.name)
                    .await
            }
        };
        match previewed {
            Ok(Some(question)) => {
                tracing::debug!(assistant_id = %caller.id, tool = tool.name, "Asked an Assistant's host to approve a change");
                ControlFlow::Break(Some(
                    self.0
                        .approvals
                        .ask(
                            caller.id,
                            &caller.token_hash,
                            tool.name,
                            arguments,
                            ledger,
                            question,
                        )
                        .into(),
                ))
            }
            Ok(None) => ControlFlow::Continue(()),
            Err(ToolFailure::UnknownTool) => ControlFlow::Break(None),
            Err(failure) => ControlFlow::Break(Some(failed(&failure).into())),
        }
    }

    /// Whether a write by an Assistant on Ask each time may go ahead: a retry carrying its approved
    /// state does, a first call is asked about if its host can show an approval, and anything else
    /// is refused.
    fn gate(
        &self,
        caller: &Caller,
        tool: &ToolDescriptor,
        arguments: &Value,
        ledger: &Path,
        asking: Asking,
    ) -> Gate {
        match asking.state.as_deref() {
            Some(state) => match self.0.approvals.check(
                caller.id,
                &caller.token_hash,
                tool.name,
                arguments,
                ledger,
                &Retry {
                    state,
                    responses: asking.responses.as_ref(),
                },
            ) {
                Ok(()) => Gate::Write,
                Err(failure) => Gate::Refuse(failure),
            },
            None if asking.can_elicit => Gate::Ask,
            None => {
                tracing::info!(assistant_id = %caller.id, tool = tool.name, "Refused an Assistant's change: its host can't show an approval");
                Gate::Refuse(ToolFailure::CantApprove)
            }
        }
    }

    /// Sends a write to the Client's main thread and waits up to the write wait for its answer;
    /// none when the main thread doesn't know the tool.
    async fn write(
        &self,
        caller: &Caller,
        tool: &ToolDescriptor,
        arguments: Value,
        ledger: PathBuf,
    ) -> Option<CallToolResult> {
        let (call, answer) = WriteCall::new(tool.name, arguments, ledger, caller.name.clone());
        let writes = self.0.writes.clone();
        let answered = tokio::time::timeout(self.0.write_wait, async move {
            writes.send(call).await.ok()?;
            answer.await.ok()
        })
        .await;
        match answered {
            Ok(Some(Ok(result))) => Some(CallToolResult::structured(result)),
            Ok(Some(Err(ToolFailure::UnknownTool))) => None,
            Ok(Some(Err(failure))) => Some(failed(&failure)),
            // Timed out, or the Client quit: the reply is dropped, so a call still queued is
            // dropped unrun (ADR-0074).
            Ok(None) | Err(_) => {
                tracing::warn!(
                    assistant_id = %caller.id,
                    tool = tool.name,
                    "An Assistant write went unanswered by the Client"
                );
                Some(failed(&ToolFailure::NotAnswered))
            }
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
            .map(|caller| {
                self.0
                    .toolbox
                    .tools()
                    .iter()
                    .filter(|descriptor| Self::sees(&caller, descriptor))
                    .map(tool)
                    .collect()
            })
            .unwrap_or_default();
        Ok(ListToolsResult::with_all_items(tools))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let caller = caller(&context).ok_or_else(unknown_tool)?;
        let tools = self.0.toolbox.tools();
        let tool = tools
            .iter()
            .find(|tool| tool.name == request.name && Self::sees(&caller, tool))
            .ok_or_else(unknown_tool)?;
        let arguments = request.arguments.map_or(Value::Null, Value::Object);
        let asking = Asking {
            can_elicit: can_elicit(
                context.protocol_version().as_ref(),
                context.client_capabilities().as_ref(),
            ),
            state: request.request_state,
            responses: request.input_responses,
        };
        self.call(&caller, tool, arguments, asking)
            .await
            .ok_or_else(unknown_tool)
    }
}
