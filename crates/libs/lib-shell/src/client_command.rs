//! The palette effect both Clients run beside the Shell's own ([`crate::ShellCommand`]): opening a
//! Settings page, a Colour Command and a module keymap's Command on its page. Both Clients' effect
//! is `PaletteEffect<P, ClientCommand<P>>` over their Settings page `P`, so the Ledger rule, the
//! destination and the page listing ([`crate::palette::page_listings`]) are written once here. What
//! each Client has built stays the Client's, a free function over this effect. The whole Ledger
//! rule over an effect, Shell or Client, is [`PaletteEffect::needs_ledger`], written here once.

use crate::navigation::ActiveView;
use crate::palette::{Destination, PaletteEffect, Unavailable};

/// A palette Command the global keymap doesn't hold, as both Clients run it. `P` is the Client's
/// Settings page, which `lib-shell` can't name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientCommand<P> {
    /// `:settings <page>`: opens that Settings page.
    OpenSettingsPage(P),
    /// `:colour-theme` or `:colour-appearance`, by its keymap command, shown on `page`. The Colour
    /// Commands come from `lib-settings`' own Colour keymap, not a page's, so the Client names the
    /// page they show (Settings › Display).
    Colour { page: P, command: &'static str },
    /// A module keymap's Command, by its keymap command, run on `page` as its key there would.
    Module {
        page: ActiveView<P>,
        command: &'static str,
    },
}

impl<P> ClientCommand<P> {
    /// Whether the Command needs an Open Ledger, as `docs/commands.md`'s Ledger column says: a
    /// Settings page by `settings_page`, the Client's own answer, a module Command by its page
    /// ([`ActiveView::needs_ledger`]), and a Colour Command never, since it sets a Preference.
    pub fn needs_ledger(self, settings_page: impl Fn(P) -> bool) -> bool {
        match self {
            Self::OpenSettingsPage(page) => settings_page(page),
            Self::Module { page, .. } => page.needs_ledger(settings_page),
            Self::Colour { .. } => false,
        }
    }

    /// Where the Shell shows the Command before the Client runs it, as its key would: the Settings
    /// page it opens or shows, or the module page's destination.
    pub fn destination(self) -> Option<Destination<P>> {
        match self {
            Self::OpenSettingsPage(page) | Self::Colour { page, .. } => {
                Some(Destination::Settings(page))
            }
            Self::Module { page, .. } => Some(page.destination()),
        }
    }
}

impl<P: Copy> ClientCommand<P> {
    /// The Command as the Shell's Presenter runs it: the Client's, once its
    /// [`destination`](Self::destination) shows.
    pub fn palette_effect(self) -> PaletteEffect<P, Self> {
        PaletteEffect::Client {
            destination: self.destination(),
            effect: self,
        }
    }
}

impl<P: Copy> PaletteEffect<P, ClientCommand<P>> {
    /// Whether the effect needs an Open Ledger, the whole rule `docs/commands.md`'s Ledger column
    /// says: the Shell's Command by [`crate::ShellCommand::needs_ledger`], the Client's by
    /// [`ClientCommand::needs_ledger`] over `settings_page`.
    pub fn needs_ledger(&self, settings_page: impl Fn(P) -> bool) -> bool {
        match self {
            Self::Shell(command) => command.needs_ledger(),
            Self::Client { effect, .. } => effect.needs_ledger(settings_page),
        }
    }

