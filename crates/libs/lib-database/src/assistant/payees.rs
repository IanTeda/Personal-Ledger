//! The Payees' tools: the list, reading the Payees store alone, and the add and edit, bound to
//! the Open Ledger's Payees ports.

use std::cell::RefCell;
use std::rc::Rc;

use lib_payees::{PayeeRepository, PayeesPorts};

use super::{DomainTools, Source, bind_reads, bind_writes, shared};
use crate::ports::{StoredPayeeRepository, StoredPayeesPorts};
use crate::{LedgerPorts, Result};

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
        writes: bind_writes(
            lib_payees::assistant::write_tools()
                .into_iter()
                .map(|tool| tool.bind(shared::<dyn PayeesPorts>)),
            load,
            LedgerPorts::payees,
        )
        .collect(),
    }
}

/// A dry run's ports: the Payees page's, over only the stores they hold.
fn load(source: &Source) -> Result<lib_payees::SharedPorts> {
    Ok(Rc::new(RefCell::new(StoredPayeesPorts::from_source(
        source,
    )?)))
}
