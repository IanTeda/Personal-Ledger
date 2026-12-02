//! Holds `docs/commands.md` to the Desktop's built palette entries and keymaps (ADR-0065).
//!
//! Each group table's Command, Shortcut key and Ledger columns must agree with the entries on name
//! and Argument signature, key and whether a Ledger is needed, with no Command on one side only;
//! its key-only rows (`—` in the Command column) must be the keys of the `Hidden` bindings. The
//! Description column is not checked: descriptions are Messages and may be worded per Locale. Both
//! Clients build from the same keymaps, so the key-only rows checked here cover the TUI's too.
//!
//! The entries are read with a Ledger open, every page's Commands listed whether or not it is
//! hosted; the TUI's `src/palette/reference_tests.rs` holds its entries alike. `key_clashes.rs`
//! fails a page binding on a key the Shell keeps, and this test fails when the reference disagrees
//! with the keymaps, so together they stop a reference edit from bringing a clash back: keep both.
//!
//! A disagreement is fixed in the owning keymap; if the reference itself is wrong, stop and raise
//! it rather than editing the reference to fit.

use std::collections::BTreeSet;

use bin_desktop::navigation::reference::{ListedCommand, hidden_keys, listed};

/// One Command row of the reference.
type Row = (String, String, bool);

/// The reference's Command rows and its key-only rows' keys.
#[cfg(test)]
fn reference() -> (Vec<Row>, BTreeSet<String>) {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../docs/commands.md");
    let text = std::fs::read_to_string(path).expect("docs/commands.md is readable");
    let mut commands = Vec::new();
    let mut keys = BTreeSet::new();
    for line in text.lines().filter(|line| line.starts_with("| ")) {
        let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
        let [command, key, _description, ledger] = cells[..] else {
            continue;
        };
        if command == "Command" || command.starts_with("---") {
            continue;
        }
        let bare = |cell: &str| cell.trim_matches('`').to_string();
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
        } else {
            let signature = bare(command).trim_start_matches(':').to_string();
            let key = if key == "—" {
                String::new()
            } else {
                bare(key)
            };
            commands.push((signature, key, ledger == "yes"));
        }
    }
    (commands, keys)
}

/// Hidden keys the reference leaves out on purpose: the Transactions filter's own field keys and
/// the Import's pick-list keys, which are a Dialog's, and `docs/commands.md` lists no Dialog's.
const UNLISTED: [&str; 3] = ["ctrl+enter", "ctrl+n", "ctrl+p"];

fn rows(listed: Vec<ListedCommand>) -> Vec<Row> {
    listed
        .into_iter()
        .map(|command| (command.signature, command.key, command.needs_ledger))
        .collect()
}

#[test]
fn the_reference_lists_the_commands_the_entries_build() {
    let (reference, _) = reference();
    let built = rows(listed());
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

#[test]
fn the_reference_key_only_rows_are_the_hidden_bindings_keys() {
    let (_, reference) = reference();
    let hidden: BTreeSet<String> = hidden_keys()
        .into_iter()
        .filter(|key| !key.is_empty() && !UNLISTED.contains(&key.as_str()))
        .collect();
    let missing: Vec<_> = reference.difference(&hidden).collect();
    let extra: Vec<_> = hidden.difference(&reference).collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "in the reference only {missing:?}; hidden bindings only {extra:?}"
    );
}
