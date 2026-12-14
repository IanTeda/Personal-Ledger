//! The transport-free descriptor of an Assistant Tool (`GLOSSARY.md`, ADR-0071): what a domain's
//! `assistant.rs` declares and what `lib-database` binds to its read snapshot and erases into one
//! list for the MCP server and the AI assistants page.
//!
//! A descriptor is generic over the ports its handler reads, `P`, so a feature crate declares its
//! tools over its own read ports without knowing who answers them. [`AssistantTool::bind`] moves
//! it onto whatever holds those ports. The handler takes and returns JSON, so the list holds tools
//! of every input and output type alike; the typed handler and its schemas are fixed together in
//! [`AssistantTool::read`], so the schema an Assistant is shown is the type that decodes its call.
//!
//! A domain's tools bind to its own ports trait, the one its page reads (in a `RefCell` for the
//! write tools, which borrow it mutably), so `lib-database` answers them with the ports it already
//! builds. A narrow trait of the domain's own stands in only where the ports trait would load more
//! stores than the tools read, or where the tools need two values the ports trait doesn't hand out
//! together. The day reaches a handler as [`ToolContext`], never through a ports trait.

use std::fmt;
use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use lib_toast::{Notice, Notify, ToastKind};
use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use lib_core::Date;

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

/// What a call hands every tool's handler besides its ports and arguments: the day the Client's
/// Clock reads, which the binder reads once per call so no handler builds a Clock (ADR-0069).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolContext {
    pub today: Date,
}

/// Runs a tool over its ports on the arguments an Assistant sent, as JSON both ways.
type Handler<P> = Arc<dyn Fn(&P, Value, ToolContext) -> Result<Value> + Send + Sync>;

/// One Assistant Tool. Its name and description are English constants, not Messages: they are
/// instructions to a model, not text a person reads in a Client (ADR-0069).
pub struct AssistantTool<P: ?Sized> {
    descriptor: ToolDescriptor,
    handler: Handler<P>,
}

/// An Assistant's `arguments` as a tool's input `I`, absent or `null` arguments as `{}`.
fn decode<I: DeserializeOwned>(arguments: Value) -> Result<I> {
    let arguments = match arguments {
        Value::Null => Value::Object(serde_json::Map::new()),
        arguments => arguments,
    };
    Ok(serde_json::from_value(arguments)?)
}

impl<P: ?Sized + 'static> AssistantTool<P> {
    /// A read tool of `domain` whose handler reads `P` and can't fail: every read the Ledger allows
    /// answers. Its schemas are `I`'s and `O`'s, and absent or `null` arguments decode as `{}`.
    pub fn read<I, O>(
        name: &'static str,
        description: &'static str,
        domain: &'static str,
        handler: fn(&P, I, ToolContext) -> O,
    ) -> Self
    where
        I: DeserializeOwned + JsonSchema + 'static,
        O: Serialize + JsonSchema + 'static,
    {
        Self {
            descriptor: ToolDescriptor {
                name,
                description,
                domain,
                access: ToolAccess::Read,
                input_schema: schemars::schema_for!(I).to_value(),
                output_schema: schemars::schema_for!(O).to_value(),
                annotations: ToolAnnotations::READ,
            },
            handler: Arc::new(move |ports: &P, arguments: Value, context: ToolContext| {
                let output = handler(ports, decode(arguments)?, context);
                Ok(serde_json::to_value(output)?)
            }),
        }
    }

    /// Runs the tool over `ports` on an Assistant's `arguments` in `context`, returning its result
    /// as JSON.
    ///
    /// # Errors
    /// Returns [`crate::Error::ToolJson`] if `arguments` don't decode into the tool's input.
    pub fn call(&self, ports: &P, arguments: Value, context: ToolContext) -> Result<Value> {
        (self.handler)(ports, arguments, context)
    }

    /// The same tool over `Q`, which holds the ports `P` that `ports` reaches: how `lib-database`
    /// binds each domain's tools to one read snapshot.
    pub fn bind<Q: ?Sized + 'static>(self, ports: fn(&Q) -> &P) -> AssistantTool<Q> {
        let handler = self.handler;
        AssistantTool {
            descriptor: self.descriptor,
            handler: Arc::new(move |holder: &Q, arguments: Value, context: ToolContext| {
                handler(ports(holder), arguments, context)
            }),
        }
    }
}

impl<P: ?Sized> AssistantTool<P> {
    /// The tool as `tools/list` and the page show it, without its handler.
    pub fn descriptor(&self) -> &ToolDescriptor {
        &self.descriptor
    }
}

