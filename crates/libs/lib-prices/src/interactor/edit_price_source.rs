use lib_core::PriceSourceId;

use crate::protocols::{PriceSourcesFile, SourceLayer};
use crate::{BuiltInOverride, Endpoint, Error, PriceSourceRecord, Result, Updates, built_in};

/// Rename and retime a Price Source. A Custom source also takes its request and note, each
/// replacing the stored one; a built-in stores only the name and Updates, since its endpoint is
/// code (ADR-0043).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditPriceSource {
    pub id: PriceSourceId,
    pub name: String,
    pub updates: Updates,
    /// A Custom source's request, `None` for none, so it stops fetching. Always `None` for a
    /// built-in.
    pub endpoint: Option<Endpoint>,
    /// A Custom source's note, `None` for none. Ignored for a built-in.
    pub note: Option<String>,
}

impl EditPriceSource {
    /// Returns the record written.
    pub fn run(self, price_sources: &dyn PriceSourcesFile) -> Result<PriceSourceRecord> {
        let (id, endpoint_changed) = (self.id, self.endpoint.is_some());
        let outcome = self.apply(price_sources);
        match &outcome {
            Ok(_) => {
                tracing::info!(price_source_id = %id, endpoint_changed, "Edited a Price Source")
            }
            Err(refusal) => tracing::info!(
                price_source_id = %id,
                endpoint_changed,
                %refusal,
                "Refused to edit a Price Source"
            ),
        }
        outcome
    }

    fn apply(self, price_sources: &dyn PriceSourcesFile) -> Result<PriceSourceRecord> {
        let catalogue = price_sources.catalogue();
        if catalogue.overridden_by(self.id).is_some() {
            return Err(Error::SourceOverridden);
        }
        let record = if built_in(self.id).is_some() {
            if self.endpoint.is_some() {
                return Err(Error::BuiltInEndpoint);
            }
            let record = PriceSourceRecord::BuiltIn(BuiltInOverride {
                id: self.id,
                name: self.name,
                updates: self.updates,
            });
            // A built-in on its defaults has no section yet.
            match catalogue.layer(self.id) {
                Some(SourceLayer::User) => price_sources.replace(&record)?,
                _ => price_sources.add(&record)?,
            }
            return Ok(record);
        } else {
            let mut source = price_sources
                .price_source_records()
                .into_iter()
                .find_map(|record| match record {
                    PriceSourceRecord::Custom(source) if source.id == self.id => Some(source),
                    _ => None,
                })
                .ok_or(Error::PriceSourceGone)?;
            // Its Units' links name it, so a rename would strand them: Delete and Add instead.
            if !lib_units::same_name(&source.name, &self.name) {
                return Err(Error::SourceNameFixed);
            }
            source.updates = self.updates;
            source.endpoint = self.endpoint;
            source.note = self.note;
            PriceSourceRecord::Custom(source)
        };
        price_sources.replace(&record)?;
        Ok(record)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::InMemoryPriceSourcesFile;
    use crate::interactor::AddPriceSource;
    use crate::{COINGECKO, PriceSourceAuth, price_source};

    fn endpoint(address: &str) -> Endpoint {
        Endpoint {
            address: address.to_string().into(),
            request: "/price?id={symbol}".to_string().into(),
            price_path: "/price".to_string().into(),
            auth: PriceSourceAuth::None,
            headers: Vec::new().into(),
            batch: None,
            history: None,
        }
    }

    fn edit(id: PriceSourceId, endpoint: Option<Endpoint>) -> EditPriceSource {
        EditPriceSource {
            id,
            name: "My broker".into(),
            updates: Updates::Hourly,
            endpoint,
            note: None,
        }
    }

    #[test]
    fn editing_a_custom_source_rewrites_its_updates_and_endpoint() {
        let sources = InMemoryPriceSourcesFile::default();
        let added = AddPriceSource {
            name: "My broker".into(),
            endpoint: Some(endpoint("https://broker.example")),
            note: None,
            updates: Updates::Daily,
        }
        .run(&sources)
        .unwrap();

        edit(added.id, Some(endpoint("https://new.example")))
            .run(&sources)
            .unwrap();

        let records = sources.records();
        let source = price_source(&records, added.id).unwrap();
        assert_eq!(
            (source.name, source.updates),
            ("My broker", Updates::Hourly)
        );
        assert_eq!(source.endpoint(), Some(&endpoint("https://new.example")));
        assert_eq!(records.len(), 1);
    }

    #[test]
    fn editing_a_custom_source_without_an_endpoint_clears_its_request_and_takes_its_note() {
        let sources = InMemoryPriceSourcesFile::default();
        let added = AddPriceSource {
            name: "My broker".into(),
            endpoint: Some(endpoint("https://broker.example")),
            note: None,
            updates: Updates::Daily,
        }
        .run(&sources)
        .unwrap();

        EditPriceSource {
            note: Some("Their statement".into()),
            ..edit(added.id, None)
        }
        .run(&sources)
        .unwrap();

        let records = sources.records();
        let source = price_source(&records, added.id).unwrap();
        assert_eq!(source.endpoint(), None);
        let PriceSourceRecord::Custom(stored) = &records[0] else {
            panic!("a Custom source stays Custom");
        };
        assert_eq!(stored.note.as_deref(), Some("Their statement"));
    }

    #[test]
    fn editing_a_built_in_stores_only_its_name_and_updates() {
        let sources = InMemoryPriceSourcesFile::default();

        let written = edit(COINGECKO, None).run(&sources).unwrap();

        let stored = PriceSourceRecord::BuiltIn(BuiltInOverride {
            id: COINGECKO,
            name: "My broker".into(),
            updates: Updates::Hourly,
        });
        assert_eq!(written, stored);
        assert_eq!(sources.records(), vec![stored]);
        let records = sources.records();
        let source = price_source(&records, COINGECKO).unwrap();
        assert_eq!(
            source.endpoint(),
            Some(&built_in(COINGECKO).unwrap().endpoint)
        );
    }

    #[test]
    fn a_built_ins_endpoint_and_a_gone_source_are_refused_and_nothing_is_written() {
        let sources = InMemoryPriceSourcesFile::default();
        let before = sources.clone();

        for (request, refusal) in [
            (
                edit(COINGECKO, Some(endpoint("https://x.example"))),
                Error::BuiltInEndpoint,
            ),
            (edit(PriceSourceId::new(), None), Error::PriceSourceGone),
        ] {
            assert_eq!(request.run(&sources), Err(refusal));
        }
        assert_eq!(sources, before);
    }

    #[test]
    fn a_custom_sources_name_is_fixed_once_added_but_its_case_and_spaces_may_differ() {
        let sources = InMemoryPriceSourcesFile::default();
        let added = AddPriceSource {
            name: "Broker".into(),
            endpoint: Some(endpoint("https://broker.example")),
            note: None,
            updates: Updates::Daily,
        }
        .run(&sources)
        .unwrap();
        let before = sources.clone();

        assert_eq!(
            edit(added.id, None).run(&sources),
            Err(Error::SourceNameFixed)
        );
        assert_eq!(sources, before);
        let same = EditPriceSource {
            name: " broker".into(),
            ..edit(added.id, None)
        };
        let PriceSourceRecord::Custom(kept) = same.run(&sources).unwrap() else {
            panic!("a Custom source stays Custom");
        };
        assert_eq!(
            (kept.name.as_str(), kept.updates),
            ("Broker", Updates::Hourly)
        );
    }
}
