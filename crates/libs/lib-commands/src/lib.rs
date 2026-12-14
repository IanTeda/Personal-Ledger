//! The one Command set both Clients' palettes list (ADR-0065): the global keymap's, `lib-settings`'
//! page and Colour Commands, then every module page's, each under its `docs/commands.md` group.
//!
//! A composition crate, not a feature crate: no Presenter, ports or Messages, only the keymaps
//! read together, and the Message layers their descriptions are read from ([`LAYERS`]). It is not `lib-shell` because the Shell reaches no module, and its palette is
//! generic over the Settings page so it never names one; the listing has to name every module's
//! keymap, so it lives here, where only the two Clients reach it (#1650).
//!
//! **The keymap is the table** (#846, ADR-0037's 2026-10-30 amendment): every binding is marked
//! `Listed` or `Hidden` (`lib_viper::keymap::Palette`), and each `Listed` one is listed with its
//! live key. A module's come from every built page's keymaps under `[keybindings]`
//! ([`module_pages`]), whether or not a Client hosts the page: the listing is the whole Command
//! set, always, and each Client decides only what it hasn't built. It stops at [`Listing`]s: each
//! Client builds its palette once with [`availability`] over its own not-yet-built answer and its
//! placeholder screens, which pairs them with the one Ledger rule, [`needs_ledger`], and hands the
//! listings on change (`PalettePresenter::set_listings`); the palette builds the entries.

mod error;
#[cfg(feature = "test-support")]
pub mod reference;

pub use error::{Error, Result};

use lib_core::configuration::KeyBindingConfig;
use lib_settings::{SettingsFrameEvent, SettingsPage};
use lib_shell::palette::page_listings;
use lib_shell::{Availability, ClientCommand, CommandGroup, Listing, Noun, PaletteEffect};
use lib_viper::keymap::PageBinding;

/// Where a module Command acts: a Settings page, a screen, or a screen no Client has built yet.
pub type ModulePage = lib_shell::ActiveView<SettingsPage>;

/// What a palette Command does: the Shell's own (a global keymap's Command), or `lib-shell`'s
/// [`ClientCommand`] over the Settings pages, which the Client runs once its destination shows.
pub type Effect = PaletteEffect<SettingsPage, ClientCommand<SettingsPage>>;

/// The Message layers every listing's description reads, one per crate whose keymap
/// [`module_pages`] or [`listings_over`] lists. A Client loads them beside its own, or its palette
/// shows `⟦id⟧` for each Command whose module layer it left out. `lib-shell`'s global
/// keymap reads `lib-locale`'s shared Catalogue, which every Client already has.
pub const LAYERS: &[lib_locale::runtime::Layer] = &[
    lib_settings::msg::LAYER,
    lib_logs::msg::LAYER,
    lib_accounts::msg::LAYER,
    lib_assistant::msg::LAYER,
    lib_balance_checks::msg::LAYER,
    lib_bills::msg::LAYER,
    lib_budgets::msg::LAYER,
    lib_categories::msg::LAYER,
    lib_documents::msg::LAYER,
    lib_institutions::msg::LAYER,
    lib_inventory::msg::LAYER,
    lib_payees::msg::LAYER,
    lib_prices::msg::LAYER,
    lib_tags::msg::LAYER,
    lib_transactions::msg::LAYER,
    lib_units::msg::LAYER,
];

/// Whether `effect` needs an Open Ledger, as `docs/commands.md`'s Ledger column says, whether or not
/// a Client has built it: a Shell Command by [`lib_shell::ShellCommand::needs_ledger`], a Settings
/// page by [`SettingsPage::needs_ledger`], a module Command by its page (a Settings page by the
/// same, a screen or a placeholder by its [`Noun`]), and a Colour Command never, since it sets a
/// Preference.
pub fn needs_ledger(effect: &Effect) -> bool {
    match effect {
        PaletteEffect::Shell(command) => command.needs_ledger(),
        PaletteEffect::Client { effect, .. } => match effect {
            ClientCommand::OpenSettingsPage(page) => page.needs_ledger(),
            // Fetch now is the one Command on This device's Price Sources that needs a Ledger.
            ClientCommand::Module {
                page: ModulePage::Settings(page),
                command,
            } => page.needs_ledger() || *command == lib_prices::keymap::FETCH,
            ClientCommand::Module { page, .. } => page.noun().needs_ledger(),
            ClientCommand::Colour { .. } => false,
        },
    }
}

/// What a Client builds its palette with: its own `not_yet_built` answer and the screens it draws
/// a `placeholder` for, beside the one Ledger rule, [`needs_ledger`]. `lib-shell` asks them in its
/// one order.
pub fn availability(
    not_yet_built: fn(&Effect) -> bool,
    placeholder: fn(Noun) -> bool,
) -> Availability<Effect> {
    Availability {
        not_yet_built,
        needs_ledger,
        placeholder,
    }
}

