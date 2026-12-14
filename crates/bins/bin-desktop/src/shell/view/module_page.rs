//! The one page Entity every module page Presenter is hosted in (ADR-0056): [`ModulePage<P>`]
//! owns the Presenter, the widget state its View keeps beside it, whether the page has focus and
//! its repaints, and is the one take, send and handle path a key, a palette Command, a click or a
//! landed Dialog reaches the Presenter through. A domain writes a [`PageView`] on its page
//! Presenter (what it repaints on, how it draws and lays out) and its Router trait's impl on the
//! generic [`PageRouter`](super::page_router::PageRouter), and no Entity of its own.
//!
//! The page never counts or announces a write: each input's `send` announces what its commit
//! names (ADR-0055), and the page repaints on the domains in [`PageView::REPAINTS`].
//!
//! It takes no leftover-key handler: a page types text through `PagePresenter::typed` and reports a
//! mode of its own through `PagePresenter::mode`, which the page turns into `EnterMode` and
//! `ExitMode` around each handle, and the key route offers it every key in that mode through
//! [`ModulePage::mode_key`] (#1100). Main Views and Settings pages alike are reached through
//! [`PageHandle`](super::page_handle::PageHandle) over their Entity (#1101), with [`PageView`]'s
//! hooks around a handle for the widget state a page keeps (ADR-0056's main-View consequence).
//! [`PresenterPage`] is how [`PageClicks`] reaches the page, for the generic page as for the
//! hand-written ones. A Settings page is a [`SettingsPageView`] too, naming its place in the index.

use crate::settings::SettingsPlace;
use gpui::{AnyElement, App, Context, Entity, EventEmitter, Keystroke, Pixels, Point};
use gpui::{IntoElement as _, Render, Subscription, Window};
use lib_database::Domain;
use lib_shell::Arrival;
use lib_viper::keymap::ArgumentValue;
use lib_viper::presenter::{PageMode, PagePresenter, TextKey};
use lib_viper::text_field::TextEdit;

use super::page_clicks::{PageClicks, PresenterPage};
use super::page_handle::PageKey;
use super::statusline::PageStatus;
use crate::announcer::{Announcer, LedgerChanged, notify_on};
use crate::form::floating_list::{CoveredPage, ShellOverlay};
use crate::form::text_box::OnTextEdits;
use crate::navigation::chord::chord;
use crate::settings::SettingsPage;
use crate::settings::pages::PageRowClicked;
use crate::shell::view::window_size::WindowSize;
use crate::view::event::{Reveal, ViewEvent, ViewMode};
use crate::view::help::HelpGroup;

