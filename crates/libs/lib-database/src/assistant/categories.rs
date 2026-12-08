//! The Categories' tools: the list, reading the Categories store alone, and the add and rename,
//! bound to the Categories repository and save ports: built for a dry run over only the stores
//! they hold, or the Open Ledger's for the write.

use std::cell::RefCell;
use std::rc::Rc;

use lib_categories::CategoryRepository;
use lib_categories::assistant::AssistantWrites;

use super::{DomainTools, Source, bind_reads, bind_writes};
use crate::ports::{StoredCategoriesPorts, StoredCategoryRepository};
use crate::{LedgerPorts, Result};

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
        writes: bind_writes(
            lib_categories::assistant::write_tools()
                .into_iter()
                .map(|tool| tool.bind(CategoryWrites::writes)),
            CategoryWrites::load,
            CategoryWrites::held,
        )
        .collect(),
    }
}

/// What the Categories' write tools run over: the repository the page shares and the save ports
/// a Dialog writes through, two values over the same stores.
struct CategoryWrites {
    categories: lib_categories::SharedCategories,
    save: lib_categories::SharedSavePorts,
}

impl CategoryWrites {
    /// A dry run's: the save ports over only the stores they hold, shared by both values.
    fn load(source: &Source) -> Result<Self> {
        let ports = StoredCategoriesPorts::from_source(source)?;
        Ok(Self {
            categories: Rc::new(RefCell::new(ports.clone())),
            save: Rc::new(RefCell::new(ports)),
        })
    }

    /// The Open Ledger's, as its Dialogs hold them.
    fn held(ports: &LedgerPorts) -> Self {
        Self {
            categories: ports.categories(),
            save: ports.category_save(),
        }
    }

    fn writes(&self) -> &(dyn AssistantWrites + 'static) {
        self
    }
}

impl AssistantWrites for CategoryWrites {
    fn categories(&self) -> lib_categories::SharedCategories {
        self.categories.clone()
    }

    fn save_ports(&self) -> lib_categories::SharedSavePorts {
        self.save.clone()
    }
}
