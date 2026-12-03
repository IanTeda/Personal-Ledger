//! `docs/commands.md` as rows, and the listing as the same rows, so one test holds the reference
//! to the Command set both Clients list (ADR-0065), and the Desktop's palette UI test counts the
//! reference's Commands. Behind `test-support`: nothing ships it.
//!
//! A Command row is a table row whose first cell starts with `` `: ``; a key-only row has `—` in
//! that cell and its keys in the Shortcut key cell. The Description column is not read:
//! descriptions are Messages and may be worded per Locale.

use std::collections::BTreeSet;

use lib_core::configuration::KeyBindingConfig;
use lib_settings::SettingsPage;
use lib_viper::keymap::{PageBinding, Palette};

use crate::{listings, module_pages};

/// One Command row: its signature (the name then each Argument's placeholder, as typed), its key
/// (empty with none) and whether it needs an Open Ledger.
pub type Row = (String, String, bool);

/// The reference's Command rows and its key-only rows' keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    pub commands: Vec<Row>,
    pub keys: BTreeSet<String>,
}

/// Reads `docs/commands.md`.
#[expect(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "test support: a missing or malformed reference should fail the test loudly"
)]
pub fn reference() -> Reference {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../docs/commands.md");
    let text = std::fs::read_to_string(path).expect("docs/commands.md is readable");
    let mut commands = Vec::new();
    let mut keys = BTreeSet::new();
    for line in text.lines().filter(|line| line.starts_with("| ")) {
        let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
        let [command, key, _description, ledger] = cells[..] else {
            continue;
        };
        if command == "—" {
            // The backticked keys of the cell, a `1` to `5` range spelled out.
            let ticked: Vec<&str> = key.split('`').skip(1).step_by(2).collect();
            if key.contains(" to ") {
                let [first, last] = ticked[..] else {
                    panic!("a range of two keys: {key}");
                };
                keys.extend(
                    (first.parse::<u8>().unwrap()..=last.parse::<u8>().unwrap())
                        .map(|digit| digit.to_string()),
                );
            } else {
                keys.extend(ticked.into_iter().map(str::to_string));
            }
        } else if command.starts_with("`:") {
            let bare = |cell: &str| cell.trim_matches('`').to_string();
            let signature = bare(command).trim_start_matches(':').to_string();
            let key = if key == "—" {
                String::new()
            } else {
                bare(key)
            };
            commands.push((signature, key, ledger == "yes"));
        }
    }
    Reference { commands, keys }
}

/// Every Command [`listings`] lists under `config`, as reference rows in list order. Whether one
/// needs a Ledger is its effect's, whether or not a Client has built it.
pub fn listed(config: &KeyBindingConfig) -> Vec<Row> {
    let mut listings = listings(config);
    // The palette's own order: by group, otherwise as listed (a stable sort).
    listings.sort_by_key(|listing| listing.group);
    listings
        .into_iter()
        .filter_map(|listing| {
            let Palette::Listed {
                name, arguments, ..
            } = listing.binding.palette
            else {
                return None;
            };
            Some((
                lib_shell::signature(name, arguments),
                listing.binding.chord,
                listing.effect.needs_ledger(SettingsPage::needs_ledger),
            ))
        })
        .collect()
}

/// The chord of every `Hidden` binding under `config`, in each listed page's keymaps and the
/// Shell's, Settings' and the keymaps no page lists (Unit prices', the Transactions filter's and
/// the Import's).
pub fn hidden_keys(config: &KeyBindingConfig) -> Vec<String> {
    use lib_settings::keymap as settings;
    let others = [
        PageBinding::all_of(&lib_shell::global_keymap(config)),
        PageBinding::all_of(&settings::settings_page_keymap(config)),
        PageBinding::all_of(&settings::colour_keymap(config)),
        PageBinding::all_of(&settings::settings_frame_keymap(config)),
        PageBinding::all_of(&settings::general_keymap(config)),
        PageBinding::all_of(&settings::display_keymap(config)),
        PageBinding::all_of(&settings::ledger_keymap(config)),
        PageBinding::all_of(&lib_units::keymap::unit_prices_keymap(config)),
        PageBinding::all_of(&lib_transactions::keymap::transactions_filter_keymap(
            config,
        )),
        PageBinding::all_of(&lib_transaction_import::keymap::import_select_keymap(
            config,
        )),
        PageBinding::all_of(&lib_transaction_import::keymap::import_keymap(config)),
    ];
    module_pages(config)
        .into_iter()
        .map(|(_, keys)| keys)
        .chain(others)
        .flatten()
        .filter(|binding| matches!(binding.palette, Palette::Hidden))
        .map(|binding| binding.chord)
        .collect()
}