/// Every Command listed under `config`: [`listings_over`] every page [`module_pages`] lists.
pub fn listings(config: &KeyBindingConfig) -> Vec<Listing<Effect>> {
    listings_over(config, module_pages(config))
}

/// The global keymap's Commands, then Settings' and Colour's, then each of `pages`', in
/// `docs/commands.md`'s group order once the palette groups them. A Client that
/// lists a page's keys differently (the TUI's legacy Settings forms) passes its own `pages`.
pub fn listings_over(
    config: &KeyBindingConfig,
    pages: impl IntoIterator<Item = (ModulePage, Vec<PageBinding>)>,
) -> Vec<Listing<Effect>> {
    let mut listings: Vec<Listing<Effect>> = lib_shell::global_listings(config)
        .into_iter()
        .map(|listing| listing.map_effect(PaletteEffect::Shell))
        .collect();
    listings.extend(settings_listings(config));
    listings.extend(module_listings(pages));
    listings
}

/// Every page with a page keymap and its keys under `config`, listed whether or not a Client
/// hosts it (ADR-0065): first each screen not yet built (Balance checks', every Command not yet
/// built, so running one shows the screen's placeholder, #1605), then each built page, reading
/// every keymap the page owns from its crates' keymap functions, so a rebind's chord is the live
/// one.
pub fn module_pages(config: &KeyBindingConfig) -> Vec<(ModulePage, Vec<PageBinding>)> {
    use lib_settings::keymap as settings_keymap;
    vec![
        (
            ModulePage::Placeholder(Noun::BalanceChecks),
            PageBinding::all_of(&lib_balance_checks::keymap::balance_checks_page_keymap(
                config,
            )),
        ),
        (
            ModulePage::Settings(SettingsPage::Accounts),
            PageBinding::all_of(&lib_accounts::keymap::accounts_page_keymap(config)),
        ),
        (
            ModulePage::Bills,
            PageBinding::all_of(&lib_bills::keymap::bills_page_keymap(config)),
        ),
        (
            ModulePage::Budgets,
            PageBinding::all_of(&lib_budgets::keymap::budgets_page_keymap(config)),
        ),
        (
            ModulePage::Settings(SettingsPage::Categories),
            PageBinding::all_of(&lib_categories::keymap::categories_page_keymap(config)),
        ),
        (
            ModulePage::Documents,
            PageBinding::all_of(&lib_documents::keymap::documents_page_keymap(config)),
        ),
        (
            ModulePage::Settings(SettingsPage::Documents),
            PageBinding::all_of(&lib_documents::keymap::document_types_page_keymap(config)),
        ),
        (
            ModulePage::Settings(SettingsPage::Institutions),
            PageBinding::all_of(&lib_institutions::keymap::institutions_page_keymap(config)),
        ),
        (
            ModulePage::Settings(SettingsPage::Inventory),
            PageBinding::all_of(&lib_inventory::keymap::inventory_page_keymap(config)),
        ),
        (
            ModulePage::Settings(SettingsPage::Payees),
            PageBinding::all_of(&lib_payees::keymap::payees_page_keymap(config)),
        ),
        (
            ModulePage::Settings(SettingsPage::Tags),
            PageBinding::all_of(&lib_tags::keymap::tags_page_keymap(config)),
        ),
        (
            ModulePage::Settings(SettingsPage::AiAssistants),
            PageBinding::all_of(&lib_assistant::keymap::assistants_page_keymap(config)),
        ),
        (
            ModulePage::Settings(SettingsPage::PriceSources),
            PageBinding::all_of(&lib_prices::keymap::price_sources_page_keymap(config)),
        ),
        (
            ModulePage::Settings(SettingsPage::Permissions),
            PageBinding::all_of(&lib_assistant::keymap::permissions_page_keymap(config)),
        ),
        (
            ModulePage::Settings(SettingsPage::Logs),
            PageBinding::all_of(&lib_logs::keymap::logs_keymap(config)),
        ),
        (
            ModulePage::Settings(SettingsPage::SyncServer),
            PageBinding::all_of(&settings_keymap::sync_server_keymap(config)),
        ),
        (
            ModulePage::Settings(SettingsPage::Backups),
            PageBinding::all_of(&settings_keymap::backups_keymap(config)),
        ),
        (
            ModulePage::Transactions,
            PageBinding::all_of(&lib_transactions::keymap::transactions_page_keymap(config)),
        ),
        (
            ModulePage::Settings(SettingsPage::Units),
            PageBinding::all_of(&lib_units::keymap::desktop_units_page_keymap(config)),
        ),
    ]
}

