//! Parses `docs/commands.md` once for both Desktop test binaries (`commands_reference.rs` and the
//! `ui` suite's palette test), so they agree on what the reference lists (ADR-0065).
//!
//! A Command row is a table row whose first cell starts with `` `: ``; a key-only row has `—` in
//! that cell and its keys in the Shortcut key cell. The TUI's `src/palette/reference_tests.rs`
//! reads the Command rows by the same rule.

use std::collections::BTreeSet;

/// One Command row of the reference: its signature, its key (empty with none) and whether it
/// needs a Ledger.
pub type Row = (String, String, bool);

/// The reference's Command rows and its key-only rows' keys.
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
