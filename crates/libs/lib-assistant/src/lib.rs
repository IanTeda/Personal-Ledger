//! Assistant Access as a VIPER module (`docs/development/viper-architecture.md`, ADR-0071): an
//! Assistant's model with its access per domain (ADR-0070) and its token, kept only as a SHA-256
//! hash (ADR-0067, `entity`), the ports it reads and writes the device through (`protocols`), the
//! Add, Edit and Revoke assistant Interactors (`interactor`), in-memory ports and a fixed mint for
//! tests (`fake`), and the checks every `AssistantsFile` keeps (`contract`). No Presenter yet: the
//! AI assistants page and its Dialogs come later on the map (#1735).
//!
//! Toolkit-free and I/O-free: `lib-config` owns `assistants.conf`, and each Client answers
//! [`AssistantsFile`] over it and [`TokenMint`] over the OS random source.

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
pub mod protocols;

pub use entity::{
    Access, AccessLevels, Assistant, AssistantDraft, AssistantId, Chmod, Token, TokenHash,
};
pub use error::{Error, Result};
pub use interactor::{AddAssistant, Added, EditAssistant, RevokeAssistant};
pub use protocols::{AssistantsFile, TokenMint};
