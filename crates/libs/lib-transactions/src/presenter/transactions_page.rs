//! The Transactions page (`docs/ux/desktop-mockups/03-transactions/README.md`'s 4a): the table of
//! Transactions newest first, narrowed by the applied filters and the Search, with the count line,
//! the chip row, the footer's totals and the status line's legend. It holds the filter popover's
//! Presenter while the popover is open and sends it the popover's events, as the Bills page sends
//! each tab its own.
//!
//! - **Selection** is a position in the rows shown, moved through `lib-list-cursor` and clamped
//!   wherever it is read. A half page is what the Client measures its viewport to hold.
//! - **Search** is typed live: each key narrows the rows and puts the selection back on the first.
//!   Keeping it leaves the text; clearing it empties it. A Search left open when the page is left
//!   is closed when the page is entered again, its text kept.
//! - **Hand-offs:** a revealed Transaction is selected with the date range widened to reach it,
//!   and nothing else filtering it out; one that has gone leaves the page as it was. A filtered
//!   hand-off (an Account's, a Payee's, a Tag's, a Budget Category's) starts from the first row.
//! - **Not yet built:** `Enter`, `e` and `n` say so on the status line, since there is no
//!   Transaction form yet.
//! - **Display Preferences** are handed to it ([`PagePresenter::display`]): each
//!   row's status marks and the legend follow the Status glyphs, and the view model carries the
//!   Row density for the Client to size its rows by.
//! - **Keys:** it owns its keymaps, built from `[keybindings]` ([`PagePresenter::rebind`]):
//!   the page's, the popover's while it is open (its Filter mode), and none while the Search is
//!   open (its Search mode), where every key types ([`PagePresenter::typed`]).
//!
//! The rows are read from the ports each time the view model is built, so a write any module makes
//! shows on the next draw.

use lib_core::CategoryRef;
use lib_core::PayeeRef;
use std::collections::HashSet;

use lib_core::Date;
use lib_core::Total;
use lib_core::{AccountId, Clock, DateStyle, HexColor, Money, PayeeId, TagId, TransactionId};
use lib_list_cursor::Step;
use lib_locale::format::{AmountStyle, format_amount, format_date};
use lib_toast::{Notice, Notify};
use lib_viper::display::{PageDisplay, RowDensity, StatusGlyphs, flag_glyph};
use lib_viper::keymap::{
    EDIT, KeyBindingConfig, KeyBound, Keymap, MOVE_DOWN, MOVE_UP, NEW, SEARCH, SELECT,
};
use lib_viper::presenter::{PageMode, PagePresenter, Presenter, TextKey};
use lib_viper::text_field::{TextEdit, TextField};
use lib_viper::view::{Hint, TextFieldView, count};

use super::filter::{
    ChipField, ChipView, FilterEvent, FilterOutcome, FilterPresenter, FilterViewModel,
};
use super::glyphs::{status_glyph, status_legend};
use crate::keymap::{FILTER, transactions_filter_keymap, transactions_page_keymap};
use crate::protocols::{SharedPorts, TransactionsPorts};
use crate::query::{TransactionFilters, Visible, query};
use crate::{Transaction, TransactionTag, msg};

/// The mark for an empty Payee or Tags cell.
pub const EMPTY_CELL: &str = "\u{2014}";

/// What the page is told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransactionsPageEvent {
    /// A movement of the selection.
    Move(Step),
    /// A click on row `n` of the rows shown.
    Select(usize),
    /// `Enter`, `n` (and **add transaction**) and `e`: not yet built.
    Open,
    New,
    Edit,
    /// `d`: delete the selected Transaction. Not built yet: the Presenter does nothing, and the
    /// Desktop lists the Command Unavailable as not yet built.
    Delete,
    /// `i`: bring a statement's lines in. The Presenter does nothing: the Import step is the
    /// Import module's, so the Client opens it.
    Import,
    /// `f` (`None`) or a click on a chip: the filter popover on a draft of the applied filters.
    OpenFilter(Option<ChipField>),
    /// An event for the open filter popover; nothing while it is closed.
    Filter(FilterEvent),
    /// The `✕` on an accent chip: just that filter back to its default.
    ClearChip(ChipField),
    /// **clear filters**: every filter back to the defaults. The Search is left alone.
    ClearFilters,
    /// `/` or a click on the search box.
    StartSearch,
    /// A character typed into the open Search, and `Backspace` on it.
    SearchType(char),
    SearchBackspace,
    /// An edit to the Search's query: a paste, a cut, select all, the caret and word keys, the
    /// mouse.
    SearchEdit(TextEdit),
    /// `Enter` in the Search: leaves it, keeping the text.
    KeepSearch,
    /// `Esc` in the Search: leaves it, emptying the text.
    ClearSearch,
    /// A hand-off from another View: Transaction `id`, selected, the date range widened to reach
    /// it.
    RevealTransaction(TransactionId),
    /// A hand-off from an Account: its Transactions this year.
    RevealAccount(AccountId),
    /// A hand-off from a Payee: its Transactions this year.
    RevealPayee(PayeeId),
    /// A hand-off from a Tag: its Transactions this year.
    RevealTag(TagId),
    /// A hand-off with its own filters, from the first row.
    ShowFiltered(TransactionFilters),
    /// The page became the destination.
    Entered,
}

/// The TAGS cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TagsCell {
    /// No Split carries a Tag: the cell shows [`EMPTY_CELL`].
    None,
    /// The first Tag as a chip (with its colour, if it has one), and how many further Tags follow.
    Chips {
        first: String,
        color: Option<HexColor>,
        more: usize,
    },
}

/// One row of the table, every cell formatted, its status marks in the Status glyphs Preference.
#[derive(Debug, Clone, PartialEq)]
pub struct RowView {
    pub id: TransactionId,
    /// The Status mark: `○`, `◐` or `●`, or their ascii fallbacks.
    pub status_glyph: String,
    /// The Flagged mark, on a flagged Transaction only.
    pub flag_glyph: Option<String>,
    pub date: String,
    pub account: String,
    pub payee: String,
    pub category: String,
    pub tags: TagsCell,
    pub amount: String,
    pub amount_negative: bool,
    /// `None` when the running total does not exist (mixed Units); the cell is blank.
    pub running: Option<String>,
    pub running_negative: bool,
}

/// The footer's grand total, formatted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FooterTotal {
    /// No rows are shown.
    Empty,
    /// One Unit: the figure (`negative` selects the negative token) and the Unit's code.
    Single {
        unit: String,
        negative: bool,
        text: String,
    },
    /// The rows shown span more than one Unit, so there is no sum.
    Mixed,
}

