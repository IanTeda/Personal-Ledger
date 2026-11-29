//! The Import "match payees" step's Presenter (6e, #284): one Presenter holds the rows, the
//! selected row, the one open select, "remember" and the continue gate, and builds the snapshot
//! the View draws.
//!
//! - Moving, opening a select, choosing, `n` and toggling "remember" are state edits, using
//!   `lib-list-cursor`; only **continue** runs an Interactor ([`CommitImport`]).
//! - **Continue** is refused while any row needs review, with a status-line message; a refused
//!   commit (a missing or inactive Account, a name since taken) raises an Error Toast and writes
//!   nothing.
//! - The Payees and Categories the selects offer are read when the step opens: it is the only
//!   thing on screen, so nothing changes them under it.
//! - The open select is a `lib_viper` [`Select`] built from its row's options as it opens and
//!   dropped as it closes (ADR-0064's #1564 amendment); its highlight wraps from the last option
//!   to the first and back, as every Dialog select's does.
//! - [`ImportStepPresenter`] (`step.rs`) is the page a Client hosts: closed until `:import` opens
//!   it ([`ImportEvent::OpenStep`]), it holds this Presenter while open, and the keymap for its state.

mod step;

pub use step::{ImportStepPresenter, ImportStepViewModel};

use lib_core::CategoryId;
use lib_list_cursor::Step;
use lib_locale::format::{AmountStyle, format_amount};
use lib_payees::{Payee, PayeeCategory};
use lib_toast::{Notice, ToastKind};
use lib_viper::dialog::DialogInput;
use lib_viper::keymap::{ARROW_DOWN, ARROW_UP, BACK, MOVE_DOWN, MOVE_UP, SELECT};
use lib_viper::presenter::Presenter;
use lib_viper::select::{AnySelect, Select, SelectEvent, SelectOutcome};
use lib_viper::view::{Choice, DialogHint, SelectList, SelectView, count};

use crate::entity::{ImportRow, PayeeChoices, RowPayee, RowStatus, cleaned_name, summary};
use crate::error::Error;
use crate::interactor::{CommitImport, MatchStatement};
use crate::keymap::{CONTINUE, NEW_PAYEE, PICK_CATEGORY, PICK_PAYEE, REMEMBER};
use crate::msg;
use crate::protocols::{ImportPorts, ImportRouter};

/// Which of a row's two selects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowSelect {
    Payee,
    Category,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportEvent {
    /// `j`/`k` and the rest: the selected row, clamped at either end.
    Move(Step),
    /// A click on a row; another row's open select closes.
    SelectRow(usize),
    /// `p`/`c`: the selected row's select.
    Open(RowSelect),
    /// A click on a row's select cell: selects the row and opens it.
    OpenRow(usize, RowSelect),
    /// The open select's highlight, wrapping from the last option to the first and back.
    Highlight(Step),
    /// `enter`/`space` in an open select: chooses the highlighted option. Committing the Import is
    /// [`Continue`](Self::Continue).
    ChooseHighlighted,
    /// A click on option `index` of the open select; an option that isn't there is ignored.
    Choose(usize),
    /// `n`: the selected row creates a Payee from its cleaned name, if that name is free.
    NewPayee,
    ToggleRemember,
    Continue,
    /// `esc`: closes an open select, else leaves the step.
    Cancel,
    /// **back**: leaves the step, closing an open select on the way.
    Back,
    /// `:import`: the step opens on the statement, matched against the stored Payees. Only the
    /// step's Presenter reads it.
    OpenStep,
    /// Transactions has just become the destination: a step left open doesn't come back with it,
    /// and closes having written nothing. Only the step's Presenter reads it.
    Leave,
}

/// A row as drawn. `payee` and `category` read "choose …" until chosen, which `payee_chosen` and
/// `category_chosen` say, so a Client can mark the empty select.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowLine {
    pub raw: String,
    pub payee: String,
    pub payee_chosen: bool,
    pub category: String,
    pub category_chosen: bool,
    pub status: RowStatus,
    pub status_label: String,
    pub amount: String,
    pub negative: bool,
}

/// The one open select: its row, which select, its options and the row's current value, and its
/// list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenSelectView {
    pub row: usize,
    pub which: RowSelect,
    pub select: OpenChoices,
    pub list: SelectList,
}

/// An open select's options and the row's current value, typed by which select it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenChoices {
    /// Create (when the cleaned name is free), then every active Payee.
    Payee(SelectView<RowPayee>),
    /// "choose category…" (`None`), then the leaves.
    Category(SelectView<Option<CategoryId>>),
}

