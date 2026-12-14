//! The Settings frame's Presenter: whether the Settings index or a page shows, the index's cursor,
//! the Medium drill-down and its page picker. The pages themselves are drawn by their own
//! Presenters; the frame only chooses among them.
//!
//! Settings resumes what it was left on (#1947): coming back from another View (`g s`,
//! `:settings`, the rail item) shows the index or the page that showed when it was left, a page
//! with the keyboard in it ([`SettingsFrameEvent::Resumed`]), and a start on Settings shows the
//! restored page. The same three while Settings already shows go home, to the index with its
//! cursor on the page that showed ([`SettingsFrameEvent::Home`]). `enter`, a click, a command, the
//! picker, a Reveal or Back and Forward show a page, and `esc`, `h` and `left` on a page return to
//! the index.
//!
//! An arrival from another View that names its page (`:settings <page>`, a Reveal) is
//! [`SettingsFrameEvent::Arrive`]: it shows the page as `Resumed` then `OpenPage` would, but an
//! arrival is never a move, so the frame announces nothing. Only moves made while Settings shows
//! are announced.
//!
//! The frame owns the place in Settings ([`SettingsFramePresenter::place`]), and the index is a
//! Back/Forward place of its own (#1948). Each time a page opens or shows, and each time a page
//! gives way to the index (`esc`, `h`, `left`, the breadcrumb's **Settings**, going home), the
//! frame announces the [`SettingsPlace`] left, which the Shell's history keeps as a snapshot; Back
//! and Forward restore one ([`SettingsFrameEvent::Restore`]) (#1954). Moving the index's cursor
//! announces nothing: the history reads the cursor as it is when it next takes a snapshot.
//!
//! At Large and X-Large a click on the docked index while a page shows opens the clicked page and
//! keeps the keyboard on the docked index ([`SettingsFocus::Dock`], #1110): `j` and `k` then show
//! each page in turn, `enter`, `l` or `right` hand the page the keyboard, and `esc` returns to the
//! index. At Medium no index is docked, so there the page takes the keyboard.
//!
//! With no Ledger open the This Ledger pages stay on the index, drawn muted, and choosing one by a
//! key, a click or the picker is refused on the status line and leaves the frame as it was
//! (`docs/settings.md`); the palette lists their Commands Unavailable instead, so none runs. A This Ledger page is never the cursor then: a restore
//! or an arrival lands on the index on General, and a closing Ledger, or coming back to one with no Ledger open, returns
//! a This Ledger page to the index on General.

use lib_list_cursor::Step;
use lib_toast::Notice;
use lib_viper::keymap::{KeyBindingConfig, Keymap, MOVE_DOWN, MOVE_UP, SELECT};
use lib_viper::presenter::{PageMode, Presenter};
use lib_viper::view::{Hint, count};

use crate::keymap::{
    ENTER_PAGE, NEXT_PAGE, PICKER, PREVIOUS_PAGE, back_chord, settings_frame_keymap,
};
use crate::msg;
use crate::page::{ScopeFacts, ScopeGroup, SettingsPage, SettingsPlace};
use crate::protocols::SettingsRouter;

/// What the frame is told: its keys (from [`crate::keymap`]), its clicks, and what the Shell
/// tells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsFrameEvent {
    /// On the index, step its cursor; in the picker, step its highlight.
    Move(Step),
    /// `enter`: the page under the index's cursor, or the picker's chosen page.
    Select,
    /// `l`: the page under the index's cursor.
    EnterPage,
    /// `h` or `left`: from the page back to the index.
    FocusIndex,
    /// At Medium, on a page: the page before or after in index order.
    StepPage(Step),
    /// At Medium, on a page: open the page picker.
    OpenPicker,
    /// The Shell's `back` (`esc`): close the picker, else leave the page for the index.
    Back,
    /// A click on a docked index row, at Large and X-Large: that page opens, with the keyboard in
    /// it from the index, or left on the docked index from a page.
    ClickIndex(SettingsPage),
    /// A click on a row of the index on show: that page opens in the index's place.
    ClickIndexPage(SettingsPage),
    /// A click on the breadcrumb's **Settings**: back to the index, at every Window Size.
    ClickCrumb,
    /// A click on the Medium breadcrumb's caret: open or close the picker.
    ClickCaret,
    /// A click on a picker row: straight to that page.
    ClickPicker(SettingsPage),
    /// A click on a row of the page on show, which hands the page the keyboard.
    PageClicked,
    /// A command or hand-off (`settings units`, a Reveal) opens a page with the keyboard in it.
    OpenPage(SettingsPage),
    /// Back or Forward onto a place, without telling the Shell back: the index with its cursor on
    /// the place's page, or the page itself with the keyboard in it. The launch restore sends a
    /// page too, so a start on Settings shows the restored page.
    Restore(SettingsPlace),
    /// Settings has just become the destination from another View (`g s`, `:settings`, the rail
    /// item): whatever showed when it was left shows again, the index with its cursor where it was
    /// or the page with the keyboard in it, even one left with the keyboard on the docked index. A
    /// This Ledger page with no Ledger open gives way to the index on General.
    Resumed,
    /// A command or hand-off from another View (`:settings units`, a Reveal) names the page
    /// Settings lands on: what [`Self::Resumed`] then [`Self::OpenPage`] would do, except that an
    /// arrival is never a move, so nothing is announced. A This Ledger page with no Ledger open is
    /// refused as `OpenPage` refuses it, and Settings lands as `Resumed` would.
    Arrive(SettingsPage),
    /// `g s`, `:settings` or the rail item while Settings already shows: the index, with its
    /// cursor on the page that showed.
    Home,
    /// A Ledger opened, so the This Ledger pages can show.
    LedgerOpened,
    /// The Ledger closed, so the This Ledger pages can't: one showing gives way to the index,
    /// with the cursor on General.
    LedgerClosed,
    /// Whether Settings is drawn as the Medium drill-down, the index and each page taking the View
    /// in turn. Leaving it closes the picker, which only the drill-down draws.
    DrillDown(bool),
}

impl SettingsFrameEvent {
    /// Whether a key sends the event, so the frame may decline it to the page or the Shell.
    fn is_key(self) -> bool {
        matches!(
            self,
            Self::Move(_)
                | Self::Select
                | Self::EnterPage
                | Self::FocusIndex
                | Self::StepPage(_)
                | Self::OpenPicker
                | Self::Back
        )
    }
}

/// What Settings shows, at every Window Size, and so where the keyboard sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsFocus {
    /// The Settings index shows, and no page is open. Its cursor is the
    /// frame's selected page.
    #[default]
    Index,
    /// The selected page shows, with the keyboard in it.
    Page,
    /// The selected page shows, with the keyboard on the docked index beside it, at Large and
    /// X-Large after a docked row is clicked while a page shows: its row is drawn selected, and
    /// `j` and `k` show each page in turn.
    Dock,
}

/// What the Client hands the frame when it builds it, beside the `[keybindings]` its keys are
/// built from.
#[derive(Debug, Clone)]
pub struct SettingsFrameSetup {
    pub facts: ScopeFacts,
    pub ledger_open: bool,
}

/// One index row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexRow {
    pub page: SettingsPage,
    pub label: String,
    /// The line under the label on the index page.
    pub description: String,
    /// The page on show, drawn selected in the docked index, whether the keyboard is in the page or
    /// on the docked index. No row is while the index shows.
    pub selected: bool,
    /// The index's cursor while the index shows: highlighted on the index page, and tinted, not
    /// selected, in the docked index (DESKTOP-181).
    pub cursor: bool,
    /// A This Ledger page with no Ledger open: drawn dim, and refused when chosen.
    pub muted: bool,
}

/// One group of the index, with its rows in index order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexGroup {
    pub group: ScopeGroup,
    pub label: String,
    /// Its page count and whether it syncs, beside the heading on the Medium index page.
    pub scope_line: String,
    /// Where its settings live, under the heading on the Medium index page.
    pub description: String,
    pub rows: Vec<IndexRow>,
}

/// The page heading at every Window Size: **Settings** back to the index, then the page's name,
/// which carries the picker's caret at Medium only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Breadcrumb {
    pub settings: String,
    pub page: String,
    /// Draw the picker's caret after the page's name: the drill-down (Medium) only.
    pub caret: bool,
}

/// One picker row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickerRow {
    pub page: SettingsPage,
    pub label: String,
    /// The highlighted row, the one `enter` opens.
    pub chosen: bool,
    pub muted: bool,
}

/// One group of the picker: the pages matching the query, in index order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickerGroup {
    pub group: ScopeGroup,
    pub label: String,
    pub rows: Vec<PickerRow>,
}

/// The open page picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickerView {
    pub query: String,
    /// The groups with a page matching the query; empty when none matches.
    pub groups: Vec<PickerGroup>,
    pub chosen: Option<SettingsPage>,
}

/// The frame as the Client draws it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsFrameViewModel {
    /// The page on show, or the index's cursor while the index shows.
    pub selected: SettingsPage,
    pub focus: SettingsFocus,
    pub ledger_open: bool,
    pub drill_down: bool,
    /// The index shows, in the page's place, at every Window Size.
    pub index_page: bool,
    /// The heading beside the docked index: `Settings - Display`.
    pub heading: String,
    /// The heading on a page at every Window Size, `None` while the index shows.
    pub breadcrumb: Option<Breadcrumb>,
    /// The Medium index page's page count.
    pub index_count: String,
    pub groups: Vec<IndexGroup>,
    /// The page on show's scope note, right of its heading and on the status line.
    pub scope_note: String,
    pub picker: Option<PickerView>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Picker {
    query: String,
    /// The highlighted page; kept while it matches the query, else the first match is shown.
    chosen: SettingsPage,
}

