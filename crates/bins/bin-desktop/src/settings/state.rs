//! The Settings destination's Entity (ADR-0032, ADR-0037). [`SettingsView`] holds `lib-settings`'
//! frame Presenter, which owns whether the index or a page shows, the
//! index's cursor, the Medium drill-down and the page picker, and builds its pages
//! ([`SettingsPages`]). It renders the Presenter's view model (`impl Render` in `super`), sends the
//! frame its keys and clicks, and reaches `Root` only through [`ViewEvent`], which it re-emits from
//! its pages, and [`PageChanged`], which the frame's Router raises.
//!
//! Every page is a [`ModulePage`] behind one `dyn` [`PageHandle`], so while a page has focus this
//! View forwards its keys, `Esc`, Search and status to it without knowing which page it is. The View
//! is itself a [`PageHandle`] to `Root` (#1101): a composite host, offering each key to its open page
//! through the same trait `Root` offers it to the View through. The page picker is the frame's
//! mode (`PageMode::Filter`), whose keys the key route offers through [`SettingsView::mode_key`];
//! a movement the Shell falls back on is the frame's own, scrolling the body or stepping the index
//! (#1100).

use super::router::{FrameRouter, PageChanged};
use crate::{
    announcer::Announcer,
    navigation::{chord::chord, movement::Movement},
    settings::pages::{LedgerPages, SettingsPages, SettingsSetup},
    settings::{SettingsFocus, SettingsPage, SettingsPlace},
    shell::view::{
        module_page::{ModulePage, PageCue, PageLayout, SettingsPageView},
        page_clicks::PresenterPage,
        page_handle::{PageHandle, PageKey, PageSignals, SettingsPageHandle},
        statusline::{PageStatus, StatusRight},
        window_size::WindowSize,
    },
    view::event::{Reveal, ViewEvent},
    view::help::HelpGroup,
};
use gpui::{AnyView, App, Context, Entity, EventEmitter, Keystroke, ScrollHandle, Subscription};
use lib_list_cursor::Step;
use lib_settings::{
    ColourChoice, DataFolderOutcome, DevicePorts, DeviceSnapshot, DisplayEvent, DisplayOutput,
    GeneralEvent, LedgerSummaries, LogsLevel, PageRows, PageSummary, RestoreSettings, ScopeFacts,
    ScopeGroup, SettingsFrameEvent, SettingsFramePresenter, SettingsFrameSetup,
    SettingsFrameViewModel, SummarySources, TracingLog, summarise,
};
use lib_viper::display::PageDisplay;
use lib_viper::keymap::PageBinding;
use lib_viper::keymap::{ArgumentValue, KeyBindingConfig};
use lib_viper::presenter::Presenter;
use lib_viper::text_field::TextEdit;
use lib_viper::view::TextFieldView;
use std::path::{Path, PathBuf};
use std::rc::Rc;

impl EventEmitter<ViewEvent> for SettingsView {}

impl EventEmitter<PageChanged> for SettingsView {}

/// The Settings View's own state. The index's cursor is the last page visited, and what shows
/// survives leaving Settings for another View and coming back.
pub struct SettingsView {
    /// The configuration file the This device pages write, which Undo and Redo put keys back in.
    device: DevicePorts,
    pages: SettingsPages,
    frame: SettingsFramePresenter,
    /// The page body's scroll.
    pub(super) scroll_handle: ScrollHandle,
    /// The Medium index page's scroll, its own so moving the selection doesn't reset it.
    pub(super) index_scroll: ScrollHandle,
    /// Whether the View zone has focus, told by `Root` as it draws the View.
    pub(super) zone_focused: bool,
    /// Set by [`Self::arriving`] for the Reveal of the same input that follows it.
    arriving: bool,
    /// The Window Size the View was last drawn at, told by `Root` as it draws the View, so the
    /// pages act on the layout on screen. At Medium, Settings is a drill-down: no index is docked
    /// and a page's heading carries the page picker (DESKTOP-119, 120), which the frame is told as
    /// the Window Size changes.
    window_size: WindowSize,
    /// Keeps each page's events reaching this View: its `ViewEvent`s re-emitted for `Root`, its
    /// changes repainting this View and its row clicks handing it focus.
    _page_subscriptions: Vec<Subscription>,
}

impl SettingsView {
    /// Builds the This device pages, which stand with no Ledger open, and the frame, their keys
    /// from `config`, Logs reading its times in local time through `clock`;
    /// [`Self::open_ledger`] adds the This Ledger pages. The Logs capture arrives later, through
    /// `Root::set_log_capture`, and a `[keybindings]` change through [`PageHandle::rebind`].
    pub fn new(
        device: DevicePorts,
        snapshot: &DeviceSnapshot,
        config: &KeyBindingConfig,
        clock: lib_core::Clock,
        price_sources: crate::price_sources::DevicePriceSources,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        // Not yet drawn: the Window Size the View starts at, until `Root` tells it the window's.
        let window_size = WindowSize::Large;
        let pages = SettingsPages::new(
            device.clone(),
            snapshot,
            config,
            clock,
            price_sources,
            window_size,
            cx,
        );
        let _page_subscriptions = subscribe_pages(&pages, cx);
        let frame = SettingsFramePresenter::new(
            SettingsFrameSetup {
                facts: ScopeFacts {
                    log_capacity: lib_tracing::LOG_CAPACITY,
                },
                ledger_open: false,
            },
            config,
        );
        Self {
            device,
            pages,
            frame,
            scroll_handle: ScrollHandle::new(),
            index_scroll: ScrollHandle::new(),
            zone_focused: false,
            arriving: false,
            window_size,
            _page_subscriptions,
        }
    }

