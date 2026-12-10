//! [`UnitsView`], the Units Settings page: the Units table's page and the Price Sources table's,
//! each its own Presenter in its own `ModulePage`, hosted as one page (#1869). Which table has
//! focus is the View's: a key goes to the focused table's Presenter, `Tab` crosses once both
//! decline it, a click on a row focuses its table, and the focused table draws the docked pane and
//! the status line. The unfocused table keeps its selection, tinted rather than inverted.

use gpui::{
    AnyElement, AnyView, App, Context, Entity, EventEmitter, IntoElement, Keystroke, Render,
    Subscription, Window, div, prelude::*, px,
};
use lib_units::keymap::NEXT_TABLE;
use lib_units::presenter::UnitsPagePresenter;
use lib_viper::display::PageDisplay;
use lib_viper::keymap::{ArgumentValue, KeyBindingConfig, PageBinding};

use crate::settings::pages::PageRowClicked;
use crate::shell::view::module_page::{PageCue, PageLayout, PageView};
use crate::shell::view::page_handle::{PageHandle, PageKey, PageSignals, SettingsPageHandle};
use crate::shell::view::statusline::PageStatus;
use crate::shell::view::window_size::{WindowSize, WindowSizeExt as _};
use crate::units::router::SourceOpened;
use crate::units::{PriceSourcesPage, UnitsPage};
use crate::view::event::ViewEvent;
use crate::view::help::HelpGroup;

/// Which of the Units page's tables has the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitsTable {
    Units,
    PriceSources,
}

/// The Units Settings page: both tables and which has focus.
pub struct UnitsView {
    units: Entity<UnitsPage>,
    sources: Entity<PriceSourcesPage>,
    focus: UnitsTable,
    /// Whether the page, rather than Settings' index, has the keyboard, as Settings last told it.
    page_focused: bool,
    _subscriptions: Vec<Subscription>,
}

/// The page's own events are its tables'; it raises none, but hosts follow it as they do any page.
impl EventEmitter<ViewEvent> for UnitsView {}

impl UnitsView {
    /// Hosts `units` and `sources`, the Units table focused. A click on either table's rows
    /// focuses it, and the Units page asking for its Unit's source focuses the Price Sources table.
    pub fn new(
        units: Entity<UnitsPage>,
        sources: Entity<PriceSourcesPage>,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let _subscriptions = vec![
            cx.subscribe(&units, |view: &mut Self, _, _: &PageRowClicked, cx| {
                view.focus(UnitsTable::Units, cx);
            }),
            cx.subscribe(&sources, |view: &mut Self, _, _: &PageRowClicked, cx| {
                view.focus(UnitsTable::PriceSources, cx);
            }),
            cx.subscribe(&units, |view: &mut Self, _, _: &SourceOpened, cx| {
                view.focus(UnitsTable::PriceSources, cx);
            }),
        ];
        Self {
            units,
            sources,
            focus: UnitsTable::Units,
            page_focused: false,
            _subscriptions,
        }
    }

    /// The Units table's page.
    pub fn units(&self) -> &Entity<UnitsPage> {
        &self.units
    }

    /// The Price Sources table's page.
    pub fn sources(&self) -> &Entity<PriceSourcesPage> {
        &self.sources
    }

    /// The table that has focus.
    pub fn focused(&self) -> UnitsTable {
        self.focus
    }

    /// Hands `table` the keyboard, telling each table whether it has it.
    fn focus(&mut self, table: UnitsTable, cx: &mut Context<'_, Self>) {
        self.focus = table;
        self.tell_focus(cx);
        cx.notify();
    }

    fn tell_focus(&self, cx: &mut App) {
        let page = self.page_focused;
        self.units.cue(
            PageCue::Focused(page && self.focus == UnitsTable::Units),
            cx,
        );
        self.sources.cue(
            PageCue::Focused(page && self.focus == UnitsTable::PriceSources),
            cx,
        );
    }

    /// The focused table's page, then the other.
    fn pair(&self) -> (&dyn SettingsPageHandle, &dyn SettingsPageHandle) {
        match self.focus {
            UnitsTable::Units => (&self.units, &self.sources),
            UnitsTable::PriceSources => (&self.sources, &self.units),
        }
    }

    /// Whether the Units table's prices view shows in place of both tables.
    fn prices_open(&self, cx: &App) -> bool {
        self.units.read(cx).view_model().prices.is_some()
    }

    /// The page the keyboard reaches: the Units table while its prices view shows.
    fn keyed(&self, cx: &App) -> &dyn SettingsPageHandle {
        if self.prices_open(cx) {
            &self.units
        } else {
            self.pair().0
        }
    }
}

impl Render for UnitsView {
    /// The prices view alone while it shows; otherwise the Units table over the Price Sources
    /// table, then PRICE HISTORY below X-Large, where the docked pane holds it.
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
            .child(div().mt(px(32.0)).child(self.sources.clone()))
            .children(history)
            .into_any_element()
    }
}