/// An Assistant Tool without its handler: what [`AssistantToolbox::tools`] lists, so the
/// transport can serve `tools/list` and filter by an Assistant's access without naming the ports
/// the handler reads.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolDescriptor {
    pub name: &'static str,
    pub description: &'static str,
    /// The key of the domain whose level gates the tool, such as `tags`.
    pub domain: &'static str,
    pub access: ToolAccess,
    /// The JSON Schema of the arguments, always an object, as MCP's `inputSchema` asks.
    pub input_schema: Value,
    /// The JSON Schema of the `structuredContent` the tool returns; a write tool's is the row and
    /// its `changed`.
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
    /// A write tool's change breaks one of the Ledger's rules: holds the Interactor's refusal as
    /// its domain's Message, already resolved, which the Assistant is told as it is (ADR-0072).
    #[error("the change was refused")]
    Refused(String),
    /// The Client's main thread didn't answer a write in time, or has quit, so the change wasn't
    /// made (ADR-0074); raised by the transport.
    #[error("the Client didn't answer")]
    NotAnswered,
    /// The Ledger a write was for isn't the one open now, or none is: nothing was written
    /// (ADR-0074).
    #[error("the Ledger the call was for isn't open")]
    LedgerChanged,
    /// The person declined the change, or dismissed its approval, in the Assistant (ADR-0073);
    /// raised by the transport. Distinct from [`Self::Refused`], so the model can tell "the person
    /// said no" from "the rule said no".
    #[error("the change was declined")]
    Declined,
    /// The approval a call carried had expired, was already used, or wasn't one this server signed
    /// for this call (ADR-0073); raised by the transport.
    #[error("the approval expired or was already used")]
    ApprovalExpired,
    /// The Assistant is on Ask each time but its host doesn't declare form elicitation, so it can't
    /// show the approval (ADR-0073); raised by the transport.
    #[error("the Assistant can't show an approval")]
    CantApprove,
}

/// A tool call in flight, resolving to its result, by default as JSON, or why it has none. A named
/// future rather than a bare boxed one, so the failure it carries is the toolbox's own
/// [`ToolFailure`] through `Future`'s fixed signature (ADR-0060).
pub struct ToolCall<T = Value>(Pin<Box<dyn Future<Output = Result<T, ToolFailure>> + Send>>);

impl<T> ToolCall<T> {
    /// The call `future` makes.
    pub fn new(future: impl Future<Output = Result<T, ToolFailure>> + Send + 'static) -> Self {
        Self(Box::pin(future))
    }
}

impl<T> Future for ToolCall<T> {
    type Output = Result<T, ToolFailure>;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        self.0.as_mut().poll(context)
    }
}

impl<T> fmt::Debug for ToolCall<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ToolCall")
    }
}

/// Every Assistant Tool, as the transport reaches them (ADR-0071): `lib_database::AssistantTools`
/// answers it, and a bin hands `lib-mcp` an `Arc<dyn AssistantToolbox>`. Runtime-free, so it names
/// no executor; the future a call returns runs on whichever the transport runs.
pub trait AssistantToolbox: Send + Sync {
    /// Each tool's descriptor, in the list's order, shared rather than copied for each request.
    fn tools(&self) -> Arc<[ToolDescriptor]>;

    /// Runs the tool `name` on `arguments` against the Ledger file at `ledger`, the one the Client
    /// has open, or none.
    fn call(&self, name: &str, arguments: Value, ledger: Option<&Path>) -> ToolCall;

    /// A dry run of the write tool `name` on `arguments` against the Ledger file at `ledger`, for
    /// the Assistant named `assistant`, which writes nothing (ADR-0073): the change's approval
    /// question, none when the call would change nothing, or the refusal the call would meet.
    fn preview(
        &self,
        name: &str,
        arguments: Value,
        ledger: &Path,
        assistant: &str,
    ) -> ToolCall<Option<String>>;
}

/// The key of the device setting that gates the log's tools, an Assistant's Log Access, and so the
/// `domain` of each of them (ADR-0079). Here beside [`DeviceToolbox`] so `lib-logs`, whose tools
/// carry it, and `lib-assistant`, which gates by it, read one key without depending on each other.
pub const LOG_DOMAIN: &str = "logs";

/// The tools that read the device rather than a Ledger (ADR-0079), as the transport reaches them:
/// a Client hands `lib-mcp` one beside its [`AssistantToolbox`], or none. A device tool answers
/// with no Ledger open and only reads, so a call names no Ledger and has no dry run, and it is
/// gated by a device setting kept with the Assistant, never by a Ledger's Assistant Permission.
/// Each descriptor's `domain` is the key of that setting.
pub trait DeviceToolbox: Send + Sync {
    /// Each tool's descriptor, in the list's order.
    fn tools(&self) -> Arc<[ToolDescriptor]>;

    /// Runs the tool `name` on `arguments`.
    fn call(&self, name: &str, arguments: Value) -> ToolCall;
}

/// Device read tools bound to the ports `P` they read, each call in the day `clock` reads: how a
/// Client builds its [`DeviceToolbox`] from a feature crate's tools.
pub struct DeviceTools<P> {
    ports: P,
    tools: Vec<AssistantTool<P>>,
    listed: Arc<[ToolDescriptor]>,
    clock: lib_core::Clock,
}

