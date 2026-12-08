//! The Budgets' tools: the month, reading the Budgets page's ports, and the Monthly limit, bound to
//! the Open Ledger's Budgets ports.

use lib_budgets::BudgetsPorts;

use super::{DomainTools, WriteHost, bind_reads};
use crate::ports::StoredBudgetsPorts;

/// The Budgets' read and write tools.
pub(super) fn tools() -> DomainTools {
    DomainTools {
        reads: bind_reads(
            lib_budgets::assistant::tools().into_iter().map(|tool| {
                tool.bind(|ports: &StoredBudgetsPorts| ports as &(dyn BudgetsPorts + 'static))
            }),
            StoredBudgetsPorts::from_source,
        )
        .collect(),
        writes: lib_budgets::assistant::write_tools()
            .into_iter()
            .map(|tool| tool.bind(WriteHost::budgets))
            .collect(),
    }
}
