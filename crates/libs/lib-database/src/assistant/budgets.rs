//! The Budgets' tools: the month, reading the Budgets page's ports, and the Monthly limit, bound to
//! the Open Ledger's Budgets ports.

use std::cell::RefCell;
use std::rc::Rc;

use lib_budgets::BudgetsPorts;

use super::{DomainTools, Source, bind_reads, bind_writes, shared};
use crate::ports::StoredBudgetsPorts;
use crate::{LedgerPorts, Result};

/// The Budgets' read and write tools.
pub(super) fn tools() -> DomainTools {
    DomainTools {
        reads: bind_reads(
            lib_budgets::assistant::tools(),
            |ports: &StoredBudgetsPorts| ports as _,
            StoredBudgetsPorts::from_source,
        ),
        writes: bind_writes(
            lib_budgets::assistant::write_tools(),
            shared::<dyn BudgetsPorts>,
            load,
            LedgerPorts::budgets,
        ),
    }
}

/// A dry run's ports: the Budgets page's, over only the stores they hold.
fn load(source: &Source) -> Result<lib_budgets::SharedPorts> {
    Ok(Rc::new(RefCell::new(StoredBudgetsPorts::from_source(
        source,
    )?)))
}
