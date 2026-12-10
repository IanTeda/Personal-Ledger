use lib_core::PriceSourceId;
use secrecy::SecretString;

use crate::Result;
use crate::protocols::PriceSourcesFile;

/// What a Dialog's Save does to its source's API key (ADR-0043): a blank field keeps it, typed
/// text replaces it, and Remove key or switching the authentication to None removes it.
#[derive(Debug, Clone)]
pub enum KeyChange {
    Keep,
    Replace(SecretString),
    Remove,
}

/// Write a Price Source's API key into the device's configuration file, beside the source's Save.
/// Never undoable: a key is the device's, not the Ledger's.
#[derive(Debug, Clone)]
pub struct SavePriceSourceKey {
    pub source: PriceSourceId,
    pub change: KeyChange,
}

impl SavePriceSourceKey {
    /// Returns whether a key was stored, which clears the source's Key missing and Key rejected
    /// failures. Refused as the file refuses the write.
    pub fn run(self, keys: &dyn PriceSourcesFile) -> Result<bool> {
        let source = self.source;
        let outcome = match self.change {
            KeyChange::Keep => return Ok(false),
            KeyChange::Remove => {
                if keys.catalogue().key(source).is_none() {
                    return Ok(false);
                }
                keys.remove_key(source).map(|()| false)
            }
            KeyChange::Replace(key) => keys.set_key(source, key).map(|()| true),
        };
        match &outcome {
            Ok(true) => tracing::info!(price_source_id = %source, "Saved a Price Source's API key"),
            Ok(false) => {
                tracing::info!(price_source_id = %source, "Removed a Price Source's API key");
            }
            Err(refusal) => tracing::info!(
                price_source_id = %source,
                %refusal,
                "Refused to write a Price Source's API key"
            ),
        }
        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::InMemoryPriceSourcesFile;
    use crate::{COINGECKO, Error, KeyState};

    fn replace(key: &str) -> SavePriceSourceKey {
        SavePriceSourceKey {
            source: COINGECKO,
            change: KeyChange::Replace(key.into()),
        }
    }

    #[test]
    fn a_typed_key_replaces_the_saved_one_and_blank_keeps_it() {
        let keys = InMemoryPriceSourcesFile::default();

        assert_eq!(replace("first").run(&keys), Ok(true));
        assert_eq!(replace("second").run(&keys), Ok(true));
        let kept = SavePriceSourceKey {
            source: COINGECKO,
            change: KeyChange::Keep,
        };
        assert_eq!(kept.run(&keys), Ok(false));

        assert_eq!(keys.exposed()[&COINGECKO], "second");
    }

    #[test]
    fn remove_clears_a_saved_key() {
        let keys = InMemoryPriceSourcesFile::default();
        keys.put_key(COINGECKO, "mine");

        let removed = SavePriceSourceKey {
            source: COINGECKO,
            change: KeyChange::Remove,
        }
        .run(&keys);

        assert_eq!(removed, Ok(false));
        assert_eq!(keys.catalogue().key_state(COINGECKO), KeyState::NotSet);
    }

    #[test]
    fn an_overridden_source_refuses_the_key_and_keeps_its_own() {
        let keys = InMemoryPriceSourcesFile::default();
        keys.override_with(
            crate::PriceSourceRecord::BuiltIn(crate::BuiltInOverride {
                id: COINGECKO,
                name: "Coins".into(),
                updates: crate::Updates::Daily,
            }),
            "/etc/personal-ledger/personal-ledger.conf",
        );

        assert_eq!(replace("mine").run(&keys), Err(Error::SourceOverridden));
        assert_eq!(keys.catalogue().key_state(COINGECKO), KeyState::NotSet);
    }

    #[test]
    fn a_device_with_no_file_refuses_the_key() {
        let keys = InMemoryPriceSourcesFile {
            no_file: true,
            ..InMemoryPriceSourcesFile::default()
        };

        assert_eq!(replace("mine").run(&keys), Err(Error::NoSourcesFile));
    }
}
