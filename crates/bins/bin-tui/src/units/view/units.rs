//! The Units `View`, hosted by `Shell` (ADR-0013): the `lib-units` page Presenter drawn in the
//! §4a layout of `docs/ux/tui-mockups/07-units/README.md`. The left column holds the Units and
//! Price Sources tables above the selected row's summary; the right holds the weekly close and
//! weekly prices regions above the keys box. Every row, label and hint comes from the page view
//! model; the weekly close region points at the selected Unit's prices view, and the weekly prices
//! region draws the page's PRICE HISTORY.
//!
//! `enter` on a Unit (the `units.open` command) opens its Unit prices view (`prices.rs`) in place
//! of both columns, a state of the page Presenter; the Shell's back key closes it, through
//! [`View::back`], back to the page with its selection as it was.
//!
//! Keys become chord text and are looked up in the page Presenter's keymap, so `[keybindings]`
//! overrides reach them as on the Desktop. The arrows walk the tables and `Enter` opens a Unit's
//! prices or edits a Price Source, as the Desktop's keys do. While a Dialog is open it takes every
//! key ([`View::dialog_open`]), looked up first in `lib-shell`'s Dialog keymap, and draws over the
//! frame ([`View::render_dialog`]).
//!
//! At X-Large the page docks the detail pane at the View's right edge (TUI-055, `pane.rs`). The
//! View tells the page through `UnitsPageEvent::SetDocked` when the Window Size crosses into or
//! out of X-Large, so its outcomes land in the pane's ACTIVITY instead of raising a Toast.
//!
//! The Price Sources table is its own Presenter (#1869). The View holds which table has focus: a
//! key goes to the focused table's Presenter, `tab` crosses once it declines, the focused table
//! draws the pane and the summary, and the other keeps its selection, drawn bold rather than
//! reversed. The Units page's pricing hand-offs (`f`, `t`, `p`, `o`) are answered on the table,
//! inside the same input; `o` then focuses it.

use crossterm::event::{KeyCode, KeyEvent};
use lib_list_cursor::Step;
use lib_locale::format::upper;
use lib_prices::presenter::{
    PriceSourcesTableEvent, PriceSourcesTablePresenter, PriceSourcesTableViewModel, SourceLine,
};
use lib_shell::{DialogCommand, WindowSize};
use lib_toast::ToastKind;
use lib_units::SharedPorts;
use lib_units::presenter::{
    HistoryRow, Trend, UnitLine, UnitPricesEvent, UnitPricesViewModel, UnitsPageEvent,
    UnitsPagePresenter, UnitsPageViewModel,
};
use lib_viper::keymap::Keymap;
use lib_viper::presenter::{PagePresenter as _, Presenter as _};
use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{
        Block, Borders, Padding, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState, Wrap,
    },
};

use crate::colours::Colours;
use crate::keys::chord;
use crate::msg;
use crate::units::UnitsSetup;
use crate::units::router::{Closed, Handoff, Router};
use crate::units::view::dialog::Dialog;
use crate::units::view::pane::{self, PaneKeys};
use crate::units::view::prices;
use crate::view::{Action, View, ViewId};

/// Width of the left column: the two tables and the summary. Widened past §4a's own "~36 cols"
/// for less cramped columns, the summary box's horizontal padding and the Units table's LAST.
const LEFT_COLUMN_WIDTH: u16 = 61;

/// Width of the Units table's CODE column.
const UNIT_CODE_WIDTH: u16 = 6;

/// Width of the Units table's right-aligned PRICE SOURCE column, the longest built-in's name.
const UNIT_SOURCE_WIDTH: u16 = 14;

/// Width of the Units table's right-aligned LAST column, a price such as `148,212.40 aud`. Its age
/// is the summary's, as a row has no room for both.
const UNIT_LAST_WIDTH: u16 = 14;

/// Width of the Price Sources table's right-aligned LAST UPDATED column.
const SOURCE_UPDATED_WIDTH: u16 = 18;

/// The ✗ before LAST UPDATED for a source that hasn't fetched yet, as the Desktop draws it. A
/// glyph, not a Message.
const NOT_FETCHED_GLYPH: &str = "\u{2717} ";

/// Rows inside the summary box's border: the title row, a second line, a rule, then three facts.
const SUMMARY_BOX_CONTENT_HEIGHT: u16 = 6;

/// The summary section: its heading, rule and the bordered box. Fixed, so extra terminal height
/// goes to the tables above it.
const SUMMARY_SECTION_HEIGHT: u16 = 2 + SUMMARY_BOX_CONTENT_HEIGHT + 2;

/// Width of a summary fact's label column.
const SUMMARY_LABEL_WIDTH: usize = 16;

/// Height of the weekly close region: heading, rule and the room its chart will take.
const WEEKLY_CLOSE_HEIGHT: u16 = 12;

/// Width of a weekly prices column, a price such as `148,212.40` or a change such as `+12.34%`.
const HISTORY_PRICE_WIDTH: u16 = 12;

/// The narrow region's CLOSE, `148,212.40`, and CHANGE, `+12.34%`.
const HISTORY_CLOSE_WIDTH: u16 = 11;
const HISTORY_CHANGE_WIDTH: u16 = 7;

/// The narrowest the weekly prices region shows all six columns at: WEEK with its `provisional`
/// tag, then five prices.
const HISTORY_FULL_WIDTH: u16 = 24 + 5 * (HISTORY_PRICE_WIDTH + 1);

/// Height of the keys box: heading, rule, two rows the hints wrap over, then one row per command
/// hint.
const KEYBIND_HINTS_HEIGHT: u16 = 4 + 3;

/// What separates one key hint from the next.
pub(super) const HINT_SEPARATOR: &str = "  \u{b7}  ";

/// Which of the page's tables has the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Table {
    Units,
    PriceSources,
}

/// The Units page: its two tables' Presenters on the shared ports, which has focus, and the
/// Dialog open over it.
pub struct UnitsView {
    presenter: UnitsPagePresenter,
    /// The Price Sources table beside the Units table.
    sources: PriceSourcesTablePresenter,
    focus: Table,
    /// What ends each input: the Units, its stores and the commit, as the Open Ledger holds them.
    setup: UnitsSetup,
    dialog_keymap: Keymap<DialogCommand>,
    dialog: Option<Dialog>,
    /// Raised by the Presenters since `Shell` last took them.
    toasts: Vec<(ToastKind, String)>,
    /// Whether the page was last told it is docked: the one place the Window Size is remembered,
    /// so crossing X-Large's Breakpoint sends `SetDocked` once rather than on every draw.
    docked: bool,
}

impl UnitsView {
    /// The View on the Open Ledger's `setup`, whose Clock its Presenters and Dialogs read the day
    /// and the time from.
    pub fn new(setup: &UnitsSetup) -> Self {
        let shared: SharedPorts = setup.ports.clone();
        let presenter = UnitsPagePresenter::new(
            shared,
            setup.pricing.clone(),
            setup.clock.clone(),
            &setup.config,
        );
        let sources = PriceSourcesTablePresenter::new(
            setup.ports.clone(),
            setup.sources.clone(),
            setup.clock.clone(),
            &setup.config,
        )
        .with_fetching(setup.fetching.clone());
        Self {
            presenter,
            sources,
            focus: Table::Units,
            setup: setup.clone(),
            dialog_keymap: setup.dialog_keymap.clone(),
            dialog: None,
            toasts: Vec::new(),
            docked: false,
        }
    }

    /// The page as drawn, for the tests.
    pub fn view_model(&self) -> UnitsPageViewModel {
        self.presenter.view_model()
    }

