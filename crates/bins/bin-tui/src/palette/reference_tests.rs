//! Holds `docs/commands.md` to the TUI's palette entries (ADR-0065), as the Desktop's
//! `tests/commands_reference.rs` does to its own: each group table's Command, Shortcut key and Ledger
//! columns must agree with the entries on name and Argument signature, key and whether a Ledger is
//! needed, with no Command on one side only. The Description column is not checked: descriptions
//! are Messages and may be worded per Locale. The key-only rows are the Desktop test's to check,
//! since both Clients read them from the same keymaps.
//!
//! The entries are read with a Ledger open, under the default keys. A disagreement is fixed in the
//! owning keymap or in `lib-shell`'s `ShellCommand::needs_ledger` or `ClientCommand::needs_ledger`;
//! if the reference itself is wrong, raise it rather than editing the reference to fit.

use lib_core::configuration::KeyBindingConfig;

use lib_settings::SettingsPage;
use lib_shell::PaletteEffect;

use super::entries;

/// One Command row: its signature, its key (empty with none) and whether it needs a Ledger.
type Row = (String, String, bool);

/// The reference's Command rows, key-only rows left out. A Command row is a table row whose first
/// cell starts with `` `: `` (the Desktop's parser reads the same rule).
pub(crate) fn reference() -> Vec<Row> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../docs/commands.md");
    let text = std::fs::read_to_string(path).expect("docs/commands.md is readable");
    text.lines()
        .filter(|line| line.starts_with("| "))
        .filter_map(|line| {
            let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
            let [command, key, _description, ledger] = cells[..] else {
                return None;
            };
            if !command.starts_with("`:") {
                return None;
            }
            let bare = |cell: &str| cell.trim_matches('`').to_string();
            let key = if key == "—" {
                String::new()
            } else {
                bare(key)
            };
            Some((
                bare(command).trim_start_matches(':').to_string(),
                key,
                ledger == "yes",
            ))
        })
        .collect()
}

/// The palette's entries as reference rows.
fn listed() -> Vec<Row> {
    entries(&KeyBindingConfig::default(), true)
        .into_iter()
        .map(|entry| {
            (
                lib_shell::signature(entry.name, entry.arguments),
                entry.key.unwrap_or_default(),
                match entry.effect {
                    PaletteEffect::Shell(command) => command.needs_ledger(),
                    PaletteEffect::Client { effect, .. } => {
                        effect.needs_ledger(SettingsPage::needs_ledger)
                    }
                },
            )
        })
        .collect()
}

#[test]
fn the_reference_lists_the_commands_the_tuis_entries_build() {
    let reference = reference();
    let built = listed();
    let mut problems = Vec::new();
    for row in &reference {
        if !built.contains(row) {
            let near = built.iter().find(|built| built.0 == row.0);
            problems.push(format!("reference {row:?}, entries {near:?}"));
        }
    }
    for row in &built {
        if !reference.iter().any(|reference| reference.0 == row.0) {
            problems.push(format!("entries list {row:?}, the reference doesn't"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert_eq!(reference.len(), built.len(), "the Command totals");
}