impl<P> DeviceTools<P> {
    /// `tools` over `ports`, each call in the day `clock` reads.
    pub fn new(ports: P, tools: Vec<AssistantTool<P>>, clock: lib_core::Clock) -> Self {
        let listed = tools.iter().map(|tool| tool.descriptor().clone()).collect();
        Self {
            ports,
            tools,
            listed,
            clock,
        }
    }
}

impl<P: Send + Sync + 'static> DeviceToolbox for DeviceTools<P> {
    fn tools(&self) -> Arc<[ToolDescriptor]> {
        Arc::clone(&self.listed)
    }

    /// Runs as it is called: a device tool reads memory, not a Ledger file, so there is nothing to
    /// wait for.
    fn call(&self, name: &str, arguments: Value) -> ToolCall {
        let answer = match self
            .tools
            .iter()
            .find(|tool| tool.descriptor().name == name)
        {
            None => Err(ToolFailure::UnknownTool),
            Some(tool) => tool
                .call(
                    &self.ports,
                    arguments,
                    ToolContext {
                        today: self.clock.today(),
                    },
                )
                // The decoder's own detail, so the model can correct its call.
                .map_err(|crate::Error::ToolJson(error)| {
                    ToolFailure::BadArguments(error.to_string())
                }),
        };
        ToolCall::new(async move { answer })
    }
}

/// One field of an edit tool's input (ADR-0072): left out, it stays as it is; an explicit `null`
/// clears it; a value sets it, a list replacing the whole list. Declare the field
/// `#[serde(default)]`, so an omitted field decodes as [`Patch::Keep`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Patch<T> {
    #[default]
    Keep,
    Clear,
    Set(T),
}

impl<T> Patch<T> {
    /// The field as it stands after the edit, from `current`, as it stood before.
    pub fn merge(self, current: Option<T>) -> Option<T> {
        match self {
            Self::Keep => current,
            Self::Clear => None,
            Self::Set(value) => Some(value),
        }
    }
}

/// A present field: `null` clears, anything else is the value. An absent field never reaches
/// here, so it is `#[serde(default)]`'s [`Patch::Keep`].
impl<'de, T: Deserialize<'de>> Deserialize<'de> for Patch<T> {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        Ok(Option::<T>::deserialize(deserializer)?.map_or(Self::Clear, Self::Set))
    }
}

/// An Assistant is shown the field as an optional `T`.
impl<T: JsonSchema> JsonSchema for Patch<T> {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> std::borrow::Cow<'static, str> {
        <Option<T>>::schema_name()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        <Option<T>>::json_schema(generator)
    }
}

/// What a write tool's handler made of a call: the row as it now stands, in its domain's read
/// shape, the change's Toast and History label, the tool's Message naming the Assistant, and its
/// approval question, the tool's Message asking for the change in the Ledger named; both none when
/// the call changed nothing (ADR-0073, ADR-0075).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change<O> {
    pub row: O,
    pub label: Option<String>,
    pub question: Option<String>,
}

impl<O> Change<O> {
    /// A call that left `row` as it was: nothing to label or ask.
    pub fn unchanged(row: O) -> Self {
        Self {
            row,
            label: None,
            question: None,
        }
    }
}

/// Who a write tool's call is worded for: the Assistant making it, which its label names, and the
/// Open Ledger's file name, which its approval question names (ADR-0073).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wording<'w> {
    pub assistant: &'w str,
    pub ledger: &'w str,
}

/// A write tool's result as an Assistant reads it: the row, with whether the call changed it, so a
/// no-op shows (ADR-0072).
#[derive(Debug, Serialize, JsonSchema)]
pub struct ChangedRow<O> {
    #[serde(flatten)]
    pub row: O,
    /// `false` when the call left the row as it was.
    pub changed: bool,
}

/// How a write tool's call ended on the Client's main thread: its result, or why it has none.
pub type WriteAnswer = Result<Value, ToolFailure>;

/// What a second identical call of a write tool does (ADR-0073); it sets the `idempotentHint`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repeat {
    /// A second call changes nothing more than the first did.
    Idempotent,
    /// A second call changes the Ledger again.
    Changes,
}

/// What a write tool's handler made of a call: the change, its row as JSON, or why it made none.
type Ran = Result<Change<Value>, ToolFailure>;

