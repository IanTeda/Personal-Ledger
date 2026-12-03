//! Where the Shell is: the [`Noun`] the primary rail selects and the [`ActiveView`] that owns the
//! keyboard, the page status and the main pane. Pure enums, moved from the Desktop's `navigation/`
//! (#820, Q5); the Clients keep what holds a toolkit's Entities and every display name, which is a
//! Message.

use lib_list_cursor::Step;
use serde::{Deserialize, Serialize};

use crate::keymap::ShellCommand;

/// One movement through whichever zone has focus: a rail or the View. The same keys mean different
/// things per zone, but the keys-to-intent mapping itself doesn't vary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Movement {
    Next,
    Prev,
    First,
    Last,
    HalfPageDown,
    HalfPageUp,
    Enter,
}

impl Movement {
    /// The movement a global command makes, `None` for one that isn't a movement.
    pub fn of(command: ShellCommand) -> Option<Self> {
        Some(match command {
            ShellCommand::Move(Step::Next) => Self::Next,
            ShellCommand::Move(Step::Prev) => Self::Prev,
            ShellCommand::Move(Step::First) => Self::First,
            ShellCommand::Move(Step::Last) => Self::Last,
            ShellCommand::Move(Step::HalfPageDown) => Self::HalfPageDown,
            ShellCommand::Move(Step::HalfPageUp) => Self::HalfPageUp,
            ShellCommand::Select => Self::Enter,
            _ => return None,
        })
    }

    /// The List Cursor step this movement makes, or `None` for `Enter`, which each list handles
    /// itself.
    pub fn step(self) -> Option<Step> {
        Some(match self {
            Self::Next => Step::Next,
            Self::Prev => Step::Prev,
            Self::First => Step::First,
            Self::Last => Step::Last,
            Self::HalfPageDown => Step::HalfPageDown,
            Self::HalfPageUp => Step::HalfPageUp,
            Self::Enter => return None,
        })
    }
}

/// The places the Shell can show: the thirteen the primary rail selects ([`Noun::ALL`]), and the
/// screens a Client may not have built yet, which a jump or Command still reaches (ADR-0065's
/// 2026-12-02 amendment). `Noun::default()` is `Dashboard`, the app's one home noun. Serializable,
/// since the Desktop keeps the noun across a restart. Its display name is a Message, so each
/// Client names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Noun {
    #[default]
    Dashboard,
    Transactions,
    Documents,
    Notifications,
    Cash,
    Inventory,
    Loans,
    CreditCards,
    Investments,
    Bills,
    Budgets,
    Reports,
    Settings,
    /// `:accounts` and `g a`: off the Desktop's rail until it is built.
    Accounts,
    /// `:categories` and `g c`: off the Desktop's rail until it is built.
    Categories,
    /// `:tags`: off the Desktop's rail until it is built.
    Tags,
    /// `:payees`: off the Desktop's rail until it is built.
    Payees,
    /// `:balance-checks` and `g k`: off the Desktop's rail until it is built.
    BalanceChecks,
}

impl Noun {
    /// Every noun on the primary rail, in its row order (top to bottom, skipping group
    /// headings and the divider, which aren't selectable rows). The screens not yet built that
    /// stay off the rail (Accounts, Categories, Tags, Payees, Balance checks) are left out.
    pub const ALL: [Noun; 13] = [
        Noun::Dashboard,
        Noun::Transactions,
        Noun::Documents,
        Noun::Notifications,
        Noun::Cash,
        Noun::Inventory,
        Noun::Loans,
        Noun::CreditCards,
        Noun::Investments,
        Noun::Bills,
        Noun::Budgets,
        Noun::Reports,
        Noun::Settings,
    ];

    /// The noun's rail row. A noun off the rail browses from the top row, since the rail has no
    /// row of its own for it.
    fn row_index(self) -> usize {
        Self::ALL
            .iter()
            .position(|noun| *noun == self)
            .unwrap_or_default()
    }

