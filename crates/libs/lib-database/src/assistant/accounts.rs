//! The Accounts' tools: the overview and the list, reading the Accounts with the Institutions and
//! Units they name, and no other store.

use lib_accounts::{AccountInstitutions, AccountRepository, AccountUnits};

use super::{DomainTools, bind_reads};
use crate::StoreSource;
use crate::adapter::store::StoredAccountRefs;
use crate::ports::StoredAccountRepository;

/// The Accounts' read tools; they have no writes.
pub(super) fn tools() -> DomainTools {
    DomainTools {
        reads: bind_reads(
            lib_accounts::assistant::tools()
                .into_iter()
                .map(|tool| tool.bind(|reads: &AccountsReads| reads as _)),
            AccountsReads::from_source,
        )
        .collect(),
        writes: Vec::new(),
    }
}

/// What the Accounts' tools read: the Accounts with the Institutions and Units they name.
struct AccountsReads {
    accounts: StoredAccountRepository,
    refs: StoredAccountRefs,
}

impl AccountsReads {
    fn from_source<S: StoreSource + ?Sized>(source: &S) -> Result<Self, S::Error> {
        Ok(Self {
            accounts: StoredAccountRepository::from_source(source)?,
            refs: StoredAccountRefs::from_source(source)?,
        })
    }
}

impl lib_accounts::assistant::AssistantReads for AccountsReads {
    fn accounts(&self) -> &dyn AccountRepository {
        &self.accounts
    }

    fn institutions(&self) -> &dyn AccountInstitutions {
        &self.refs
    }

    fn units(&self) -> &dyn AccountUnits {
        &self.refs
    }
}