impl Picker {
    fn matches(&self) -> Vec<SettingsPage> {
        let query = self.query.to_lowercase();
        SettingsPage::ALL
            .into_iter()
            .filter(|page| page.label().to_lowercase().contains(&query))
            .collect()
    }

    /// The highlighted page among the matches, `None` when nothing matches.
    fn chosen(&self) -> Option<SettingsPage> {
        lib_list_cursor::resolve(self.matches(), Some(self.chosen))
    }
}

/// The selected page and where the keyboard is, as an input finds them, for the frame to report
/// what the input changed.
#[derive(Debug, Clone, Copy)]
struct Held {
    selected: SettingsPage,
    focus: SettingsFocus,
}

impl Held {
    fn of(frame: &SettingsFramePresenter) -> Self {
        Self {
            selected: frame.selected,
            focus: frame.focus,
        }
    }

    /// The page with the keyboard in it, `None` while the keyboard is on the index, docked or not.
    fn keyboard(self) -> Option<SettingsPage> {
        (self.focus == SettingsFocus::Page).then_some(self.selected)
    }
}

/// The Settings frame's Presenter.
#[derive(Debug, Clone)]
pub struct SettingsFramePresenter {
    keymap: Keymap<SettingsFrameEvent>,
    /// The chord of the Shell's `back`, which the Shell keeps, for the legend.
    back_chord: String,
    facts: ScopeFacts,
    selected: SettingsPage,
    focus: SettingsFocus,
    ledger_open: bool,
    drill_down: bool,
    picker: Option<Picker>,
}

impl SettingsFramePresenter {
    /// The frame on the index, its cursor on General, docked rather than drilled down, its keys
    /// built from `config` as [`Self::rebind`] builds them later.
    pub fn new(setup: SettingsFrameSetup, config: &KeyBindingConfig) -> Self {
        Self {
            keymap: settings_frame_keymap(config),
            back_chord: back_chord(config),
            facts: setup.facts,
            selected: SettingsPage::default(),
            focus: SettingsFocus::default(),
            ledger_open: setup.ledger_open,
            drill_down: false,
            picker: None,
        }
    }

    pub fn keymap(&self) -> &Keymap<SettingsFrameEvent> {
        &self.keymap
    }

    /// The keymap and the chord of the Shell's `back` the legend shows, under `config`'s
    /// overrides, for a `[keybindings]` change.
    pub fn rebind(&mut self, config: &KeyBindingConfig) {
        self.keymap = settings_frame_keymap(config);
        self.back_chord = back_chord(config);
    }

    /// The page on show, or the index's cursor while the index shows: the last-visited page the
    /// Client remembers.
    pub fn selected(&self) -> SettingsPage {
        self.selected
    }

    /// Where Settings is, which the Shell's Back/Forward history reads as it takes a snapshot: the
    /// index with its cursor, or the page on show, the keyboard in it or on the docked index.
    pub fn place(&self) -> SettingsPlace {
        if self.focus == SettingsFocus::Index {
            SettingsPlace::Index(self.selected)
        } else {
            SettingsPlace::Page(self.selected)
        }
    }

    pub fn focus(&self) -> SettingsFocus {
        self.focus
    }

    /// Whether the picker is open, so the Client offers it every key.
    pub fn picker_open(&self) -> bool {
        self.picker.is_some()
    }

    /// The mode the frame is in for something of its own, as a page reports one: the open picker
    /// is a [`PageMode::Filter`], whose keys the Client offers the frame ahead of the Shell's.
    /// `None` while it is closed. The picker swallows what it gives no meaning to, so a Client
    /// offers it no typed text.
    pub fn mode(&self) -> Option<PageMode> {
        self.picker.is_some().then_some(PageMode::Filter)
    }

    /// Whether `page` can show: every This device page, and a This Ledger page only with a Ledger
    /// open. A page not built (History) never does.
    pub fn can_show(&self, page: SettingsPage) -> bool {
        SettingsPage::ALL.contains(&page) && (self.ledger_open || !page.needs_ledger())
    }

    /// Whether `back` has something to back out of: the picker, or a page on show, the keyboard in
    /// it or on the docked index.
    pub fn takes_back(&self) -> bool {
        self.picker.is_some() || self.focus != SettingsFocus::Index
    }

    /// The frame's status-line hints as things stand: the picker's while it is open, the index's
    /// while it has the keyboard, and what a page adds at Medium. A docked page adds none, its own
    /// hints being the page's. Each chord is read from the keymap, so a rebind shows.
    pub fn hints(&self) -> Vec<Hint> {
        if self.picker.is_some() {
            return vec![
                Hint::new(
                    self.keymap.hint_chords(&[MOVE_DOWN, MOVE_UP]),
                    msg::settings_hint_page(),
                ),
                Hint::new(self.keymap.hint_chord(SELECT), msg::settings_hint_open()),
                Hint::new(self.back_chord.clone(), msg::settings_hint_close()),
            ];
        }
        match self.focus {
            SettingsFocus::Index | SettingsFocus::Dock => self.index_hints(),
            SettingsFocus::Page if self.drill_down => vec![
                Hint::new(
                    self.keymap.hint_chords(&[PREVIOUS_PAGE, NEXT_PAGE]),
                    msg::settings_hint_pages(),
                ),
                Hint::new(self.keymap.hint_chord(PICKER), msg::settings_hint_picker()),
                self.back_hint(),
            ],
            SettingsFocus::Page => vec![self.back_hint()],
        }
    }

    /// What Settings resumes on: what it was left on, the picker closed since it is a mode of the
    /// moment it was opened in, and a This Ledger page that can't show now the index on General.
    fn resume(&mut self, router: &mut dyn SettingsRouter) {
        self.close_picker(router);
        if !self.can_show(self.selected) {
            self.selected = SettingsPage::General;
            self.focus = SettingsFocus::Index;
        } else if self.focus == SettingsFocus::Dock {
            self.focus = SettingsFocus::Page;
        }
    }

    /// `page`, or General when it can't show now (a This Ledger page with no Ledger open), for a
    /// restore that keeps the index's cursor.
    fn showable(&self, page: SettingsPage) -> SettingsPage {
        if self.can_show(page) {
            page
        } else {
            SettingsPage::General
        }
    }

    /// The `esc` that returns a page to the index.
    fn back_hint(&self) -> Hint {
        Hint::new(self.back_chord.clone(), msg::settings_hint_settings())
    }

    /// The frame's part of the `?` cheat sheet's Settings group: the index's keys, ahead of the
    /// page's own, and with a page showing the `esc` that returns to the index.
    pub fn help(&self) -> Vec<Hint> {
        let mut keys = self.index_hints();
        if self.focus == SettingsFocus::Page {
            keys.push(self.back_hint());
        }
        keys
    }

    /// The status line's legend for an open page: `page`'s own hints, then the frame's, minus any
    /// frame hint whose chord `page` binds to another action. A page with its own `esc` (a
    /// dropdown it has open to close) keeps it, and the frame's `esc settings` waits. Every Window
    /// Size applies it, Medium included, since the frame's `esc` is the way back only where the
    /// page has none.
    pub fn page_legend(&self, page: Vec<Hint>) -> Vec<Hint> {
        let mut legend = page;
        for hint in self.hints() {
            let shadowed = legend
                .iter()
                .any(|own| own.chord == hint.chord && own.action != hint.action);
            if !shadowed {
                legend.push(hint);
            }
        }
        legend
    }
}

/// The frame is a composite host, not a page: it has no Dialog of its own to hear back from, and
/// the Client offers each key to the open page ahead of it, so it implements [`Presenter`] alone
/// (ADR-0056).
impl Presenter for SettingsFramePresenter {
    type Event = SettingsFrameEvent;
    type ViewModel = SettingsFrameViewModel;
    type Router<'r> = dyn SettingsRouter + 'r;

    /// Handles `event`, then reports what it did to the selected page, the keyboard and the index,
    /// so the Client applies that to its pages and scrolls rather than working it out.
    fn handle(&mut self, event: SettingsFrameEvent, router: &mut Self::Router<'_>) {
        if !self.takes(&event) {
            return;
        }
        let before = Held::of(self);
        let opened = if self.picker.is_some() && event.is_key() {
            self.picker_key(event, router)
        } else {
            self.input(event, router)
        };
        self.report(before, opened, event, router);
    }

    fn view_model(&self) -> SettingsFrameViewModel {
        let settings = lib_locale::msg::nav_settings();
        let page_label = self.selected.label();
        SettingsFrameViewModel {
            selected: self.selected,
            focus: self.focus,
            ledger_open: self.ledger_open,
            drill_down: self.drill_down,
            index_page: self.focus == SettingsFocus::Index,
            heading: msg::settings_page_heading(&settings, &page_label),
            breadcrumb: (self.focus != SettingsFocus::Index).then_some(Breadcrumb {
                settings,
                page: page_label,
                caret: self.drill_down,
            }),
            index_count: msg::settings_index_count(count(SettingsPage::ALL.len())),
            groups: ScopeGroup::ALL
                .into_iter()
                .map(|group| IndexGroup {
                    group,
                    label: group.label(),
                    scope_line: group.scope_line(),
                    description: group.description(),
                    rows: group
                        .pages()
                        .map(|page| IndexRow {
                            page,
                            label: page.label(),
                            description: page.description(),
                            selected: page == self.selected && self.focus != SettingsFocus::Index,
                            cursor: page == self.selected && self.focus == SettingsFocus::Index,
                            muted: !self.can_show(page),
                        })
                        .collect(),
                })
                .collect(),
            scope_note: self.selected.scope_note(self.facts),
            picker: self.picker.as_ref().map(|picker| self.picker_view(picker)),
        }
    }