impl PageHandle for Entity<UnitsView> {
    /// The focused table's keymap, then `Tab` crossing to the other table; a Unit's key the Price
    /// Sources table declines (`B`, a Unit named by the palette) goes on to the Units table.
    fn module_key(&self, chord: &str, cx: &mut App) -> PageKey {
        let (prices, focus, units) = {
            let view = self.read(cx);
            (view.prices_open(cx), view.focus, view.units.clone())
        };
        let page = self.read(cx).keyed_entity(cx);
        let taken = page.module_key(chord, cx);
        if taken != PageKey::Declined || prices {
            return taken;
        }
        let crosses = page
            .binding(chord, cx)
            .is_some_and(|binding| binding.command == NEXT_TABLE);
        if crosses {
            self.update(cx, |view, cx| {
                let next = match view.focus {
                    UnitsTable::Units => UnitsTable::PriceSources,
                    UnitsTable::PriceSources => UnitsTable::Units,
                };
                view.focus(next, cx);
            });
            return PageKey::Taken;
        }
        match focus {
            UnitsTable::PriceSources => units.module_key(chord, cx),
            UnitsTable::Units => PageKey::Declined,
        }
    }

    /// A palette Command goes to the focused table, then the other; one naming a Unit that the
    /// Units table takes focuses it.
    fn module_command(&self, command: &str, arguments: &[ArgumentValue], cx: &mut App) -> bool {
        let (units, sources, focus) = {
            let view = self.read(cx);
            (view.units.clone(), view.sources.clone(), view.focus)
        };
        let (first, second): (&dyn PageHandle, &dyn PageHandle) = match focus {
            UnitsTable::Units => (&units, &sources),
            UnitsTable::PriceSources => (&sources, &units),
        };
        if first.module_command(command, arguments, cx) {
            return true;
        }
        if !second.module_command(command, arguments, cx) {
            return false;
        }
        if focus == UnitsTable::PriceSources && !arguments.is_empty() {
            self.update(cx, |view, cx| view.focus(UnitsTable::Units, cx));
        }
        true
    }

    fn mode_key(&self, keystroke: &Keystroke, cx: &mut App) -> bool {
        let page = self.read(cx).keyed_entity(cx);
        page.mode_key(keystroke, cx)
    }

    fn escape(&self, cx: &mut App) -> bool {
        let page = self.read(cx).keyed_entity(cx);
        page.escape(cx)
    }

    fn has_open(&self, cx: &App) -> bool {
        let view = self.read(cx);
        view.units.has_open(cx) || view.sources.has_open(cx)
    }

    /// Focus goes to the focused table alone; every other cue to both.
    fn cue(&self, cue: PageCue, cx: &mut App) {
        if let PageCue::Focused(focused) = cue {
            self.update(cx, |view, cx| {
                view.page_focused = focused;
                view.tell_focus(cx);
            });
            return;
        }
        let (units, sources) = {
            let view = self.read(cx);
            (view.units.clone(), view.sources.clone())
        };
        units.cue(cue, cx);
        if !matches!(cue, PageCue::Reveal(_)) {
            sources.cue(cue, cx);
        }
    }

    fn rebind(&self, keys: &KeyBindingConfig, cx: &mut App) {
        let (units, sources) = {
            let view = self.read(cx);
            (view.units.clone(), view.sources.clone())
        };
        units.rebind(keys, cx);
        sources.rebind(keys, cx);
    }

    fn display(&self, display: PageDisplay, cx: &mut App) {
        let (units, sources) = {
            let view = self.read(cx);
            (view.units.clone(), view.sources.clone())
        };
        units.display(display, cx);
        sources.display(display, cx);
    }

    /// The one Units keymap, which both tables read their keys through.
    fn keys(&self, cx: &App) -> Vec<PageBinding> {
        self.read(cx).units.keys(cx)
    }

    fn binding(&self, chord: &str, cx: &App) -> Option<PageBinding> {
        self.read(cx).keyed(cx).binding(chord, cx)
    }

    fn page_status(&self, cx: &App) -> Option<PageStatus> {
        self.read(cx).keyed(cx).page_status(cx)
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

    /// Both tables' events and row clicks, and the page's own changes.
    fn subscribe(&self, signals: &PageSignals, cx: &mut App) -> Vec<Subscription> {
        let (units, sources) = {
            let view = self.read(cx);
            (view.units.clone(), view.sources.clone())
        };
        let mut subscriptions = signals.follow(self, cx);
        subscriptions.extend(units.subscribe(signals, cx));
        subscriptions.extend(sources.subscribe(signals, cx));
        subscriptions
    }
}

impl UnitsView {
    /// [`Self::keyed`]'s page, owned, for a call that needs the App mutably.
    fn keyed_entity(&self, cx: &App) -> Box<dyn SettingsPageHandle> {
        if self.prices_open(cx) || self.focus == UnitsTable::Units {
            Box::new(self.units.clone())
        } else {
            Box::new(self.sources.clone())
        }
    }
}

impl SettingsPageHandle for Entity<UnitsView> {
    fn heading_meta(&self, cx: &App) -> Option<AnyElement> {
        self.read(cx).units.heading_meta(cx)
    }

    /// The focused table's pane; none while the prices view shows.
    fn side_pane(&self, cx: &App) -> Option<AnyElement> {
        self.read(cx).keyed(cx).side_pane(cx)
    }

    fn summary_rows(&self, _cx: &App) -> Option<Vec<lib_settings::SummaryRow>> {
        None
    }
}
