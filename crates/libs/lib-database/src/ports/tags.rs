//! `lib-tags`' ports answered over the stores: the Tags from the Tags store through
//! [`StoredTagRepository`], and what carries each from the Transactions, Accounts and Units stores
//! through [`StoredTagReads`] (#994, #1082, #1776).

use std::collections::HashMap;

use lib_core::TagId;
use lib_tags::{Tag, TagRepository, TagUsage, TagUse};

use crate::adapter::store::{SharedTagsStore, StoredTagReads};

/// The shared Tags store's Tags, borrowed for each call: the store's guard can't be lent out of
/// its `RefCell`. Built from the Tags store alone, so an Assistant's read loads no other (#1776).
pub(crate) struct StoredTagRepository(SharedTagsStore);

impl StoredTagRepository {
    pub(crate) fn new(tags: SharedTagsStore) -> Self {
        Self(tags)
    }

    /// The Tags over `source`'s The Tags store alone, which is all an Assistant's read of them loads.
    pub(crate) fn from_source<S: crate::StoreSource + ?Sized>(
        source: &S,
    ) -> Result<Self, S::Error> {
        Ok(Self::new(source.tags()?))
    }
}

impl TagRepository for StoredTagRepository {
    fn tags(&self) -> Vec<Tag> {
        self.0.borrow().tags().tags()
    }

    fn upsert_tag(&mut self, tag: Tag) {
        self.0.borrow_mut().tags_mut().upsert_tag(tag);
    }
}

/// [`lib_tags::TagsPorts`] over the shared Tags store, and the reads over the stores of the domains
/// that carry a Tag. A write reaches the store's recorder, so the commit names the Tags in what the
/// input wrote.
pub(crate) struct StoredTagsPorts {
    tags: StoredTagRepository,
    usage: StoredTagReads,
}

impl StoredTagsPorts {
    pub fn new(tags: SharedTagsStore, usage: StoredTagReads) -> Self {
        Self {
            tags: StoredTagRepository::new(tags),
            usage,
        }
    }

    /// The Tags page's ports over `source`'s stores: the Tags with the Transactions, Accounts and
    /// Units that carry each, and no other store, which is all an Assistant's dry run of a Tags
    /// write loads (#1783).
    pub(crate) fn from_source<S: crate::StoreSource + ?Sized>(
        source: &S,
    ) -> Result<Self, S::Error> {
        Ok(Self::new(
            source.tags()?,
            StoredTagReads {
                transactions: source.transactions()?,
                accounts: source.accounts()?,
                units: source.units()?,
            },
        ))
    }
}

impl TagRepository for StoredTagsPorts {
    fn tags(&self) -> Vec<Tag> {
        self.tags.tags()
    }

    fn upsert_tag(&mut self, tag: Tag) {
        self.tags.upsert_tag(tag);
    }
}

impl TagUsage for StoredTagsPorts {
    fn tag_usage(&self, id: TagId) -> TagUse {
        self.usage.tag_usage(id)
    }

    fn transactions_by_tag(&self, ids: &[TagId]) -> HashMap<TagId, usize> {
        self.usage.transactions_by_tag(ids)
    }
}

#[cfg(test)]
mod tests {
    use lib_tags::TagDraft;
    use lib_tags::interactor::{AddTag, DeactivateTag, EditTag, ReactivateTag};

    use crate::ports::test_support::{fakes, file};
    use crate::{Domain, LedgerPorts};

    fn draft(name: &str) -> TagDraft {
        TagDraft {
            name: name.into(),
            color: None,
        }
    }

    #[test]
    fn each_tags_write_reports_the_tags_written_on_either() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        for ledger in [fakes(), file(dir.path())] {
            let LedgerPorts { tags, commit, .. } = ledger;
            let wrote = |write: &dyn Fn(&mut dyn lib_tags::TagRepository)| {
                write(&mut *tags.borrow_mut());
                commit.commit().wrote
            };

            let id = std::cell::Cell::new(None);
            assert_eq!(
                wrote(&|ports| id.set(Some(
                    AddTag(draft("holiday")).run(ports).expect("a new name").id
                ))),
                [Domain::Tags],
                "an add"
            );
            let id = id.get().expect("the add's Tag");
            assert_eq!(
                wrote(&|ports| {
                    EditTag {
                        id,
                        draft: draft("holidays"),
                    }
                    .run(ports)
                    .expect("the Tag exists");
                }),
                [Domain::Tags],
                "an edit"
            );
            assert_eq!(
                wrote(&|ports| {
                    DeactivateTag(id).run(ports).expect("an active Tag");
                }),
                [Domain::Tags],
                "a deactivate"
            );
            assert_eq!(
                wrote(&|ports| {
                    ReactivateTag(id).run(ports).expect("an inactive Tag");
                }),
                [Domain::Tags],
                "a reactivate"
            );
        }
    }

    #[test]
    fn a_tags_read_reports_nothing_written() {
        let ledger = fakes();

        let _ = ledger.tags.borrow().tags();
        let _ = ledger.tags.borrow().tag_usage(lib_core::TagId::seed(1));

        assert!(ledger.commit.commit().is_empty());
    }

    #[test]
    fn the_tag_removal_bundle_reads_and_removes_over_the_same_stores_on_either() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        for ledger in [fakes(), file(dir.path())] {
            let lib_tag_removal::TagRemovalPorts { removal, reads } = ledger.tag_removal();
            let tag = reads.tags_by_usage().pop().expect("a sample Tag").tag.id;

            lib_tag_removal::interactor::RemoveTag { id: tag }
                .run(&mut *removal.borrow_mut())
                .expect("a sample Tag removes");

            let wrote = ledger.commit().commit().wrote;
            assert!(wrote.contains(&Domain::Tags), "{wrote:?}");
            assert!(reads.tag_count(tag).is_none());
        }
    }

    #[test]
    fn the_import_bundle_reads_payees_and_categories_and_keeps_the_statement_given_on_either() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        for ledger in [fakes(), file(dir.path())] {
            let today = lib_core::Date::ymd(2026, 3, 15);
            let statement = std::rc::Rc::new(lib_transaction_import::SeededStatement::stub(today));
            let ports = ledger.transaction_import(statement);

            assert!(!ports.payees.borrow().import_payees().is_empty());
            assert!(!ports.categories.import_categories().is_empty());
        }
    }
}
