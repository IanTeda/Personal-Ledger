//! Where the person is, as the Desktop names and draws it. The state machine itself, `NavState`
//! with its focus zones and input modes, is `lib-shell`'s, held by the Shell's Presenter (#826);
//! the Desktop adds each Noun's display name and the rail's drawn state.

use crate::settings::SettingsPlace;

pub use lib_shell::{ContextSelection, FocusZone, InputMode, Noun};

/// The rail state machine, its Back/Forward history holding snapshots of the Desktop's places in
/// Settings, its pages and its index (#1948), which the Settings frame owns (#1954).
pub type NavState = lib_shell::NavState<SettingsPlace>;

/// A [`Noun`]'s name as the Desktop shows it, a Message: the Noun itself is `lib-shell`'s.
pub trait NounLabel {
    /// The noun's display name in the Locale in effect, in sentence case.
    fn label(self) -> String;
}

impl NounLabel for Noun {
    fn label(self) -> String {
        match self {
            Noun::Dashboard => lib_locale::msg::nav_dashboard(),
            Noun::Transactions => lib_locale::msg::nav_transactions(),
            Noun::Documents => crate::msg::desktop_nav_documents(),
            Noun::Notifications => crate::msg::desktop_nav_notifications(),
            Noun::Cash => crate::msg::desktop_nav_cash(),
            Noun::Inventory => crate::msg::desktop_nav_inventory(),
            Noun::Loans => crate::msg::desktop_nav_loans(),
            Noun::CreditCards => crate::msg::desktop_nav_credit_cards(),
            Noun::Investments => crate::msg::desktop_nav_investments(),
            Noun::Bills => lib_locale::msg::nav_bills(),
            Noun::Budgets => lib_locale::msg::nav_budgets(),
            Noun::Reports => lib_locale::msg::nav_reports(),
            Noun::Settings => lib_locale::msg::nav_settings(),
            Noun::Accounts => lib_locale::msg::nav_accounts(),
            Noun::Categories => lib_locale::msg::nav_categories(),
            Noun::Tags => lib_locale::msg::nav_tags(),
            Noun::Payees => lib_locale::msg::nav_payees(),
            Noun::BalanceChecks => lib_locale::msg::nav_balance_checks(),
        }
    }
}

/// The primary rail's drawn states, which the Shell's Presenter picks (ADR-0042).
pub use lib_shell::RailMode;
