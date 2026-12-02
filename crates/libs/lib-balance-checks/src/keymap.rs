//! The Balance checks page's default keys, built on `lib_viper`'s [`Keymap`]: `new`, `edit` and
//! `delete`, each under its shared flat name from `lib_viper::keymap`, as `docs/commands.md`'s
//! Balance checks table gives them.

use lib_core::configuration::KeyBindingConfig;
use lib_viper::keymap::{Argument, Binding, DELETE, EDIT, Keymap, NEW, RecordKind};

use crate::{BalanceChecksPageEvent, msg};

/// The Balance checks page's commands. A Client that hasn't built the page lists each one not yet
/// built, and running one shows the Balance checks placeholder.
pub const BALANCE_CHECKS_PAGE_BINDINGS: &[Binding<BalanceChecksPageEvent>] = &[
    Binding::listed_with_argument(
        NEW,
        "n",
        BalanceChecksPageEvent::New,
        |_, _| BalanceChecksPageEvent::New,
        "balance-checks new",
        msg::balance_checks_command_new,
        NEW_ARGUMENTS,
    ),
    Binding::listed(
        EDIT,
        "e",
        BalanceChecksPageEvent::Edit,
        "balance-checks edit",
        msg::balance_checks_command_edit,
    ),
    Binding::listed(
        DELETE,
        "d",
        BalanceChecksPageEvent::Delete,
        "balance-checks delete",
        msg::balance_checks_command_delete,
    ),
];

/// `balance-checks new`'s, each optional: the Account (a record), the statement's date and the
/// Balance it gives (values). The Shell resolves the Account; nothing reads them until the page is
/// built, so the Command stays not yet built.
const NEW_ARGUMENTS: &[Argument] = &[
    Argument {
        placeholder: "account",
        optional: true,
        preview: msg::balance_checks_argument_account_preview,
        values: &[],
        record: Some(RecordKind::Account),
    },
    Argument {
        placeholder: "date",
        optional: true,
        preview: msg::balance_checks_argument_date_preview,
        values: &[],
        record: None,
    },
    Argument {
        placeholder: "balance",
        optional: true,
        preview: msg::balance_checks_argument_balance_preview,
        values: &[],
        record: None,
    },
];

/// The Balance checks page's keymap under `config`'s overrides.
pub fn balance_checks_page_keymap(config: &KeyBindingConfig) -> Keymap<BalanceChecksPageEvent> {
    Keymap::new(BALANCE_CHECKS_PAGE_BINDINGS, config)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lib_viper::keymap::Palette;

    #[test]
    fn a_default_chord_reaches_its_event() {
        let keymap = balance_checks_page_keymap(&KeyBindingConfig::default());

        assert_eq!(keymap.event("n"), Some(BalanceChecksPageEvent::New));
        assert_eq!(keymap.event("e"), Some(BalanceChecksPageEvent::Edit));
        assert_eq!(keymap.event("d"), Some(BalanceChecksPageEvent::Delete));
        assert_eq!(keymap.event("i"), None, "the TUI's import is dropped");
    }

    #[test]
    fn a_keybindings_override_moves_the_event_to_the_new_chord() {
        let keymap = balance_checks_page_keymap(&KeyBindingConfig::overriding("new", "a"));

        assert_eq!(keymap.event("a"), Some(BalanceChecksPageEvent::New));
        assert_eq!(keymap.event("n"), None, "the default no longer binds");
        assert_eq!(keymap.chord(NEW), Some("a"));
    }

    #[test]
    fn the_commands_are_listed_as_the_reference_gives_them() {
        crate::test_support::locale();
        let keymap = balance_checks_page_keymap(&KeyBindingConfig::default());
        let listed: Vec<_> = keymap
            .bindings()
            .filter_map(|bound| match bound.palette {
                Palette::Listed {
                    name,
                    description,
                    arguments,
                    ..
                } => Some((
                    name,
                    bound.chord,
                    description(),
                    arguments
                        .iter()
                        .map(|a| (a.placeholder, a.optional, (a.preview)()))
                        .collect::<Vec<_>>(),
                )),
                Palette::Hidden => None,
            })
            .collect();
        assert_eq!(
            listed,
            [
                (
                    "balance-checks new",
                    "n",
                    "record what a statement says an Account's Balance is".to_string(),
                    vec![
                        ("account", true, "Everyday Spending".to_string()),
                        ("date", true, "2026-06-30".to_string()),
                        ("balance", true, "1234.56".to_string()),
                    ]
                ),
                (
                    "balance-checks edit",
                    "e",
                    "edit the selected Balance Check".to_string(),
                    vec![]
                ),
                (
                    "balance-checks delete",
                    "d",
                    "delete the selected Balance Check".to_string(),
                    vec![]
                ),
            ]
        );
        assert_eq!(
            keymap.palette_event(
                NEW,
                &[lib_viper::keymap::ArgumentValue::Text(
                    "Everyday 2026-06-30 1234.56".to_string()
                )]
            ),
            Some(BalanceChecksPageEvent::New),
            "Arguments run as if left out until the page is built"
        );
        assert_eq!(
            keymap.palette_event(EDIT, &[]),
            Some(BalanceChecksPageEvent::Edit)
        );
        assert_eq!(
            keymap.palette_event(DELETE, &[]),
            Some(BalanceChecksPageEvent::Delete)
        );
    }
}
