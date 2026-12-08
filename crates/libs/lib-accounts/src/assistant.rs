//! The Accounts' Assistant Tools (ADR-0069): `ledger_overview`, the base Unit, today, how many
//! Accounts of each Account Kind and the Net Worth, and `list_accounts`, every Account with its
//! Institution, Unit and amount. Both read today's Account model, one record with an
//! `AccountType` and one stored `balance` (#1766), over [`AssistantReads`]. Transport-free: the
//! types derive `serde` and `schemars` and the descriptors are `lib-viper`'s, so `lib-database`
//! binds them to its read snapshot and `lib-mcp` serves them without this crate knowing either.

use lib_core::{AccountType, InstitutionId, UnitId, UnitRef};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use lib_viper::assistant::{AssistantTool, ToolContext};

use crate::{
    Account, AccountInstitution, AccountInstitutions, AccountRepository, AccountUnits,
    display_order, net_worth,
};

/// The key an Assistant's access to the Accounts is set by (ADR-0070).
pub const DOMAIN: &str = "accounts";

const LEDGER_OVERVIEW: &str = "ledger_overview";

const LEDGER_OVERVIEW_DESCRIPTION: &str = "Gives an overview of the Ledger: its base Unit, today's \
     date, how many Accounts there are of each Account Kind, and the Net Worth as the Accounts \
     page shows it. Net Worth sums only the Accounts in the base Unit; Accounts in other Units are \
     listed by Unit and never summed or converted. Start here to learn the Ledger's base Unit and \
     today's date before asking other tools about a date range.";

const LIST_ACCOUNTS: &str = "list_accounts";

const LIST_ACCOUNTS_DESCRIPTION: &str = "Lists every Account on the Ledger, grouped by Account \
     Kind in the Accounts page's order, each with its Institution, its Unit and exactly one \
     amount: `balance` for Transaction and Credit Card Accounts, `outstanding_principal` for \
     Loans, `quantity` for Investments. Amounts are decimal strings in the Account's Unit, signed \
     as stored, so a debt is negative and the base-Unit amounts add up to ledger_overview's Net \
     Worth. Use an Account's id, never its name, to filter other tools by it.";

/// What the Accounts' tools read: the Accounts and the Institutions and Units they name. It stands
/// in for the Accounts' ports trait so the tools load only these three stores, not every store
/// the Accounts page reads; the day reaches them as [`ToolContext`].
pub trait AssistantReads {
    fn accounts(&self) -> &dyn AccountRepository;

    fn institutions(&self) -> &dyn AccountInstitutions;

    fn units(&self) -> &dyn AccountUnits;
}

/// The Accounts' tools, over the Accounts' reads.
pub fn tools() -> Vec<AssistantTool<dyn AssistantReads>> {
    vec![
        AssistantTool::read(
            LEDGER_OVERVIEW,
            LEDGER_OVERVIEW_DESCRIPTION,
            DOMAIN,
            ledger_overview,
        ),
        AssistantTool::read(
            LIST_ACCOUNTS,
            LIST_ACCOUNTS_DESCRIPTION,
            DOMAIN,
            list_accounts,
        ),
    ]
}

/// `ledger_overview` takes no arguments.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LedgerOverviewInput {}

/// `list_accounts` takes no arguments.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListAccounts {}

/// A Unit as an Assistant reads it: only its id and code (ADR-0069 exposes no prices).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AssistantUnit {
    pub id: String,
    /// The Unit's code, such as `aud`, which every amount in it is read in.
    pub code: String,
}

/// An Institution as an Assistant reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AssistantInstitution {
    pub id: String,
    pub name: String,
}

/// An Account Kind as a stable token (ADR-0069): Cash and Bank Accounts are both Transaction
/// Accounts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AccountKind {
    Transaction,
    CreditCard,
    Loan,
    Investment,
}

/// What a Transaction Account is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TransactionAccountType {
    Cash,
    Bank,
}

/// How many Accounts there are of each Account Kind, a Kind with none as 0.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AccountCounts {
    pub transaction: usize,
    pub credit_card: usize,
    pub loan: usize,
    pub investment: usize,
}

/// A decimal amount with the Unit it is in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AssistantAmount {
    /// A decimal string, signed: a debt is negative.
    pub amount: String,
    pub unit: AssistantUnit,
}

/// The Net Worth under the no-cross-Unit rule (`lib_accounts::net_worth`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AssistantNetWorth {
    /// The signed sum of the base-Unit Accounts' amounts; absent when the Ledger has no base Unit.
    pub base: Option<AssistantAmount>,
    /// The other Units Accounts are held in, each once: never summed into `base` or converted.
    pub held_separately: Vec<AssistantUnit>,
}