    /// Whether the frame takes `event` as things stand, so a key it declines goes on to the page
    /// or the Shell (the page's keys go first, so its `h` wins over [`SettingsFrameEvent::FocusIndex`]).
    /// The open picker takes every key. Anything but a key is always taken.
    fn takes(&self, event: &SettingsFrameEvent) -> bool {
        if !event.is_key() || self.picker.is_some() {
            return true;
        }
        // The keyboard is on the index on show, or on the docked index beside a page.
        let on_index = self.focus != SettingsFocus::Page;
        let medium_page = self.drill_down && !on_index;
        match event {
            SettingsFrameEvent::Move(step) => {
                on_index && matches!(step, Step::Next | Step::Prev | Step::First | Step::Last)
            }
            SettingsFrameEvent::Select | SettingsFrameEvent::EnterPage => on_index,
            SettingsFrameEvent::FocusIndex => self.focus != SettingsFocus::Index,
            SettingsFrameEvent::StepPage(_) | SettingsFrameEvent::OpenPicker => medium_page,
            SettingsFrameEvent::Back => self.takes_back(),
            _ => false,
        }
    }
}

impl SettingsFramePresenter {
    /// `event` with the picker closed. Whether it opened a page, the page on show included, which
    /// takes the keyboard afresh.
    fn input(&mut self, event: SettingsFrameEvent, router: &mut dyn SettingsRouter) -> bool {
        let mut opened = false;
        match event {
            SettingsFrameEvent::Move(step) => {
                let next =
                    lib_list_cursor::step(self.selected.index(), SettingsPage::ALL.len(), step);
                let page = SettingsPage::ALL[next];
                if self.focus == SettingsFocus::Dock {
                    self.show_docked(page, router);
                } else if self.allowed(page, router) {
                    self.selected = page;
                }
            }
            SettingsFrameEvent::Select | SettingsFrameEvent::EnterPage => {
                if self.focus == SettingsFocus::Dock {
                    self.focus = SettingsFocus::Page;
                } else {
                    opened = self.open_page(self.selected, router);
                }
            }
            SettingsFrameEvent::PageClicked => self.focus = SettingsFocus::Page,
            SettingsFrameEvent::FocusIndex
            | SettingsFrameEvent::Home
            | SettingsFrameEvent::Back
            | SettingsFrameEvent::ClickCrumb => self.show_index(router),
            SettingsFrameEvent::Resumed => self.resume(router),
            SettingsFrameEvent::Arrive(page) => opened = self.land(page, router),
            SettingsFrameEvent::StepPage(step) => {
                let next =
                    lib_list_cursor::step(self.selected.index(), SettingsPage::ALL.len(), step);
                opened = self.open_page(SettingsPage::ALL[next], router);
            }
            SettingsFrameEvent::OpenPicker => self.open_picker(router),
            SettingsFrameEvent::ClickIndex(page) if self.focus != SettingsFocus::Index => {
                self.show_docked(page, router);
            }
            // A click on a row of the index on show puts its cursor there first, as `j` and `k`
            // would, so the index Back returns to has its cursor on the page clicked.
            SettingsFrameEvent::ClickIndex(page) | SettingsFrameEvent::ClickIndexPage(page) => {
                if self.focus == SettingsFocus::Index && self.can_show(page) {
                    self.selected = page;
                }
                opened = self.open_page(page, router);
            }
            SettingsFrameEvent::OpenPage(page) => opened = self.open_page(page, router),
            SettingsFrameEvent::ClickCaret => {
                if self.picker.is_some() {
                    self.close_picker(router);
                } else {
                    self.open_picker(router);
                }
            }
            SettingsFrameEvent::ClickPicker(page) => opened = self.pick(page, router),
            SettingsFrameEvent::Restore(SettingsPlace::Page(page)) => {
                self.close_picker(router);
                if self.can_show(page) {
                    self.selected = page;
                    self.focus = SettingsFocus::Page;
                } else {
                    // A This Ledger page with no Ledger open lands as `resume` does: the index on
                    // General, its cursor there.
                    self.selected = SettingsPage::General;
                    self.focus = SettingsFocus::Index;
                }
            }
            SettingsFrameEvent::Restore(SettingsPlace::Index(page)) => {
                self.close_picker(router);
                self.selected = self.showable(page);
                self.focus = SettingsFocus::Index;
            }
            SettingsFrameEvent::LedgerOpened => self.ledger_open = true,
            SettingsFrameEvent::LedgerClosed => {
                self.ledger_open = false;
                if !self.can_show(self.selected) {
                    self.close_picker(router);
                    self.selected = SettingsPage::General;
                    self.focus = SettingsFocus::Index;
                }
            }
            SettingsFrameEvent::DrillDown(drill_down) => {
                self.drill_down = drill_down;
                if !drill_down {
                    self.close_picker(router);
                }
                // Medium docks no index, so the page on show takes the keyboard.
                if drill_down && self.focus == SettingsFocus::Dock {
                    self.focus = SettingsFocus::Page;
                }
            }
        }
        opened
    }

    /// Whether `page` may be chosen. With no Ledger open a This Ledger page is refused on the
    /// status line, and the frame stays as it was; a page not built is refused without a word.
    fn allowed(&self, page: SettingsPage, router: &mut dyn SettingsRouter) -> bool {
        if self.can_show(page) {
            return true;
        }
        // A page not built does nothing, whatever the Ledger: the Client shows where it will be.
        if !SettingsPage::ALL.contains(&page) {
            return false;
        }
        router.notify(Notice::Status(msg::settings_status_refused_no_ledger(
            ":open", ":new",
        )));
        false
    }

    /// Lands on `page` with the keyboard in it, closing the picker, which an arrival and a page
    /// opened by a key or a click share. A refused page runs [`Self::resume`] instead, so it lands
    /// as a return from another View would. Whether `page` now shows.
    fn land(&mut self, page: SettingsPage, router: &mut dyn SettingsRouter) -> bool {
        self.close_picker(router);
        if self.allowed(page, router) {
            self.selected = page;
            self.focus = SettingsFocus::Page;
            true
        } else {
            self.resume(router);
            false
        }
    }

    /// Shows `page` with the keyboard in it, a page with nothing to focus included, and announces
    /// the place left for the Shell's history. The page on show reopened, or given the keyboard
    /// from the docked index, is the same place, so no move. A refused page leaves the frame as it
    /// was. Whether `page` now shows.
    fn open_page(&mut self, page: SettingsPage, router: &mut dyn SettingsRouter) -> bool {
        if !self.allowed(page, router) {
            return false;
        }
        let left = self.place();
        self.land(page, router);
        self.announce(left, router);
        true
    }

    /// Shows the index, its cursor on the page that showed, and announces the page left for the
    /// Shell's history when a page gave way to it: the index is a place of its own. Going home
    /// with the picker open shows the index too, so a picker left open would swallow its keys.
    fn show_index(&mut self, router: &mut dyn SettingsRouter) {
        self.close_picker(router);
        let left = self.place();
        self.focus = SettingsFocus::Index;
        self.announce(left, router);
    }

    /// Shows `page` with the keyboard left on the docked index, announcing the page left for the
    /// Shell's history as any page shown does. A refused page leaves the frame as it was.
    fn show_docked(&mut self, page: SettingsPage, router: &mut dyn SettingsRouter) {
        if !self.allowed(page, router) {
            return;
        }
        let left = self.place();
        self.focus = SettingsFocus::Dock;
        self.selected = page;
        self.announce(left, router);
    }

    /// Announces a move for the Shell's history, carrying `left`, the place the person was on, when
    /// the place has changed since. The frame owns the place; the history keeps what it is told was
    /// left, and reads where Settings is now from [`Self::place`] (#1954).
    fn announce(&self, left: SettingsPlace, router: &mut dyn SettingsRouter) {
        if self.place() != left {
            router.moved(left);
        }
    }

    fn open_picker(&mut self, router: &mut dyn SettingsRouter) {
        self.picker = Some(Picker {
            query: String::new(),
            chosen: self.selected,
        });
        router.picker_opened();
    }

    fn close_picker(&mut self, router: &mut dyn SettingsRouter) {
        if self.picker.take().is_some() {
            router.picker_closed();
        }
    }

    /// Straight to `page` from the picker. A refused page leaves the picker open. Whether `page`
    /// now shows.
    fn pick(&mut self, page: SettingsPage, router: &mut dyn SettingsRouter) -> bool {
        if !self.allowed(page, router) {
            return false;
        }
        self.close_picker(router);
        self.open_page(page, router)
    }

    /// A key while the picker is open: the moves step its highlight through the matches, `enter`
    /// opens it, `back` closes it, and every other key is swallowed. Whether it opened a page.
    fn picker_key(&mut self, event: SettingsFrameEvent, router: &mut dyn SettingsRouter) -> bool {
        let Some(picker) = self.picker.as_mut() else {
            return false;
        };
        match event {
            SettingsFrameEvent::Move(step) => {
                let matches = picker.matches();
                if let Some(page) = lib_list_cursor::step_id(&matches, picker.chosen(), step) {
                    picker.chosen = page;
                }
                false
            }
            SettingsFrameEvent::Select => {
                picker.chosen().is_some_and(|page| self.pick(page, router))
            }
            SettingsFrameEvent::Back => {
                self.close_picker(router);
                false
            }
            _ => false,
        }
    }

