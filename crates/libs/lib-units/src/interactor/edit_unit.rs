use lib_core::UnitId;

use crate::protocols::{UnitPricing, UnitRepository};
use crate::{Error, Precision, PriceLink, Result, UnitKind, UnitRow};

/// Edit a Unit's code, name, Kind, Precision and Price Source link. The id stays, so editing the code leaves
/// whatever names the Unit on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditUnit {
    pub id: UnitId,
    pub code: String,
    pub name: String,
    pub kind: UnitKind,
    pub precision: Precision,
    pub quote: UnitId,
    /// `None` for a Unit priced by hand.
    pub link: Option<PriceLink>,
}

impl EditUnit {
    /// Returns the Unit as written.
    pub fn run(self, units: &mut dyn UnitRepository, pricing: &dyn UnitPricing) -> Result<UnitRow> {
        let (id, kind) = (self.id, self.kind);
        let outcome = self.apply(units, pricing);
        match &outcome {
            Ok(_) => tracing::info!(unit_id = %id, ?kind, "Edited a Unit"),
            Err(refusal) => {
                tracing::info!(unit_id = %id, ?kind, %refusal, "Refused to edit a Unit");
            }
        }
        outcome
    }

    fn apply(self, units: &mut dyn UnitRepository, pricing: &dyn UnitPricing) -> Result<UnitRow> {
        let mut unit = units.unit(self.id).ok_or(Error::UnitGone)?;
        // A link this device lacks the source of is kept as it is, never refused or rewritten.
        let source = |link: &Option<PriceLink>| link.as_ref().map(|link| link.source.clone());
        if source(&self.link) != source(&unit.link)
            && self
                .link
                .as_ref()
                .is_some_and(|link| pricing.linked(link).is_none())
        {
            return Err(Error::PriceSourceGone);
        }
        if units.unit(self.quote).is_none() {
            return Err(Error::QuoteGone);
        }
        unit.edit(
            self.code,
            self.name,
            self.kind,
            self.precision,
            self.quote,
            self.link,
        );
        units.upsert_unit(unit.clone());
        Ok(unit)
    }
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::fake::{FakeUnitPricing, InMemoryPorts};
    use crate::interactor::DeactivateUnit;
    use crate::presenter::test_support;

    fn edit(id: UnitId, quote: UnitId, link: Option<PriceLink>) -> EditUnit {
        EditUnit {
            id,
            code: "XBT".into(),
            name: "Bitcoin core".into(),
            kind: UnitKind::Crypto,
            precision: Precision::of_kind(UnitKind::Crypto),
            quote,
            link,
        }
    }

    #[test]
    fn editing_a_unit_writes_its_fields_and_keeps_its_id_and_price_in_the_same_quote() {
        let mut ports = InMemoryPorts::sample(test_support::now());
        let sources = FakeUnitPricing::default();
        let btc = ports.units.unit(UnitId::SEED_BTC).unwrap();

        let edited = edit(UnitId::SEED_BTC, btc.quote, btc.link.clone())
            .run(&mut ports.units, &sources)
            .unwrap();

        assert_eq!(edited.id, UnitId::SEED_BTC);
        assert_eq!(
            (edited.code.as_str(), edited.name.as_str()),
            ("XBT", "Bitcoin core")
        );
        assert_eq!(edited.prices, btc.prices);
        assert!(!edited.prices.is_empty());
        assert_eq!(ports.units.unit(UnitId::SEED_BTC), Some(edited));
    }

    #[test]
    fn changing_the_quote_unit_clears_the_weekly_prices() {
        let mut ports = InMemoryPorts::sample(test_support::now());
        let sources = FakeUnitPricing::default();
        let link = ports.units.unit(UnitId::SEED_BTC).unwrap().link;

        let edited = edit(UnitId::SEED_BTC, UnitId::SEED_VAS, link)
            .run(&mut ports.units, &sources)
            .unwrap();

        assert!(edited.prices.is_empty());
    }

    #[test]
    fn switching_a_unit_to_no_source_and_back_keeps_its_weekly_prices() {
        let mut ports = InMemoryPorts::sample(test_support::now());
        let sources = FakeUnitPricing::default();
        let btc = ports.units.unit(UnitId::SEED_BTC).unwrap();
        assert!(!btc.prices.is_empty());

        let by_hand = edit(UnitId::SEED_BTC, btc.quote, None)
            .run(&mut ports.units, &sources)
            .unwrap();
        assert_eq!((by_hand.link, &by_hand.prices), (None, &btc.prices));

        let relinked = edit(UnitId::SEED_BTC, btc.quote, btc.link.clone())
            .run(&mut ports.units, &sources)
            .unwrap();
        assert_eq!((relinked.link, relinked.prices), (btc.link, btc.prices));
    }

    #[test]
    fn editing_a_deactivated_unit_keeps_it_deactivated() {
        let mut ports = InMemoryPorts::sample(test_support::now());
        let sources = FakeUnitPricing::default();
        DeactivateUnit(UnitId::SEED_BTC)
            .run(&mut ports.units, &ports.base_unit)
            .unwrap();
        let btc = ports.units.unit(UnitId::SEED_BTC).unwrap();

        let edited = edit(UnitId::SEED_BTC, btc.quote, btc.link)
            .run(&mut ports.units, &sources)
            .unwrap();

        assert!(!edited.is_active);
    }

    #[test]
    fn editing_a_unit_that_is_gone_is_refused_and_nothing_is_written() {
        let mut ports = InMemoryPorts::sample(test_support::now());
        let sources = FakeUnitPricing::default();
        let before = ports.clone();

        assert_eq!(
            edit(UnitId::new(), UnitId::SEED_AUD, None).run(&mut ports.units, &sources),
            Err(Error::UnitGone)
        );
        assert_eq!(ports, before);
    }

    #[test]
    fn a_link_to_a_price_source_that_is_gone_is_refused_and_nothing_is_written() {
        let mut ports = InMemoryPorts::sample(test_support::now());
        let sources = FakeUnitPricing::default();
        let before = ports.clone();
        let gone = Some(PriceLink {
            source: "Gone broker".into(),
            symbol: "x".into(),
        });

        assert_eq!(
            edit(UnitId::SEED_BTC, UnitId::SEED_AUD, gone).run(&mut ports.units, &sources),
            Err(Error::PriceSourceGone)
        );
        assert_eq!(ports, before);
    }

    #[test]
    fn a_quote_unit_that_is_gone_is_refused_and_nothing_is_written() {
        let mut ports = InMemoryPorts::sample(test_support::now());
        let sources = FakeUnitPricing::default();
        let before = ports.clone();
        let link = ports.units.unit(UnitId::SEED_BTC).unwrap().link;

        assert_eq!(
            edit(UnitId::SEED_BTC, UnitId::new(), link).run(&mut ports.units, &sources),
            Err(Error::QuoteGone)
        );
        assert_eq!(ports, before);
    }

    #[test]
    fn a_unit_can_be_quoted_in_itself() {
        let mut ports = InMemoryPorts::sample(test_support::now());
        let sources = FakeUnitPricing::default();

        let edited = edit(UnitId::SEED_BTC, UnitId::SEED_BTC, None)
            .run(&mut ports.units, &sources)
            .expect("a Unit may quote itself");

        assert_eq!(edited.quote, UnitId::SEED_BTC);
    }
}