/// The Ledger at a glance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct LedgerOverview {
    /// The Unit the Net Worth is summed in; absent when the Ledger has none.
    pub base_unit: Option<AssistantUnit>,
    /// Today's date as the person's Client reads it, `YYYY-MM-DD`.
    pub today: String,
    pub account_counts: AccountCounts,
    pub net_worth: AssistantNetWorth,
}

/// Every Account, in the Accounts page's order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AccountList {
    pub accounts: Vec<AssistantAccount>,
}

/// One Account as an Assistant reads it. Exactly one of `balance`, `outstanding_principal` or
/// `quantity` is present, by its `kind`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AssistantAccount {
    /// The Account's id, which other tools filter by.
    pub id: String,
    pub name: String,
    pub kind: AccountKind,
    /// Whether a Transaction Account is cash or a bank account; absent for every other Kind.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transaction_account_type: Option<TransactionAccountType>,
    pub institution: AssistantInstitution,
    pub unit: AssistantUnit,
    /// A Transaction or Credit Card Account's balance in its Unit, a decimal string signed as
    /// stored: money held is positive, a Credit Card's debt negative.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub balance: Option<String>,
    /// A Loan's outstanding principal in its Unit, a decimal string signed as stored: the debt is
    /// negative.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outstanding_principal: Option<String>,
    /// An Investment's quantity of its Unit held, a decimal string signed as stored: positive.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quantity: Option<String>,
}

/// The Account Kind `account_type` belongs to, and for a Transaction Account which one.
fn kind(account_type: &AccountType) -> (AccountKind, Option<TransactionAccountType>) {
    match account_type {
        AccountType::Cash => (AccountKind::Transaction, Some(TransactionAccountType::Cash)),
        AccountType::Bank => (AccountKind::Transaction, Some(TransactionAccountType::Bank)),
        AccountType::CreditCard => (AccountKind::CreditCard, None),
        AccountType::Loan => (AccountKind::Loan, None),
        AccountType::Investment => (AccountKind::Investment, None),
    }
}

/// Unit `id` among `units`. The file's foreign keys keep every named Unit, so a missing one, with
/// an empty code, means a hand-edited file.
fn unit(units: &[UnitRef], id: UnitId) -> AssistantUnit {
    AssistantUnit {
        id: id.to_string(),
        code: units
            .iter()
            .find(|unit| unit.id == id)
            .map(|unit| unit.code.clone())
            .unwrap_or_default(),
    }
}

/// Institution `id` among `institutions`, its name empty only on a hand-edited file, as [`unit`]'s.
fn institution(institutions: &[AccountInstitution], id: InstitutionId) -> AssistantInstitution {
    AssistantInstitution {
        id: id.to_string(),
        name: institutions
            .iter()
            .find(|institution| institution.id == id)
            .map(|institution| institution.name.clone())
            .unwrap_or_default(),
    }
}

/// The base Unit, today, the Account counts by Kind and the Net Worth by [`net_worth`].
pub fn ledger_overview(
    reads: &dyn AssistantReads,
    _: LedgerOverviewInput,
    context: ToolContext,
) -> LedgerOverview {
    let accounts = reads.accounts().accounts();
    let units = reads.units().account_units();
    let base_unit = reads.units().account_base_unit();
    let mut account_counts = AccountCounts::default();
    for account in &accounts {
        let count = match kind(&account.account_type).0 {
            AccountKind::Transaction => &mut account_counts.transaction,
            AccountKind::CreditCard => &mut account_counts.credit_card,
            AccountKind::Loan => &mut account_counts.loan,
            AccountKind::Investment => &mut account_counts.investment,
        };
        *count += 1;
    }
    let worth = net_worth(&accounts, base_unit);
    LedgerOverview {
        base_unit: base_unit.map(|id| unit(&units, id)),
        today: context.today.to_string(),
        account_counts,
        net_worth: AssistantNetWorth {
            base: worth.base_unit.map(|id| AssistantAmount {
                amount: worth.base_net.to_string(),
                unit: unit(&units, id),
            }),
            held_separately: worth
                .held_separately
                .iter()
                .map(|id| unit(&units, *id))
                .collect(),
        },
    }
}

/// Every Account, in the Accounts page's order, each with its one amount.
pub fn list_accounts(reads: &dyn AssistantReads, _: ListAccounts, _: ToolContext) -> AccountList {
    let accounts = reads.accounts().accounts();
    let units = reads.units().account_units();
    let institutions = reads.institutions().account_institutions();
    AccountList {
        accounts: display_order(&accounts)
            .into_iter()
            .filter_map(|index| accounts.get(index))
            .map(|account| assistant_account(account, &institutions, &units))
            .collect(),
    }
}

