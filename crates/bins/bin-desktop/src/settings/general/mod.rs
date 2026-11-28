//! Settings › General's View: `lib-settings`' General Presenter is the [`PageView`] the generic
//! `ModulePage` hosts (ADR-0056), which the Settings View hosts as any other page. It names the
//! page's Router and how it draws the view model (`render.rs`); the keymap, the take, send and
//! handle path and the clicks' path are the generic page's. On start, Start view, Toasts, the Locale and the Data folder are
//! written through the Presenter's `DevicePorts` (`super::device`); saved Toasts reach the
//! Shell as `ViewEvent::ToastsChanged` (`super::router`). Each key and click is one input
//! (`crate::input::send`).

mod render;

use std::path::Path;

use gpui::{AnyElement, App, Context, Window};
use lib_core::StartView;
use lib_database::Domain;
use lib_settings::{
    DevicePorts, DeviceSnapshot, GeneralEvent, GeneralField, GeneralPresenter, GeneralSetup,
    GeneralViewModel, LocaleLine,
};
use lib_viper::keymap::KeyBindingConfig;
use lib_viper::select::SelectEvent;
use lib_viper::view::Choice;

use crate::settings::SettingsPage;
use crate::settings::snapshot::PageSnapshot;
use crate::shell::view::module_page::{
    ModulePage, PageCue, PageDraw, PageLayout, PageView, SettingsPageView,
};
use crate::shell::view::page_router::page_router;
use crate::shell::view::statusline::{PageStatus, StatusRight};
use crate::start_view;

/// The General page: the Presenter in the generic page Entity. The Presenter holds the device's
/// settings, what it shows of this device and the keyboard focus on its controls.
pub type GeneralPage = ModulePage<GeneralPresenter>;

/// General writing to `device` under `config`'s keys.
/// Start view's choices are the Desktop's own Views. General reads no Ledger, so it stands before
/// one is open.
pub fn general_page(
    device: DevicePorts,
    snapshot: DeviceSnapshot,
    config: &KeyBindingConfig,
    cx: &mut Context<'_, GeneralPage>,
) -> GeneralPage {
    let info = crate::locale::info();
    let (line, fallback) = crate::locale::describe(&info);
    let presenter = GeneralPresenter::new(
        GeneralSetup {
            device,
            snapshot,
            start_views: start_view::CHOICES
                .into_iter()
                .map(|key| Choice {
                    value: StartView::from_key(key),
                    label: start_view::label(key),
                })
                .collect(),
            locale: LocaleLine {
                line,
                fallback,
                effective: info.effective,
                system: info.system,
            },
        },
        config,
    );
    ModulePage::detached(presenter, (), cx)
}

/// What the View keeps between draws: each dropdown's open list's scroll, as widget mechanics.
#[derive(Default)]
pub struct GeneralWidgets {
    start_view_scroll: usize,
    locale_scroll: usize,
}

impl PageView for GeneralPresenter {
    type Setup = ();
    type Widgets = GeneralWidgets;
    type Before = ();

    /// General reads Configuration, not the Ledger.
    const REPAINTS: &'static [Domain] = &[];

    /// With no control focused, the frame scrolls the page.
    fn layout() -> PageLayout {
        PageLayout {
            frame_scrolls: true,
            ..PageLayout::default()
        }
    }

    page_router!();

    fn render(
        view: &GeneralViewModel,
        page: PageDraw<'_, Self>,
        _window: &mut Window,
        cx: &mut Context<'_, GeneralPage>,
    ) -> AnyElement {
        render::page(view, page.clicks, page.widgets, cx)
    }

    /// The Presenter's legend, rebound keys included, which the `?` cheat sheet reads.
    fn status(view: &GeneralViewModel) -> PageStatus {
        PageStatus {
            hints: view.hints.clone(),
            right: StatusRight::of_settings_page(SettingsPage::General),
        }
    }

    /// `Esc` closes an open dropdown list, changing nothing. With none open it is left to Settings,
    /// which steps back to the index.
    fn escape(view: &GeneralViewModel) -> Option<GeneralEvent> {
        view.fields
            .open_field()
            .map(|field| GeneralEvent::Pick(field, SelectEvent::Dismiss))
    }

    /// Focus arriving puts the keyboard on On start; focus leaving takes it off the controls.
    fn cued(cue: PageCue) -> Option<GeneralEvent> {
        match cue {
            PageCue::Focused(focused) => Some(GeneralEvent::Focused(focused)),
            _ => None,
        }
    }

    fn summary_rows(&self) -> Option<Vec<lib_settings::SummaryRow>> {
        Some(Self::summary_rows(self))
    }
}

impl SettingsPageView for GeneralPresenter {
    const PAGE: SettingsPage = SettingsPage::General;
}

/// The General page for a test: the focused control, each setting, and what it shows read-only.
#[doc(hidden)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsGeneralSnapshot {
    pub field: Option<GeneralField>,
    pub on_start: lib_core::OnStart,
    /// Start view as the file spells it.
    pub start_view: String,
    pub toasts_on: bool,
    /// The Locale the conf file names, by tag; `None` for **System**.
    pub locale: Option<String>,
    /// The note under the Locale: pending until the next start, or overridden.
    pub locale_note: Option<String>,
    /// Whether Start view's dropdown list is open, and the option it highlights.
    pub start_view_list: Option<usize>,
    /// Whether the Locale's dropdown list is open, and the option it highlights.
    pub locale_list: Option<usize>,
    /// The Data folder in effect, where `:open` and `:new` start.
    pub data_folder: String,
    /// The Data folder the field shows: the file's, else the one in effect.
    pub data_folder_shown: String,
    /// The note under the Data folder while a source above the file sets it.
    pub data_folder_note: Option<String>,
    pub last_ledger: Option<String>,
    pub configuration: Option<String>,
}

impl PageSnapshot for SettingsGeneralSnapshot {
    type Presenter = GeneralPresenter;

    fn read(page: &GeneralPage, _cx: &App) -> Self {
        let path = |path: &Path| path.display().to_string();
        let presenter = page.presenter();
        let settings = presenter.settings();
        let view = page.view_model();
        let highlight = |field| {
            view.fields
                .view(field)
                .and_then(|field| field.list.highlight())
        };
        let own_note = |field| {
            view.fields
                .view(field)
                .and_then(|field| field.own_note().map(str::to_string))
        };
        SettingsGeneralSnapshot {
            field: view.fields.focused(),
            on_start: settings.on_start,
            start_view: settings.start_view.key().to_string(),
            toasts_on: settings.toasts_on,
            locale: settings.locale.map(|locale| locale.tag().to_string()),
            start_view_list: highlight(GeneralField::StartView),
            locale_list: highlight(GeneralField::Locale),
            locale_note: own_note(GeneralField::Locale),
            data_folder: path(presenter.data_folder()),
            data_folder_shown: view.data_folder.value.clone(),
            data_folder_note: own_note(GeneralField::DataFolder),
            last_ledger: presenter.last_ledger().map(path),
            configuration: presenter.configuration_file().map(path),
        }
    }
}
