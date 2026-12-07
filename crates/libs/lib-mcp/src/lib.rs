//! The loopback MCP server an Assistant reads the open Ledger through (ADR-0068, ADR-0071): an
//! adapter crate holding only the transport. `rmcp`'s stateless Streamable HTTP service on `axum`
//! answers `POST /mcp` on `127.0.0.1:<port>`, behind a bearer check against the token hashes it was
//! last handed and `rmcp`'s Host and Origin checks. Each Assistant is shown and may call only the
//! tools its access per domain allows, served through `lib-viper`'s [`AssistantToolbox`], which
//! `lib-database` answers. It holds no rule and no text: [`McpServer`] answers `lib-assistant`'s
//! [`lib_assistant::AssistantServer`] port, and a tool error's text is a `lib-assistant` Message.
//!
//! [`AssistantToolbox`]: lib_viper::assistant::AssistantToolbox

mod auth;
mod error;
mod handler;
mod server;

pub use error::{Error, Result};
pub use server::McpServer;