/// The bin's half of a page Presenter: the Router it is lent for each call, the domains it
/// repaints on, and how it draws. Implemented on the Presenter type itself.
pub trait PageView: PagePresenter + Sized + 'static {
    /// What the page's Router is built from for each call: the ports its Dialogs open on and
    /// anything else it routes with (the Clock, the Dialog keys). The page holds it beside the
    /// Presenter.
    type Setup: 'static;

    /// The widget state that is gpui's to keep beside the Presenter, which the Presenter never
    /// sees: a scroll handle, a row menu's position. `()` for a page with none. It is reset as the
    /// page becomes the destination.
    type Widgets: Default + 'static;

    /// What [`Self::before`] notes ahead of a handle for [`Self::after`]: `()` for a page that
    /// keeps nothing across one.
    type Before: Default;

    /// The Ledger domains whose change repaints the page: its own, and any its view model reads.
    const REPAINTS: &'static [Domain];

    /// How a host lays the page out. A function, not a `const`: the Transactions table's width
    /// sums `Pixels`, which a `const` can't.
    fn layout() -> PageLayout {
        PageLayout::default()
    }

    /// The Presenter's event for what the host tells the page, `None` for a cue the page does
    /// nothing on. The event goes through the Presenter's `takes`, then is handled with the
    /// Router as any other, so a value it already holds (a focus, a grid width told every draw)
    /// redraws nothing.
    fn cued(_cue: PageCue) -> Option<Self::Event> {
        None
    }

    /// Runs `handle` on `presenter` with the page's Router, built over `setup` around this call's
    /// context, which is how a Router opens a Dialog in the host. A page writes
    /// [`page_router!`](super::page_router::page_router), lending the generic
    /// [`PageRouter`](super::page_router::PageRouter); one whose Router reads what the Presenter
    /// holds for the Dialogs it opens (the date style) lends it through `PageRouter::lending`
    /// before `handle` runs.
    fn with_router<R>(
        presenter: &mut Self,
        setup: &Self::Setup,
        cx: &mut Context<'_, ModulePage<Self>>,
        handle: impl FnOnce(&mut Self, &mut Self::Router<'_>) -> R,
    ) -> R;

    /// Notes what [`Self::after`] compares against, ahead of `event`'s handle: the tab shown, the
    /// selection. It may hand the Presenter widget facts (a half page).
    fn before(&mut self, _event: &Self::Event, _widgets: &Self::Widgets) -> Self::Before {
        Self::Before::default()
    }

    /// Follows a handle in the widget state (a scroll back to the top, onto the selection), and
    /// the View event it asks the Shell for (a status reset), from what [`Self::before`] noted and
    /// what the Router left in `setup` for it (Logs's list effects).
    fn after(
        &self,
        _before: Self::Before,
        _setup: &Self::Setup,
        _widgets: &mut Self::Widgets,
    ) -> Option<ViewEvent> {
        None
    }

    /// What the page follows besides the Ledger, built over `setup` as the page is: a source that
    /// signals outside any input (Logs's log capture), each signal sent as the page's own event
    /// through [`ModulePage::send`]. The page keeps the subscriptions for its life. None by default.
    ///
    /// A hook of its own, not a [`PageCue`]: it builds subscriptions once, at construction, rather
    /// than translating a value the host tells the page.
    fn subscribe(
        _setup: &Self::Setup,
        _cx: &mut Context<'_, ModulePage<Self>>,
    ) -> Vec<Subscription> {
        Vec::new()
    }

    /// Whether a key that sent `event` goes on to the Shell after the page handled it, which then
    /// does what the key does there: the Colour Theme grid's focus `tab` and half-page moves leave
    /// the grid, then move the focus or scroll. `false` for every event of a page that keeps the
    /// keys it takes.
    ///
    /// A hook of its own, not a [`PageCue`]: it is a query about a key the page already took, not
    /// a fact the host tells it.
    fn passes_on(_event: &Self::Event) -> bool {
        false
    }

    /// The page's group of keys for the `?` Help Dialog, `None` for a page that adds none.
    fn help(_view: &Self::ViewModel) -> Option<HelpGroup> {
        None
    }

    /// Draws the page from `view`.
    fn render(
        view: &Self::ViewModel,
        page: PageDraw<'_, Self>,
        window: &mut Window,
        cx: &mut Context<'_, ModulePage<Self>>,
    ) -> AnyElement;

    /// The status line's hints, rebound keys included, and its right-hand text, both from the
    /// view model. The `?` cheat sheet reads the same hints.
    fn status(view: &Self::ViewModel) -> PageStatus;

    /// A Settings page heading's right-aligned meta; `None` draws the page's scope note.
    fn heading_meta(_view: &Self::ViewModel, _cx: &App) -> Option<AnyElement> {
        None
    }

    /// A This device Settings page's rows for the X-Large index's detail pane, as its Presenter
    /// answers them; `None` for every other page, whose values come from the Ledger's counts.
    fn summary_rows(&self) -> Option<Vec<lib_settings::SummaryRow>> {
        None
    }

    /// A pane drawn at the View's right edge, beside the page.
    ///
    /// A hook of its own, not a [`PageCue`]: it draws, rather than handing the Presenter an event.
    fn side_pane(
        _view: &Self::ViewModel,
        _clicks: &PageClicks<ModulePage<Self>>,
        _cx: &App,
    ) -> Option<AnyElement> {
        None
    }

    /// The event `Esc` sends to close what the page has open (a row menu), `None` while it has
    /// nothing open, which leaves `Esc` to Settings: it steps back to the index.
    ///
    /// A hook of its own, not a [`PageCue`]: it reads the view model to choose its event.
    fn escape(_view: &Self::ViewModel) -> Option<Self::Event> {
        None
    }

    /// Records where the pointer opened a row's menu, before its event is sent. The position is
    /// the View's to draw the menu at; the Presenter never sees it.
    ///
    /// A hook of its own, not a [`PageCue`]: it writes widget state, which the Presenter never
    /// sees, rather than handing the Presenter an event.
    fn menu_at(_widgets: &mut Self::Widgets, _at: Point<Pixels>) {}
}

