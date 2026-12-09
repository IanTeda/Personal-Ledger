use lib_core::PriceSourceId;

use crate::protocols::PriceSourceRepository;
use crate::{
    BuiltInOverride, Endpoint, Error, MANUAL_ENTRY, PriceSourceRecord, Result, Updates, built_in,
};

/// Rename and retime a Price Source. A Custom source also takes a new endpoint when `endpoint` is
/// given; a built-in stores only the name and Updates, since its endpoint is code (ADR-0043).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditPriceSource {
    pub id: PriceSourceId,
    pub name: String,
    pub updates: Updates,
    /// A Custom source's new endpoint, or `None` to keep it. Always `None` for a built-in.
    pub endpoint: Option<Endpoint>,
}

impl EditPriceSource {
    /// Returns the record written.
    pub fn run(self, price_sources: &mut dyn PriceSourceRepository) -> Result<PriceSourceRecord> {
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

    fn apply(self, price_sources: &mut dyn PriceSourceRepository) -> Result<PriceSourceRecord> {
        if self.id == MANUAL_ENTRY {
            return Err(Error::ChangeManualEntry);
        }
        let record = if built_in(self.id).is_some() {
            if self.endpoint.is_some() {
                return Err(Error::BuiltInEndpoint);
            }
            PriceSourceRecord::BuiltIn(BuiltInOverride {
                id: self.id,
                name: self.name,
                updates: self.updates,
            })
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
            if !crate::entity::same_name(&source.name, &self.name) {
                return Err(Error::SourceNameFixed);
            }
            source.updates = self.updates;
            if let Some(endpoint) = self.endpoint {
                source.endpoint = endpoint;
            }
            PriceSourceRecord::Custom(source)
        };
        price_sources.upsert_price_source(record.clone());
        Ok(record)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::InMemoryPorts;
    use crate::interactor::AddPriceSource;
    use crate::presenter::test_support;
    use crate::{COINGECKO, PriceSourceAuth, price_source};

    const MANUAL: &str = "Manual entry";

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
        }
    }

    #[test]
    fn editing_a_custom_source_rewrites_its_updates_and_endpoint() {
        let mut ports = InMemoryPorts::sample(test_support::now());
        let added = AddPriceSource {
            name: "My broker".into(),
            endpoint: endpoint("https://broker.example"),
            updates: Updates::Daily,
        }
        .run(&mut ports.price_sources)
        .unwrap();

        edit(added.id, Some(endpoint("https://new.example")))
            .run(&mut ports.price_sources)
            .unwrap();

        let records = ports.price_sources.price_source_records();
        let source = price_source(&records, MANUAL, added.id).unwrap();
        assert_eq!(
            (source.name, source.updates),
            ("My broker", Updates::Hourly)
        );
        assert_eq!(source.endpoint(), Some(&endpoint("https://new.example")));
        assert_eq!(records.len(), 1);
    }

    #[test]
    fn editing_a_custom_source_without_an_endpoint_keeps_its_endpoint() {
        let mut ports = InMemoryPorts::sample(test_support::now());
        let added = AddPriceSource {
            name: "My broker".into(),
            endpoint: endpoint("https://broker.example"),
            updates: Updates::Daily,
        }
        .run(&mut ports.price_sources)
        .unwrap();

        edit(added.id, None).run(&mut ports.price_sources).unwrap();

        let records = ports.price_sources.price_source_records();
        let source = price_source(&records, MANUAL, added.id).unwrap();
        assert_eq!(source.endpoint(), Some(&endpoint("https://broker.example")));
    }

    #[test]
    fn editing_a_built_in_stores_only_its_name_and_updates() {
        let mut ports = InMemoryPorts::sample(test_support::now());

        let written = edit(COINGECKO, None).run(&mut ports.price_sources).unwrap();

        let stored = PriceSourceRecord::BuiltIn(BuiltInOverride {
            id: COINGECKO,
            name: "My broker".into(),
            updates: Updates::Hourly,
        });
        assert_eq!(written, stored);
        assert_eq!(ports.price_sources.price_source_records(), vec![stored]);
        let records = ports.price_sources.price_source_records();
        let source = price_source(&records, MANUAL, COINGECKO).unwrap();
        assert_eq!(
            source.endpoint(),
            Some(&built_in(COINGECKO).unwrap().endpoint)
        );
    }

    #[test]
    fn a_built_ins_endpoint_manual_entry_and_a_gone_source_are_refused_and_nothing_is_written() {
        let mut ports = InMemoryPorts::sample(test_support::now());
        let before = ports.clone();

        for (request, refusal) in [
            (
                edit(COINGECKO, Some(endpoint("https://x.example"))),
                Error::BuiltInEndpoint,
            ),
            (edit(MANUAL_ENTRY, None), Error::ChangeManualEntry),
            (edit(PriceSourceId::new(), None), Error::PriceSourceGone),
        ] {
            assert_eq!(request.run(&mut ports.price_sources), Err(refusal));
        }
        assert_eq!(ports, before);
    }

    #[test]
    fn a_custom_sources_name_is_fixed_once_added_but_its_case_and_spaces_may_differ() {
        let mut ports = InMemoryPorts::sample(test_support::now());
        let added = AddPriceSource {
            name: "Broker".into(),
            endpoint: endpoint("https://broker.example"),
            updates: Updates::Daily,
        }
        .run(&mut ports.price_sources)
        .unwrap();
        let before = ports.clone();

        assert_eq!(
            edit(added.id, None).run(&mut ports.price_sources),
            Err(Error::SourceNameFixed)
        );
        assert_eq!(ports, before);
        let same = EditPriceSource {
            name: " broker".into(),
            ..edit(added.id, None)
        };
        let PriceSourceRecord::Custom(kept) = same.run(&mut ports.price_sources).unwrap() else {
            panic!("a Custom source stays Custom");
        };
        assert_eq!(
            (kept.name.as_str(), kept.updates),
            ("Broker", Updates::Hourly)
        );
    }
}
