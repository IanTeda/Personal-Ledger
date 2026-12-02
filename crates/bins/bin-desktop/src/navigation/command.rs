//! The command registry driving `lib-shell`'s palette Presenter (`lib_shell::palette`)
//! (`docs/ux/desktop-mockups/01-shell/README.md`'s "Command registry" section): "every rail
//! item, every context-rail footer affordance, and every view action registers a command with:
//! command string, description, kind ... optional binding, and a handler." Mirrors the shape of
//! `bin-tui`'s own per-domain registry (`crates/bins/bin-tui/src/popup/command/commands/`,
//! `docs/ux/tui-mockups/navigation.md`'s "Commands" section) -- plain, hand-authored data, one flat
//! array rather than domain modules (the desktop registry is small enough not to need
//! splitting the way the TUI's much larger one does), but each `Command` now carries a
//! `group` field so the palette's own resting-state list can group by it the same way.
//!
//! **This reverses the "1d" spec's original "Results are ranked across kinds, not grouped"**
//! (recorded when the palette was first built, issue #151) -- the user's own later call, for
//! consistency with the TUI's own domain-headed resting-state list
//! (`bin-tui/src/popup/command/mod.rs`'s `Row::Header`), take precedence over that earlier
//! spec text.
//!
//! `Command::effect` (issue #144's own architecture review, "deepen the command's interface")
//! replaces an earlier `handler: Option<fn(&mut NavState)>` plus a `CommandKind` taxonomy field
//! that was almost entirely decorative (nothing rendered it, one test read it). That shape
//! couldn't express "open a `Root`-owned dialog" -- `open`/`new` had `handler: None` and
//! `Root::run_command` matched on `command.name` string literals to special-case them, a
//! typo-prone escape hatch mirrored in the type system by nothing at all. `CommandEffect` is a
//! closed enum instead: every command's effect is real, exhaustively matched, compiler-checked
//! -- the same shape `bin-tui`'s own `Action` enum already uses (ADR-0013), just per-command
//! rather than per-keypress.
//!
//! **The keymap is the table** (#846, ADR-0037's 2026-10-30 amendment): the global keymap and each
//! module's keymap mark every binding `Listed` or `Hidden` (`lib_viper::keymap::Palette`), and
//! [`entries`] lists each `Listed` one with its live key. A module's come from the pages `Root`
//! hosts, each page's keys as it holds them now (`PageHandle::keys`, #1169), so a new page is listed
//! without a line here, and only while it is hosted: a This Ledger page's Commands with a Ledger
//! open. Running one goes back through its keymap by name ([`CommandEffect::Shell`],
//! [`CommandEffect::Module`]), so the palette and the key can't drift. A binding that takes an
//! Argument (`accounts delete Home Loan`) says so in its listing, and the palette runs it through
//! the binding's own constructor of the event (ADR-0037's 2026-11-18 amendment). Every Command is a
//! keymap's, so there is no table beside the keymaps (ADR-0065); `docs/commands.md` lists them and
//! `tests/commands_reference.rs` holds it to them.
//!
//! `lib_shell::build_entries` builds the palette's entries from them, in `docs/commands.md`'s
//! group order. A Command that can't run now is listed [`Unavailable`] rather than refused when it
//! runs: one wanting a Ledger with none open, and a jump to a screen not yet built.

use lib_core::configuration::KeyBindingConfig;
use lib_settings::{ColourChoice, DisplayEvent, SettingsFrameEvent};
use lib_shell::{
    CommandGroup, Destination, PaletteEffect, PaletteEntry, ShellCommand, Unavailable,
    build_entries,
};
use lib_viper::keymap::{ArgumentValue, KeyBound, Palette};
use std::collections::HashSet;

use crate::navigation::active_view::ActiveView;
use crate::shell::view::page_handle::PageBinding;
use crate::{navigation::nav::Noun, settings::SettingsPage};

/// What running a command does -- the palette's, and `Root::run_command`'s, one source of
/// truth. Every variant is a real effect; a Command not yet built is listed [`Unavailable`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandEffect {
    /// `:settings <page>`: opens that Settings page with focus in it.
    OpenSettingsPage(SettingsPage),
    /// `:colour-theme` or `:colour-appearance`, by its keymap command: shows Settings › Display and
    /// sets the `colour_theme` or `colour_appearance` Preference to what was typed, the same as
    /// picking it in Settings' Colour Theme group. With no value, or one it doesn't know, it only
    /// shows the page.
    Colour(&'static str),
    /// A Command the Shell's global keymap lists: runs as its key does.
    Shell(ShellCommand),
    /// A Command a module's keymap lists: opens `page`, whose module Router sends the event its
    /// keymap binds `command` to, as the key would, on whatever row the page last had selected. A
    /// binding that takes an Argument builds its event from the typed Argument instead.
    Module {
        page: ActiveView,
        command: &'static str,
    },
}

impl CommandEffect {
    /// Why the effect can't run now, `None` while it can: a jump to a screen not yet built,
    /// whether or not a Ledger is open, else one needing a Ledger with none open. The palette's
    /// entries and a module's key ask it alike, so a key and Enter on its row agree: one not yet
    /// built shows where it will be (ADR-0065's 2026-12-02 amendment).
    pub fn unavailable(&self, ledger_open: bool) -> Option<Unavailable> {
        #[cfg(feature = "test-support")]
        if test_support::marked_not_yet_built(self) {
            return Some(Unavailable::NotYetBuilt);
        }
        if self.not_yet_built() {
            Some(Unavailable::NotYetBuilt)
        } else if self.needs_ledger() && !ledger_open {
            Some(Unavailable::NoOpenLedger)
        } else {
            None
        }
    }

    /// Whether the Desktop has no run for the effect: a jump to a screen it hasn't drawn or any
    /// Command on one (Balance checks'), a Settings page it hasn't built, and the Commands whose events the Presenters leave to do
    /// nothing (Sync server's edit, Backups' Git backup, Accounts' deactivate and reactivate, its
    /// inactive toggle, filter and Balance Check, Categories' merge, deactivate and reactivate, Tags'
    /// deactivate and reactivate, Payees' reactivate, Transactions' delete).
    fn not_yet_built(&self) -> bool {
        match self {
            Self::Shell(ShellCommand::Jump(noun)) => noun.is_placeholder(),
            Self::Module {
                page: ActiveView::Placeholder(_),
                ..
            } => true,
            Self::OpenSettingsPage(page) => !SettingsPage::ALL.contains(page),
            Self::Module {
                page: ActiveView::Settings(SettingsPage::SyncServer),
                command,
            } => *command == lib_settings::keymap::EDIT_SYNC_SERVER,
            Self::Module {
                page: ActiveView::Settings(SettingsPage::Backups),
                command,
            } => *command == lib_settings::keymap::EDIT_GIT,
            Self::Module {
                page: ActiveView::Settings(SettingsPage::Accounts),
                command,
            } => [
                lib_viper::keymap::DEACTIVATE,
                lib_viper::keymap::REACTIVATE,
                lib_accounts::keymap::TOGGLE_INACTIVE,
                lib_viper::keymap::SEARCH,
                lib_accounts::keymap::BALANCE_CHECK,
            ]
            .contains(command),
            Self::Module {
                page: ActiveView::Settings(SettingsPage::Categories),
                command,
            } => [
                lib_categories::keymap::MERGE,
                lib_viper::keymap::DEACTIVATE,
                lib_viper::keymap::REACTIVATE,
            ]
            .contains(command),
            Self::Module {
                page: ActiveView::Settings(SettingsPage::Tags),
                command,
            } => [lib_viper::keymap::DEACTIVATE, lib_viper::keymap::REACTIVATE].contains(command),
            Self::Module {
                page: ActiveView::Settings(SettingsPage::Payees),
                command,
            } => *command == lib_viper::keymap::REACTIVATE,
            Self::Module {
                page: ActiveView::Transactions,
                command,
            } => *command == lib_viper::keymap::DELETE,
            _ => false,
        }
    }

