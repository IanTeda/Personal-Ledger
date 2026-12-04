//! The Budgets seed tests that read the other domains' seeds, so they need more than one domain:
//! the Budgets seed over the sample Accounts and Categories, its figures over the Transactions seed.
//! Lives here, beside the joined Sample Ledger, rather than in `lib_budgets`, which depends on no other
//! domain (moved from `lib-ledger`, #1056). The rest of the Budgets model's tests live in
//! `lib_budgets`.

use std::collections::BTreeMap;

use lib_accounts::sample_accounts;
use lib_budgets::fake::InMemoryBudgetReads;
use lib_budgets::{
    Budget, BudgetSplit, Budgets, CategoryFigures, LimitRecord, Method, PERSONAL_SPENDING_ID,
    PeriodFigures, applied, check_accounts, check_leaf, period_figures, sample_budgets, zero,
};
use lib_categories::{self as categories, sample_categories};
use lib_core::Date;
use lib_core::{BudgetId, CategoryId, Money, Period, UnitId};
use lib_payees::sample_payees;
use lib_tags::sample_tags;

use lib_accounts::Account;
use lib_categories::Category;
use lib_transactions::Transaction;

use crate::adapter::accounts::account_refs;
use crate::adapter::categories::category_refs;
use crate::seed::sample_transaction_history;

fn date(y: i32, m: u8, d: u8) -> Date {
    Date::ymd(y, m, d)
}

fn today() -> Date {
    date(2026, 9, 21)
}

fn sep() -> Period {
    // `Period` is shared with domains not yet on the date seam (#1669): convert at its door.
    Period::of(today().into())
}

fn money(text: &str) -> Money {
    text.parse().expect("a valid test amount")
}

/// The sample Accounts and Categories with the Transactions seed; no Bills.
struct World {
    accounts: Vec<Account>,
    categories: Vec<Category>,
    transactions: Vec<Transaction>,
}

impl World {
    /// The Budgets read ports over the sample's rows, as `lib-database`'s stores answer them.
    fn reads(&self) -> InMemoryBudgetReads {
        InMemoryBudgetReads {
            categories: category_refs(&self.categories),
            accounts: account_refs(&self.accounts),
            splits: self
                .transactions
                .iter()
                .flat_map(|transaction| {
                    transaction.splits.iter().map(|split| BudgetSplit {
                        // Budgets is on the date seam, Transactions not yet (#1669): convert at the door.
                        date: transaction.date.into(),
                        account_id: transaction.account_id,
                        category_id: split.category_id,
                        amount: split.amount.clone(),
                        payee_id: split.payee_id,
                    })
                })
                .collect(),
            ..InMemoryBudgetReads::default()
        }
    }

    fn category(&self, name: &str) -> CategoryId {
        categories::find_by_name(&self.categories, name).expect("a seeded Category")
    }
}

fn row(figures: &PeriodFigures, category_id: CategoryId) -> Option<&CategoryFigures> {
    figures.rows.iter().find(|r| r.category_id == category_id)
}

fn amount_in(chain: &[LimitRecord], month: Period) -> Option<Money> {
    applied(chain, month).map(|a| a.amount)
}

fn unreachable_budget() -> Budget {
    Budget {
        id: BudgetId::seed(0),
        name: String::new(),
        method: Method::Limits,
        unit: UnitId::SEED_AUD,
        account_ids: Vec::new(),
        is_default: false,
        archived_at: None,
        limits: BTreeMap::new(),
    }
}

fn seeded() -> (World, Budgets) {
    let (accounts, categories) = (sample_accounts(), sample_categories());
    let transactions = sample_transaction_history(
        &accounts,
        &categories,
        &sample_payees(),
        &sample_tags(),
        today().into(),
    );
    let budgets = sample_budgets(
        &account_refs(&accounts),
        &category_refs(&categories),
        today(),
    );
    (
        World {
            accounts,
            categories,
            transactions,
        },
        budgets,
    )
}

#[test]
fn the_seed_has_a_default_personal_spending_and_an_overlapping_second_budget() {
    let (world, budgets) = seeded();
    assert_eq!(budgets.all().len(), 2);
    let personal = budgets.get(PERSONAL_SPENDING_ID);
    assert_eq!(personal.map(|b| b.name.as_str()), Some("Personal spending"));
    assert_eq!(
        budgets.default_budget().map(|b| b.id),
        Some(PERSONAL_SPENDING_ID)
    );
    assert_eq!(budgets.all().iter().filter(|b| b.is_default).count(), 1);
    let joint = budgets.get(BudgetId::seed(2));
    assert!(joint.is_some_and(|j| {
        j.account_ids
            .iter()
            .all(|a| personal.is_some_and(|p| p.account_ids.contains(a)))
            && j.category_ids()
                .any(|c| personal.is_some_and(|p| !p.chain(c).is_empty()))
    }));
    assert!(world.category("Groceries") > CategoryId::seed(0));
}

#[test]
fn the_seed_only_budgets_valid_leaves_and_accounts_in_the_unit() {
    let (world, budgets) = seeded();
    let (categories, accounts) = (
        category_refs(&world.categories),
        account_refs(&world.accounts),
    );
    for budget in budgets.all() {
        for id in budget.category_ids() {
            assert_eq!(check_leaf(&categories, id), Ok(()));
        }
        assert_eq!(
            check_accounts(&accounts, budget.unit, &budget.account_ids),
            Ok(())
        );
        assert!(!budget.account_ids.is_empty());
    }
}

#[test]
fn the_seed_produces_figures_with_parents_as_rollups() {
    let (world, budgets) = seeded();
    let personal = budgets
        .get(PERSONAL_SPENDING_ID)
        .cloned()
        .unwrap_or_else(unreachable_budget);
    let figures = period_figures(&personal, &world.reads(), sep(), today());
    assert!(figures.budgeted.0 > zero());
    let household = row(&figures, world.category("Household"));
    assert!(household.is_some_and(|r| r.budget.is_some() && !r.is_parent));
    assert!(row(&figures, world.category("Food")).is_some_and(|r| r.is_parent));
}

#[test]
fn dining_steps_up_next_month_in_the_seed() {
    let (world, budgets) = seeded();
    let chain = budgets
        .get(PERSONAL_SPENDING_ID)
        .map(|b| b.chain(world.category("Dining")).to_vec())
        .unwrap_or_default();
    assert_eq!(amount_in(&chain, sep()), Some(money("250.00")));
    assert_eq!(amount_in(&chain, sep().next()), Some(money("300.00")));
}

/// `lib-budgets`' fake sample stands in for these mappings, so its tests run on what the joined Sample Ledger
/// holds.
#[test]
fn the_budgets_fake_sample_is_the_ledgers() {
    let sample = crate::FakeStores::sample(today().into());
    assert_eq!(
        account_refs(&sample.accounts.accounts.accounts),
        lib_budgets::fake::sample_accounts()
    );
    assert_eq!(
        category_refs(&sample.categories.categories),
        lib_budgets::fake::sample_categories()
    );
}
