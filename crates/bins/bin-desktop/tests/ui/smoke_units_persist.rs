//! The end-to-end smoke test: the Desktop's real start-up on a temporary SQLite file. Start, add
//! a Unit, restart, see it. The only UI test off the in-memory ports, so it proves start-up,
//! persistence and restart together; run it at a parent ticket's close and before a merge to
//! `main` (`mise run end-to-end-ui smoke`).

use super::common;

use bin_desktop::navigation::nav::Noun;
use common::{Harness, new_ledger};
use gpui::TestAppContext;

/// Opens the Units page and adds `code`, a Currency, through its Add Dialog.
fn add_unit(ui: &mut Harness<'_>, code: &str, name: &str) {
    ui.press("g s j j j j j j j l");
    assert_eq!(ui.noun(), Noun::Settings);
    assert_eq!(ui.settings_frame().page, "Units");
    ui.press("n");
    type_word(ui, code);
    ui.press("tab tab");
    type_word(ui, name);
    ui.press("enter");
    assert_eq!(ui.dialog(), None, "the Add Unit Dialog confirmed");
}

fn type_word(ui: &mut Harness<'_>, word: &str) {
    let keys: Vec<String> = word.chars().map(|ch| ch.to_string()).collect();
    ui.press(&keys.join(" "));
}

#[gpui::test]
fn a_unit_added_on_a_new_ledger_is_there_after_a_restart(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let config = new_ledger(&dir.path().join("ledger.pldb"));

    {
        let storage = bin_desktop::start(&config, lib_core::Clock::fixed(common::today()))
            .storage()
            .expect("a new Ledger starts");
        let writer = storage.writer.clone();
        let mut ui = Harness::with_storage(app, storage);
        assert_eq!(
            ui.unit_codes(),
            ["AUD", "BTC", "VAS"],
            "a new Ledger starts with the sample's Units"
        );
        assert_eq!(ui.base_unit_code().as_deref(), Some("AUD"));

        add_unit(&mut ui, "NZD", "New Zealand dollar");
        assert!(ui.unit_codes().contains(&"NZD".to_string()));
        bin_desktop::quit(&writer);
    }

    let storage = bin_desktop::start(&config, lib_core::Clock::fixed(common::today()))
        .storage()
        .expect("the Ledger starts again");
    let mut ui = Harness::with_storage(app, storage);
    assert_eq!(ui.unit_codes(), ["AUD", "BTC", "NZD", "VAS"]);
}
