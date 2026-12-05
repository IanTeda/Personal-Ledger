//! The sample Bills seed: the handoff's Bill Plans laid out against the Accounts, Categories and
//! Payees Bills reads, with the payments that settle their earlier cycles. Deterministic (no
//! randomness; `today` is injected) and `gpui`-free, so both Clients can build the same Ledger.
//!
//! A payment is a Transaction too, which `lib-transactions`' sample holds: the seed names each by
//! the id it is booked under there and lists what it paid ([`SampleBills::payments`]), so `fake`'s
//! sample can answer the Splits.

use bigdecimal::BigDecimal;
use lib_core::Date;
use lib_core::PayeeRef;
use lib_core::{AccountRef, CategoryRef};
use lib_core::{BillPlanId, BillScheduleEntryId, Money, Period, TransactionId};

use crate::{
    AmountKind, BillPlan, BillPlanDraft, BillScheduleEntry, EntryId, Recurrence, Resolution,
    SplitRef, entry_mut, insert_plan_as, set_active, skip,
};

// ---------------------------------------------------------------------------------------------
// The sample dataset
// ---------------------------------------------------------------------------------------------

/// The seeded Bills: Plans and their Schedule.
#[derive(Debug, Clone, PartialEq)]
pub struct BillsSeed {
    pub plans: Vec<BillPlan>,
    pub entries: Vec<BillScheduleEntry>,
}

/// The sample Bills, their Paid entries naming the Transactions [`Self::payments`] lists.
#[derive(Debug, Clone, PartialEq)]
pub struct SampleBills {
    pub seed: BillsSeed,
    /// In the order of their ids.
    pub payments: Vec<SeedPayment>,
}

/// One earlier cycle paid directly: the Transaction `lib-transactions`' sample books it under, of
/// one Split of `-amount` in its Plan's Account, Category and Payee.
#[derive(Debug, Clone, PartialEq)]
pub struct SeedPayment {
    pub entry: EntryId,
    pub transaction_id: TransactionId,
    pub amount: Money,
    pub date: Date,
}

/// A seeded entry's id, fixed by its Bill Plan's seed number and its due date rather than by its
/// place in the seed, so the same due date gets the same id whatever day the seed is built on and a
/// re-seed upserts over it. Meaningful only for a Plan with a [`BillPlanId::seed`] id below 4096.
pub fn seed_entry_id(plan_id: BillPlanId, due: Date) -> BillScheduleEntryId {
    // Days from 0001-01-01, which is day 1: the number these ids have always been built from.
    let from_ce = Date::ymd(1, 1, 1).days_until(due) + 1;
    let day = u32::try_from(from_ce).unwrap_or_default() & 0x000F_FFFF;
    BillScheduleEntryId::seed(plan_id.seed_number() << 20 | day)
}

/// Builds an exact `Money` from a count of cents.
fn cents_money(cents: i64) -> Money {
    Money(BigDecimal::new(cents.into(), 2))
}

/// `day` of the month `offset` months from `today`'s, clamped to that month's last day.
fn day_in(today: Date, offset: i32, day: u32) -> Date {
    let period = Period::of(today).shift(offset);
    let last = period.last_day().day();
    u8::try_from(period.month)
        .ok()
        .and_then(|month| {
            Date::new(
                period.year,
                month,
                u8::try_from(day).unwrap_or(u8::MAX).min(last),
            )
        })
        .unwrap_or(today)
}

/// How this month's entry of a seeded Plan is left.
#[derive(Clone, Copy, PartialEq)]
enum ThisMonth {
    Open,
    Paid,
    Skipped,
}

struct PlanSeed {
    name: &'static str,
    category: &'static str,
    account: &'static str,
    payee: Option<&'static str>,
    cents: i64,
    kind: AmountKind,
    recurrence: Recurrence,
    /// `(months from today's month, day)`.
    first_due: (i32, u32),
    ends_on: Option<(i32, u32)>,
    lead: Option<u32>,
    active: bool,
    this_month: ThisMonth,
    /// Earlier-month cycles (by occurrence index) that were skipped rather than paid.
    skipped: &'static [u32],
}