    /// The Price Sources table as drawn.
    pub fn sources_view_model(&self) -> PriceSourcesTableViewModel {
        self.sources.view_model()
    }

    /// The table that has focus.
    pub fn focused(&self) -> Table {
        self.focus
    }

    /// The Unit prices view as drawn, while it shows.
    pub fn prices_view_model(&self) -> Option<UnitPricesViewModel> {
        self.presenter.view_model().prices
    }

    /// Whether the Unit prices view shows in place of the page.
    pub fn prices_open(&self) -> bool {
        self.presenter.prices_open()
    }

    /// Sends `event` to the page Presenter, which holds the prices view and hands it its events,
    /// hosts any Dialog it asked for, answers its hand-offs on the Price Sources table, and
    /// commits whatever it wrote as one transaction.
    fn send(&mut self, event: UnitsPageEvent) {
        let mut router = Router::on(&self.setup, &mut self.toasts);
        self.presenter.handle(event, &mut router);
        let opened = router.opened.take();
        let handed = std::mem::take(&mut router.handed);
        if opened.is_some() {
            self.dialog = opened;
        }
        for handoff in handed {
            match handoff {
                Handoff::Table(event) => self.send_to_sources(event),
                Handoff::OpenSource(unit) => {
                    self.send_to_sources(PriceSourcesTableEvent::ShowSourceOf(unit));
                    self.focus = Table::PriceSources;
                }
            }
        }
        self.setup.commit();
    }

    /// Sends `event` to the Price Sources table's Presenter and hosts any Dialog it asked for.
    /// The caller commits.
    fn send_to_sources(&mut self, event: PriceSourcesTableEvent) {
        let mut router = Router::on(&self.setup, &mut self.toasts);
        self.sources.handle(event, &mut router);
        if let Some(opened) = router.opened.take() {
            self.dialog = Some(opened);
        }
    }

    /// `event`, the Units keymap's, on the focused table: the Price Sources table takes its own
    /// events, a `tab` either table declines crosses to the other, and a Unit's event the table
    /// declines goes on to the Units table.
    fn send_focused(&mut self, event: UnitsPageEvent) {
        if self.focus == Table::Units {
            if event == UnitsPageEvent::NextTable {
                self.focus = Table::PriceSources;
                return;
            }
            self.send(event);
            return;
        }
        let table = PriceSourcesTableEvent::from_units(event.clone());
        if self.sources.takes(&table) {
            self.send_to_sources(table);
            self.setup.commit();
        } else if event == UnitsPageEvent::NextTable {
            self.focus = Table::Units;
        } else {
            // A Command naming a Unit takes the Units table's focus with it.
            if event.named().is_some() {
                self.focus = Table::Units;
            }
            self.send(event);
        }
    }

    /// Sends `event` to the prices view, through the page that holds it.
    fn send_to_prices(&mut self, event: UnitPricesEvent) {
        self.send(UnitsPageEvent::Prices(event));
    }

    /// The prices view's event for `key`: its chord in the page Presenter's keymap, which binds
    /// only the prices view's keys while it shows, or Home, End or a Page key, which [`chord`]
    /// doesn't name.
    fn prices_event(&self, key: KeyEvent) -> Option<UnitsPageEvent> {
        if let Some(event) = chord(key).and_then(|chord| self.presenter.keymap().event(&chord)) {
            return Some(event);
        }
        Some(UnitsPageEvent::Prices(UnitPricesEvent::Move(
            match key.code {
                KeyCode::Home => Step::First,
                KeyCode::End => Step::Last,
                KeyCode::PageDown => Step::HalfPageDown,
                KeyCode::PageUp => Step::HalfPageUp,
                _ => return None,
            },
        )))
    }

    /// Hands `key` to the open Dialog, commits what its confirm wrote, and once it closes tells
    /// the page what it did.
    fn send_to_dialog(&mut self, key: KeyEvent) {
        let Some(dialog) = &mut self.dialog else {
            return;
        };
        let mut router = Router::on(&self.setup, &mut self.toasts);
        dialog.handle_key(key, &self.dialog_keymap, &mut router);
        let closed = router.closed.take();
        self.setup.commit();
        if let Some(closed) = closed {
            self.dialog = None;
            match closed {
                Closed::Unit(outcome) => self.send(UnitsPageEvent::DialogClosed(outcome)),
                Closed::Source(outcome) => {
                    self.send_to_sources(PriceSourcesTableEvent::DialogClosed(outcome));
                    self.setup.commit();
                }
            }
        }
    }

    /// The page event `key` means: its chord in the page Presenter's keymap, or an arrow or
    /// `Enter`.
    fn page_event(&self, key: KeyEvent) -> Option<UnitsPageEvent> {
        if let Some(event) = chord(key).and_then(|chord| self.presenter.keymap().event(&chord)) {
            return Some(event);
        }
        Some(match key.code {
            KeyCode::Down => UnitsPageEvent::Move(Step::Next),
            KeyCode::Up => UnitsPageEvent::Move(Step::Prev),
            KeyCode::Home => UnitsPageEvent::Move(Step::First),
            KeyCode::End => UnitsPageEvent::Move(Step::Last),
            KeyCode::PageDown => UnitsPageEvent::Move(Step::HalfPageDown),
            KeyCode::PageUp => UnitsPageEvent::Move(Step::HalfPageUp),
            KeyCode::Enter => UnitsPageEvent::Open,
            _ => return None,
        })
    }
}

impl View for UnitsView {
    fn handle_key(&mut self, key: KeyEvent) -> Option<Action> {
        if self.dialog.is_some() {
            self.send_to_dialog(key);
            return Some(Action::NoOp);
        }
        if self.prices_open() {
            let event = self.prices_event(key)?;
            self.send(event);
            return Some(Action::NoOp);
        }
        let event = self.page_event(key)?;
        self.send_focused(event);
        Some(Action::NoOp)
    }

    /// `units new` acts on the page as its `n` does, and every other Units Command as its key.
    fn update(&mut self, action: &Action) {
        let event = match action {
            Action::OpenNewUnitPopup => UnitsPageEvent::NewUnit,
            Action::RunUnitsCommand(event) => event.clone(),
            _ => return,
        };
        self.send_focused(event);
    }