/// What a host tells a page, which [`PageView::cued`] turns into the Presenter's own event. A cue
/// runs from the host to the page, the other way to the Presenter's `<Domain>PageEvent`.
#[derive(Debug, Clone, Copy)]
pub enum PageCue {
    /// The page has just become the destination, its widget state reset, and how the person
    /// arrived is the Shell's [`Arrival`]: every page but Settings takes any of its kinds alike,
    /// Settings maps each to its own meaning. Not an input of its own: arriving writes nothing, and
    /// the navigation that arrived on the page is the input, or follows a hand-off's, whose commit
    /// has landed.
    Arrived(Arrival<SettingsPlace>),
    /// A domain in [`PageView::REPAINTS`] changed, ahead of the page's repaint, for a Presenter
    /// that keeps what it read until told. Sent only by [`ModulePage`]'s own Announcer
    /// subscription, never by a host; a page that translates it to `None` only repaints.
    LedgerChanged,
    /// The Window Size the page is drawn at (Units docks its pane at X-Large), told as the page is
    /// built and as the Window Size changes, and by `Root` on every draw of its active page.
    /// Layout, not an input, so nothing commits. It is read from the window as it draws, so it
    /// never lags; a page measuring its own element (Display's Colour Theme grid) does so as it
    /// paints and runs what it measured through [`ModulePage::told`].
    Framed(WindowSize),
    /// A record another View handed off, to show.
    Reveal(Reveal),
    /// Whether the page has the keyboard, told as the host draws it and as focus moves in or out,
    /// which can be every draw: the View zone for a main View, the page rather than the index for
    /// a Settings page.
    Focused(bool),
}

/// How a host lays a page out, [`PageView::layout`].
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PageLayout {
    /// The page fills the body's height and scrolls inside itself (Logs's log box), rather than
    /// the body scrolling the whole page.
    pub fills_page: bool,
    /// The narrowest the page lays out at, when it has content that must not squeeze (the
    /// Transactions table, whose width the Import step keeps); a View area narrower than this
    /// scrolls sideways (ADR-0042).
    pub min_width: Option<Pixels>,
    /// A movement the page's keymap didn't take falls back to the Settings frame, which scrolls
    /// the body with it. A page with a selection of its own binds every movement it takes, so
    /// leaves this `false` and a movement it declines does nothing; General, Ledger and the info
    /// pages have none.
    pub frame_scrolls: bool,
}

/// A Settings page's [`PageView`]: its place in the index, which the Settings View finds the page
/// by. Its identity (order, id, label, scope note) stays on [`SettingsPage`], which the page names
/// through [`Self::PAGE`]; how the body lays it out is [`PageView`]'s, as every page's is.
pub trait SettingsPageView: PageView {
    /// The page's place in the index.
    const PAGE: SettingsPage;
}

/// What [`PageView::render`] draws with beside the view model.
pub struct PageDraw<'a, P: PageView> {
    /// The page's clicks, each sending one of its Presenter's events.
    pub clicks: &'a PageClicks<ModulePage<P>>,
    /// Whether the page, not Settings' index, has keyboard focus.
    pub focused: bool,
    pub widgets: &'a mut P::Widgets,
}

/// A module page: its Presenter, the Setup its Router is built from and the widget state its View
/// keeps.
pub struct ModulePage<P: PageView> {
    presenter: P,
    setup: P::Setup,
    widgets: P::Widgets,
    /// Whether the page has the keyboard, told by its host as it draws the page.
    page_focused: bool,
    /// Repaints the page when a domain in [`PageView::REPAINTS`] changes, and follows what
    /// [`PageView::subscribe`] names.
    _subscriptions: Vec<Subscription>,
}

impl<P: PageView> ModulePage<P> {
    /// Hosts `presenter`, its Router built over `setup`, repainting on `announcer`'s changes to
    /// [`PageView::REPAINTS`] and following [`PageView::subscribe`]'s sources.
    pub fn new(
        presenter: P,
        setup: P::Setup,
        announcer: &Entity<Announcer>,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let mut subscriptions: Vec<Subscription> = match P::cued(PageCue::LedgerChanged) {
            None => P::REPAINTS
                .iter()
                .map(|domain| notify_on(announcer, *domain, cx))
                .collect(),
            // The announcement comes after the input's commit, so the event is handled directly:
            // telling the Presenter writes nothing.
            Some(_) => vec![cx.subscribe(
                announcer,
                |page: &mut Self, _, event: &LedgerChanged, cx| {
                    if P::REPAINTS.iter().any(|domain| event.what.contains(domain)) {
                        page.cued(PageCue::LedgerChanged, cx);
                    }
                },
            )],
        };
        subscriptions.extend(P::subscribe(&setup, cx));
        Self {
            presenter,
            setup,
            widgets: P::Widgets::default(),
            page_focused: false,
            _subscriptions: subscriptions,
        }
    }