    /// The frame's keys under `config`'s overrides, then every page built.
    fn rebind(&mut self, config: &KeyBindingConfig, cx: &mut Context<'_, Self>) {
        self.frame.rebind(config);
        self.pages
            .dialog_keys
            .set(lib_viper::dialog::DialogKeys::of(
                &lib_shell::dialog_keymap(config),
            ));
        for page in self.pages.all() {
            page.rebind(config, cx);
        }
        cx.notify();
    }

    // -----------------------------------------------------------------------------------------
    // AI assistants
    // -----------------------------------------------------------------------------------------

    /// A Ledger opened, at `path` (none for a test's in-memory stores), or closed: the AI
    /// assistants page tells the server which file to read from now on, without a restart, and
    /// its Server block says whether one is open (ADR-0068).
    pub fn assistants_ledger(
        &mut self,
        state: lib_assistant::presenter::LedgerState,
        path: Option<PathBuf>,
        cx: &mut Context<'_, Self>,
    ) {
        self.pages.ai_assistants.update(cx, |page, cx| {
            page.told(
                lib_assistant::presenter::AssistantsPageEvent::Ledger { state, path },
                cx,
            );
        });
    }

    /// A Ledger opened, `Some`, or closed, `None`: Settings › Price Sources keeps its selection
    /// and ACTIVITY, and repaints VALUES, LAST UPDATED, the pane and `f` on it.
    pub fn price_sources_ledger(
        &mut self,
        ledger: Option<lib_prices::presenter::PageLedger>,
        cx: &mut Context<'_, Self>,
    ) {
        self.pages.price_sources.update(cx, |page, cx| {
            page.update_presenter(cx, |presenter| presenter.set_ledger(ledger));
        });
        cx.notify();
    }

    /// The Client started: the AI assistants page brings the server up if it is switched on
    /// (ADR-0068), queueing an Error Toast for a failure.
    pub fn bring_up_assistants(&mut self, cx: &mut Context<'_, Self>) {
        self.pages.ai_assistants.update(cx, |page, cx| {
            page.told(lib_assistant::presenter::AssistantsPageEvent::BringUp, cx);
        });
    }

    // -----------------------------------------------------------------------------------------
    // Logs
    // -----------------------------------------------------------------------------------------

    /// Hands the Logs page the app's live log capture, opening on `level`.
    pub fn set_log_capture(
        &mut self,
        log: Rc<dyn TracingLog>,
        level: LogsLevel,
        cx: &mut Context<'_, Self>,
    ) {
        self.pages
            .tracing
            .update(cx, |page, cx| super::logs::configure(page, log, level, cx));
    }

    /// The capture gained entries: tells the Logs page, which subscribes to the feed.
    pub fn log_appended(&mut self, cx: &mut Context<'_, Self>) {
        self.pages.log_feed.update(cx, |feed, cx| feed.signal(cx));
    }

    /// Builds the This Ledger pages on the Open Ledger's stores in `setup`, their keys from
    /// `config`, announcing through `announcer`, so they can be shown, in place of any built on a
    /// Ledger opened before.
    pub fn open_ledger(
        &mut self,
        announcer: &Entity<Announcer>,
        config: &KeyBindingConfig,
        setup: SettingsSetup,
        cx: &mut Context<'_, Self>,
    ) {
        let pages = LedgerPages::new(announcer, config, setup, cx);
        self.pages.open_ledger(pages, self.window_size, cx);
        // Subscribed afresh, so a swapped-out Ledger's pages leave no subscription behind.
        self._page_subscriptions = subscribe_pages(&self.pages, cx);
        self.handle(SettingsFrameEvent::LedgerOpened, cx);
    }

    /// A write landed in the Open Ledger: the index pane's counts are recounted on its next draw.
    pub(super) fn ledger_changed(&mut self, cx: &mut Context<'_, Self>) {
        if let Some(pages) = &self.pages.ledger {
            pages.summaries.invalidate();
            cx.notify();
        }
        // Settings › Price Sources reads the Open Ledger's Units for VALUES and LAST UPDATED.
        self.pages.price_sources.update(cx, |_, cx| cx.notify());
    }

    /// Drops the This Ledger pages with the Ledger they were built on. A This Ledger page on show
    /// gives way to the index, its cursor on General.
    pub fn close_ledger(&mut self, cx: &mut Context<'_, Self>) {
        self.pages.ledger = None;
        self._page_subscriptions = subscribe_pages(&self.pages, cx);
        self.handle(SettingsFrameEvent::LedgerClosed, cx);
    }

    /// Whether a Ledger is open, so the This Ledger pages are built.
    pub fn ledger_open(&self) -> bool {
        self.pages.ledger.is_some()
    }

    /// Whether `page` can be shown: every This device page, and a This Ledger page only with a
    /// Ledger open.
    pub fn can_show(&self, page: SettingsPage) -> bool {
        self.pages.get(page).is_some()
    }