    /// Whether the effect needs a Ledger open, so it is Unavailable with none (#977): one that
    /// opens a This Ledger page, a noun that needs one or a module's page but a This device
    /// Settings page, `:dashboard`, `:close` and `:transactions import`, as `docs/commands.md`'s Ledger column
    /// says. `:open`, `:new`, Help, the This device Settings pages and the Shell's and
    /// Preferences' own commands run with no Ledger open. `g d` still shows the Dashboard's no
    /// Ledger open content: only the palette's row wants one.
    pub fn needs_ledger(&self) -> bool {
        match self {
            Self::OpenSettingsPage(section)
            | Self::Module {
                page: ActiveView::Settings(section),
                ..
            } => section.needs_ledger(),
            Self::Shell(ShellCommand::Jump(Noun::Dashboard) | ShellCommand::Close) => true,
            Self::Shell(ShellCommand::Jump(noun)) => crate::navigation::nav::needs_ledger(*noun),
            Self::Module { .. } => true,
            Self::Colour(_) | Self::Shell(_) => false,
        }
    }

    /// The effect as the Shell's Presenter runs it: the Shell's own (a global keymap's Command)
    /// it runs itself, and the rest it hands back to the root Router once their destination shows,
    /// as their key would.
    pub fn palette_effect(self) -> PaletteEffect<SettingsPage, Self> {
        let destination = match self {
            Self::Shell(command) => return PaletteEffect::Shell(command),
            Self::OpenSettingsPage(section) => Some(Destination::Settings(section)),
            Self::Module { page, .. } => Some(page.destination()),
            Self::Colour(_) => Some(Destination::Settings(SettingsPage::Display)),
        };
        PaletteEffect::Client {
            destination,
            effect: self,
        }
    }
}

/// The one test-only way to make a built Command not yet built, so the "not yet built" Dialog a
/// Command in a built View opens is proved before a group slice lists a real one (#1601).
#[cfg(feature = "test-support")]
pub mod test_support {
    use std::cell::RefCell;

    use super::CommandEffect;
    use crate::navigation::active_view::ActiveView;

    thread_local! {
        /// Per thread, so each headless test marks only its own.
        static MARKED: RefCell<Vec<CommandEffect>> = const { RefCell::new(Vec::new()) };
    }

    /// Lists `command` on `page` not yet built for the rest of this test, from the palette's
    /// entries and the key route alike. Call it before the Shell builds its palette.
    pub fn mark_not_yet_built(page: ActiveView, command: &'static str) {
        MARKED.with_borrow_mut(|marked| marked.push(CommandEffect::Module { page, command }));
    }

    pub(super) fn marked_not_yet_built(effect: &CommandEffect) -> bool {
        MARKED.with_borrow(|marked| marked.contains(effect))
    }
}

/// What `tests/commands_reference.rs` reads the palette's built entries and keymaps as, so the
/// test holds `docs/commands.md` to the keymaps both Clients build from.
#[cfg(feature = "test-support")]
pub mod reference {
    use lib_core::configuration::KeyBindingConfig;
    use lib_viper::keymap::Palette;

    use super::{entries, placeholder_pages};
    use crate::shell::view::page_handle::{PageBinding, test_support::hosted_pages};

    /// One listed Command as the reference's table gives it.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ListedCommand {
        /// The name then each Argument's placeholder, as typed.
        pub signature: String,
        /// The live key, empty while unbound.
        pub key: String,
        /// Whether it needs an Open Ledger, whether or not the Desktop has built it.
        pub needs_ledger: bool,
    }

    /// Every Command the palette lists with the default keys and every page hosted, in list order.
    pub fn listed() -> Vec<ListedCommand> {
        let config = KeyBindingConfig::default();
        entries(&config, hosted_pages(&config), true)
            .into_iter()
            .map(|entry| ListedCommand {
                signature: std::iter::once(entry.name.to_string())
                    .chain(entry.arguments.iter().map(|argument| {
                        if argument.optional {
                            format!("[{}]", argument.placeholder)
                        } else {
                            format!("<{}>", argument.placeholder)
                        }
                    }))
                    .collect::<Vec<_>>()
                    .join(" "),
                key: entry.key.unwrap_or_default(),
                needs_ledger: entry.effect.needs_ledger(),
            })
            .collect()
    }

    /// The chord of every `Hidden` binding, in the Shell's, Settings', each hosted page's and each
    /// screen not yet built's keymaps, under the default keys.
    pub fn hidden_keys() -> Vec<String> {
        let config = KeyBindingConfig::default();
        let global = lib_shell::global_keymap(&config);
        let settings = lib_settings::keymap::settings_page_keymap(&config);
        let colour = lib_settings::keymap::colour_keymap(&config);
        let shell_keys = PageBinding::all_of(&global)
            .into_iter()
            .chain(PageBinding::all_of(&settings))
            .chain(PageBinding::all_of(&colour))
            .chain(PageBinding::all_of(
                &lib_settings::keymap::settings_frame_keymap(&config),
            ))
            .chain(PageBinding::all_of(&lib_settings::keymap::general_keymap(
                &config,
            )))
            .chain(PageBinding::all_of(&lib_settings::keymap::display_keymap(
                &config,
            )))
            .chain(PageBinding::all_of(&lib_settings::keymap::ledger_keymap(
                &config,
            )))
            .chain(PageBinding::all_of(&lib_units::keymap::unit_prices_keymap(
                &config,
            )))
            .chain(PageBinding::all_of(
                &lib_transactions::keymap::transactions_filter_keymap(&config),
            ))
            .chain(PageBinding::all_of(
                &lib_transaction_import::keymap::import_select_keymap(&config),
            ))
            .chain(PageBinding::all_of(
                &lib_transaction_import::keymap::import_keymap(&config),
            ));
        hosted_pages(&config)
            .into_iter()
            .chain(placeholder_pages(&config))
            .flat_map(|(_, keys)| keys)
            .chain(shell_keys)
            .filter(|binding| matches!(binding.palette, Palette::Hidden))
            .map(|binding| binding.chord)
            .collect()
    }
}

/// One Command as listed, before `build_entries` builds its entry: a binding
/// a keymap lists, under its group, with its live chord (empty while unbound) and its effect.
#[derive(Debug, Clone)]
struct Listing {
    group: CommandGroup,
    command: &'static str,
    chord: String,
    palette: Palette,
    effect: CommandEffect,
}

impl Listing {
    /// The listed name, which every listing has.
    #[cfg(test)]
    fn name(&self) -> &'static str {
        match self.palette {
            Palette::Listed { name, .. } => name,
            Palette::Hidden => "",
        }
    }
}

