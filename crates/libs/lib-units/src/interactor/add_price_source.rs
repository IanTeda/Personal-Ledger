use crate::protocols::PriceSourcesFile;
use crate::{
    CustomSource, Endpoint, PriceSourceRecord, Result, Updates, custom_name_refusal,
    custom_source_id,
};

/// Add a Custom Price Source. Its name is its identity on every device, so it is refused when
/// another Custom source has it, trimmed and ignoring case, or it is a built-in's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddPriceSource {
    pub name: String,
    pub endpoint: Endpoint,
    pub updates: Updates,
}

impl AddPriceSource {
    /// Returns the source added.
    pub fn run(self, price_sources: &dyn PriceSourcesFile) -> Result<CustomSource> {
        if let Some(refusal) =
            custom_name_refusal(&price_sources.price_source_records(), &self.name)
        {
            tracing::info!(%refusal, "Refused to add a Price Source");
            return Err(refusal);
        }
        let name = self.name.trim().to_string();
        let source = CustomSource {
            id: custom_source_id(&name),
            name,
            endpoint: self.endpoint,
            updates: self.updates,
        };
        if let Err(refusal) = price_sources.add(&PriceSourceRecord::Custom(source.clone())) {
            tracing::info!(%refusal, "Refused to add a Price Source");
            return Err(refusal);
        }
        tracing::info!(price_source_id = %source.id, "Added a Price Source");
        Ok(source)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{InMemoryPorts, InMemoryPriceSourcesFile};
    use crate::presenter::test_support;
    use crate::{KeyPlacement, PriceSourceAuth, UnitKind, price_source};

    #[test]
    fn adding_a_custom_source_stores_it_for_every_unit_kind() {
        let _ports = InMemoryPorts::sample(test_support::now());
        let sources = InMemoryPriceSourcesFile::default();
        let endpoint = Endpoint {
            address: "https://broker.example".to_string().into(),
            request: "/price?id={symbol}".to_string().into(),
            price_path: "/price".to_string().into(),
            auth: PriceSourceAuth::ApiKey {
                placement: KeyPlacement::Param,
                name: "key".to_string().into(),
                optional: false,
            },
            headers: Vec::new().into(),
            batch: None,
            history: None,
        };

        let added = AddPriceSource {
            name: "Broker".into(),
            endpoint: endpoint.clone(),
            updates: Updates::Daily,
        }
        .run(&sources)
        .unwrap();

        let records = sources.records();
        assert_eq!(records, vec![PriceSourceRecord::Custom(added.clone())]);
        let listed = price_source(&records, "Manual entry", added.id).unwrap();
        assert_eq!((listed.name, listed.updates), ("Broker", Updates::Daily));
        assert_eq!(listed.endpoint(), Some(&endpoint));
        assert!(UnitKind::all().iter().all(|kind| listed.prices(*kind)));
    }

    fn add(name: &str) -> AddPriceSource {
        AddPriceSource {
            name: name.into(),
            endpoint: Endpoint {
                address: "https://broker.example".to_string().into(),
                request: "/price?id={symbol}".to_string().into(),
                price_path: "/price".to_string().into(),
                auth: PriceSourceAuth::None,
                headers: Vec::new().into(),
                batch: None,
                history: None,
            },
            updates: Updates::Daily,
        }
    }

    #[test]
    fn a_name_another_custom_source_has_trimmed_and_ignoring_case_is_refused() {
        let _ports = InMemoryPorts::sample(test_support::now());
        let sources = InMemoryPriceSourcesFile::default();
        add("Broker").run(&sources).unwrap();
        let before = sources.clone();

        assert_eq!(
            add("  bROKER ").run(&sources),
            Err(crate::Error::SourceNameTaken)
        );
        assert_eq!(sources, before);
    }

    #[test]
    fn a_built_ins_default_name_or_a_links_fixed_key_is_refused() {
        let _ports = InMemoryPorts::sample(test_support::now());
        let sources = InMemoryPriceSourcesFile::default();
        for name in [
            "CoinGecko",
            "yahoo finance",
            "Frankfurter",
            "yahoo-finance",
            "Manual",
        ] {
            assert_eq!(
                add(name).run(&sources),
                Err(crate::Error::SourceNameBuiltIn),
                "{name}"
            );
        }
        assert!(sources.records().is_empty());
    }

    #[test]
    fn a_name_is_stored_trimmed() {
        let _ports = InMemoryPorts::sample(test_support::now());
        let sources = InMemoryPriceSourcesFile::default();
        let added = add("  Broker ").run(&sources).unwrap();
        assert_eq!(added.name, "Broker");
    }
}
