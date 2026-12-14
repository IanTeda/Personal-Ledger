//! Assistant Access as a VIPER module (`docs/development/viper-architecture.md`, ADR-0071): an
//! Assistant's model with its access per domain (ADR-0070) and its token, kept only as a SHA-256
//! hash (ADR-0067, `entity`), the ports it reads and writes the device through (`protocols`), the
//! Add and Revoke assistant and Rotate token Interactors (`interactor`), in-memory ports and a fixed mint for
//! tests (`fake`), the checks every `AssistantsFile` keeps (`contract`), and the MCP server's port,
//! its types and the Messages its tool errors carry (`server`), which `lib-mcp` answers, and the
//! AI assistants page's and its Add and Revoke assistant Dialogs' Presenters (`presenter`)
//! with the page's keys (`keymap`), which both Clients host (#1754).
//!
//! Toolkit-free and I/O-free: `lib-config` owns the configuration files, and each Client answers
//! [`AssistantsFile`] over it, [`TokenMint`] over the OS random source, and the page's other ports.

#[cfg(any(test, feature = "test-support"))]
#[expect(
    clippy::expect_used,
    reason = "a contract check is test code a consumer runs, and fails by panicking as a test does"
)]
pub mod contract;
mod entity;
mod error;
pub mod fake;
pub mod interactor;
pub mod keymap;
pub mod msg;
pub mod presenter;
pub mod protocols;
mod server;

pub use entity::{
    Access, AccessLevels, Approval, Assistant, AssistantPermission, AssistantSource, Chmod,
    DeviceAssistants, Refusal, RefusedFile, Token, TokenHash, name_key,
};
pub use error::{Error, Result};
pub use interactor::{
    AddAssistant, Added, ChangePort, RecordUses, RevokeAssistant, RotateToken, Rotated,
};
pub use protocols::{
    AssistantChange, AssistantDomain, AssistantPermissions, AssistantPorts, AssistantServer,
    AssistantsDialog, AssistantsFile, AssistantsOutcome, AssistantsRouter, Clipboard,
    DeviceOffering, PermissionReader, PermissionsOutcome, PermissionsPorts, PermissionsRouter,
    ServerSwitch, TokenMint,
};
pub use server::{
    DeviceAccess, Reason, ServedAssistant, ServerStatus, no_permission_message,
    tool_failure_message,
};
