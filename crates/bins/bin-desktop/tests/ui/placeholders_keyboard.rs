//! The "not yet built" placeholder nouns reached by `g` jumps: each with a jump lands on its noun
//! and draws the placeholder view, `g a` and `g c` show Accounts and Categories off the rail
//! (#1601) and `g k` Balance checks (#1605), and the other screens not yet built, Inventory and Reports among them, have no jump (#1576, #1594); the rail's click reaches them (`placeholders_mouse.rs`). Assertions read the Noun back from `Root`, never pixels.

use super::common;

use bin_desktop::navigation::nav::Noun;
use common::Harness;
use gpui::TestAppContext;

#[gpui::test]
fn g_a_and_g_c_show_the_accounts_and_categories_placeholders_off_the_rail(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::new(app);

    for (key, noun) in [("a", Noun::Accounts), ("c", Noun::Categories)] {
        ui.press(&format!("g {key}"));
        assert_eq!(ui.noun(), noun, "g {key}");
        assert!(ui.is_drawn("placeholder-view"), "{noun:?}");
        assert!(
            !ui.is_drawn(&format!("primary-rail-{noun:?}")),
            "the rail is unchanged"
        );
    }
}

#[gpui::test]
fn g_k_shows_the_balance_checks_placeholder_off_the_rail(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    ui.press("g k");

    assert_eq!(ui.noun(), Noun::BalanceChecks);
    assert!(ui.is_drawn("placeholder-view"));
    assert!(
        !ui.is_drawn("primary-rail-BalanceChecks"),
        "the rail is unchanged"
    );
}

#[gpui::test]
fn a_screen_not_yet_built_has_no_g_jump(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    for key in ["n", "i", "o", "r"] {
        ui.press(&format!("g {key}"));
        assert_eq!(ui.noun(), Noun::Dashboard, "g {key}");
    }
}

// gpui's `debug_bounds` map is never cleared between frames in this harness, so once a
// placeholder has been drawn its selector stays findable. Leaving a placeholder is therefore
// checked on a fresh Harness that has never drawn one: `g t` must draw Transactions, not the
// placeholder.
#[gpui::test]
fn leaving_a_placeholder_noun_drops_the_placeholder_view(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    ui.press("g t");

    assert_eq!(ui.noun(), Noun::Transactions);
    assert!(ui.is_drawn("transactions-add"));
    assert!(!ui.is_drawn("placeholder-view"));
}
