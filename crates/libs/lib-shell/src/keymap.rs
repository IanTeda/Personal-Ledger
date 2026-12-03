//! The global keymap: the keys the Shell answers on every View, recast from the Desktop's old
//! `route_key` as `lib-viper` bindings under flat command names, so `[keybindings]` overrides
//! them as it does any module's (#820, story 9).
//!
//! Its commands come in two kinds. Most the Shell keeps: it takes their keys before any View or
//! module sees them (`?`, `:`, the sidebar toggle, `shift+tab`, `esc`, `ctrl+w` and every `g`
//! jump), and a module's default never sits on one (each bin's clash test checks). The rest it
//! falls back on ([`ShellCommand::falls_back`]): focus `tab`, `a`, list movement and `enter`, which
//! the focused module's keymap or View takes first, so a list's own `tab` or `a` wins. The
//! movement commands keep the flat names every module's keymap binds, so one override moves a list
//! and the rails alike.
//!
//! A sequence (`g d`) is bound as one chord. Its first key is a prefix: the Shell waits for the next
//! key, and the Client's timer ends the wait with [`crate::ShellInput::PrefixExpired`].

use lib_core::configuration::KeyBindingConfig;
use lib_list_cursor::Step;
use lib_viper::keymap::{
    ARROW_DOWN, ARROW_UP, BACK, BACK_DEFAULT, Binding, END, HALF_PAGE_DOWN, HALF_PAGE_UP, HOME,
    Keymap, MOVE_DOWN, MOVE_FIRST, MOVE_LAST, MOVE_UP, PAGE_DOWN, PAGE_UP, SELECT,
};

use lib_locale::msg;

use crate::navigation::Noun;

/// `:open`. Not `open`, which a module may bind for its own row.
pub const OPEN_LEDGER: &str = "open_ledger";
/// `:new`. Not `new`, every module's add key, so rebinding one leaves the other alone.
pub const NEW_LEDGER: &str = "new_ledger";
pub const CLOSE_LEDGER: &str = "close_ledger";
pub const EXIT: &str = "exit";
pub const HELP: &str = "help";
/// The palette. Named as `[keybindings]` already names it for the TUI.
pub const OPEN_COMMAND_POPUP: &str = "open_command_popup";
/// `:sidebar toggle`, named as the Command is, with no fallback to its old `toggle_rail` (#1576).
pub const TOGGLE_RAIL: &str = "sidebar_toggle";
pub use lib_viper::keymap::FOCUS_NEXT;
pub const FOCUS_PREVIOUS: &str = "focus_previous";
pub const INSERT: &str = "insert";
pub const TOAST_HISTORY: &str = "toast_history";
pub const TOASTS_TOGGLE: &str = "toasts_toggle";
pub const TOASTS_TEST: &str = "toasts_test";
pub const UNDO: &str = "undo";
pub const REDO: &str = "redo";
pub const JUMP_DASHBOARD: &str = "jump_dashboard";
pub const JUMP_TRANSACTIONS: &str = "jump_transactions";
pub const JUMP_DOCUMENTS: &str = "jump_documents";
pub const JUMP_NOTIFICATIONS: &str = "jump_notifications";
pub const JUMP_CASH: &str = "jump_cash";
pub const JUMP_INVENTORY: &str = "jump_inventory";
pub const JUMP_LOANS: &str = "jump_loans";
pub const JUMP_CREDIT_CARDS: &str = "jump_credit_cards";
pub const JUMP_INVESTMENTS: &str = "jump_investments";
pub const JUMP_BILLS: &str = "jump_bills";
pub const JUMP_BUDGETS: &str = "jump_budgets";
pub const JUMP_REPORTS: &str = "jump_reports";
pub const JUMP_SETTINGS: &str = "jump_settings";
pub const JUMP_ACCOUNTS: &str = "jump_accounts";
pub const JUMP_CATEGORIES: &str = "jump_categories";
pub const JUMP_TAGS: &str = "jump_tags";
pub const JUMP_PAYEES: &str = "jump_payees";
pub const JUMP_BALANCE_CHECKS: &str = "jump_balance_checks";