    /// The open page's handle. The frame never shows a page it can't (a This Ledger page with no
    /// Ledger open), and the pages are built before the frame hears a Ledger opened, so the
    /// selected page is always built.
    #[expect(
        clippy::expect_used,
        reason = "the frame shows a This Ledger page only once told a Ledger opened, after its pages are built, and falls back to General as one closes"
    )]
    pub(super) fn selected_page(&self) -> &dyn SettingsPageHandle {
        self.pages
            .get(self.frame.selected())
            .expect("the selected Settings page is one that is built")
    }

    pub(crate) fn pages(&self) -> &SettingsPages {
        &self.pages
    }

    /// The frame as drawn.
    pub(super) fn view_model(&self) -> SettingsFrameViewModel {
        self.frame.view_model()
    }

    /// What the X-Large index's detail pane shows (DESKTOP-182): the summary of the page under the
    /// index's cursor, built from the values the pages hold and, with a Ledger open, its counts.
    /// `None` wherever no pane docks: on a page, and at Medium and Large.
    pub(super) fn pane_summary(&self, cx: &App) -> Option<PageSummary> {
        if self.frame.focus() != SettingsFocus::Index || self.window_size != WindowSize::XLarge {
            return None;
        }
        let page = self.frame.selected();
        let rows = match page.scope_group() {
            ScopeGroup::ThisDevice => PageRows::Device(
                self.pages
                    .get(page)
                    .and_then(|handle| handle.summary_rows(cx))
                    .unwrap_or_default(),
            ),
            ScopeGroup::ThisLedger => PageRows::Ledger(
                self.pages
                    .ledger
                    .as_ref()
                    .map(|pages| &pages.summaries as &dyn LedgerSummaries),
            ),
        };
        let sources = SummarySources {
            rows,
            facts: ScopeFacts {
                log_capacity: lib_tracing::LOG_CAPACITY,
            },
        };
        Some(summarise(page, sources))
    }

    /// The page Entity hosting Presenter `P`, for what `Root` drives on a page: a module Router's
    /// entry point and the Settings snapshots. Found through `P::PAGE`, so a new page needs no
    /// accessor of its own (ADR-0037's 2026-10-30 amendment). A This device page always stands; a
    /// This Ledger page is built only with a Ledger open, so only a caller on the Open Ledger asks
    /// for one.
    #[expect(
        clippy::expect_used,
        reason = "SettingsPages::get and P::PAGE can't disagree, page_returns_the_page_for_every_settings_page checks each page, a This device page always stands, and only a caller on the Open Ledger asks for a This Ledger page"
    )]
    pub fn page<P: SettingsPageView>(&self, cx: &App) -> Entity<ModulePage<P>> {
        let view = self
            .pages
            .get(P::PAGE)
            .expect("a This device page always stands, and a This Ledger page is built with a Ledger open")
            .view();
        // A composite page (Units' two tables) hosts its `P` inside it.
        std::iter::once(view)
            .chain(self.pages.hosted(P::PAGE, cx))
            .find_map(|view| view.downcast::<ModulePage<P>>().ok())
            .expect("`SettingsPages::get` hands back `P::PAGE`'s page, which hosts a `P`")
    }

    /// The open page, while it has focus: the page, rather than the frame, then takes its keys,
    /// movement and status. `None` while the keyboard is on the index, on show or docked.
    fn focused_page(&self) -> Option<&dyn PageHandle> {
        (self.frame.focus() == SettingsFocus::Page).then(|| self.selected_page() as &dyn PageHandle)
    }

    pub fn set_zone_focused(&mut self, focused: bool) {
        self.zone_focused = focused;
    }

    /// Tells the View the Window Size it is drawn at, and, as it changes, every page built and the
    /// frame whether that makes Settings a drill-down. `Root` tells it on every draw, so an
    /// unchanged size frames nothing. Leaving Medium closes the picker, which only Medium draws.
    pub fn set_window_size(&mut self, window_size: WindowSize, cx: &mut Context<'_, Self>) {
        if window_size != self.window_size {
            self.window_size = window_size;
            self.pages.frame(window_size, cx);
            self.handle(
                SettingsFrameEvent::DrillDown(window_size == WindowSize::Medium),
                cx,
            );
        }
    }

    // -----------------------------------------------------------------------------------------
    // The frame's Presenter
    // -----------------------------------------------------------------------------------------

    /// A key, click or command for the frame, as one input, committed once it is handled. One sent
    /// while another module's input is being handled (a hand-off from the palette's no Ledger open
    /// content) runs inside it.
    fn send_frame(&mut self, event: SettingsFrameEvent, cx: &mut Context<'_, Self>) {
        crate::input::join_or_send(cx, |cx| self.handle(event, cx));
    }

    /// Hands `event` to the frame, whose Router applies what it reports as it reports it: which
    /// page loses and gains the keyboard, a newly selected page starting at its top, and the index
    /// scrolling to its cursor's row.
    fn handle(&mut self, event: SettingsFrameEvent, cx: &mut Context<'_, Self>) {
        let mut router = FrameRouter {
            cx,
            pages: &self.pages,
            scroll_handle: &self.scroll_handle,
            index_scroll: &self.index_scroll,
        };
        self.frame.handle(event, &mut router);
        cx.notify();
    }

    /// The frame's key by `chord`, when the frame takes it as things stand. The page has had the
    /// key first, so the Colour Theme grid has kept its own `h` or been left by it.
    fn frame_key(&mut self, chord: &str, cx: &mut Context<'_, Self>) -> bool {
        let Some(event) = self.frame.keymap().event(chord) else {
            return false;
        };
        if !self.frame.takes(&event) {
            return false;
        }
        self.send_frame(event, cx);
        true
    }

    // -----------------------------------------------------------------------------------------
    // The interface `Root` forwards to (ADR-0037)
    // -----------------------------------------------------------------------------------------

    /// Settings' keys at the key route's module-keymap step, by `chord`, in order: the focused
    /// page's module keymap, then the frame's keymap. The page goes first, so a page's `h`/`l` win
    /// over the frame's `h`. Not while the page picker is open, whose keys [`Self::mode_key`] reads
    /// in its mode.
    pub fn module_key(&mut self, chord: &str, cx: &mut Context<'_, Self>) -> PageKey {
        if self.frame.picker_open() {
            return PageKey::Declined;
        }
        let page_key = match self.focused_page() {
            Some(page) => page.module_key(chord, cx),
            None => PageKey::Declined,
        };
        if page_key == PageKey::Taken {
            cx.notify();
            return PageKey::Taken;
        }
        if self.frame_key(chord, cx) {
            return PageKey::Taken;
        }
        page_key
    }

    /// A palette Command on `section`'s page, by its keymap `command` name, with the `arguments`
    /// typed after it. Whether the page has it.
    pub fn module_command(
        &mut self,
        section: SettingsPage,
        command: &str,
        arguments: &[ArgumentValue],
        cx: &mut Context<'_, Self>,
    ) -> bool {
        let taken = self
            .pages
            .get(section)
            .is_some_and(|page| page.module_command(command, arguments, cx));
        if taken {
            cx.notify();
        }
        taken
    }

    /// A key while the frame is in a mode of its own (the page picker, a `PageMode::Filter`), as a
    /// module page's `mode_key` is offered one: its moves step the highlight and `select` opens the
    /// chosen page. Every other key is swallowed, so the picker's query is not typed into yet.
    /// `Esc` comes back as [`Self::escape`]. In no mode of the frame's the key is the focused
    /// page's, for a mode it entered; in Normal mode nothing takes it here, and the keys are the
    /// module step's ([`Self::module_key`]).
    pub fn mode_key(&mut self, keystroke: &Keystroke, cx: &mut Context<'_, Self>) -> bool {
        if keystroke.key == "escape" {
            return false;
        }
        if self.frame.mode().is_none() {
            // A mode the open page entered (its Search, an edit in place) reads its own keys.
            return self
                .focused_page()
                .is_some_and(|page| page.mode_key(keystroke, cx));
        }
        let event = chord(keystroke).and_then(|chord| self.frame.keymap().event(&chord));
        if let Some(
            event
            @ (SettingsFrameEvent::Move(Step::Next | Step::Prev) | SettingsFrameEvent::Select),
        ) = event
        {
            self.send_frame(event, cx);
        }
        cx.notify();
        true
    }

    /// A movement the Shell fell back on, which no keymap took: the frame's own. The index (on
    /// show, or docked with the keyboard) steps through the pages as the frame's own keys do, and a
    /// page the frame scrolls (`PageLayout::frame_scrolls`) scrolls the body. A page with a
    /// selection of its own binds every movement it takes, so one it declined does nothing.
    pub fn apply_movement(&mut self, movement: Movement, cx: &mut Context<'_, Self>) {
        if let Some(page) = self.focused_page()
            && !page.layout().frame_scrolls
        {
            return;
        }
        let step = match movement {
            Movement::Next => Some(Step::Next),
            Movement::Prev => Some(Step::Prev),
            Movement::First => Some(Step::First),
            Movement::Last => Some(Step::Last),
            _ => None,
        };
        match step {
            Some(step) if self.frame.focus() != SettingsFocus::Page => {
                self.send_frame(SettingsFrameEvent::Move(step), cx);
            }
            _ => crate::view::scroll_by_movement(&self.scroll_handle, movement),
        }
        cx.notify();
    }

    /// `Esc` closes the page picker, then what the open page has open (the Colour Theme grid among
    /// it), then leaves the page for the index.
    pub fn escape(&mut self, cx: &mut Context<'_, Self>) -> bool {
        if !self.frame.picker_open()
            && let Some(page) = self.focused_page()
            && page.escape(cx)
        {
            return true;
        }
        if !self.frame.takes_back() {
            return false;
        }
        self.send_frame(SettingsFrameEvent::Back, cx);
        true
    }

    /// A printable key no keymap took, offered to the open page with the keyboard.
    pub fn leftover_key(&mut self, keystroke: &Keystroke, cx: &mut Context<'_, Self>) -> bool {
        self.focused_page()
            .is_some_and(|page| page.leftover_key(keystroke, cx))
    }

    /// Whether the page with the keyboard has something open, which leaving it saves.
    pub fn page_has_open(&self, cx: &App) -> bool {
        self.focused_page().is_some_and(|page| page.has_open(cx))
    }

    /// Another View became the destination: the open page loses the keyboard inside that input,
    /// so a field it has open (Settings › Ledger's draft) is saved as it is left.
    pub fn left(&mut self, cx: &mut Context<'_, Self>) {
        if let Some(page) = self.focused_page() {
            page.cue(PageCue::Focused(false), cx);
        }
    }

    /// Settings has just become the destination from another View, by `g s`, `:settings` or the
    /// rail item: it shows what it showed when left, a page with the keyboard in it and scrolled
    /// as it was left.
    pub fn on_enter(&mut self, cx: &mut Context<'_, Self>) {
        self.handle(SettingsFrameEvent::Resumed, cx);
    }

    /// `g s`, `:settings` or the rail item while Settings already shows: the index, with its
    /// cursor on the page that showed, which starts at its top when opened again.
    pub fn go_home(&mut self, cx: &mut Context<'_, Self>) {
        self.scroll_handle.set_offset(gpui::Point::default());
        self.handle(SettingsFrameEvent::Home, cx);
    }

    /// Marks the Reveal that follows as an arrival from another View, which the frame announces no
    /// place for. One input's worth: [`Self::reveal`] takes it.
    pub fn arriving(&mut self) {
        self.arriving = true;
    }

    /// Opens the page that owns the record, with focus in it, and has the page show it.
    pub fn reveal(&mut self, reveal: Reveal, cx: &mut Context<'_, Self>) {
        let arriving = std::mem::take(&mut self.arriving);
        let Some(page) = super::for_reveal(&reveal) else {
            return;
        };
        let shown = if arriving {
            self.arrive(page, cx)
        } else {
            self.open_page(page, cx)
        };
        if shown {
            self.selected_page().cue(PageCue::Reveal(reveal), cx);
        }
    }

    /// The status line's legend for the index, the open page or the picker, and the page's scope
    /// note. `None` while the View zone doesn't have focus. A page's own legend gains the frame's
    /// Medium keys.
    pub fn page_status(&self, cx: &App) -> Option<PageStatus> {
        if !self.zone_focused {
            return None;
        }
        let right = StatusRight::of_settings_page(self.frame.selected());
        if self.frame.picker_open() {
            return Some(PageStatus {
                hints: self.frame.hints(),
                right,
            });
        }
        match self.focused_page() {
            Some(page) => {
                let mut status = page.page_status(cx).unwrap_or_default();
                // Beside the docked index, a page that has its own `esc` (a dropdown it has open
                // to close) keeps it, and the frame's `esc settings` waits.
                let docked = self.window_size != WindowSize::Medium;
                for hint in self.frame.hints() {
                    let shadowed = docked
                        && status
                            .hints
                            .iter()
                            .any(|own| own.chord == hint.chord && own.action != hint.action);
                    if !shadowed {
                        status.hints.push(hint);
                    }
                }
                Some(status)
            }
            None => Some(PageStatus {
                hints: self.frame.hints(),
                right,
            }),
        }
    }

    /// The `?` cheat-sheet's Settings group: the index keys, then the open page's: its own Help
    /// group when it gives one (Display's controls and grid both), else what its status line shows.
    pub fn help_group(&self, cx: &App) -> Option<HelpGroup> {
        let page = self.selected_page();
        let page_keys = match page.help_group(cx) {
            Some(group) => group.keys,
            None => page
                .page_status(cx)
                .map(|status| {
                    status
                        .hints
                        .into_iter()
                        .map(|hint| (hint.action, hint.chord))
                        .collect()
                })
                .unwrap_or_default(),
        };
        let keys = self
            .frame
            .help()
            .into_iter()
            .map(|hint| (hint.action, hint.chord))
            .chain(page_keys)
            .collect();
        Some(HelpGroup {
            heading: crate::msg::desktop_help_settings_label(),
            keys,
        })
    }

    // -----------------------------------------------------------------------------------------
    // Pages and focus
    // -----------------------------------------------------------------------------------------

    pub fn selected_section(&self) -> SettingsPage {
        self.frame.selected()
    }

    pub fn focus(&self) -> SettingsFocus {
        self.frame.focus()
    }

    /// Where Settings is, as the Shell's Back/Forward history holds it: the index with its cursor,
    /// or the page on show.
    pub fn place(&self) -> SettingsPlace {
        self.frame.place()
    }

    /// Back or Forward onto `place`, or the launch restore of a page: the index with its cursor on
    /// the place's page, or the page itself with the keyboard in it. A This Ledger page with no
    /// Ledger open restores General instead.
    pub fn restore(&mut self, place: SettingsPlace, cx: &mut Context<'_, Self>) {
        self.handle(SettingsFrameEvent::Restore(place), cx);
    }

    /// Opens a page with focus in it -- what `:settings <page>`, the old `:accounts` /
    /// `:categories` / `:payees` / `:tags` aliases and every hand-off to a moved noun land on (the
    /// keyboard model's "commands and hand-offs land in the page"). Whether the page opened: a This
    /// Ledger page with no Ledger open is refused, though the palette lists its Commands
    /// Unavailable then, so only a hand-off can ask. Not an input of its own: it is part of the
    /// command or hand-off that asked, so a palette Command run on the page commits once, and the
    /// Shell shows a refusal's Notice itself.
    pub fn open_page(&mut self, section: SettingsPage, cx: &mut Context<'_, Self>) -> bool {
        self.handle(SettingsFrameEvent::OpenPage(section), cx);
        self.frame.selected() == section
    }

    /// Lands on a page, with focus in it, from a command or hand-off run from another View: an
    /// arrival, which the frame announces no place for, so Back from the page goes to the View it
    /// came from. Whether the page showed, as [`Self::open_page`].
    pub fn arrive(&mut self, section: SettingsPage, cx: &mut Context<'_, Self>) -> bool {
        self.handle(SettingsFrameEvent::Arrive(section), cx);
        self.frame.selected() == section
    }

    /// Moves focus into the open page, as a click on one of its rows does.
    pub fn focus_page_from_click(&mut self, cx: &mut Context<'_, Self>) {
        self.send_frame(SettingsFrameEvent::PageClicked, cx);
    }

    // -----------------------------------------------------------------------------------------
    // Display
    // -----------------------------------------------------------------------------------------

    /// The Display output the Views draw with, which the Display page's Presenter holds.
    pub fn display_output(&self, cx: &App) -> DisplayOutput {
        self.pages.display.read(cx).presenter().output()
    }

    /// `theme` or `appearance` from the palette, saved and applied as Display's own choice is.
    pub fn choose_colour(&mut self, colour: ColourChoice, cx: &mut Context<'_, Self>) {
        self.pages.display.update(cx, |page, cx| {
            page.send(DisplayEvent::ChooseColour(colour), cx)
        });
    }

    // -----------------------------------------------------------------------------------------
    // General
    // -----------------------------------------------------------------------------------------

    /// The Ledger file the state file will remember at quit, once `:open` has opened one.
    pub fn set_last_ledger(&mut self, last_ledger: Option<PathBuf>, cx: &mut Context<'_, Self>) {
        self.pages.general.update(cx, |page, cx| {
            page.update_presenter(cx, |presenter| presenter.set_last_ledger(last_ledger));
        });
    }

    /// `:toasts on|off`, saved as General's own choice is.
    pub fn set_toasts(&mut self, on: bool, cx: &mut Context<'_, Self>) {
        self.pages
            .general
            .update(cx, |page, cx| page.send(GeneralEvent::SetToasts(on), cx));
    }

    /// Undo or Redo of a Settings › General or Display change (#1244, #1246): puts each key back in
    /// the file, in order, then hands both pages what the file now reads, whichever shows, and each
    /// routes what changed in effect through the events a write sends. The first key that didn't go
    /// back, shadowed or refused, is returned and stops the rest, for the Shell to say on the status
    /// line. With none back, the page is left as it was.
    pub fn restore_device(
        &mut self,
        changes: &[(lib_core::configuration::ConfigKey, Option<String>)],
        cx: &mut Context<'_, Self>,
    ) -> crate::Result<()> {
        let done = RestoreSettings {
            changes: changes.to_vec(),
        }
        .run(&self.device);
        let restored = done.restored;
        let outcome = match done.refusal {
            Some((key, refusal)) => refused(refusal, key),
            None => Ok(()),
        };
        if restored > 0 {
            let snapshot = self.device.snapshot();
            self.pages.general.update(cx, |page, cx| {
                page.answer(cx, |presenter, router| {
                    presenter.reload(snapshot.clone(), router);
                });
            });
            self.pages.display.update(cx, |page, cx| {
                page.answer(cx, |presenter, router| presenter.reload(snapshot, router));
            });
        }
        outcome
    }

    /// The folder the Data folder picker picked, written by General's Presenter, the one place
    /// the Data folder is written, which answers how that went.
    pub fn set_data_folder(
        &mut self,
        folder: &Path,
        cx: &mut Context<'_, Self>,
    ) -> DataFolderOutcome {
        self.pages.general.update(cx, |page, cx| {
            page.answer(cx, |presenter, router| {
                presenter.set_data_folder(folder.to_path_buf(), router)
            })
        })
    }
}

