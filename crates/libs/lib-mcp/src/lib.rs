//! The Assistant host both Clients share (ADR-0068, ADR-0071): the loopback MCP server an Assistant
//! reads the open Ledger through, the device's answers to `lib-assistant`'s ports over `lib-config`
//! (`device.rs`), and the [`AssistantHosting`] the AI assistants page is hosted over; each Client
//! keeps only its clipboard. The transport: `rmcp`'s stateless Streamable HTTP service on `axum`
//! answers `POST /mcp` on `127.0.0.1:<port>`, behind a bearer check against the token hashes it was
//! last handed and `rmcp`'s Host and Origin checks. Each Assistant is shown and may call only the
//! tools its access per domain allows, served through `lib-viper`'s [`AssistantToolbox`], which
//! `lib-database` answers, and the device's tools, served through the [`DeviceToolbox`] a Client
//! may hand in beside it, as each Assistant's device settings allow (ADR-0079). It holds no rule
//! and no text: [`McpServer`] answers `lib-assistant`'s
//! [`lib_assistant::AssistantServer`] port, and a tool error's text is a `lib-assistant` Message.
//! A write tool's call is sent to the Client's main thread as a [`WriteCall`] (ADR-0074), once an
//! Assistant on Ask each time has had it approved through elicitation (ADR-0073).
//!
//! [`AssistantToolbox`]: lib_viper::assistant::AssistantToolbox
//! [`DeviceToolbox`]: lib_viper::assistant::DeviceToolbox

mod approval;
mod auth;
mod device;
mod error;
mod handler;
mod hosting;
mod served;
mod server;
#[cfg(test)]
mod test_support;
mod used;
mod write;

pub use device::{ConfAssistantsFile, ConfSwitch, OsTokenMint};
pub use error::{Error, Result};
pub use hosting::AssistantHosting;
pub use server::McpServer;
pub use used::{UseSender, Uses, use_channel};
pub use write::{WRITE_WAIT, WriteCall, WriteCalls, WriteSender, write_channel};