/// A global key's command, as the Shell's Presenter hands it to the root Router.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellCommand {
    /// `:open`: the file explorer, to open a Ledger file.
    Open,
    /// `:new`: the file explorer, to create a Ledger file.
    New,
    /// `:close`: closes the Open Ledger and lands on the Dashboard with no history.
    Close,
    /// `:exit`: quits the app.
    Exit,
    /// Opens the Help Dialog.
    Help,
    /// Opens the command palette.
    Command,
    ToggleRail,
    FocusPrevious,
    /// Backs out of whatever the View has open.
    Back,
    ToastHistory,
    /// Flips the Toasts Preference: show Toasts, or send them to the status line.
    ToastsToggle,
    /// Raises one Toast of each kind, a second apart.
    ToastsTest,
    /// Undoes the newest History entry.
    Undo,
    /// Redoes the History entry undone last.
    Redo,
    Jump(Noun),
    /// Settings › General's Data folder row: opens the file explorer to pick the Data folder, from
    /// any View, with or without a Ledger open. No key or Command runs it (#1576).
    ChangeDataFolder,
    /// Enters Insert mode.
    Insert,
    FocusNext,
    Move(Step),
    /// Activates the focused row.
    Select,
}

impl ShellCommand {
    /// Whether the Shell takes this command's key only once the focused module or View has
    /// declined it, so a list may bind it for itself.
    pub fn falls_back(self) -> bool {
        matches!(
            self,
            Self::Insert | Self::FocusNext | Self::Move(_) | Self::Select
        )
    }

    /// Whether running this command needs a Ledger open (#977, `docs/commands.md`'s Ledger
    /// column): `:close` and the Dashboard's jump, which read the Ledger, and a jump to any other
    /// Noun by [`Noun::needs_ledger`]. The rest run with none open.
    pub fn needs_ledger(self) -> bool {
        match self {
            Self::Close | Self::Jump(Noun::Dashboard) => true,
            Self::Jump(noun) => noun.needs_ledger(),
            _ => false,
        }
    }
}