/// The footer bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FooterView {
    /// `8 of 96 groceries transactions shown`.
    pub label: String,
    pub total: FooterTotal,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TransactionsPageViewModel {
    /// `700 transactions across 4 accounts`: the whole Ledger, and how many Accounts hold it.
    pub count_line: String,
    pub chips: Vec<ChipView>,
    /// A filter differs from the default, so **clear filters** has something to do.
    pub filters_changed: bool,
    /// The Search box, with its caret and selection; its placeholder shows while it is empty.
    pub search: TextFieldView,
    /// The Search is open, so the box shows a caret.
    pub searching: bool,
    pub rows: Vec<RowView>,
    /// A position in `rows`, clamped: `0` when there are none.
    pub selected: usize,
    pub footer: FooterView,
    /// The status line's legend: the open popover's, else the page's.
    pub hints: Vec<Hint>,
    /// The status line's glyph legend, on its right: `○ open · ◐ cleared · ● reconciled · ⚑ flagged`.
    pub legend: String,
    /// The Row density Preference, which the Client sizes every row by.
    pub density: RowDensity,
    /// The filter popover, while it is open.
    pub filter: Option<FilterViewModel>,
}

/// The three keymaps `keymaps` builds, named so a swapped pair cannot compile at a call site.
struct Keymaps {
    page: Keymap<TransactionsPageEvent>,
    filter: Keymap<TransactionsPageEvent>,
    search: Keymap<TransactionsPageEvent>,
}

pub struct TransactionsPagePresenter {
    ports: SharedPorts,
    /// Today, which the default filters and a date typed as `today` read.
    clock: Clock,
    keymap: Keymap<TransactionsPageEvent>,
    /// The popover's keys, read while it is open.
    filter_keymap: Keymap<TransactionsPageEvent>,
    /// The keys while the Search is open: none, so every key types.
    search_keymap: Keymap<TransactionsPageEvent>,
    /// A position in the rows shown, clamped wherever it is read.
    selected: usize,
    /// How far a half-page move steps.
    half_page: usize,
    filters: TransactionFilters,
    /// The Search's query, refusing control characters, so a paste narrows as typing does.
    search: TextField,
    searching: bool,
    /// The filter popover, `Some` while it is open.
    filter: Option<FilterPresenter>,
    date_style: Option<DateStyle>,
    glyphs: StatusGlyphs,
    density: RowDensity,
}

impl TransactionsPagePresenter {
    /// The page on its first row, filtered to the defaults (this year), its keys under `config`.
    pub fn new(ports: SharedPorts, clock: Clock, config: &KeyBindingConfig) -> Self {
        let filters = TransactionFilters::defaults(clock.today());
        let keymaps = Self::keymaps(config);
        Self {
            ports,
            clock,
            keymap: keymaps.page,
            search_keymap: keymaps.search,
            filter_keymap: keymaps.filter,
            selected: 0,
            half_page: lib_list_cursor::HALF_PAGE,
            filters,
            search: TextField::single_line(""),
            searching: false,
            filter: None,
            date_style: None,
            glyphs: StatusGlyphs::default(),
            density: RowDensity::default(),
        }
    }

    /// The page's keymap, the popover's and the Search's (the page's with no keys), all under
    /// `config`, so `new` and `rebind` build them the same way.
    fn keymaps(config: &KeyBindingConfig) -> Keymaps {
        let page = transactions_page_keymap(config);
        let search = page.scoped(|_| false);
        Keymaps {
            page,
            filter: transactions_filter_keymap(config),
            search,
        }
    }

    /// How many rows a half-page move steps: what the Client measures half its viewport to hold.
    /// Never zero.
    pub fn set_half_page(&mut self, rows: usize) {
        self.half_page = rows.max(1);
    }

    /// The selected position, clamped to the rows shown.
    pub fn selected(&self) -> usize {
        self.selected.min(self.row_count().saturating_sub(1))
    }

    /// The Row density Preference, for the Client to measure a half page by.
    pub fn density(&self) -> RowDensity {
        self.density
    }

    /// The table filtered to `filters` from its first row, with no Search or draft left over.
    fn show_filtered(&mut self, filters: TransactionFilters) {
        self.filters = filters;
        self.search.set_text("");
        self.searching = false;
        self.filter = None;
        self.selected = 0;
    }

    /// Transaction `id`, selected, on the default filters with the date range widened to reach
    /// it; nothing for a Transaction that has gone.
    fn reveal(&mut self, id: TransactionId, today: Date) {
        let Some(date) = self
            .ports
            .borrow()
            .all_transactions()
            .into_iter()
            .find(|transaction| transaction.id == id)
            .map(|transaction| transaction.date)
        else {
            return;
        };
        let mut filters = TransactionFilters::defaults(today);
        filters.from = filters.from.map(|from| from.min(date));
        filters.to = filters.to.map(|to| to.max(date));
        self.show_filtered(filters);
        let ports = self.ports.borrow();
        let transactions = newest_first(&*ports);
        self.selected = query(&*ports, &transactions, &self.filters, self.search.text())
            .rows
            .iter()
            .position(|row| row.transaction.id == id)
            .unwrap_or(0);
    }

    /// How many rows the filters and Search leave.
    fn row_count(&self) -> usize {
        let ports = self.ports.borrow();
        let transactions = newest_first(&*ports);
        query(&*ports, &transactions, &self.filters, self.search.text())
            .rows
            .len()
    }
}

impl Presenter for TransactionsPagePresenter {
    type Event = TransactionsPageEvent;
    type ViewModel = TransactionsPageViewModel;
    type Router<'r> = dyn Notify + 'r;

