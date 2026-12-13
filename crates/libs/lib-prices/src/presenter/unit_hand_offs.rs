//! The Unit-side pricing the Units page hands its Client through `UnitsRouter` (fetch a Unit,
//! fetch all, add the source a Unit names), written once for the two Presenters that answer it:
//! the table beside Units ([`super::PriceSourcesTablePresenter`], the TUI's) and Settings › Price
//! Sources ([`super::PriceSourcesPagePresenter`], the Desktop's, #1878).

use lib_core::{Timestamp, UnitId};
use lib_toast::{Notice, Notify, ToastKind};

use std::rc::Rc;

use lib_units::{UnitPricing as _, UnitsPorts};

use super::DevicePricing;
use super::fetch_text::{round_failed_toast, wait_begun_toast};
use super::price_sources_table::tell_started;
use crate::fetching::{FetchFailure, SharedFetching};
use crate::interactor::{FetchNow, FetchSource};
use crate::protocols::{SharedPriceSources, SourceCatalogue};
use crate::{Error, UnitRow};

/// Whether Unit `id`'s link names a source this device lacks: the one Add price source… for a
/// Unit offers.
pub(super) fn not_on_device(
    ports: &dyn UnitsPorts,
    sources: &SharedPriceSources,
    id: UnitId,
) -> bool {
    let pricing = DevicePricing::new(Rc::clone(sources));
    ports
        .units()
        .unit(id)
        .is_some_and(|unit| pricing.state(&unit).not_on_device())
}

/// Whether `unit` fetches, as [`SourceCatalogue::fetching`] says with `base` the base Unit.
pub(super) fn fetches(unit: &UnitRow, base: UnitId, catalogue: &SourceCatalogue) -> bool {
    catalogue.fetching(unit, base).source().is_some()
}

/// Asks Unit `id`'s source for its price; the response writes it. A Unit fetching isn't offered
/// on is left alone. Never undoable, so it raises no `Notice::Changed`. A source needing a key
/// this Client doesn't have sends nothing and says so in a Warning Toast; one held by its
/// `Retry-After` says so once, as the wait begins.
pub(super) fn fetch_unit<N: Notify + ?Sized>(
    ports: &dyn UnitsPorts,
    catalogue: &SourceCatalogue,
    fetching: &SharedFetching,
    now: Timestamp,
    id: UnitId,
    notify: &mut N,
) {
    let base = ports.base_unit().base_unit();
    let offered = ports
        .units()
        .unit(id)
        .is_some_and(|unit| fetches(&unit, base, catalogue));
    if !offered {
        return;
    }
    // Any other refusal is logged by the Interactor; the check above leaves none but a race.
    let sent = FetchNow { id }.run(ports, &mut fetching.borrow_mut(), now);
    if sent.is_ok() {
        if let Some(toast) = wait_begun_toast(&mut fetching.borrow_mut(), now) {
            notify.notify(toast);
        }
        return;
    }
    if !matches!(sent, Err(Error::KeyMissing)) {
        return;
    }
    if let Some(source) = ports
        .units()
        .unit(id)
        .and_then(|unit| catalogue.linked_unit(&unit))
    {
        notify.notify(Notice::Toast(
            ToastKind::Warning,
            round_failed_toast(FetchFailure::KeyMissing, source.name),
        ));
    }
}

