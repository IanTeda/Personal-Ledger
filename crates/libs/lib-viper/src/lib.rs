//! The generic types every VIPER module's Presenters and keymap use
//! (`docs/development/viper-architecture.md`): the Presenter contract each Presenter keeps
//! (`presenter`, ADR-0056), a module's keymap, the field, select and Dialog views its view models
//! are built from, the input, Router and keys a module Dialog's Presenter takes, and the Display
//! Preferences a Presenter draws with, the text-field model every text field edits through
//! (`text_field`, ADR-0063), and the select model every select chooses through (`select`,
//! ADR-0064), and the transport-free Assistant Tool descriptor each domain's `assistant.rs` declares
//! its tools with (`assistant`, ADR-0071).
//!
//! Its own crate rather than part of the first feature crate that needed them (`lib-units`), so
//! the next module imports them instead of copying them, and no feature crate depends on another
//! for them. Not a feature crate: it holds no domain, and like the feature crates it has no UI
//! toolkit and no I/O, so both Clients draw from it.

mod error;

pub mod assistant;
pub mod dialog;
pub mod display;
pub mod keymap;
pub mod presenter;
pub mod select;
pub mod text_field;
pub mod typed_back;
pub mod view;

pub use error::{Error, Result};
pub use text_field::{retyped, typed};
pub use typed_back::TypedBack;
