//! The Bills page (8a–8e): the header's Add button, the Schedule and Planner tabs, and the status
//! line's legend and right-hand text. It holds the two tab Presenters and sends each event to the
//! tab it belongs to, showing that tab first when another shows: a palette Command of the other
//! tab acts there, while its key, which the shown tab's keymap doesn't bind, falls through.
//!
//! The page keeps the Bill Schedule generated for itself: when a running Client crosses into a new
//! calendar month, the next event the page handles runs [`PopulateSchedule`] first, so the new
//! month's entries are there before it reads them. A Client whose Shell generates the new month
//! wherever the person is (`lib-shell`'s month turn) leaves this a guard that finds nothing to add.

use lib_core::{BillPlanId, Clock, DateStyle, Period};
use lib_list_cursor::Step;
use lib_toast::Notice;
use lib_viper::display::{PageDisplay, StatusGlyphs, flag_glyph};
use lib_viper::keymap::{EDIT, KeyBindingConfig, KeyBound, Keymap, MOVE_DOWN, MOVE_UP, NEW};
use lib_viper::presenter::{PageMode, PagePresenter, Presenter};
use lib_viper::view::Hint;

use super::planner::{PlannerEvent, PlannerPresenter, PlannerViewModel};
use super::schedule::{ScheduleEvent, SchedulePresenter, ScheduleViewModel};
use crate::interactor::PopulateSchedule;
use crate::keymap::{
    ALL, CHIP_PAID, CHIP_UPCOMING, FILTERS, NEXT_PERIOD, NEXT_TAB, PAY, PREVIOUS_PERIOD, SKIP,
};
use crate::protocols::{BillsOutcome, BillsRouter, SharedPorts};
use crate::{EntryId, msg};

/// Which tab of the page shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BillsTab {
    #[default]
    Schedule,
    Planner,
}

impl BillsTab {
    pub const ALL: [BillsTab; 2] = [BillsTab::Schedule, BillsTab::Planner];

    fn next(self) -> Self {
        match self {
            BillsTab::Schedule => BillsTab::Planner,
            BillsTab::Planner => BillsTab::Schedule,
        }
    }
}

/// What the page is told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BillsPageEvent {
    /// A movement on the tab shown.
    Move(Step),
    /// `Enter` on the tab shown: a Paid row's Transaction, or a Plan's Edit form.
    Open,
    /// `tab`: the other tab.
    NextTab,
    /// A click on a tab.
    ShowTab(BillsTab),
    /// `n` and **+ Add bill plan**, on either tab.
    New,
    Schedule(ScheduleEvent),
    Planner(PlannerEvent),
    /// The page became the destination.
    Entered,
    /// A domain the Bills page repaints on changed (Bills, Accounts, Categories, Payees, Transactions,
    /// Units or the Ledger): the Schedule's scope selects re-read their options.
    LedgerChanged,
    /// A hand-off from another View: an entry in the month that shows it, a Plan on the Planner,
    /// or a month of the Schedule, with no filter hiding it.
    RevealEntry(EntryId),
    RevealPlan(BillPlanId),
    RevealPeriod(Period),
    /// The open Dialog closed, with what its confirm did or `None` when cancelled.
    DialogClosed(Option<BillsOutcome>),
}