/// Every source, one [`FetchSource`] round each in the order the sources list, each round's
/// start told. A source with a round already in flight is refused and the others still go out;
/// one that fetches no Unit, a request-less one's included, sends nothing and says nothing.
pub(super) fn fetch_all<N: Notify + ?Sized>(
    ports: &dyn UnitsPorts,
    catalogue: &SourceCatalogue,
    fetching: &SharedFetching,
    now: Timestamp,
    notify: &mut N,
) {
    let ids: Vec<_> = fetching
        .borrow()
        .catalogue()
        .sources()
        .iter()
        .map(|source| source.id)
        .collect();
    let outcomes: Vec<_> = ids
        .into_iter()
        .map(|id| {
            (
                id,
                FetchSource { id }.run(ports, &mut fetching.borrow_mut(), now),
            )
        })
        .collect();
    tell_started(catalogue, &outcomes, false, notify);
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use lib_core::PriceSourceId;

    use super::*;
    use crate::fake::{FakeTransport, InMemoryPorts};
    use crate::fetching::PriceFetching;
    use crate::presenter::test_support;
    use crate::{COINGECKO, FRANKFURTER, Precision, PriceLink, UnitKind, YAHOO_FINANCE, msg};

    fn linked(code: &str, source: PriceSourceId, symbol: &str) -> UnitRow {
        UnitRow::new(
            code.into(),
            code.into(),
            UnitKind::Currency,
            Precision::of_kind(UnitKind::Currency),
            UnitId::SEED_AUD,
            Some(PriceLink {
                source: crate::entity::LinkKeyOf::link_key(source),
                symbol: symbol.into(),
            }),
        )
    }

    struct FetchingAll {
        ports: InMemoryPorts,
        transport: FakeTransport,
        fetching: SharedFetching,
    }

    fn with(units: Vec<UnitRow>) -> FetchingAll {
        test_support::locale();
        let mut ports = InMemoryPorts::sample(test_support::now());
        ports.units.units.extend(units);
        let transport = FakeTransport::default();
        let fetching = Rc::new(RefCell::new(PriceFetching::new(
            Rc::new(transport.clone()),
            crate::fake::no_sources(),
        )));
        FetchingAll {
            ports,
            transport,
            fetching,
        }
    }

    impl FetchingAll {
        fn fetch_all(&self) -> Vec<Notice> {
            let catalogue = self.fetching.borrow().catalogue();
            let mut told = Vec::new();
            fetch_all(
                &self.ports,
                &catalogue,
                &self.fetching,
                test_support::now(),
                &mut told,
            );
            told
        }

        fn name(&self, id: PriceSourceId) -> String {
            let catalogue = self.fetching.borrow().catalogue();
            catalogue
                .source(id)
                .map(|source| source.name.to_string())
                .expect("a built-in")
        }
    }

    #[test]
    fn every_fetching_source_gets_its_own_round_and_one_in_flight_is_refused() {
        let all = with(vec![
            linked("EUR", FRANKFURTER, "EUR"),
            linked("ETH", COINGECKO, "ethereum"),
        ]);
        FetchSource { id: FRANKFURTER }
            .run(
                &all.ports,
                &mut all.fetching.borrow_mut(),
                test_support::now(),
            )
            .expect("sent");

        let told = all.fetch_all();

        assert!(told.contains(&Notice::Toast(
            ToastKind::Info,
            msg::prices_toast_already_fetching(&all.name(FRANKFURTER))
        )));
        assert!(told.contains(&Notice::Toast(
            ToastKind::Info,
            msg::prices_toast_fetching(&all.name(COINGECKO))
        )));
        assert!(all.fetching.borrow().source_asked_for(COINGECKO));
        assert_eq!(
            all.transport
                .urls()
                .into_iter()
                .filter(|url| url.contains("coingecko"))
                .collect::<Vec<_>>(),
            [
                "https://api.coingecko.com/api/v3/simple/price?ids=bitcoin,ethereum&vs_currencies=aud"
            ],
            "btc and eth in one batch"
        );
    }

    #[test]
    fn frankfurter_and_yahoo_still_ask_one_call_per_unit() {
        let all = with(vec![
            linked("EUR", FRANKFURTER, "EUR"),
            linked("USD", FRANKFURTER, "USD"),
            linked("BHP", YAHOO_FINANCE, "BHP.AX"),
            linked("CBA", YAHOO_FINANCE, "CBA.AX"),
        ]);

        let told = all.fetch_all();

        for source in [FRANKFURTER, YAHOO_FINANCE] {
            assert!(told.contains(&Notice::Toast(
                ToastKind::Info,
                msg::prices_toast_fetching(&all.name(source))
            )));
        }
        assert_eq!(
            all.transport.urls().len(),
            5,
            "one CoinGecko batch, four single calls"
        );
    }

    #[test]
    fn a_linked_unit_fetches_unless_it_is_the_base_unit() {
        let catalogue = SourceCatalogue::new(crate::fake::no_sources().read());
        let unit = UnitRow::new(
            "EUR".into(),
            "Euro".into(),
            UnitKind::Currency,
            Precision::of_kind(UnitKind::Currency),
            UnitId::SEED_AUD,
            Some(PriceLink {
                source: "frankfurter".into(),
                symbol: "EUR".into(),
            }),
        );

        assert!(fetches(&unit, UnitId::SEED_AUD, &catalogue));
        assert!(
            !fetches(&unit, unit.id, &catalogue),
            "the base has no price"
        );
    }
}