/// Why a restore of `key` didn't go to the file, as the status line says it.
fn refused(
    refusal: lib_settings::DeviceRefusal,
    key: lib_core::configuration::ConfigKey,
) -> crate::Result<()> {
    use lib_settings::{DeviceRefusal, Error};
    let refusal = match refusal {
        DeviceRefusal::Shadowed { source } => {
            lib_shell::Error::ConfigurationShadowed { key, source }
        }
        DeviceRefusal::Refused(Error::NoFile) => lib_shell::Error::ConfigurationNoFile { key },
        DeviceRefusal::Refused(Error::WriteFailed | Error::BaseUnitRefused) => {
            lib_shell::Error::ConfigurationNotWritten { key }
        }
    };
    Err(refusal.into())
}

/// Every page's events re-emitted for `Root`, its changes repainting this View and its row clicks
/// handing it focus.
fn subscribe_pages(pages: &SettingsPages, cx: &mut Context<'_, SettingsView>) -> Vec<Subscription> {
    let signals = PageSignals::to(
        cx,
        |_view, event, cx| cx.emit(event.clone()),
        |view, cx| view.focus_page_from_click(cx),
    );
    pages
        .all()
        .flat_map(|page| page.subscribe(&signals, cx))
        .collect()
}

/// Settings as `Root` hosts it: a composite host, offering each key to its open page through the
/// same trait.
impl PageHandle for Entity<SettingsView> {
    fn module_key(&self, chord: &str, cx: &mut App) -> PageKey {
        self.update(cx, |view, cx| view.module_key(chord, cx))
    }

