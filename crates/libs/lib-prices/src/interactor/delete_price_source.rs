use lib_core::PriceSourceId;

use crate::protocols::{PriceSourcesFile, UnitRepository};
use crate::{CustomSource, Error, MANUAL_ENTRY, PriceSourceRecord, Result, built_in};

/// Delete a Custom Price Source. Its Units' links are left as they are: they name a source this
/// device no longer has, so they read Not on this device, and adding the name again restores them
/// (ADR-0043's amendment "a Custom source is named, and a Unit keeps a link to a source this device
/// lacks").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeletePriceSource(pub PriceSourceId);

/// What deleting a Custom source did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceSourceDeleted {
    pub source: CustomSource,
    /// How many Units' links name it, which now read Not on this device.
    pub stranded: usize,
}

impl DeletePriceSource {
    pub fn run(
        self,
        price_sources: &dyn PriceSourcesFile,
        units: &dyn UnitRepository,
    ) -> Result<PriceSourceDeleted> {
        let outcome = self.apply(price_sources, units);
        match &outcome {
            Ok(deleted) => tracing::info!(
                price_source_id = %self.0,
                units_not_on_device = deleted.stranded,
                "Deleted a Price Source"
            ),
            Err(refusal) => {
                tracing::info!(price_source_id = %self.0, %refusal, "Refused to delete a Price Source");
            }
        }
        outcome
    }

    fn apply(
        self,
        price_sources: &dyn PriceSourcesFile,
        units: &dyn UnitRepository,
    ) -> Result<PriceSourceDeleted> {
        let id = self.0;
        if id == MANUAL_ENTRY {
            return Err(Error::ChangeManualEntry);
        }
        if built_in(id).is_some() {
            return Err(Error::DeleteBuiltIn);
        }
        let source = price_sources
            .price_source_records()
            .into_iter()
            .find_map(|record| match record {
                PriceSourceRecord::Custom(source) if source.id == id => Some(source),
                _ => None,
            })
            .ok_or(Error::PriceSourceGone)?;
        let stranded = units
            .units()
            .iter()
            .filter(|unit| {
                unit.link
                    .as_ref()
                    .is_some_and(|link| lib_units::same_name(&link.source, &source.name))
            })
            .count();
        price_sources.remove(id)?;
        Ok(PriceSourceDeleted { source, stranded })
    }
}

#[cfg(test)]
mod tests {
    use lib_core::UnitId;

    use super::*;
    use crate::fake::{InMemoryPorts, InMemoryPriceSourcesFile};
    use crate::interactor::{AddPriceSource, EditPriceSource};
    use crate::presenter::test_support;
    use crate::{COINGECKO, Endpoint, FRANKFURTER, PriceSourceAuth, Updates};

    fn add_custom(sources: &InMemoryPriceSourcesFile) -> CustomSource {
        AddPriceSource {
            name: "Broker".into(),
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
        .run(sources)
        .unwrap()
    }

    #[test]
    fn deleting_a_custom_source_leaves_its_units_links_which_read_not_on_this_device() {
        let mut ports = InMemoryPorts::sample(test_support::now());
        let sources = InMemoryPriceSourcesFile::default();
        let source = add_custom(&sources);
        ports.units.units[1]
            .link
            .as_mut()
            .expect("the unit has a link")
            .source = "broker".into();
        let btc = ports.units.units[1].clone();

        let deleted = DeletePriceSource(source.id)
            .run(&sources, &ports.units)
            .unwrap();

        assert_eq!(
            deleted,
            PriceSourceDeleted {
                source,
                stranded: 1
            }
        );
        assert_eq!(ports.units.unit(UnitId::SEED_BTC).unwrap(), btc);
        let records = sources.records();
        assert!(records.is_empty());
        assert!(!crate::price_source_exists(
            &records,
            &btc.link.as_ref().expect("the unit has a link").source
        ));
    }

    #[test]
    fn deleting_a_custom_source_no_unit_uses_moves_nothing() {
        let ports = InMemoryPorts::sample(test_support::now());
        let sources = InMemoryPriceSourcesFile::default();
        let units = ports.units.clone();
        let source = add_custom(&sources);

        let deleted = DeletePriceSource(source.id)
            .run(&sources, &ports.units)
            .unwrap();

        assert_eq!(deleted.stranded, 0);
        assert_eq!(ports.units, units);
    }

    #[test]
    fn deleting_a_built_in_manual_entry_or_a_gone_source_is_refused_and_nothing_is_written() {
        let ports = InMemoryPorts::sample(test_support::now());
        let sources = InMemoryPriceSourcesFile::default();
        EditPriceSource {
            id: COINGECKO,
            name: "Coins".into(),
            updates: Updates::Daily,
            endpoint: None,
        }
        .run(&sources)
        .unwrap();
        let before = sources.clone();

        for (id, refusal) in [
            (COINGECKO, Error::DeleteBuiltIn),
            (FRANKFURTER, Error::DeleteBuiltIn),
            (MANUAL_ENTRY, Error::ChangeManualEntry),
            (PriceSourceId::new(), Error::PriceSourceGone),
        ] {
            assert_eq!(
                DeletePriceSource(id).run(&sources, &ports.units),
                Err(refusal)
            );
        }
        assert_eq!(sources, before);
    }
}