/// The Commands `lib-settings`' keymaps list: `settings <page>` for each Settings page, and the
/// Colour Commands, shown on Settings › Display. Every one is listed whether or not its page is
/// built.
fn settings_listings(config: &KeyBindingConfig) -> Vec<Listing<Effect>> {
    let pages = lib_settings::keymap::settings_page_keymap(config);
    let colour = lib_settings::keymap::colour_keymap(config);
    let page_listings = pages.bindings().filter_map(|bound| {
        let SettingsFrameEvent::OpenPage(page) = pages.event_for(bound.command)? else {
            return None;
        };
        Some(Listing::of(
            bound,
            CommandGroup::Settings,
            ClientCommand::OpenSettingsPage(page).palette_effect(),
        ))
    });
    let colour_listings = colour.bindings().map(|bound| {
        Listing::of(
            bound,
            CommandGroup::Colour,
            ClientCommand::Colour {
                page: SettingsPage::Display,
                command: bound.command,
            }
            .palette_effect(),
        )
    });
    page_listings.chain(colour_listings).collect()
}

/// The Commands each of `pages` lists, as `lib-shell` lists a page ([`page_listings`]): each
/// running on its page, grouped by its view and listed once.
fn module_listings(
    pages: impl IntoIterator<Item = (ModulePage, Vec<PageBinding>)>,
) -> Vec<Listing<Effect>> {
    pages
        .into_iter()
        .flat_map(|(page, keys)| page_listings(page, &keys, settings_group))
        .collect()
}

/// The group a Settings page's Commands sit under: its module's for a page that is a module's
/// View, the This device and info pages under Settings.
fn settings_group(page: SettingsPage) -> CommandGroup {
    match page {
        SettingsPage::Units => CommandGroup::Units,
        SettingsPage::Institutions => CommandGroup::Institutions,
        SettingsPage::Accounts => CommandGroup::Accounts,
        SettingsPage::Categories => CommandGroup::Categories,
        SettingsPage::Tags => CommandGroup::Tags,
        SettingsPage::Payees => CommandGroup::Payees,
        SettingsPage::General
        | SettingsPage::Documents
        | SettingsPage::Inventory
        | SettingsPage::Permissions
        | SettingsPage::Ledger
        | SettingsPage::Display
        | SettingsPage::SyncServer
        | SettingsPage::Backups
        | SettingsPage::Logs
        | SettingsPage::About
        | SettingsPage::AiAssistants
        | SettingsPage::PriceSources
        | SettingsPage::History => CommandGroup::Settings,
    }
}

#[cfg(test)]
mod tests {
    use lib_shell::ShellCommand;
    use lib_viper::keymap::Palette;

    use super::*;

