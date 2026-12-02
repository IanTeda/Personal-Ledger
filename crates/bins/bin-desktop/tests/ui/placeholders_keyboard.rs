//! The "not yet built" placeholder nouns reached by `g` jumps: each with a jump lands on its noun
//! and draws the placeholder view, `g a` and `g c` show Accounts and Categories off the rail
//! (#1601), and the other screens not yet built have no jump (#1576). Assertions read the Noun back from `Root`, never pixels.

use super::common;

use bin_desktop::navigation::nav::Noun;
use common::Harness;
use gpui::TestAppContext;

const PLACEHOLDERS: [(&str, Noun); 2] = [("o", Noun::Inventory), ("r", Noun::Reports)];

#[gpui::test]
fn each_placeholder_noun_is_reachable_by_a_g_jump_and_renders(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    for (key, noun) in PLACEHOLDERS {
        ui.press(&format!("g {key}"));
        assert_eq!(ui.noun(), noun, "g {key}");
        assert!(
            ui.cx.debug_bounds("placeholder-view").is_some(),
            "{noun:?} draws the placeholder view"
        );
    }
}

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
fn a_screen_not_yet_built_has_no_g_jump(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    for key in ["n", "k", "i"] {
        ui.press(&format!("g {key}"));
        assert_eq!(ui.noun(), Noun::Dashboard, "g {key}");
    }
}

// gpui's `debug_bounds` map is never cleared between frames in this harness, so once a
// placeholder has been drawn its selector stays findable. Leaving a placeholder is therefore
// checked on a fresh Harness that has never drawn one: `g l` must draw Transactions, not the
// placeholder.
#[gpui::test]
fn leaving_a_placeholder_noun_drops_the_placeholder_view(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    ui.press("g l");

    assert_eq!(ui.noun(), Noun::Transactions);
    assert!(ui.is_drawn("transactions-add"));
    assert!(!ui.is_drawn("placeholder-view"));
}