    /// Tells the Client what the input that started at `before` did, once the frame has settled: a
    /// page newly selected (a restore keeps its scroll, so isn't), the keyboard leaving one page
    /// and entering another, or the same page when `opened` reopened it, and the index's row
    /// revealed when the index shows with its cursor newly placed.
    fn report(
        &self,
        before: Held,
        opened: bool,
        event: SettingsFrameEvent,
        router: &mut dyn SettingsRouter,
    ) {
        let now = Held::of(self);
        let reselected = now.selected != before.selected;
        if reselected && !matches!(event, SettingsFrameEvent::Restore(_)) {
            router.page_selected(now.selected);
        }
        if opened || now.keyboard() != before.keyboard() {
            if let Some(page) = before.keyboard() {
                router.keyboard_left(page);
            }
            if let Some(page) = now.keyboard() {
                router.keyboard_entered(page);
            }
        }
        let refocused = now.focus != before.focus;
        if now.focus == SettingsFocus::Index
            && (reselected
                || refocused
                || matches!(
                    event,
                    SettingsFrameEvent::Home | SettingsFrameEvent::Resumed
                ))
        {
            router.index_revealed(now.selected);
        }
    }

    fn picker_view(&self, picker: &Picker) -> PickerView {
        let matches = picker.matches();
        let chosen = picker.chosen();
        PickerView {
            query: picker.query.clone(),
            groups: ScopeGroup::ALL
                .into_iter()
                .map(|group| PickerGroup {
                    group,
                    label: group.label(),
                    rows: group
                        .pages()
                        .filter(|page| matches.contains(page))
                        .map(|page| PickerRow {
                            page,
                            label: page.label(),
                            chosen: Some(page) == chosen,
                            muted: !self.can_show(page),
                        })
                        .collect(),
                })
                .filter(|group| !group.rows.is_empty())
                .collect(),
            chosen,
        }
    }

