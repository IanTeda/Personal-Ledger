//! Settings › Permissions' View: the `lib-assistant` Permissions page Presenter's [`PageView`],
//! hosted in the generic `ModulePage` as a This Ledger page (ADR-0056).

use gpui::{AnyElement, App, Context, Window};
use lib_assistant::presenter::{
    PermissionsFocus, PermissionsPageEvent, PermissionsPagePresenter, PermissionsPageViewModel,
};
use lib_database::Domain;

use super::{PermissionsPage, PermissionsSetup, SettingsPermissionsSnapshot, render};
use crate::settings::SettingsPage;
use crate::settings::snapshot::PageSnapshot;
use crate::shell::view::module_page::{PageCue, PageDraw, PageView, SettingsPageView};
use crate::shell::view::page_router::page_router;
use crate::shell::view::statusline::{PageStatus, StatusRight};

impl PageView for PermissionsPagePresenter {
    type Setup = PermissionsSetup;
    type Widgets = ();
    type Before = ();

    /// A level, Approve changes or a removal, their Undo, and an Assistant's use dating Last used.
    const REPAINTS: &'static [Domain] = &[Domain::AssistantPermissions];

    page_router!();

    /// Entering reads the device's Assistants again: one may have been added or revoked on
    /// Settings › AI assistants since.
    fn cued(cue: PageCue) -> Option<PermissionsPageEvent> {
        match cue {
            PageCue::Arrived(_) => Some(PermissionsPageEvent::Reload),
            _ => None,
        }
    }

    fn render(
        view: &PermissionsPageViewModel,
        page: PageDraw<'_, Self>,
        _window: &mut Window,
        cx: &mut Context<'_, PermissionsPage>,
    ) -> AnyElement {
        render::page(view, page.clicks, page.focused, cx)
    }

    /// The Presenter's legend; a This Ledger page names the Ledger file.
    fn status(view: &PermissionsPageViewModel) -> PageStatus {
        PageStatus {
            hints: view.hints.clone(),
            right: StatusRight::of_settings_page(SettingsPage::Permissions),
        }
    }

    fn heading_meta(view: &PermissionsPageViewModel, cx: &App) -> Option<AnyElement> {
        Some(render::heading_meta(view, cx))
    }

    /// `Esc` with the domains focused hands the keyboard back to the list; otherwise it is left to
    /// Settings.
    fn escape(view: &PermissionsPageViewModel) -> Option<PermissionsPageEvent> {
        (view.focus == PermissionsFocus::Domains).then_some(PermissionsPageEvent::Back)
    }
}

impl SettingsPageView for PermissionsPagePresenter {
    const PAGE: SettingsPage = SettingsPage::Permissions;
}

impl PageSnapshot for SettingsPermissionsSnapshot {
    type Presenter = PermissionsPagePresenter;

    fn read(page: &PermissionsPage, _cx: &App) -> Self {
        let view = page.view_model();
        let detail = view.detail.as_ref();
        SettingsPermissionsSnapshot {
            names: view.rows.iter().map(|row| row.name.clone()).collect(),
            summaries: view.rows.iter().map(|row| row.summary.clone()).collect(),
            last_used: view.rows.iter().map(|row| row.last_used.clone()).collect(),
            not_on_device: view
                .rows
                .iter()
                .map(|row| row.not_on_device.is_some())
                .collect(),
            selected: detail.map(|detail| detail.name.clone()),
            focus: format!("{:?}", view.focus),
            levels: detail
                .map(|detail| {
                    detail
                        .domains
                        .iter()
                        .map(|domain| format!("{}={:?}", domain.key, domain.level))
                        .collect()
                })
                .unwrap_or_default(),
            focused_domain: detail.and_then(|detail| {
                detail
                    .domains
                    .iter()
                    .find(|domain| domain.focused)
                    .map(|domain| domain.key.clone())
            }),
            approve: detail.map(|detail| detail.approve.value),
            approve_dim: detail.is_some_and(|detail| detail.approve.dim),
            remove: detail.is_some_and(|detail| detail.remove.is_some()),
            count: view.count,
        }
    }
}