    fn view(&self, frame: &mut Frame<'_>, area: Rect, _size: WindowSize, c: &Colours) {
        if self.render_prices(frame, area, c) {
            return;
        }
        let view = self.presenter.view_model();
        let sources = self.sources.view_model();
        let rows = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(1), Constraint::Min(0)])
            .split(area);

        // rows[0] is left blank — breathing space between the shell's title bar and the tables,
        // matching the dashboard's own spacer rows.
        let mut widths = vec![Constraint::Length(LEFT_COLUMN_WIDTH), Constraint::Min(0)];
        if view.pane.is_some() {
            widths.push(Constraint::Length(pane::WIDTH));
        }
        let columns = Layout::default()
            .direction(Direction::Horizontal)
            .constraints(widths)
            .spacing(2)
            .split(rows[1]);

        render_left_column(frame, columns[0], &view, &sources, self.focus, c);
        render_price_history(frame, columns[1], &view, &sources, self.focus, c);
        if view.pane.is_some() {
            self.draw_pane(frame, columns[2], &view, &sources, c);
        }
    }

    fn set_window_size(&mut self, size: WindowSize) {
        let docked = size == WindowSize::XLarge;
        if docked != self.docked {
            self.docked = docked;
            self.send(UnitsPageEvent::SetDocked(docked));
            self.send_to_sources(PriceSourcesTableEvent::SetDocked(docked));
            self.setup.commit();
        }
    }

    fn module_binding(
        &self,
        key: KeyEvent,
    ) -> Option<(
        lib_shell::ActiveView<lib_settings::SettingsPage>,
        lib_viper::keymap::PageBinding,
    )> {
        if self.dialog.is_some() || self.prices_open() {
            return None;
        }
        let chord = chord(key)?;
        self.presenter
            .keymap()
            .bindings()
            .find(|bound| bound.chord == chord)
            .map(|bound| {
                (
                    lib_shell::ActiveView::Settings(lib_settings::SettingsPage::Units),
                    bound.into(),
                )
            })
    }

    fn id(&self) -> ViewId {
        ViewId::Units
    }

    fn title(&self) -> String {
        msg::tui_view_units_title()
    }

    fn take_toasts(&mut self) -> Vec<(ToastKind, String)> {
        std::mem::take(&mut self.toasts)
    }

    fn dialog_open(&self) -> bool {
        self.dialog.is_some()
    }

    /// The back key closes the prices view before the Shell pops the View.
    fn back(&mut self) -> bool {
        if !self.prices_open() {
            return false;
        }
        self.send_to_prices(UnitPricesEvent::Back);
        true
    }

    /// The prices view's keys while it shows, then the back key that closes it.
    fn hints(&self, back: &str) -> Option<Vec<(String, String)>> {
        self.prices_hints(back)
    }

    fn render_dialog(&self, frame: &mut Frame<'_>, area: Rect, c: &Colours) {
        if let Some(dialog) = &self.dialog {
            dialog.render(frame, area, &self.dialog_keymap, c);
        }
    }
}

impl UnitsView {
    /// Draws the Unit prices view over `area` while it shows, and says whether it did.
    pub fn render_prices(&self, frame: &mut Frame<'_>, area: Rect, c: &Colours) -> bool {
        let Some(view) = self.prices_view_model() else {
            return false;
        };
        prices::render(frame, area, &view, c);
        true
    }

    /// The prices view's legend, rebound keys included, then `back`; `None` while it is closed.
    pub fn prices_hints(&self, back: &str) -> Option<Vec<(String, String)>> {
        let view = self.prices_view_model()?;
        Some(
            view.hints
                .into_iter()
                .map(|hint| (hint.chord, hint.action))
                .chain([(back.to_string(), view.back)])
                .collect(),
        )
    }

    /// The focused table's detail pane for its selection in `area`, if the page is docked.
    /// Settings › Units draws it beside its own tables, as this View does beside its own.
    pub fn render_pane(&self, frame: &mut Frame<'_>, area: Rect, c: &Colours) {
        let view = self.presenter.view_model();
        let sources = self.sources.view_model();
        self.draw_pane(frame, area, &view, &sources, c);
    }

    /// [`Self::render_pane`] over view models the caller already built for this frame.
    fn draw_pane(
        &self,
        frame: &mut Frame<'_>,
        area: Rect,
        view: &UnitsPageViewModel,
        sources: &PriceSourcesTableViewModel,
        c: &Colours,
    ) {
        let keymap = self.presenter.keymap();
        match self.focus {
            Table::Units => {
                let selected = view
                    .units
                    .iter()
                    .find(|unit| unit.selected)
                    .map(|unit| unit.id);
                let command = |event: &UnitsPageEvent| pane::unit_command(event, selected);
                if let Some(detail) = &view.pane {
                    let keys = PaneKeys {
                        keymap,
                        command: &command,
                        sources: &sources.heading,
                    };
                    pane::render(frame, area, detail, &keys, c);
                }
            }
            Table::PriceSources => {
                let view = sources;
                let selected = view
                    .sources
                    .iter()
                    .find(|source| source.selected)
                    .map(|source| source.id);
                let command =
                    |event: &PriceSourcesTableEvent| pane::source_command(event, selected);
                if let Some(detail) = &view.pane {
                    let keys = PaneKeys {
                        keymap,
                        command: &command,
                        sources: &view.heading,
                    };
                    pane::render(frame, area, detail, &keys, c);
                }
            }
        }
    }
}

/// The left column: the two tables above the summary, which is sized to its content so the
/// tables take whatever height is left.
fn render_left_column(
    frame: &mut Frame<'_>,
    area: Rect,
    view: &UnitsPageViewModel,
    sources: &PriceSourcesTableViewModel,
    focus: Table,
    c: &Colours,
) {
    let sources_height = u16::try_from(sources.sources.len())
        .unwrap_or(u16::MAX)
        .saturating_add(4);
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(0),
            Constraint::Length(sources_height),
            Constraint::Length(SUMMARY_SECTION_HEIGHT),
        ])
        .split(area);

    render_unit_table(frame, rows[0], view, focus == Table::Units, c);
    render_source_table(frame, rows[1], sources, focus == Table::PriceSources, c);
    render_summary(frame, rows[2], view, sources, focus, c);
}

/// A table section's heading row: a dim label left and a dim tag right.
fn render_heading(frame: &mut Frame<'_>, area: Rect, label: &str, tag: &str, c: &Colours) {
    let [left, right] = Layout::horizontal([
        Constraint::Min(0),
        Constraint::Length(u16::try_from(tag.chars().count()).unwrap_or(0)),
    ])
    .areas(area);
    let dim = c.muted();
    frame.render_widget(Paragraph::new(Span::styled(label.to_string(), dim)), left);
    frame.render_widget(
        Paragraph::new(Span::styled(tag.to_string(), dim)).alignment(Alignment::Right),
        right,
    );
}

/// The first row `visible` rows can start at and still show row `selected`.
pub(super) fn scroll_offset(selected: Option<usize>, visible: usize) -> usize {
    match selected {
        Some(index) if visible > 0 && index >= visible => index + 1 - visible,
        _ => 0,
    }
}

/// The Units table (top left): a "UNITS · N OF total" heading over CODE / TYPE / PRICE SOURCE,
/// scrolled to keep the selection in view, with a scrollbar on its right edge. Its selection is
/// reversed while it has `focused`, and bold while the Price Sources table has focus.
fn render_unit_table(
    frame: &mut Frame<'_>,
    area: Rect,
    view: &UnitsPageViewModel,
    focused: bool,
    c: &Colours,
) {
    let [content, scrollbar_column] =
        Layout::horizontal([Constraint::Min(0), Constraint::Length(1)])
            .spacing(1)
            .areas(area);
    let [heading, rule, header, body] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(0),
    ])
    .areas(content);

    let visible = view.units.len().min(usize::from(body.height));
    let tag = msg::tui_units_list_heading_tag(&visible.to_string(), &view.units.len().to_string());
    render_heading(frame, heading, &msg::tui_units_list_heading(), &tag, c);
    frame.render_widget(Block::new().borders(Borders::BOTTOM), rule);

    let columns = unit_row_columns(header);
    let dim = c.muted();
    let labels = &view.unit_columns;
    frame.render_widget(
        Paragraph::new(Span::styled(upper(&labels.code), dim)),
        columns[0],
    );
    frame.render_widget(
        Paragraph::new(Span::styled(upper(&labels.kind), dim)),
        columns[1],
    );
    frame.render_widget(
        Paragraph::new(Span::styled(upper(&labels.price_source), dim)).alignment(Alignment::Right),
        columns[2],
    );
    frame.render_widget(
        Paragraph::new(Span::styled(upper(&labels.last), dim)).alignment(Alignment::Right),
        columns[3],
    );

    let selected = view.units.iter().position(|unit| unit.selected);
    let offset = scroll_offset(selected, usize::from(body.height));
    for (index, unit) in view.units.iter().skip(offset).take(visible).enumerate() {
        let row = Rect {
            y: body.y + u16::try_from(index).unwrap_or(0),
            height: 1,
            ..body
        };
        render_unit_row(frame, row, unit, focused, c);
    }

    let mut scrollbar_state = ScrollbarState::new(view.units.len())
        .viewport_content_length(visible)
        .position(offset);
    frame.render_stateful_widget(
        Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(None)
            .end_symbol(None),
        Rect {
            y: body.y,
            height: body.height,
            ..scrollbar_column
        },
        &mut scrollbar_state,
    );
}