/// The global keymap's commands with their default keys, in `docs/commands.md`'s order: the
/// Ledger, Navigation and Help, Toasts and the Dashboard tables, then the jumps the later tables
/// own. A Command with no Shortcut key there is unbound unless `[keybindings]` sets one, and a key
/// with no Command is hidden. The ones the Shell falls back on are a list's movement and `enter`,
/// focus `tab`, and `insert`.
pub const GLOBAL_BINDINGS: &[Binding<ShellCommand>] = &[
    Binding::listed(
        OPEN_LEDGER,
        "",
        ShellCommand::Open,
        "open",
        msg::command_open,
    ),
    Binding::listed(NEW_LEDGER, "", ShellCommand::New, "new", msg::command_new),
    Binding::listed(
        CLOSE_LEDGER,
        "",
        ShellCommand::Close,
        "close",
        msg::command_close,
    ),
    Binding::listed(
        EXIT,
        "ctrl+w",
        ShellCommand::Exit,
        "exit",
        msg::command_exit,
    ),
    Binding::listed(HELP, "?", ShellCommand::Help, "help", msg::command_help),
    Binding::listed(
        TOGGLE_RAIL,
        "b",
        ShellCommand::ToggleRail,
        "sidebar toggle",
        msg::command_sidebar_toggle,
    ),
    Binding::hidden(OPEN_COMMAND_POPUP, ":", ShellCommand::Command),
    Binding::hidden(BACK, BACK_DEFAULT, ShellCommand::Back),
    Binding::hidden(SELECT, "enter", ShellCommand::Select),
    Binding::hidden(INSERT, "a", ShellCommand::Insert),
    Binding::hidden(FOCUS_NEXT, "tab", ShellCommand::FocusNext),
    Binding::hidden(FOCUS_PREVIOUS, "shift+tab", ShellCommand::FocusPrevious),
    Binding::hidden(UNDO, "u", ShellCommand::Undo),
    Binding::hidden(REDO, "ctrl+r", ShellCommand::Redo),
    Binding::hidden(MOVE_DOWN, "j", ShellCommand::Move(Step::Next)),
    Binding::hidden(ARROW_DOWN, "down", ShellCommand::Move(Step::Next)),
    Binding::hidden(MOVE_UP, "k", ShellCommand::Move(Step::Prev)),
    Binding::hidden(ARROW_UP, "up", ShellCommand::Move(Step::Prev)),
    Binding::hidden(MOVE_FIRST, "g g", ShellCommand::Move(Step::First)),
    Binding::hidden(HOME, "home", ShellCommand::Move(Step::First)),
    Binding::hidden(MOVE_LAST, "G", ShellCommand::Move(Step::Last)),
    Binding::hidden(END, "end", ShellCommand::Move(Step::Last)),
    Binding::hidden(
        HALF_PAGE_DOWN,
        "ctrl+d",
        ShellCommand::Move(Step::HalfPageDown),
    ),
    Binding::hidden(
        PAGE_DOWN,
        "pagedown",
        ShellCommand::Move(Step::HalfPageDown),
    ),
    Binding::hidden(HALF_PAGE_UP, "ctrl+u", ShellCommand::Move(Step::HalfPageUp)),
    Binding::hidden(PAGE_UP, "pageup", ShellCommand::Move(Step::HalfPageUp)),
    Binding::listed(
        TOAST_HISTORY,
        "",
        ShellCommand::ToastHistory,
        "toasts",
        msg::command_toast_history,
    ),
    Binding::listed(
        TOASTS_TOGGLE,
        "",
        ShellCommand::ToastsToggle,
        "toasts toggle",
        msg::command_toasts_toggle,
    ),
    Binding::listed(
        TOASTS_TEST,
        "",
        ShellCommand::ToastsTest,
        "toasts test",
        msg::command_toasts_test,
    ),
    Binding::listed(
        JUMP_DASHBOARD,
        "g d",
        ShellCommand::Jump(Noun::Dashboard),
        "dashboard",
        msg::command_jump_dashboard,
    ),
    // The screens not yet built have no `g` jump until they are built (#1576, #1594: Inventory and
    // Reports too).
    Binding::listed(
        JUMP_CASH,
        "",
        ShellCommand::Jump(Noun::Cash),
        "cash",
        msg::command_jump_cash,
    ),
    Binding::listed(
        JUMP_CREDIT_CARDS,
        "",
        ShellCommand::Jump(Noun::CreditCards),
        "credit-cards",
        msg::command_jump_credit_cards,
    ),
    Binding::listed(
        JUMP_INVESTMENTS,
        "",
        ShellCommand::Jump(Noun::Investments),
        "investments",
        msg::command_jump_investments,
    ),
    Binding::listed(
        JUMP_LOANS,
        "",
        ShellCommand::Jump(Noun::Loans),
        "loans",
        msg::command_jump_loans,
    ),
    Binding::listed(
        JUMP_NOTIFICATIONS,
        "",
        ShellCommand::Jump(Noun::Notifications),
        "notifications",
        msg::command_jump_notifications,
    ),
    Binding::listed(
        JUMP_TRANSACTIONS,
        "g t",
        ShellCommand::Jump(Noun::Transactions),
        "transactions",
        msg::command_jump_transactions,
    ),
    Binding::listed(
        JUMP_DOCUMENTS,
        "g f",
        ShellCommand::Jump(Noun::Documents),
        "documents",
        msg::command_jump_documents,
    ),
    Binding::listed(
        JUMP_INVENTORY,
        "",
        ShellCommand::Jump(Noun::Inventory),
        "inventory",
        msg::command_jump_inventory,
    ),
    Binding::listed(
        JUMP_BILLS,
        "g w",
        ShellCommand::Jump(Noun::Bills),
        "bills",
        msg::command_jump_bills,
    ),
    Binding::listed(
        JUMP_BUDGETS,
        "g b",
        ShellCommand::Jump(Noun::Budgets),
        "budgets",
        msg::command_jump_budgets,
    ),
    Binding::listed(
        JUMP_REPORTS,
        "",
        ShellCommand::Jump(Noun::Reports),
        "reports",
        msg::command_jump_reports,
    ),
    Binding::listed(
        JUMP_SETTINGS,
        "g s",
        ShellCommand::Jump(Noun::Settings),
        "settings",
        msg::command_jump_settings,
    ),
    // The screens a Client may not have built yet keep their reference keys, and a Client that
    // hasn't built one shows its placeholder (ADR-0065's 2026-12-02 amendment).
    Binding::listed(
        JUMP_ACCOUNTS,
        "g a",
        ShellCommand::Jump(Noun::Accounts),
        "accounts",
        msg::command_jump_accounts,
    ),
    Binding::listed(
        JUMP_CATEGORIES,
        "g c",
        ShellCommand::Jump(Noun::Categories),
        "categories",
        msg::command_jump_categories,
    ),
    Binding::listed(
        JUMP_TAGS,
        "",
        ShellCommand::Jump(Noun::Tags),
        "tags",
        msg::command_jump_tags,
    ),
    Binding::listed(
        JUMP_PAYEES,
        "",
        ShellCommand::Jump(Noun::Payees),
        "payees",
        msg::command_jump_payees,
    ),
    Binding::listed(
        JUMP_BALANCE_CHECKS,
        "g k",
        ShellCommand::Jump(Noun::BalanceChecks),
        "balance-checks",
        msg::command_jump_balance_checks,
    ),
];

