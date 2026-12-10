//! Settings › Price Sources' View: the `lib-prices` page Presenter's [`PageView`], which the
//! generic `ModulePage` hosts as a This device page (ADR-0056). It names the page's Router, lent
//! the Open Ledger's Units, and how it draws the view model; the keymap, the take, send and handle
//! path and the Dialogs' landing are the generic page's. It repaints on no domain of its own: the
//! Settings View repaints it as a write lands in the Open Ledger. At X-Large it docks the detail
//! pane on the selected source (DESKTOP-140).

use gpui::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    Pixels, Point, Styled as _, Window, div,
};
use lib_database::Domain;
use lib_prices::presenter::{
    PriceSourcesPageEvent, PriceSourcesPagePresenter, PriceSourcesPageViewModel,
};

mod dialog;
mod table;

use super::router::{Lent, Router};
use super::{PriceSourcesPage, PriceSourcesSetup};
use crate::settings::SettingsPage;
use crate::shell::view::module_page::{ModulePage, PageCue, PageDraw, PageView, SettingsPageView};
use crate::shell::view::page_clicks::PageClicks;
use crate::shell::view::statusline::{PageStatus, StatusRight};
use crate::shell::view::window_size::WindowSize;
use crate::theme::color;
use crate::view::event::Reveal;

impl PageView for PriceSourcesPagePresenter {
    type Setup = PriceSourcesSetup;
    /// Where the open row menu is drawn: the pointer that opened it, in window coordinates.
    type Widgets = Point<Pixels>;
    type Before = ();

    /// The Price Sources live in the configuration files; the Units VALUES reads are repainted by
    /// the Settings View as a write lands.
    const REPAINTS: &'static [Domain] = &[];

    /// Lends the Router the Open Ledger's Units and the device's tests, which a Dialog it opens reads.
    fn with_router<R>(
        presenter: &mut Self,
        setup: &PriceSourcesSetup,
        cx: &mut Context<'_, ModulePage<Self>>,
        handle: impl FnOnce(&mut Self, &mut <Self as lib_viper::presenter::Presenter>::Router<'_>) -> R,
    ) -> R {
        let lent = Lent {
            ports: presenter.ledger_ports(),
            tests: presenter.tests(),
        };
        handle(presenter, &mut Router::lending(setup, cx, lent))
    }

    /// X-Large docks the detail pane, which the Presenter takes only as a change.
    fn cued(cue: PageCue) -> Option<PriceSourcesPageEvent> {
        match cue {
            PageCue::Framed(window_size) => Some(PriceSourcesPageEvent::SetDocked(
                window_size == WindowSize::XLarge,
            )),
            // The Units page's Open source: its source, selected.
            PageCue::Reveal(Reveal::PriceSource(id)) => Some(PriceSourcesPageEvent::Select(id)),
            _ => None,
        }
    }

    fn render(
        view: &PriceSourcesPageViewModel,
        page: PageDraw<'_, Self>,
        _window: &mut Window,
        cx: &mut Context<'_, PriceSourcesPage>,
    ) -> AnyElement {
        table::price_sources_page(view, page.clicks, *page.widgets, page.focused, cx)
    }

    /// The Presenter's legend, rebound keys included; a This device page names the configuration
    /// file.
    fn status(view: &PriceSourcesPageViewModel) -> PageStatus {
        PageStatus {
            hints: view.hints.clone(),
            right: StatusRight::of_settings_page(SettingsPage::PriceSources),
        }
    }

    /// `this device · 4 price sources`.
    fn heading_meta(view: &PriceSourcesPageViewModel, cx: &App) -> Option<AnyElement> {
        Some(
            div()
                .debug_selector(|| "price-sources-heading-note".to_string())
                .text_color(color::muted(cx))
                .child(view.heading_note.clone())
                .into_any_element(),
        )
    }

    /// The detail pane, while docked.
    fn side_pane(
        view: &PriceSourcesPageViewModel,
        clicks: &PageClicks<PriceSourcesPage>,
        cx: &App,
    ) -> Option<AnyElement> {
        Some(crate::units::detail_pane(view.pane.as_ref()?, clicks, cx))
    }

    /// `Esc` closes an open row menu; otherwise it is left to Settings.
    fn escape(view: &PriceSourcesPageViewModel) -> Option<PriceSourcesPageEvent> {
        view.menu
            .is_some()
            .then_some(PriceSourcesPageEvent::CloseMenu)
    }

    /// The open row menu is drawn where the pointer opened it.
    fn menu_at(widgets: &mut Point<Pixels>, at: Point<Pixels>) {
        *widgets = at;
    }
}

impl SettingsPageView for PriceSourcesPagePresenter {
    const PAGE: SettingsPage = SettingsPage::PriceSources;
}