/// One Unit row. Its type carries the base and inactive flags (`Currency · base`); an inactive
/// Unit draws dim throughout, and the selected row reverses while its table has `focused`, its
/// code bold while it hasn't.
fn render_unit_row(frame: &mut Frame<'_>, area: Rect, unit: &UnitLine, focused: bool, c: &Colours) {
    let reversed = unit.selected && focused;
    if reversed {
        frame.render_widget(Block::new().style(c.selection()), area);
    }
    let dim = c.muted();
    let inactive = unit.inactive_tag.is_some();
    let code_style = match (inactive, unit.selected && !focused) {
        (true, _) => dim,
        (false, true) => Style::default().add_modifier(Modifier::BOLD),
        (false, false) => Style::default(),
    };
    let rest = if reversed && !inactive {
        Style::default()
    } else {
        dim
    };
    let columns = unit_row_columns(area);
    frame.render_widget(
        Paragraph::new(Span::styled(unit.code.as_str(), code_style)),
        columns[0],
    );
    frame.render_widget(
        Paragraph::new(Span::styled(unit.kind_meta.as_str(), rest)),
        columns[1],
    );
    frame.render_widget(
        Paragraph::new(Span::styled(unit.price_source.as_str(), rest)).alignment(Alignment::Right),
        columns[2],
    );
    frame.render_widget(
        Paragraph::new(Span::styled(unit.last_price.as_str(), rest)).alignment(Alignment::Right),
        columns[3],
    );
}

fn unit_row_columns(area: Rect) -> [Rect; 4] {
    Layout::horizontal([
        Constraint::Length(UNIT_CODE_WIDTH),
        Constraint::Min(0),
        Constraint::Length(UNIT_SOURCE_WIDTH),
        Constraint::Length(UNIT_LAST_WIDTH),
    ])
    .spacing(1)
    .areas(area)
}

/// The Price Sources table, under the Units: NAME and LAST UPDATED. `Tab` moves focus between the
/// two.
fn render_source_table(
    frame: &mut Frame<'_>,
    area: Rect,
    view: &PriceSourcesTableViewModel,
    focused: bool,
    c: &Colours,
) {
    // A blank row parts it from the Units table; the scrollbar column stays clear, as above.
    let [_, content] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
    let [content, _] = Layout::horizontal([Constraint::Min(0), Constraint::Length(1)])
        .spacing(1)
        .areas(content);
    let [heading, rule, header, body] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(0),
    ])
    .areas(content);

    render_heading(frame, heading, &upper(&view.heading), "", c);
    frame.render_widget(Block::new().borders(Borders::BOTTOM), rule);
    let dim = c.muted();
    let [name, updated] = source_row_columns(header);
    frame.render_widget(
        Paragraph::new(Span::styled(upper(&view.columns.name), dim)),
        name,
    );
    frame.render_widget(
        Paragraph::new(Span::styled(upper(&view.columns.last_updated), dim))
            .alignment(Alignment::Right),
        updated,
    );

    for (index, source) in view
        .sources
        .iter()
        .take(usize::from(body.height))
        .enumerate()
    {
        let row = Rect {
            y: body.y + u16::try_from(index).unwrap_or(0),
            height: 1,
            ..body
        };
        render_source_row(frame, row, source, focused, c);
    }
}

fn render_source_row(
    frame: &mut Frame<'_>,
    area: Rect,
    source: &SourceLine,
    focused: bool,
    c: &Colours,
) {
    let reversed = source.selected && focused;
    if reversed {
        frame.render_widget(Block::new().style(c.selection()), area);
    }
    let rest = if reversed {
        Style::default()
    } else {
        c.muted()
    };
    let name_style = if source.selected && !focused {
        Style::default().add_modifier(Modifier::BOLD)
    } else {
        Style::default()
    };
    let [name, updated] = source_row_columns(area);
    frame.render_widget(
        Paragraph::new(Span::styled(source.name.as_str(), name_style)),
        name,
    );
    let mut spans = Vec::new();
    if source.not_fetched {
        spans.push(Span::styled(NOT_FETCHED_GLYPH, c.muted()));
    }
    // A failed round's reason shows in place of the age, warning until the next success.
    let updated_style = if source.failed {
        c.toast_mark(ToastKind::Warning)
    } else {
        rest
    };
    spans.push(Span::styled(source.last_updated.as_str(), updated_style));
    frame.render_widget(
        Paragraph::new(Line::from(spans)).alignment(Alignment::Right),
        updated,
    );
}

fn source_row_columns(area: Rect) -> [Rect; 2] {
    Layout::horizontal([Constraint::Min(0), Constraint::Length(SOURCE_UPDATED_WIDTH)])
        .spacing(1)
        .areas(area)
}

/// The summary (bottom left): the focused table's selected row's title over its facts, in a
/// bordered box under a "SUMMARY" heading.
fn render_summary(
    frame: &mut Frame<'_>,
    area: Rect,
    view: &UnitsPageViewModel,
    sources: &PriceSourcesTableViewModel,
    focus: Table,
    c: &Colours,
) {
    let [heading, rule, boxed] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(0),
    ])
    .areas(area);
    render_heading(frame, heading, &msg::tui_units_summary_heading(), "", c);
    frame.render_widget(Block::new().borders(Borders::BOTTOM), rule);

    let block = Block::bordered().padding(Padding::horizontal(1));
    let inner = block.inner(boxed);
    frame.render_widget(block, boxed);
    let [title, second, divider, first_fact, second_fact, third_fact] =
        Layout::vertical([Constraint::Length(1); 6]).areas(inner);

    let bold = Style::default().add_modifier(Modifier::BOLD);
    let dim = c.muted();
    let label = |label: &str| Span::styled(format!("{label:<SUMMARY_LABEL_WIDTH$}"), dim);
    let fact = |name: &str, value: &str| {
        Paragraph::new(Line::from(vec![label(name), Span::raw(value.to_string())]))
    };
    let unit = view
        .units
        .iter()
        .find(|unit| unit.selected)
        .filter(|_| focus == Table::Units);
    if let Some(unit) = unit {
        let [code, kind] = Layout::horizontal([
            Constraint::Min(0),
            Constraint::Length(u16::try_from(unit.kind.chars().count()).unwrap_or(0)),
        ])
        .areas(title);
        frame.render_widget(Paragraph::new(Span::styled(unit.code.as_str(), bold)), code);
        frame.render_widget(
            Paragraph::new(Span::styled(unit.kind.as_str(), dim)).alignment(Alignment::Right),
            kind,
        );
        frame.render_widget(Paragraph::new(unit.name.as_str()), second);
        frame.render_widget(Block::new().borders(Borders::BOTTOM), divider);
        let columns = &view.unit_columns;
        frame.render_widget(fact(&columns.price_source, &unit.price_source), first_fact);
        frame.render_widget(fact(&columns.flags, &unit.flags), second_fact);
        // The last price, then the age the table's LAST has no room for, dim.
        let mut last = vec![label(&columns.last), Span::raw(unit.last_price.as_str())];
        if let Some(age) = &unit.last_age {
            let age_style = if unit.out_of_date {
                c.toast_mark(ToastKind::Warning)
            } else {
                dim
            };
            last.extend([Span::raw("  "), Span::styled(age.as_str(), age_style)]);
        }
        frame.render_widget(Paragraph::new(Line::from(last)), third_fact);
    } else if let Some(source) = sources.sources.iter().find(|source| source.selected) {
        frame.render_widget(
            Paragraph::new(Span::styled(source.name.as_str(), bold)),
            title,
        );
        frame.render_widget(Block::new().borders(Borders::BOTTOM), divider);
        let columns = &sources.columns;
        frame.render_widget(fact(&columns.source, &source.address), first_fact);
        let updated = if source.failed {
            Paragraph::new(Line::from(vec![
                label(&columns.last_updated),
                Span::styled(
                    source.last_updated.as_str(),
                    c.toast_mark(ToastKind::Warning),
                ),
            ]))
        } else {
            fact(&columns.last_updated, &source.last_updated)
        };
        frame.render_widget(updated, second_fact);
    }
}