    /// On the open page.
    fn module_command(&self, command: &str, arguments: &[ArgumentValue], cx: &mut App) -> bool {
        self.update(cx, |view, cx| {
            let section = view.selected_section();
            view.module_command(section, command, arguments, cx)
        })
    }

    fn mode_key(&self, keystroke: &Keystroke, cx: &mut App) -> bool {
        self.update(cx, |view, cx| view.mode_key(keystroke, cx))
    }

    fn escape(&self, cx: &mut App) -> bool {
        self.update(cx, |view, cx| view.escape(cx))
    }

    /// The open page's, while no mode of the frame's is open: a mode the page entered edits it.
    fn text_field(&self, cx: &App) -> Option<TextFieldView> {
        let view = self.read(cx);
        if view.frame.mode().is_some() {
            return None;
        }
        view.focused_page().and_then(|page| page.text_field(cx))
    }

    fn text_edit(&self, edit: TextEdit, cx: &mut App) {
        self.update(cx, |view, cx| {
            if view.frame.mode().is_none()
                && let Some(page) = view.focused_page()
            {
                page.text_edit(edit, cx);
            }
        });
    }

    fn leftover_key(&self, keystroke: &Keystroke, cx: &mut App) -> bool {
        self.update(cx, |view, cx| view.leftover_key(keystroke, cx))
    }

