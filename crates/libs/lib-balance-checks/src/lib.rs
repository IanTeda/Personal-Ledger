//! Balance checks: what a statement says an Account's Balance is on a day, and whether the Ledger
//! agrees (`GLOSSARY.md`'s Balance Check). A VIPER module (`docs/development/viper-architecture.md`)
//! that so far holds only the page's events ([`BalanceChecksPageEvent`]), its keymap (`keymap`)
//! and its Messages (`msg`), so a Client lists `:balance-checks new`, `edit` and `delete` before it
//! builds the screen (#1605). No Presenter, Interactor or port yet; the Desktop shows the Balance
//! checks placeholder and lists every Command not yet built. No UI toolkit and no I/O.

mod error;
pub mod keymap;
pub mod msg;

pub use error::{Error, Result};

/// What the Balance checks page's keys and Commands ask for. Nothing handles them yet: a Client
/// that hasn't built the page lists them not yet built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BalanceChecksPageEvent {
    /// Record a new Balance Check.
    New,
    /// Edit the selected Balance Check.
    Edit,
    /// Delete the selected Balance Check.
    Delete,
}

#[cfg(test)]
pub(crate) mod test_support {
    /// Composes this crate's layer into the process Locale, which every test that reads text
    /// needs: the first explicit `init` wins, so each test calls it before reading any.
    pub fn locale() {
        lib_locale::init_with_layers("en-US", &[crate::msg::LAYER]);
    }
}