/// A write tool's typed handler: one change over `P` on the decoded input, in the call's context,
/// worded for the call, or the refusal it met.
type WriteFn<P, I, O, E> = fn(&P, I, ToolContext, Wording<'_>) -> Result<Change<O>, E>;

/// Runs a write tool's handler over its ports on an Assistant's arguments in the call's context,
/// worded for the call.
type WriteHandler<P> = Arc<dyn Fn(&P, Value, ToolContext, Wording<'_>) -> Ran + Send + Sync>;

/// One write tool (ADR-0072): it wraps an Interactor a Client already runs, and runs on the
/// Client's main thread over `LedgerPorts`' ports, never on the read snapshot (ADR-0074). Its name
/// and description are English constants, as a read tool's are.
pub struct AssistantWrite<P: ?Sized> {
    descriptor: ToolDescriptor,
    handler: WriteHandler<P>,
}

impl<P: ?Sized + 'static> AssistantWrite<P> {
    /// A write tool of `domain` whose `handler` makes one change over `P`, worded for the Assistant
    /// and the Ledger it is given, `repeat` saying whether calling it twice changes more than once
    /// (ADR-0073). A refusal reaches the Assistant as its `refusal` Message.
    pub fn new<I, O, E>(
        name: &'static str,
        description: &'static str,
        domain: &'static str,
        repeat: Repeat,
        handler: WriteFn<P, I, O, E>,
        refusal: fn(&E) -> String,
    ) -> Self
    where
        I: DeserializeOwned + JsonSchema + 'static,
        O: Serialize + JsonSchema + 'static,
        E: 'static,
    {
        Self {
            descriptor: ToolDescriptor {
                name,
                description,
                domain,
                access: ToolAccess::Write,
                input_schema: schemars::schema_for!(I).to_value(),
                output_schema: schemars::schema_for!(ChangedRow<O>).to_value(),
                annotations: ToolAnnotations {
                    read_only: false,
                    destructive: Some(false),
                    idempotent: Some(repeat == Repeat::Idempotent),
                    open_world: Some(false),
                },
            },
            handler: Arc::new(
                move |ports: &P,
                      arguments: Value,
                      context: ToolContext,
                      wording: Wording<'_>|
                      -> Ran {
                    // The decoder's own detail, so the model can correct its call.
                    let input = decode(arguments).map_err(|crate::Error::ToolJson(error)| {
                        ToolFailure::BadArguments(error.to_string())
                    })?;
                    let change = handler(ports, input, context, wording)
                        .map_err(|refused| ToolFailure::Refused(refusal(&refused)))?;
                    let changed = change.label.is_some();
                    let row = serde_json::to_value(ChangedRow {
                        row: change.row,
                        changed,
                    })
                    .map_err(|error| {
                        tracing::error!(tool = name, %error, "A write tool's row wouldn't encode");
                        ToolFailure::Failed
                    })?;
                    Ok(Change {
                        row,
                        label: change.label,
                        question: change.question,
                    })
                },
            ),
        }
    }

    /// Runs the tool over `ports` on an Assistant's `arguments` in `context`, worded for
    /// `wording`, raising a committed change's `Notice::Changed` and Info Toast on `notify`.
    pub fn call(
        &self,
        ports: &P,
        arguments: Value,
        context: ToolContext,
        wording: Wording<'_>,
        notify: &mut dyn Notify,
    ) -> WriteAnswer {
        let change = (self.handler)(ports, arguments, context, wording)?;
        if let Some(label) = change.label {
            // One label names the History entry and the Toast (ADR-0075).
            notify.notify(Notice::Changed(label.clone()));
            notify.notify(Notice::Toast(ToastKind::Info, label));
        }
        Ok(change.row)
    }

    /// Runs the tool over `ports` as a dry run (ADR-0073): its approval question, nothing to ask
    /// when the call changes nothing, or the failure the call would meet, such as
    /// [`ToolFailure::Refused`]. It raises no Notice; the caller runs it over ports it never
    /// commits.
    pub fn preview(
        &self,
        ports: &P,
        arguments: Value,
        context: ToolContext,
        wording: Wording<'_>,
    ) -> Result<Option<String>, ToolFailure> {
        (self.handler)(ports, arguments, context, wording).map(|change| change.question)
    }

    /// The same tool over `Q`, which holds the ports `P` that `ports` reaches: how `lib-database`
    /// binds each domain's write tools to `LedgerPorts`.
    pub fn bind<Q: ?Sized + 'static>(self, ports: fn(&Q) -> &P) -> AssistantWrite<Q> {
        let handler = self.handler;
        AssistantWrite {
            descriptor: self.descriptor,
            handler: Arc::new(
                move |holder: &Q, arguments: Value, context: ToolContext, wording: Wording<'_>| {
                    handler(ports(holder), arguments, context, wording)
                },
            ),
        }
    }
}

impl<P: ?Sized> AssistantWrite<P> {
    /// The tool as `tools/list` and the page show it, without its handler.
    pub fn descriptor(&self) -> &ToolDescriptor {
        &self.descriptor
    }
}

// By hand, as a derive would ask `P: Clone` and `P: Debug` of ports that are often `dyn`.
impl<P: ?Sized> Clone for AssistantWrite<P> {
    fn clone(&self) -> Self {
        Self {
            descriptor: self.descriptor.clone(),
            handler: Arc::clone(&self.handler),
        }
    }
}

impl<P: ?Sized> fmt::Debug for AssistantWrite<P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("AssistantWrite")
            .field(&self.descriptor)
            .finish()
    }
}

impl<P: ?Sized> Clone for AssistantTool<P> {
    fn clone(&self) -> Self {
        Self {
            descriptor: self.descriptor.clone(),
            handler: Arc::clone(&self.handler),
        }
    }
}

impl<P: ?Sized> fmt::Debug for AssistantTool<P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("AssistantTool")
            .field(&self.descriptor)
            .finish()
    }
}

