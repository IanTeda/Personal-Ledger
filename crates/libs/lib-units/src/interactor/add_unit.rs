use lib_core::{Date, UnitId};

use crate::protocols::{UnitPricing, UnitRepository};
use crate::{Error, Precision, PriceLink, Result, UnitKind, UnitRow};

/// Add a Unit. The form has already checked the fields, so only a link naming something gone
/// refuses it. The caller picks the id, so a Unit can be quoted in itself, as the first one is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddUnit {
    pub id: UnitId,
    pub code: String,
    pub name: String,
    pub kind: UnitKind,
    pub precision: Precision,
    pub quote: UnitId,
    /// `None` for a Unit priced by hand.
    pub link: Option<PriceLink>,
    /// The day the Unit is first stored, which its price history's floor reads (ADR-0043's
    /// backfill amendment).
    pub created_on: Date,
}

impl AddUnit {
    /// Returns the Unit added.
    pub fn run(self, units: &mut dyn UnitRepository, pricing: &dyn UnitPricing) -> Result<UnitRow> {
        let (id, kind) = (self.id, self.kind);
        let outcome = self.apply(units, pricing);
        match &outcome {
            Ok(_) => tracing::info!(unit_id = %id, ?kind, "Added a Unit"),
            Err(refusal) => tracing::info!(unit_id = %id, ?kind, %refusal, "Refused to add a Unit"),
        }
        outcome
    }

    fn apply(self, units: &mut dyn UnitRepository, pricing: &dyn UnitPricing) -> Result<UnitRow> {
        if self
            .link
            .as_ref()
            .is_some_and(|link| pricing.linked(link).is_none())
        {
            return Err(Error::PriceSourceGone);
        }
        if self.quote != self.id && units.unit(self.quote).is_none() {
            return Err(Error::QuoteGone);
        }
        let unit = UnitRow {
            id: self.id,
            created_on: Some(self.created_on),
            ..UnitRow::new(
                self.code,
                self.name,
                self.kind,
                self.precision,
                self.quote,
                self.link,
            )
        };
        units.upsert_unit(unit.clone());
        Ok(unit)
    }
}

#[cfg(test)]
mod tests {

    use super::*;

    use crate::fake::{FakeUnitPricing, InMemoryPorts};
    use crate::presenter::test_support;

    fn add(quote: UnitId, link: Option<PriceLink>) -> AddUnit {
        AddUnit {
            id: UnitId::new(),
            code: "ETH".into(),
            name: "Ethereum".into(),
            kind: UnitKind::Crypto,
            precision: Precision::of_kind(UnitKind::Crypto),
            quote,
            link,
            created_on: Date::ymd(2026, 9, 19),
        }
    }

    #[test]
    fn adding_a_unit_stores_it_active_with_its_link_and_no_price() {
        let mut ports = InMemoryPorts::sample(test_support::now());
        let sources = FakeUnitPricing::default();
        let link = Some(PriceLink {
            source: "coingecko".into(),
            symbol: "ethereum".into(),
        });

        let added = add(UnitId::SEED_AUD, link.clone())
            .run(&mut ports.units, &sources)
            .unwrap();

        assert_eq!(
            (added.code.as_str(), added.name.as_str()),
            ("ETH", "Ethereum")
        );
        assert_eq!(added.link, link);
        assert!(added.prices.is_empty());
        assert!(added.is_active);
        assert_eq!(ports.units.unit(added.id), Some(added));
        assert_eq!(ports.units.units.len(), 4);
    }

    #[test]
    fn adding_a_unit_stores_the_day_it_was_given_as_created_on() {
        let mut ports = InMemoryPorts::sample(test_support::now());
        let sources = FakeUnitPricing::default();

        let added = add(UnitId::SEED_AUD, None)
            .run(&mut ports.units, &sources)
            .unwrap();

        assert_eq!(added.created_on, Some(Date::ymd(2026, 9, 19)));
        assert_eq!(
            ports.units.unit(added.id).and_then(|u| u.created_on),
            Some(Date::ymd(2026, 9, 19))
        );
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
            add(UnitId::SEED_AUD, gone).run(&mut ports.units, &sources),
            Err(Error::PriceSourceGone)
        );
        assert_eq!(ports, before);
    }

    #[test]
    fn a_quote_unit_that_is_gone_is_refused_and_nothing_is_written() {
        let mut ports = InMemoryPorts::sample(test_support::now());
        let sources = FakeUnitPricing::default();
        let before = ports.clone();

        assert_eq!(
            add(UnitId::new(), None).run(&mut ports.units, &sources),
            Err(Error::QuoteGone)
        );
        assert_eq!(ports, before);
    }

    #[test]
    fn a_unit_quoted_in_itself_is_added() {
        let mut ports = InMemoryPorts::sample(test_support::now());
        let sources = FakeUnitPricing::default();
        ports.units.units.clear();
        let id = UnitId::new();

        let added = AddUnit {
            id,
            ..add(id, None)
        }
        .run(&mut ports.units, &sources)
        .expect("a Unit may quote itself");

        assert_eq!((added.id, added.quote), (id, id));
        assert_eq!(ports.units.units, [added]);
    }
}