    /// While the popover is open it takes its own events and the page takes only a hand-off, the
    /// page entered again and the Preferences; everything else waits until it closes.
    fn handle(&mut self, event: TransactionsPageEvent, router: &mut Self::Router<'_>) {
        if let Some(filter) = self.filter.as_mut() {
            match event {
                TransactionsPageEvent::Filter(event) => {
                    match filter.handle(event) {
                        Some(FilterOutcome::Applied(filters)) => {
                            self.filters = filters;
                            self.filter = None;
                            self.selected = 0;
                        }
                        Some(FilterOutcome::Cancelled) => self.filter = None,
                        None => {}
                    }
                    return;
                }
                // A hand-off, or the page entered again, closes the popover, its draft discarded.
                TransactionsPageEvent::RevealTransaction(_)
                | TransactionsPageEvent::RevealAccount(_)
                | TransactionsPageEvent::RevealPayee(_)
                | TransactionsPageEvent::RevealTag(_)
                | TransactionsPageEvent::ShowFiltered(_)
                | TransactionsPageEvent::Entered => self.filter = None,
                // The popover is modal: nothing else on the page is reached while it is open.
                _ => return,
            }
        }
        let today = self.clock.today();
        match event {
            TransactionsPageEvent::Move(step) => {
                let len = self.row_count();
                let at = self.selected.min(len.saturating_sub(1));
                self.selected = lib_list_cursor::step_by(at, len, step, self.half_page);
            }
            TransactionsPageEvent::Select(index) => self.selected = index,
            TransactionsPageEvent::Open => {
                router.notify(Notice::Status(msg::transactions_open_not_yet_built()));
            }
            TransactionsPageEvent::New => {
                router.notify(Notice::Status(msg::transactions_add_not_yet_built()));
            }
            TransactionsPageEvent::Edit => {
                router.notify(Notice::Status(msg::transactions_edit_not_yet_built()));
            }
            // Not built (#1593): the Desktop lists Delete Unavailable, and opens the Import step
            // itself.
            TransactionsPageEvent::Delete | TransactionsPageEvent::Import => {}
            // A chip clicked while the Search is open leaves the Search, its text kept, as `Enter`
            // would: the popover's mode takes the Search's place.
            TransactionsPageEvent::OpenFilter(chip) => {
                self.searching = false;
                self.filter = Some(FilterPresenter::open(
                    &*self.ports.borrow(),
                    &self.filters,
                    chip,
                    today,
                    self.date_style,
                ));
            }
            TransactionsPageEvent::Filter(_) => {}
            TransactionsPageEvent::ClearChip(chip) => {
                FilterPresenter::clear_chip(&mut self.filters, chip, today);
                self.selected = 0;
            }
            TransactionsPageEvent::ClearFilters => {
                FilterPresenter::clear_all(&mut self.filters, today);
                self.selected = 0;
            }
            TransactionsPageEvent::StartSearch => self.searching = true,
            TransactionsPageEvent::SearchType(ch) => self.edit_search(TextEdit::Insert(ch)),
            TransactionsPageEvent::SearchBackspace => self.edit_search(TextEdit::Backspace),
            TransactionsPageEvent::SearchEdit(edit) => self.edit_search(edit),
            TransactionsPageEvent::KeepSearch => self.searching = false,
            TransactionsPageEvent::ClearSearch => {
                self.search.set_text("");
                self.searching = false;
                self.selected = 0;
            }
            TransactionsPageEvent::RevealTransaction(id) => self.reveal(id, today),
            TransactionsPageEvent::RevealAccount(id) => {
                self.show_filtered(TransactionFilters::for_account(today, id));
            }
            TransactionsPageEvent::RevealPayee(id) => {
                self.show_filtered(TransactionFilters::for_payee(today, id));
            }
            TransactionsPageEvent::RevealTag(id) => {
                self.show_filtered(TransactionFilters::for_tag(today, id));
            }
            TransactionsPageEvent::ShowFiltered(filters) => self.show_filtered(filters),
            TransactionsPageEvent::Entered => self.searching = false,
        }
    }

    fn view_model(&self) -> TransactionsPageViewModel {
        let ports = self.ports.borrow();
        let transactions = newest_first(&*ports);
        let visible = query(&*ports, &transactions, &self.filters, self.search.text());
        let rows = rows(&*ports, &visible, self.date_style, self.glyphs);
        let today = self.clock.today();
        TransactionsPageViewModel {
            count_line: count_line(&transactions),
            chips: FilterPresenter::chips(&*ports, &self.filters, today, self.date_style),
            filters_changed: !self.filters.is_default(today),
            search: self.search_field(),
            searching: self.searching,
            selected: self.selected.min(rows.len().saturating_sub(1)),
            footer: footer(&*ports, &visible, &self.filters),
            rows,
            hints: match &self.filter {
                Some(_) => FilterPresenter::legend(&self.filter_keymap),
                None => self.page_hints(),
            },
            legend: status_legend(self.glyphs),
            density: self.density,
            filter: self.filter.as_ref().map(FilterPresenter::view_model),
        }
    }
}

/// The page opens no Dialog yet, so no outcome lands on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransactionsOutcome {}

impl PagePresenter for TransactionsPagePresenter {
    type Outcome = TransactionsOutcome;

    /// The page opens no Dialog, so there is nothing to tell it.
    fn dialog_closed(_outcome: Option<TransactionsOutcome>) -> Option<TransactionsPageEvent> {
        None
    }

    /// The popover's keys while it is open, none while the Search is (every key types), else the
    /// page's.
    fn keymap(&self) -> &Keymap<TransactionsPageEvent> {
        if self.filter.is_some() {
            &self.filter_keymap
        } else if self.searching {
            &self.search_keymap
        } else {
            &self.keymap
        }
    }

    /// The page's keys, then the popover's.
    fn bindings(&self) -> Vec<KeyBound<'_>> {
        self.keymap
            .bindings()
            .chain(self.filter_keymap.bindings())
            .collect()
    }

    /// The page's, the Search's and the popover's keymaps, an open popover's included.
    fn rebind(&mut self, keys: &KeyBindingConfig) {
        let keymaps = Self::keymaps(keys);
        self.keymap = keymaps.page;
        self.filter_keymap = keymaps.filter;
        self.search_keymap = keymaps.search;
    }

    /// The dates' style, the status marks and legend in the glyphs, and the rows spaced at the
    /// density. An open popover's draft dates follow the style, so what was typed still reads as
    /// meant, and the rows behind it redraw.
    fn display(&mut self, display: &PageDisplay) {
        self.date_style = display.date_style;
        self.glyphs = display.glyphs;
        self.density = display.density;
        if let Some(filter) = self.filter.as_mut() {
            filter.set_date_style(display.date_style);
        }
    }

    /// In the Search, typing filters live, `Backspace` edits and `Enter` keeps the text; in the
    /// popover, a key its keymap leaves is the focused field's typing.
    fn typed(&self, key: TextKey) -> Option<TransactionsPageEvent> {
        if self.filter.is_some() {
            return match key {
                TextKey::Text(TextEdit::Insert(ch)) => {
                    Some(TransactionsPageEvent::Filter(FilterEvent::Type(ch)))
                }
                TextKey::Text(TextEdit::Backspace) => {
                    Some(TransactionsPageEvent::Filter(FilterEvent::Backspace))
                }
                TextKey::Text(edit) => Some(TransactionsPageEvent::Filter(FilterEvent::Edit(edit))),
                TextKey::Enter { .. } | TextKey::Tab { .. } => None,
            };
        }
        if !self.searching {
            return None;
        }
        match key {
            TextKey::Text(TextEdit::Insert(ch)) if !ch.is_control() => {
                Some(TransactionsPageEvent::SearchType(ch))
            }
            TextKey::Text(TextEdit::Backspace) => Some(TransactionsPageEvent::SearchBackspace),
            TextKey::Enter { .. } => Some(TransactionsPageEvent::KeepSearch),
            TextKey::Text(TextEdit::Insert(_)) | TextKey::Tab { .. } => None,
            TextKey::Text(edit) => Some(TransactionsPageEvent::SearchEdit(edit)),
        }
    }

    /// The focused text field: the popover's focused text box while it is open, else the Search
    /// box while the Search is open.
    fn text_field(&self) -> Option<TextFieldView> {
        match &self.filter {
            Some(filter) => filter.text_field(),
            None => self.searching.then(|| self.search_field()),
        }
    }

    /// The popover is the Filter mode, taking the Search's place when opened over it.
    fn mode(&self) -> Option<PageMode> {
        if self.filter.is_some() {
            Some(PageMode::Filter)
        } else if self.searching {
            Some(PageMode::Search)
        } else {
            None
        }
    }
}