/// Implements `JsonSchema` for a checked input as the schema of the arguments it decodes from
/// (`serde(try_from)` or `serde(from)`), title and descriptions included, so the schema an
/// Assistant is shown is the one a call is read by. `#[schemars(with = ...)]` on the container
/// isn't enough: it titles and describes the schema after the checked type.
#[macro_export]
macro_rules! shown_as_arguments {
    ($checked:ty, $arguments:ty) => {
        impl $crate::assistant::schemars::JsonSchema for $checked {
            fn schema_name() -> ::std::borrow::Cow<'static, str> {
                <$arguments as $crate::assistant::schemars::JsonSchema>::schema_name()
            }

            fn json_schema(
                generator: &mut $crate::assistant::schemars::SchemaGenerator,
            ) -> $crate::assistant::schemars::Schema {
                <$arguments as $crate::assistant::schemars::JsonSchema>::json_schema(generator)
            }
        }
    };
}

/// For [`shown_as_arguments!`], so a crate expanding it needn't name `schemars` itself.
#[doc(hidden)]
pub use schemars;

// A tool's input when it takes `{}`, or no arguments, and nothing else. The doc comment below is
// the schema's description.
/// Takes no arguments.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NoArguments {}

/// A Unit as an Assistant reads it: only its id and code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AssistantUnit {
    pub id: String,
    /// The Unit's code, such as `AUD`, which every amount beside it is read in.
    pub code: String,
}

impl AssistantUnit {
    /// Unit `id` with its code, which is absent only on a hand-edited file, since the foreign keys
    /// keep every Unit a row names; it reads as empty then.
    pub fn new(id: lib_core::UnitId, code: Option<String>) -> Self {
        Self {
            id: id.to_string(),
            code: code.unwrap_or_default(),
        }
    }

    /// No Unit at all, its id and code empty: a row naming one that is gone, on a hand-edited file.
    pub fn missing() -> Self {
        Self {
            id: String::new(),
            code: String::new(),
        }
    }
}

/// The longest date range a tool reads in one call: about 5 years, as months so a range over leap
/// days is measured as a person would.
pub const MAX_RANGE_MONTHS: i32 = 60;

/// Why a date range is refused; reaches the model as the decoder's detail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RangeRefused {
    /// The range's `from` is after its `to`.
    #[error("`from` is after `to`")]
    Reversed,
    /// The date range is longer than a tool reads in one call, about 5 years.
    #[error("the date range is longer than 5 years; ask for a shorter one")]
    TooLong,
}

/// A required date range as an Assistant sends it: the schema it is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
pub struct DateRangeArguments {
    /// The earliest date, inclusive, `YYYY-MM-DD`.
    #[schemars(with = "String")]
    pub from: Date,
    /// The latest date, inclusive, `YYYY-MM-DD`, at most 5 years after `from`.
    #[schemars(with = "String")]
    pub to: Date,
}

/// A required date range, checked: a reversed range or one longer than [`MAX_RANGE_MONTHS`] is
/// refused as it decodes. A range input flattens it beside its own fields; the input's
/// `deny_unknown_fields` still refuses an unknown field, which a test holds since `serde` doesn't
/// promise it with `flatten`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "DateRangeArguments")]
pub struct DateRange {
    from: Date,
    to: Date,
}

impl DateRange {
    pub fn start(&self) -> Date {
        self.from
    }

    pub fn end(&self) -> Date {
        self.to
    }
}

impl TryFrom<DateRangeArguments> for DateRange {
    type Error = RangeRefused;

    fn try_from(arguments: DateRangeArguments) -> Result<Self, RangeRefused> {
        let DateRangeArguments { from, to } = arguments;
        if from > to {
            return Err(RangeRefused::Reversed);
        }
        if to > from.add_months(MAX_RANGE_MONTHS) {
            return Err(RangeRefused::TooLong);
        }
        Ok(Self { from, to })
    }
}

shown_as_arguments!(DateRange, DateRangeArguments);