    fn index_hints(&self) -> Vec<Hint> {
        vec![
            Hint::new(
                self.keymap.hint_chords(&[MOVE_DOWN, MOVE_UP]),
                msg::settings_hint_page(),
            ),
            Hint::new(
                self.keymap.hint_chords(&[ENTER_PAGE, SELECT]),
                msg::settings_hint_open(),
            ),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{RecordingRouter, Routed};

    use SettingsFrameEvent as E;

    fn locale() {
        lib_locale::init_with_layers("en-US", &[msg::LAYER]);
    }

    fn frame_on(config: &KeyBindingConfig, ledger_open: bool) -> SettingsFramePresenter {
        locale();
        SettingsFramePresenter::new(
            SettingsFrameSetup {
                facts: ScopeFacts { log_capacity: 500 },
                ledger_open,
            },
            config,
        )
    }

    fn frame() -> SettingsFramePresenter {
        frame_on(&KeyBindingConfig::default(), true)
    }

    fn no_ledger() -> SettingsFramePresenter {
        frame_on(&KeyBindingConfig::default(), false)
    }

    /// Sends each event in turn, as a Client would, offering keys only when the frame takes them.
    fn send(
        frame: &mut SettingsFramePresenter,
        events: impl IntoIterator<Item = SettingsFrameEvent>,
    ) -> RecordingRouter {
        let mut router = RecordingRouter::default();
        for event in events {
            frame.handle(event, &mut router);
        }
        router
    }

    fn medium(frame: &mut SettingsFramePresenter) {
        send(frame, [SettingsFrameEvent::DrillDown(true)]);
    }

    /// The pages whose index rows are drawn selected, and the one under the cursor.
    fn rows(frame: &SettingsFramePresenter) -> (Vec<SettingsPage>, Vec<SettingsPage>) {
        let model = frame.view_model();
        let rows: Vec<_> = model.groups.iter().flat_map(|g| g.rows.clone()).collect();
        (
            rows.iter()
                .filter(|row| row.selected)
                .map(|row| row.page)
                .collect(),
            rows.iter()
                .filter(|row| row.cursor)
                .map(|row| row.page)
                .collect(),
        )
    }

    #[test]
    fn opens_on_the_index_with_its_cursor_on_general() {
        let frame = frame();
        let model = frame.view_model();

        assert_eq!(model.selected, SettingsPage::General);
        assert_eq!(model.focus, SettingsFocus::Index);
        assert_eq!(model.heading, "Settings - General");
        assert_eq!(model.scope_note, "this device");
        assert!(
            model.index_page,
            "the index is the resting view, docked or not"
        );
        assert_eq!(model.picker, None);
    }

    #[test]
    fn moving_on_the_index_moves_its_cursor_and_announces_nothing() {
        let mut frame = frame();

        let router = send(&mut frame, [E::Move(Step::Next), E::Move(Step::Next)]);

        assert_eq!(frame.selected(), SettingsPage::AiAssistants);
        assert!(router.moves().is_empty(), "moving the cursor is no move");
        assert_eq!(
            frame.focus(),
            SettingsFocus::Index,
            "the index keeps the keyboard"
        );
        assert!(frame.view_model().index_page);
        assert_eq!(
            rows(&frame),
            (vec![], vec![SettingsPage::AiAssistants]),
            "no row is selected while the index shows; the cursor's is tinted"
        );
    }

    #[test]
    fn opening_the_page_under_the_cursor_selects_its_row_and_announces_it() {
        let mut frame = frame();

        let router = send(&mut frame, [E::Move(Step::Next), E::Select]);

        assert_eq!(frame.focus(), SettingsFocus::Page);
        assert!(!frame.view_model().index_page);
        assert_eq!(
            router.moves(),
            [SettingsPlace::Index(SettingsPage::Display)],
            "the place left, the cursor where it was moved to"
        );
        assert_eq!(rows(&frame), (vec![SettingsPage::Display], vec![]));

        let router = send(&mut frame, [E::Back, E::EnterPage]);
        assert_eq!(
            router.moves(),
            [
                SettingsPlace::Page(SettingsPage::Display),
                SettingsPlace::Index(SettingsPage::Display)
            ],
            "the page and the index it gave way to are a place each"
        );
    }

    #[test]
    fn first_and_last_reach_either_end_and_movement_stops_there() {
        let mut frame = frame();

        let router = send(&mut frame, [E::Move(Step::Prev)]);
        assert_eq!(frame.selected(), SettingsPage::General);
        assert!(router.moves().is_empty(), "no change, no announcement");

        send(&mut frame, [E::Move(Step::Last), E::Move(Step::Next)]);
        assert_eq!(frame.selected(), SettingsPage::Backups);

        send(&mut frame, [E::Move(Step::First)]);
        assert_eq!(frame.selected(), SettingsPage::General);
    }

    #[test]
    fn a_click_on_either_index_opens_the_page() {
        for click in [E::ClickIndex, E::ClickIndexPage] {
            let mut frame = frame();

            let router = send(&mut frame, [click(SettingsPage::Payees)]);

            assert_eq!(frame.selected(), SettingsPage::Payees);
            assert_eq!(frame.focus(), SettingsFocus::Page);
            assert!(!frame.view_model().index_page);
            assert_eq!(
                router.moves(),
                [SettingsPlace::Index(SettingsPage::Payees)],
                "the click put the index's cursor on the row first"
            );
        }
    }

    #[test]
    fn a_command_from_the_index_announces_the_index_with_its_cursor_where_it_was_moved() {
        let mut frame = frame();
        send(&mut frame, [E::Move(Step::Last)]);

        let router = send(&mut frame, [E::OpenPage(SettingsPage::Tags)]);

        assert_eq!(
            router.moves(),
            [SettingsPlace::Index(SettingsPage::Backups)]
        );
        assert_eq!(frame.place(), SettingsPlace::Page(SettingsPage::Tags));
    }

    #[test]
    fn reopening_the_page_on_show_is_no_move() {
        let mut frame = frame();
        send(&mut frame, [E::OpenPage(SettingsPage::Tags)]);

        let router = send(&mut frame, [E::OpenPage(SettingsPage::Tags)]);

        assert!(router.moves().is_empty());
    }

    /// The frame with Tags open, then Payees clicked in the docked index.
    fn docked_on_payees() -> SettingsFramePresenter {
        let mut frame = frame();
        send(
            &mut frame,
            [
                E::OpenPage(SettingsPage::Tags),
                E::ClickIndex(SettingsPage::Payees),
            ],
        );
        frame
    }

    #[test]
    fn opening_a_page_not_built_does_nothing_even_with_a_ledger_open() {
        let mut frame = frame();
        let before = frame.selected();

        let router = send(&mut frame, [E::OpenPage(SettingsPage::History)]);

        assert_eq!(frame.selected(), before);
        assert_eq!(frame.focus(), SettingsFocus::Index);
        assert!(router.moves().is_empty());
        assert!(router.statuses().is_empty());
    }

    #[test]
    fn a_docked_click_while_a_page_shows_keeps_the_keyboard_on_the_docked_index() {
        let mut frame = frame();
        send(&mut frame, [E::OpenPage(SettingsPage::Tags)]);

        let router = send(&mut frame, [E::ClickIndex(SettingsPage::Payees)]);

        assert_eq!(frame.selected(), SettingsPage::Payees);
        assert_eq!(frame.focus(), SettingsFocus::Dock);
        assert!(!frame.view_model().index_page, "the page shows");
        assert_eq!(
            rows(&frame),
            (vec![SettingsPage::Payees], vec![]),
            "the docked row is drawn selected, not tinted"
        );
        assert_eq!(router.moves(), [SettingsPlace::Page(SettingsPage::Tags)]);
        assert_eq!(
            frame.hints(),
            frame.index_hints(),
            "the docked index's keys, not the page's"
        );
    }

    #[test]
    fn on_the_docked_index_j_and_k_show_each_page_in_turn() {
        let mut frame = docked_on_payees();

        let router = send(&mut frame, [E::Move(Step::Next), E::Move(Step::Next)]);

        assert_eq!(frame.selected(), SettingsPage::Inventory);
        assert_eq!(frame.focus(), SettingsFocus::Dock);
        assert!(!frame.view_model().index_page);
        assert_eq!(rows(&frame), (vec![SettingsPage::Inventory], vec![]));
        assert_eq!(
            router.moves(),
            [
                SettingsPlace::Page(SettingsPage::Payees),
                SettingsPlace::Page(SettingsPage::Documents)
            ],
            "each page shown is a history entry, announcing the page left"
        );

        let router = send(&mut frame, [E::Move(Step::Prev)]);
        assert_eq!(frame.selected(), SettingsPage::Documents);
        assert_eq!(
            router.moves(),
            [SettingsPlace::Page(SettingsPage::Inventory)]
        );
    }

    #[test]
    fn on_the_docked_index_enter_or_l_moves_the_keyboard_into_the_page() {
        for into in [E::Select, E::EnterPage, E::PageClicked] {
            let mut frame = docked_on_payees();

            let router = send(&mut frame, [into]);

            assert_eq!(frame.focus(), SettingsFocus::Page, "{into:?}");
            assert_eq!(frame.selected(), SettingsPage::Payees);
            assert!(router.shell().is_empty(), "the page already shows");
            assert!(
                !frame.takes(&E::Move(Step::Next)),
                "{into:?}: the page has its keys"
            );
        }
    }

    #[test]
    fn on_the_docked_index_esc_h_and_left_return_to_the_index() {
        for leave in [E::Back, E::FocusIndex] {
            let mut frame = docked_on_payees();
            assert!(frame.takes_back());
            assert!(frame.takes(&leave));

            let router = send(&mut frame, [leave]);

            assert_eq!(frame.focus(), SettingsFocus::Index, "{leave:?}");
            assert!(frame.view_model().index_page);
            assert_eq!(
                rows(&frame),
                (vec![], vec![SettingsPage::Payees]),
                "the cursor stays"
            );
            assert_eq!(
                router.shell(),
                [Routed::Moved(SettingsPlace::Page(SettingsPage::Payees))],
                "the index is a place of its own, announcing the page left"
            );
        }
    }

    #[test]
    fn the_docked_index_takes_the_index_s_keys_and_not_medium_s() {
        let frame = docked_on_payees();

        for key in [
            E::Move(Step::Next),
            E::Move(Step::Last),
            E::Select,
            E::EnterPage,
            E::FocusIndex,
            E::Back,
        ] {
            assert!(frame.takes(&key), "{key:?}");
        }
        for key in [
            E::Move(Step::HalfPageDown),
            E::StepPage(Step::Next),
            E::OpenPicker,
        ] {
            assert!(!frame.takes(&key), "{key:?}");
        }
    }

    #[test]
    fn a_docked_click_on_the_page_on_show_hands_the_keyboard_to_the_docked_index() {
        let mut frame = frame();
        send(&mut frame, [E::OpenPage(SettingsPage::Tags)]);

        let router = send(&mut frame, [E::ClickIndex(SettingsPage::Tags)]);

        assert_eq!(frame.focus(), SettingsFocus::Dock);
        assert!(router.shell().is_empty(), "the page already shows");
    }

    #[test]
    fn with_no_ledger_a_docked_step_onto_a_this_ledger_page_is_refused_and_stays() {
        let mut frame = no_ledger();
        send(
            &mut frame,
            [
                E::OpenPage(SettingsPage::Logs),
                E::ClickIndex(SettingsPage::About),
            ],
        );
        assert_eq!(frame.focus(), SettingsFocus::Dock);

        let router = send(
            &mut frame,
            [E::Move(Step::Next), E::ClickIndex(SettingsPage::Units)],
        );

        assert_eq!(frame.selected(), SettingsPage::About);
        assert_eq!(frame.focus(), SettingsFocus::Dock);
        assert!(router.moves().is_empty());
        assert_eq!(router.statuses().len(), 2);
    }

    #[test]
    fn a_closing_ledger_returns_a_docked_this_ledger_page_to_the_index_on_general() {
        let mut frame = docked_on_payees();

        send(&mut frame, [E::LedgerClosed]);

        assert_eq!(frame.selected(), SettingsPage::General);
        assert_eq!(frame.focus(), SettingsFocus::Index);
    }

    #[test]
    fn resizing_to_medium_hands_a_docked_page_the_keyboard() {
        let mut frame = docked_on_payees();

        medium(&mut frame);

        assert_eq!(
            frame.focus(),
            SettingsFocus::Page,
            "Medium docks no index, so the page keeps showing with the keyboard"
        );
        assert_eq!(frame.selected(), SettingsPage::Payees);
        assert!(frame.view_model().breadcrumb.is_some());
    }

    #[test]
    fn with_no_ledger_the_this_ledger_pages_are_muted_and_never_show() {
        let mut frame = no_ledger();
        let model = frame.view_model();
        for row in model.groups.iter().flat_map(|group| group.rows.iter()) {
            assert_eq!(row.muted, row.page.needs_ledger(), "{:?}", row.page);
        }

        let router = send(
            &mut frame,
            [
                E::Move(Step::Last),
                E::ClickIndex(SettingsPage::Units),
                E::OpenPage(SettingsPage::Payees),
                E::Restore(SettingsPlace::Page(SettingsPage::Ledger)),
            ],
        );

        assert_eq!(frame.selected(), SettingsPage::General);
        assert!(router.moves().is_empty());
        assert_eq!(
            router.statuses(),
            vec!["No Ledger open: :open or :new first".to_string(); 3],
            "each way onto a This Ledger page is refused; a restore falls back quietly"
        );
    }

    #[test]
    fn stepping_from_the_last_this_device_page_with_no_ledger_is_refused_and_stays() {
        let mut frame = no_ledger();
        send(&mut frame, [E::Move(Step::Next); 5]);
        assert_eq!(frame.selected(), SettingsPage::About);

        let router = send(&mut frame, [E::Move(Step::Next)]);

        assert_eq!(frame.selected(), SettingsPage::About);
        assert_eq!(frame.focus(), SettingsFocus::Index);
        assert_eq!(router.statuses().len(), 1);
    }

    #[test]
    fn a_ledger_opening_and_closing_shows_and_hides_the_this_ledger_pages() {
        let mut frame = no_ledger();

        send(
            &mut frame,
            [E::LedgerOpened, E::ClickIndex(SettingsPage::Units)],
        );
        assert_eq!(frame.selected(), SettingsPage::Units);
        assert!(
            frame
                .view_model()
                .groups
                .iter()
                .flat_map(|g| g.rows.iter())
                .all(|row| !row.muted)
        );

        let router = send(&mut frame, [E::LedgerClosed]);
        assert_eq!(
            frame.selected(),
            SettingsPage::General,
            "a This Ledger page on show gives way to the index on General"
        );
        assert_eq!(frame.focus(), SettingsFocus::Index);
        assert!(frame.view_model().index_page);
        assert!(router.moves().is_empty());
    }

    #[test]
    fn a_closing_ledger_leaves_a_this_device_page_on_show() {
        let mut frame = frame();
        send(&mut frame, [E::OpenPage(SettingsPage::Display)]);

        send(&mut frame, [E::LedgerClosed]);

        assert_eq!(frame.selected(), SettingsPage::Display);
        assert_eq!(frame.focus(), SettingsFocus::Page);
    }

    #[test]
    fn a_closing_ledger_moves_an_index_cursor_on_a_this_ledger_page_to_general() {
        let mut frame = frame();
        send(&mut frame, [E::Move(Step::Last)]);

        send(&mut frame, [E::LedgerClosed]);

        assert_eq!(frame.selected(), SettingsPage::General);
        assert_eq!(frame.focus(), SettingsFocus::Index);
    }

    #[test]
    fn enter_or_l_moves_the_keyboard_into_the_page_and_h_or_back_returns_it() {
        let mut frame = frame();

        send(&mut frame, [E::Select]);
        assert_eq!(frame.focus(), SettingsFocus::Page);
        send(&mut frame, [E::FocusIndex]);
        assert_eq!(frame.focus(), SettingsFocus::Index);
        send(&mut frame, [E::EnterPage]);
        assert_eq!(frame.focus(), SettingsFocus::Page);
        assert!(frame.takes_back());
        send(&mut frame, [E::Back]);
        assert_eq!(frame.focus(), SettingsFocus::Index);
        assert!(!frame.takes_back(), "back on the index is the Shell's");
    }

    #[test]
    fn the_frame_declines_the_keys_that_belong_to_where_the_focus_is_not() {
        let mut frame = frame();
        assert!(frame.takes(&E::Move(Step::Next)));
        assert!(!frame.takes(&E::FocusIndex));
        assert!(
            !frame.takes(&E::OpenPicker),
            "only a Medium page has the picker"
        );
        assert!(!frame.takes(&E::Move(Step::HalfPageDown)));

        send(&mut frame, [E::EnterPage]);
        assert!(
            !frame.takes(&E::Move(Step::Next)),
            "the page scrolls or moves its rows"
        );
        assert!(!frame.takes(&E::Select), "enter on a page is the page's");
        assert!(frame.takes(&E::FocusIndex));
        assert!(frame.takes(&E::ClickIndex(SettingsPage::Display)));
    }

    #[test]
    fn a_page_with_nothing_to_focus_opens_like_any_other() {
        let mut frame = frame();
        send(&mut frame, [E::Move(Step::Next); 5]);
        assert_eq!(frame.selected(), SettingsPage::About);

        send(&mut frame, [E::EnterPage]);

        assert_eq!(
            frame.focus(),
            SettingsFocus::Page,
            "with the index the resting view, About shows only when opened"
        );
        assert!(!frame.view_model().index_page);
    }

    #[test]
    fn esc_h_and_left_return_a_page_to_the_index_at_every_window_size() {
        for drill_down in [false, true] {
            for leave in [E::Back, E::FocusIndex] {
                let mut frame = frame();
                send(&mut frame, [E::DrillDown(drill_down)]);
                send(&mut frame, [E::OpenPage(SettingsPage::Tags)]);

                let router = send(&mut frame, [leave]);

                let model = frame.view_model();
                assert!(model.index_page, "{leave:?} at drill-down {drill_down}");
                assert_eq!(model.selected, SettingsPage::Tags, "the cursor stays");
                assert_eq!(
                    router.shell(),
                    [Routed::Moved(SettingsPlace::Page(SettingsPage::Tags))],
                    "the index is a place of its own, and the move announces the page left"
                );
            }
        }
    }

    #[test]
    fn going_home_on_settings_lands_on_the_index_with_its_cursor_on_the_page_that_showed() {
        let mut frame = frame();
        send(&mut frame, [E::Move(Step::Next), E::Select]);
        assert_eq!(frame.focus(), SettingsFocus::Page);

        let router = send(&mut frame, [E::Home]);

        assert_eq!(frame.focus(), SettingsFocus::Index);
        assert!(frame.view_model().index_page);
        assert_eq!(frame.selected(), SettingsPage::Display, "the cursor stays");
        assert_eq!(
            router.shell(),
            [Routed::Moved(SettingsPlace::Page(SettingsPage::Display))]
        );

        let router = send(&mut frame, [E::Home]);
        assert!(
            router.shell().is_empty(),
            "going home on the index is no move"
        );
    }

    #[test]
    fn coming_back_from_another_view_resumes_the_page_with_the_keyboard_in_it() {
        let mut frame = frame();
        send(&mut frame, [E::OpenPage(SettingsPage::Tags)]);

        let router = send(&mut frame, [E::Resumed]);

        assert_eq!(frame.selected(), SettingsPage::Tags);
        assert_eq!(frame.focus(), SettingsFocus::Page);
        assert!(router.shell().is_empty());
        assert!(
            router.keyboard().is_empty(),
            "the page kept the keyboard and is not reselected, so it keeps its scroll"
        );
    }

    #[test]
    fn an_arrival_on_a_page_shows_it_with_the_keyboard_in_it_and_announces_nothing() {
        let mut frame = frame();

        let router = send(&mut frame, [E::Arrive(SettingsPage::Tags)]);

        assert_eq!(frame.selected(), SettingsPage::Tags);
        assert_eq!(frame.focus(), SettingsFocus::Page);
        assert!(router.moves().is_empty());
        assert!(
            router
                .keyboard()
                .contains(&KeyboardEntered(SettingsPage::Tags))
        );
    }

    #[test]
    fn an_arrival_closes_the_picker() {
        let mut frame = frame();
        send(&mut frame, [E::OpenPage(SettingsPage::Tags), E::OpenPicker]);

        send(&mut frame, [E::Arrive(SettingsPage::Display)]);

        assert!(!frame.picker_open());
        assert_eq!(frame.selected(), SettingsPage::Display);
    }

    #[test]
    fn an_arrival_on_a_this_ledger_page_with_no_ledger_is_refused_and_lands_as_resumed_would() {
        let mut frame = no_ledger();

        let router = send(&mut frame, [E::Arrive(SettingsPage::Units)]);

        assert_eq!(frame.selected(), SettingsPage::General);
        assert_eq!(frame.focus(), SettingsFocus::Index);
        assert!(router.moves().is_empty());
        assert_eq!(router.statuses().len(), 1);
    }

    #[test]
    fn coming_back_from_another_view_resumes_the_index_with_its_cursor_where_it_was() {
        let mut frame = frame();
        send(&mut frame, [E::Move(Step::Next)]);

        let router = send(&mut frame, [E::Resumed]);

        assert_eq!(frame.selected(), SettingsPage::Display);
        assert_eq!(frame.focus(), SettingsFocus::Index);
        assert_eq!(router.keyboard(), [IndexRevealed(SettingsPage::Display)]);
    }

    #[test]
    fn coming_back_to_a_page_left_with_the_keyboard_on_the_docked_index_puts_it_in_the_page() {
        let mut frame = docked_on_payees();

        let router = send(&mut frame, [E::Resumed]);

        assert_eq!(frame.selected(), SettingsPage::Payees);
        assert_eq!(frame.focus(), SettingsFocus::Page);
        assert_eq!(router.keyboard(), [KeyboardEntered(SettingsPage::Payees)]);
    }

    #[test]
    fn a_start_on_settings_resumes_the_restored_page_with_the_keyboard_in_it() {
        let mut frame = frame();

        let router = send(
            &mut frame,
            [
                E::Restore(SettingsPlace::Page(SettingsPage::Units)),
                E::Resumed,
            ],
        );

        assert_eq!(frame.selected(), SettingsPage::Units);
        assert_eq!(frame.focus(), SettingsFocus::Page);
        assert!(router.shell().is_empty());
    }

    #[test]
    fn a_row_click_on_the_page_hands_it_the_keyboard() {
        let mut frame = frame();

        send(&mut frame, [E::PageClicked]);

        assert_eq!(frame.focus(), SettingsFocus::Page);
    }

    #[test]
    fn a_command_opens_its_page_with_the_keyboard_in_it_and_going_home_lands_on_the_index() {
        let mut frame = frame();

        let router = send(&mut frame, [E::OpenPage(SettingsPage::Tags)]);
        assert_eq!(frame.selected(), SettingsPage::Tags);
        assert_eq!(frame.focus(), SettingsFocus::Page);
        assert_eq!(
            router.moves(),
            [SettingsPlace::Index(SettingsPage::General)]
        );

        send(&mut frame, [E::Home]);
        assert_eq!(frame.focus(), SettingsFocus::Index);
        assert_eq!(
            frame.selected(),
            SettingsPage::Tags,
            "the last-visited page stays"
        );
    }

    #[test]
    fn back_and_forward_show_the_restored_page_itself_without_announcing_it() {
        for drill_down in [false, true] {
            let mut frame = frame();
            send(&mut frame, [E::DrillDown(drill_down)]);

            let router = send(
                &mut frame,
                [E::Restore(SettingsPlace::Page(SettingsPage::Inventory))],
            );

            assert_eq!(frame.selected(), SettingsPage::Inventory);
            assert_eq!(
                frame.focus(),
                SettingsFocus::Page,
                "the page, not the index"
            );
            assert!(!frame.view_model().index_page);
            assert!(
                router.shell().is_empty(),
                "the Shell restored it, so nothing goes back"
            );
        }
    }

    #[test]
    fn with_no_ledger_a_restored_this_ledger_page_shows_the_index_on_general() {
        let mut frame = no_ledger();

        let router = send(
            &mut frame,
            [E::Restore(SettingsPlace::Page(SettingsPage::Payees))],
        );

        assert_eq!(frame.selected(), SettingsPage::General);
        assert_eq!(frame.focus(), SettingsFocus::Index);
        assert!(router.shell().is_empty(), "a restore falls back quietly");
    }

    #[test]
    fn with_no_ledger_a_restored_this_ledger_page_lands_as_a_return_from_another_view_does() {
        let mut restored = no_ledger();
        let mut resumed = no_ledger();
        send(
            &mut resumed,
            [E::Restore(SettingsPlace::Page(SettingsPage::Units))],
        );

        let arrived = send(&mut no_ledger(), [E::Arrive(SettingsPage::Units)]);
        let resumed_router = send(&mut resumed, [E::Resumed]);
        let restored_router = send(
            &mut restored,
            [E::Restore(SettingsPlace::Page(SettingsPage::Units))],
        );

        assert_eq!(restored.selected(), SettingsPage::General);
        assert_eq!(restored.focus(), SettingsFocus::Index);
        assert_eq!(restored.place(), resumed.place());
        assert!(restored_router.shell().is_empty());
        assert!(resumed_router.shell().is_empty());
        assert_eq!(arrived.statuses().len(), 1);
    }

    #[test]
    fn resizing_keeps_whatever_shows() {
        let mut frame = frame();
        send(&mut frame, [E::OpenPage(SettingsPage::Tags)]);
        medium(&mut frame);
        assert_eq!(frame.focus(), SettingsFocus::Page);
        send(&mut frame, [E::DrillDown(false)]);
        assert_eq!(frame.focus(), SettingsFocus::Page);

        send(&mut frame, [E::Back, E::DrillDown(true)]);
        assert!(frame.view_model().index_page);
        send(&mut frame, [E::DrillDown(false)]);
        assert!(frame.view_model().index_page);
    }

    #[test]
    fn at_large_a_page_carries_the_breadcrumb_without_the_caret() {
        let mut frame = frame();
        assert_eq!(frame.view_model().breadcrumb, None, "the index on show");

        send(&mut frame, [E::ClickIndexPage(SettingsPage::Display)]);
        let crumb = frame.view_model().breadcrumb.expect("a page shows");
        assert_eq!(crumb.page, "Display");
        assert!(!crumb.caret);

        send(&mut frame, [E::ClickCrumb]);
        let model = frame.view_model();
        assert!(model.index_page);
        assert_eq!(model.selected, SettingsPage::Display);
    }

    #[test]
    fn at_medium_the_index_is_a_page_and_a_page_carries_the_breadcrumb() {
        let mut frame = frame();
        medium(&mut frame);

        let model = frame.view_model();
        assert!(model.index_page);
        assert_eq!(model.breadcrumb, None);
        assert_eq!(model.index_count, "18 pages");
        assert_eq!(model.groups[0].scope_line, "6 pages");

        send(&mut frame, [E::ClickIndexPage(SettingsPage::Display)]);
        let model = frame.view_model();
        assert!(!model.index_page);
        assert_eq!(
            model.breadcrumb,
            Some(Breadcrumb {
                settings: "Settings".to_string(),
                page: "Display".to_string(),
                caret: true,
            })
        );

        send(&mut frame, [E::ClickCrumb]);
        assert!(frame.view_model().index_page);
        assert_eq!(
            frame.selected(),
            SettingsPage::Display,
            "the page stays selected"
        );
    }

    #[test]
    fn at_medium_the_brackets_step_through_the_pages_into_each() {
        let mut frame = frame();
        medium(&mut frame);
        send(&mut frame, [E::Select]);

        let router = send(
            &mut frame,
            [E::StepPage(Step::Next), E::StepPage(Step::Next)],
        );
        assert_eq!(frame.selected(), SettingsPage::AiAssistants);
        assert_eq!(frame.focus(), SettingsFocus::Page);
        assert_eq!(
            router.moves(),
            [
                SettingsPlace::Page(SettingsPage::General),
                SettingsPlace::Page(SettingsPage::Display)
            ]
        );

        send(&mut frame, [E::StepPage(Step::Prev)]);
        assert_eq!(frame.selected(), SettingsPage::Display);
    }

    #[test]
    fn the_picker_opens_on_the_page_on_show_and_moves_and_opens_the_chosen_page() {
        let mut frame = frame();
        medium(&mut frame);
        send(&mut frame, [E::Select]);

        assert_eq!(
            frame.mode(),
            None,
            "a page on show is in no mode of the frame's"
        );
        let router = send(&mut frame, [E::OpenPicker]);
        assert_eq!(router.shell(), [Routed::PickerOpened]);
        assert_eq!(
            frame.mode(),
            Some(PageMode::Filter),
            "the open picker is a Filter mode"
        );
        let picker = frame.view_model().picker.expect("the picker is open");
        assert_eq!(picker.chosen, Some(SettingsPage::General));
        assert_eq!(picker.groups.len(), 2, "both groups, in index order");
        assert!(
            frame.takes(&E::FocusIndex),
            "the open picker takes every key"
        );

        send(
            &mut frame,
            [E::Move(Step::Next), E::Move(Step::Next), E::FocusIndex],
        );
        assert_eq!(
            frame.view_model().picker.and_then(|picker| picker.chosen),
            Some(SettingsPage::AiAssistants),
            "h is swallowed"
        );

        let router = send(&mut frame, [E::Select]);
        assert_eq!(frame.selected(), SettingsPage::AiAssistants);
        assert_eq!(frame.focus(), SettingsFocus::Page);
        assert!(!frame.picker_open());
        assert_eq!(frame.mode(), None, "closing the picker leaves its mode");
        assert_eq!(
            router.shell(),
            [
                Routed::PickerClosed,
                Routed::Moved(SettingsPlace::Page(SettingsPage::General))
            ]
        );
    }

    #[test]
    fn with_no_ledger_a_this_ledger_page_in_the_picker_is_refused_and_the_picker_stays() {
        let mut frame = no_ledger();
        medium(&mut frame);
        send(&mut frame, [E::Select, E::OpenPicker]);
        send(&mut frame, [E::Move(Step::Last)]);

        let router = send(&mut frame, [E::Select]);

        assert!(frame.picker_open());
        assert_eq!(frame.selected(), SettingsPage::General);
        assert_eq!(router.statuses().len(), 1);
        let picker = frame.view_model().picker.expect("the picker is open");
        assert!(picker.groups[1].rows.iter().all(|row| row.muted));
    }

    #[test]
    fn back_closes_the_picker_and_leaves_the_page_and_the_caret_toggles_it() {
        let mut frame = frame();
        medium(&mut frame);
        send(&mut frame, [E::Select, E::OpenPicker]);

        let router = send(&mut frame, [E::Back]);
        assert!(!frame.picker_open());
        assert_eq!(
            frame.focus(),
            SettingsFocus::Page,
            "the page keeps the keyboard"
        );
        assert_eq!(router.shell(), [Routed::PickerClosed]);

        send(&mut frame, [E::ClickCaret]);
        assert!(frame.picker_open());
        send(&mut frame, [E::ClickCaret]);
        assert!(!frame.picker_open());
    }

    #[test]
    fn a_picker_row_click_opens_its_page() {
        let mut frame = frame();
        medium(&mut frame);
        send(&mut frame, [E::Select, E::ClickCaret]);

        send(&mut frame, [E::ClickPicker(SettingsPage::Accounts)]);

        assert!(!frame.picker_open());
        assert_eq!(frame.selected(), SettingsPage::Accounts);
        assert_eq!(frame.focus(), SettingsFocus::Page);
    }

    #[test]
    fn a_click_on_the_breadcrumb_s_settings_is_a_place_on_the_index() {
        let mut frame = frame();
        send(&mut frame, [E::OpenPage(SettingsPage::Tags)]);

        let router = send(&mut frame, [E::ClickCrumb]);

        assert_eq!(router.moves(), [SettingsPlace::Page(SettingsPage::Tags)]);
        assert_eq!(frame.place(), SettingsPlace::Index(SettingsPage::Tags));
    }

    #[test]
    fn the_place_is_the_index_with_its_cursor_or_the_page_on_show_docked_or_not() {
        let mut frame = frame();
        assert_eq!(frame.place(), SettingsPlace::Index(SettingsPage::General));

        send(&mut frame, [E::Move(Step::Next)]);
        assert_eq!(frame.place(), SettingsPlace::Index(SettingsPage::Display));

        send(&mut frame, [E::Select]);
        assert_eq!(frame.place(), SettingsPlace::Page(SettingsPage::Display));

        send(&mut frame, [E::ClickIndex(SettingsPage::Tags)]);
        assert_eq!(frame.focus(), SettingsFocus::Dock);
        assert_eq!(frame.place(), SettingsPlace::Page(SettingsPage::Tags));
    }

    #[test]
    fn back_onto_the_index_shows_it_with_its_cursor_on_the_page_without_announcing_it() {
        let mut frame = frame();
        send(&mut frame, [E::OpenPage(SettingsPage::Tags)]);

        let router = send(
            &mut frame,
            [E::Restore(SettingsPlace::Index(SettingsPage::Payees))],
        );

        assert_eq!(frame.focus(), SettingsFocus::Index);
        assert_eq!(frame.selected(), SettingsPage::Payees);
        assert!(router.moves().is_empty());
        assert_eq!(
            router.keyboard(),
            [
                KeyboardLeft(SettingsPage::Tags),
                IndexRevealed(SettingsPage::Payees)
            ],
            "the page left gives up the keyboard and the cursor's row is revealed; a restore keeps \
             the page's scroll, so reselects nothing"
        );
    }

    #[test]
    fn with_no_ledger_back_onto_the_index_on_a_this_ledger_page_puts_its_cursor_on_general() {
        let mut frame = no_ledger();

        send(
            &mut frame,
            [E::Restore(SettingsPlace::Index(SettingsPage::Payees))],
        );

        assert_eq!(frame.place(), SettingsPlace::Index(SettingsPage::General));
    }

    #[test]
    fn back_onto_a_page_closes_the_picker() {
        let mut frame = frame();
        medium(&mut frame);
        send(&mut frame, [E::Select, E::ClickCaret]);
        assert!(frame.picker_open());

        let router = send(
            &mut frame,
            [E::Restore(SettingsPlace::Page(SettingsPage::Tags))],
        );

        assert!(!frame.picker_open());
        assert_eq!(router.shell(), [Routed::PickerClosed]);
    }

    #[test]
    fn back_onto_the_index_closes_the_picker() {
        let mut frame = frame();
        medium(&mut frame);
        send(&mut frame, [E::Select, E::ClickCaret]);

        send(
            &mut frame,
            [E::Restore(SettingsPlace::Index(SettingsPage::General))],
        );

        assert!(!frame.picker_open());
    }

    #[test]
    fn going_home_closes_the_picker() {
        let mut frame = frame();
        medium(&mut frame);
        send(&mut frame, [E::Select, E::ClickCaret]);

        let router = send(&mut frame, [E::Home]);

        assert!(!frame.picker_open());
        assert_eq!(frame.focus(), SettingsFocus::Index);
        assert_eq!(
            router.shell(),
            [
                Routed::PickerClosed,
                Routed::Moved(SettingsPlace::Page(SettingsPage::General))
            ]
        );
    }

    #[test]
    fn coming_back_closes_the_picker_and_leaves_the_page() {
        let mut frame = frame();
        medium(&mut frame);
        send(&mut frame, [E::Select, E::ClickCaret]);

        let router = send(&mut frame, [E::Resumed]);

        assert!(!frame.picker_open());
        assert_eq!(frame.focus(), SettingsFocus::Page);
        assert_eq!(router.shell(), [Routed::PickerClosed]);
    }

    #[test]
    fn a_closed_ledger_that_falls_back_to_the_index_closes_the_picker() {
        let mut frame = frame();
        medium(&mut frame);
        send(
            &mut frame,
            [E::OpenPage(SettingsPage::Accounts), E::ClickCaret],
        );

        let router = send(&mut frame, [E::LedgerClosed]);

        assert!(!frame.picker_open());
        assert_eq!(frame.selected(), SettingsPage::General);
        assert_eq!(frame.focus(), SettingsFocus::Index);
        assert_eq!(router.shell(), [Routed::PickerClosed]);
    }

    #[test]
    fn leaving_medium_closes_the_picker() {
        let mut frame = frame();
        medium(&mut frame);
        send(&mut frame, [E::Select, E::OpenPicker]);

        let router = send(&mut frame, [E::DrillDown(false)]);

        assert!(!frame.picker_open());
        assert_eq!(router.shell(), [Routed::PickerClosed]);
        assert!(!frame.view_model().drill_down);
    }

    #[test]
    fn the_hints_follow_the_focus_and_the_keymap() {
        let config = KeyBindingConfig::overriding(MOVE_DOWN, "n").and(PICKER, "P");
        let mut frame = frame_on(&config, true);
        let pairs = |hints: Vec<Hint>| -> Vec<(String, String)> {
            hints
                .into_iter()
                .map(|hint| (hint.chord, hint.action))
                .collect()
        };

        assert_eq!(
            pairs(frame.hints()),
            [
                ("n/k".to_string(), "page".to_string()),
                ("l/enter".to_string(), "open".to_string()),
            ]
        );
        assert_eq!(frame.help(), frame.hints());

        send(&mut frame, [E::EnterPage]);
        assert_eq!(
            pairs(frame.hints()),
            [("esc".to_string(), "settings".to_string())],
            "a docked page adds only the way back to the index"
        );

        medium(&mut frame);
        assert_eq!(
            pairs(frame.hints()),
            [
                ("[/]".to_string(), "pages".to_string()),
                ("P".to_string(), "picker".to_string()),
                ("esc".to_string(), "settings".to_string()),
            ]
        );

        send(&mut frame, [E::OpenPicker]);
        assert_eq!(
            pairs(frame.hints()),
            [
                ("n/k".to_string(), "page".to_string()),
                ("enter".to_string(), "open".to_string()),
                ("esc".to_string(), "close".to_string()),
            ]
        );
    }

    #[test]
    fn a_page_hint_on_esc_hides_the_frames_esc_settings() {
        let mut frame = frame();
        send(&mut frame, [E::Select]);
        let close = Hint::new("esc", "close");

        assert_eq!(
            frame.page_legend(vec![close.clone()]),
            vec![close.clone()],
            "the page's esc closes its dropdown, and the frame's esc settings waits"
        );
        assert_eq!(
            frame.page_legend(vec![Hint::new("h", "left")]),
            [Hint::new("h", "left"), Hint::new("esc", "settings")],
            "a page with no esc keeps the frame's"
        );
    }

    #[test]
    fn at_medium_a_page_hint_on_esc_hides_the_frames_esc_settings() {
        let mut frame = frame();
        medium(&mut frame);
        send(&mut frame, [E::Select]);
        let close = Hint::new("esc", "close");

        assert_eq!(
            frame.page_legend(vec![close.clone()]),
            [close, Hint::new("[/]", "pages"), Hint::new("p", "picker"),],
            "at Medium too, the page's esc shadows the frame's"
        );
    }

    #[test]
    fn the_scope_note_follows_the_page_on_show() {
        let mut frame = frame();

        send(&mut frame, [E::ClickIndex(SettingsPage::Logs)]);

        assert_eq!(
            frame.view_model().scope_note,
            "this device · diagnostic · last 500 entries"
        );
    }

    // -----------------------------------------------------------------------------------------
    // What the frame reports of the selected page, the keyboard and the index
    // -----------------------------------------------------------------------------------------

    use Routed::{IndexRevealed, KeyboardEntered, KeyboardLeft, PageSelected};
    use SettingsPage as P;

    #[test]
    fn opening_a_page_from_the_index_hands_it_the_keyboard() {
        let mut frame = frame();

        let router = send(&mut frame, [E::OpenPage(P::Units)]);

        assert_eq!(
            router.keyboard(),
            [PageSelected(P::Units), KeyboardEntered(P::Units)]
        );
    }

    #[test]
    fn opening_the_page_under_the_cursor_hands_it_the_keyboard_without_reselecting_it() {
        let mut frame = frame();

        let router = send(&mut frame, [E::Select]);

        assert_eq!(router.keyboard(), [KeyboardEntered(P::General)]);
    }

    #[test]
    fn reopening_the_page_on_show_hands_it_the_keyboard_afresh() {
        let mut frame = frame();
        send(&mut frame, [E::OpenPage(P::Display)]);

        let router = send(&mut frame, [E::OpenPage(P::Display)]);

        assert_eq!(
            router.keyboard(),
            [KeyboardLeft(P::Display), KeyboardEntered(P::Display)],
            "`:settings display` on Display puts the keyboard back on its first control"
        );
    }

    #[test]
    fn stepping_to_another_page_moves_the_keyboard_to_it() {
        let mut frame = frame();
        medium(&mut frame);
        send(&mut frame, [E::OpenPage(P::General)]);

        let router = send(&mut frame, [E::StepPage(Step::Next)]);

        assert_eq!(
            router.keyboard(),
            [
                PageSelected(P::Display),
                KeyboardLeft(P::General),
                KeyboardEntered(P::Display),
            ]
        );
    }

    #[test]
    fn a_docked_step_shows_the_next_page_with_the_keyboard_left_on_the_index() {
        let mut frame = frame();
        send(&mut frame, [E::OpenPage(P::General)]);

        let router = send(&mut frame, [E::ClickIndex(P::Display)]);
        assert_eq!(
            router.keyboard(),
            [PageSelected(P::Display), KeyboardLeft(P::General)]
        );

        let router = send(&mut frame, [E::Move(Step::Next)]);
        assert_eq!(
            router.keyboard(),
            [PageSelected(P::AiAssistants)],
            "no page held the keyboard, so none loses it"
        );

        let router = send(&mut frame, [E::EnterPage]);
        assert_eq!(router.keyboard(), [KeyboardEntered(P::AiAssistants)]);
    }

    #[test]
    fn a_restore_hands_the_page_the_keyboard_and_keeps_its_scroll() {
        let mut frame = frame();

        let router = send(&mut frame, [E::Restore(SettingsPlace::Page(P::Tags))]);

        assert_eq!(
            router.keyboard(),
            [KeyboardEntered(P::Tags)],
            "a restored page is not reselected, so it keeps its scroll"
        );
    }

    #[test]
    fn a_refused_page_reports_nothing_but_the_refusal() {
        let mut frame = no_ledger();
        send(&mut frame, [E::OpenPage(P::Display)]);

        for refused in [
            E::OpenPage(P::Units),
            E::ClickIndexPage(P::Units),
            E::ClickIndex(P::Units),
        ] {
            let router = send(&mut frame, [refused]);

            assert!(router.keyboard().is_empty(), "{refused:?}");
            assert_eq!(frame.selected(), P::Display, "{refused:?}");
        }
    }

    #[test]
    fn a_refused_pick_leaves_the_picker_and_the_keyboard_as_they_were() {
        let mut frame = no_ledger();
        medium(&mut frame);
        send(&mut frame, [E::OpenPage(P::Display), E::ClickCaret]);

        let router = send(&mut frame, [E::ClickPicker(P::Units)]);

        assert!(router.keyboard().is_empty());
        assert!(frame.picker_open());
    }

    #[test]
    fn leaving_a_page_for_the_index_reveals_its_row() {
        let mut frame = frame();
        send(&mut frame, [E::OpenPage(P::Tags)]);

        let router = send(&mut frame, [E::FocusIndex]);

        assert_eq!(
            router.keyboard(),
            [KeyboardLeft(P::Tags), IndexRevealed(P::Tags)]
        );
    }

    #[test]
    fn moving_the_index_cursor_reselects_and_reveals_each_row() {
        let mut frame = frame();

        let router = send(&mut frame, [E::Move(Step::Next)]);

        assert_eq!(
            router.keyboard(),
            [PageSelected(P::Display), IndexRevealed(P::Display)]
        );
    }

    #[test]
    fn going_home_reveals_the_cursor_row_even_on_the_index() {
        let mut frame = frame();
        send(&mut frame, [E::Restore(SettingsPlace::Page(P::Units))]);

        let router = send(&mut frame, [E::Home]);
        assert_eq!(
            router.keyboard(),
            [KeyboardLeft(P::Units), IndexRevealed(P::Units)]
        );

        let router = send(&mut frame, [E::Home]);
        assert_eq!(router.keyboard(), [IndexRevealed(P::Units)]);
    }

    #[test]
    fn a_closing_ledger_takes_the_keyboard_from_a_this_ledger_page() {
        let mut frame = frame();
        send(&mut frame, [E::OpenPage(P::Units)]);

        let router = send(&mut frame, [E::LedgerClosed]);

        assert_eq!(
            router.keyboard(),
            [
                PageSelected(P::General),
                KeyboardLeft(P::Units),
                IndexRevealed(P::General),
            ]
        );
    }
}