/// The right column: the weekly close and weekly prices regions above the keys box, per §4a
/// ("the rest is price history").
fn render_price_history(
    frame: &mut Frame<'_>,
    area: Rect,
    view: &UnitsPageViewModel,
    sources: &PriceSourcesTableViewModel,
    focus: Table,
    c: &Colours,
) {
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(WEEKLY_CLOSE_HEIGHT),
            Constraint::Length(1), // blank spacer
            Constraint::Min(0),
            Constraint::Length(1), // blank spacer
            Constraint::Length(KEYBIND_HINTS_HEIGHT),
            Constraint::Length(1), // blank spacer, above the shell's footer
        ])
        .split(area);

    render_price_region(frame, rows[0], &msg::tui_units_weekly_close_heading(), c);
    render_weekly_prices(frame, rows[2], view, c);
    let hints = match focus {
        Table::Units => &view.hints,
        Table::PriceSources => &sources.hints,
    };
    render_keybind_hints(frame, rows[4], hints, c);
}

/// The weekly prices region: the page's PRICE HISTORY (#1386), the selected Unit's newest weeks
/// under a heading naming the Unit and its source, with the provisional flag at its right, and a
/// backfill's line under it while one is out or after one failed. OPEN,
/// HIGH and LOW give way to WEEK · CLOSE · CHANGE where the column is too narrow for all six.
fn render_weekly_prices(frame: &mut Frame<'_>, area: Rect, view: &UnitsPageViewModel, c: &Colours) {
    let [heading, rule, body] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(0),
    ])
    .areas(area);
    let dim = c.muted();
    let heading_text = msg::tui_units_weekly_prices_heading();
    let Some(history) = &view.history else {
        render_heading(frame, heading, &heading_text, "", c);
        frame.render_widget(Block::new().borders(Borders::BOTTOM), rule);
        return;
    };
    let title_width = heading_text.chars().count() + 2 + history.subtitle.chars().count() + 2;
    // The flag gives way first in a narrow column: the heading names the Unit. A warning (`⚠ Out
    // of date · fetch failed`) takes the flag's place, since it matters more.
    let (flag, flag_style) = match &history.warning {
        Some(warning) => (warning.clone(), c.toast_mark(ToastKind::Warning)),
        None => (history.flag.clone().unwrap_or_default(), dim),
    };
    let flag = Some(flag)
        .filter(|flag| title_width + flag.chars().count() <= usize::from(heading.width))
        .unwrap_or_default();
    let [title, flag_area] = Layout::horizontal([
        Constraint::Min(0),
        Constraint::Length(u16::try_from(flag.chars().count()).unwrap_or(0)),
    ])
    .areas(heading);
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(heading_text, dim),
            Span::raw("  "),
            Span::raw(history.subtitle.as_str()),
        ])),
        title,
    );
    frame.render_widget(
        Paragraph::new(Span::styled(flag, flag_style)).alignment(Alignment::Right),
        flag_area,
    );
    frame.render_widget(Block::new().borders(Borders::BOTTOM), rule);
    // The backfill in place (`Fetching history…`), dim, on the line under the rule.
    let [backfill, body] = Layout::vertical([
        Constraint::Length(u16::from(history.backfill.is_some())),
        Constraint::Min(0),
    ])
    .areas(body);
    if let Some(text) = &history.backfill {
        frame.render_widget(Paragraph::new(Span::styled(text.as_str(), dim)), backfill);
    }

    if let Some(empty) = &history.empty {
        frame.render_widget(
            Paragraph::new(Span::styled(empty.as_str(), dim)).wrap(Wrap { trim: true }),
            body,
        );
        return;
    }
    let [header, rows_area, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(body);
    let full = body.width >= HISTORY_FULL_WIDTH;
    let columns = &history.columns;
    let labels: Vec<&String> = if full {
        vec![
            &columns.week,
            &columns.open,
            &columns.high,
            &columns.low,
            &columns.close,
            &columns.change,
        ]
    } else {
        vec![&columns.week, &columns.close, &columns.change]
    };
    for (index, (label, cell)) in labels
        .into_iter()
        .zip(history_cells(header, full))
        .enumerate()
    {
        let alignment = if index == 0 {
            Alignment::Left
        } else {
            Alignment::Right
        };
        frame.render_widget(
            Paragraph::new(Span::styled(upper(label), dim)).alignment(alignment),
            cell,
        );
    }
    for (index, row) in history
        .rows
        .iter()
        .take(usize::from(rows_area.height))
        .enumerate()
    {
        let area = Rect {
            y: rows_area.y + u16::try_from(index).unwrap_or(0),
            height: 1,
            ..rows_area
        };
        render_history_row(frame, area, row, full, c);
    }
    let hint = history
        .count
        .iter()
        .chain([&history.open_hint])
        .cloned()
        .collect::<Vec<_>>()
        .join(HINT_SEPARATOR);
    frame.render_widget(Paragraph::new(Span::styled(hint, dim)), footer);
}

/// One week: its Monday and the current week's `provisional` tag, then the prices, CLOSE bold and
/// CHANGE coloured by its direction, which its sign also says.
fn render_history_row(
    frame: &mut Frame<'_>,
    area: Rect,
    row: &HistoryRow,
    full: bool,
    c: &Colours,
) {
    let dim = c.muted();
    let mut week = vec![Span::raw(row.label.as_str())];
    if let Some(tag) = &row.provisional {
        week.extend([Span::raw(" "), Span::styled(tag.as_str(), dim)]);
    }
    let change = match row.trend {
        Trend::Rising => c.positive(),
        Trend::Falling => c.negative(),
        Trend::Flat => Style::default(),
    };
    let mut prices = Vec::new();
    if full {
        prices
            .extend([&row.open, &row.high, &row.low].map(|text| Span::styled(text.as_str(), dim)));
    }
    prices.extend([
        Span::styled(
            row.close.as_str(),
            Style::default().add_modifier(Modifier::BOLD),
        ),
        Span::styled(row.change.as_str(), change),
    ]);
    let cells = history_cells(area, full);
    frame.render_widget(Paragraph::new(Line::from(week)), cells[0]);
    for (span, cell) in prices.into_iter().zip(&cells[1..]) {
        frame.render_widget(Paragraph::new(span).alignment(Alignment::Right), *cell);
    }
}