impl TransactionsPagePresenter {
    /// An edit to the query while the Search is open; a change puts the selection back on the
    /// first row, as typing does.
    fn edit_search(&mut self, edit: TextEdit) {
        if !self.searching {
            return;
        }
        let before = self.search.text().to_owned();
        self.search.edit(edit);
        if self.search.text() != before {
            self.selected = 0;
        }
    }

    /// The Search box as drawn, focused while the Search is open.
    fn search_field(&self) -> TextFieldView {
        self.search.view(
            lib_locale::msg::hint_search(),
            msg::transactions_search_placeholder(),
            self.searching,
        )
    }

    /// The page's legend, its chords read from the keymap so an override shows.
    fn page_hints(&self) -> Vec<Hint> {
        let chord = |command: &str| self.keymap.hint_chord(command);
        vec![
            Hint::new(
                self.keymap.hint_chords(&[MOVE_DOWN, MOVE_UP]),
                msg::transactions_hint_row(),
            ),
            Hint::new(chord(SELECT), msg::transactions_hint_open()),
            Hint::new(chord(EDIT), msg::transactions_hint_edit()),
            Hint::new(chord(NEW), msg::transactions_hint_add()),
            Hint::new(chord(SEARCH), msg::transactions_hint_search()),
            Hint::new(chord(FILTER), msg::transactions_hint_filter()),
        ]
    }
}

/// Every Transaction, newest first and the later id first on one day, as the table lists them.
fn newest_first(ports: &dyn TransactionsPorts) -> Vec<Transaction> {
    let mut transactions = ports.all_transactions();
    transactions.sort_by(|a, b| b.date.cmp(&a.date).then(b.id.cmp(&a.id)));
    transactions
}

/// `700 transactions across 4 accounts`: the whole Ledger, and how many Accounts hold any of it.
fn count_line(transactions: &[Transaction]) -> String {
    let accounts: HashSet<AccountId> = transactions.iter().map(|t| t.account_id).collect();
    msg::transactions_count_line(count(transactions.len()), count(accounts.len()))
}

/// An amount at its own places, as `(is_negative, text)`; `signed` puts a `+` before income.
fn amount(money: &Money, signed: bool) -> (bool, String) {
    let style = if signed {
        AmountStyle::own().with_plus()
    } else {
        AmountStyle::own()
    };
    let formatted = format_amount(money, style);
    (formatted.is_negative, formatted.text)
}

/// Every row shown, formatted, with dates in `date_style` and status marks in `glyphs`.
fn rows(
    ports: &dyn TransactionsPorts,
    visible: &Visible<'_>,
    date_style: Option<DateStyle>,
    glyphs: StatusGlyphs,
) -> Vec<RowView> {
    let accounts = ports.transaction_accounts();
    let categories = ports.transaction_categories();
    let payees = ports.transaction_payees();
    let tags = ports.transaction_tags();
    visible
        .rows
        .iter()
        .map(|row| {
            let transaction = row.transaction;
            let (amount_negative, amount_text) = amount(&row.amount, true);
            let (running_negative, running) = match &row.running {
                Some(running) => {
                    let (negative, text) = amount(running, false);
                    (negative, Some(text))
                }
                None => (false, None),
            };
            RowView {
                id: transaction.id,
                status_glyph: status_glyph(&transaction.status, glyphs).to_string(),
                flag_glyph: transaction
                    .is_flagged
                    .then(|| flag_glyph(glyphs).to_string()),
                date: format_date(transaction.date, date_style),
                account: accounts
                    .iter()
                    .find(|account| account.id == transaction.account_id)
                    .map(|account| account.name.clone())
                    .unwrap_or_default(),
                payee: payee_summary(transaction, &payees),
                category: category_summary(transaction, &categories),
                tags: tags_summary(transaction, &tags),
                amount: amount_text,
                amount_negative,
                running,
                running_negative,
            }
        })
        .collect()
}

/// The PAYEE cell: the first Payee among the Splits, then `+N` for each further *different* Payee.
fn payee_summary(transaction: &Transaction, payees: &[PayeeRef]) -> String {
    let ids: Vec<PayeeId> = transaction
        .splits
        .iter()
        .filter_map(|split| split.payee_id)
        .collect();
    let Some(&first) = ids.first() else {
        return EMPTY_CELL.to_string();
    };
    let name = payees
        .iter()
        .find(|payee| payee.id == first)
        .map_or(EMPTY_CELL, |payee| payee.name.as_str());
    let mut others: Vec<PayeeId> = ids.into_iter().filter(|id| *id != first).collect();
    others.sort_unstable();
    others.dedup();
    if others.is_empty() {
        name.to_string()
    } else {
        format!("{name} +{}", others.len())
    }
}

/// The CATEGORY cell: the leaf's own name for one Split, `split · N` for several.
fn category_summary(transaction: &Transaction, categories: &[CategoryRef]) -> String {
    match transaction.splits.as_slice() {
        [only] => categories
            .iter()
            .find(|category| category.id == only.category_id)
            .map_or_else(|| EMPTY_CELL.to_string(), |category| category.name.clone()),
        several => msg::transactions_split_summary(&several.len().to_string()),
    }
}

/// The TAGS cell: the union of every Split's Tags in first-seen order.
fn tags_summary(transaction: &Transaction, tags: &[TransactionTag]) -> TagsCell {
    let mut ids: Vec<TagId> = Vec::new();
    for split in &transaction.splits {
        for id in &split.tag_ids {
            if !ids.contains(id) {
                ids.push(*id);
            }
        }
    }
    let found: Vec<&TransactionTag> = ids
        .iter()
        .filter_map(|id| tags.iter().find(|tag| tag.id == *id))
        .collect();
    match found.split_first() {
        None => TagsCell::None,
        Some((first, rest)) => TagsCell::Chips {
            first: first.name.clone(),
            color: first.color.clone(),
            more: rest.len(),
        },
    }
}