/// The handoff's ten sample Bill Plans (8b), laid out so that on 19 September the Schedule (8a)
/// shows its nine rows and statuses: Streaming Bundle Paid, Car Wash Skipped, Gym and Netflix
/// Overdue, Telstra Due inside its 3-day lead, Origin and AAMI Due, Rent and Council Rates
/// Upcoming. Rent's first due date is next month, so Rent has no September row.
const PLAN_SEEDS: &[PlanSeed] = &[
    PlanSeed {
        name: "Rent",
        category: "Rent",
        account: "ANZ Everyday",
        payee: Some("Ray White Rentals"),
        cents: 240_000,
        kind: AmountKind::Fixed,
        recurrence: Recurrence::Monthly,
        first_due: (1, 1),
        ends_on: None,
        lead: None,
        active: true,
        this_month: ThisMonth::Open,
        skipped: &[],
    },
    PlanSeed {
        name: "Netflix",
        category: "Household",
        account: "Amex Platinum",
        payee: Some("Netflix"),
        cents: 2_299,
        kind: AmountKind::Fixed,
        recurrence: Recurrence::Monthly,
        first_due: (-14, 18),
        ends_on: None,
        lead: None,
        active: true,
        this_month: ThisMonth::Open,
        skipped: &[],
    },
    PlanSeed {
        name: "Gym \u{2014} Fitness First",
        category: "Household",
        account: "ANZ Everyday",
        payee: Some("Fitness First"),
        cents: 6_400,
        kind: AmountKind::Fixed,
        recurrence: Recurrence::Monthly,
        first_due: (-10, 15),
        ends_on: None,
        lead: None,
        active: true,
        this_month: ThisMonth::Open,
        skipped: &[4],
    },
    PlanSeed {
        name: "Telstra Internet",
        category: "Household",
        account: "ANZ Everyday",
        payee: Some("Telstra"),
        cents: 8_900,
        kind: AmountKind::Fixed,
        recurrence: Recurrence::Monthly,
        first_due: (-15, 22),
        ends_on: None,
        lead: Some(3),
        active: true,
        this_month: ThisMonth::Open,
        skipped: &[],
    },
    PlanSeed {
        name: "Origin Energy",
        category: "Electricity",
        account: "ANZ Everyday",
        payee: Some("Origin Energy"),
        cents: 15_000,
        kind: AmountKind::Estimated,
        recurrence: Recurrence::Quarterly,
        first_due: (-15, 24),
        ends_on: None,
        lead: None,
        active: true,
        this_month: ThisMonth::Open,
        skipped: &[],
    },
    PlanSeed {
        name: "Car Insurance \u{2014} AAMI",
        category: "Transport",
        account: "Amex Platinum",
        payee: Some("AAMI"),
        cents: 118_000,
        kind: AmountKind::Fixed,
        recurrence: Recurrence::Annually,
        first_due: (-12, 30),
        ends_on: None,
        lead: Some(5),
        active: true,
        this_month: ThisMonth::Open,
        skipped: &[],
    },
    PlanSeed {
        name: "Council Rates",
        category: "Household",
        account: "ANZ Everyday",
        payee: Some("Brisbane City Council"),
        cents: 52_000,
        kind: AmountKind::Estimated,
        recurrence: Recurrence::Quarterly,
        first_due: (2, 5),
        ends_on: None,
        lead: None,
        active: true,
        this_month: ThisMonth::Open,
        skipped: &[],
    },
    PlanSeed {
        name: "Streaming Bundle",
        category: "Household",
        account: "Amex Platinum",
        payee: None,
        cents: 2_999,
        kind: AmountKind::Fixed,
        recurrence: Recurrence::Monthly,
        first_due: (-6, 5),
        ends_on: None,
        lead: None,
        active: true,
        this_month: ThisMonth::Paid,
        skipped: &[],
    },
    PlanSeed {
        name: "Car Wash Membership",
        category: "Transport",
        account: "Amex Platinum",
        payee: None,
        cents: 2_500,
        kind: AmountKind::Fixed,
        recurrence: Recurrence::Monthly,
        first_due: (-4, 10),
        ends_on: None,
        lead: None,
        active: true,
        this_month: ThisMonth::Skipped,
        skipped: &[1],
    },
    PlanSeed {
        name: "Basic Fitness (closed)",
        category: "Household",
        account: "ANZ Everyday",
        payee: None,
        cents: 1_995,
        kind: AmountKind::Fixed,
        recurrence: Recurrence::Monthly,
        first_due: (-16, 12),
        ends_on: Some((-4, 12)),
        lead: None,
        active: false,
        this_month: ThisMonth::Open,
        skipped: &[],
    },
];

