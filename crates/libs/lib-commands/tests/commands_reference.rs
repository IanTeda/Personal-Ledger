//! Holds `docs/commands.md` to the Command set both Clients list (ADR-0065).
//!
//! Each group table's Command, Shortcut key and Ledger columns must agree with the listing on name
//! and Argument signature, key and whether a Ledger is needed, with no Command on one side only;
//! its key-only rows (`—` in the Command column) must be the keys of the `Hidden` bindings. Both
//! Clients list from `lib_commands::listings`, so this one test covers both.
//!
//! The listing is read under the default keys, every page's Commands listed whether or not a
//! Client hosts it. The Desktop's `key_clashes.rs` fails a page binding on a key the Shell keeps,
//! and this test fails when the reference disagrees with the keymaps, so together they stop a
//! reference edit from bringing a clash back: keep both.
//!
//! A disagreement is fixed in the owning keymap or in `lib-shell`'s `ShellCommand::needs_ledger`
//! or `ClientCommand::needs_ledger`; if the reference itself is wrong, stop and raise it rather
//! than editing the reference to fit.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration test crate: a failed setup should fail the test"
)]

use std::collections::BTreeSet;

use lib_commands::reference::{hidden_keys, listed, reference};
use lib_core::configuration::KeyBindingConfig;

/// Hidden keys the reference leaves out on purpose: the Transactions filter's own field keys and
/// the Import's pick-list keys, which are a Dialog's, and `docs/commands.md` lists no Dialog's.
const UNLISTED: [&str; 3] = ["ctrl+enter", "ctrl+n", "ctrl+p"];

#[test]
fn the_reference_lists_the_commands_and_hidden_keys_the_keymaps_build() {
    let config = KeyBindingConfig::default();
    let reference = reference();
    let built = listed(&config);
    let mut problems = Vec::new();
    for row in &reference.commands {
        if !built.contains(row) {
            let near = built.iter().find(|built| built.0 == row.0);
            problems.push(format!("reference {row:?}, listing {near:?}"));
        }
    }
    for row in &built {
        if !reference
            .commands
            .iter()
            .any(|reference| reference.0 == row.0)
        {
            problems.push(format!("the listing has {row:?}, the reference doesn't"));
        }
    }
    if reference.commands.len() != built.len() {
        problems.push(format!(
            "the Command totals: reference {}, listing {}",
            reference.commands.len(),
            built.len()
        ));
    }

    let hidden: BTreeSet<String> = hidden_keys(&config)
        .into_iter()
        .filter(|key| !key.is_empty() && !UNLISTED.contains(&key.as_str()))
        .collect();
    let missing: Vec<_> = reference.keys.difference(&hidden).collect();
    let extra: Vec<_> = hidden.difference(&reference.keys).collect();
    if !missing.is_empty() || !extra.is_empty() {
        problems.push(format!(
            "key-only rows in the reference only {missing:?}; hidden bindings only {extra:?}"
        ));
    }

    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