/// The global keymap under `config`'s overrides.
pub fn global_keymap(config: &KeyBindingConfig) -> Keymap<ShellCommand> {
    Keymap::new(GLOBAL_BINDINGS, config)
}

/// Whether the Shell takes some key of `chord` before any View sees it, under `keymap`: a kept
/// command's chord, or a sequence whose first key is a prefix but which the keymap doesn't bind to
/// a command it falls back on. A module default must not be one.
pub fn keeps(keymap: &Keymap<ShellCommand>, chord: &str) -> bool {
    if let Some(command) = keymap.event(chord) {
        return !command.falls_back();
    }
    let first = chord.split(' ').next().unwrap_or(chord);
    keymap.is_prefix(first) || (first != chord && keeps(keymap, first))
}

#[cfg(test)]
mod tests {
    use super::*;
    use lib_viper::keymap::Palette;

    #[test]
    fn needs_ledger_is_close_the_dashboard_and_the_nouns_own_rule() {
        assert!(ShellCommand::Close.needs_ledger());
        assert!(ShellCommand::Jump(Noun::Dashboard).needs_ledger());
        assert!(ShellCommand::Jump(Noun::Accounts).needs_ledger());
        assert!(!ShellCommand::Jump(Noun::Settings).needs_ledger());
        assert!(!ShellCommand::Help.needs_ledger());
        assert!(!ShellCommand::Open.needs_ledger());
    }

    #[test]
    fn the_keybindings_defaults_agree_with_every_global_default() {
        let keymap = global_keymap(&KeyBindingConfig::default());

        for binding in GLOBAL_BINDINGS {
            assert_eq!(
                keymap.chord(binding.command),
                Some(binding.chord),
                "{}",
                binding.command
            );
        }
    }

    #[test]
    fn a_kept_key_is_kept_and_a_fallback_key_is_a_lists_to_take() {
        let keymap = global_keymap(&KeyBindingConfig::default());

        for chord in [
            "b",
            "?",
            ":",
            "shift+tab",
            "esc",
            "ctrl+w",
            "u",
            "ctrl+r",
            "g",
            "g x",
            "g d",
            "b x",
        ] {
            assert!(keeps(&keymap, chord), "{chord}");
        }
        for chord in [
            "a", "tab", "j", "down", "g g", "G", "home", "pagedown", "enter", "B", "n", "/",
            "ctrl+l",
        ] {
            assert!(!keeps(&keymap, chord), "{chord}");
        }
    }

    /// Each listed Command's palette name, key and Arguments, in binding order.
    fn listed(keymap: &Keymap<ShellCommand>) -> Vec<(&'static str, String, Vec<&'static str>)> {
        keymap
            .bindings()
            .filter_map(|bound| match bound.palette {
                Palette::Listed {
                    name, arguments, ..
                } => Some((
                    name,
                    bound.chord.to_string(),
                    arguments
                        .iter()
                        .map(|argument| argument.placeholder)
                        .collect(),
                )),
                Palette::Hidden => None,
            })
            .collect()
    }

    #[test]
    fn the_palette_lists_the_command_references_shell_commands_under_their_keys() {
        let keymap = global_keymap(&KeyBindingConfig::default());
        let rows = listed(&keymap);
        let row = |name: &'static str, key: &'static str, arguments: &'static [&'static str]| {
            (
                rows.iter()
                    .find(|(listed, ..)| *listed == name)
                    .unwrap_or_else(|| panic!("{name} is listed"))
                    .clone(),
                (name, key, arguments),
            )
        };

