//! The Accounts page's default keys, built on `lib_viper`'s [`Keymap`]. Every command is one every
//! module shares, under its flat name from `lib_viper::keymap`; Accounts has none of its own.
//! `enter` is `select`, as it is on the Bills page, and opens the selected Account's ledger.
//! `new`, `edit` and `delete` are listed with an optional Argument (`accounts delete Home Loan`):
//! the palette sends the Account it names, resolved by the Shell (or the typed name for `new`),
//! the key the plain verb. `deactivate` and `reactivate` take
//! the same Argument, and with `accounts.toggle_inactive`, `search` and `accounts.balance_check` are
//! not built yet: their events do nothing until the Accounts page grows them, so their bindings are
//! marked `not_yet_built` and both Clients list them Unavailable as not yet built.

use lib_core::AccountId;
use lib_core::configuration::KeyBindingConfig;
use lib_list_cursor::Step;
use lib_viper::keymap::ArgumentValue;
use lib_viper::keymap::{
    ARROW_DOWN, ARROW_UP, Argument, Binding, DEACTIVATE, DELETE, EDIT, END, HALF_PAGE_DOWN,
    HALF_PAGE_UP, HOME, Keymap, MOVE_DOWN, MOVE_FIRST, MOVE_LAST, MOVE_UP, NEW, PAGE_DOWN, PAGE_UP,
    REACTIVATE, RecordKind, SEARCH, SELECT,
};

use crate::msg;
use crate::presenter::{AccountsCommand, AccountsPageEvent};

pub const TOGGLE_INACTIVE: &str = "accounts.toggle_inactive";
pub const BALANCE_CHECK: &str = "accounts.balance_check";

/// The Accounts page's commands, with today's keys. The arrow, Home/End and Page keys move as
/// `j`/`k`, `g g`/`G` and `ctrl+d`/`ctrl+u` do, each under its own name so an override can move it.
pub const ACCOUNTS_PAGE_BINDINGS: &[Binding<AccountsPageEvent>] = &[
    Binding::hidden(MOVE_DOWN, "j", AccountsPageEvent::Move(Step::Next)),
    Binding::hidden(MOVE_UP, "k", AccountsPageEvent::Move(Step::Prev)),
    Binding::hidden(MOVE_FIRST, "g g", AccountsPageEvent::Move(Step::First)),
    Binding::hidden(MOVE_LAST, "G", AccountsPageEvent::Move(Step::Last)),
    Binding::hidden(
        HALF_PAGE_DOWN,
        "ctrl+d",
        AccountsPageEvent::Move(Step::HalfPageDown),
    ),
    Binding::hidden(
        HALF_PAGE_UP,
        "ctrl+u",
        AccountsPageEvent::Move(Step::HalfPageUp),
    ),
    Binding::hidden(ARROW_DOWN, "down", AccountsPageEvent::Move(Step::Next)),
    Binding::hidden(ARROW_UP, "up", AccountsPageEvent::Move(Step::Prev)),
    Binding::hidden(HOME, "home", AccountsPageEvent::Move(Step::First)),
    Binding::hidden(END, "end", AccountsPageEvent::Move(Step::Last)),
    Binding::hidden(
        PAGE_DOWN,
        "pagedown",
        AccountsPageEvent::Move(Step::HalfPageDown),
    ),
    Binding::hidden(PAGE_UP, "pageup", AccountsPageEvent::Move(Step::HalfPageUp)),
    Binding::hidden(SELECT, "enter", AccountsPageEvent::OpenLedger),
    Binding::listed_with_argument(
        NEW,
        "n",
        AccountsPageEvent::New,
        typed_new,
        "accounts new",
        msg::accounts_command_new,
        NAME,
    ),
    Binding::listed_with_argument(
        EDIT,
        "e",
        AccountsPageEvent::Edit,
        typed_edit,
        "accounts edit",
        msg::accounts_command_edit,
        ACCOUNT,
    ),
    Binding::listed_with_argument(
        DELETE,
        "d",
        AccountsPageEvent::Delete(None),
        delete_named,
        "accounts delete",
        msg::accounts_command_delete,
        ACCOUNT,
    ),
    Binding::listed(
        DEACTIVATE,
        "a",
        AccountsPageEvent::Deactivate,
        "accounts deactivate",
        msg::accounts_command_deactivate,
    )
    .with_arguments(ACCOUNT)
    .not_yet_built(),
    Binding::listed(
        REACTIVATE,
        "r",
        AccountsPageEvent::Reactivate,
        "accounts reactivate",
        msg::accounts_command_reactivate,
    )
    .with_arguments(ACCOUNT)
    .not_yet_built(),
    Binding::hidden(TOGGLE_INACTIVE, "z a", AccountsPageEvent::ToggleInactive).not_yet_built(),
    Binding::hidden(SEARCH, "/", AccountsPageEvent::Filter).not_yet_built(),
    Binding::hidden(BALANCE_CHECK, "c", AccountsPageEvent::RecordBalanceCheck).not_yet_built(),
];

