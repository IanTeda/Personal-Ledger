//! The Bills' tools: the schedule, reading the Bills page's ports with the Ledger store for the
//! financial year, and the match, skip and unskip, bound to the Open Ledger's Bills ports.

use lib_bills::BillsPorts;

use super::{DomainTools, WriteHost, bind_reads};
use crate::ports::StoredBillsPorts;

/// The Bills' read and write tools.
pub(super) fn tools() -> DomainTools {
    DomainTools {
        reads: bind_reads(
            lib_bills::assistant::tools().into_iter().map(|tool| {
                tool.bind(|ports: &StoredBillsPorts| ports as &(dyn BillsPorts + 'static))
            }),
            StoredBillsPorts::from_source,
        )
        .collect(),
        writes: lib_bills::assistant::write_tools()
            .into_iter()
            .map(|tool| tool.bind(WriteHost::bills))
            .collect(),
    }
}