    /// Hosts `presenter` on no Ledger, for a page that reads no Ledger domain and stands before a
    /// Ledger (and its `Announcer`) exists: General, Logs and About. It follows only
    /// [`PageView::subscribe`]'s sources.
    pub fn detached(presenter: P, setup: P::Setup, cx: &mut Context<'_, Self>) -> Self {
        debug_assert!(
            P::REPAINTS.is_empty() && P::cued(PageCue::LedgerChanged).is_none(),
            "a detached page has no domain to repaint on"
        );
        let subscriptions = P::subscribe(&setup, cx);
        Self {
            presenter,
            setup,
            widgets: P::Widgets::default(),
            page_focused: false,
            _subscriptions: subscriptions,
        }
    }

    pub fn view_model(&self) -> P::ViewModel {
        self.presenter.view_model()
    }

    /// Changes what the Presenter holds outside an event (a `[keybindings]` rebind, what start-up
    /// read), then redraws.
    pub fn update_presenter(&mut self, cx: &mut Context<'_, Self>, change: impl FnOnce(&mut P)) {
        change(&mut self.presenter);
        cx.notify();
    }

    /// The Presenter, for a test's snapshot of what it holds beyond its view model.
    pub fn presenter(&self) -> &P {
        &self.presenter
    }

    /// Whether the page has the keyboard, as its host last told it: a test reads which of the
    /// Units page's tables has it.
    pub fn page_focused(&self) -> bool {
        self.page_focused
    }

    /// What the page's Router is built from, for a test's snapshot.
    pub fn setup(&self) -> &P::Setup {
        &self.setup
    }

    /// The widget state the View keeps, for a test's snapshot (Logs's list scroll).
    pub fn widgets(&self) -> &P::Widgets {
        &self.widgets
    }

