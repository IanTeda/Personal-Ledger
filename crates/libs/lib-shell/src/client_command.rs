//! The palette effect both Clients run beside the Shell's own ([`crate::ShellCommand`]): opening a
//! Settings page, a Colour Command and a module keymap's Command on its page. Both Clients' effect
//! is `PaletteEffect<P, ClientCommand<P>>` over their Settings page `P`, so the Ledger rule, the
//! destination and the page listing ([`crate::palette::page_listings`]) are written once here. What
//! each Client has built stays the Client's, a free function over this effect. The Ledger rule
//! over it is `lib_commands::needs_ledger`, which names the Settings pages this crate can't.

use crate::navigation::ActiveView;
use crate::palette::{Destination, PaletteEffect};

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::navigation::Noun;

    /// A Client's Settings pages.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Page {
        Device,
        Ledger,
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
