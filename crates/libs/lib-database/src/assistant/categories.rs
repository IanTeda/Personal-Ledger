//! The Categories' tools: the list, reading the Categories store alone, and the add and rename,
//! bound to the Open Ledger's Categories repository and save ports.

use lib_categories::CategoryRepository;

use super::{DomainTools, WriteHost, bind_reads};
use crate::ports::StoredCategoryRepository;

/// The Categories' read and write tools.
pub(super) fn tools() -> DomainTools {
    DomainTools {
        reads: bind_reads(
            lib_categories::assistant::tools().into_iter().map(|tool| {
                tool.bind(|categories: &StoredCategoryRepository| {
                    categories as &(dyn CategoryRepository + 'static)
                })
            }),
            StoredCategoryRepository::from_source,
        )
        .collect(),
        writes: lib_categories::assistant::write_tools()
            .into_iter()
            .map(|tool| tool.bind(WriteHost::categories_writes))
            .collect(),
    }
}