fn assistant_account(
    account: &Account,
    institutions: &[AccountInstitution],
    units: &[UnitRef],
) -> AssistantAccount {
    let (kind, transaction_account_type) = kind(&account.account_type);
    let amount = Some(account.balance.to_string());
    let (balance, outstanding_principal, quantity) = match kind {
        AccountKind::Transaction | AccountKind::CreditCard => (amount, None, None),
        AccountKind::Loan => (None, amount, None),
        AccountKind::Investment => (None, None, amount),
    };
    AssistantAccount {
        id: account.id.to_string(),
        name: account.name.clone(),
        kind,
        transaction_account_type,
        institution: institution(institutions, account.institution),
        unit: unit(units, account.unit),
        balance,
        outstanding_principal,
        quantity,
    }
}

#[cfg(test)]
mod tests {
    use lib_core::{AccountId, Date, Money};
    use lib_viper::assistant::ToolAccess;
    use serde_json::{Value, json};

    use super::*;

    const DAY: ToolContext = ToolContext {
        today: Date::ymd(2026, 3, 15),
    };
    use crate::fake::{
        InMemoryAccountInstitutions, InMemoryAccountUnits, InMemoryAccounts, sample_institutions,
        sample_units,
    };

    struct Reads {
        accounts: InMemoryAccounts,
        institutions: InMemoryAccountInstitutions,
        units: InMemoryAccountUnits,
    }

    impl AssistantReads for Reads {
        fn accounts(&self) -> &dyn AccountRepository {
            &self.accounts
        }

        fn institutions(&self) -> &dyn AccountInstitutions {
            &self.institutions
        }

        fn units(&self) -> &dyn AccountUnits {
            &self.units
        }
    }

    fn reads(accounts: Vec<Account>) -> Reads {
        Reads {
            accounts: InMemoryAccounts { accounts },
            institutions: InMemoryAccountInstitutions {
                institutions: sample_institutions(),
            },
            units: InMemoryAccountUnits {
                units: sample_units(),
                base: Some(UnitId::SEED_AUD),
            },
        }
    }

    fn account(id: u32, account_type: AccountType, unit: UnitId, balance: &str) -> Account {
        Account {
            id: AccountId::seed(id),
            name: format!("Account {id}"),
            institution: InstitutionId::SEED_ANZ,
            account_type,
            unit,
            balance: balance.parse::<Money>().expect("a decimal literal"),
            account_number: None,
            opened_at: Date::ymd(2020, 1, 1),
        }
    }

    #[test]
    fn the_overview_reads_the_base_unit_today_and_the_sample_counts() {
        let overview = ledger_overview(
            &reads(crate::sample_accounts()),
            LedgerOverviewInput {},
            DAY,
        );

        assert_eq!(
            overview.base_unit,
            Some(AssistantUnit {
                id: UnitId::SEED_AUD.to_string(),
                code: "AUD".to_string(),
            })
        );
        assert_eq!(overview.today, "2026-03-15");
        assert_eq!(
            overview.account_counts,
            AccountCounts {
                transaction: 3,
                credit_card: 1,
                loan: 1,
                investment: 2,
            }
        );
    }

    #[test]
    fn a_kind_with_no_accounts_counts_as_zero() {
        let only_cash = vec![account(1, AccountType::Cash, UnitId::SEED_AUD, "10")];

        let overview = ledger_overview(&reads(only_cash), LedgerOverviewInput {}, DAY);

        assert_eq!(
            overview.account_counts,
            AccountCounts {
                transaction: 1,
                credit_card: 0,
                loan: 0,
                investment: 0,
            }
        );
    }

    #[test]
    fn the_net_worth_sums_the_base_unit_and_lists_other_units_unsummed() {
        let overview = ledger_overview(
            &reads(crate::sample_accounts()),
            LedgerOverviewInput {},
            DAY,
        );

        let base = overview.net_worth.base.expect("aud is the base Unit");
        assert_eq!(base.amount, "83995.87");
        assert_eq!(base.unit.code, "AUD");
        let held: Vec<&str> = overview
            .net_worth
            .held_separately
            .iter()
            .map(|unit| unit.code.as_str())
            .collect();
        assert_eq!(held, ["VAS", "BTC"]);
    }

    #[test]
    fn with_no_base_unit_there_is_no_net_figure() {
        let mut reads = reads(crate::sample_accounts());
        reads.units.base = None;

        let overview = ledger_overview(&reads, LedgerOverviewInput {}, DAY);

        assert_eq!(overview.base_unit, None);
        assert_eq!(overview.net_worth.base, None);
    }