    /// The listed name, which every listing has.
    fn name_of(listing: &Listing<Effect>) -> &'static str {
        match listing.binding.palette {
            Palette::Listed { name, .. } => name,
            Palette::Hidden => "",
        }
    }

    #[test]
    fn a_pages_verb_row_shows_the_chord_its_keys_hold() {
        let pages = vec![(
            ModulePage::Settings(SettingsPage::Accounts),
            vec![PageBinding {
                command: lib_viper::keymap::NEW,
                chord: "ctrl+shift+n".to_string(),
                palette: Palette::Listed {
                    name: "accounts new",
                    description: || "add an account".to_string(),
                    arguments: &[],
                    aliases: &[],
                },
                not_yet_built: false,
            }],
        )];
        let row = module_listings(pages)
            .into_iter()
            .find(|listing| name_of(listing) == "accounts new")
            .expect("the accounts new row");
        assert_eq!(row.binding.chord, "ctrl+shift+n");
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
        for listing in module_listings(module_pages(&config)) {
            let PaletteEffect::Client {
                effect: ClientCommand::Module { command, .. },
                ..
            } = listing.effect
            else {
                panic!(
                    "{} is a module's but runs no module Command",
                    name_of(&listing)
                );
            };
            assert!(!hidden.contains(&command), "{command}");
        }
    }

    #[test]
    fn a_page_lists_its_commands_under_its_live_keys_once_each() {
        let config = KeyBindingConfig::overriding(lib_units::keymap::SET_BASE, "ctrl+b");
        let (_, mut keys) = module_pages(&config)
            .into_iter()
            .find(|(page, _)| *page == ModulePage::Settings(SettingsPage::Units))
            .expect("the Units page is listed");
        // A second keymap holding the same Command, as a tab's beside its page's.
        keys.extend(keys.clone());

        let listed = module_listings([(ModulePage::Settings(SettingsPage::Units), keys)]);

        let set_base: Vec<_> = listed
            .iter()
            .filter(|listing| name_of(listing) == "units set-base")
            .collect();
        assert_eq!(set_base.len(), 1, "listed once");
        assert_eq!(set_base[0].binding.chord, "ctrl+b");
        assert_eq!(set_base[0].group, CommandGroup::Units);
        assert_eq!(
            set_base[0].effect,
            ClientCommand::Module {
                page: ModulePage::Settings(SettingsPage::Units),
                command: lib_units::keymap::SET_BASE,
            }
            .palette_effect()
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
            not_yet_built: false,
        };

        let listed = module_listings([
            (ModulePage::Settings(SettingsPage::Units), vec![shared("e")]),
            (ModulePage::Bills, vec![shared("f")]),
        ]);

        let rows: Vec<_> = listed
            .iter()
            .filter(|listing| name_of(listing) == "shared verb")
            .collect();
        assert_eq!(rows.len(), 2, "one row per page");
        assert_eq!(rows[0].group, CommandGroup::Units);
        assert_eq!(rows[1].group, CommandGroup::Bills);
    }

    #[test]
    fn listings_over_lists_the_global_keymap_then_settings_then_the_pages_given() {
        let config = KeyBindingConfig::default();
        let listed = listings_over(&config, [(ModulePage::Bills, Vec::new())]);

        let global = lib_shell::global_listings(&config).len();
        assert!(
            listed[..global]
                .iter()
                .all(|listing| matches!(listing.effect, PaletteEffect::Shell(_)))
        );
        assert!(listed[global..].iter().all(|listing| matches!(
            listing.effect,
            PaletteEffect::Client {
                effect: ClientCommand::OpenSettingsPage(_) | ClientCommand::Colour { .. },
                ..
            }
        )));
        assert!(
            listed
                .iter()
                .any(|listing| listing.effect == PaletteEffect::Shell(ShellCommand::ToggleRail))
        );
    }

    #[test]
    fn listings_lists_every_module_page() {
        let config = KeyBindingConfig::default();
        let listed = listings(&config);
        for (page, _) in module_pages(&config) {
            assert!(
                listed.iter().any(|listing| matches!(
                    listing.effect,
                    PaletteEffect::Client {
                        effect: ClientCommand::Module { page: on, .. },
                        ..
                    } if on == page
                )),
                "{page:?} lists a Command"
            );
        }
    }

    fn module(page: ModulePage) -> Effect {
        ClientCommand::Module {
            page,
            command: lib_viper::keymap::EDIT,
        }
        .palette_effect()
    }

    #[test]
    fn a_shell_command_needs_a_ledger_as_the_shell_says() {
        assert!(needs_ledger(&PaletteEffect::Shell(ShellCommand::Close)));
        assert!(needs_ledger(&PaletteEffect::Shell(ShellCommand::Jump(
            Noun::Bills
        ))));
        assert!(!needs_ledger(&PaletteEffect::Shell(ShellCommand::Help)));
        assert!(!needs_ledger(&PaletteEffect::Shell(ShellCommand::Jump(
            Noun::Dashboard
        ))));
    }

    #[test]
    fn a_settings_page_needs_a_ledger_only_on_this_ledger() {
        let open = |page| ClientCommand::OpenSettingsPage(page).palette_effect();
        assert!(needs_ledger(&open(SettingsPage::Units)));
        assert!(!needs_ledger(&open(SettingsPage::Display)));
    }

    #[test]
    fn a_module_command_needs_a_ledger_by_its_page() {
        assert!(needs_ledger(&module(ModulePage::Settings(
            SettingsPage::Units
        ))));
        assert!(!needs_ledger(&module(ModulePage::Settings(
            SettingsPage::Logs
        ))));
        assert!(needs_ledger(&module(ModulePage::Bills)));
        assert!(needs_ledger(&module(ModulePage::Placeholder(
            Noun::BalanceChecks
        ))));
    }

    #[test]
    fn a_colour_command_never_needs_a_ledger() {
        let colour = ClientCommand::Colour {
            page: SettingsPage::Ledger,
            command: "colour_theme",
        }
        .palette_effect();
        assert!(!needs_ledger(&colour));
    }

    #[test]
    fn availability_pairs_the_clients_answers_with_the_ledger_rule() {
        let built = availability(|_| false, |_| false);
        assert!(!(built.not_yet_built)(&module(ModulePage::Bills)));
        assert!((built.needs_ledger)(&module(ModulePage::Bills)));
        assert!(!(built.placeholder)(Noun::BalanceChecks));
        let nothing = availability(|_| true, |noun| noun == Noun::BalanceChecks);
        assert!((nothing.not_yet_built)(&module(ModulePage::Bills)));
        assert!((nothing.placeholder)(Noun::BalanceChecks));
    }

    #[test]
    fn a_settings_page_that_is_a_modules_view_groups_under_its_module() {
        assert_eq!(
            settings_group(SettingsPage::Accounts),
            CommandGroup::Accounts
        );
        assert_eq!(settings_group(SettingsPage::Logs), CommandGroup::Settings);
    }
}
