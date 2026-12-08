//! The Transactions' tools: the search and the spending totals, reading the Transactions with the
//! stores of the domains a Transaction names, as the Transactions page does.

use super::{DomainTools, bind_reads};
use crate::ports::StoredTransactionsPorts;

/// The Transactions' read tools; they have no writes.
pub(super) fn tools() -> DomainTools {
    DomainTools {
        reads: bind_reads(
            lib_transactions::assistant::tools(),
            |ports: &StoredTransactionsPorts| ports as _,
            StoredTransactionsPorts::from_source,
        ),
        writes: Vec::new(),
    }
}
