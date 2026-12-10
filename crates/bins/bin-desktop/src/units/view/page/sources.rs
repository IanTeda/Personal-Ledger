//! The Price Sources table's View: the `lib-units` table Presenter's [`PageView`], a second
//! `ModulePage` beside the Units table's, which [`super::UnitsView`] hosts with it (#1869). It
//! names the table's Router, the domains it repaints on, and how it draws its table and pane.

use gpui::{AnyElement, App, Context, Pixels, Point, Window};
use lib_database::Domain;
use lib_prices::presenter::{
    PriceSourcesTableEvent, PriceSourcesTablePresenter, PriceSourcesTableViewModel,
};

use crate::settings::SettingsPage;
use crate::shell::view::module_page::{PageCue, PageDraw, PageView, SettingsPageView};
use crate::shell::view::page_clicks::PageClicks;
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

    fn render(
        view: &PriceSourcesTableViewModel,
        page: PageDraw<'_, Self>,
        _window: &mut Window,
        cx: &mut Context<'_, PriceSourcesPage>,
    ) -> AnyElement {
        super::render::sources(view, page.clicks, *page.widgets, page.focused, cx)
    }

    fn status(view: &PriceSourcesTableViewModel) -> PageStatus {
        PageStatus {
            hints: view.hints.clone(),
            right: StatusRight::of_settings_page(SettingsPage::Units),
        }
    }

    /// The selected source's detail pane.
    fn side_pane(
        view: &PriceSourcesTableViewModel,
        clicks: &PageClicks<PriceSourcesPage>,
        cx: &App,
    ) -> Option<AnyElement> {
        Some(super::detail_pane(view.pane.as_ref()?, clicks, cx))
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
