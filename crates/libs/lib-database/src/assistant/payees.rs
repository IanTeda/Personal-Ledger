//! The Payees' tools: the list, reading the Payees store alone, and the add and edit, bound to
//! the Open Ledger's Payees ports.

use lib_payees::PayeeRepository;

use super::{DomainTools, WriteHost, bind_reads};
use crate::ports::StoredPayeeRepository;

/// The Payees' read and write tools.
pub(super) fn tools() -> DomainTools {
    DomainTools {
        reads: bind_reads(
            lib_payees::assistant::tools().into_iter().map(|tool| {
                tool.bind(|payees: &StoredPayeeRepository| {
                    payees as &(dyn PayeeRepository + 'static)
                })
            }),
            StoredPayeeRepository::from_source,
        )
        .collect(),
        writes: lib_payees::assistant::write_tools()
            .into_iter()
            .map(|tool| tool.bind(WriteHost::payees))
            .collect(),
    }
}
