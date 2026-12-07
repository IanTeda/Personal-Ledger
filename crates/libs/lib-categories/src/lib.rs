//! Categories: the tree a Ledger's Splits and Bill Plans are filed under (`GLOSSARY.md`'s
//! Category). Only **leaf** Categories take Splits; a parent exists to roll up and to filter by.
//! Depth is capped at three levels, and a child is its parent's type.
//!
//! A VIPER module (`docs/development/viper-architecture.md`, #847, #859): the Entity with its tree
//! rules and sample seed (`entity`), one Interactor per intent (`interactor`), one Presenter per
//! View and Dialog (`presenter`), the ports and the `CategoriesRouter` (`protocols`), the page's
//! default keys (`keymap`) and its Messages (`msg`). `fake` holds the in-memory ports, the sample
//! seed and a recording Router; `contract` the checks both they and `lib-database`'s adapter keep
//! (#858). Delete re-points other domains' rows, so it and its Dialog are
//! `lib-category-deletion`'s (#1004, #1005); the page only asks its Router to open that Dialog.
//! No UI toolkit and no I/O; the Desktop draws the view models (`bin-desktop/src/categories/`).

pub mod assistant;
#[cfg(feature = "contract-tests")]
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

pub use entity::*;
pub use error::{Error, Result};
pub use protocols::{
    CategoriesDialog, CategoriesOutcome, CategoriesRouter, CategoryBudget, CategoryBudgetMonths,
    CategoryChange, CategoryHandover, CategoryRepository, CategorySavePorts, CategoryUsage,
    CategoryUse, Holdings, MonthlyBudget, ParentStop, SharedBudgetMonths, SharedCategories,
    SharedSavePorts, TypeChangeBlockers,
};