        for (actual, (name, key, arguments)) in [
            row("open", "", &[]),
            row("new", "", &[]),
            row("close", "", &[]),
            row("exit", "ctrl+w", &[]),
            row("help", "?", &[]),
            row("sidebar toggle", "b", &[]),
            row("toasts", "", &[]),
            row("toasts toggle", "", &[]),
            row("toasts test", "", &[]),
            row("dashboard", "g d", &[]),
            row("cash", "", &[]),
            row("credit-cards", "", &[]),
            row("investments", "", &[]),
            row("loans", "", &[]),
            row("notifications", "", &[]),
            row("accounts", "g a", &[]),
            row("categories", "g c", &[]),
            row("tags", "", &[]),
            row("payees", "", &[]),
            row("balance-checks", "g k", &[]),
        ] {
            assert_eq!(actual, (name, key.to_string(), arguments.to_vec()));
        }
    }

    #[test]
    fn the_dropped_commands_are_not_listed_and_their_kept_keys_are_hidden() {
        let keymap = global_keymap(&KeyBindingConfig::default());
        let names: Vec<_> = listed(&keymap).into_iter().map(|(name, ..)| name).collect();
        for dropped in [
            "search",
            "data",
            "messages",
            "dismiss",
            "dismiss all",
            "focus-next",
            "focus-previous",
            "undo",
            "redo",
            "toggle-rail",
            "toasts on",
            "toasts off",
        ] {
            assert!(!names.contains(&dropped), "{dropped} is listed");
        }
        for (chord, command) in [
            ("tab", ShellCommand::FocusNext),
            ("shift+tab", ShellCommand::FocusPrevious),
            ("u", ShellCommand::Undo),
            ("ctrl+r", ShellCommand::Redo),
            ("esc", ShellCommand::Back),
            ("enter", ShellCommand::Select),
            (":", ShellCommand::Command),
        ] {
            assert_eq!(keymap.event(chord), Some(command), "{chord}");
        }
        for chord in ["/", "ctrl+l", "g n", "g i"] {
            assert_eq!(keymap.event(chord), None, "{chord}");
        }
    }

    #[test]
    fn g_a_and_g_c_jump_to_accounts_and_categories() {
        let keymap = global_keymap(&KeyBindingConfig::default());

        assert_eq!(
            keymap.event("g a"),
            Some(ShellCommand::Jump(Noun::Accounts))
        );
        assert_eq!(
            keymap.event("g c"),
            Some(ShellCommand::Jump(Noun::Categories))
        );
        assert!(keeps(&keymap, "g a"));
    }

    #[test]
    fn g_k_jumps_to_balance_checks() {
        let keymap = global_keymap(&KeyBindingConfig::default());

        assert_eq!(
            keymap.event("g k"),
            Some(ShellCommand::Jump(Noun::BalanceChecks))
        );
        assert_eq!(keymap.chord(JUMP_BALANCE_CHECKS), Some("g k"));
    }

    #[test]
    fn open_and_new_take_no_path() {
        let keymap = global_keymap(&KeyBindingConfig::default());

        for command in [OPEN_LEDGER, NEW_LEDGER] {
            let arguments = keymap.bindings().find_map(|bound| match bound.palette {
                Palette::Listed { arguments, .. } if bound.command == command => Some(arguments),
                _ => None,
            });
            assert_eq!(arguments.map(<[_]>::len), Some(0), "{command}");
        }
        assert_eq!(
            keymap.palette_event(OPEN_LEDGER, &[]),
            Some(ShellCommand::Open)
        );
        assert_eq!(
            keymap.palette_event(NEW_LEDGER, &[]),
            Some(ShellCommand::New)
        );
    }

    #[test]
    fn sidebar_toggle_rebinds_the_sidebar_key_and_toggle_rail_no_longer_does() {
        let keymap = global_keymap(&KeyBindingConfig::overriding("sidebar_toggle", "ctrl+b"));
        assert_eq!(keymap.event("ctrl+b"), Some(ShellCommand::ToggleRail));
        assert_eq!(keymap.event("b"), None);

        let keymap = global_keymap(&KeyBindingConfig::overriding("toggle_rail", "ctrl+b"));
        assert_eq!(keymap.event("ctrl+b"), None);
        assert_eq!(keymap.event("b"), Some(ShellCommand::ToggleRail));
    }

    #[test]
    fn an_override_moves_a_kept_key() {
        let keymap = global_keymap(&KeyBindingConfig::overriding(TOGGLE_RAIL, "ctrl+b"));

        assert!(keeps(&keymap, "ctrl+b"));
        assert!(!keeps(&keymap, "b"), "the default no longer binds");
    }
}