/// WEEK, taking what the prices leave, then OPEN, HIGH, LOW, CLOSE and CHANGE when `full`, else
/// CLOSE and the narrower CHANGE, so WEEK keeps room for its Monday in Medium's column.
fn history_cells(area: Rect, full: bool) -> Vec<Rect> {
    let constraints = if full {
        vec![Constraint::Length(HISTORY_PRICE_WIDTH); 5]
    } else {
        vec![
            Constraint::Length(HISTORY_CLOSE_WIDTH),
            Constraint::Length(HISTORY_CHANGE_WIDTH),
        ]
    };
    Layout::horizontal(std::iter::once(Constraint::Min(0)).chain(constraints))
        .spacing(1)
        .split(area)
        .to_vec()
}

/// A price history region: its heading, its rule and a dim note that `enter` opens the selected
/// Unit's prices view, which draws them.
fn render_price_region(frame: &mut Frame<'_>, area: Rect, heading: &str, c: &Colours) {
    let [heading_row, rule, note] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(0),
    ])
    .areas(area);
    render_heading(frame, heading_row, heading, "", c);
    frame.render_widget(Block::new().borders(Borders::BOTTOM), rule);
    frame.render_widget(
        Paragraph::new(Span::styled(msg::tui_units_price_history_open(), c.muted()))
            .wrap(Wrap { trim: true }),
        note,
    );
}

