//! Settings › AI assistants' View: the `lib-assistant` page Presenter's [`PageView`], which the
//! generic `ModulePage` hosts as a This device page (ADR-0056). It names the page's Router and how
//! it draws the view model (`render.rs`); the keymap, the take, send and handle path and the
//! Dialogs' landing are the generic page's. It reads no Ledger, so nothing repaints it on a write.
//! At X-Large it docks the detail pane on the selected Assistant (`pane.rs`, DESKTOP-148).

mod pane;
mod render;

use gpui::{AnyElement, App, Context, Pixels, Point, Window};
use lib_assistant::presenter::{
    AssistantsPageEvent, AssistantsPagePresenter, AssistantsPageViewModel,
};
use lib_database::Domain;

use crate::assistant::{AssistantsPage, AssistantsSetup, SettingsAssistantsSnapshot};
use crate::settings::SettingsPage;
use crate::settings::snapshot::PageSnapshot;
use crate::shell::view::module_page::{PageCue, PageDraw, PageView, SettingsPageView};
use crate::shell::view::page_clicks::PageClicks;
use crate::shell::view::page_router::page_router;
use crate::shell::view::statusline::{PageStatus, StatusRight};
use crate::shell::view::window_size::WindowSize;

impl PageView for AssistantsPagePresenter {
    type Setup = AssistantsSetup;
    /// Where the open row menu is drawn: the pointer that opened it, in window coordinates.
    type Widgets = Point<Pixels>;
    type Before = ();

    /// The Assistants live in the configuration files, not the Ledger (ADR-0076).
    const REPAINTS: &'static [Domain] = &[];

    page_router!();

    /// X-Large docks the detail pane, which the Presenter takes only as a change.
    fn cued(cue: PageCue) -> Option<AssistantsPageEvent> {
        match cue {
            PageCue::Framed(window_size) => Some(AssistantsPageEvent::SetDocked(
                window_size == WindowSize::XLarge,
            )),
            _ => None,
        }
    }

    fn render(
        view: &AssistantsPageViewModel,
        page: PageDraw<'_, Self>,
        _window: &mut Window,
        cx: &mut Context<'_, AssistantsPage>,
    ) -> AnyElement {
        render::page(view, page.clicks, page.focused, *page.widgets, cx)
    }

    /// The Presenter's legend, rebound keys included; a This device page names the configuration
    /// file.
    fn status(view: &AssistantsPageViewModel) -> PageStatus {
        PageStatus {
            hints: view.hints.clone(),
            right: StatusRight::of_settings_page(SettingsPage::AiAssistants),
        }
    }

    fn heading_meta(view: &AssistantsPageViewModel, cx: &App) -> Option<AnyElement> {
        Some(render::heading_meta(view, cx))
    }

    /// The detail pane, while docked.
    fn side_pane(
        view: &AssistantsPageViewModel,
        clicks: &PageClicks<AssistantsPage>,
        cx: &App,
    ) -> Option<AnyElement> {
        Some(pane::detail_pane(view.pane.as_ref()?, clicks, cx))
    }

    /// `Esc` closes an open row menu; otherwise it is left to Settings.
    fn escape(view: &AssistantsPageViewModel) -> Option<AssistantsPageEvent> {
        view.menu
            .is_some()
            .then_some(AssistantsPageEvent::CloseMenu)
    }

    /// The open row menu is drawn where the pointer opened it.
    fn menu_at(widgets: &mut Point<Pixels>, at: Point<Pixels>) {
        *widgets = at;
    }
}

impl SettingsPageView for AssistantsPagePresenter {
    const PAGE: SettingsPage = SettingsPage::AiAssistants;
}

impl PageSnapshot for SettingsAssistantsSnapshot {
    type Presenter = AssistantsPagePresenter;

    fn read(page: &AssistantsPage, _cx: &App) -> Self {
        let view = page.view_model();
        SettingsAssistantsSnapshot {
            menu: view.menu.as_ref().map(|menu| {
                menu.entries
                    .iter()
                    .map(|entry| entry.action.slug())
                    .collect()
            }),
            server_status: view.server.status.clone(),
            port: view.server.port.clone(),
            address: view.server.address.clone(),
            reachable: view.server.reachable.clone(),
            switch_on: view.server.switch_on,
            server_overridden: view.server.server_overridden.clone(),
            server_reason: view.server.reason.clone(),
            no_ledger: view.server.no_ledger.clone(),
            selected: view
                .rows
                .iter()
                .find(|row| view.selected.as_ref() == Some(&row.key))
                .map(|row| row.name.clone()),
            added: view.rows.iter().map(|row| row.added.clone()).collect(),
            overridden: view.rows.iter().map(|row| row.overridden.clone()).collect(),
            permissions_link: format!(
                "{} {} {}",
                view.permissions_link.lead,
                view.permissions_link.link,
                view.permissions_link.command
            ),
            names: view.rows.iter().map(|row| row.name.clone()).collect(),
            add_available: view.add_available,
            empty: view.empty.clone(),
            load_error: view.load_error.clone(),
            pane: view.pane.clone(),
        }
    }
}
