//! [`UnitsView`], the Units Settings page: the Units table's page, drawn with PRICE HISTORY below
//! X-Large (#1859). The Price Sources have their own Settings page, which also answers the Units
//! page's Add price source… and fetch hand-offs (#1878), so nothing of them is held here.

use gpui::{
    AnyElement, AnyView, App, Context, Entity, EventEmitter, IntoElement, Keystroke, Render,
    Subscription, Window, div, prelude::*,
};
use lib_units::presenter::UnitsPagePresenter;
use lib_viper::display::PageDisplay;
use lib_viper::keymap::{ArgumentValue, KeyBindingConfig, PageBinding};

use crate::shell::view::module_page::{PageCue, PageLayout, PageView};
use crate::shell::view::page_handle::{PageHandle, PageKey, PageSignals, SettingsPageHandle};
use crate::shell::view::statusline::PageStatus;
use crate::shell::view::window_size::{WindowSize, WindowSizeExt as _};
use crate::units::UnitsPage;
use crate::view::event::ViewEvent;
use crate::view::help::HelpGroup;

/// The Units Settings page: the Units table's page.
pub struct UnitsView {
    units: Entity<UnitsPage>,
}

/// The page's own events are the Units page's; it raises none, but hosts follow it as they do any
/// page.
impl EventEmitter<ViewEvent> for UnitsView {}

impl UnitsView {
    /// Hosts `units`.
    pub fn new(units: Entity<UnitsPage>, _cx: &mut Context<'_, Self>) -> Self {
        Self { units }
    }

    /// The Units table's page.
    pub fn units(&self) -> &Entity<UnitsPage> {
        &self.units
    }
}

impl Render for UnitsView {
    /// The prices view alone while it shows; otherwise the Units table, then PRICE HISTORY below
    /// X-Large, where the docked pane holds it.
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let view = self.units.read(cx).view_model();
        if view.prices.is_some() {
            return div().child(self.units.clone()).into_any_element();
        }
        let history = view
            .history
            .as_ref()
            .filter(|_| !view.docked)
            .map(|history| super::history::section(history, WindowSize::of(window), cx));
        div()
            .flex()
            .flex_col()
            .child(self.units.clone())
            .children(history)
            .into_any_element()
    }
}

impl PageHandle for Entity<UnitsView> {
    /// The Units page's keymap.
    fn module_key(&self, chord: &str, cx: &mut App) -> PageKey {
        let units = self.read(cx).units.clone();
        units.module_key(chord, cx)
    }

    /// A palette Command goes to the Units page.
    fn module_command(&self, command: &str, arguments: &[ArgumentValue], cx: &mut App) -> bool {
        let units = self.read(cx).units.clone();
        units.module_command(command, arguments, cx)
    }

    fn mode_key(&self, keystroke: &Keystroke, cx: &mut App) -> bool {
        let units = self.read(cx).units.clone();
        units.mode_key(keystroke, cx)
    }

    fn escape(&self, cx: &mut App) -> bool {
        let units = self.read(cx).units.clone();
        units.escape(cx)
    }

    fn has_open(&self, cx: &App) -> bool {
        let units = self.read(cx).units.clone();
        units.has_open(cx)
    }

    fn cue(&self, cue: PageCue, cx: &mut App) {
        let units = self.read(cx).units.clone();
        units.cue(cue, cx);
    }

    fn rebind(&self, keys: &KeyBindingConfig, cx: &mut App) {
        let units = self.read(cx).units.clone();
        units.rebind(keys, cx);
    }

    fn display(&self, display: PageDisplay, cx: &mut App) {
        let units = self.read(cx).units.clone();
        units.display(display, cx);
    }

    fn keys(&self, cx: &App) -> Vec<PageBinding> {
        self.read(cx).units.keys(cx)
    }

    fn binding(&self, chord: &str, cx: &App) -> Option<PageBinding> {
        self.read(cx).units.binding(chord, cx)
    }

    fn page_status(&self, cx: &App) -> Option<PageStatus> {
        self.read(cx).units.page_status(cx)
    }

    fn help_group(&self, cx: &App) -> Option<HelpGroup> {
        self.read(cx).units.help_group(cx)
    }

    fn layout(&self) -> PageLayout {
        <UnitsPagePresenter as PageView>::layout()
    }

    fn view(&self) -> AnyView {
        self.clone().into()
    }

    /// The Units page's events, and the page's own changes.
    fn subscribe(&self, signals: &PageSignals, cx: &mut App) -> Vec<Subscription> {
        let units = self.read(cx).units.clone();
        let mut subscriptions = signals.follow(self, cx);
        subscriptions.extend(units.subscribe(signals, cx));
        subscriptions
    }
}

impl SettingsPageHandle for Entity<UnitsView> {
    fn heading_meta(&self, cx: &App) -> Option<AnyElement> {
        self.read(cx).units.heading_meta(cx)
    }

    /// The Units page's pane; none while the prices view shows.
    fn side_pane(&self, cx: &App) -> Option<AnyElement> {
        self.read(cx).units.side_pane(cx)
    }

    fn summary_rows(&self, _cx: &App) -> Option<Vec<lib_settings::SummaryRow>> {
        None
    }
}