/// `accounts new`'s: the new Account's name, which the Add account Dialog opens with.
const NAME: &[Argument] = &[Argument {
    placeholder: "name",
    optional: true,
    preview: msg::accounts_argument_name_preview,
    values: &[],
    record: None,
}];

/// `accounts edit`'s and `delete`'s: the Account by name, the selected row when none is typed.
/// The Shell resolves the name, refusing one that names no Account.
const ACCOUNT: &[Argument] = &[Argument {
    placeholder: "account",
    optional: true,
    preview: msg::accounts_argument_account_preview,
    values: &[],
    record: Some(RecordKind::Account),
}];

fn typed_new(command: &'static str, arguments: &[ArgumentValue]) -> AccountsPageEvent {
    typed(
        command,
        AccountsCommand::New,
        ArgumentValue::first_text(arguments).to_string(),
    )
}

/// `accounts edit`: the Account named, as its row's **edit** opens it; with none named, the typed
/// Command, so an empty page's refusal reaches the status line.
fn typed_edit(command: &'static str, arguments: &[ArgumentValue]) -> AccountsPageEvent {
    match ArgumentValue::first_record(arguments) {
        Some(id) => AccountsPageEvent::EditRow(AccountId::from(id)),
        None => typed(command, AccountsCommand::Edit, String::new()),
    }
}

/// `accounts delete`: the Account named, `None` for the selected row as the key does.
fn delete_named(_command: &'static str, arguments: &[ArgumentValue]) -> AccountsPageEvent {
    AccountsPageEvent::Delete(ArgumentValue::first_record(arguments).map(AccountId::from))
}

/// The palette's event for a verb: the typed Command, so a name that fits no Account reaches the
/// status line, where the key's plain event acts on the selected row or stays silent.
fn typed(command: &'static str, verb: AccountsCommand, argument: String) -> AccountsPageEvent {
    AccountsPageEvent::Command {
        command: command.to_string(),
        verb,
        argument,
    }
}

