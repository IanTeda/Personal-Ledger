//! The Bills' tools: the schedule, reading the Bills page's ports with the Ledger store for the
//! financial year, and the match, skip and unskip, bound to the Open Ledger's Bills ports.

use std::cell::RefCell;
use std::rc::Rc;

use lib_bills::BillsPorts;

use super::{DomainTools, Source, bind_reads, bind_writes, shared};
use crate::ports::StoredBillsPorts;
use crate::{LedgerPorts, Result};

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
        writes: bind_writes(
            lib_bills::assistant::write_tools()
                .into_iter()
                .map(|tool| tool.bind(shared::<dyn BillsPorts>)),
            load,
            LedgerPorts::bills,
        )
        .collect(),
    }
}

/// A dry run's ports: the Bills page's, over only the stores they hold.
fn load(source: &Source) -> Result<lib_bills::SharedPorts> {
    Ok(Rc::new(RefCell::new(StoredBillsPorts::from_source(
        source,
    )?)))
}
