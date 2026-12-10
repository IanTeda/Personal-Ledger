//! The Units Settings page's View: the `lib-units` page Presenter's [`PageView`], which the generic
//! `ModulePage` hosts (ADR-0056). It names the page's Router, the domains it repaints on, and how
//! it draws the view model (`render.rs`, `pane.rs`); the keymap, the take, send and handle path and
//! the Dialogs' landing are the generic page's. Where the pointer opened a row's menu is the View's
//! widget state.
//!
//! The Price Sources table is a second page (`sources.rs`) beside it, and [`UnitsView`]
//! (`tables.rs`) hosts both as the one Settings page (#1869).
//!
//! A Unit's prices view (`prices.rs`) is a state of the page Presenter, drawn in place of the
//! tables while it shows: the Presenter's keymap is then the view's, and `Esc` closes it back to
//! the tables with their selection as it was, before an open row menu, before Settings would step
//! back to the index.

mod history;
mod pane;
mod prices;
mod render;
mod sources;
mod tables;

use gpui::{AnyElement, App, Context, IntoElement as _, Pixels, Point, Window};
use lib_database::Domain;
use lib_shell::Hint;
use lib_units::presenter::{
    UnitPricesEvent, UnitsPageEvent, UnitsPagePresenter, UnitsPageViewModel,
};

use crate::settings::SettingsPage;
use crate::shell::view::module_page::{PageCue, PageDraw, PageView, SettingsPageView};
use crate::shell::view::page_clicks::PageClicks;
use crate::shell::view::page_router::page_router;
use crate::shell::view::statusline::{PageStatus, StatusRight};
use crate::shell::view::window_size::WindowSize;
use crate::units::{UnitsPage, UnitsSetup};

pub use pane::detail_pane;
pub(crate) use render::{
    RowClicks, Selection, header_cell, header_row, row_frame, row_menu, table_frame, table_title,
};
pub use tables::UnitsView;

impl PageView for UnitsPagePresenter {
    type Setup = UnitsSetup;
    /// Where the open row menu is drawn: the pointer that opened it, in window coordinates.
    type Widgets = Point<Pixels>;
    type Before = ();

    /// A Units write or a rollback, and the Accounts the detail pane's ACCOUNTS group reads.
    const REPAINTS: &'static [Domain] = &[Domain::Units, Domain::Accounts];

    page_router!();

    /// X-Large docks the detail pane, which the Presenter takes only as a change.
    fn cued(cue: PageCue) -> Option<UnitsPageEvent> {
        match cue {
            PageCue::Framed(window_size) => {
                Some(UnitsPageEvent::SetDocked(window_size == WindowSize::XLarge))
            }
            _ => None,
        }
    }

    /// The Units table; [`UnitsView`] draws PRICE HISTORY under the Price Sources table.
    fn render(
        view: &UnitsPageViewModel,
        page: PageDraw<'_, Self>,
        _window: &mut Window,
        cx: &mut Context<'_, UnitsPage>,
    ) -> AnyElement {
        if let Some(prices) = &view.prices {
            return prices::prices_view(prices.clone(), page.clicks, cx);
        }
        render::page(view, page.clicks, *page.widgets, page.focused, cx)
    }

    /// The Presenter's legend, rebound keys included; while the prices view shows, its legend and
    /// the `esc` that closes it, a key the Shell keeps.
    fn status(view: &UnitsPageViewModel) -> PageStatus {
        let hints = match &view.prices {
            Some(prices) => prices
                .hints
                .iter()
                .cloned()
                .chain([Hint::new("esc", prices.back.clone())])
                .collect(),
            None => view.hints.clone(),
        };
        PageStatus {
            hints,
            right: StatusRight::of_settings_page(SettingsPage::Units),
        }
    }

    fn heading_meta(view: &UnitsPageViewModel, _cx: &App) -> Option<AnyElement> {
        Some(view.scope.clone().into_any_element())
    }

    /// The tables' detail pane, which gives way while the prices view shows.
    fn side_pane(
        view: &UnitsPageViewModel,
        clicks: &PageClicks<UnitsPage>,
        cx: &App,
    ) -> Option<AnyElement> {
        if view.prices.is_some() {
            return None;
        }
        Some(detail_pane(view.pane.as_ref()?, clicks, cx))
    }

    /// `Esc` closes the prices view, then an open row menu; otherwise it is left to Settings.
    fn escape(view: &UnitsPageViewModel) -> Option<UnitsPageEvent> {
        if view.prices.is_some() {
            return Some(UnitsPageEvent::Prices(UnitPricesEvent::Back));
        }
        view.menu.is_some().then_some(UnitsPageEvent::CloseMenu)
    }

    /// The open row menu is drawn where the pointer opened it.
    fn menu_at(widgets: &mut Point<Pixels>, at: Point<Pixels>) {
        *widgets = at;
    }
}

impl SettingsPageView for UnitsPagePresenter {
    const PAGE: SettingsPage = SettingsPage::Units;
}