/// The Accounts page's keymap under `config`'s overrides.
pub fn accounts_page_keymap(config: &KeyBindingConfig) -> Keymap<AccountsPageEvent> {
    Keymap::new(ACCOUNTS_PAGE_BINDINGS, config)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_default_chord_reaches_its_event() {
        let keymap = accounts_page_keymap(&KeyBindingConfig::default());

        assert_eq!(keymap.event("n"), Some(AccountsPageEvent::New));
        assert_eq!(keymap.event("e"), Some(AccountsPageEvent::Edit));
        assert_eq!(keymap.event("d"), Some(AccountsPageEvent::Delete(None)));
        assert_eq!(keymap.event("j"), Some(AccountsPageEvent::Move(Step::Next)));
        assert_eq!(
            keymap.event("g g"),
            Some(AccountsPageEvent::Move(Step::First))
        );
        assert_eq!(
            keymap.event("end"),
            Some(AccountsPageEvent::Move(Step::Last))
        );
        assert_eq!(keymap.event("enter"), Some(AccountsPageEvent::OpenLedger));
        assert_eq!(keymap.event("a"), Some(AccountsPageEvent::Deactivate));
        assert_eq!(keymap.event("r"), Some(AccountsPageEvent::Reactivate));
        assert_eq!(keymap.event("z a"), Some(AccountsPageEvent::ToggleInactive));
        assert_eq!(keymap.event("/"), Some(AccountsPageEvent::Filter));
        assert_eq!(
            keymap.event("c"),
            Some(AccountsPageEvent::RecordBalanceCheck)
        );
        assert_eq!(keymap.event("b"), None, "b is the Shell's sidebar toggle");
    }

    #[test]
    fn a_keybindings_override_moves_the_event_to_the_new_chord() {
        let keymap = accounts_page_keymap(&KeyBindingConfig::overriding("new", "a"));

        assert_eq!(keymap.event("a"), Some(AccountsPageEvent::New));
        assert_eq!(keymap.event("n"), None, "the default no longer binds");
        assert_eq!(keymap.chord(NEW), Some("a"));
        // `accounts.new` names no Accounts command: they all keep their flat names.
        let namespaced = accounts_page_keymap(&KeyBindingConfig::overriding("accounts.new", "x"));
        assert_eq!(namespaced.event("n"), Some(AccountsPageEvent::New));
    }

    #[test]
    fn the_verbs_are_listed_with_an_argument_and_the_palette_sends_the_account_named() {
        let keymap = accounts_page_keymap(&KeyBindingConfig::default());

        let listed: Vec<_> = keymap
            .bindings()
            .filter_map(|bound| match bound.palette {
                lib_viper::keymap::Palette::Listed {
                    name, arguments, ..
                } => Some((
                    bound.command,
                    name,
                    arguments
                        .iter()
                        .map(|argument| (argument.placeholder, argument.optional))
                        .collect::<Vec<_>>(),
                )),
                lib_viper::keymap::Palette::Hidden => None,
            })
            .collect();
        assert_eq!(
            listed,
            [
                (NEW, "accounts new", vec![("name", true)]),
                (EDIT, "accounts edit", vec![("account", true)]),
                (DELETE, "accounts delete", vec![("account", true)]),
                (DEACTIVATE, "accounts deactivate", vec![("account", true)]),
                (REACTIVATE, "accounts reactivate", vec![("account", true)]),
            ]
        );
        let home_loan = AccountId::seed(5);
        assert_eq!(
            keymap.palette_event(DELETE, &[ArgumentValue::Record(home_loan.row_id())]),
            Some(AccountsPageEvent::Delete(Some(home_loan)))
        );
        assert_eq!(
            keymap.palette_event(DELETE, &[]),
            Some(AccountsPageEvent::Delete(None)),
            "with none named, the selected row as the key does"
        );
        assert_eq!(
            keymap.palette_event(EDIT, &[ArgumentValue::Record(home_loan.row_id())]),
            Some(AccountsPageEvent::EditRow(home_loan))
        );
        assert_eq!(
            keymap.palette_event(NEW, &[ArgumentValue::Text("Rainy Day".to_string())]),
            Some(AccountsPageEvent::Command {
                command: "accounts new".to_string(),
                verb: AccountsCommand::New,
                argument: "Rainy Day".to_string(),
            })
        );
        assert_eq!(
            keymap.palette_event(EDIT, &[]),
            Some(AccountsPageEvent::Command {
                command: "accounts edit".to_string(),
                verb: AccountsCommand::Edit,
                argument: String::new(),
            }),
            "with no Argument the palette still sends the Command, for its refusals"
        );
    }

    #[test]
    fn the_verbs_are_described_by_the_accounts_messages() {
        crate::presenter::test_support::locale();
        let keymap = accounts_page_keymap(&KeyBindingConfig::default());
        let described: Vec<_> = keymap
            .listed()
            .map(|listed| (listed.description)())
            .collect();

        assert_eq!(
            described,
            [
                "add an Account",
                "edit an Account",
                "delete an Account and its Transactions",
                "hide an Account from new Transactions, keeping its history",
                "bring back a deactivated Account",
            ]
        );
    }
}