    /// Why the effect can't run now, `None` while it can, the one order both Clients ask: not yet
    /// built (`not_yet_built`, the Client's own answer for it), else needing a Ledger with none
    /// open.
    pub fn unavailable(
        &self,
        not_yet_built: bool,
        settings_page: impl Fn(P) -> bool,
        ledger_open: bool,
    ) -> Option<Unavailable> {
        if not_yet_built {
            Some(Unavailable::NotYetBuilt)
        } else if !ledger_open && self.needs_ledger(settings_page) {
            Some(Unavailable::NoOpenLedger)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::navigation::Noun;

    /// A Client's Settings pages: one needing a Ledger, one not.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Page {
        Device,
        Ledger,
    }

    fn page_needs_ledger(page: Page) -> bool {
        page == Page::Ledger
    }

    #[test]
    fn a_settings_page_needs_a_ledger_as_the_client_says() {
        assert!(ClientCommand::OpenSettingsPage(Page::Ledger).needs_ledger(page_needs_ledger));
        assert!(!ClientCommand::OpenSettingsPage(Page::Device).needs_ledger(page_needs_ledger));
    }

    #[test]
    fn a_module_command_needs_a_ledger_but_on_a_this_device_settings_page() {
        let on = |page| ClientCommand::Module {
            page,
            command: "new",
        };
        assert!(on(ActiveView::Bills).needs_ledger(page_needs_ledger));
        assert!(on(ActiveView::Placeholder(Noun::BalanceChecks)).needs_ledger(page_needs_ledger));
        assert!(on(ActiveView::Settings(Page::Ledger)).needs_ledger(page_needs_ledger));
        assert!(!on(ActiveView::Settings(Page::Device)).needs_ledger(page_needs_ledger));
    }

    #[test]
    fn an_effect_needs_a_ledger_by_its_shell_or_client_command() {
        let shell = |command| PaletteEffect::<Page, ClientCommand<Page>>::Shell(command);
        assert!(shell(crate::ShellCommand::Close).needs_ledger(page_needs_ledger));
        assert!(!shell(crate::ShellCommand::Help).needs_ledger(page_needs_ledger));
        let client = |page| ClientCommand::OpenSettingsPage(page).palette_effect();
        assert!(client(Page::Ledger).needs_ledger(page_needs_ledger));
        assert!(!client(Page::Device).needs_ledger(page_needs_ledger));
    }

    #[test]
    fn an_effect_is_unavailable_not_yet_built_first_else_without_a_ledger() {
        let client = |page| ClientCommand::OpenSettingsPage(page).palette_effect();
        let needs = client(Page::Ledger);
        let free = client(Page::Device);
        for open in [true, false] {
            assert_eq!(
                needs.unavailable(true, page_needs_ledger, open),
                Some(Unavailable::NotYetBuilt)
            );
        }
        assert_eq!(
            needs.unavailable(false, page_needs_ledger, false),
            Some(Unavailable::NoOpenLedger)
        );
        assert_eq!(needs.unavailable(false, page_needs_ledger, true), None);
        assert_eq!(free.unavailable(false, page_needs_ledger, false), None);
    }

    #[test]
    fn a_colour_command_never_needs_a_ledger() {
        let colour = ClientCommand::Colour {
            page: Page::Ledger,
            command: "colour_theme",
        };
        assert!(!colour.needs_ledger(|_| true));
    }

    #[test]
    fn each_command_shows_its_page_first() {
        assert_eq!(
            ClientCommand::OpenSettingsPage(Page::Device).destination(),
            Some(Destination::Settings(Page::Device))
        );
        assert_eq!(
            ClientCommand::Colour {
                page: Page::Device,
                command: "colour_theme",
            }
            .destination(),
            Some(Destination::Settings(Page::Device))
        );
        assert_eq!(
            ClientCommand::<Page>::Module {
                page: ActiveView::Import,
                command: "import",
            }
            .destination(),
            Some(Destination::Noun(Noun::Transactions))
        );
        assert_eq!(
            ClientCommand::Module {
                page: ActiveView::Settings(Page::Ledger),
                command: "edit",
            }
            .destination(),
            Some(Destination::Settings(Page::Ledger))
        );
    }

    #[test]
    fn the_palette_runs_it_as_the_clients_effect_at_its_destination() {
        let command = ClientCommand::<Page>::Module {
            page: ActiveView::Budgets,
            command: "new",
        };
        assert_eq!(
            command.palette_effect(),
            PaletteEffect::Client {
                destination: Some(Destination::Noun(Noun::Budgets)),
                effect: command,
            }
        );
    }
}