    /// The next row down. Clamps at the last row rather than wrapping -- `gg`/`G` are the
    /// handoff's own way to jump straight to the first/last row, which would be redundant if
    /// `j`/`k` also wrapped.
    pub fn next_row(self) -> Noun {
        Self::ALL[(self.row_index() + 1).min(Self::ALL.len() - 1)]
    }

    /// The next row up. See [`Self::next_row`] on why this clamps instead of wrapping.
    pub fn prev_row(self) -> Noun {
        Self::ALL[self.row_index().saturating_sub(1)]
    }

    pub fn first_row() -> Noun {
        Self::ALL[0]
    }

    pub fn last_row() -> Noun {
        Self::ALL[Self::ALL.len() - 1]
    }

    /// Whether this noun's context rail has any entities at all. Only `Dashboard`, `Bills`,
    /// `Budgets` and `Reports` keep one.
    ///
    /// The handoff's own state-machine section (rule 1's parenthetical) lists `Dashboard`
    /// alongside `Settings` as having none, but its "Context rail" component spec and its
    /// own accepted mockup both show Dashboard's context rail populated with the account
    /// roll-call ("On Dashboard it shows accounts") -- a real, visible, load-bearing context
    /// rail, not an absent one. Built against the concrete mockup, not the inconsistent
    /// prose: `Dashboard`'s "first entity" (rule 1) is the first account, same shape as any
    /// other noun with entities. See `docs/ux/desktop-mockups/README.md`'s "Where this differs from
    /// the handoff".
    ///
    /// `Transactions` has none (its table fills the pane, as its mockup shows), `Settings` has
    /// its own index rail instead, and the "not yet built" placeholder nouns have nothing to
    /// list. Accounts, Categories, Payees and Tags left the rail for Settings pages (#413), and
    /// took their context rails with them.
    pub fn has_context_entities(self) -> bool {
        matches!(
            self,
            Noun::Dashboard | Noun::Bills | Noun::Budgets | Noun::Reports
        )
    }

    /// Whether showing this noun needs a Ledger open (#977): every noun but the Dashboard, whose
    /// no Ledger open content offers `:open` and `:new`, and Settings, for its This device pages.
    /// A key or click onto such a noun is refused with none open, and the palette lists its jump
    /// Unavailable.
    pub fn needs_ledger(self) -> bool {
        !matches!(self, Noun::Dashboard | Noun::Settings)
    }

    /// Whether this noun is a "not yet built" placeholder view (#420): its jump is live, but the
    /// surface itself is a later map's work, Inventory and Reports among them. Accounts, Categories, Tags, Payees and Balance
    /// checks are also off the rail until built.
    pub fn is_placeholder(self) -> bool {
        matches!(
            self,
            Noun::Notifications
                | Noun::Cash
                | Noun::Inventory
                | Noun::Loans
                | Noun::CreditCards
                | Noun::Investments
                | Noun::Reports
                | Noun::Accounts
                | Noun::Categories
                | Noun::Tags
                | Noun::Payees
                | Noun::BalanceChecks
        )
    }
}

/// The View that owns the keyboard, the page status and the main pane. Derived from the [`Noun`],
/// the selected Settings page `P` and whether a CSV import is open, so a new View fails to compile
/// at every exhaustive `match` until it is handled (ADR-0016). `P` is the Client's Settings page,
/// whose names are its Messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveView<P> {
    Dashboard,
    Transactions,
    /// The CSV import step, which takes over the Transactions pane while it is open.
    Import,
    Documents,
    Bills,
    Budgets,
    /// Settings' index-versus-page focus stays in Settings domain code, not in this enum.
    Settings(P),
    /// A Noun whose surface is a later map's work (#420).
    Placeholder(Noun),
}

