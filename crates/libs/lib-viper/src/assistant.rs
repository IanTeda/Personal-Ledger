//! The transport-free descriptor of an Assistant Tool (`GLOSSARY.md`, ADR-0071): what a domain's
//! `assistant.rs` declares and what `lib-database` binds to its read snapshot and erases into one
//! list for the MCP server and the AI assistants page.
//!
//! A descriptor is generic over the ports its handler reads, `P`, so a feature crate declares its
//! tools over its own read ports without knowing who answers them. [`AssistantTool::bind`] moves
//! it onto whatever holds those ports. The handler takes and returns JSON, so the list holds tools
//! of every input and output type alike; the typed handler and its schemas are fixed together in
//! [`AssistantTool::read`], so the schema an Assistant is shown is the type that decodes its call.

use std::fmt;
use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use schemars::JsonSchema;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::Result;

/// Whether a tool only reads the Ledger or changes it: an Assistant's level for the tool's domain
/// lists its read tools at Read and its write tools too at Read & write (ADR-0070).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolAccess {
    Read,
    Write,
}

/// The MCP annotations a tool declares beside it (ADR-0073), which the transport passes through.
/// `None` leaves a hint unset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolAnnotations {
    pub read_only: bool,
    pub destructive: Option<bool>,
    pub idempotent: Option<bool>,
    pub open_world: Option<bool>,
}

impl ToolAnnotations {
    /// A read tool's: `readOnlyHint: true`, the other hints meaningless beside it.
    pub const READ: Self = Self {
        read_only: true,
        destructive: None,
        idempotent: None,
        open_world: None,
    };
}

/// Runs a tool over its ports on the arguments an Assistant sent, as JSON both ways.
type Handler<P> = Arc<dyn Fn(&P, Value) -> Result<Value> + Send + Sync>;

/// One Assistant Tool. Its name and description are English constants, not Messages: they are
/// instructions to a model, not text a person reads in a Client (ADR-0069).
pub struct AssistantTool<P: ?Sized> {
    pub name: &'static str,
    pub description: &'static str,
    /// The key of the domain whose level gates the tool, such as `tags`.
    pub domain: &'static str,
    pub access: ToolAccess,
    /// The JSON Schema of the arguments, always an object, as MCP's `inputSchema` asks.
    pub input_schema: Value,
    /// The JSON Schema of the `structuredContent` the tool returns.
    pub output_schema: Value,
    pub annotations: ToolAnnotations,
    handler: Handler<P>,
}

impl<P: ?Sized + 'static> AssistantTool<P> {
    /// A read tool of `domain` whose handler reads `P` and can't fail: every read the Ledger allows
    /// answers. Its schemas are `I`'s and `O`'s, and absent or `null` arguments decode as `{}`.
    pub fn read<I, O>(
        name: &'static str,
        description: &'static str,
        domain: &'static str,
        handler: fn(&P, I) -> O,
    ) -> Self
    where
        I: DeserializeOwned + JsonSchema + 'static,
        O: Serialize + JsonSchema + 'static,
    {
        Self {
            name,
            description,
            domain,
            access: ToolAccess::Read,
            input_schema: schemars::schema_for!(I).to_value(),
            output_schema: schemars::schema_for!(O).to_value(),
            annotations: ToolAnnotations::READ,
            handler: Arc::new(move |ports: &P, arguments: Value| {
                let arguments = match arguments {
                    Value::Null => Value::Object(serde_json::Map::new()),
                    arguments => arguments,
                };
                let input = serde_json::from_value(arguments)?;
                Ok(serde_json::to_value(handler(ports, input))?)
            }),
        }
    }

    /// Runs the tool over `ports` on an Assistant's `arguments`, returning its result as JSON.
    ///
    /// # Errors
    /// Returns [`crate::Error::ToolJson`] if `arguments` don't decode into the tool's input.
    pub fn call(&self, ports: &P, arguments: Value) -> Result<Value> {
        (self.handler)(ports, arguments)
    }

    /// The same tool over `Q`, which holds the ports `P` that `ports` reaches: how `lib-database`
    /// binds each domain's tools to one read snapshot.
    pub fn bind<Q: ?Sized + 'static>(self, ports: fn(&Q) -> &P) -> AssistantTool<Q> {
        let handler = self.handler;
        AssistantTool {
            name: self.name,
            description: self.description,
            domain: self.domain,
            access: self.access,
            input_schema: self.input_schema,
            output_schema: self.output_schema,
            annotations: self.annotations,
            handler: Arc::new(move |holder: &Q, arguments: Value| {
                handler(ports(holder), arguments)
            }),
        }
    }
}

impl<P: ?Sized> AssistantTool<P> {
    /// The tool as `tools/list` and the page show it, without its handler.
    pub fn descriptor(&self) -> ToolDescriptor {
        ToolDescriptor {
            name: self.name,
            description: self.description,
            domain: self.domain,
            access: self.access,
            input_schema: self.input_schema.clone(),
            output_schema: self.output_schema.clone(),
            annotations: self.annotations,
        }
    }
}

/// An Assistant Tool without its handler: what [`AssistantToolbox::tools`] lists, so the
/// transport can serve `tools/list` and filter by an Assistant's access without naming the ports
/// the handler reads.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolDescriptor {
    pub name: &'static str,
    pub description: &'static str,
    pub domain: &'static str,
    pub access: ToolAccess,
    pub input_schema: Value,
    pub output_schema: Value,
    pub annotations: ToolAnnotations,
}