    /// Entering resumes what showed when Settings was left, and re-entering goes home to the
    /// index; a reveal opens the page that owns the record; the focus is
    /// the View zone's. `Framed`'s Window Size is handed on to every page only as it changes
    /// ([`SettingsView::set_window_size`]), since `Root` frames its active page on every draw. A
    /// Ledger change reaches each page through its own subscription, so the frame has nothing to do
    /// on one.
    fn cue(&self, cue: PageCue, cx: &mut App) {
        self.update(cx, |view, cx| match cue {
            PageCue::Entered => view.on_enter(cx),
            PageCue::Reentered => view.go_home(cx),
            PageCue::Reveal(reveal) => view.reveal(reveal, cx),
            PageCue::Focused(focused) => view.set_zone_focused(focused),
            PageCue::Framed(window_size) => view.set_window_size(window_size, cx),
            PageCue::LedgerChanged => {}
        });
    }

    /// The frame's keys and `back` chord, then every page built.
    fn rebind(&self, keys: &KeyBindingConfig, cx: &mut App) {
        self.update(cx, |view, cx| view.rebind(keys, cx));
    }

    /// Every page built.
    fn display(&self, display: PageDisplay, cx: &mut App) {
        self.update(cx, |view, cx| {
            for page in view.pages.all() {
                page.display(display, cx);
            }
        });
    }

