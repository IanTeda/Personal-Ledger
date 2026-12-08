//! The Transactions' tools: the search and the spending totals, reading the Transactions with the
//! stores of the domains a Transaction names, as the Transactions page does.

use lib_transactions::TransactionsPorts;

use super::{DomainTools, bind_reads};
use crate::ports::StoredTransactionsPorts;

/// The Transactions' read tools; they have no writes.
pub(super) fn tools() -> DomainTools {
    DomainTools {
        reads: bind_reads(
            lib_transactions::assistant::tools()
                .into_iter()
                .map(|tool| {
                    tool.bind(|ports: &StoredTransactionsPorts| {
                        ports as &(dyn TransactionsPorts + 'static)
                    })
                }),
            StoredTransactionsPorts::from_source,
        )
        .collect(),
        writes: Vec::new(),
    }
}
