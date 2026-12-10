//! Settings › Price Sources' default keys (#1858), built on `lib_viper`'s [`Keymap`]: the
//! `:price-sources` Commands. Movement, `new`, `edit` and `delete` are the flat names every module
//! shares; Test and Fetch now are the module's own, on `t` and `f`. There is no `Tab`: the page is
//! one table. The Units page keeps its own keymap for the table beside it until #1859.

use lib_core::configuration::KeyBindingConfig;
use lib_list_cursor::Step;
use lib_viper::keymap::{
    ARROW_DOWN, ARROW_UP, Binding, DELETE, EDIT, END, HALF_PAGE_DOWN, HALF_PAGE_UP, HOME, Keymap,
    MOVE_DOWN, MOVE_FIRST, MOVE_LAST, MOVE_UP, NEW, PAGE_DOWN, PAGE_UP, SELECT,
};

use crate::msg;
use crate::presenter::PriceSourcesPageEvent;

/// Test the selected Price Source in the background.
pub const TEST: &str = "price_sources.test";
/// Fetch the price of every active Unit of the Open Ledger on the selected Price Source now: the
/// one Command on the page that needs a Ledger.
pub const FETCH: &str = "price_sources.fetch";

/// The page's commands, with their default keys. The arrow, Home/End and Page keys move as `j`/`k`,
/// `g g`/`G` and `ctrl+d`/`ctrl+u` do, each under its own name so an override can move it.
pub const PRICE_SOURCES_PAGE_BINDINGS: &[Binding<PriceSourcesPageEvent>] = &[
    Binding::hidden(MOVE_DOWN, "j", PriceSourcesPageEvent::Move(Step::Next)),
    Binding::hidden(MOVE_UP, "k", PriceSourcesPageEvent::Move(Step::Prev)),
    Binding::hidden(MOVE_FIRST, "g g", PriceSourcesPageEvent::Move(Step::First)),
    Binding::hidden(MOVE_LAST, "G", PriceSourcesPageEvent::Move(Step::Last)),
    Binding::hidden(
        HALF_PAGE_DOWN,
        "ctrl+d",
        PriceSourcesPageEvent::Move(Step::HalfPageDown),
    ),
    Binding::hidden(
        HALF_PAGE_UP,
        "ctrl+u",
        PriceSourcesPageEvent::Move(Step::HalfPageUp),
    ),
    Binding::hidden(ARROW_DOWN, "down", PriceSourcesPageEvent::Move(Step::Next)),
    Binding::hidden(ARROW_UP, "up", PriceSourcesPageEvent::Move(Step::Prev)),
    Binding::hidden(HOME, "home", PriceSourcesPageEvent::Move(Step::First)),
    Binding::hidden(END, "end", PriceSourcesPageEvent::Move(Step::Last)),
    Binding::hidden(
        PAGE_DOWN,
        "pagedown",
        PriceSourcesPageEvent::Move(Step::HalfPageDown),
    ),
    Binding::hidden(
        PAGE_UP,
        "pageup",
        PriceSourcesPageEvent::Move(Step::HalfPageUp),
    ),
    Binding::hidden(SELECT, "enter", PriceSourcesPageEvent::Open),
    Binding::listed(
        NEW,
        "n",
        PriceSourcesPageEvent::New,
        "price-sources new",
        msg::prices_command_new,
    ),
    Binding::listed(
        EDIT,
        "e",
        PriceSourcesPageEvent::Edit,
        "price-sources edit",
        msg::prices_command_edit,
    ),
    Binding::listed(
        DELETE,
        "d",
        PriceSourcesPageEvent::Delete,
        "price-sources delete",
        msg::prices_command_delete,
    ),
    Binding::listed(
        TEST,
        "t",
        PriceSourcesPageEvent::Test,
        "price-sources test",
        msg::prices_command_test,
    ),
    Binding::listed(
        FETCH,
        "f",
        PriceSourcesPageEvent::FetchNow,
        "price-sources fetch",
        msg::prices_command_fetch,
    ),
];

/// The page's keymap under `config`'s overrides.
pub fn price_sources_page_keymap(config: &KeyBindingConfig) -> Keymap<PriceSourcesPageEvent> {
    Keymap::new(PRICE_SOURCES_PAGE_BINDINGS, config)
}

#[cfg(test)]
mod tests {
    use lib_viper::keymap::Palette;

    use super::*;

    #[test]
    fn the_listed_commands_are_the_references_price_sources_commands() {
        let keymap = price_sources_page_keymap(&KeyBindingConfig::default());
        let listed: Vec<_> = keymap
            .bindings()
            .filter_map(|bound| match bound.palette {
                Palette::Listed { name, .. } => Some((name, bound.chord)),
                Palette::Hidden => None,
            })
            .collect();
        assert_eq!(
            listed,
            [
                ("price-sources new", "n"),
                ("price-sources edit", "e"),
                ("price-sources delete", "d"),
                ("price-sources test", "t"),
                ("price-sources fetch", "f"),
            ]
        );
        assert_eq!(keymap.event("tab"), None, "one table, so no tab");
    }
}