/// Why a tool call didn't answer (ADR-0071). The transport turns [`Self::UnknownTool`] into a
/// protocol error, so an Assistant can't tell a missing tool from one its access withholds, and
/// the rest into a tool error carrying a Message the model can act on.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ToolFailure {
    /// The Client has no Ledger open (ADR-0068).
    #[error("no Ledger is open")]
    NoLedgerOpen,
    /// No tool on the list has the name asked for.
    #[error("no such tool")]
    UnknownTool,
    /// The arguments don't decode into the tool's input; holds the decoder's detail, so the model
    /// can correct its call.
    #[error("the arguments don't match the tool's input: {0}")]
    BadArguments(String),
    /// The tool couldn't read the Ledger; the toolbox logs the cause.
    #[error("the tool failed")]
    Failed,
    /// Every snapshot slot stayed taken for as long as a call waits (#1767); raised by the
    /// transport, never by a toolbox.
    #[error("the server is busy")]
    Busy,
}

/// A tool call in flight, resolving to its result as JSON or why it has none. A named future
/// rather than a bare boxed one, so the failure it carries is the toolbox's own [`ToolFailure`]
/// through `Future`'s fixed signature (ADR-0060).
pub struct ToolCall(Pin<Box<dyn Future<Output = Result<Value, ToolFailure>> + Send>>);

impl ToolCall {
    /// The call `future` makes.
    pub fn new(future: impl Future<Output = Result<Value, ToolFailure>> + Send + 'static) -> Self {
        Self(Box::pin(future))
    }
}

impl Future for ToolCall {
    type Output = Result<Value, ToolFailure>;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        self.0.as_mut().poll(context)
    }
}

impl fmt::Debug for ToolCall {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ToolCall")
    }
}

/// Every Assistant Tool, as the transport reaches them (ADR-0071): `lib_database::AssistantTools`
/// answers it, and a bin hands `lib-mcp` an `Arc<dyn AssistantToolbox>`. Runtime-free, so it names
/// no executor; the future a call returns runs on whichever the transport runs.
pub trait AssistantToolbox: Send + Sync {
    /// Each tool's descriptor, in the list's order.
    fn tools(&self) -> Vec<ToolDescriptor>;

    /// Runs the tool `name` on `arguments` against the Ledger file at `ledger`, the one the Client
    /// has open, or none.
    fn call(&self, name: &str, arguments: Value, ledger: Option<&Path>) -> ToolCall;
}

impl<P: ?Sized> Clone for AssistantTool<P> {
    fn clone(&self) -> Self {
        Self {
            name: self.name,
            description: self.description,
            domain: self.domain,
            access: self.access,
            input_schema: self.input_schema.clone(),
            output_schema: self.output_schema.clone(),
            annotations: self.annotations,
            handler: Arc::clone(&self.handler),
        }
    }
}

impl<P: ?Sized> fmt::Debug for AssistantTool<P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AssistantTool")
            .field("name", &self.name)
            .field("domain", &self.domain)
            .field("access", &self.access)
            .field("annotations", &self.annotations)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;
    use serde_json::json;

    use super::*;

    #[derive(Deserialize, JsonSchema)]
    #[serde(deny_unknown_fields)]
    struct Count {
        #[serde(default)]
        add: u32,
    }

    #[derive(Serialize, JsonSchema)]
    struct Total {
        total: u32,
    }

    fn counter() -> AssistantTool<u32> {
        AssistantTool::read("count", "Counts.", "counts", |start: &u32, count: Count| {
            Total {
                total: start + count.add,
            }
        })
    }

    #[test]
    fn a_read_tool_decodes_its_arguments_and_encodes_its_result() {
        let result = counter()
            .call(&2, json!({ "add": 3 }))
            .expect("valid arguments");

        assert_eq!(result, json!({ "total": 5 }));
    }

    #[test]
    fn absent_arguments_are_an_empty_object() {
        let result = counter()
            .call(&2, Value::Null)
            .expect("no arguments are `{}`");

        assert_eq!(result, json!({ "total": 2 }));
    }

    #[test]
    fn arguments_the_input_refuses_are_a_tool_json_error() {
        let error = counter()
            .call(&2, json!({ "subtract": 1 }))
            .expect_err("an unknown field");

        assert!(matches!(error, crate::Error::ToolJson(_)), "{error:?}");
    }

    #[test]
    fn a_read_tool_is_read_access_with_the_read_only_hint() {
        let tool = counter();

        assert_eq!(tool.access, ToolAccess::Read);
        assert!(tool.annotations.read_only);
        assert_eq!(tool.annotations.destructive, None);
    }

    #[test]
    fn the_schemas_are_the_input_and_output_types() {
        let tool = counter();

        assert_eq!(tool.input_schema["type"], "object");
        assert!(tool.input_schema["properties"]["add"].is_object());
        assert!(tool.output_schema["properties"]["total"].is_object());
    }

    #[test]
    fn a_bound_tool_reads_its_ports_through_the_holder() {
        struct Snapshot {
            start: u32,
        }
        let bound = counter().bind(|snapshot: &Snapshot| &snapshot.start);

        let result = bound
            .call(&Snapshot { start: 10 }, json!({ "add": 1 }))
            .expect("valid arguments");

        assert_eq!(bound.name, "count");
        assert_eq!(result, json!({ "total": 11 }));
    }

    #[test]
    fn a_descriptor_is_the_tool_without_its_handler() {
        let tool = counter();

        let descriptor = tool.descriptor();

        assert_eq!(descriptor.name, "count");
        assert_eq!(descriptor.domain, "counts");
        assert_eq!(descriptor.access, ToolAccess::Read);
        assert_eq!(descriptor.annotations, ToolAnnotations::READ);
        assert_eq!(descriptor.input_schema, tool.input_schema);
        assert_eq!(descriptor.output_schema, tool.output_schema);
    }
}