impl<P> ActiveView<P> {
    /// The Noun this View belongs to: the CSV import is part of Transactions, and every Settings
    /// page is part of Settings.
    pub fn noun(&self) -> Noun {
        match self {
            Self::Dashboard => Noun::Dashboard,
            Self::Transactions | Self::Import => Noun::Transactions,
            Self::Documents => Noun::Documents,
            Self::Bills => Noun::Bills,
            Self::Budgets => Noun::Budgets,
            Self::Settings(_) => Noun::Settings,
            Self::Placeholder(noun) => *noun,
        }
    }

    /// Where the View shows, which the Shell shows before a palette Command runs on it: the
    /// Transactions destination for the CSV import as for the list, since the Shell can't show the
    /// step, only the Noun it opens over.
    pub fn destination(self) -> crate::palette::Destination<P> {
        match self {
            Self::Settings(page) => crate::palette::Destination::Settings(page),
            view => crate::palette::Destination::Noun(view.noun()),
        }
    }

    /// Whether this View needs a Ledger open (#977): a Settings page by `settings_page`, which
    /// is the Client's own answer, and every other View, placeholders included.
    pub fn needs_ledger(self, settings_page: impl FnOnce(P) -> bool) -> bool {
        match self {
            Self::Settings(page) => settings_page(page),
            _ => true,
        }
    }