    /// The frame's keys, then every page built's.
    fn keys(&self, cx: &App) -> Vec<PageBinding> {
        let view = self.read(cx);
        let mut keys = PageBinding::all_of(view.frame.keymap());
        for page in view.pages.all() {
            keys.extend(page.keys(cx));
        }
        keys
    }

    fn page_status(&self, cx: &App) -> Option<PageStatus> {
        self.read(cx).page_status(cx)
    }

    fn help_group(&self, cx: &App) -> Option<HelpGroup> {
        self.read(cx).help_group(cx)
    }

    /// The frame laid out as any View is: its own body lays out each page by that page's
    /// [`PageHandle::layout`], so the default is its honest answer, not a stub.
    fn layout(&self) -> PageLayout {
        PageLayout::default()
    }

    fn view(&self) -> AnyView {
        self.clone().into()
    }

    /// Its own events (each page's re-emitted among them) and changes; its row clicks are its
    /// pages', which it follows itself.
    fn subscribe(&self, signals: &PageSignals, cx: &mut App) -> Vec<Subscription> {
        signals.follow(self, cx)
    }
}

/// The frame's clicks: the docked index rail's rows, the Medium index page's rows, the
/// breadcrumb and the picker, each as one input.
impl PresenterPage<SettingsFrameEvent> for SettingsView {
    fn send(&mut self, event: SettingsFrameEvent, cx: &mut Context<'_, Self>) {
        self.send_frame(event, cx);
    }
}

#[cfg(test)]
mod tests {
    use gpui::{AppContext as _, EntityId, TestAppContext};

    use lib_accounts::presenter::AccountsPagePresenter;
    use lib_categories::presenter::CategoriesPagePresenter;
    use lib_documents::presenter::DocumentTypesPagePresenter;
    use lib_institutions::presenter::InstitutionsPagePresenter;
    use lib_inventory::presenter::InventoryPagePresenter;
    use lib_payees::presenter::PayeesPagePresenter;
    use lib_settings::{
        AboutPresenter, BackupsPresenter, DisplayPresenter, GeneralPresenter, LedgerPresenter,
        LogsPresenter, SyncServerPresenter,
    };
    use lib_tags::presenter::TagsPagePresenter;
    use lib_units::presenter::UnitsPagePresenter;

    use super::*;