/// A deterministic spread for a paid cycle's actual amount: an Estimated Plan varies from 85% to
/// 114% of its estimate, and Telstra's older cycles were billed at 76.20 then 79.99, so the History
/// figures have something to show.
fn paid_cents(seed: &PlanSeed, index: u32, cycles: u32) -> i64 {
    match seed.kind {
        AmountKind::Estimated => seed.cents * (85 + i64::from(index * 7 % 30)) / 100,
        AmountKind::Fixed if seed.name == "Telstra Internet" && index + 3 < cycles => {
            if index < 6 {
                7_620
            } else {
                7_999
            }
        }
        AmountKind::Fixed => seed.cents,
    }
}

/// Seeds the handoff's Bill Plans against `accounts`, `categories` and `payees` and lays out their
/// history: every earlier-month cycle is Paid by a [`SeedPayment`] (dated a day either side of the
/// due date) unless its Plan skipped it, and this month's is left as the handoff shows it. The
/// payments name the sample Transactions numbered from `first_payment`, in order, as
/// `lib-transactions`' sample books them. A Plan whose Account, Category or Payee is missing is left
/// out.
pub fn sample_bills(
    accounts: &[AccountRef],
    categories: &[CategoryRef],
    payees: &[PayeeRef],
    first_payment: TransactionId,
    today: Date,
) -> SampleBills {
    let mut plans: Vec<BillPlan> = Vec::new();
    let mut entries: Vec<BillScheduleEntry> = Vec::new();
    let mut payments: Vec<SeedPayment> = Vec::new();
    let this_month = Period::of(today);
    let category_named = |name: &str| categories.iter().find(|c| c.name == name).map(|c| c.id);
    let payee_named = |name: &str| payees.iter().find(|p| p.name == name).map(|p| p.id);

    for seed in PLAN_SEEDS {
        let Some(account) = accounts.iter().find(|a| a.name == seed.account) else {
            continue;
        };
        let Some(category_id) = category_named(seed.category) else {
            continue;
        };
        let payee_id = match seed.payee {
            Some(name) => match payee_named(name) {
                Some(id) => Some(id),
                None => continue,
            },
            None => None,
        };
        let first_due = day_in(today, seed.first_due.0, seed.first_due.1);
        let draft = BillPlanDraft {
            name: seed.name.to_string(),
            category_id,
            unit: account.unit,
            account_id: account.id,
            payee_id,
            planned_amount: cents_money(seed.cents),
            amount_kind: seed.kind,
            recurrence: seed.recurrence,
            first_due,
            ends_on: seed.ends_on.map(|(offset, day)| day_in(today, offset, day)),
            attention_lead: seed.lead,
        };
        let Ok(id) = insert_plan_as(
            BillPlanId::seed(u32::try_from(plans.len() + 1).unwrap_or_default()),
            &mut plans,
            &mut entries,
            &draft,
            categories,
            accounts,
            today,
        ) else {
            continue;
        };

        let mine: Vec<EntryId> = entries
            .iter()
            .filter(|e| e.plan_id == id && Period::of(e.due) <= this_month)
            .map(BillScheduleEntry::id)
            .collect();
        let cycles = mine.len() as u32;
        for (index, entry_id) in (0u32..).zip(mine) {
            let resolve = if Period::of(entry_id.due) < this_month {
                if seed.skipped.contains(&index) {
                    ThisMonth::Skipped
                } else {
                    ThisMonth::Paid
                }
            } else {
                seed.this_month
            };
            match resolve {
                ThisMonth::Open => {}
                ThisMonth::Skipped => {
                    let _ = skip(&plans, &mut entries, entry_id);
                }
                ThisMonth::Paid => {
                    let shift = i64::from(index % 3) - 1;
                    let transaction_id = TransactionId::seed(
                        first_payment.seed_number() + u32::try_from(payments.len()).unwrap_or(0),
                    );
                    if let Some(found) = entry_mut(&mut entries, entry_id) {
                        found.resolution = Resolution::Paid(SplitRef {
                            transaction_id,
                            split_index: 0,
                        });
                    }
                    payments.push(SeedPayment {
                        entry: entry_id,
                        transaction_id,
                        amount: cents_money(paid_cents(seed, index, cycles)),
                        date: entry_id
                            .due
                            .add_days(i32::try_from(shift).unwrap_or_default())
                            .min(today),
                    });
                }
            }
        }
        if !seed.active {
            let _ = set_active(&mut plans, &mut entries, id, false, today);
        }
    }

    for entry in &mut entries {
        entry.row_id = seed_entry_id(entry.plan_id, entry.due);
    }
    entries.sort_by_key(|entry| (entry.due, entry.plan_id));
    SampleBills {
        seed: BillsSeed { plans, entries },
        payments,
    }
}