    pub fn derive(noun: Noun, settings_page: P, import_open: bool) -> Self {
        match noun {
            Noun::Dashboard => Self::Dashboard,
            Noun::Transactions if import_open => Self::Import,
            Noun::Transactions => Self::Transactions,
            Noun::Documents => Self::Documents,
            Noun::Bills => Self::Bills,
            Noun::Budgets => Self::Budgets,
            Noun::Settings => Self::Settings(settings_page),
            Noun::Notifications
            | Noun::Cash
            | Noun::Inventory
            | Noun::Loans
            | Noun::CreditCards
            | Noun::Investments
            | Noun::Reports
            | Noun::Accounts
            | Noun::Categories
            | Noun::Tags
            | Noun::Payees
            | Noun::BalanceChecks => Self::Placeholder(noun),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Client's Settings page, as far as these tests need one.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Page {
        General,
        Units,
    }

    #[test]
    fn a_view_needs_a_ledger_unless_its_settings_page_says_otherwise() {
        // The Settings page's answer is the Client's, passed in: `true` stands for a page needing one.
        assert!(ActiveView::Settings(true).needs_ledger(|page| page));
        assert!(!ActiveView::Settings(false).needs_ledger(|page| page));
        assert!(ActiveView::<bool>::Bills.needs_ledger(|_| false));
        assert!(ActiveView::<bool>::Placeholder(Noun::Accounts).needs_ledger(|_| false));
    }

    #[test]
    fn each_move_command_is_its_movement_and_the_step_comes_back() {
        for step in [
            Step::Next,
            Step::Prev,
            Step::First,
            Step::Last,
            Step::HalfPageDown,
            Step::HalfPageUp,
        ] {
            let movement = Movement::of(ShellCommand::Move(step));
            assert_eq!(movement.and_then(Movement::step), Some(step));
        }
        assert_eq!(Movement::of(ShellCommand::Select), Some(Movement::Enter));
        assert_eq!(Movement::of(ShellCommand::Help), None);
    }

    #[test]
    fn a_view_shows_at_its_noun_or_its_settings_page_and_the_import_at_transactions() {
        use crate::palette::Destination;
        assert_eq!(
            ActiveView::<Page>::Bills.destination(),
            Destination::Noun(Noun::Bills)
        );
        assert_eq!(
            ActiveView::<Page>::Import.destination(),
            Destination::Noun(Noun::Transactions)
        );
        assert_eq!(
            ActiveView::Settings(Page::Units).destination(),
            Destination::Settings(Page::Units)
        );
    }

    #[test]
    fn only_the_dashboard_and_settings_stand_without_a_ledger() {
        let standing: Vec<Noun> = Noun::ALL
            .into_iter()
            .filter(|noun| !noun.needs_ledger())
            .collect();
        assert_eq!(standing, [Noun::Dashboard, Noun::Settings]);
    }

    #[test]
    fn row_index_round_trips_every_noun() {
        for (index, noun) in Noun::ALL.into_iter().enumerate() {
            assert_eq!(noun.row_index(), index, "{noun:?} is listed more than once");
        }
    }

    #[test]
    fn only_dashboard_bills_budgets_and_reports_have_context_entities() {
        for noun in Noun::ALL {
            let expected = matches!(
                noun,
                Noun::Dashboard | Noun::Bills | Noun::Budgets | Noun::Reports
            );
            assert_eq!(noun.has_context_entities(), expected, "{noun:?}");
        }
    }

    #[test]
    fn noun_row_order_clamps_at_both_ends() {
        assert_eq!(Noun::Dashboard.prev_row(), Noun::Dashboard);
        assert_eq!(Noun::Settings.next_row(), Noun::Settings);
        assert_eq!(Noun::Dashboard.next_row(), Noun::Transactions);
        assert_eq!(Noun::Settings.prev_row(), Noun::Reports);
    }

    #[test]
    fn noun_first_and_last_row() {
        assert_eq!(Noun::first_row(), Noun::Dashboard);
        assert_eq!(Noun::last_row(), Noun::Settings);
    }

    #[test]
    fn import_only_takes_over_transactions() {
        assert_eq!(
            ActiveView::derive(Noun::Transactions, Page::General, true),
            ActiveView::Import
        );
        assert_eq!(
            ActiveView::derive(Noun::Transactions, Page::General, false),
            ActiveView::Transactions
        );
        // A stale import never leaks into another Noun.
        assert_eq!(
            ActiveView::derive(Noun::Bills, Page::General, true),
            ActiveView::Bills
        );
    }

    #[test]
    fn settings_carries_its_page_and_each_view_belongs_to_its_noun() {
        assert_eq!(
            ActiveView::derive(Noun::Settings, Page::Units, false),
            ActiveView::Settings(Page::Units)
        );
        for noun in Noun::ALL {
            assert_eq!(
                ActiveView::derive(noun, Page::General, true).noun(),
                noun,
                "{noun:?}"
            );
        }
    }

    #[test]
    fn the_screens_off_the_rail_are_placeholders_the_rail_leaves_out() {
        for noun in [Noun::Accounts, Noun::Categories, Noun::Tags, Noun::Payees] {
            assert!(noun.is_placeholder(), "{noun:?}");
            assert!(!Noun::ALL.contains(&noun), "{noun:?} is on the rail");
            assert_eq!(
                ActiveView::derive(noun, Page::General, false),
                ActiveView::Placeholder(noun)
            );
        }
    }

    #[test]
    fn balance_checks_is_a_placeholder_the_rail_leaves_out() {
        assert!(Noun::BalanceChecks.is_placeholder());
        assert!(Noun::BalanceChecks.needs_ledger());
        assert!(!Noun::ALL.contains(&Noun::BalanceChecks));
        assert_eq!(
            ActiveView::derive(Noun::BalanceChecks, Page::General, false),
            ActiveView::Placeholder(Noun::BalanceChecks)
        );
    }

    #[test]
    fn browsing_the_rail_from_a_noun_off_it_starts_at_the_top() {
        assert_eq!(Noun::Accounts.next_row(), Noun::Transactions);
        assert_eq!(Noun::Payees.prev_row(), Noun::Dashboard);
    }

    #[test]
    fn unbuilt_nouns_are_placeholders() {
        for noun in [
            Noun::Notifications,
            Noun::Cash,
            Noun::Inventory,
            Noun::Loans,
            Noun::CreditCards,
            Noun::Investments,
            Noun::Reports,
        ] {
            assert_eq!(
                ActiveView::derive(noun, Page::General, false),
                ActiveView::Placeholder(noun)
            );
        }
    }
}