#[cfg(test)]
mod tests {
    use std::task::Waker;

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
        AssistantTool::read(
            "count",
            "Counts.",
            "counts",
            |start: &u32, count: Count, _: ToolContext| Total {
                total: start + count.add,
            },
        )
    }

    #[test]
    fn a_read_tool_decodes_its_arguments_and_encodes_its_result() {
        let result = counter()
            .call(&2, json!({ "add": 3 }), DAY)
            .expect("valid arguments");

        assert_eq!(result, json!({ "total": 5 }));
    }

    #[test]
    fn absent_arguments_are_an_empty_object() {
        let result = counter()
            .call(&2, Value::Null, DAY)
            .expect("no arguments are `{}`");

        assert_eq!(result, json!({ "total": 2 }));
    }

    #[test]
    fn arguments_the_input_refuses_are_a_tool_json_error() {
        let error = counter()
            .call(&2, json!({ "subtract": 1 }), DAY)
            .expect_err("an unknown field");

        assert!(matches!(error, crate::Error::ToolJson(_)), "{error:?}");
    }

    #[test]
    fn a_read_tool_reads_the_day_from_the_context_it_is_called_in() {
        let dated: AssistantTool<u32> =
            AssistantTool::read("today", "Dates.", "counts", |_: &u32, _: Count, context| {
                context.today.to_string()
            });

        let result = dated.call(&0, Value::Null, DAY).expect("no arguments");

        assert_eq!(result, json!("2026-03-15"));
    }

    #[test]
    fn a_read_tool_is_read_access_with_the_read_only_hint() {
        let tool = counter();
        let tool = tool.descriptor();

        assert_eq!(tool.access, ToolAccess::Read);
        assert!(tool.annotations.read_only);
        assert_eq!(tool.annotations.destructive, None);
    }

    #[test]
    fn the_schemas_are_the_input_and_output_types() {
        let tool = counter();
        let tool = tool.descriptor();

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
            .call(&Snapshot { start: 10 }, json!({ "add": 1 }), DAY)
            .expect("valid arguments");

        assert_eq!(bound.descriptor().name, "count");
        assert_eq!(result, json!({ "total": 11 }));
    }

    /// A call's answer, which a device tool has at once, so one poll with no executor reads it.
    fn answered(call: ToolCall) -> Result<Value, ToolFailure> {
        let mut call = call;
        match Pin::new(&mut call).poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(answer) => answer,
            Poll::Pending => panic!("a device tool answers as it is called"),
        }
    }

    fn device_tools() -> DeviceTools<u32> {
        let dated: AssistantTool<u32> =
            AssistantTool::read("today", "Dates.", "days", |_: &u32, _: Count, context| {
                context.today.to_string()
            });
        DeviceTools::new(
            4,
            vec![counter(), dated],
            lib_core::Clock::fixed(Date::ymd(2026, 12, 14)),
        )
    }

    #[test]
    fn device_tools_list_their_descriptors_in_order() {
        let tools = device_tools();

        let listed = DeviceToolbox::tools(&tools);

        assert_eq!(
            listed.iter().map(|tool| tool.name).collect::<Vec<_>>(),
            ["count", "today"]
        );
        assert_eq!(listed[0].domain, "counts");
    }

    #[test]
    fn a_device_tool_runs_over_its_ports_in_the_day_the_clock_reads() {
        let tools = device_tools();

        assert_eq!(
            answered(tools.call("count", json!({ "add": 1 }))),
            Ok(json!({ "total": 5 }))
        );
        assert_eq!(
            answered(tools.call("today", Value::Null)),
            Ok(json!("2026-12-14"))
        );
    }

    #[test]
    fn a_device_call_to_no_such_tool_is_unknown_and_bad_arguments_say_why() {
        let tools = device_tools();

        assert_eq!(
            answered(tools.call("drop_tables", Value::Null)),
            Err(ToolFailure::UnknownTool)
        );
        assert!(
            matches!(
                answered(tools.call("count", json!({ "subtract": 1 }))),
                Err(ToolFailure::BadArguments(detail)) if detail.contains("subtract")
            ),
            "the decoder's detail reaches the model"
        );
    }

    #[test]
    fn a_descriptor_is_the_tool_without_its_handler() {
        let tool = counter();

        let descriptor = tool.descriptor();

        assert_eq!(descriptor.name, "count");
        assert_eq!(descriptor.domain, "counts");
        assert_eq!(descriptor.access, ToolAccess::Read);
        assert_eq!(descriptor.annotations, ToolAnnotations::READ);
    }

    /// A counter's write tool: `bump` adds `by` to the count held, refusing to pass ten.
    #[derive(Deserialize, JsonSchema)]
    #[serde(deny_unknown_fields)]
    struct Bump {
        by: u32,
        #[serde(default)]
        note: Patch<String>,
    }

    #[derive(Debug, PartialEq, Eq)]
    struct TooMany(u32);

    fn bump(
        count: &std::cell::RefCell<u32>,
        input: Bump,
        _: ToolContext,
        wording: Wording<'_>,
    ) -> Result<Change<Total>, TooMany> {
        let mut count = count.borrow_mut();
        let total = *count + input.by;
        if total > 10 {
            return Err(TooMany(total));
        }
        *count = total;
        let changed = input.by > 0;
        Ok(Change {
            row: Total { total },
            label: changed.then(|| format!("{} bumped the count to {total}", wording.assistant)),
            question: changed.then(|| format!("Bump the count to {total} in {}?", wording.ledger)),
        })
    }

    const DAY: ToolContext = ToolContext {
        today: Date::ymd(2026, 3, 15),
    };

    const CLAUDE: Wording<'static> = Wording {
        assistant: "Claude Code",
        ledger: "home.pldb",
    };

    fn bumper() -> AssistantWrite<std::cell::RefCell<u32>> {
        AssistantWrite::new(
            "bump",
            "Bumps.",
            "counts",
            Repeat::Changes,
            bump,
            |TooMany(total)| format!("{total} is too many"),
        )
    }

    #[test]
    fn a_write_returns_the_row_with_changed_and_raises_its_label_as_changed_and_an_info_toast() {
        let count = std::cell::RefCell::new(2);
        let mut notices = Vec::new();

        let answer = bumper().call(&count, json!({ "by": 3 }), DAY, CLAUDE, &mut notices);

        assert_eq!(answer, Ok(json!({ "total": 5, "changed": true })));
        let label = "Claude Code bumped the count to 5".to_string();
        assert_eq!(
            notices,
            [
                Notice::Changed(label.clone()),
                Notice::Toast(ToastKind::Info, label)
            ]
        );
    }

    #[test]
    fn a_write_that_changes_nothing_is_changed_false_and_raises_nothing() {
        let count = std::cell::RefCell::new(2);
        let mut notices = Vec::new();

        let answer = bumper().call(&count, json!({ "by": 0 }), DAY, CLAUDE, &mut notices);

        assert_eq!(answer, Ok(json!({ "total": 2, "changed": false })));
        assert_eq!(notices, []);
    }

    #[test]
    fn a_refused_write_is_its_message_and_bad_arguments_are_bad_arguments() {
        let count = std::cell::RefCell::new(8);
        let mut notices = Vec::new();

        let refused = bumper().call(&count, json!({ "by": 3 }), DAY, CLAUDE, &mut notices);
        let bad = bumper().call(&count, json!({ "by": "three" }), DAY, CLAUDE, &mut notices);

        assert_eq!(refused, Err(ToolFailure::Refused("11 is too many".into())));
        assert!(matches!(bad, Err(ToolFailure::BadArguments(_))), "{bad:?}");
        assert_eq!(*count.borrow(), 8, "nothing was written");
        assert_eq!(notices, []);
    }

    #[test]
    fn a_preview_is_the_changes_question_and_raises_nothing() {
        let count = std::cell::RefCell::new(2);

        assert_eq!(
            bumper().preview(&count, json!({ "by": 3 }), DAY, CLAUDE),
            Ok(Some("Bump the count to 5 in home.pldb?".to_string()))
        );
        assert_eq!(
            bumper().preview(&count, json!({ "by": 0 }), DAY, CLAUDE),
            Ok(None)
        );
        assert_eq!(
            *count.borrow(),
            2 + 3,
            "the dry run's ports are the caller's to drop"
        );
    }

    #[test]
    fn a_preview_meets_the_refusal_and_bad_arguments_the_call_would() {
        let count = std::cell::RefCell::new(8);

        assert_eq!(
            bumper().preview(&count, json!({ "by": 3 }), DAY, CLAUDE),
            Err(ToolFailure::Refused("11 is too many".into()))
        );
        assert!(matches!(
            bumper().preview(&count, json!({ "by": "three" }), DAY, CLAUDE),
            Err(ToolFailure::BadArguments(_))
        ));
    }

    #[test]
    fn a_write_tool_is_write_access_with_the_write_hints_and_its_row_schema_has_changed() {
        let tool = bumper();
        let descriptor = tool.descriptor();

        assert_eq!(descriptor.access, ToolAccess::Write);
        assert_eq!(
            descriptor.annotations,
            ToolAnnotations {
                read_only: false,
                destructive: Some(false),
                idempotent: Some(false),
                open_world: Some(false),
            }
        );
        assert!(descriptor.output_schema["properties"]["changed"].is_object());
        assert!(descriptor.output_schema["properties"]["total"].is_object());
        assert!(descriptor.input_schema["properties"]["note"].is_object());
    }

    #[test]
    fn a_bound_write_reaches_its_ports_through_the_holder() {
        struct Ledger {
            count: std::cell::RefCell<u32>,
        }
        let bound = bumper().bind(|ledger: &Ledger| &ledger.count);
        let ledger = Ledger {
            count: std::cell::RefCell::new(1),
        };

        let answer = bound.call(&ledger, json!({ "by": 1 }), DAY, CLAUDE, &mut Vec::new());

        assert_eq!(answer, Ok(json!({ "total": 2, "changed": true })));
        assert_eq!(*ledger.count.borrow(), 2);
    }

    #[derive(Deserialize)]
    struct Patched {
        #[serde(default)]
        note: Patch<String>,
    }

    #[test]
    fn a_patch_keeps_an_omitted_field_clears_a_null_and_sets_a_value() {
        let decode = |value: Value| -> Patch<String> {
            serde_json::from_value::<Patched>(value)
                .expect("a patch decodes")
                .note
        };

        assert_eq!(decode(json!({})), Patch::Keep);
        assert_eq!(decode(json!({ "note": null })), Patch::Clear);
        assert_eq!(
            decode(json!({ "note": "hi" })),
            Patch::Set("hi".to_string())
        );
        assert_eq!(Patch::Keep.merge(Some(1)), Some(1));
        assert_eq!(Patch::<u32>::Clear.merge(Some(1)), None);
        assert_eq!(Patch::Set(2).merge(Some(1)), Some(2));
    }

    /// A range input as a domain declares one: the shared range flattened beside its own field.
    #[derive(Debug, Deserialize, JsonSchema)]
    #[serde(deny_unknown_fields)]
    struct Ranged {
        #[serde(flatten)]
        range: DateRange,
        group: String,
    }

    fn ranged(value: Value) -> std::result::Result<Ranged, String> {
        serde_json::from_value(value).map_err(|error| error.to_string())
    }

    #[test]
    fn a_date_range_reads_its_from_and_to_inclusive_up_to_five_years() {
        let five_years = ranged(json!({ "from": "2021-01-01", "to": "2026-01-01", "group": "g" }))
            .expect("exactly 5 years is in range");
        let one_day = ranged(json!({ "from": "2026-01-01", "to": "2026-01-01", "group": "g" }))
            .expect("one day is in range");

        assert_eq!(five_years.range.start(), Date::ymd(2021, 1, 1));
        assert_eq!(five_years.range.end(), Date::ymd(2026, 1, 1));
        assert_eq!(one_day.group, "g");
    }

    #[test]
    fn a_reversed_or_too_long_range_is_refused_with_its_reason() {
        let reversed = ranged(json!({ "from": "2026-02-01", "to": "2026-01-01", "group": "g" }))
            .expect_err("reversed");
        let too_long = ranged(json!({ "from": "2021-01-01", "to": "2026-01-02", "group": "g" }))
            .expect_err("a day over 5 years");
        let missing = ranged(json!({ "to": "2026-01-02", "group": "g" })).expect_err("no from");

        assert!(reversed.contains("`from` is after `to`"), "{reversed}");
        assert!(too_long.contains("longer than 5 years"), "{too_long}");
        assert!(missing.contains("from"), "{missing}");
    }

    #[test]
    fn a_flattened_range_still_refuses_an_unknown_field() {
        let refused =
            ranged(json!({ "from": "2026-01-01", "to": "2026-01-31", "group": "g", "extra": 1 }))
                .expect_err("an unknown field");

        assert!(refused.contains("extra"), "{refused}");
    }

    #[test]
    fn a_flattened_range_is_shown_as_its_from_and_to_beside_the_inputs_fields() {
        let schema = schemars::schema_for!(Ranged).to_value();

        assert_eq!(schema["required"], json!(["from", "to", "group"]));
        assert_eq!(schema["properties"]["from"]["type"], "string");
        assert_eq!(
            schema["properties"]["to"]["description"],
            "The latest date, inclusive, `YYYY-MM-DD`, at most 5 years after `from`."
        );
        assert_eq!(schema["additionalProperties"], json!(false));
    }

    #[test]
    fn no_arguments_takes_an_empty_object_and_refuses_any_field() {
        let tool: AssistantTool<u32> = AssistantTool::read(
            "none",
            "Nothing.",
            "counts",
            |n: &u32, _: NoArguments, _| *n,
        );

        assert_eq!(
            tool.call(&4, json!({}), DAY).expect("no arguments"),
            json!(4)
        );
        assert!(tool.call(&4, json!({ "name": "x" }), DAY).is_err());
        let schema = &tool.descriptor().input_schema;
        assert_eq!(schema["title"], "NoArguments");
        assert_eq!(schema["description"], "Takes no arguments.");
    }

    #[test]
    fn an_assistant_unit_is_its_id_and_code_or_empty_on_a_hand_edited_file() {
        let aud = AssistantUnit::new(lib_core::UnitId::SEED_AUD, Some("AUD".to_string()));
        let gone = AssistantUnit::new(lib_core::UnitId::SEED_AUD, None);

        assert_eq!(
            serde_json::to_value(&aud).expect("a Unit encodes"),
            json!({ "id": lib_core::UnitId::SEED_AUD.to_string(), "code": "AUD" })
        );
        assert_eq!(gone.code, "");
        assert_eq!(
            AssistantUnit::missing(),
            AssistantUnit {
                id: String::new(),
                code: String::new()
            }
        );
    }

    /// An input checked as it decodes, as a domain's `*Input` is from its `*Arguments`.
    #[derive(Deserialize)]
    #[serde(try_from = "Count")]
    struct Even(u32);

    impl TryFrom<Count> for Even {
        type Error = String;

        fn try_from(count: Count) -> std::result::Result<Self, String> {
            if count.add.is_multiple_of(2) {
                Ok(Self(count.add))
            } else {
                Err("odd".to_string())
            }
        }
    }

    crate::shown_as_arguments!(Even, Count);

    #[test]
    fn a_checked_input_is_shown_as_the_arguments_it_decodes_from() {
        let tool: AssistantTool<u32> =
            AssistantTool::read("even", "Evens.", "counts", |_: &u32, even: Even, _| even.0);

        assert_eq!(
            tool.descriptor().input_schema,
            schemars::schema_for!(Count).to_value()
        );
        assert_eq!(tool.descriptor().input_schema["title"], "Count");
    }
}
