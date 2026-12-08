//! The Tags' tools: the list, reading the Tags store alone, and the add and edit, bound to the
//! Open Ledger's Tags ports.

use std::cell::RefCell;
use std::rc::Rc;

use lib_tags::{TagRepository, TagsPorts};

use super::{DomainTools, Source, bind_reads, bind_writes, shared};
use crate::ports::{StoredTagRepository, StoredTagsPorts};
use crate::{LedgerPorts, Result};

/// The Tags' read and write tools.
pub(super) fn tools() -> DomainTools {
    DomainTools {
        reads: bind_reads(
            lib_tags::assistant::tools().into_iter().map(|tool| {
                tool.bind(|tags: &StoredTagRepository| tags as &(dyn TagRepository + 'static))
            }),
            StoredTagRepository::from_source,
        )
        .collect(),
        writes: bind_writes(
            lib_tags::assistant::write_tools()
                .into_iter()
                .map(|tool| tool.bind(shared::<dyn TagsPorts>)),
            load,
            LedgerPorts::tags,
        )
        .collect(),
    }
}

/// A dry run's ports: the Tags page's, over only the stores they hold.
fn load(source: &Source) -> Result<lib_tags::SharedPorts> {
    Ok(Rc::new(RefCell::new(StoredTagsPorts::from_source(source)?)))
}