/// The open select, typed by which of the row's selects it is.
#[derive(Debug, Clone)]
enum RowChoices {
    Payee(Select<RowPayee>),
    Category(Select<Option<CategoryId>>),
}

impl RowChoices {
    fn which(&self) -> RowSelect {
        match self {
            Self::Payee(_) => RowSelect::Payee,
            Self::Category(_) => RowSelect::Category,
        }
    }

    fn select(&mut self) -> &mut dyn AnySelect {
        match self {
            Self::Payee(select) => select,
            Self::Category(select) => select,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnHeadings {
    pub raw: String,
    pub payee: String,
    pub category: String,
    pub status: String,
    pub amount: String,
}

/// The footer's figures, worded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummaryLines {
    pub rows: String,
    pub matched: String,
    pub new_payees: String,
    pub needs_review: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportViewModel {
    pub steps: Vec<String>,
    pub title: String,
    pub subline: String,
    pub columns: ColumnHeadings,
    pub rows: Vec<RowLine>,
    pub selected: usize,
    pub open_select: Option<OpenSelectView>,
    pub summary: SummaryLines,
    pub remember_label: String,
    pub remember: bool,
    pub back: String,
    pub continue_label: String,
    pub can_continue: bool,
    /// The status line's right-hand text.
    pub status: String,
    /// The keys the step takes now, in drawn order; read their chords with `lib-viper`'s
    /// [`legend`](lib_viper::view::legend).
    pub hints: Vec<DialogHint>,
}

struct OpenSelect {
    row: usize,
    select: RowChoices,
}

pub struct ImportPresenter {
    ports: ImportPorts,
    account_id: lib_core::AccountId,
    file_name: String,
    payees: Vec<Payee>,
    categories: Vec<PayeeCategory>,
    rows: Vec<ImportRow>,
    selected: usize,
    open: Option<OpenSelect>,
    /// "remember new payees' rules for next time", ticked by default as in the handoff.
    remember: bool,
}

impl ImportPresenter {
    /// The step on the source's statement, matched against the stored Payees.
    pub fn new(ports: ImportPorts) -> Self {
        let matched = MatchStatement::run(&*ports.statement, &*ports.payees.borrow());
        let payees = ports.payees.borrow().import_payees();
        let categories = ports.categories.import_categories();
        Self {
            account_id: matched.account_id,
            file_name: matched.file_name,
            rows: matched.rows,
            payees,
            categories,
            ports,
            selected: 0,
            open: None,
            remember: true,
        }
    }

    fn select_row(&mut self, index: usize) {
        if index >= self.rows.len() {
            return;
        }
        self.selected = index;
        if self.open.as_ref().is_some_and(|open| open.row != index) {
            self.open = None;
        }
    }

    fn can_continue(&self) -> bool {
        !self.rows.iter().any(ImportRow::needs_review)
    }

    /// The Payee options for `raw`'s row: create first, then every active Payee.
    fn payee_choices(&self, raw: &str) -> PayeeChoices {
        PayeeChoices::new(&self.payees, raw, create_label)
    }

    /// Row `row`'s `which` select over its options, on the row's current value and closed. A rule
    /// match is chosen as its Payee, which the options offer as an existing one.
    fn row_select(&self, row: &ImportRow, which: RowSelect) -> RowChoices {
        match which {
            RowSelect::Payee => {
                let choices = self.payee_choices(&row.raw);
                let options = choices
                    .choices
                    .into_iter()
                    .zip(choices.labels)
                    .map(|(value, label)| Choice { value, label })
                    .collect();
                let chosen = row.payee.as_ref().map(|payee| match payee {
                    RowPayee::Rule(id) => RowPayee::Existing(*id),
                    other => other.clone(),
                });
                RowChoices::Payee(Select::new(options, chosen))
            }
            RowSelect::Category => {
                let options = std::iter::once(Choice {
                    value: None,
                    label: msg::transaction_import_choose_category(),
                })
                .chain(self.categories.iter().map(|leaf| Choice {
                    value: Some(leaf.id),
                    label: leaf.label.clone(),
                }))
                .collect();
                // Nothing chosen yet opens on "choose category…", the first option.
                RowChoices::Category(Select::new(options, row.category.map(Some)))
            }
        }
    }

    /// Opens row `index`'s `which` on its current value, closing any other.
    fn open(&mut self, index: usize, which: RowSelect) {
        let Some(row) = self.rows.get(index) else {
            return;
        };
        let mut select = self.row_select(row, which);
        select.select().event(SelectEvent::Toggle);
        self.selected = index;
        self.open = select
            .select()
            .is_open()
            .then_some(OpenSelect { row: index, select });
    }

    /// Hands the open select `input`, writing the value it chose into its row on
    /// [`SelectOutcome::Changed`] and dropping it once its list has closed.
    fn on_select(&mut self, input: impl FnOnce(&mut dyn AnySelect) -> SelectOutcome) {
        let Some(mut open) = self.open.take() else {
            return;
        };
        if input(open.select.select()) == SelectOutcome::Changed {
            self.write_chosen(&open);
        }
        if open.select.select().is_open() {
            self.open = Some(open);
        }
    }

    /// Writes `open`'s chosen value into its row. Picking an existing Payee pre-fills an empty
    /// Category with its default; picking "choose category…" clears it.
    fn write_chosen(&mut self, open: &OpenSelect) {
        match &open.select {
            RowChoices::Payee(select) => {
                let Some(choice) = select.chosen().cloned() else {
                    return;
                };
                let default = choice
                    .id()
                    .and_then(|id| lib_payees::get(&self.payees, id))
                    .and_then(|payee| payee.default_category);
                if let Some(row) = self.rows.get_mut(open.row) {
                    row.payee = Some(choice);
                    if row.category.is_none() {
                        row.category = default;
                    }
                }
            }
            RowChoices::Category(select) => {
                let Some(category) = select.chosen().copied() else {
                    return;
                };
                if let Some(row) = self.rows.get_mut(open.row) {
                    row.category = category;
                }
            }
        }
    }

    fn create_new_payee(&mut self) {
        let Some(row) = self.rows.get_mut(self.selected) else {
            return;
        };
        if let Some(name) =
            cleaned_name(&row.raw).filter(|name| lib_payees::name_available(&self.payees, name))
        {
            row.payee = Some(RowPayee::Create(name));
        }
    }

    fn commit(&mut self, router: &mut (dyn ImportRouter + '_)) {
        // Read now, not at the call: the store behind the port may be the one that holds them.
        let stored = self.ports.payees.borrow().import_payees();
        let outcome = CommitImport {
            account_id: self.account_id,
            rows: self.rows.clone(),
            remember: self.remember,
        }
        .run(
            &*self.ports.accounts,
            &stored,
            &mut *self.ports.import.borrow_mut(),
        );
        match outcome {
            Ok(committed) => {
                self.open = None;
                router.notify(Notice::Changed(msg::transaction_import_changed(
                    &self.file_name,
                )));
                router.notify(Notice::Toast(
                    ToastKind::Success,
                    msg::transaction_import_done(count(committed.transactions)),
                ));
                router.close_import(Some(committed));
            }
            Err(Error::NeedsReview(pending)) => {
                router.notify(Notice::Status(msg::transaction_import_status_pending(
                    count(pending),
                )));
            }
            Err(refusal) => {
                router.notify(Notice::Toast(ToastKind::Error, refusal_text(&refusal)));
            }
        }
    }

    fn payee_label(&self, row: &ImportRow) -> String {
        match &row.payee {
            None => msg::transaction_import_choose_payee(),
            Some(RowPayee::Create(name)) => create_label(name),
            Some(RowPayee::Rule(id) | RowPayee::Existing(id)) => lib_payees::get(&self.payees, *id)
                .map(|payee| payee.name.clone())
                .unwrap_or_default(),
        }
    }

    fn category_label(&self, category: Option<CategoryId>) -> String {
        category
            .and_then(|id| self.categories.iter().find(|leaf| leaf.id == id))
            .map_or_else(msg::transaction_import_choose_category, |leaf| {
                leaf.label.clone()
            })
    }

    fn build_view_model(&self) -> ImportViewModel {
        let figures = summary(&self.rows);
        let can_continue = self.can_continue();
        let selected = self.selected.min(self.rows.len().saturating_sub(1));
        let rows = self
            .rows
            .iter()
            .map(|row| {
                let amount = format_amount(&row.amount, AmountStyle::own());
                RowLine {
                    raw: row.raw.clone(),
                    payee: self.payee_label(row),
                    payee_chosen: row.payee.is_some(),
                    category: self.category_label(row.category),
                    category_chosen: row.category.is_some(),
                    status: row.status(),
                    status_label: status_label(row.status()),
                    amount: amount.text,
                    negative: amount.is_negative,
                }
            })
            .collect();
        ImportViewModel {
            steps: vec![
                msg::transaction_import_step_upload(),
                msg::transaction_import_step_match(),
                msg::transaction_import_step_confirm(),
            ],
            title: msg::transaction_import_title(),
            subline: msg::transaction_import_subline(count(self.rows.len()), &self.file_name),
            columns: ColumnHeadings {
                raw: msg::transaction_import_column_raw(),
                payee: msg::transaction_import_column_payee(),
                category: msg::transaction_import_column_category(),
                status: msg::transaction_import_column_status(),
                amount: msg::transaction_import_column_amount(),
            },
            rows,
            selected,
            open_select: self.open_select_view(),
            summary: SummaryLines {
                rows: msg::transaction_import_summary_rows(count(figures.rows)),
                matched: msg::transaction_import_summary_matched(count(figures.rule_matched)),
                new_payees: msg::transaction_import_summary_new(count(figures.new_payees)),
                needs_review: msg::transaction_import_summary_review(count(figures.needs_review)),
            },
            remember_label: msg::transaction_import_remember(),
            remember: self.remember,
            back: msg::transaction_import_back(),
            continue_label: msg::transaction_import_continue(),
            can_continue,
            status: if can_continue {
                msg::transaction_import_status_ready()
            } else {
                msg::transaction_import_status_pending(count(figures.needs_review))
            },
            hints: self.hints(),
        }
    }

    fn open_select_view(&self) -> Option<OpenSelectView> {
        let open = self.open.as_ref()?;
        let (select, list) = match &open.select {
            RowChoices::Payee(select) => (
                OpenChoices::Payee(select.view(msg::transaction_import_column_payee(), true)),
                select.list(),
            ),
            RowChoices::Category(select) => (
                OpenChoices::Category(select.view(msg::transaction_import_column_category(), true)),
                select.list(),
            ),
        };
        Some(OpenSelectView {
            row: open.row,
            which: open.select.which(),
            select,
            list,
        })
    }

    fn hints(&self) -> Vec<DialogHint> {
        if self.open.is_some() {
            return vec![
                DialogHint::new(
                    &[ARROW_UP, ARROW_DOWN],
                    msg::transaction_import_hint_choose(),
                ),
                DialogHint::new(&[SELECT], msg::transaction_import_hint_select()),
                DialogHint::new(&[BACK], msg::transaction_import_hint_close()),
            ];
        }
        vec![
            DialogHint::new(&[MOVE_DOWN, MOVE_UP], msg::transaction_import_hint_row()),
            DialogHint::new(&[PICK_PAYEE], msg::transaction_import_hint_payee()),
            DialogHint::new(&[PICK_CATEGORY], msg::transaction_import_hint_category()),
            DialogHint::new(
                &[NEW_PAYEE],
                msg::transaction_import_hint_create_new_payee(),
            ),
            DialogHint::new(&[REMEMBER], msg::transaction_import_hint_remember_rules()),
            DialogHint::new(&[CONTINUE], msg::transaction_import_hint_continue()),
            DialogHint::new(&[BACK], msg::transaction_import_hint_back()),
        ]
    }
}

impl Presenter for ImportPresenter {
    type Event = ImportEvent;
    type ViewModel = ImportViewModel;
    type Router<'r> = dyn ImportRouter + 'r;

    fn handle(&mut self, event: ImportEvent, router: &mut Self::Router<'_>) {
        match event {
            ImportEvent::Move(step) => {
                self.selected = lib_list_cursor::step(self.selected, self.rows.len(), step);
            }
            ImportEvent::SelectRow(index) => self.select_row(index),
            ImportEvent::Open(which) => self.open(self.selected, which),
            ImportEvent::OpenRow(index, which) => self.open(index, which),
            ImportEvent::Highlight(step) => {
                let input = match step {
                    Step::Next => DialogInput::SelectNext,
                    Step::Prev => DialogInput::SelectPrevious,
                    // An open select binds only `j`/`k` and the arrows.
                    _ => return,
                };
                self.on_select(|select| select.input(input));
            }
            ImportEvent::ChooseHighlighted => {
                self.on_select(|select| select.input(DialogInput::Select));
            }
            ImportEvent::Choose(index) => {
                self.on_select(|select| select.event(SelectEvent::Choose(index)));
            }
            ImportEvent::NewPayee => self.create_new_payee(),
            ImportEvent::ToggleRemember => self.remember = !self.remember,
            ImportEvent::Continue => self.commit(router),
            ImportEvent::Cancel => {
                if self.open.take().is_none() {
                    router.close_import(None);
                }
            }
            ImportEvent::Back => {
                self.open = None;
                router.close_import(None);
            }
            // The step's own: opening and leaving are its Presenter's.
            ImportEvent::OpenStep | ImportEvent::Leave => {}
        }
    }

    fn view_model(&self) -> ImportViewModel {
        self.build_view_model()
    }
}

fn create_label(name: &str) -> String {
    msg::transaction_import_create_payee("+", name)
}

fn status_label(status: RowStatus) -> String {
    match status {
        RowStatus::RuleMatch => msg::transaction_import_status_rule_match(),
        RowStatus::NewPayee => msg::transaction_import_status_new_payee(),
        RowStatus::Matched => msg::transaction_import_status_matched(),
        RowStatus::NeedsReview => msg::transaction_import_status_needs_review(),
    }
}

/// A refused commit, worded. `NeedsReview` never gets here: it is a status-line message.
fn refusal_text(refusal: &Error) -> String {
    match refusal {
        Error::AccountGone => msg::transaction_import_error_account_gone(),
        Error::AccountInactive => msg::transaction_import_error_account_inactive(),
        Error::PayeeNameTaken(name) => msg::transaction_import_error_name_taken(name),
        Error::AliasTaken(alias) => msg::transaction_import_error_alias_taken(alias),
        Error::NeedsReview(pending) => msg::transaction_import_status_pending(count(*pending)),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chrono::NaiveDate;
    use lib_core::PayeeId;
    use lib_core::configuration::KeyBindingConfig;
    use lib_viper::view::{Hint, legend};

    use super::*;
    use crate::fake::{InMemoryImport, InMemoryImportReads, RecordingRouter, stub_ports};
    use crate::keymap::{import_keymap, import_select_keymap};
    use crate::plan::ImportCommitted;

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 9, 28).expect("a September day")
    }

    struct Harness {
        presenter: ImportPresenter,
        store: Rc<RefCell<InMemoryImport>>,
        router: RecordingRouter,
    }

    impl Harness {
        fn new() -> Self {
            let (ports, store) = stub_ports(today());
            Self::on(ports, store)
        }

        fn on(ports: ImportPorts, store: Rc<RefCell<InMemoryImport>>) -> Self {
            lib_locale::init_with_layers("en-US", &[msg::LAYER]);
            Self {
                presenter: ImportPresenter::new(ports),
                store,
                router: RecordingRouter::default(),
            }
        }

        fn send(&mut self, event: ImportEvent) {
            self.presenter.handle(event, &mut self.router);
        }

        /// Gives each row still needing review the first Category, by the keys that do it.
        fn review_every_row(&mut self) {
            let pending: Vec<usize> = self
                .presenter
                .rows
                .iter()
                .enumerate()
                .filter(|(_, row)| row.needs_review())
                .map(|(index, _)| index)
                .collect();
            for index in pending {
                self.send(ImportEvent::SelectRow(index));
                self.send(ImportEvent::Open(RowSelect::Category));
                self.send(ImportEvent::Highlight(Step::Next));
                self.send(ImportEvent::ChooseHighlighted);
            }
        }

        fn row_of(&self, raw: &str) -> usize {
            self.presenter
                .rows
                .iter()
                .position(|row| row.raw == raw)
                .expect("a seeded row")
        }
    }

    #[test]
    fn the_step_opens_on_the_seeded_statement_with_four_rows_to_review() {
        let step = Harness::new();
        let view = step.presenter.view_model();

        assert_eq!(view.rows.len(), 18);
        assert_eq!(view.selected, 0);
        assert!(view.remember, "remember is ticked by default");
        assert!(!view.can_continue);
        assert_eq!(view.summary.needs_review, "4 to review");
        assert_eq!(view.summary.matched, "14 matched by rule");
        assert_eq!(view.status, "Review 4 rows before continuing");
        assert_eq!(view.rows[0].payee, "Woolworths");
        assert_eq!(view.rows[0].status, RowStatus::RuleMatch);
        assert_eq!(view.rows[4].payee, "+ create \"Aussie Candle Co\"");
        assert_eq!(view.rows[4].category, "choose category…");
        assert_eq!(view.rows[4].status_label, "needs review");
        assert!(view.open_select.is_none());
    }

    #[test]
    fn moving_walks_the_rows_and_stops_at_either_end() {
        let mut step = Harness::new();
        step.send(ImportEvent::Move(Step::Prev));
        assert_eq!(step.presenter.view_model().selected, 0);
        step.send(ImportEvent::Move(Step::Last));
        step.send(ImportEvent::Move(Step::Next));
        assert_eq!(step.presenter.view_model().selected, 17);
        step.send(ImportEvent::SelectRow(3));
        assert_eq!(step.presenter.view_model().selected, 3);
    }

    #[test]
    fn continue_is_refused_while_a_row_needs_review_and_writes_nothing() {
        let mut step = Harness::new();
        let before = step.store.borrow().clone();

        step.send(ImportEvent::Continue);

        assert_eq!(
            step.router.notices,
            [Notice::Status(
                "Review 4 rows before continuing".to_string()
            )]
        );
        assert!(step.router.closed.is_empty());
        assert_eq!(*step.store.borrow(), before);
    }

    #[test]
    fn a_select_opens_on_the_current_value_and_a_click_chooses_an_option() {
        let mut step = Harness::new();
        let aussie = step.row_of("SP AUSSIE CANDLE CO");
        step.send(ImportEvent::OpenRow(aussie, RowSelect::Payee));

        let open = step.presenter.view_model().open_select.expect("open");
        assert_eq!((open.row, open.which), (aussie, RowSelect::Payee));
        assert_eq!(
            open.list.highlight(),
            Some(0),
            "the create option is the current value"
        );
        let OpenChoices::Payee(select) = open.select else {
            panic!("the Payee select is open");
        };
        assert_eq!(
            select.chosen,
            Some(RowPayee::Create("Aussie Candle Co".to_string()))
        );
        assert_eq!(select.options[0].label, "+ create \"Aussie Candle Co\"");

        let coles = select
            .options
            .iter()
            .position(|choice| choice.label == "Coles")
            .expect("an active Payee is offered");
        step.send(ImportEvent::Choose(coles));

        let view = step.presenter.view_model();
        assert!(view.open_select.is_none(), "choosing closes the select");
        assert_eq!(view.rows[aussie].payee, "Coles");
        assert_ne!(
            view.rows[aussie].category, "choose category…",
            "an existing Payee pre-fills its default Category"
        );
        assert_eq!(view.rows[aussie].status, RowStatus::Matched);
    }

    #[test]
    fn the_keys_of_an_open_select_move_the_highlight_choose_and_close() {
        let mut step = Harness::new();
        step.send(ImportEvent::Open(RowSelect::Category));
        let highlight = |step: &Harness| {
            step.presenter
                .view_model()
                .open_select
                .expect("open")
                .list
                .highlight()
                .expect("the list is open")
        };
        // Row 0 is Woolworths, so the select opens on its default Category.
        let opened = highlight(&step);
        assert!(opened > 0);
        step.send(ImportEvent::Highlight(Step::Next));
        step.send(ImportEvent::Highlight(Step::Next));
        assert_eq!(highlight(&step), opened + 2);

        step.send(ImportEvent::Cancel);
        let view = step.presenter.view_model();
        assert!(view.open_select.is_none());
        assert!(step.router.closed.is_empty(), "esc closed the select only");

        step.send(ImportEvent::Open(RowSelect::Category));
        step.send(ImportEvent::Highlight(Step::Next));
        step.send(ImportEvent::ChooseHighlighted);
        let chosen = step.presenter.view_model().rows[0].category.clone();
        // Option `opened + 1` is Category `opened`, the lead option being option 0.
        assert_eq!(chosen, step.presenter.categories[opened].label);

        step.send(ImportEvent::Open(RowSelect::Category));
        step.send(ImportEvent::ChooseHighlighted);
        assert_eq!(
            step.presenter.view_model().rows[0].category,
            chosen,
            "committing the highlighted current value keeps it"
        );
        step.send(ImportEvent::Open(RowSelect::Category));
        step.send(ImportEvent::Choose(0));
        assert_eq!(
            step.presenter.view_model().rows[0].category,
            "choose category…",
            "the lead option clears the Category"
        );
    }

    #[test]
    fn an_open_list_wraps_from_the_last_option_to_the_first_and_back() {
        let mut step = Harness::new();
        let aussie = step.row_of("SP AUSSIE CANDLE CO");
        let leaves = step.presenter.categories.len();
        step.send(ImportEvent::OpenRow(aussie, RowSelect::Category));
        let highlight = |step: &Harness| {
            step.presenter
                .view_model()
                .open_select
                .and_then(|open| open.list.highlight())
        };
        assert_eq!(
            highlight(&step),
            Some(0),
            "nothing chosen opens on the first"
        );

        step.send(ImportEvent::Highlight(Step::Prev));
        assert_eq!(
            highlight(&step),
            Some(leaves),
            "before the first is the last"
        );
        step.send(ImportEvent::Highlight(Step::Next));
        assert_eq!(highlight(&step), Some(0), "past the last is the first");
        step.send(ImportEvent::Highlight(Step::Prev));
        step.send(ImportEvent::ChooseHighlighted);

        assert_eq!(
            step.presenter.rows[aussie].category,
            step.presenter.categories.last().map(|leaf| leaf.id)
        );
    }

    #[test]
    fn a_choose_out_of_range_writes_nothing_and_leaves_the_list_open() {
        let mut step = Harness::new();
        let aussie = step.row_of("SP AUSSIE CANDLE CO");
        let before = step.presenter.rows[aussie].clone();
        step.send(ImportEvent::OpenRow(aussie, RowSelect::Payee));

        step.send(ImportEvent::Choose(999));

        assert_eq!(step.presenter.rows[aussie], before);
        assert!(step.presenter.view_model().open_select.is_some());
    }

    #[test]
    fn a_rule_row_opens_on_its_payee_as_an_existing_one() {
        let mut step = Harness::new();
        let Some(RowPayee::Rule(id)) = step.presenter.rows[0].payee.clone() else {
            panic!("row 0 is matched by a rule");
        };
        step.send(ImportEvent::Open(RowSelect::Payee));

        let open = step.presenter.view_model().open_select.expect("open");
        let OpenChoices::Payee(select) = open.select else {
            panic!("the Payee select is open");
        };
        assert_eq!(select.chosen, Some(RowPayee::Existing(id)));
        let row = select
            .options
            .iter()
            .position(|choice| choice.value == RowPayee::Existing(id));
        assert_eq!(open.list.highlight(), row, "it opens on that Payee's row");

        step.send(ImportEvent::ChooseHighlighted);
        assert_eq!(
            step.presenter.rows[0].payee,
            Some(RowPayee::Rule(id)),
            "re-choosing its Payee leaves the rule match as it was"
        );
    }

    #[test]
    fn selecting_another_row_closes_an_open_select() {
        let mut step = Harness::new();
        step.send(ImportEvent::Open(RowSelect::Payee));
        step.send(ImportEvent::SelectRow(0));
        assert!(step.presenter.view_model().open_select.is_some());
        step.send(ImportEvent::SelectRow(1));
        assert!(step.presenter.view_model().open_select.is_none());
    }

    #[test]
    fn n_creates_a_payee_only_when_the_cleaned_name_is_free() {
        let mut step = Harness::new();
        let aussie = step.row_of("SP AUSSIE CANDLE CO");
        let smith = step.row_of("TFR TO J SMITH REF PAYMENT");

        // "J Smith" is an active Payee, so its name is taken and `n` changes nothing.
        step.send(ImportEvent::SelectRow(smith));
        let before = step.presenter.rows[smith].clone();
        step.send(ImportEvent::NewPayee);
        assert_eq!(step.presenter.rows[smith], before);

        // "Aussie Candle Co" is free: pick an existing Payee, then `n` puts the create back.
        step.send(ImportEvent::SelectRow(aussie));
        step.presenter.rows[aussie].payee = Some(RowPayee::Existing(PayeeId::seed(2)));
        step.send(ImportEvent::NewPayee);
        assert_eq!(
            step.presenter.rows[aussie].payee,
            Some(RowPayee::Create("Aussie Candle Co".to_string()))
        );
    }

    #[test]
    fn continue_writes_the_import_toasts_and_leaves_the_step() {
        let mut step = Harness::new();
        step.review_every_row();
        assert!(step.presenter.view_model().can_continue);
        assert_eq!(step.presenter.view_model().status, "ready to import");

        step.send(ImportEvent::Continue);

        assert_eq!(
            step.router.notices,
            [
                Notice::Changed("Import statement.csv".to_string()),
                Notice::Toast(ToastKind::Success, "Imported 18 transactions".to_string())
            ]
        );
        assert_eq!(
            step.router.closed,
            [Some(ImportCommitted {
                transactions: 18,
                new_payees: 3
            })]
        );
        let store = step.store.borrow();
        assert_eq!(store.transactions.transactions.len(), 18);
        let candle = lib_payees::find_by_name(&store.payees.payees, "Aussie Candle Co")
            .and_then(|id| lib_payees::get(&store.payees.payees, id))
            .expect("the new Payee is stored");
        assert_eq!(candle.aliases, ["AUSSIE CANDLE CO"]);
    }

    #[test]
    fn remember_unticked_adds_no_aliases() {
        let mut step = Harness::new();
        step.review_every_row();
        step.send(ImportEvent::ToggleRemember);
        assert!(!step.presenter.view_model().remember);

        step.send(ImportEvent::Continue);

        let store = step.store.borrow();
        let candle = lib_payees::find_by_name(&store.payees.payees, "Aussie Candle Co")
            .and_then(|id| lib_payees::get(&store.payees.payees, id))
            .expect("the new Payee is stored");
        assert!(candle.aliases.is_empty());
    }

    fn refused_with_accounts(accounts: Vec<crate::ImportAccount>) -> Harness {
        let (mut ports, store) = stub_ports(today());
        ports.accounts = Rc::new(InMemoryImportReads {
            accounts,
            categories: lib_payees::fake::sample_categories(),
        });
        let mut step = Harness::on(ports, store);
        step.review_every_row();
        step.send(ImportEvent::Continue);
        step
    }

    #[test]
    fn a_missing_account_is_refused_with_a_toast_and_writes_nothing() {
        let step = refused_with_accounts(Vec::new());

        assert_eq!(
            step.router.notices,
            [Notice::Toast(
                ToastKind::Error,
                "This statement's account no longer exists, so nothing was imported.".to_string()
            )]
        );
        assert!(step.router.closed.is_empty());
        assert!(step.store.borrow().transactions.transactions.is_empty());
        assert_eq!(
            step.store.borrow().payees.payees,
            lib_payees::sample_payees()
        );
    }

    #[test]
    fn an_inactive_account_is_refused_with_a_toast_and_writes_nothing() {
        let step = refused_with_accounts(vec![crate::ImportAccount {
            id: crate::SeededStatement::STUB_ACCOUNT,
            is_active: false,
        }]);

        assert_eq!(
            step.router.notices,
            [Notice::Toast(
                ToastKind::Error,
                "This statement's account is inactive, so nothing was imported.".to_string()
            )]
        );
        assert!(step.router.closed.is_empty());
        assert!(step.store.borrow().transactions.transactions.is_empty());
    }

    #[test]
    fn a_name_taken_since_the_step_opened_is_refused_and_writes_nothing() {
        let mut step = Harness::new();
        step.review_every_row();
        // Another writer takes the new Payee's name after the rows were matched.
        step.store.borrow_mut().payees.payees.push(Payee {
            id: PayeeId::new(),
            name: "Aussie Candle Co".to_string(),
            aliases: Vec::new(),
            default_category: None,
            is_active: true,
        });
        let before = step.store.borrow().clone();

        step.send(ImportEvent::Continue);

        assert_eq!(
            step.router.notices,
            [Notice::Toast(
                ToastKind::Error,
                "A payee named \"Aussie Candle Co\" already exists, so nothing was imported."
                    .to_string()
            )]
        );
        assert_eq!(*step.store.borrow(), before);
    }

    #[test]
    fn back_leaves_the_step_even_with_a_select_open() {
        let mut step = Harness::new();
        step.send(ImportEvent::Open(RowSelect::Category));
        assert!(step.presenter.view_model().open_select.is_some());

        step.send(ImportEvent::Back);

        assert_eq!(step.router.closed, [None]);
        assert!(step.store.borrow().transactions.transactions.is_empty());
    }

    #[test]
    fn cancel_leaves_the_step_without_writing() {
        let mut step = Harness::new();
        step.send(ImportEvent::Cancel);

        assert_eq!(step.router.closed, [None]);
        assert!(step.router.notices.is_empty());
        assert!(step.store.borrow().transactions.transactions.is_empty());
    }

    /// Every key is a keymap entry and every hint's commands are bound in the keymap it is read
    /// through, so the legend shows a chord for each.
    #[test]
    fn every_hint_names_bound_commands_and_follows_an_override() {
        let mut step = Harness::new();
        let rows = import_keymap(&KeyBindingConfig::default());
        let legend_rows = legend(&step.presenter.view_model().hints, &rows);
        assert_eq!(legend_rows.len(), 7);
        assert!(legend_rows.iter().all(|Hint { chord, action }| {
            !chord.is_empty() && !chord.split('/').any(str::is_empty) && !action.is_empty()
        }));
        assert_eq!(legend_rows[0], hint("j/k", "row"));
        assert_eq!(legend_rows[1], hint("p", "payee"));

        step.send(ImportEvent::Open(RowSelect::Payee));
        let select = import_select_keymap(&KeyBindingConfig::default());
        let legend_select = legend(&step.presenter.view_model().hints, &select);
        assert_eq!(
            legend_select,
            [
                hint("up/down", "choose"),
                hint("enter", "select"),
                hint("esc", "close"),
            ]
        );

        let mut config = KeyBindingConfig::default();
        config
            .bindings
            .insert(NEW_PAYEE.to_string(), "N".to_string());
        let moved = import_keymap(&config);
        step.send(ImportEvent::Cancel);
        let legend_moved = legend(&step.presenter.view_model().hints, &moved);
        assert_eq!(legend_moved[3].chord, "N");
    }

    fn hint(chord: &str, action: &str) -> Hint {
        Hint {
            chord: chord.to_string(),
            action: action.to_string(),
        }
    }
}