    /// Where a Dialog the page opens hands its confirmed outcome, inside the confirm's input,
    /// whose commit names what the confirm wrote. A page that has gone has nothing to land on.
    pub fn landing(cx: &Context<'_, Self>) -> impl Fn(P::Outcome, &mut App) + 'static {
        let page = cx.weak_entity();
        move |outcome, cx| {
            let _ = page.update(cx, |page, cx| page.dialog_landed(outcome, cx));
        }
    }

    /// A key the page's keymap binds, by its `chord`: the event it sends, unless the page doesn't
    /// take it now. The Shell has already taken its own keys. One whose event
    /// [`PageView::passes_on`] goes on to the Shell's fallback even once taken, inside the same
    /// input.
    pub fn module_key(&mut self, chord: &str, cx: &mut Context<'_, Self>) -> PageKey {
        let event = self.presenter.keymap().event(chord);
        let passes_on = event.as_ref().is_some_and(P::passes_on);
        match (self.take(event, cx), passes_on) {
            (false, _) => PageKey::Declined,
            (true, false) => PageKey::Taken,
            (true, true) => PageKey::PassedOn,
        }
    }

    /// A palette Command, by its keymap `command` name: the event its key sends, or the one its
    /// binding builds from `arguments` when it takes an Argument ([`Keymap::palette_event`]).
    /// The tab or mode it belongs to is shown first ([`PagePresenter::shows`]), in the same input.
    /// Whether the page took the Command's own event: one it refuses once shown is reported
    /// refused, even though its tab or mode now shows.
    pub fn module_command(
        &mut self,
        command: &str,
        arguments: &[ArgumentValue],
        cx: &mut Context<'_, Self>,
    ) -> bool {
        let Some(event) = self.presenter.keymap().palette_event(command, arguments) else {
            return false;
        };
        let Some(shown) = self.presenter.shows(&event) else {
            return self.take(Some(event), cx);
        };
        let (followed, taken) = crate::input::join_or_send(cx, |cx| {
            let mut followed: Vec<ViewEvent> = self.handle(shown, cx).into_iter().collect();
            let taken = self.presenter.takes(&event);
            if taken {
                followed.extend(self.handle(event, cx));
            }
            (followed, taken)
        });
        for event in followed {
            cx.emit(event);
        }
        taken
    }

    /// `Esc` on the page: closes what [`PageView::escape`] names, if the page has it open.
    pub fn escape(&mut self, cx: &mut Context<'_, Self>) -> bool {
        let event = P::escape(&self.view_model());
        self.take(event, cx)
    }

    pub fn page_status(&self) -> PageStatus {
        P::status(&self.view_model())
    }

    /// The `?` Help Dialog's group for the page.
    pub fn help_group(&self) -> Option<HelpGroup> {
        P::help(&self.view_model())
    }

    /// What the host tells the page, handed to the Presenter as [`PageView::cued`]'s event if it
    /// takes it. On [`PageCue::Arrived`] the widget state starts afresh (scrolled to the top) and
    /// the page redraws, even when it has no event for it; on [`PageCue::Focused`] the page notes
    /// the focus its own rings follow. A [`PageCue::Reveal`] is sent as an input, joining the
    /// hand-off's; the others are [`Self::told`], outside any input, committing nothing.
    pub fn cued(&mut self, cue: PageCue, cx: &mut Context<'_, Self>) {
        // The host's half first: what the page keeps of the cue itself, whether the cue is an
        // input, and whether it redraws with no event.
        let (input, redraws) = match cue {
            PageCue::Arrived(_) => {
                self.widgets = P::Widgets::default();
                (false, true)
            }
            PageCue::Focused(focused) => {
                self.page_focused = focused;
                (false, false)
            }
            PageCue::Reveal(_) => (true, false),
            PageCue::LedgerChanged | PageCue::Framed(_) => (false, false),
        };
        match P::cued(cue).filter(|event| self.presenter.takes(event)) {
            Some(event) if input => self.send(event, cx),
            Some(event) => self.told(event, cx),
            None if redraws => cx.notify(),
            None => {}
        }
    }

    /// An event of the page's own Presenter run outside any input, the one way a page does so:
    /// through `takes` and `handle` as a cue's event is, committing nothing, then redrawing. For
    /// what is layout, not a person's input: a cue, or what the page measured as it painted
    /// (Display's grid columns), which it defers to after the draw.
    pub fn told(&mut self, event: P::Event, cx: &mut Context<'_, Self>) {
        if !self.presenter.takes(&event) {
            return;
        }
        if let Some(followed) = self.handle(event, cx) {
            cx.emit(followed);
        }
    }

    /// A key while the page is in a mode of its own: offered to the keymap by its chord, then to
    /// [`PagePresenter::typed`]. Returns whether either took it; in Normal mode the page takes
    /// nothing here, and the key goes on to the Shell's keymap.
    pub fn mode_key(&mut self, keystroke: &Keystroke, cx: &mut Context<'_, Self>) -> bool {
        if self.presenter.mode().is_none() {
            return false;
        }
        if let Some(chord) = chord(keystroke)
            && self.module_key(&chord, cx) == PageKey::Taken
        {
            return true;
        }
        let events: Vec<P::Event> = text_keys(keystroke)
            .into_iter()
            .filter_map(|key| self.presenter.typed(key))
            .collect();
        if events.is_empty() {
            return false;
        }
        let followed = crate::input::join_or_send(cx, |cx| {
            events
                .into_iter()
                .filter_map(|event| self.handle(event, cx))
                .collect::<Vec<_>>()
        });
        for event in followed {
            cx.emit(event);
        }
        true
    }

    /// Edits to the focused text field ([`PagePresenter::text_field`]) as one input, after
    /// `focus`, the event that focuses the field, so a press on an unfocused box focuses it and
    /// places the caret together. Each edit is the Presenter's [`TextKey::Text`] event, read after
    /// the one before it is handled; a page that takes no text edit sends nothing. Whether any
    /// event was sent.
    pub fn text_edits(
        &mut self,
        focus: Option<P::Event>,
        edits: Vec<TextEdit>,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        let focus = focus.filter(|event| self.presenter.takes(event));
        if focus.is_none() && self.presenter.text_field().is_none() {
            return false;
        }
        let (followed, sent) = crate::input::join_or_send(cx, |cx| {
            let mut followed = Vec::new();
            let mut sent = false;
            if let Some(event) = focus {
                followed.extend(self.handle(event, cx));
                sent = true;
            }
            for edit in edits {
                if let Some(event) = self.presenter.typed(TextKey::Text(edit)) {
                    followed.extend(self.handle(event, cx));
                    sent = true;
                }
            }
            (followed, sent)
        });
        for event in followed {
            cx.emit(event);
        }
        sent
    }

    /// A printable key in Normal mode that no keymap took: the event
    /// [`PagePresenter::starts_typing`] starts an edit with, as one input. A modified chord types
    /// nothing, so is never offered.
    pub fn leftover_key(&mut self, keystroke: &Keystroke, cx: &mut Context<'_, Self>) -> bool {
        let event = match text_keys(keystroke).as_slice() {
            [TextKey::Text(TextEdit::Insert(ch))] => self.presenter.starts_typing(*ch),
            _ => None,
        };
        self.take(event, cx)
    }

    /// A key or click on the page: `event` as one input, committed once it is handled. Inside an
    /// input already (a palette Command's), it joins that one.
    ///
    /// What [`PageView::after`] asks of the Shell is told it once the input is sent, so it lands
    /// after the Notices the input's drain shows: a status the event clears stays cleared (#828).
    pub fn send(&mut self, event: P::Event, cx: &mut Context<'_, Self>) {
        if let Some(followed) = crate::input::join_or_send(cx, |cx| self.handle(event, cx)) {
            cx.emit(followed);
        }
    }

    /// A Presenter method that answers what it did, where `handle` answers nothing (ADR-0056's
    /// 2026-11-11 amendment; General's `set_data_folder`): `ask` runs with the page's Router as
    /// one input, as [`Self::send`] does, joining one being sent, and a mode it enters or leaves
    /// is told the Shell, then the page redraws. [`PageView::before`] and [`PageView::after`] are
    /// keyed by an event, so they don't run: a page that needs them answers through an event.
    pub fn answer<T>(
        &mut self,
        cx: &mut Context<'_, Self>,
        ask: impl FnOnce(&mut P, &mut P::Router<'_>) -> T,
    ) -> T {
        let mode = self.presenter.mode();
        let answer = crate::input::join_or_send(cx, |cx| {
            let Self {
                presenter, setup, ..
            } = self;
            P::with_router(presenter, setup, cx, ask)
        });
        let now = self.presenter.mode();
        if now != mode {
            cx.emit(match now {
                Some(mode) => ViewEvent::EnterMode(view_mode(mode)),
                None => ViewEvent::ExitMode,
            });
        }
        cx.notify();
        answer
    }

    /// A confirmed Dialog's outcome, handed back by the Dialog host inside the confirm's input.
    fn dialog_landed(&mut self, outcome: P::Outcome, cx: &mut Context<'_, Self>) {
        if let Some(event) = P::dialog_closed(Some(outcome))
            && let Some(followed) = self.handle(event, cx)
        {
            cx.emit(followed);
        }
    }

    /// The one dispatch a keymap event takes into the page: sent as one input, unless the page
    /// doesn't take it now, which leaves the key to the Shell's next step.
    fn take(&mut self, event: Option<P::Event>, cx: &mut Context<'_, Self>) -> bool {
        let Some(event) = event.filter(|event| self.presenter.takes(event)) else {
            return false;
        };
        self.send(event, cx);
        true
    }

    /// Hands `event` to the Presenter with the page's Router, then tells the Shell of a mode the
    /// Presenter entered or left and follows the handle in the widget state, then redraws. Inside
    /// an input already, as [`Self::send`] or a Dialog's confirm. Returns what
    /// [`PageView::after`] asks of the Shell, for the caller to tell it.
    ///
    /// On Linux and FreeBSD a handle that leaves the focused text field with a new, non-empty
    /// selection writes it to the primary selection, as the Dialog host does.
    fn handle(&mut self, event: P::Event, cx: &mut Context<'_, Self>) -> Option<ViewEvent> {
        crate::form::text_box::with_primary(
            self,
            cx,
            |this| this.presenter.text_field(),
            |this, cx| this.handle_input(event, cx),
        )
    }

    /// [`Self::handle`] without the primary selection's write.
    fn handle_input(&mut self, event: P::Event, cx: &mut Context<'_, Self>) -> Option<ViewEvent> {
        let mode = self.presenter.mode();
        let before = self.presenter.before(&event, &self.widgets);
        let Self {
            presenter, setup, ..
        } = self;
        P::with_router(presenter, setup, cx, |presenter, router| {
            presenter.handle(event, router);
        });
        let now = self.presenter.mode();
        if now != mode {
            cx.emit(match now {
                Some(mode) => ViewEvent::EnterMode(view_mode(mode)),
                None => ViewEvent::ExitMode,
            });
        }
        let followed = self.presenter.after(before, &self.setup, &mut self.widgets);
        cx.notify();
        followed
    }
}

/// The Shell's mode for a page's own.
fn view_mode(mode: PageMode) -> ViewMode {
    match mode {
        PageMode::Insert => ViewMode::Insert,
        PageMode::Search => ViewMode::Search,
        PageMode::Filter => ViewMode::Filter,
    }
}

/// What `keystroke` types into a page's mode: the editing keys, or each character an unmodified
/// key types. A modified chord types nothing, as in a Dialog (`DialogKey::Char`).
fn text_keys(keystroke: &Keystroke) -> Vec<TextKey> {
    let shift = keystroke.modifiers.shift;
    match keystroke.key.as_str() {
        "backspace" => vec![TextKey::Text(TextEdit::Backspace)],
        "enter" => vec![TextKey::Enter { shift }],
        "tab" => vec![TextKey::Tab { shift }],
        _ if keystroke.modifiers.control
            || keystroke.modifiers.alt
            || keystroke.modifiers.platform
            || keystroke.modifiers.function =>
        {
            Vec::new()
        }
        _ => keystroke
            .key_char
            .as_deref()
            .map(|text| {
                text.chars()
                    .map(|c| TextKey::Text(TextEdit::Insert(c)))
                    .collect()
            })
            .unwrap_or_default(),
    }
}

impl<P: PageView> EventEmitter<ViewEvent> for ModulePage<P> {}
impl<P: PageView> EventEmitter<PageRowClicked> for ModulePage<P> {}

impl<P: PageView> Render for ModulePage<P> {
    fn render(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> impl gpui::IntoElement {
        let view = self.presenter.view_model();
        let clicks = PageClicks::new(cx);
        let page = PageDraw {
            clicks: &clicks,
            focused: self.page_focused,
            widgets: &mut self.widgets,
        };
        // Its open lists float over nothing a Shell overlay covers (`form::floating_list`).
        let covered = cx
            .try_global::<ShellOverlay>()
            .is_some_and(|overlay| overlay.0);
        let drawn = P::render(&view, page, window, cx);
        if covered {
            CoveredPage::new(drawn).into_any_element()
        } else {
            drawn
        }
    }
}

impl<P: PageView> PageClicks<ModulePage<P>> {
    /// A text box's mouse edits (ADR-0063), sent as one input after `focus`, the event that
    /// focuses the box: [`ModulePage::text_edits`]. The page twin of the Dialog's `text_edits`. A press
    /// also hands the page focus ([`PresenterPage::row_clicked`]), as a row click does, so a click
    /// in any page's box puts the keyboard there.
    pub fn text_edits(&self, focus: Option<P::Event>) -> OnTextEdits {
        let page = self.page();
        std::rc::Rc::new(move |edits, _window, cx| {
            let focus = focus.clone();
            // A page that has gone takes no click.
            let _ = page.update(cx, |page, cx| {
                page.text_edits(focus, edits, cx);
                page.row_clicked(cx);
            });
        })
    }
}

/// The page's clicks on its rows and buttons.
impl<P: PageView> PresenterPage<P::Event> for ModulePage<P> {
    fn send(&mut self, event: P::Event, cx: &mut Context<'_, Self>) {
        ModulePage::send(self, event, cx);
    }

    /// A click on a row hands the page focus.
    fn row_clicked(&mut self, cx: &mut Context<'_, Self>) {
        cx.emit(PageRowClicked);
    }

    fn menu_at(&mut self, at: Point<Pixels>, _cx: &mut Context<'_, Self>) {
        P::menu_at(&mut self.widgets, at);
    }
}

/// What a host reads of the page beyond its keys, through `PageHandle`.
impl<P: PageView> ModulePage<P> {
    /// A Settings page heading's right-aligned meta, [`PageView::heading_meta`].
    pub fn heading_meta(&self, cx: &App) -> Option<AnyElement> {
        P::heading_meta(&self.view_model(), cx)
    }

    /// A pane drawn at the View's right edge, beside the page, its clicks reaching `entity`.
    pub fn side_pane(&self, entity: &Entity<Self>, cx: &App) -> Option<AnyElement> {
        P::side_pane(&self.view_model(), &PageClicks::of(entity), cx)
    }
}