/// The keys box (bottom right): the page's hints for the selected row's table, each chord bold
/// and its action dim, then the `:` commands that act on the page from the command line.
fn render_keybind_hints(frame: &mut Frame<'_>, area: Rect, hints: &[lib_shell::Hint], c: &Colours) {
    let command_hints = [
        msg::tui_units_command_new(),
        msg::tui_units_command_edit(),
        msg::tui_units_command_price(),
    ];
    let rows = Layout::vertical([Constraint::Length(1); KEYBIND_HINTS_HEIGHT as usize]).split(area);

    let dim = c.muted();
    render_heading(frame, rows[0], &msg::tui_units_hints_heading(), "", c);
    frame.render_widget(Block::new().borders(Borders::BOTTOM), rows[1]);

    // The hints fill the first row and carry on to the second, breaking only between hints.
    let bold = Style::default().add_modifier(Modifier::BOLD);
    let width = usize::from(area.width);
    let separator = HINT_SEPARATOR.chars().count();
    let mut lines: Vec<(Vec<Span<'_>>, usize)> = Vec::new();
    for hint in hints {
        let length = hint.chord.chars().count() + 1 + hint.action.chars().count();
        let fits = lines
            .last()
            .is_some_and(|(_, used)| *used + separator + length <= width);
        if !fits {
            lines.push((Vec::new(), 0));
        }
        let Some((spans, used)) = lines.last_mut() else {
            continue;
        };
        if *used > 0 {
            spans.push(Span::styled(HINT_SEPARATOR, dim));
            *used += separator;
        }
        spans.extend([
            Span::styled(hint.chord.as_str(), bold),
            Span::raw(" "),
            Span::styled(hint.action.as_str(), dim),
        ]);
        *used += length;
    }
    for ((spans, _), row) in lines.into_iter().zip(&rows[2..4]) {
        frame.render_widget(Paragraph::new(Line::from(spans)), *row);
    }

    for (line, row) in command_hints.iter().zip(rows.iter().skip(4)) {
        frame.render_widget(Paragraph::new(Span::styled(line.as_str(), dim)), *row);
    }
}

#[cfg(test)]
mod tests {
    use crossterm::event::KeyModifiers;
    use lib_core::configuration::KeyBindingConfig;
    use lib_units::UnitId;
    use lib_units::presenter::UnitsRow;
    use ratatui::{Terminal, backend::TestBackend};

    use super::*;

    fn units_view() -> UnitsView {
        crate::locale::init_for_tests();
        UnitsView::new(&UnitsSetup::sample(&KeyBindingConfig::default()))
    }

    /// The Units view reading now as the moment the Sample Ledger priced its Units, so a price's
    /// age is the same on every run.
    fn units_view_at_the_samples_pricing() -> UnitsView {
        crate::locale::init_for_tests();
        let mut setup = UnitsSetup::sample(&KeyBindingConfig::default());
        // A fixed Clock reads midday UTC on its day as now, which is the moment
        // `lib_database::seed::sample_priced_at` prices the sample at.
        setup.clock = lib_core::Clock::fixed(crate::units::SAMPLE_DAY);
        UnitsView::new(&setup)
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn render(view: &UnitsView, width: u16, height: u16) -> String {
        let c = Colours::default();
        let mut terminal =
            Terminal::new(TestBackend::new(width, height)).expect("test backend should initialise");
        terminal
            .draw(|frame| view.view(frame, frame.area(), WindowSize::Medium, &c))
            .expect("drawing the units view should not error");
        let buffer = terminal.backend().buffer();
        let mut text = String::new();
        for y in 0..buffer.area.height {
            for x in 0..buffer.area.width {
                text.push_str(buffer[(x, y)].symbol());
            }
            text.push('\n');
        }
        text
    }

    /// The open Dialog's footer, its last row inside the border, as drawn over a 160x40 frame.
    fn dialog_footer(view: &UnitsView) -> String {
        let c = Colours::default();
        let mut terminal =
            Terminal::new(TestBackend::new(160, 40)).expect("test backend should initialise");
        terminal
            .draw(|frame| view.render_dialog(frame, frame.area(), &c))
            .expect("drawing the dialog should not error");
        let buffer = terminal.backend().buffer();
        let rows: Vec<String> = (0..buffer.area.height)
            .map(|y| {
                (0..buffer.area.width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect()
            })
            .collect();
        // The footer is the row above the window's bottom border, the last bordered row.
        let bottom = rows
            .iter()
            .rposition(|row| row.contains('\u{2514}'))
            .expect("a dialog is drawn");
        rows[bottom - 1]
            .trim()
            .trim_matches('\u{2502}')
            .trim()
            .to_string()
    }

    fn rebound(command: &str, chord: &str) -> UnitsView {
        crate::locale::init_for_tests();
        let mut config = KeyBindingConfig::default();
        config
            .bindings
            .insert(command.to_string(), chord.to_string());
        UnitsView::new(&UnitsSetup::sample(&config))
    }

    #[test]
    fn a_dialog_footer_names_only_the_keys_it_takes() {
        let mut view = units_view();
        view.handle_key(key(KeyCode::Char('n')));
        assert_eq!(
            dialog_footer(&view),
            "enter Add \u{b7} tab next field \u{b7} up/down choose \u{b7} esc cancel"
        );
        view.handle_key(key(KeyCode::Esc));

        view.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_VAS)));
        view.handle_key(key(KeyCode::Char('d')));
        let footer = dialog_footer(&view);
        assert!(footer.ends_with("esc cancel"), "{footer}");
        assert!(!footer.contains("next field"), "{footer}");
        assert!(!footer.contains("choose"), "{footer}");
    }

    #[test]
    fn rebinding_a_dialog_key_changes_its_footer_and_the_key() {
        let mut view = rebound(lib_viper::keymap::BACK, "ctrl+h");
        view.handle_key(key(KeyCode::Char('n')));
        assert!(
            dialog_footer(&view).ends_with("ctrl+h cancel"),
            "{}",
            dialog_footer(&view)
        );

        view.handle_key(key(KeyCode::Esc));
        assert!(view.dialog_open(), "esc no longer cancels");
        view.handle_key(KeyEvent::new(KeyCode::Char('h'), KeyModifiers::CONTROL));
        assert!(!view.dialog_open(), "ctrl+h cancels");

        let mut view = rebound(lib_viper::keymap::NEXT_FIELD, "ctrl+n");
        view.handle_key(key(KeyCode::Char('n')));
        assert!(dialog_footer(&view).contains("ctrl+n next field"));
    }

    #[test]
    fn a_bound_key_reaches_the_presenter() {
        let mut view = units_view();
        let first = view.view_model().units[0].id;

        assert_eq!(view.handle_key(key(KeyCode::Char('j'))), Some(Action::NoOp));

        let selected = view
            .view_model()
            .units
            .iter()
            .find(|unit| unit.selected)
            .map(|unit| unit.id);
        assert_ne!(
            selected,
            Some(first),
            "j moves the selection off the first Unit"
        );
    }

    #[test]
    fn an_unbound_key_falls_through_to_the_shell() {
        let mut view = units_view();
        assert_eq!(view.handle_key(key(KeyCode::Char('z'))), None);
    }

    #[test]
    fn n_opens_a_dialog_and_esc_closes_it() {
        let mut view = units_view();
        view.handle_key(key(KeyCode::Char('n')));
        assert!(view.dialog_open());
        assert!(view.view_model().open_dialog.is_some());

        view.handle_key(key(KeyCode::Esc));
        assert!(!view.dialog_open());
        assert!(
            view.view_model().open_dialog.is_none(),
            "the page is told it closed"
        );
    }

    #[test]
    fn draws_both_tables_and_the_selected_units_summary() {
        let view = units_view();
        let text = render(&view, 96, 30);
        let model = view.view_model();

        for unit in &model.units {
            assert!(text.contains(&unit.code), "{} missing:\n{text}", unit.code);
        }
        assert!(text.contains("PRICE SOURCES"), "{text}");
        assert!(text.contains("SUMMARY"), "{text}");
        let selected = model
            .units
            .iter()
            .find(|unit| unit.selected)
            .expect("one is selected");
        assert!(
            text.contains(&selected.name),
            "the summary names it:\n{text}"
        );
    }

    #[test]
    fn last_draws_each_units_last_price_and_the_summary_its_age() {
        let mut view = units_view_at_the_samples_pricing();
        let row = |text: &str, code: &str| {
            text.lines()
                .find(|line| line.trim_start().starts_with(code))
                .map(str::to_string)
                .unwrap_or_default()
        };
        let text = render(&view, 128, 40);
        assert!(text.contains("LAST"), "{text}");
        assert!(row(&text, "BTC").contains("148,212.40 AUD"), "{text}");
        assert!(row(&text, "VAS").contains('—'), "{text}");
        let summary_last = |text: &str| {
            text.lines()
                .find(|line| line.contains("\u{2502} Last "))
                .map(str::to_string)
                .unwrap_or_default()
        };
        assert!(summary_last(&text).contains('—'), "AUD has none:\n{text}");

        view.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_BTC)));
        let text = render(&view, 128, 40);
        assert!(
            summary_last(&text).contains("148,212.40 AUD  5 minutes ago"),
            "the summary adds its age:\n{text}"
        );
    }

    #[test]
    fn the_keys_box_draws_the_page_hints() {
        let view = units_view();
        let text = render(&view, 160, 30);
        for hint in view.view_model().hints {
            assert!(
                text.contains(&hint.action),
                "{} missing:\n{text}",
                hint.action
            );
        }
    }

    #[test]
    fn the_price_history_regions_point_at_the_prices_view() {
        // At Medium's reference width the note fits one line; at the 96-column floor it wraps.
        let text = render(&units_view(), 128, 30);
        assert!(text.contains("WEEKLY CLOSE"), "{text}");
        assert!(text.contains("WEEKLY PRICES"), "{text}");
        assert!(
            text.contains(&msg::tui_units_price_history_open()),
            "{text}"
        );
    }

    /// The Units View with btc's prices view open through `enter`.
    fn prices_of_btc() -> UnitsView {
        let mut view = units_view();
        view.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_BTC)));
        view.handle_key(key(KeyCode::Enter));
        view
    }

    #[test]
    fn enter_on_a_unit_opens_its_prices_view_drawn_from_the_presenter() {
        let view = prices_of_btc();
        let model = view.prices_view_model().expect("enter opens it");
        let text = render(&view, 120, 50);

        assert!(text.contains("BTC · Bitcoin · prices"), "{text}");
        assert!(text.contains(&model.window), "{text}");
        assert!(text.contains("WEEKLY CLOSE"), "{text}");
        assert!(text.contains("WEEKLY PRICES"), "{text}");
        for fact in &model.facts {
            assert!(
                text.contains(&fact.value),
                "{} missing:\n{text}",
                fact.label
            );
        }
        assert!(
            text.contains(&model.rows[0].label),
            "the newest week:\n{text}"
        );
        assert!(text.contains(&model.rows[0].close), "{text}");
        assert!(text.contains('\u{2588}'), "candles are drawn:\n{text}");
        assert!(
            !text.contains("PRICE SOURCES"),
            "the page's tables give way:\n{text}"
        );
    }

    #[test]
    fn brackets_step_the_window_and_back_returns_to_the_page_on_the_same_row() {
        let mut view = prices_of_btc();
        view.handle_key(key(KeyCode::Char('[')));
        let earlier = view.prices_view_model().expect("still open");
        // A month back is four or five weeks depending on the sample's day (five on Monday
        // 2 Nov 2026), and the seed's 52 weeks end at the current one, so the earlier window
        // holds that many fewer rows. The Presenter's own tests pin the day.
        let today = crate::units::SAMPLE_DAY;
        let a_month_back = today.add_months(-1);
        let weeks_back = lib_units::WeeklyPrice::week_of(a_month_back)
            .days_until(lib_units::WeeklyPrice::week_of(today))
            / 7;
        assert_eq!(earlier.rows.len() as i64, 52 - i64::from(weeks_back));
        view.handle_key(key(KeyCode::Char(']')));
        assert_eq!(view.prices_view_model().expect("open").rows.len(), 52);

        assert!(view.back(), "back closes the prices view, not the View");
        assert!(!view.prices_open());
        let selected = view
            .view_model()
            .units
            .into_iter()
            .find(|unit| unit.selected);
        assert_eq!(selected.map(|unit| unit.code).as_deref(), Some("BTC"));
        assert!(!view.back(), "a second back is the Shell's");
    }

    #[test]
    fn a_unit_with_no_prices_shows_the_empty_state() {
        let mut view = units_view();
        view.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_VAS)));
        view.handle_key(key(KeyCode::Enter));
        let text = render(&view, 120, 50);
        assert!(text.contains("VAS has no weekly prices yet."), "{text}");
    }

    #[test]
    fn p_in_the_prices_view_sets_a_priced_by_hand_units_price_and_the_table_shows_it() {
        let mut view = units_view();
        view.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_VAS)));
        view.handle_key(key(KeyCode::Enter));
        view.handle_key(key(KeyCode::Char('p')));
        assert!(view.dialog_open());
        for ch in "42".chars() {
            view.handle_key(key(KeyCode::Char(ch)));
        }
        view.handle_key(key(KeyCode::Enter));

        assert!(!view.dialog_open());
        let model = view
            .prices_view_model()
            .expect("the prices view stays open");
        assert_eq!(model.rows[0].close, "42.00");
    }

    #[test]
    fn the_prices_hints_end_with_back() {
        let view = prices_of_btc();
        let hints = view.hints("esc").expect("the prices view names its keys");
        assert_eq!(hints.last(), Some(&("esc".to_string(), "back".to_string())));
        assert!(hints.contains(&("[".to_string(), "earlier".to_string())));
        assert_eq!(
            units_view().hints("esc"),
            None,
            "the page keeps the Shell's"
        );
    }

    #[test]
    fn the_selection_scrolls_into_view_in_a_short_frame() {
        assert_eq!(scroll_offset(Some(2), 5), 0);
        assert_eq!(scroll_offset(Some(5), 5), 1);
        assert_eq!(scroll_offset(None, 5), 0);
    }

    /// The Units View docked at X-Large with btc selected, as TUI-055 draws it.
    fn docked_on_btc() -> UnitsView {
        let mut view = units_view();
        view.set_window_size(WindowSize::XLarge);
        view.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_BTC)));
        view
    }

    /// Selects btc, which an Account holds, and deactivates it through `d` and `enter`.
    fn deactivate_btc(view: &mut UnitsView) {
        view.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_BTC)));
        view.handle_key(key(KeyCode::Char('d')));
        view.handle_key(key(KeyCode::Enter));
        assert!(!view.dialog_open(), "enter confirms the Deactivate Dialog");
    }

    #[test]
    fn at_x_large_the_pane_docks_with_btcs_groups_then_activity() {
        let view = docked_on_btc();
        let text = render(&view, 256, 72);
        for heading in ["UNIT", "PRICE SOURCES", "ACCOUNTS", "ACTIVITY"] {
            assert!(text.contains(heading), "{heading} missing:\n{text}");
        }
        assert!(
            text.lines()
                .any(|line| line.trim_end().ends_with("\u{2502} PRICE")),
            "PRICE missing:\n{text}"
        );
        assert!(text.contains("BTC · Bitcoin"), "the UNIT title:\n{text}");
        for figure in ["Precision", "Week change", "52w range"] {
            assert!(text.contains(figure), "{figure} missing:\n{text}");
        }
        assert!(text.contains("e Edit unit"), "the Unit's keys:\n{text}");
        assert!(
            text.contains("o Open source"),
            "o opens the linked source:\n{text}"
        );
        assert!(
            text.contains("tab Price sources"),
            "tab reaches the source:\n{text}"
        );
        assert!(
            !text.contains("Edit source"),
            "e on a Unit edits the Unit, so the pane doesn't offer it:\n{text}"
        );
        assert!(
            text.contains("This session's Units outcomes"),
            "ACTIVITY's note, wrapped:\n{text}"
        );
    }

    #[test]
    fn at_x_large_p_on_a_priced_by_hand_unit_sets_its_price_and_the_pane_shows_it() {
        let mut view = units_view();
        view.set_window_size(WindowSize::XLarge);
        view.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_VAS)));
        assert!(
            render(&view, 256, 72).contains("p Set price"),
            "the Unit's keys"
        );

        view.handle_key(key(KeyCode::Char('p')));
        for ch in "42".chars() {
            view.handle_key(key(KeyCode::Char(ch)));
        }
        view.handle_key(key(KeyCode::Enter));

        assert!(!view.dialog_open(), "enter confirms Set price");
        let text = render(&view, 256, 72);
        assert!(text.contains("42.00 AUD"), "the last price:\n{text}");
        assert!(text.contains("Set the price of VAS"), "ACTIVITY:\n{text}");
    }

    #[test]
    fn a_price_source_selected_swaps_the_groups() {
        let mut view = docked_on_btc();
        view.handle_key(key(KeyCode::Tab));
        view.send_to_sources(PriceSourcesTableEvent::Select(lib_prices::COINGECKO));
        let text = render(&view, 256, 72);
        assert!(text.contains("VALUES"), "{text}");
        assert!(!text.contains("ACCOUNTS"), "{text}");
        assert!(text.contains("ACTIVITY"), "{text}");
    }

    /// The selected source's name and Unit's code, whichever table has focus.
    fn selections(view: &UnitsView) -> (String, String) {
        let unit = view
            .view_model()
            .units
            .into_iter()
            .find(|unit| unit.selected)
            .map(|unit| unit.code)
            .unwrap_or_default();
        let source = view
            .sources_view_model()
            .sources
            .into_iter()
            .find(|source| source.selected)
            .map(|source| source.name)
            .unwrap_or_default();
        (unit, source)
    }

    #[test]
    fn tab_crosses_between_the_tables_and_each_keeps_its_selection_at_its_edges() {
        let mut view = units_view();
        view.handle_key(key(KeyCode::Char('G')));
        view.handle_key(key(KeyCode::Char('j')));
        assert_eq!(
            selections(&view).0,
            "VAS",
            "j stops at the Units table's last row"
        );

        view.handle_key(key(KeyCode::Tab));
        assert_eq!(view.focused(), Table::PriceSources);
        view.handle_key(key(KeyCode::Char('k')));
        assert_eq!(selections(&view), ("VAS".into(), "CoinGecko".into()));
        view.handle_key(key(KeyCode::Char('j')));

        view.handle_key(key(KeyCode::Tab));
        assert_eq!(view.focused(), Table::Units);
        assert_eq!(
            selections(&view),
            ("VAS".into(), "Frankfurter".into()),
            "each table keeps its selection"
        );
    }

    #[test]
    fn o_on_a_unit_focuses_the_price_sources_table_on_its_source() {
        let mut view = docked_on_btc();
        view.handle_key(key(KeyCode::Tab));
        view.handle_key(key(KeyCode::Char('G')));
        view.handle_key(key(KeyCode::Tab));

        view.handle_key(key(KeyCode::Char('o')));

        assert_eq!(view.focused(), Table::PriceSources);
        assert_eq!(selections(&view).1, "CoinGecko");
        let text = render(&view, 256, 72);
        assert!(text.contains("VALUES"), "the table's pane:\n{text}");
    }

    #[test]
    fn below_x_large_nothing_docks() {
        let mut view = units_view();
        view.set_window_size(WindowSize::Large);
        assert!(view.view_model().pane.is_none());
        assert!(!render(&view, 171, 53).contains("ACTIVITY"));
    }

    #[test]
    fn crossing_x_large_tells_the_page_each_way() {
        let mut view = units_view();
        view.set_window_size(WindowSize::XLarge);
        view.set_window_size(WindowSize::XLarge);
        assert!(view.view_model().docked);
        view.set_window_size(WindowSize::Large);
        assert!(!view.view_model().docked);
        view.set_window_size(WindowSize::Medium);
        assert!(!view.view_model().docked);
    }

    #[test]
    fn at_x_large_an_outcome_lands_in_activity_and_raises_no_toast() {
        let mut view = units_view();
        view.set_window_size(WindowSize::XLarge);
        deactivate_btc(&mut view);

        assert_eq!(view.take_toasts(), vec![]);
        let activity = view.view_model().activity;
        assert_eq!(activity.len(), 1, "{activity:?}");
        let text = render(&view, 256, 72);
        assert!(text.contains(&activity[0].text), "{text}");
    }

    #[test]
    fn below_x_large_an_outcome_still_toasts() {
        let mut view = units_view();
        view.set_window_size(WindowSize::Large);
        deactivate_btc(&mut view);

        let toasts = view.take_toasts();
        assert_eq!(toasts.len(), 1, "{toasts:?}");
        assert_eq!(toasts[0].0, ToastKind::Success);
        assert!(view.view_model().activity.is_empty());
    }

    #[test]
    fn title_is_units_and_prices() {
        let view = units_view();
        assert_eq!(view.title(), "Units & prices");
        assert_eq!(view.id(), ViewId::Units);
    }
}
