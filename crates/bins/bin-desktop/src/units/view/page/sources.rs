//! The Price Sources table's View: the `lib-prices` table Presenter's [`PageView`], a second
//! `ModulePage` that [`super::UnitsView`] holds beside the Units page without drawing it (#1859).
//! It names the table's Router and the domains it repaints on; it takes the Units page's Add
//! price source… and fetch hand-offs, whose Dialogs and fetches run through it, and its keys and
//! pane are never reached, since Price Sources are shown on Settings › Price Sources.

use gpui::{AnyElement, Context, IntoElement as _, Pixels, Point, Window, div};
use lib_database::Domain;
use lib_prices::presenter::{
    PriceSourcesTableEvent, PriceSourcesTablePresenter, PriceSourcesTableViewModel,
};

use crate::settings::SettingsPage;
use crate::shell::view::module_page::{PageCue, PageDraw, PageView, SettingsPageView};
use crate::shell::view::page_router::page_router;
use crate::shell::view::statusline::{PageStatus, StatusRight};
use crate::shell::view::window_size::WindowSize;
use crate::units::{PriceSourcesPage, UnitsSetup};

impl PageView for PriceSourcesTablePresenter {
    type Setup = UnitsSetup;
    /// Where the open row menu is drawn: the pointer that opened it, in window coordinates.
    type Widgets = Point<Pixels>;
    type Before = ();

    /// A Units write, which the VALUES group and a source's Units read.
    const REPAINTS: &'static [Domain] = &[Domain::Units];

    page_router!();

    /// X-Large docks the detail pane, which the Presenter takes only as a change.
    fn cued(cue: PageCue) -> Option<PriceSourcesTableEvent> {
        match cue {
            PageCue::Framed(window_size) => Some(PriceSourcesTableEvent::SetDocked(
                window_size == WindowSize::XLarge,
            )),
            _ => None,
        }
    }

    /// Draws nothing: the table is a hand-off target, not on the page.
    fn render(
        _view: &PriceSourcesTableViewModel,
        _page: PageDraw<'_, Self>,
        _window: &mut Window,
        _cx: &mut Context<'_, PriceSourcesPage>,
    ) -> AnyElement {
        div().into_any_element()
    }

    fn status(view: &PriceSourcesTableViewModel) -> PageStatus {
        PageStatus {
            hints: view.hints.clone(),
            right: StatusRight::of_settings_page(SettingsPage::Units),
        }
    }

    /// `Esc` closes an open row menu; otherwise it is left to Settings.
    fn escape(view: &PriceSourcesTableViewModel) -> Option<PriceSourcesTableEvent> {
        view.menu
            .is_some()
            .then_some(PriceSourcesTableEvent::CloseMenu)
    }

    fn menu_at(widgets: &mut Point<Pixels>, at: Point<Pixels>) {
        *widgets = at;
    }
}

impl SettingsPageView for PriceSourcesTablePresenter {
    const PAGE: SettingsPage = SettingsPage::Units;
}