    /// `page::<P>()`'s Entity, and `P::PAGE`, for the Presenter whose page draws `page`. The match
    /// is exhaustive, so a new page fails to compile here until it is covered.
    fn typed(view: &SettingsView, page: SettingsPage, cx: &App) -> (EntityId, SettingsPage) {
        fn found<P: SettingsPageView>(view: &SettingsView, cx: &App) -> (EntityId, SettingsPage) {
            (view.page::<P>(cx).entity_id(), P::PAGE)
        }
        match page {
            SettingsPage::History => {
                unreachable!("{page:?} is not built, so the test asks for no Entity of it")
            }
            SettingsPage::AiAssistants => {
                found::<lib_assistant::presenter::AssistantsPagePresenter>(view, cx)
            }
            SettingsPage::PriceSources => {
                found::<lib_prices::presenter::PriceSourcesPagePresenter>(view, cx)
            }
            SettingsPage::General => found::<GeneralPresenter>(view, cx),
            SettingsPage::Ledger => found::<LedgerPresenter>(view, cx),
            SettingsPage::Display => found::<DisplayPresenter>(view, cx),
            SettingsPage::Units => found::<UnitsPagePresenter>(view, cx),
            SettingsPage::Institutions => found::<InstitutionsPagePresenter>(view, cx),
            SettingsPage::Accounts => found::<AccountsPagePresenter>(view, cx),
            SettingsPage::Categories => found::<CategoriesPagePresenter>(view, cx),
            SettingsPage::Tags => found::<TagsPagePresenter>(view, cx),
            SettingsPage::Payees => found::<PayeesPagePresenter>(view, cx),
            SettingsPage::Documents => found::<DocumentTypesPagePresenter>(view, cx),
            SettingsPage::Inventory => found::<InventoryPagePresenter>(view, cx),
            SettingsPage::Permissions => {
                found::<lib_assistant::presenter::PermissionsPagePresenter>(view, cx)
            }
            SettingsPage::SyncServer => found::<SyncServerPresenter>(view, cx),
            SettingsPage::Backups => found::<BackupsPresenter>(view, cx),
            SettingsPage::Logs => found::<LogsPresenter>(view, cx),
            SettingsPage::About => found::<AboutPresenter>(view, cx),
        }
    }

    #[gpui::test]
    fn page_returns_the_page_for_every_settings_page(cx: &mut TestAppContext) {
        crate::locale::init_for_tests();
        let today = lib_core::Date::ymd(2026, 10, 30);
        let (storage, _) = lib_database::LedgerPorts::new(
            lib_database::Stores::fake(lib_database::FakeStores::sample(today)).0,
        );
        let clock = lib_core::Clock::fixed(today);
        let announcer = cx.new(|_| Announcer::default());
        let view = cx.new(|cx| {
            SettingsView::new(
                DevicePorts::new(Rc::new(lib_settings::fake::InMemoryDeviceFile::default())),
                &DeviceSnapshot::default(),
                &KeyBindingConfig::default(),
                clock.clone(),
                crate::price_sources::DevicePriceSources {
                    sources: Rc::new(lib_prices_fetch::ConfPriceSourcesFile::default()),
                    tests: None,
                },
                cx,
            )
        });
        let price_sources = view.read_with(cx, |view, _| view.pages.price_sources.clone());
        let setup = SettingsSetup {
            units: crate::units::UnitsSetup::sample(&storage, &clock, price_sources),
            institutions: crate::institutions::InstitutionsSetup::sample(&storage),
            payees: crate::payees::PayeesSetup::sample(&storage, &clock),
            document_types: crate::document_types::DocumentTypesSetup::sample(&storage),
            accounts: crate::accounts::AccountsSetup::sample(&storage, &clock),
            categories: crate::categories::CategoriesSetup::sample(&storage, &clock),
            tags: crate::tags::TagsSetup::sample(&storage, &clock),
            inventory: crate::inventory::InventorySetup::sample(&storage),
            permissions: cx.update(|cx| {
                crate::assistant::PermissionsSetup::new(
                    storage.assistant_permissions(),
                    None,
                    crate::dialog_keys::LiveDialogKeys::new(lib_viper::dialog::DialogKeys::of(
                        &lib_shell::dialog_keymap(&KeyBindingConfig::default()),
                    )),
                    &KeyBindingConfig::default(),
                    cx,
                )
            }),
            ledger: storage.settings_ledger(),
        };
        view.update(cx, |view, cx| {
            for page in SettingsPage::ALL {
                assert_eq!(
                    view.can_show(page),
                    !page.needs_ledger(),
                    "with no Ledger open only the This device pages are built"
                );
            }
            view.open_ledger(&announcer, &KeyBindingConfig::default(), setup, cx);
        });

        view.read_with(cx, |view, cx| {
            for page in SettingsPage::ALL {
                let (entity, named) = typed(view, page, cx);
                assert_eq!(
                    named, page,
                    "the type drawing {page:?} names it as its page"
                );
                let shown = view
                    .pages
                    .get(page)
                    .expect("every page is built with a Ledger open")
                    .view()
                    .entity_id();
                let hosted: Vec<_> = view
                    .pages
                    .hosted(page, cx)
                    .iter()
                    .map(AnyView::entity_id)
                    .collect();
                assert!(
                    entity == shown || hosted.contains(&entity),
                    "page::<T>() for {page:?} is the page Settings shows, or one it hosts"
                );
            }
        });
    }
}