/// Every Command the palette lists under `config`: the global keymap's, then those
/// each hosted page in `pages` lists, by its keys as it holds them now, in `docs/commands.md`'s
/// group order and otherwise in that order -- the palette's resting-state (empty query) order,
/// and the order ties fall back to once ranked. Each is Unavailable as `ledger_open` and what the
/// Desktop has built say.
pub fn entries(
    config: &KeyBindingConfig,
    pages: impl IntoIterator<Item = (ActiveView, Vec<PageBinding>)>,
    ledger_open: bool,
) -> Vec<PaletteEntry<CommandEffect>> {
    let mut listings = global_listings(config);
    listings.extend(settings_listings(config));
    listings.extend(module_listings(config, pages));
    build_entries(
        listings.iter().map(|listing| {
            (
                listing.group,
                [(
                    KeyBound {
                        command: listing.command,
                        chord: &listing.chord,
                        palette: listing.palette,
                    },
                    listing.effect,
                )],
            )
        }),
        |effect: &CommandEffect| effect.unavailable(ledger_open),
    )
}

/// [`entries`] as the palette's Presenter lists them, each effect as the Shell runs it.
pub fn palette_entries(
    config: &KeyBindingConfig,
    pages: impl IntoIterator<Item = (ActiveView, Vec<PageBinding>)>,
    ledger_open: bool,
) -> Vec<PaletteEntry<PaletteEffect<SettingsPage, CommandEffect>>> {
    entries(config, pages, ledger_open)
        .into_iter()
        .map(|entry| PaletteEntry {
            name: entry.name,
            description: entry.description,
            group: entry.group,
            key: entry.key,
            arguments: entry.arguments,
            aliases: entry.aliases,
            unavailable: entry.unavailable,
            effect: entry.effect.palette_effect(),
        })
        .collect()
}

/// The Commands the Shell's global keymap lists, each under its `docs/commands.md` group: the
/// Ledger's, Navigation and Help's, the Toasts' or its noun's.
fn global_listings(config: &KeyBindingConfig) -> Vec<Listing> {
    let keymap = lib_shell::global_keymap(config);
    keymap
        .bindings()
        .filter(|bound| matches!(bound.palette, Palette::Listed { .. }))
        .filter_map(|bound| {
            let command = keymap.event_for(bound.command)?;
            Some(Listing {
                group: global_group(command),
                command: bound.command,
                chord: bound.chord.to_string(),
                palette: bound.palette,
                effect: CommandEffect::Shell(command),
            })
        })
        .collect()
}

/// The Commands `lib-settings`' keymaps list: `settings <page>` for each Settings page, and the
/// Colour Commands. Every one is listed whether or not its page is hosted.
fn settings_listings(config: &KeyBindingConfig) -> Vec<Listing> {
    let pages = lib_settings::keymap::settings_page_keymap(config);
    let colour = lib_settings::keymap::colour_keymap(config);
    let page_listings = pages.bindings().filter_map(|bound| {
        let SettingsFrameEvent::OpenPage(page) = pages.event_for(bound.command)? else {
            return None;
        };
        Some(Listing {
            group: CommandGroup::Settings,
            command: bound.command,
            chord: bound.chord.to_string(),
            palette: bound.palette,
            effect: CommandEffect::OpenSettingsPage(page),
        })
    });
    let colour_listings = colour.bindings().map(|bound| Listing {
        group: CommandGroup::Colour,
        command: bound.command,
        chord: bound.chord.to_string(),
        palette: bound.palette,
        effect: CommandEffect::Colour(bound.command),
    });
    page_listings.chain(colour_listings).collect()
}

/// The choice the Colour Command `command` makes for the value typed after it, `None` when it
/// only shows Settings › Display.
pub fn colour_choice(command: &str, arguments: &[ArgumentValue]) -> Option<ColourChoice> {
    let keymap = lib_settings::keymap::colour_keymap(&KeyBindingConfig::default());
    match keymap.palette_event(command, arguments)? {
        DisplayEvent::ChooseColour(choice) => Some(choice),
        _ => None,
    }
}

fn global_group(command: ShellCommand) -> CommandGroup {
    match command {
        ShellCommand::Jump(noun) => noun_group(noun),
        ShellCommand::Open | ShellCommand::New | ShellCommand::Close | ShellCommand::Exit => {
            CommandGroup::Ledger
        }
        ShellCommand::ToastHistory | ShellCommand::ToastsToggle | ShellCommand::ToastsTest => {
            CommandGroup::Toasts
        }
        _ => CommandGroup::Navigation,
    }
}

fn noun_group(noun: Noun) -> CommandGroup {
    match noun {
        Noun::Dashboard
        | Noun::Notifications
        | Noun::Cash
        | Noun::Loans
        | Noun::CreditCards
        | Noun::Investments => CommandGroup::Screens,
        Noun::Transactions => CommandGroup::Transactions,
        Noun::Documents => CommandGroup::Documents,
        Noun::Inventory => CommandGroup::Inventory,
        Noun::Bills => CommandGroup::Bills,
        Noun::Budgets => CommandGroup::Budgets,
        Noun::Reports => CommandGroup::Reports,
        Noun::Settings => CommandGroup::Settings,
        Noun::Accounts => CommandGroup::Accounts,
        Noun::Categories => CommandGroup::Categories,
        Noun::Tags => CommandGroup::Tags,
        Noun::Payees => CommandGroup::Payees,
        Noun::BalanceChecks => CommandGroup::BalanceChecks,
    }
}

/// The group a page's Commands sit under: its module's, so a Settings page that is a module's View
/// sits with that module, and the This device and info pages under Settings.
pub fn group(view: ActiveView) -> CommandGroup {
    match view {
        ActiveView::Dashboard => CommandGroup::Screens,
        ActiveView::Transactions | ActiveView::Import => CommandGroup::Transactions,
        ActiveView::Documents => CommandGroup::Documents,
        ActiveView::Bills => CommandGroup::Bills,
        ActiveView::Budgets => CommandGroup::Budgets,
        ActiveView::Settings(SettingsPage::Units) => CommandGroup::Units,
        ActiveView::Settings(SettingsPage::Institutions) => CommandGroup::Institutions,
        ActiveView::Settings(SettingsPage::Accounts) => CommandGroup::Accounts,
        ActiveView::Settings(SettingsPage::Categories) => CommandGroup::Categories,
        ActiveView::Settings(SettingsPage::Tags) => CommandGroup::Tags,
        ActiveView::Settings(SettingsPage::Payees) => CommandGroup::Payees,
        ActiveView::Settings(
            SettingsPage::General
            | SettingsPage::Documents
            | SettingsPage::Inventory
            | SettingsPage::Ledger
            | SettingsPage::Display
            | SettingsPage::SyncServer
            | SettingsPage::Backups
            | SettingsPage::Logs
            | SettingsPage::About
            | SettingsPage::AiConnections
            | SettingsPage::History,
        ) => CommandGroup::Settings,
        ActiveView::Placeholder(noun) => noun_group(noun),
    }
}

/// The screens the Desktop hasn't built that have a page keymap, each with its keys: listed
/// whether or not a page is hosted, since none is, every Command not yet built, so running one
/// shows the screen's placeholder (#1605).
fn placeholder_pages(config: &KeyBindingConfig) -> Vec<(ActiveView, Vec<PageBinding>)> {
    vec![(
        ActiveView::Placeholder(Noun::BalanceChecks),
        PageBinding::all_of(&lib_balance_checks::keymap::balance_checks_page_keymap(
            config,
        )),
    )]
}