/// The footer for the rows shown: `N of M`, naming a Category filter's Category, and the total.
fn footer(
    ports: &dyn TransactionsPorts,
    visible: &Visible<'_>,
    filters: &TransactionFilters,
) -> FooterView {
    let category = filters
        .category
        .and_then(|id| {
            ports
                .transaction_categories()
                .into_iter()
                .find(|category| category.id == id)
        })
        .map(|category| format!("{} ", category.name.to_lowercase()))
        .unwrap_or_default();
    let total = match &visible.total {
        Total::Empty => FooterTotal::Empty,
        Total::Mixed => FooterTotal::Mixed,
        Total::Single { unit, amount: sum } => {
            let (negative, text) = amount(sum, false);
            FooterTotal::Single {
                unit: unit.clone(),
                negative,
                text,
            }
        }
    };
    FooterView {
        label: msg::transactions_footer(
            count(visible.ledger_size),
            &visible.rows.len().to_string(),
            &category,
        ),
        total,
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use lib_core::configuration::KeyBindingConfig;
    use lib_core::{CategoryId, TransactionStatus, UnitId};

    use super::*;
    use crate::Split;
    use crate::TransactionRepository;
    use crate::fake::{InMemoryPorts, InMemoryTransactions};
    use crate::keymap::RESET_FILTERS;
    use crate::presenter::FilterField;
    use crate::presenter::test_support::*;
    use lib_core::UnitRef;
    use lib_viper::keymap::{BACK, NEXT_FIELD};
    use lib_viper::text_field::TextEdit;

    const SHOP: TransactionId = TransactionId::seed(1);
    const RENT: TransactionId = TransactionId::seed(2);
    const TRIP: TransactionId = TransactionId::seed(3);
    const REFUND: TransactionId = TransactionId::seed(4);
    const LAST_YEAR: TransactionId = TransactionId::seed(5);

    fn split(amount: &str, category: CategoryId, payee: Option<PayeeId>, tags: &[TagId]) -> Split {
        Split {
            amount: amount.parse().expect("an amount"),
            category_id: category,
            payee_id: payee,
            tag_ids: tags.to_vec(),
        }
    }

    fn transaction(
        id: TransactionId,
        date: Date,
        account: AccountId,
        status: TransactionStatus,
        description: &str,
        splits: Vec<Split>,
    ) -> Transaction {
        Transaction {
            id,
            date,
            account_id: account,
            status,
            is_flagged: false,
            description: Some(description.to_string()),
            splits,
        }
    }

    /// Four Transactions this year and one last year, in no particular order, as a port lists them.
    fn sample() -> InMemoryPorts {
        let mut reads = reads();
        reads.units = vec![UnitRef {
            id: UnitId::SEED_AUD,
            code: "AUD".to_string(),
            name: "Australian Dollar".to_string(),
            is_active: true,
            precision: 2,
        }];
        let transactions = vec![
            transaction(
                RENT,
                Date::ymd(2026, 9, 10),
                EVERYDAY,
                TransactionStatus::Cleared,
                "rent",
                vec![split("-1200.00", HOUSING, None, &[])],
            ),
            transaction(
                SHOP,
                Date::ymd(2026, 9, 18),
                EVERYDAY,
                TransactionStatus::Open,
                "weekly shop",
                vec![split("-50.00", GROCERIES, Some(WOOLWORTHS), &[])],
            ),
            transaction(
                LAST_YEAR,
                Date::ymd(2025, 6, 1),
                EVERYDAY,
                TransactionStatus::Reconciled,
                "last year",
                vec![split("-10.00", HOUSING, None, &[])],
            ),
            transaction(
                TRIP,
                Date::ymd(2026, 8, 1),
                WALLET,
                TransactionStatus::Reconciled,
                "trip",
                vec![
                    split("-20.00", GROCERIES, Some(WOOLWORTHS), &[WORK_TRIP]),
                    split("-5.00", HOUSING, None, &[WORK_TRIP]),
                ],
            ),
            transaction(
                REFUND,
                Date::ymd(2026, 3, 2),
                EVERYDAY,
                TransactionStatus::Open,
                "refund",
                vec![split("100.00", FOOD, None, &[])],
            ),
        ];
        InMemoryPorts {
            transactions: InMemoryTransactions { transactions },
            reads,
        }
    }

    struct Page {
        ports: Rc<RefCell<InMemoryPorts>>,
        presenter: TransactionsPagePresenter,
        notices: Vec<Notice>,
    }

    impl Page {
        fn new() -> Self {
            Self::with_keys(&KeyBindingConfig::default())
        }

        fn with_keys(config: &KeyBindingConfig) -> Self {
            locale();
            let (ports, shared) = sample().shared();
            let presenter = TransactionsPagePresenter::new(shared, Clock::fixed(today()), config);
            Self {
                ports,
                presenter,
                notices: Vec::new(),
            }
        }

        fn send(&mut self, event: TransactionsPageEvent) {
            self.presenter.handle(event, &mut self.notices);
        }

        fn view(&self) -> TransactionsPageViewModel {
            self.presenter.view_model()
        }

        /// The ids of the rows shown, in order.
        fn ids(&self) -> Vec<TransactionId> {
            self.view().rows.iter().map(|row| row.id).collect()
        }

        fn selected_id(&self) -> TransactionId {
            let view = self.view();
            view.rows[view.selected].id
        }

        fn search(&mut self, text: &str) {
            self.send(TransactionsPageEvent::StartSearch);
            for ch in text.chars() {
                self.send(TransactionsPageEvent::SearchType(ch));
            }
        }
    }

    #[test]
    fn the_page_opens_on_this_year_newest_first_on_the_first_row() {
        let page = Page::new();

        assert_eq!(page.ids(), [SHOP, RENT, TRIP, REFUND]);
        let view = page.view();
        assert_eq!(view.selected, 0);
        assert!(!view.filters_changed);
        assert_eq!(view.count_line, "5 transactions across 2 accounts");
    }

    #[test]
    fn a_row_reads_its_cells_with_splits_summarised() {
        let page = Page::new();
        let view = page.view();

        let shop = &view.rows[0];
        assert_eq!(shop.account, "Everyday");
        assert_eq!(shop.payee, "Woolworths");
        assert_eq!(shop.category, "Groceries");
        assert_eq!(shop.tags, TagsCell::None);
        assert_eq!(shop.amount, "\u{2212}50.00");
        assert!(shop.amount_negative);
        let trip = &view.rows[2];
        assert_eq!(trip.category, "split \u{b7} 2");
        assert_eq!(
            trip.tags,
            TagsCell::Chips {
                first: "work-trip".to_string(),
                color: None,
                more: 0
            }
        );
        let rent = &view.rows[1];
        assert_eq!(rent.payee, EMPTY_CELL);
        let refund = &view.rows[3];
        assert_eq!(refund.amount, "+100.00", "income is signed");
        assert!(!refund.amount_negative);
    }

    #[test]
    fn filters_and_search_narrow_the_rows() {
        let mut page = Page::new();

        page.send(TransactionsPageEvent::ShowFiltered(
            TransactionFilters::for_account(today(), WALLET),
        ));
        assert_eq!(page.ids(), [TRIP]);

        page.send(TransactionsPageEvent::ClearFilters);
        page.search("wool");
        assert_eq!(page.ids(), [SHOP, TRIP], "Search matches a Payee's name");
        page.send(TransactionsPageEvent::SearchBackspace);
        page.send(TransactionsPageEvent::SearchBackspace);
        page.send(TransactionsPageEvent::SearchBackspace);
        page.send(TransactionsPageEvent::SearchBackspace);
        page.search("rent");
        assert_eq!(page.ids(), [RENT], "and a description");
        assert_eq!(page.view().search.text, "rent");
    }

    #[test]
    fn a_paste_narrows_the_search_drops_control_characters_and_replaces_a_selection() {
        let mut page = Page::new();
        assert_eq!(page.presenter.text_field(), None, "the Search is closed");
        page.send(TransactionsPageEvent::StartSearch);
        let edit = |page: &Page, edit| {
            page.presenter
                .typed(TextKey::Text(edit))
                .expect("the Search takes a text edit")
        };

        let paste = edit(&page, TextEdit::Paste("re\u{7}nt".into()));
        page.send(paste);
        assert_eq!(page.view().search.text, "rent", "the bell is dropped");
        assert_eq!(page.ids(), [RENT], "the paste narrows as typing does");
        let field = page.presenter.text_field().expect("the Search is focused");
        assert_eq!(field.caret, 4);

        let select_all = edit(&page, TextEdit::SelectAll);
        page.send(select_all);
        let replace = edit(&page, TextEdit::Paste("wool".into()));
        page.send(replace);
        assert_eq!(page.view().search.text, "wool", "the selection is replaced");

        page.send(TransactionsPageEvent::ClearSearch);
        assert_eq!(page.view().search.text, "");
        assert_eq!(
            page.presenter.typed(TextKey::Text(TextEdit::SelectAll)),
            None
        );
    }

    #[test]
    fn a_paste_and_a_selection_replace_in_the_filter_popover_s_focused_text_field() {
        let mut page = Page::new();
        page.send(TransactionsPageEvent::OpenFilter(None));
        page.send(TransactionsPageEvent::Filter(FilterEvent::Focus(
            FilterField::Payee,
        )));
        let edit = |page: &Page, edit| {
            page.presenter
                .typed(TextKey::Text(edit))
                .expect("the popover takes a text edit")
        };

        let paste = edit(&page, TextEdit::Paste("wo\u{7}ol".into()));
        page.send(paste);
        let field = page.presenter.text_field().expect("the Payee is focused");
        assert_eq!(field.text, "wool");
        let select_all = edit(&page, TextEdit::SelectAll);
        page.send(select_all);
        let replace = edit(&page, TextEdit::Paste("wool".into()));
        page.send(replace);
        assert_eq!(
            page.presenter.text_field().map(|field| field.text),
            Some("wool".to_string())
        );

        page.send(TransactionsPageEvent::Filter(FilterEvent::Focus(
            FilterField::Account,
        )));
        assert_eq!(page.presenter.text_field(), None, "a select has no text");
        page.send(TransactionsPageEvent::Filter(FilterEvent::Focus(
            FilterField::Payee,
        )));
        page.send(TransactionsPageEvent::Filter(FilterEvent::Apply));
        assert_eq!(page.ids(), [SHOP, TRIP], "the pasted Payee applies");
    }

    #[test]
    fn the_filter_popover_drafts_until_apply_and_takes_the_page_s_events_while_open() {
        let mut page = Page::new();
        page.send(TransactionsPageEvent::Move(Step::Next));

        page.send(TransactionsPageEvent::OpenFilter(None));
        assert!(page.view().filter.is_some());
        page.send(TransactionsPageEvent::Filter(FilterEvent::Focus(
            FilterField::Payee,
        )));
        for ch in "wool".chars() {
            page.send(TransactionsPageEvent::Filter(FilterEvent::Type(ch)));
        }
        page.send(TransactionsPageEvent::Move(Step::Next));
        assert_eq!(page.ids().len(), 4, "the draft filters nothing yet");
        assert_eq!(page.view().selected, 1, "the page is out of reach");

        page.send(TransactionsPageEvent::Filter(FilterEvent::Apply));

        let view = page.view();
        assert!(view.filter.is_none());
        assert!(view.filters_changed);
        assert!(view.chips[2].active, "the payee chip turns accent");
        assert_eq!(page.ids(), [SHOP, TRIP]);
        assert_eq!(view.selected, 0, "applying starts from the first row");
    }

    #[test]
    fn cancel_discards_the_draft_and_a_chip_clear_resets_only_its_filter() {
        let mut page = Page::new();
        page.send(TransactionsPageEvent::OpenFilter(Some(ChipField::Payee)));
        page.send(TransactionsPageEvent::Filter(FilterEvent::Type('x')));
        page.send(TransactionsPageEvent::Filter(FilterEvent::Cancel));
        assert!(page.view().filter.is_none());
        assert!(!page.view().filters_changed);

        let mut filters = TransactionFilters::for_account(today(), EVERYDAY);
        filters.payee = "wool".to_string();
        page.send(TransactionsPageEvent::ShowFiltered(filters));
        assert_eq!(page.ids(), [SHOP]);
        page.send(TransactionsPageEvent::ClearChip(ChipField::Account));
        assert_eq!(page.ids(), [SHOP, TRIP]);
        assert!(page.view().filters_changed, "the payee filter stays");
    }

    #[test]
    fn the_selection_moves_by_rows_ends_and_half_pages_and_stays_in_range() {
        let mut page = Page::new();
        page.presenter.set_half_page(2);

        page.send(TransactionsPageEvent::Move(Step::Prev));
        assert_eq!(page.view().selected, 0, "the first row is the top");
        page.send(TransactionsPageEvent::Move(Step::Next));
        assert_eq!(page.selected_id(), RENT);
        page.send(TransactionsPageEvent::Move(Step::Last));
        assert_eq!(page.selected_id(), REFUND);
        page.send(TransactionsPageEvent::Move(Step::Next));
        assert_eq!(page.selected_id(), REFUND, "the last row is the bottom");
        page.send(TransactionsPageEvent::Move(Step::First));
        page.send(TransactionsPageEvent::Move(Step::HalfPageDown));
        assert_eq!(page.view().selected, 2);
        page.send(TransactionsPageEvent::Move(Step::HalfPageUp));
        assert_eq!(page.view().selected, 0);

        page.send(TransactionsPageEvent::Select(3));
        page.search("rent");
        assert_eq!(page.view().selected, 0, "typing starts from the first row");
    }

    #[test]
    fn a_reveal_widens_the_date_range_and_selects_the_transaction() {
        let mut page = Page::new();
        page.search("zzz");
        page.send(TransactionsPageEvent::KeepSearch);

        page.send(TransactionsPageEvent::RevealTransaction(LAST_YEAR));

        let view = page.view();
        assert_eq!(view.search.text, "", "the Search is cleared");
        assert_eq!(page.selected_id(), LAST_YEAR);
        assert_eq!(page.ids(), [SHOP, RENT, TRIP, REFUND, LAST_YEAR]);
        assert!(view.chips[4].active, "the date chip shows the wider range");
    }

    #[test]
    fn a_reveal_of_a_transaction_that_has_gone_leaves_the_page_as_it_was() {
        let mut page = Page::new();
        page.send(TransactionsPageEvent::Move(Step::Next));
        page.ports
            .borrow_mut()
            .transactions
            .delete_transaction(LAST_YEAR);
        let before = page.view();

        page.send(TransactionsPageEvent::RevealTransaction(LAST_YEAR));

        assert_eq!(page.view(), before);
    }

    #[test]
    fn a_payee_or_tag_hand_off_filters_on_the_presenters_own_day() {
        let mut page = Page::new();
        let (payee, tag) = (PayeeId::new(), TagId::new());

        page.send(TransactionsPageEvent::RevealPayee(payee));
        assert_eq!(
            page.presenter.filters,
            TransactionFilters::for_payee(today(), payee)
        );

        page.send(TransactionsPageEvent::RevealTag(tag));
        assert_eq!(
            page.presenter.filters,
            TransactionFilters::for_tag(today(), tag)
        );
    }

    #[test]
    fn a_filtered_hand_off_starts_from_the_first_row_with_no_search_or_draft() {
        let mut page = Page::new();
        page.search("e");
        page.send(TransactionsPageEvent::KeepSearch);
        page.send(TransactionsPageEvent::Move(Step::Last));
        page.send(TransactionsPageEvent::OpenFilter(None));

        page.send(TransactionsPageEvent::RevealAccount(EVERYDAY));

        let view = page.view();
        assert_eq!(view.selected, 0);
        assert_eq!(view.search.text, "");
        assert!(view.filter.is_none());
        assert_eq!(page.ids(), [SHOP, RENT, REFUND]);
    }

    #[test]
    fn the_footer_counts_the_rows_and_totals_them_with_a_running_balance() {
        let mut page = Page::new();
        let view = page.view();
        assert_eq!(view.footer.label, "4 of 5 transactions shown");
        assert_eq!(
            view.footer.total,
            FooterTotal::Single {
                unit: "AUD".to_string(),
                negative: true,
                text: "\u{2212}1,175.00".to_string(),
            }
        );
        let running: Vec<_> = view.rows.iter().map(|row| row.running.clone()).collect();
        assert_eq!(
            running,
            [
                Some("\u{2212}50.00".to_string()),
                Some("\u{2212}1,250.00".to_string()),
                Some("\u{2212}1,275.00".to_string()),
                Some("\u{2212}1,175.00".to_string()),
            ]
        );

        let mut groceries = TransactionFilters::defaults(today());
        groceries.category = Some(GROCERIES);
        page.send(TransactionsPageEvent::ShowFiltered(groceries));
        let view = page.view();
        assert_eq!(view.footer.label, "2 of 5 groceries transactions shown");
        assert_eq!(
            view.rows[1].amount, "\u{2212}20.00",
            "only the matching Split"
        );
    }

    #[test]
    fn rows_in_more_than_one_unit_have_no_total_or_running_balance() {
        let mut page = Page::new();
        page.ports.borrow_mut().reads.accounts[1].unit = UnitId::SEED_BTC;

        let view = page.view();
        assert_eq!(view.footer.total, FooterTotal::Mixed);
        assert!(view.rows.iter().all(|row| row.running.is_none()));

        page.search("zzz");
        assert_eq!(page.view().footer.total, FooterTotal::Empty);
    }

    /// The Display Preferences with ISO dates, the rest at their defaults.
    fn iso() -> PageDisplay {
        PageDisplay {
            date_style: Some(DateStyle::Iso),
            ..PageDisplay::default()
        }
    }

    #[test]
    fn a_date_style_formats_the_dates() {
        let mut page = Page::new();

        page.presenter.display(&iso());

        assert_eq!(page.view().rows[0].date, "2026-09-18");
    }

    #[test]
    fn the_status_marks_and_legend_follow_the_display_preferences() {
        let mut page = Page::new();
        let view = page.view();
        assert_eq!(view.rows[0].status_glyph, "\u{25cb}", "the shop is Open");
        assert_eq!(view.rows[1].status_glyph, "\u{25d0}", "the rent is Cleared");
        assert_eq!(view.rows[0].flag_glyph, None, "nothing is flagged");
        assert_eq!(view.legend, status_legend(StatusGlyphs::Unicode));
        assert_eq!(view.density, RowDensity::Regular);

        page.presenter.display(&PageDisplay {
            glyphs: StatusGlyphs::AsciiFallback,
            density: RowDensity::Compact,
            ..PageDisplay::default()
        });

        let view = page.view();
        assert_eq!(view.rows[0].status_glyph, "-");
        assert_eq!(view.rows[1].status_glyph, "o");
        assert_eq!(
            view.legend,
            "- open \u{b7} o cleared \u{b7} x reconciled \u{b7} ! flagged"
        );
        assert_eq!(view.density, RowDensity::Compact);
        assert_eq!(page.presenter.density(), RowDensity::Compact);
    }

    #[test]
    fn a_flagged_row_carries_the_flag_in_the_chosen_glyphs() {
        let mut page = Page::new();
        page.ports.borrow_mut().transactions.transactions[0].is_flagged = true;
        let flagged = |page: &Page| {
            page.view()
                .rows
                .iter()
                .find(|row| row.id == RENT)
                .and_then(|row| row.flag_glyph.clone())
        };
        assert_eq!(flagged(&page).as_deref(), Some("\u{2691}"));

        page.presenter.display(&PageDisplay {
            glyphs: StatusGlyphs::AsciiFallback,
            ..PageDisplay::default()
        });
        assert_eq!(flagged(&page).as_deref(), Some("!"));
    }

    #[test]
    fn a_display_change_reaches_the_rows_behind_an_open_popover() {
        let mut page = Page::new();
        page.send(TransactionsPageEvent::OpenFilter(None));

        page.presenter.display(&PageDisplay {
            glyphs: StatusGlyphs::AsciiFallback,
            density: RowDensity::Roomy,
            ..PageDisplay::default()
        });

        let view = page.view();
        assert!(view.filter.is_some(), "the popover stays open");
        assert_eq!(view.rows[0].status_glyph, "-");
        assert_eq!(view.density, RowDensity::Roomy);
    }

    #[test]
    fn enter_n_and_e_answer_that_they_are_not_yet_built() {
        let mut page = Page::new();

        page.send(TransactionsPageEvent::Open);
        page.send(TransactionsPageEvent::New);
        page.send(TransactionsPageEvent::Edit);

        assert_eq!(
            page.notices,
            [
                Notice::Status("open transaction \u{2014} not yet built".to_string()),
                Notice::Status("add transaction \u{2014} not yet built".to_string()),
                Notice::Status("edit transaction \u{2014} not yet built".to_string()),
            ]
        );
    }

    #[test]
    fn keep_holds_the_search_text_clear_empties_it_and_entering_closes_it() {
        let mut page = Page::new();
        page.search("rent");

        page.send(TransactionsPageEvent::KeepSearch);
        assert!(!page.view().searching);
        assert_eq!(page.ids(), [RENT]);
        page.send(TransactionsPageEvent::SearchType('x'));
        assert_eq!(
            page.view().search.text,
            "rent",
            "a closed Search takes no typing"
        );

        page.send(TransactionsPageEvent::StartSearch);
        page.send(TransactionsPageEvent::Entered);
        let view = page.view();
        assert!(!view.searching, "a Search left open closes on entering");
        assert_eq!(view.search.text, "rent");

        page.send(TransactionsPageEvent::StartSearch);
        page.send(TransactionsPageEvent::ClearSearch);
        assert_eq!(page.view().search.text, "");
        assert_eq!(page.ids().len(), 4);
    }

    #[test]
    fn a_renamed_payee_shows_on_the_next_view_model() {
        let page = Page::new();
        page.ports.borrow_mut().reads.payees[0].name = "Woolies".to_string();

        assert_eq!(page.view().rows[0].payee, "Woolies");
    }

    #[test]
    fn the_legend_reads_its_chords_from_the_keymap() {
        let mut config = KeyBindingConfig::default();
        config
            .bindings
            .insert("transactions.filter".to_string(), "F".to_string());
        let page = Page::with_keys(&config);

        let hints: Vec<(String, String)> = page
            .view()
            .hints
            .into_iter()
            .map(|hint| (hint.chord, hint.action))
            .collect();
        let pair = |chord: &str, action: &str| (chord.to_string(), action.to_string());
        assert_eq!(
            hints,
            [
                pair("j/k", "row"),
                pair("enter", "open"),
                pair("e", "edit"),
                pair("n", "add"),
                pair("/", "search"),
                pair("F", "filter"),
            ]
        );
    }

    fn legend_pairs(hints: Vec<Hint>) -> Vec<(String, String)> {
        hints
            .into_iter()
            .map(|hint| (hint.chord, hint.action))
            .collect()
    }

    #[test]
    fn the_open_popover_names_its_keys_and_the_closed_page_its_own() {
        let mut page = Page::new();
        let closed = legend_pairs(page.view().hints);
        assert_eq!(closed[0].1, "row");

        page.send(TransactionsPageEvent::OpenFilter(None));

        let commands: Vec<&str> = page
            .view()
            .filter
            .expect("open")
            .frame
            .hints
            .iter()
            .flat_map(|hint| hint.commands.iter().copied())
            .collect();
        assert_eq!(commands, [NEXT_FIELD, SELECT, BACK, RESET_FILTERS]);
        let pair = |chord: &str, action: &str| (chord.to_string(), action.to_string());
        assert_eq!(
            legend_pairs(page.view().hints),
            [
                pair("tab", "next field"),
                pair("enter", "apply"),
                pair("esc", "cancel"),
                pair("F", "reset"),
            ]
        );

        page.send(TransactionsPageEvent::Filter(FilterEvent::Cancel));
        assert_eq!(legend_pairs(page.view().hints), closed);
    }

    #[test]
    fn an_override_of_a_dialog_command_or_of_reset_shows_in_the_popover_legend() {
        let mut config = KeyBindingConfig::default();
        config
            .bindings
            .insert(NEXT_FIELD.to_string(), "ctrl+n".to_string());
        config
            .bindings
            .insert(RESET_FILTERS.to_string(), "ctrl+x".to_string());
        let mut page = Page::with_keys(&config);
        page.send(TransactionsPageEvent::OpenFilter(None));

        let chords: Vec<String> = page
            .view()
            .hints
            .into_iter()
            .map(|hint| hint.chord)
            .collect();

        assert_eq!(chords, ["ctrl+n", "enter", "esc", "ctrl+x"]);
    }

    #[test]
    fn the_popover_s_keymap_and_typing_reach_it_only_while_it_is_open() {
        let mut page = Page::new();
        let reset = Some(TransactionsPageEvent::Filter(FilterEvent::Reset));
        assert_ne!(page.presenter.keymap().event("F"), reset, "closed");
        assert_eq!(
            page.presenter.typed(TextKey::Text(TextEdit::Insert('x'))),
            None
        );
        page.send(TransactionsPageEvent::OpenFilter(None));
        page.send(TransactionsPageEvent::Filter(FilterEvent::Focus(
            FilterField::Payee,
        )));
        assert_eq!(page.presenter.mode(), Some(PageMode::Filter));
        let typed = page
            .presenter
            .typed(TextKey::Text(TextEdit::Insert('x')))
            .expect("typing");
        page.send(typed);

        assert_eq!(
            page.presenter.keymap().event("ctrl+q"),
            None,
            "not bound there"
        );
        let reset = page.presenter.keymap().event("F").expect("reset");
        page.send(reset);

        assert_eq!(page.view().filter.expect("open").payee.text, "");
    }

    #[test]
    fn the_popover_legend_renders_in_the_pseudo_locale() {
        locale();
        lib_locale::with_locale(lib_locale::Locale::EnXa, || {
            let mut page = Page::new();
            page.send(TransactionsPageEvent::OpenFilter(None));
            for hint in page.view().hints {
                assert!(hint.action.starts_with('['), "{}", hint.action);
            }
        });
    }

    #[test]
    fn a_chip_opened_over_the_search_leaves_it_with_its_text_kept() {
        let mut page = Page::new();
        page.search("rent");

        page.send(TransactionsPageEvent::OpenFilter(Some(ChipField::Payee)));
        page.send(TransactionsPageEvent::Filter(FilterEvent::Cancel));

        let view = page.view();
        assert!(!view.searching, "the popover took the Search's place");
        assert_eq!(view.search.text, "rent");
        assert_eq!(page.ids(), [RENT]);
    }

    #[test]
    fn entering_the_page_again_closes_a_popover_left_open() {
        let mut page = Page::new();
        page.send(TransactionsPageEvent::OpenFilter(None));
        page.send(TransactionsPageEvent::Filter(FilterEvent::Focus(
            FilterField::Payee,
        )));
        page.send(TransactionsPageEvent::Filter(FilterEvent::Type('x')));

        page.send(TransactionsPageEvent::Entered);

        assert!(page.view().filter.is_none());
        assert!(!page.view().filters_changed, "its draft is discarded");
    }

    #[test]
    fn a_new_date_style_reaches_the_open_popover() {
        let mut page = Page::new();
        page.send(TransactionsPageEvent::OpenFilter(Some(ChipField::Date)));

        page.presenter.display(&iso());

        let view = page.view();
        let filter = view.filter.expect("the popover stays open");
        assert_eq!(filter.from.text, "2026-01-01");
        assert_eq!(view.rows[0].date, "2026-09-18");
    }

    /// The drift test (#1630): every binding the keymap marks not yet built has no run here, so
    /// its event leaves the page as drawn and the Ledger as it was, and notifies nothing. It fails
    /// once a marked event is given a run, until its mark goes.
    #[test]
    fn every_binding_marked_not_yet_built_leaves_the_page_and_the_ledger_as_they_were() {
        let mut page = Page::new();
        lib_viper::keymap::each_marked(crate::keymap::TRANSACTIONS_PAGE_BINDINGS, 1, |binding| {
            let view = page.view();
            let rows = page.ports.borrow().clone();
            page.send(binding.event.clone());
            assert!(page.notices.is_empty(), "{} notified", binding.command);
            assert_eq!(page.view(), view, "{} changed the page", binding.command);
            assert_eq!(*page.ports.borrow(), rows, "{} wrote", binding.command);
        });
    }
}