impl BillsPageEvent {
    /// The tab this event acts on, for one that does nothing on the other (the palette shows it
    /// first); `None` for an event either tab takes.
    pub fn tab(&self) -> Option<BillsTab> {
        match self {
            Self::Schedule(_) => Some(BillsTab::Schedule),
            Self::Planner(_) => Some(BillsTab::Planner),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BillsPageViewModel {
    /// `+ Add bill plan`.
    pub add_button: String,
    pub tabs: Vec<TabView>,
    pub tab: BillsTab,
    pub schedule: ScheduleViewModel,
    pub planner: PlannerViewModel,
    /// The status line's legend for the tab shown.
    pub hints: Vec<Hint>,
    /// The status line's right-hand text for the tab shown.
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabView {
    pub tab: BillsTab,
    pub label: String,
    pub active: bool,
}

pub struct BillsPagePresenter {
    ports: SharedPorts,
    clock: Clock,
    /// Every binding, which the legend reads its chords from.
    keymap: Keymap<BillsPageEvent>,
    /// The keymap each tab reaches its keys through: its own and the shared ones.
    schedule_keys: Keymap<BillsPageEvent>,
    planner_keys: Keymap<BillsPageEvent>,
    tab: BillsTab,
    schedule: SchedulePresenter,
    planner: PlannerPresenter,
    /// The month generation last ran for.
    generated: Period,
    date_style: Option<DateStyle>,
    glyphs: StatusGlyphs,
}

impl BillsPagePresenter {
    /// The page on the Schedule tab, on today's month. The Client generated the Schedule when it
    /// started, so the page generates again only once the month turns. Its keys are built from
    /// `config`, as [`PagePresenter::rebind`] builds them later.
    pub fn new(ports: SharedPorts, clock: Clock, config: &KeyBindingConfig) -> Self {
        let today = clock.today();
        let (keymap, schedule_keys, planner_keys) = Self::keymaps(config);
        Self {
            schedule: SchedulePresenter::new(ports.clone(), clock.clone()),
            planner: PlannerPresenter::new(ports.clone()),
            ports,
            clock,
            schedule_keys,
            planner_keys,
            keymap,
            tab: BillsTab::default(),
            generated: Period::of(today.into()),
            date_style: None,
            glyphs: StatusGlyphs::default(),
        }
    }

    /// The page's keymaps under `config`, as [`Self::new`] and [`PagePresenter::rebind`] build
    /// them: every binding, then the Schedule's and the Planner's.
    fn keymaps(
        config: &KeyBindingConfig,
    ) -> (
        Keymap<BillsPageEvent>,
        Keymap<BillsPageEvent>,
        Keymap<BillsPageEvent>,
    ) {
        let keymap = crate::keymap::bills_page_keymap(config);
        let schedule = Self::tab_keys(&keymap, BillsTab::Schedule);
        let planner = Self::tab_keys(&keymap, BillsTab::Planner);
        (keymap, schedule, planner)
    }

    /// `keymap`'s bindings `tab` reaches: its own and the shared ones.
    fn tab_keys(keymap: &Keymap<BillsPageEvent>, tab: BillsTab) -> Keymap<BillsPageEvent> {
        keymap.scoped(move |event: &BillsPageEvent| event.tab().is_none_or(|own| own == tab))
    }

    /// The date style the Plan form's dates are typed in.
    pub fn date_style(&self) -> Option<DateStyle> {
        self.date_style
    }

    /// The tab shown.
    pub fn tab(&self) -> BillsTab {
        self.tab
    }

    /// Generates the Schedule for a month the Client has crossed into since it last did.
    fn catch_up(&mut self) {
        let today = self.clock.today();
        if Period::of(today.into()) == self.generated {
            return;
        }
        PopulateSchedule {
            today: today.into(),
        }
        .run(self.ports.borrow_mut().split_mut().bills);
        self.generated = Period::of(today.into());
    }

    /// Switches the tab, dropping the selection and any filter focus. A new tab starts at the top;
    /// the Shell clears a stale status message on the key that switched it (ADR-0048), and the
    /// Client on a click.
    fn show_tab(&mut self, tab: BillsTab) {
        self.tab = tab;
        self.schedule.reset_selection();
        self.planner.reset_selection();
    }
}

impl Presenter for BillsPagePresenter {
    type Event = BillsPageEvent;
    type ViewModel = BillsPageViewModel;
    type Router<'r> = dyn BillsRouter + 'r;

    fn handle(&mut self, event: BillsPageEvent, router: &mut Self::Router<'_>) {
        self.catch_up();
        match event {
            BillsPageEvent::Move(step) => match self.tab {
                BillsTab::Schedule => {
                    self.schedule.handle(ScheduleEvent::Move(step), router);
                }
                BillsTab::Planner => self.planner.handle(PlannerEvent::Move(step), router),
            },
            BillsPageEvent::Open => match self.tab {
                BillsTab::Schedule => self.schedule.handle(ScheduleEvent::Open, router),
                BillsTab::Planner => self.planner.handle(PlannerEvent::Edit(None), router),
            },
            BillsPageEvent::NextTab => self.show_tab(self.tab.next()),
            BillsPageEvent::ShowTab(tab) => self.show_tab(tab),
            BillsPageEvent::New => {
                router.open_plan_form(None);
            }
            BillsPageEvent::Schedule(event) => self.schedule.handle(event, router),
            BillsPageEvent::Planner(event) => self.planner.handle(event, router),
            BillsPageEvent::Entered | BillsPageEvent::LedgerChanged => {
                self.schedule.refresh_selects();
            }
            // A hand-off to a row that has gone leaves the page as it was.
            BillsPageEvent::RevealEntry(id) => {
                if self.ports.borrow().bills().entry(id).is_some() {
                    self.show_tab(BillsTab::Schedule);
                    self.schedule.reveal(id);
                }
            }
            BillsPageEvent::RevealPlan(id) => {
                if self.ports.borrow().bills().bill_plan(id).is_some() {
                    self.show_tab(BillsTab::Planner);
                    self.planner.select_plan(id);
                }
            }
            BillsPageEvent::RevealPeriod(period) => {
                self.show_tab(BillsTab::Schedule);
                self.schedule.show_period(period);
            }
            BillsPageEvent::DialogClosed(outcome) => match outcome {
                Some(BillsOutcome::PlanSaved(id)) if self.tab == BillsTab::Planner => {
                    self.planner.select_plan(id);
                }
                Some(BillsOutcome::SkipRefused) => {
                    router.notify(Notice::Status(msg::bills_skip_error_gone()));
                }
                Some(BillsOutcome::PlanSaved(_) | BillsOutcome::Skipped | BillsOutcome::Paid)
                | None => {}
            },
        }
    }

    fn view_model(&self) -> BillsPageViewModel {
        let mut schedule = self.schedule.view_model();
        for row in schedule.rows.iter_mut().filter(|row| row.needs_attention) {
            row.flag_glyph = Some(flag_glyph(self.glyphs).to_string());
        }
        let status = match self.tab {
            BillsTab::Schedule => schedule.status.clone(),
            BillsTab::Planner => self.planner.status(),
        };
        BillsPageViewModel {
            add_button: msg::bills_add_button("+"),
            tabs: BillsTab::ALL
                .iter()
                .map(|tab| TabView {
                    tab: *tab,
                    label: match tab {
                        BillsTab::Schedule => msg::bills_tab_schedule(),
                        BillsTab::Planner => msg::bills_tab_planner(),
                    },
                    active: *tab == self.tab,
                })
                .collect(),
            tab: self.tab,
            schedule,
            planner: self.planner.view_model(),
            hints: self.hints(),
            status,
        }
    }
}

impl PagePresenter for BillsPagePresenter {
    type Outcome = BillsOutcome;

    fn dialog_closed(outcome: Option<BillsOutcome>) -> Option<BillsPageEvent> {
        Some(BillsPageEvent::DialogClosed(outcome))
    }

    /// The tab shown's keys and the ones both tabs share.
    fn keymap(&self) -> &Keymap<BillsPageEvent> {
        match self.tab {
            BillsTab::Schedule => &self.schedule_keys,
            BillsTab::Planner => &self.planner_keys,
        }
    }

    /// Every tab's keys, in the one keymap they are scoped from.
    fn bindings(&self) -> Vec<KeyBound<'_>> {
        self.keymap.bindings().collect()
    }

    /// Each tab's keys are scoped afresh, so the legend shows the new chords too.
    fn rebind(&mut self, keys: &KeyBindingConfig) {
        (self.keymap, self.schedule_keys, self.planner_keys) = Self::keymaps(keys);
    }

    /// The date style the Plan form's and Pay's dates are typed in, and the Status glyphs, which
    /// mark a row in Needs Attention.
    fn display(&mut self, display: &PageDisplay) {
        self.date_style = display.date_style;
        self.glyphs = display.glyphs;
    }

    /// A palette Command of the other tab shows that tab first.
    fn shows(&self, event: &BillsPageEvent) -> Option<BillsPageEvent> {
        event
            .tab()
            .filter(|tab| *tab != self.tab)
            .map(BillsPageEvent::ShowTab)
    }

    /// An open scope select's list, which takes the moves up and down and `select` until it
    /// closes.
    fn mode(&self) -> Option<PageMode> {
        (self.tab == BillsTab::Schedule && self.schedule.filter_list_open())
            .then_some(PageMode::Filter)
    }
}

impl BillsPagePresenter {
    /// The tab shown's legend, its chords read from the keymap so an override shows.
    fn hints(&self) -> Vec<Hint> {
        let chord = |command: &str| self.keymap.hint_chord(command);
        let rows = Hint::new(
            self.keymap.hint_chords(&[MOVE_DOWN, MOVE_UP]),
            msg::bills_hint_row(),
        );
        let switch = Hint::new(chord(NEXT_TAB), msg::bills_hint_switch_view());
        match self.tab {
            BillsTab::Schedule => vec![
                rows,
                Hint::new(chord(PAY), msg::bills_hint_pay()),
                Hint::new(chord(SKIP), msg::bills_hint_skip()),
                Hint::new(
                    self.keymap.hint_chords(&[PREVIOUS_PERIOD, NEXT_PERIOD]),
                    msg::bills_hint_period(),
                ),
                Hint::new(chord(ALL), msg::bills_hint_all()),
                Hint::new(
                    format!("{}\u{2013}{}", chord(CHIP_PAID), chord(CHIP_UPCOMING)),
                    msg::bills_hint_status_chips(),
                ),
                Hint::new(chord(FILTERS), msg::bills_hint_filters()),
                switch,
            ],
            BillsTab::Planner => vec![
                rows,
                Hint::new(chord(EDIT), msg::bills_hint_edit()),
                Hint::new(chord(NEW), msg::bills_hint_new()),
                switch,
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use lib_core::configuration::KeyBindingConfig;
    use lib_core::{TimeOfDay, Timestamp, TransactionId};
    use lib_viper::select::SelectEvent;

    use super::*;
    use crate::fake::{InMemoryPorts, RecordingRouter, Routed};
    use crate::presenter::test_support::{clock, date, sample, today};
    use crate::presenter::{FilterChoice, FilterField, LineActions};
    use crate::{BillStatus, Resolution, SplitRef};

    struct Page {
        ports: Rc<RefCell<InMemoryPorts>>,
        day: Rc<std::cell::Cell<lib_core::Date>>,
        presenter: BillsPagePresenter,
        router: RecordingRouter,
    }

    impl Page {
        fn new() -> Self {
            let (ports, shared) = sample();
            let (day, clock) = clock();
            Self {
                ports,
                day,
                presenter: BillsPagePresenter::new(shared, clock, &KeyBindingConfig::default()),
                router: RecordingRouter::default(),
            }
        }

        fn send(&mut self, event: BillsPageEvent) {
            self.presenter.handle(event, &mut self.router);
        }

        fn schedule(&mut self, event: ScheduleEvent) {
            self.send(BillsPageEvent::Schedule(event));
        }

        /// Picks `choice` on the Plan select through its option row.
        fn pick_plan(&mut self, choice: FilterChoice) {
            let row = self.presenter.schedule.selects[0]
                .row_of(&choice)
                .expect("the Plan select offers the choice");
            self.schedule(ScheduleEvent::FilterSelect(
                FilterField::Plan,
                SelectEvent::Choose(row),
            ));
        }

        fn view(&self) -> BillsPageViewModel {
            self.presenter.view_model()
        }

        /// The Schedule rows shown, as `(name, day, status)`.
        fn rows(&self) -> Vec<(String, u32, BillStatus)> {
            use chrono::Datelike;
            self.view()
                .schedule
                .rows
                .iter()
                .map(|row| (row.name.clone(), row.id.due.day(), row.status))
                .collect()
        }

        fn select_named(&mut self, name: &str) {
            let index = self
                .view()
                .schedule
                .rows
                .iter()
                .position(|row| row.name == name)
                .unwrap_or_else(|| panic!("{name} shows"));
            self.schedule(ScheduleEvent::Select(index));
        }
    }

    #[test]
    fn the_september_schedule_is_unresolved_first_then_latest_resolved() {
        let page = Page::new();
        use BillStatus::*;
        let expected = [
            ("Gym \u{2014} Fitness First", 15, Overdue),
            ("Netflix", 18, Overdue),
            ("Telstra Internet", 22, Due),
            ("Origin Energy", 24, Due),
            ("Car Insurance \u{2014} AAMI", 30, Due),
            ("Car Wash Membership", 10, Skipped),
            ("Streaming Bundle", 5, Paid),
        ];
        let expected: Vec<_> = expected
            .iter()
            .map(|(name, day, status)| (name.to_string(), *day, *status))
            .collect();
        assert_eq!(page.rows(), expected);
    }

    #[test]
    fn a_row_shows_its_figures_status_and_actions_as_text() {
        let page = Page::new();
        let view = page.view().schedule;
        let gym = &view.rows[0];
        assert_eq!(gym.status_label, "OVERDUE");
        assert!(gym.needs_attention);
        assert_eq!(gym.due, format_month_day(date(2026, 9, 15).into()));
        assert_eq!(gym.paid, "—");
        assert!(
            matches!(&gym.actions, LineActions::PayOrSkip { pay, skip } if pay == "pay" && skip == "skip")
        );
        let paid = &view.rows[6];
        assert_eq!(paid.status_label, "PAID");
        assert_eq!(
            paid.actions,
            LineActions::ViewTransaction("view transaction \u{2192}".into())
        );
        assert_ne!(paid.actual, "—");
        let skipped = &view.rows[5];
        assert_eq!(
            skipped.actions,
            LineActions::Note("excluded from history".into())
        );
        assert!(skipped.quiet);
        assert_eq!(view.columns.bill, "BILL");
    }

    use lib_locale::format::format_month_day;

    #[test]
    fn a_row_in_needs_attention_is_flagged_in_the_status_glyphs_preference() {
        let mut page = Page::new();
        let flagged = |page: &Page| -> Vec<Option<String>> {
            page.view()
                .schedule
                .rows
                .iter()
                .map(|row| row.flag_glyph.clone())
                .collect()
        };
        let attention = |page: &Page| -> Vec<bool> {
            page.view()
                .schedule
                .rows
                .iter()
                .map(|row| row.needs_attention)
                .collect()
        };
        assert!(attention(&page).contains(&true));
        let unicode: Vec<_> = attention(&page)
            .iter()
            .map(|on| on.then(|| "\u{2691}".to_string()))
            .collect();
        assert_eq!(flagged(&page), unicode);
        page.presenter.display(&PageDisplay {
            glyphs: StatusGlyphs::AsciiFallback,
            ..PageDisplay::default()
        });
        let ascii: Vec<_> = attention(&page)
            .iter()
            .map(|on| on.then(|| "!".to_string()))
            .collect();
        assert_eq!(flagged(&page), ascii);
    }

    #[test]
    fn the_meta_line_counts_the_month_and_totals_it() {
        let page = Page::new();
        let text: Vec<String> = page
            .view()
            .schedule
            .meta
            .iter()
            .map(|clause| clause.segments.iter().map(|s| s.text.as_str()).collect())
            .collect();
        assert_eq!(
            text,
            [
                "7 schedule entries this period",
                "2 overdue",
                "3 due",
                "1 paid",
                "1,560.98 planned",
            ]
        );
        assert!(page.view().schedule.meta[1].alert);
    }

    #[test]
    fn pay_on_an_actionable_row_asks_for_the_pay_dialog_with_its_candidates() {
        let mut page = Page::new();
        let telstra = page.view().schedule.rows[2].id;
        let payee = page
            .ports
            .borrow()
            .bills
            .plans
            .iter()
            .find(|plan| plan.id == telstra.plan_id)
            .and_then(|plan| plan.payee_id);
        let mut spend = page.ports.borrow().reads.splits[0].clone();
        spend.split = SplitRef {
            transaction_id: TransactionId::seed(90_001),
            split_index: 0,
        };
        spend.date = date(2026, 9, 21);
        spend.account_id = lib_core::AccountId::seed(2);
        spend.payee_id = payee;
        spend.category_id = lib_core::CategoryId::seed(5);
        page.ports.borrow_mut().reads.splits.push(spend);

        page.schedule(ScheduleEvent::Select(2));
        page.schedule(ScheduleEvent::Pay);

        let split = SplitRef {
            transaction_id: TransactionId::seed(90_001),
            split_index: 0,
        };
        let [Routed::Pay(request)] = page.router.routed.as_slice() else {
            panic!(
                "Pay asks for the Pay Dialog alone: {:?}",
                page.router.routed
            );
        };
        assert_eq!(request.entry, telstra);
        assert_eq!(
            request.candidates.first(),
            Some(&split),
            "the Payee match leads"
        );
        assert_eq!(request.preselected, Some(split));
    }

    #[test]
    fn pay_and_skip_on_a_row_with_nothing_to_settle_say_so() {
        let mut page = Page::new();
        page.send(BillsPageEvent::Move(Step::Last));

        page.schedule(ScheduleEvent::Pay);
        page.schedule(ScheduleEvent::Skip);

        let not_actionable = Routed::Notice(Notice::Status("this bill isn't actionable".into()));
        assert_eq!(page.router.routed, [not_actionable.clone(), not_actionable]);
    }

    #[test]
    fn skip_on_an_actionable_row_asks_for_the_skip_dialog() {
        let mut page = Page::new();
        let gym = page.view().schedule.rows[0].id;

        page.schedule(ScheduleEvent::SkipRow(0));

        assert_eq!(page.router.routed, [Routed::Skip(gym)]);
    }

    #[test]
    fn enter_on_a_paid_row_shows_its_transaction_and_on_another_does_nothing() {
        let mut page = Page::new();
        page.send(BillsPageEvent::Open);
        assert!(page.router.routed.is_empty());

        page.select_named("Streaming Bundle");
        page.send(BillsPageEvent::Open);

        let paid = page.view().schedule.rows[6].id;
        let Some(Resolution::Paid(split)) =
            crate::entry(&page.ports.borrow().bills.entries, paid).map(|e| e.resolution.clone())
        else {
            panic!("the sample pays Streaming Bundle");
        };
        assert_eq!(
            page.router.routed,
            [Routed::Transaction(split.transaction_id)]
        );
    }

    #[test]
    fn the_period_steps_and_all_returns_to_the_month_last_viewed() {
        let mut page = Page::new();
        page.schedule(ScheduleEvent::NextPeriod);
        assert_eq!(page.view().schedule.period, Period::of(today()).next());

        page.schedule(ScheduleEvent::ToggleAll);
        assert!(page.view().schedule.all);
        assert!(page.view().schedule.rows.len() > 7);
        page.schedule(ScheduleEvent::NextPeriod);

        let view = page.view().schedule;
        assert!(!view.all);
        assert_eq!(view.period, Period::of(today()).next());
    }

    #[test]
    fn a_chip_hides_its_status_and_the_status_line_counts_what_shows() {
        let mut page = Page::new();
        page.schedule(ScheduleEvent::ToggleChip(BillStatus::Paid));

        let view = page.view();
        assert!(!view.schedule.filters.chips[0].on);
        assert!(
            view.schedule
                .rows
                .iter()
                .all(|row| row.status != BillStatus::Paid)
        );
        assert!(view.status.ends_with("6 of 7 entries"), "{}", view.status);
    }

    #[test]
    fn f_cycles_the_scope_selects_and_a_plan_scope_shows_its_stats() {
        let mut page = Page::new();
        for field in FilterField::ORDER {
            page.schedule(ScheduleEvent::CycleFilter);
            assert_eq!(page.view().schedule.filters.focused, Some(field));
        }
        page.schedule(ScheduleEvent::CycleFilter);
        assert_eq!(page.view().schedule.filters.focused, None);

        let telstra = page.view().schedule.rows[2].id.plan_id;
        page.pick_plan(FilterChoice::Plan(telstra));

        let view = page.view().schedule;
        assert!(view.rows.iter().all(|row| row.name == "Telstra Internet"));
        assert!(view.filters.selects[0].accent);
        let stats = view.stats.expect("a Plan scope shows its stats");
        let labels: Vec<&str> = stats.stats.iter().map(|s| s.label.as_str()).collect();
        assert_eq!(
            labels,
            ["Last paid", "Average FY25–26", "Same month last year"]
        );
        assert_eq!(stats.stats[0].figure, "89.00");
        assert!(view.history_footnote.is_some());
    }

    #[test]
    fn a_scoped_plan_removed_falls_to_all_on_a_ledger_change() {
        let mut page = Page::new();
        let all_rows = page.rows();
        let telstra = page.view().schedule.rows[2].id.plan_id;
        page.pick_plan(FilterChoice::Plan(telstra));
        assert!(page.rows().len() < all_rows.len());

        page.ports
            .borrow_mut()
            .bills
            .plans
            .retain(|p| p.id != telstra);
        page.ports
            .borrow_mut()
            .bills
            .entries
            .retain(|e| e.id().plan_id != telstra);
        page.send(BillsPageEvent::LedgerChanged);

        let all_rows_after_removal = {
            let mut fresh = Page::new();
            fresh
                .ports
                .borrow_mut()
                .bills
                .plans
                .retain(|p| p.id != telstra);
            fresh
                .ports
                .borrow_mut()
                .bills
                .entries
                .retain(|e| e.id().plan_id != telstra);
            fresh.send(BillsPageEvent::LedgerChanged);
            fresh.rows()
        };
        let view = page.view().schedule;
        assert_eq!(view.filters.selects[0].view.chosen, Some(FilterChoice::All));
        assert!(!view.filters.narrowed);
        assert_eq!(page.rows(), all_rows_after_removal);
    }

    #[test]
    fn a_ledger_change_that_leaves_the_options_alone_keeps_an_open_list() {
        let mut page = Page::new();
        page.schedule(ScheduleEvent::CycleFilter);
        page.send(BillsPageEvent::Open);
        page.send(BillsPageEvent::Move(Step::Next));
        let list = page.view().schedule.filters.selects[0].list;
        assert!(list.is_open());

        page.send(BillsPageEvent::LedgerChanged);

        assert_eq!(page.view().schedule.filters.selects[0].list, list);
    }

    #[test]
    fn a_plan_added_through_the_ports_is_offered_after_a_ledger_change() {
        let mut page = Page::new();
        let mut plan = page.ports.borrow().bills.plans[0].clone();
        plan.id = BillPlanId::new();
        plan.name = "Brand new plan".to_owned();
        let offered = |page: &Page| {
            page.view().schedule.filters.selects[0]
                .view
                .options
                .iter()
                .any(|option| option.label == "Brand new plan")
        };
        crate::BillPlanRepository::upsert_bill_plan(&mut page.ports.borrow_mut().bills, plan);
        assert!(!offered(&page));
        page.send(BillsPageEvent::LedgerChanged);
        assert!(offered(&page));
    }

    #[test]
    fn the_average_reads_the_year_by_the_ledgers_financial_year_start() {
        let mut page = Page::new();
        let telstra = page.view().schedule.rows[2].id.plan_id;
        page.pick_plan(FilterChoice::Plan(telstra));
        let average = |page: &Page| {
            page.view()
                .schedule
                .stats
                .expect("a Plan scope shows its stats")
                .stats[1]
                .label
                .clone()
        };
        assert_eq!(average(&page), "Average FY25–26");

        // On 19 September 2026 a December year is the one starting December 2025, so the last
        // complete one started December 2024.
        page.ports.borrow_mut().financial_year.0 =
            lib_core::FinancialYearStart::new(12).expect("December is a month");
        assert_eq!(average(&page), "Average FY24–25");
    }

    #[test]
    fn a_narrowed_schedule_with_no_rows_says_the_filters_hide_them() {
        let mut page = Page::new();
        for status in crate::history::STATUS_CHIPS {
            page.schedule(ScheduleEvent::ToggleChip(status));
        }
        assert_eq!(
            page.view().schedule.empty.as_deref(),
            Some("No schedule rows match these filters.")
        );
    }

    #[test]
    fn switching_tab_resets_the_selection_and_swaps_the_legend() {
        let mut page = Page::new();
        page.send(BillsPageEvent::Move(Step::Next));
        let schedule_keys: Vec<String> = page
            .view()
            .hints
            .into_iter()
            .map(|hint| hint.chord)
            .collect();
        assert_eq!(
            schedule_keys,
            ["j/k", "p", "s", "[/]", "0", "1\u{2013}5", "f", "tab"]
        );

        page.send(BillsPageEvent::NextTab);

        let view = page.view();
        assert_eq!(view.tab, BillsTab::Planner);
        assert_eq!(
            page.router.routed,
            [],
            "the Shell clears the status, not the page"
        );
        let planner_keys: Vec<String> = view.hints.into_iter().map(|hint| hint.chord).collect();
        assert_eq!(planner_keys, ["j/k", "e", "n", "tab"]);
        assert_eq!(view.status, "10 bill plans");
        page.send(BillsPageEvent::NextTab);
        assert!(page.view().schedule.rows[0].selected);
    }

    #[test]
    fn the_planner_lists_active_plans_by_name_then_inactive_ones() {
        let mut page = Page::new();
        page.send(BillsPageEvent::ShowTab(BillsTab::Planner));

        let view = page.view().planner;
        assert_eq!(view.meta_plans, "10 bill plans");
        let inactive: String = view
            .meta_inactive
            .expect("one Plan is inactive")
            .iter()
            .map(|s| s.text.as_str())
            .collect();
        assert_eq!(inactive, "1 inactive");
        let last = view.rows.last().expect("the sample has Plans");
        assert_eq!(last.name, "Basic Fitness (closed)");
        assert!(last.inactive);
        assert_eq!(last.active, "no");
        assert!(view.rows.windows(2).take(8).all(|w| w[0].name <= w[1].name));
    }

    #[test]
    fn enter_and_e_on_the_planner_open_the_selected_plans_edit_form() {
        let mut page = Page::new();
        page.send(BillsPageEvent::NextTab);
        page.send(BillsPageEvent::Move(Step::Next));
        let second = page.view().planner.rows[1].id;

        page.send(BillsPageEvent::Open);
        page.send(BillsPageEvent::Planner(PlannerEvent::Edit(None)));
        page.send(BillsPageEvent::New);

        assert_eq!(
            page.router.routed,
            [
                Routed::PlanForm(Some(second)),
                Routed::PlanForm(Some(second)),
                Routed::PlanForm(None),
            ]
        );
    }

    #[test]
    fn edit_naming_a_plan_selects_it_and_opens_its_edit_form() {
        let mut page = Page::new();
        page.send(BillsPageEvent::NextTab);
        let third = page.view().planner.rows[2].id;
        page.router.routed.clear();

        page.send(BillsPageEvent::Planner(PlannerEvent::Edit(Some(third))));

        assert_eq!(page.router.routed, [Routed::PlanForm(Some(third))]);
        assert_eq!(page.view().planner.rows[2].id, third);
    }

    #[test]
    fn a_schedule_key_is_not_the_planners_but_its_command_shows_the_schedule_first() {
        let mut page = Page::new();
        page.send(BillsPageEvent::NextTab);
        page.router.routed.clear();

        assert_eq!(page.presenter.keymap().event("p"), None);
        let pay = page
            .presenter
            .keymap()
            .event_for(PAY)
            .expect("the palette finds Pay by name");
        let shown = page.presenter.shows(&pay).expect("Pay is the Schedule's");
        page.send(shown);
        assert_eq!(page.presenter.shows(&pay), None, "the Schedule shows");
        page.send(pay);

        let view = page.view();
        assert_eq!(view.tab, BillsTab::Schedule);
        let gym = view.schedule.rows[0].id;
        assert!(
            matches!(page.router.routed.as_slice(), [Routed::Pay(request)] if request.entry == gym),
            "Pay acts on the Schedule's first row: {:?}",
            page.router.routed
        );
    }

    #[test]
    fn a_focused_scope_select_steps_with_the_moves_and_opens_a_list_that_is_a_mode() {
        let mut page = Page::new();
        let plan = |page: &Page| page.view().schedule.filters.selects[0].view.chosen;
        page.schedule(ScheduleEvent::CycleFilter);

        page.send(BillsPageEvent::Move(Step::Next));
        let first = page.view().schedule.filters.selects[0].view.options[1].value;
        assert_eq!(plan(&page), Some(first), "a closed select steps its value");
        assert_eq!(page.presenter.mode(), None);
        page.send(BillsPageEvent::Move(Step::Last));
        assert_eq!(plan(&page), Some(first), "the other moves wait");

        page.send(BillsPageEvent::Open);
        assert!(page.view().schedule.filters.selects[0].list.is_open());
        assert_eq!(page.presenter.mode(), Some(PageMode::Filter));
        page.send(BillsPageEvent::Move(Step::Next));
        page.send(BillsPageEvent::Open);
        let second = page.view().schedule.filters.selects[0].view.options[2].value;
        assert_eq!(plan(&page), Some(second), "Open picks the highlight");
        assert_eq!(page.presenter.mode(), None);
    }

    /// The Category scope lists the Categories some Plan uses, labelled by path and in the order
    /// the Categories port answers, which is tree order (#1198, #1200). The fake's Categories stay
    /// in their sample order, so this checks the labels against `sample_categories()` directly.
    #[test]
    fn the_schedule_category_filter_labels_its_leaves_by_path_in_tree_order() {
        let mut page = Page::new();
        let used: Vec<lib_core::CategoryId> = page
            .ports
            .borrow()
            .bills
            .plans
            .iter()
            .map(|plan| plan.category_id)
            .collect();
        let expected: Vec<String> = crate::fake::sample_categories()
            .into_iter()
            .filter(|category| used.contains(&category.id))
            .map(|category| category.path)
            .collect();
        assert!(!expected.is_empty(), "the sample Plans use some Categories");
        page.schedule(ScheduleEvent::FilterSelect(
            FilterField::Category,
            SelectEvent::Toggle,
        ));

        let labels: Vec<String> = page.view().schedule.filters.selects[1]
            .view
            .options
            .iter()
            .filter(|choice| matches!(choice.value, FilterChoice::Category(_)))
            .map(|choice| choice.label.clone())
            .collect();

        assert_eq!(labels, expected);
    }

    #[test]
    fn escape_on_the_filter_row_closes_an_open_list_then_leaves_the_row() {
        let mut page = Page::new();
        page.schedule(ScheduleEvent::FilterSelect(
            FilterField::Category,
            SelectEvent::Toggle,
        ));
        assert_eq!(
            page.view().schedule.filters.focused,
            Some(FilterField::Category)
        );
        assert!(page.view().schedule.filters.selects[1].list.is_open());

        page.schedule(ScheduleEvent::LeaveFilters);
        assert_eq!(
            page.view().schedule.filters.focused,
            Some(FilterField::Category)
        );
        assert!(!page.view().schedule.filters.selects[1].list.is_open());
        page.schedule(ScheduleEvent::LeaveFilters);
        assert_eq!(page.view().schedule.filters.focused, None);
    }

    #[test]
    fn a_click_on_an_option_scopes_the_schedule_and_closes_the_list() {
        let mut page = Page::new();
        page.schedule(ScheduleEvent::FilterSelect(
            FilterField::Plan,
            SelectEvent::Toggle,
        ));
        let telstra = page.view().schedule.rows[2].id.plan_id;
        let index = page.view().schedule.filters.selects[0]
            .view
            .options
            .iter()
            .position(|choice| choice.value == FilterChoice::Plan(telstra))
            .expect("Telstra is a scope");

        page.schedule(ScheduleEvent::FilterSelect(
            FilterField::Plan,
            SelectEvent::Choose(index),
        ));

        let view = page.view().schedule;
        assert!(view.rows.iter().all(|row| row.name == "Telstra Internet"));
        assert!(!view.filters.selects[0].list.is_open());
        assert_eq!(page.presenter.mode(), None);
    }

    #[test]
    fn a_saved_plan_is_selected_on_the_planner_and_a_refused_skip_says_why() {
        let mut page = Page::new();
        page.send(BillsPageEvent::NextTab);
        let last = page.view().planner.rows[9].id;

        page.send(BillsPageEvent::DialogClosed(Some(BillsOutcome::PlanSaved(
            last,
        ))));
        assert!(page.view().planner.rows[9].selected);

        page.send(BillsPageEvent::DialogClosed(Some(
            BillsOutcome::SkipRefused,
        )));
        assert_eq!(
            page.router.status(),
            Some("This bill can no longer be skipped.")
        );
    }

    #[test]
    fn revealing_an_entry_shows_its_month_selected_with_no_filter() {
        let mut page = Page::new();
        page.schedule(ScheduleEvent::ToggleChip(BillStatus::Due));
        page.send(BillsPageEvent::NextTab);
        let rent = crate::interactor::test_support::entry_of(
            &page.ports.borrow(),
            "Rent",
            date(2026, 10, 1),
        );

        page.send(BillsPageEvent::RevealEntry(rent));

        let view = page.view();
        assert_eq!(view.tab, BillsTab::Schedule);
        assert_eq!(view.schedule.period, Period::of(today()).next());
        assert!(!view.schedule.filters.narrowed);
        let selected = view.schedule.rows.iter().find(|row| row.selected);
        assert_eq!(selected.map(|row| row.id), Some(rent));
    }

    /// A pass that straddles midnight must not mix two days, so each reads the clock once.
    #[test]
    fn the_schedule_reads_the_day_once_per_pass() {
        let (_, shared) = sample();
        let reads = Rc::new(std::cell::Cell::new(0));
        let counted = reads.clone();
        let clock = Clock::new(
            move || {
                counted.set(counted.get() + 1);
                Timestamp::at(today().into(), TimeOfDay::hms(12, 0, 0))
            },
            |at| at.to_local_with_offset(0),
        );
        let mut schedule = SchedulePresenter::new(shared, clock);
        let mut router = RecordingRouter::default();
        let reads_in = |reads: &std::cell::Cell<usize>, pass: &mut dyn FnMut()| {
            reads.set(0);
            pass();
            reads.get()
        };

        assert_eq!(reads_in(&reads, &mut || drop(schedule.view_model())), 1);
        assert_eq!(
            reads_in(&reads, &mut || schedule
                .handle(ScheduleEvent::Move(Step::Next), &mut router)),
            1
        );
    }

    #[test]
    fn a_hand_off_to_a_row_that_has_gone_leaves_the_page_as_it_was() {
        let mut page = Page::new();
        page.send(BillsPageEvent::RevealPlan(BillPlanId::seed(9_999)));
        page.send(BillsPageEvent::RevealEntry(EntryId {
            plan_id: BillPlanId::seed(9_999),
            due: today(),
        }));

        assert_eq!(page.view().tab, BillsTab::Schedule);
        assert!(page.router.routed.is_empty());
    }

    #[test]
    fn crossing_into_a_new_month_generates_its_entries_on_the_next_event() {
        let mut page = Page::new();
        let rent = crate::interactor::test_support::entry_of(
            &page.ports.borrow(),
            "Rent",
            date(2026, 11, 1),
        );
        let stored = |page: &Page| {
            page.ports
                .borrow()
                .bills
                .entries
                .iter()
                .any(|e| e.id() == rent)
        };
        page.send(BillsPageEvent::Entered);
        assert!(!stored(&page), "November is past September's horizon");

        page.day.set(date(2026, 10, 1).into());
        page.send(BillsPageEvent::Entered);

        assert!(stored(&page));
    }

    #[test]
    fn a_tab_scoped_event_names_its_tab_and_a_shared_one_none() {
        assert_eq!(
            BillsPageEvent::Schedule(ScheduleEvent::Pay).tab(),
            Some(BillsTab::Schedule)
        );
        assert_eq!(
            BillsPageEvent::Planner(PlannerEvent::Edit(None)).tab(),
            Some(BillsTab::Planner)
        );
        assert_eq!(BillsPageEvent::New.tab(), None);
    }
}
