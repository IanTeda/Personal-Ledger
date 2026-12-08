//! The Tags' tools: the list, reading the Tags store alone, and the add and edit, bound to the
//! Open Ledger's Tags ports.

use lib_tags::TagRepository;

use super::{DomainTools, WriteHost, bind_reads};
use crate::ports::StoredTagRepository;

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
        writes: lib_tags::assistant::write_tools()
            .into_iter()
            .map(|tool| tool.bind(WriteHost::tags))
            .collect(),
    }
}