/// The Commands each hosted page lists, by its keys as it holds them now (a rebind's chord
/// included), each running on its page and grouped by [`group`], and before them those of each
/// screen not yet built ([`placeholder_pages`]), always listed. A Command a page holds in more
/// than one keymap (a tab's and the page's) is listed once, by the first.
fn module_listings(
    config: &KeyBindingConfig,
    pages: impl IntoIterator<Item = (ActiveView, Vec<PageBinding>)>,
) -> Vec<Listing> {
    let mut listings: Vec<Listing> = Vec::new();
    let hosted = pages
        .into_iter()
        .filter(|(page, _)| !matches!(page, ActiveView::Placeholder(_)));
    for (page, keys) in placeholder_pages(config).into_iter().chain(hosted) {
        let mut listed: HashSet<&'static str> = HashSet::new();
        for binding in keys {
            let Palette::Listed { name, .. } = binding.palette else {
                continue;
            };
            if !listed.insert(name) {
                continue;
            }
            listings.push(Listing {
                group: group(page),
                command: binding.command,
                chord: binding.chord,
                palette: binding.palette,
                effect: CommandEffect::Module {
                    page,
                    command: binding.command,
                },
            });
        }
    }
    listings
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SettingsPage as Page;
    use crate::shell::view::page_handle::test_support::hosted_pages;

    type Entry = PaletteEntry<CommandEffect>;

    fn entries_under(config: &KeyBindingConfig) -> Vec<Entry> {
        entries(config, hosted_pages(config), true)
    }

    fn defaults() -> Vec<Entry> {
        entries_under(&KeyBindingConfig::default())
    }

    fn effect(name: &str) -> Option<CommandEffect> {
        defaults()
            .into_iter()
            .find(|entry| entry.name == name)
            .map(|entry| entry.effect)
    }

    #[test]
    fn an_accounts_verb_row_shows_the_hosted_pages_chord() {
        let config = KeyBindingConfig::default();
        let pages = vec![(
            ActiveView::Settings(Page::Accounts),
            vec![PageBinding {
                command: lib_viper::keymap::NEW,
                chord: "ctrl+shift+n".to_string(),
                palette: Palette::Listed {
                    name: "accounts new",
                    description: || "add an account".to_string(),
                    arguments: &[],
                    aliases: &[],
                },
            }],
        )];
        let row = entries(&config, pages, true)
            .into_iter()
            .find(|entry| entry.name == "accounts new")
            .expect("the accounts new row");
        assert_eq!(row.key.as_deref(), Some("ctrl+shift+n"));
    }

    #[test]
    fn an_accounts_verb_row_is_not_listed_while_no_accounts_page_is_hosted() {
        let config = KeyBindingConfig::default();
        assert!(
            entries(&config, [], true)
                .iter()
                .all(|entry| !entry.name.starts_with("accounts ")),
            "the Accounts verbs are listed with no Accounts page"
        );
    }

    #[test]
    fn every_entry_has_a_non_empty_name_and_description_and_a_name_of_its_own() {
        crate::locale::init_for_tests();
        let entries = defaults();
        for entry in &entries {
            assert!(!entry.name.is_empty());
            assert!(!(entry.description)().is_empty(), "{}", entry.name);
            assert_eq!(
                entries
                    .iter()
                    .filter(|other| other.name == entry.name)
                    .count(),
                1,
                "{} is listed twice",
                entry.name
            );
        }
    }

    #[test]
    fn a_listed_command_shows_its_live_key_or_none_while_unbound() {
        let key = |config: &KeyBindingConfig, name: &str| {
            entries_under(config)
                .into_iter()
                .find(|entry| entry.name == name)
                .and_then(|entry| entry.key)
        };
        let defaults = KeyBindingConfig::default();
        assert_eq!(key(&defaults, "dashboard").as_deref(), Some("g d"));
        assert_eq!(key(&defaults, "units set-base").as_deref(), Some("B"));
        assert_eq!(key(&defaults, "toasts"), None, "toast_history is unbound");

        let config = KeyBindingConfig::overriding("jump_dashboard", "g h");
        assert_eq!(key(&config, "dashboard").as_deref(), Some("g h"));

        let config = KeyBindingConfig::overriding("new", "a").and("toast_history", "ctrl+t");
        assert_eq!(key(&config, "accounts new").as_deref(), Some("a"));
        assert_eq!(key(&config, "toasts").as_deref(), Some("ctrl+t"));
    }

    #[test]
    fn the_shells_four_tables_are_listed_in_order_under_their_groups() {
        crate::locale::init_for_tests();
        let entries = defaults();
        let rows: Vec<_> = entries
            .iter()
            .filter(|entry| matches!(entry.effect, CommandEffect::Shell(_)))
            .map(|entry| {
                (
                    entry.group.clone(),
                    entry.name,
                    entry.key.clone().unwrap_or_default(),
                    (entry.description)(),
                )
            })
            .take(15)
            .collect();
        let row = |group: CommandGroup, name: &'static str, key: &str, description: &str| {
            (
                group.header(),
                name,
                key.to_string(),
                description.to_string(),
            )
        };

        assert_eq!(
            rows,
            [
                row(CommandGroup::Ledger, "open", "", "open a Ledger file"),
                row(
                    CommandGroup::Ledger,
                    "new",
                    "",
                    "create a Ledger file and open it"
                ),
                row(CommandGroup::Ledger, "close", "", "close the Open Ledger"),
                row(CommandGroup::Ledger, "exit", "ctrl+w", "quit the app"),
                row(
                    CommandGroup::Navigation,
                    "help",
                    "?",
                    "show every key and Command on this View"
                ),
                row(
                    CommandGroup::Navigation,
                    "sidebar toggle",
                    "b",
                    "show or hide the sidebar"
                ),
                row(
                    CommandGroup::Toasts,
                    "toasts",
                    "",
                    "show this session's Toasts"
                ),
                row(
                    CommandGroup::Toasts,
                    "toasts toggle",
                    "",
                    "show Toasts, or send them to the status line (Errors still show)"
                ),
                row(
                    CommandGroup::Toasts,
                    "toasts test",
                    "",
                    "raise one Toast of each kind, a second apart"
                ),
                row(
                    CommandGroup::Screens,
                    "dashboard",
                    "g d",
                    "net worth and budget health"
                ),
                row(CommandGroup::Screens, "cash", "", "cash and bank balances"),
                row(CommandGroup::Screens, "credit-cards", "", "card balances"),
                row(
                    CommandGroup::Screens,
                    "investments",
                    "",
                    "holdings and returns"
                ),
                row(CommandGroup::Screens, "loans", "", "what you owe on loans"),
                row(
                    CommandGroup::Screens,
                    "notifications",
                    "",
                    "durable notifications"
                ),
            ]
        );
    }

    #[test]
    fn the_dropped_shell_commands_are_not_listed() {
        let entries = defaults();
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
            "quit",
        ] {
            assert!(
                entries.iter().all(|entry| entry.name != dropped),
                "{dropped} is listed"
            );
        }
    }

    #[test]
    fn a_module_command_runs_on_its_page_and_a_global_one_as_its_key() {
        assert_eq!(
            effect("units set-base"),
            Some(CommandEffect::Module {
                page: ActiveView::Settings(SettingsPage::Units),
                command: lib_units::keymap::SET_BASE,
            })
        );
        assert_eq!(
            effect("bills pay"),
            Some(CommandEffect::Module {
                page: ActiveView::Bills,
                command: lib_bills::keymap::PAY,
            })
        );
        assert_eq!(
            effect("tags merge"),
            Some(CommandEffect::Module {
                page: ActiveView::Settings(SettingsPage::Tags),
                command: lib_tags::keymap::MERGE,
            })
        );
        assert_eq!(
            effect("help"),
            Some(CommandEffect::Shell(ShellCommand::Help))
        );
        assert_eq!(
            effect("sidebar toggle"),
            Some(CommandEffect::Shell(ShellCommand::ToggleRail))
        );
    }

    #[test]
    fn movement_select_and_the_accounts_keys_are_not_listed() {
        use lib_viper::keymap::{ARROW_DOWN, HOME, MOVE_DOWN, MOVE_FIRST, PAGE_UP, SELECT};
        let hidden = [
            MOVE_DOWN,
            MOVE_FIRST,
            ARROW_DOWN,
            HOME,
            PAGE_UP,
            SELECT,
            lib_units::keymap::OPEN,
            lib_categories::keymap::EXPAND,
            lib_categories::keymap::COLLAPSE,
            lib_inventory::keymap::EXPAND,
            lib_inventory::keymap::COLLAPSE,
        ];
        let config = KeyBindingConfig::default();
        for listing in module_listings(&config, hosted_pages(&config)) {
            let CommandEffect::Module { command, .. } = listing.effect else {
                panic!(
                    "{} is a module's but runs no module Command",
                    listing.name()
                );
            };
            assert!(!hidden.contains(&command), "{command}");
        }
    }

    #[test]
    fn a_page_lists_its_commands_under_its_live_keys_once_each() {
        let config = KeyBindingConfig::overriding(lib_units::keymap::SET_BASE, "ctrl+b");
        let (_, mut keys) = hosted_pages(&config)
            .into_iter()
            .find(|(page, _)| *page == ActiveView::Settings(Page::Units))
            .expect("the Units page is hosted");
        // A second keymap holding the same Command, as a tab's beside its page's.
        keys.extend(keys.clone());

        let listed = module_listings(&config, [(ActiveView::Settings(Page::Units), keys)]);

        let set_base: Vec<_> = listed
            .iter()
            .filter(|listing| listing.name() == "units set-base")
            .collect();
        assert_eq!(set_base.len(), 1, "listed once");
        assert_eq!(set_base[0].chord, "ctrl+b");
        assert_eq!(set_base[0].group, CommandGroup::Units);
        assert_eq!(
            set_base[0].effect,
            CommandEffect::Module {
                page: ActiveView::Settings(Page::Units),
                command: lib_units::keymap::SET_BASE,
            }
        );
    }

    #[test]
    fn two_pages_listing_one_name_each_keep_a_row_under_their_own_group() {
        let shared = |chord: &str| PageBinding {
            command: lib_viper::keymap::EDIT,
            chord: chord.to_string(),
            palette: Palette::Listed {
                name: "shared verb",
                description: || "Shared verb".to_string(),
                arguments: &[],
                aliases: &[],
            },
        };

        let listed = module_listings(
            &KeyBindingConfig::default(),
            [
                (ActiveView::Settings(Page::Units), vec![shared("e")]),
                (ActiveView::Bills, vec![shared("f")]),
            ],
        );

        let rows: Vec<_> = listed
            .iter()
            .filter(|listing| listing.name() == "shared verb")
            .collect();
        assert_eq!(rows.len(), 2, "one row per page");
        assert_eq!(rows[0].group, CommandGroup::Units);
        assert_eq!(rows[1].group, CommandGroup::Bills);
    }

    #[test]
    fn no_page_hosted_lists_no_built_pages_module_command() {
        let config = KeyBindingConfig::default();
        let listed = entries(&config, [], true);
        assert!(
            listed.iter().all(|entry| !matches!(
                entry.effect,
                CommandEffect::Module { page, .. } if !matches!(page, ActiveView::Placeholder(_))
            )),
            "a built page's module Command is listed with no page hosting it"
        );
        assert!(listed.iter().any(|entry| entry.name == "settings general"));
    }

    #[test]
    fn a_this_device_page_command_runs_without_a_ledger_and_a_module_one_needs_one() {
        let on = |page| CommandEffect::Module {
            page,
            command: lib_viper::keymap::EDIT,
        };
        assert!(!on(ActiveView::Settings(Page::Display)).needs_ledger());
        assert!(on(ActiveView::Settings(Page::Units)).needs_ledger());
        assert!(on(ActiveView::Bills).needs_ledger());
    }

    #[test]
    fn every_settings_page_has_a_command() {
        let pages = SettingsPage::ALL
            .into_iter()
            .chain([SettingsPage::AiConnections, SettingsPage::History]);
        for section in pages {
            let name = format!("settings {}", section.id());
            assert_eq!(
                effect(&name),
                Some(CommandEffect::OpenSettingsPage(section)),
                "{name}"
            );
        }
    }

    #[test]
    fn the_ledger_and_toasts_commands_run_the_shells_and_only_close_needs_a_ledger() {
        for (name, command, needs_ledger) in [
            ("open", ShellCommand::Open, false),
            ("new", ShellCommand::New, false),
            ("close", ShellCommand::Close, true),
            ("exit", ShellCommand::Exit, false),
            ("toasts", ShellCommand::ToastHistory, false),
            ("toasts toggle", ShellCommand::ToastsToggle, false),
            ("toasts test", ShellCommand::ToastsTest, false),
        ] {
            let effect = effect(name).unwrap_or_else(|| panic!("{name} is listed"));
            assert_eq!(effect, CommandEffect::Shell(command), "{name}");
            assert_eq!(effect.needs_ledger(), needs_ledger, "{name}");
        }
    }

    #[test]
    fn the_budgets_verbs_run_on_the_budgets_page_by_their_keymap_command() {
        use lib_budgets::keymap as budgets;
        for (name, command) in [
            ("budgets switch", budgets::SWITCH),
            ("budgets new", lib_viper::keymap::NEW),
            ("budgets edit", budgets::EDIT_BUDGET),
            ("budgets manage", budgets::MANAGE),
            ("budgets duplicate", budgets::DUPLICATE),
            ("budgets set-default", budgets::SET_DEFAULT),
            ("budgets archive", budgets::ARCHIVE),
            ("budgets restore", budgets::RESTORE),
        ] {
            assert_eq!(
                effect(name),
                Some(CommandEffect::Module {
                    page: ActiveView::Budgets,
                    command,
                }),
                "{name}"
            );
        }
    }

    #[test]
    fn the_dropped_institutions_and_units_nouns_have_no_row_but_their_settings_alias() {
        let entries = defaults();
        for name in ["units", "institutions"] {
            assert!(entries.iter().all(|entry| entry.name != name), "{name}");
        }
        for (page, alias) in [
            ("settings units", "units settings"),
            ("settings institutions", "institutions settings"),
        ] {
            let row = entries
                .iter()
                .find(|entry| entry.name == page)
                .unwrap_or_else(|| panic!("{page} is listed"));
            assert_eq!(row.aliases, [alias], "{page}");
            assert_eq!(row.key, None, "{page}");
        }
    }

    #[test]
    fn every_module_settings_page_has_a_noun_row_ranking_ahead_of_its_keymap_commands() {
        // The palette ranks by name prefix and keeps `entries` order for ties, so the bare noun
        // must be listed before `<noun> new`, or Enter on `:units` opens a Dialog, not the page.
        let entries = defaults();
        for (index, entry) in entries.iter().enumerate() {
            let CommandEffect::Module {
                page: ActiveView::Settings(page),
                ..
            } = entry.effect
            else {
                continue;
            };
            // These pages' Commands are named by the page (`logs clear`, `document-types new`,
            // `locations new`) and have no bare noun, and Units and Institutions live on their
            // Settings page, whose name is `settings <page>`.
            if matches!(
                page,
                SettingsPage::Logs
                    | SettingsPage::Documents
                    | SettingsPage::Inventory
                    | SettingsPage::SyncServer
                    | SettingsPage::Backups
                    | SettingsPage::Units
                    | SettingsPage::Institutions
            ) {
                continue;
            }
            let noun = entries
                .iter()
                .position(|row| row.name == page.id())
                .unwrap_or_else(|| panic!("{} has no `{}` noun row", entry.name, page.id()));
            assert!(
                noun < index,
                "`{}` ranks ahead of the `{}` noun row",
                entry.name,
                page.id()
            );
        }
    }

    #[test]
    fn every_noun_has_a_command_that_shows_it() {
        for noun in Noun::ALL {
            assert!(
                defaults().iter().any(|entry| matches!(
                    entry.effect,
                    CommandEffect::Shell(ShellCommand::Jump(jump)) if jump == noun
                )),
                "no command shows {noun:?}"
            );
        }
    }

    #[test]
    fn groups_are_contiguous_in_the_command_references_order() {
        // The palette's resting-state grouping (`lib_shell::palette`) assumes each group's
        // commands sit together, in `docs/commands.md`'s table order.
        let config = KeyBindingConfig::default();
        let mut listings = global_listings(&config);
        listings.extend(settings_listings(&config));
        listings.extend(module_listings(&config, hosted_pages(&config)));
        let group_of = |name: &str| {
            listings
                .iter()
                .find(|listing| listing.name() == name)
                .map(|listing| listing.group)
                .unwrap_or_else(|| panic!("{name} is listed"))
        };
        let order: Vec<CommandGroup> = defaults()
            .iter()
            .map(|entry| group_of(entry.name))
            .collect();
        assert!(order.windows(2).all(|pair| pair[0] <= pair[1]), "{order:?}");
        assert_eq!(order[0], CommandGroup::Ledger);
    }

    #[test]
    fn with_no_ledger_open_a_command_needing_one_is_unavailable_and_the_rest_are_not() {
        let config = KeyBindingConfig::default();
        let closed = entries(&config, hosted_pages(&config), false);
        let unavailable = |name: &str| {
            closed
                .iter()
                .find(|entry| entry.name == name)
                .unwrap_or_else(|| panic!("{name} is listed"))
                .unavailable
        };

        assert_eq!(unavailable("close"), Some(Unavailable::NoOpenLedger));
        assert_eq!(unavailable("dashboard"), Some(Unavailable::NoOpenLedger));
        assert_eq!(unavailable("cash"), Some(Unavailable::NotYetBuilt));
        assert_eq!(unavailable("help"), None);
        assert_eq!(unavailable("toasts toggle"), None);
        assert_eq!(
            unavailable("settings units"),
            Some(Unavailable::NoOpenLedger)
        );
        assert_eq!(unavailable("open"), None);
        assert_eq!(unavailable("settings general"), None);
        assert_eq!(unavailable("exit"), None);
        assert_eq!(
            entries_under(&config)
                .iter()
                .find(|entry| entry.name == "close")
                .and_then(|entry| entry.unavailable),
            None,
            "with a Ledger open"
        );
    }

    #[test]
    fn a_jump_to_a_screen_not_yet_built_is_unavailable_with_or_without_a_ledger() {
        let config = KeyBindingConfig::default();
        for ledger_open in [true, false] {
            for entry in entries(&config, hosted_pages(&config), ledger_open) {
                let CommandEffect::Shell(ShellCommand::Jump(noun)) = entry.effect else {
                    continue;
                };
                if noun.is_placeholder() {
                    assert_eq!(
                        entry.unavailable,
                        Some(Unavailable::NotYetBuilt),
                        "{}",
                        entry.name
                    );
                }
            }
        }
    }

    #[test]
    fn the_screens_off_the_rail_jump_to_their_placeholders_under_their_groups() {
        let config = KeyBindingConfig::default();
        for ledger_open in [true, false] {
            let entries = entries(&config, hosted_pages(&config), ledger_open);
            for (name, noun, group, key) in [
                (
                    "accounts",
                    Noun::Accounts,
                    CommandGroup::Accounts,
                    Some("g a"),
                ),
                (
                    "categories",
                    Noun::Categories,
                    CommandGroup::Categories,
                    Some("g c"),
                ),
                ("tags", Noun::Tags, CommandGroup::Tags, None),
                ("payees", Noun::Payees, CommandGroup::Payees, None),
            ] {
                let entry = entries
                    .iter()
                    .find(|entry| entry.name == name)
                    .unwrap_or_else(|| panic!("{name} is listed"));
                assert_eq!(
                    entry.effect,
                    CommandEffect::Shell(ShellCommand::Jump(noun)),
                    "{name}"
                );
                assert_eq!(entry.group, group.header(), "{name}");
                assert_eq!(entry.key.as_deref(), key, "{name}");
                assert_eq!(entry.unavailable, Some(Unavailable::NotYetBuilt), "{name}");
            }
        }
    }

    #[test]
    fn a_placeholder_screens_commands_are_listed_not_yet_built_with_no_page_hosted() {
        let config = KeyBindingConfig::default();
        for ledger_open in [true, false] {
            let entries = entries(&config, [], ledger_open);
            for (name, command, key) in [
                ("balance-checks new", lib_viper::keymap::NEW, "n"),
                ("balance-checks edit", lib_viper::keymap::EDIT, "e"),
                ("balance-checks delete", lib_viper::keymap::DELETE, "d"),
            ] {
                let entry = entries
                    .iter()
                    .find(|entry| entry.name == name)
                    .unwrap_or_else(|| panic!("{name} is listed"));
                assert_eq!(
                    entry.effect,
                    CommandEffect::Module {
                        page: ActiveView::Placeholder(Noun::BalanceChecks),
                        command,
                    },
                    "{name}"
                );
                assert_eq!(entry.group, CommandGroup::BalanceChecks.header(), "{name}");
                assert_eq!(entry.key.as_deref(), Some(key), "{name}");
                assert_eq!(entry.unavailable, Some(Unavailable::NotYetBuilt), "{name}");
                assert_eq!(
                    entry.effect.palette_effect(),
                    PaletteEffect::Client {
                        destination: Some(Destination::Noun(Noun::BalanceChecks)),
                        effect: entry.effect,
                    },
                    "{name} goes to the placeholder"
                );
            }
            let jump = entries
                .iter()
                .find(|entry| entry.name == "balance-checks")
                .expect("balance-checks is listed");
            assert_eq!(
                jump.effect,
                CommandEffect::Shell(ShellCommand::Jump(Noun::BalanceChecks))
            );
            assert_eq!(jump.key.as_deref(), Some("g k"));
            assert_eq!(jump.unavailable, Some(Unavailable::NotYetBuilt));
        }
    }

    #[test]
    fn a_placeholder_screens_commands_are_listed_once_even_if_handed_in_as_hosted() {
        let config = KeyBindingConfig::default();
        let page = ActiveView::Placeholder(Noun::BalanceChecks);
        let keymap = lib_balance_checks::keymap::balance_checks_page_keymap(&config);
        let entries = entries(&config, [(page, PageBinding::all_of(&keymap))], true);
        assert_eq!(
            entries
                .iter()
                .filter(|entry| entry.name == "balance-checks new")
                .count(),
            1
        );
    }

    #[test]
    fn the_accounts_verbs_carry_their_effects_and_take_an_argument() {
        let entries = defaults();
        let entry = |name: &str| {
            entries
                .iter()
                .find(|entry| entry.name == name)
                .unwrap_or_else(|| panic!("{name} is listed"))
        };
        for (name, command) in [
            ("accounts new", lib_viper::keymap::NEW),
            ("accounts edit", lib_viper::keymap::EDIT),
            ("accounts delete", lib_viper::keymap::DELETE),
        ] {
            let row = entry(name);
            assert_eq!(
                row.effect,
                CommandEffect::Module {
                    page: ActiveView::Settings(SettingsPage::Accounts),
                    command,
                },
                "{name}"
            );
            assert!(!row.arguments.is_empty(), "{name}");
        }
        let accounts = entry("accounts");
        assert!(
            accounts.arguments.is_empty(),
            "the bare noun jump takes none"
        );
    }

    #[test]
    fn open_new_and_the_budgets_rows_declare_their_arguments() {
        let entries = defaults();
        let placeholders = |name: &str| {
            entries
                .iter()
                .find(|entry| entry.name == name)
                .unwrap_or_else(|| panic!("{name} is listed"))
                .arguments
                .iter()
                .map(|argument| (argument.placeholder, argument.optional))
                .collect::<Vec<_>>()
        };
        assert_eq!(placeholders("open"), [("path", true)]);
        assert_eq!(placeholders("new"), [("path", true)]);
        assert_eq!(placeholders("budgets new"), [("name", true)]);
        assert_eq!(placeholders("budgets switch"), [("budget", true)]);
        assert_eq!(
            placeholders("budgets budget-category"),
            [("category", true), ("amount", true)]
        );
        assert_eq!(placeholders("close"), []);
    }

    #[test]
    fn every_built_in_colour_theme_and_appearance_has_a_command_that_sets_it() {
        use lib_colour_theme::ColourAppearance;
        for theme in lib_colour_theme::ColourTheme::built_in() {
            let typed = theme.id.replace('_', "-");
            assert_eq!(
                colour_choice(
                    lib_settings::keymap::COLOUR_THEME,
                    &[ArgumentValue::Text(typed)]
                ),
                Some(ColourChoice::Theme(theme.id)),
                "no command sets Colour Theme {}",
                theme.id
            );
        }
        for (typed, appearance) in [
            ("light", ColourAppearance::Light),
            ("dark", ColourAppearance::Dark),
            ("system", ColourAppearance::System),
        ] {
            assert_eq!(
                colour_choice(
                    lib_settings::keymap::COLOUR_APPEARANCE,
                    &[ArgumentValue::Text(typed.to_string())]
                ),
                Some(ColourChoice::Appearance(appearance)),
                "no command sets {appearance:?}"
            );
        }
        assert_eq!(colour_choice(lib_settings::keymap::COLOUR_THEME, &[]), None);
    }

    #[test]
    fn the_colour_commands_are_listed_under_colour_with_a_required_argument_and_no_key() {
        let entries = defaults();
        for (name, placeholder, values) in [
            (
                "colour-theme",
                "name",
                [
                    "modernist",
                    "high-contrast",
                    "catppuccin",
                    "gruvbox",
                    "nord",
                ]
                .as_slice(),
            ),
            (
                "colour-appearance",
                "choice",
                ["light", "dark", "system"].as_slice(),
            ),
        ] {
            let row = entries
                .iter()
                .find(|entry| entry.name == name)
                .unwrap_or_else(|| panic!("{name} is listed"));
            assert_eq!(row.group, CommandGroup::Colour.header(), "{name}");
            assert_eq!(row.key, None, "{name}");
            assert_eq!(row.unavailable, None, "{name}");
            assert_eq!(
                row.arguments
                    .iter()
                    .map(|argument| (argument.placeholder, argument.optional, argument.values))
                    .collect::<Vec<_>>(),
                [(placeholder, false, values)],
                "{name}"
            );
        }
        for dropped in ["theme nord", "appearance dark", "set"] {
            assert!(
                entries.iter().all(|entry| entry.name != dropped),
                "{dropped}"
            );
        }
    }

    #[test]
    fn the_pages_not_built_and_the_unbuilt_actions_are_unavailable_not_yet_built() {
        let config = KeyBindingConfig::default();
        let entries = entries(&config, hosted_pages(&config), true);
        for name in [
            "settings ai-connections",
            "settings history",
            "sync-server edit",
            "backups edit-git",
            "accounts deactivate",
            "accounts reactivate",
            "categories merge",
            "categories deactivate",
            "categories reactivate",
            "tags deactivate",
            "tags reactivate",
            "payees reactivate",
        ] {
            let row = entries
                .iter()
                .find(|entry| entry.name == name)
                .unwrap_or_else(|| panic!("{name} is listed"));
            assert_eq!(row.unavailable, Some(Unavailable::NotYetBuilt), "{name}");
        }
        for name in [
            "sync-server sync",
            "backups create",
            "backups export",
            "accounts new",
            "units test",
            "categories new-child",
            "tags merge",
            "tags remove",
            "payees delete",
        ] {
            let row = entries
                .iter()
                .find(|entry| entry.name == name)
                .unwrap_or_else(|| panic!("{name} is listed"));
            assert_eq!(row.unavailable, None, "{name}");
        }
    }

    #[test]
    fn the_categories_tags_and_payees_tables_are_listed_as_the_reference_gives_them() {
        crate::locale::init_for_tests();
        let entries = defaults();
        for (name, key, description, arguments) in [
            (
                "categories new",
                "n",
                "add a top-level Category",
                vec!["name"],
            ),
            (
                "categories new-child",
                "N",
                "add a Category under the selected one",
                vec!["name"],
            ),
            (
                "categories edit",
                "e",
                "edit a Category: its name, parent, type and monthly budget",
                vec!["category"],
            ),
            (
                "categories delete",
                "d",
                "delete a Category, moving its Splits to Uncategorised",
                vec!["category"],
            ),
            (
                "categories merge",
                "m",
                "fold a Category into another, moving its Transactions",
                vec!["category", "into"],
            ),
            (
                "categories deactivate",
                "a",
                "hide a Category from new Transactions, keeping its history",
                vec!["category"],
            ),
            (
                "categories reactivate",
                "r",
                "bring back a deactivated Category",
                vec!["category"],
            ),
            ("tags new", "n", "add a Tag", vec!["name"]),
            (
                "tags edit",
                "e",
                "edit a Tag's name and colour",
                vec!["tag"],
            ),
            (
                "tags remove",
                "x",
                "remove a Tag, untagging its Transactions",
                vec!["tag"],
            ),
            (
                "tags merge",
                "m",
                "fold a Tag into another, retagging its Transactions",
                vec!["tag", "into"],
            ),
            (
                "tags deactivate",
                "a",
                "hide a Tag from new Transactions, keeping its history",
                vec!["tag"],
            ),
            (
                "tags reactivate",
                "r",
                "bring back a deactivated Tag",
                vec!["tag"],
            ),
            ("payees new", "n", "add a Payee", vec!["name"]),
            (
                "payees edit",
                "e",
                "edit a Payee: its name, default Category and match rules",
                vec!["payee"],
            ),
            (
                "payees delete",
                "d",
                "delete a Payee, or deactivate one that's in use",
                vec!["payee"],
            ),
            (
                "payees reactivate",
                "r",
                "bring back a deactivated Payee",
                vec!["payee"],
            ),
        ] {
            let row = entries
                .iter()
                .find(|entry| entry.name == name)
                .unwrap_or_else(|| panic!("{name} is listed"));
            assert_eq!(row.key.as_deref(), Some(key), "{name}");
            assert_eq!((row.description)(), description, "{name}");
            assert_eq!(
                row.arguments
                    .iter()
                    .map(|argument| argument.placeholder)
                    .collect::<Vec<_>>(),
                arguments,
                "{name}"
            );
        }
        for dropped in [
            "categories rename",
            "categories move",
            "payees match",
            "tags delete",
        ] {
            assert!(
                entries.iter().all(|entry| entry.name != dropped),
                "{dropped}"
            );
        }
    }

    #[test]
    fn the_bills_budgets_documents_inventory_and_reports_tables_are_listed_as_the_reference_gives_them()
     {
        crate::locale::init_for_tests();
        let entries = defaults();
        for (name, key, description, arguments) in [
            ("bills", "g w", "your upcoming Bills and Bill Plans", vec![]),
            ("bills new", "n", "add a Bill Plan", vec!["name"]),
            (
                "bills edit",
                "e",
                "edit a Bill Plan, the selected one by default",
                vec!["bill-plan"],
            ),
            (
                "bills pay",
                "p",
                "pay the selected Bill, recording its Transaction",
                vec![],
            ),
            (
                "bills skip",
                "s",
                "skip the selected Bill, leaving no Transaction",
                vec![],
            ),
            (
                "budgets",
                "g b",
                "your Budgets: each Category's month against its Category Limit",
                vec![],
            ),
            ("budgets new", "n", "create a Budget", vec!["name"]),
            (
                "budgets switch",
                "B",
                "switch to another Budget",
                vec!["budget"],
            ),
            (
                "budgets budget-category",
                "c",
                "start budgeting a Category",
                vec!["category", "amount"],
            ),
            (
                "budgets set-amount",
                "e",
                "set a Category's Budget Amount for the month, the selected one by default",
                vec!["category", "amount"],
            ),
            (
                "budgets stop",
                "s",
                "stop budgeting a Category from this month",
                vec!["category"],
            ),
            (
                "budgets fill",
                "f",
                "Fill a month from the one before or the 3-month average",
                vec![],
            ),
            (
                "budgets export",
                "x",
                "export the Budget History as CSV",
                vec![],
            ),
            (
                "documents",
                "g f",
                "receipts, statements and what they prove",
                vec![],
            ),
            (
                "documents add",
                "a",
                "add a Document you already know the meaning of",
                vec!["path"],
            ),
            (
                "documents import",
                "I",
                "import files into the Inbox",
                vec!["path"],
            ),
            ("documents edit", "e", "edit the selected Document", vec![]),
            (
                "documents accept-all",
                "Y",
                "accept every Strong Suggested Link in the Inbox",
                vec![],
            ),
            (
                "document-types new",
                "n",
                "add a Document Type",
                vec!["name"],
            ),
            (
                "document-types remove",
                "x",
                "remove a Document Type, the selected one by default",
                vec!["document-type"],
            ),
            ("locations new", "n", "add a Location", vec!["name"]),
            (
                "locations edit",
                "e",
                "edit a Location, the selected one by default",
                vec!["location"],
            ),
            (
                "areas new",
                "a",
                "add an Area to a Location, the selected one by default",
                vec!["location"],
            ),
            ("areas edit", "e", "edit the selected Area", vec![]),
            ("areas remove", "x", "remove the selected Area", vec![]),
            (
                "inventory",
                "",
                "what you own, by Location and Area",
                vec![],
            ),
            (
                "reports",
                "",
                "net worth, spending and variance reports",
                vec![],
            ),
        ] {
            let row = entries
                .iter()
                .find(|entry| entry.name == name)
                .unwrap_or_else(|| panic!("{name} is listed"));
            assert_eq!(row.key.clone().unwrap_or_default(), key, "{name}");
            assert_eq!((row.description)(), description, "{name}");
            assert_eq!(
                row.arguments
                    .iter()
                    .map(|argument| argument.placeholder)
                    .collect::<Vec<_>>(),
                arguments,
                "{name}"
            );
        }
        for name in ["inventory", "reports"] {
            let row = entries.iter().find(|entry| entry.name == name).expect(name);
            assert_eq!(row.unavailable, Some(Unavailable::NotYetBuilt), "{name}");
        }
        for dropped in [
            "bills next-tab",
            "bills all",
            "bills show-paid",
            "budgets next-tab",
            "budgets progress",
            "budgets previous-period",
            "inventory new",
            "inventory add-area",
        ] {
            assert!(
                entries.iter().all(|entry| entry.name != dropped),
                "{dropped}"
            );
        }
    }

    #[test]
    fn the_transactions_and_balance_checks_tables_are_listed_as_the_reference_gives_them() {
        crate::locale::init_for_tests();
        let entries = defaults();
        for (name, key, description, arguments) in [
            (
                "transactions",
                "g t",
                "your Transactions across every Account, newest first",
                vec![],
            ),
            (
                "transactions new",
                "n",
                "add a Transaction",
                vec!["account"],
            ),
            (
                "transactions edit",
                "e",
                "edit the selected Transaction",
                vec![],
            ),
            (
                "transactions delete",
                "d",
                "delete the selected Transaction, confirming by Payee and amount",
                vec![],
            ),
            (
                "transactions filter",
                "f",
                "filter the Transactions by Account, Status, date and text",
                vec![],
            ),
            (
                "transactions import",
                "i",
                "bring a bank statement's lines in as Transactions",
                vec!["path"],
            ),
            (
                "balance-checks",
                "g k",
                "your Balance Checks by Account, and whether each agrees",
                vec![],
            ),
            (
                "balance-checks new",
                "n",
                "record what a statement says an Account's Balance is",
                vec!["account", "date", "balance"],
            ),
            (
                "balance-checks edit",
                "e",
                "edit the selected Balance Check",
                vec![],
            ),
            (
                "balance-checks delete",
                "d",
                "delete the selected Balance Check",
                vec![],
            ),
        ] {
            let row = entries
                .iter()
                .find(|entry| entry.name == name)
                .unwrap_or_else(|| panic!("{name} is listed"));
            assert_eq!(row.key.as_deref(), Some(key), "{name}");
            assert_eq!((row.description)(), description, "{name}");
            assert_eq!(
                row.arguments
                    .iter()
                    .map(|argument| argument.placeholder)
                    .collect::<Vec<_>>(),
                arguments,
                "{name}"
            );
        }
        for dropped in [
            "import",
            "balance-checks import",
            "txn",
            "transactions recent",
        ] {
            assert!(
                entries.iter().all(|entry| entry.name != dropped),
                "{dropped}"
            );
        }
        for (name, unavailable) in [
            ("transactions delete", Some(Unavailable::NotYetBuilt)),
            ("balance-checks new", Some(Unavailable::NotYetBuilt)),
            ("transactions import", None),
            ("transactions new", None),
        ] {
            let row = entries
                .iter()
                .find(|entry| entry.name == name)
                .unwrap_or_else(|| panic!("{name} is listed"));
            assert_eq!(row.unavailable, unavailable, "{name}");
        }
    }
}