    #[test]
    fn each_kind_carries_its_one_amount_field() {
        let accounts = vec![
            account(1, AccountType::Cash, UnitId::SEED_AUD, "240.00"),
            account(2, AccountType::Bank, UnitId::SEED_AUD, "1.50"),
            account(3, AccountType::CreditCard, UnitId::SEED_AUD, "-20.00"),
            account(4, AccountType::Loan, UnitId::SEED_AUD, "-1000.00"),
            account(5, AccountType::Investment, UnitId::SEED_BTC, "0.4120"),
        ];

        let listed = serde_json::to_value(list_accounts(&reads(accounts), ListAccounts {}, DAY))
            .expect("the list encodes");

        let amounts: Vec<Value> = listed["accounts"]
            .as_array()
            .expect("a list of Accounts")
            .iter()
            .map(|account| {
                json!({
                    "kind": account["kind"],
                    "type": account.get("transaction_account_type"),
                    "balance": account.get("balance"),
                    "outstanding_principal": account.get("outstanding_principal"),
                    "quantity": account.get("quantity"),
                })
            })
            .collect();
        assert_eq!(
            amounts,
            [
                json!({ "kind": "transaction", "type": "cash", "balance": "240.00",
                        "outstanding_principal": null, "quantity": null }),
                json!({ "kind": "transaction", "type": "bank", "balance": "1.50",
                        "outstanding_principal": null, "quantity": null }),
                json!({ "kind": "credit_card", "type": null, "balance": "-20.00",
                        "outstanding_principal": null, "quantity": null }),
                json!({ "kind": "loan", "type": null, "balance": null,
                        "outstanding_principal": "-1000.00", "quantity": null }),
                json!({ "kind": "investment", "type": null, "balance": null,
                        "outstanding_principal": null, "quantity": "0.4120" }),
            ]
        );
    }

    #[test]
    fn an_account_reads_as_its_institution_and_unit() {
        let accounts = vec![account(
            6,
            AccountType::Investment,
            UnitId::SEED_VAS,
            "1240",
        )];

        let listed = list_accounts(&reads(accounts), ListAccounts {}, DAY);

        let [vas] = listed.accounts.as_slice() else {
            panic!("one Account, found {listed:?}");
        };
        assert_eq!(vas.id, AccountId::seed(6).to_string());
        assert_eq!(vas.name, "Account 6");
        assert_eq!(
            vas.institution,
            AssistantInstitution {
                id: InstitutionId::SEED_ANZ.to_string(),
                name: "ANZ Banking Group".to_string(),
            }
        );
        assert_eq!(
            vas.unit,
            AssistantUnit {
                id: UnitId::SEED_VAS.to_string(),
                code: "VAS".to_string(),
            }
        );
    }

    #[test]
    fn the_listed_base_unit_amounts_add_up_to_the_net_worth() {
        let reads = reads(crate::sample_accounts());

        let listed = list_accounts(&reads, ListAccounts {}, DAY);
        let overview = ledger_overview(&reads, LedgerOverviewInput {}, DAY);

        let base = overview.net_worth.base.expect("aud is the base Unit");
        let sum = listed
            .accounts
            .iter()
            .filter(|account| account.unit == base.unit)
            .filter_map(|account| {
                account
                    .balance
                    .as_ref()
                    .or(account.outstanding_principal.as_ref())
                    .or(account.quantity.as_ref())
            })
            .map(|amount| amount.parse::<Money>().expect("a decimal string").0)
            .sum::<bigdecimal::BigDecimal>();
        assert_eq!(
            Money(sum),
            base.amount.parse::<Money>().expect("a decimal string")
        );
        assert_eq!(listed.accounts.len(), 7);
    }

    #[test]
    fn both_are_read_tools_of_the_accounts_domain() {
        let tools = tools();

        let names: Vec<&str> = tools.iter().map(|tool| tool.name).collect();
        assert_eq!(names, ["ledger_overview", "list_accounts"]);
        for tool in &tools {
            assert_eq!(tool.domain, "accounts");
            assert_eq!(tool.access, ToolAccess::Read);
            assert!(tool.annotations.read_only);
        }
    }

    #[test]
    fn the_tools_answer_json_with_no_arguments_and_refuse_unknown_ones() {
        let reads = reads(crate::sample_accounts());

        for tool in tools() {
            let answered = tool.call(&reads, json!({}), DAY).expect("no arguments");
            let refused = tool.call(&reads, json!({ "id": "x" }), DAY);

            assert!(answered.is_object(), "{}", tool.name);
            assert!(refused.is_err(), "{}: {refused:?}", tool.name);
        }
    }

    #[test]
    fn each_amount_field_states_its_sign_in_the_schema() {
        let tool = tools().remove(1);
        let schema = tool.output_schema.to_string();

        for field in ["balance", "outstanding_principal", "quantity"] {
            assert!(schema.contains(field), "{field}");
        }
        assert!(schema.contains("signed as stored"), "{schema}");
    }
}
