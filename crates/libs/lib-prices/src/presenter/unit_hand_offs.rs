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
use crate::interactor::{FetchAll, FetchNow};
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

/// Whether `unit` fetches: it is active, is not the `base` Unit (which has no price) and its
/// source on this device has a request.
pub(super) fn fetches(unit: &UnitRow, base: UnitId, catalogue: &SourceCatalogue) -> bool {
    unit.is_active && unit.id != base && catalogue.fetching_source(unit).is_some()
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

/// Every fetching source, one round each, each round's start told.
pub(super) fn fetch_all<N: Notify + ?Sized>(
    ports: &dyn UnitsPorts,
    catalogue: &SourceCatalogue,
    fetching: &SharedFetching,
    now: Timestamp,
    notify: &mut N,
) {
    let outcomes = FetchAll.run(ports, &mut fetching.borrow_mut(), now);
    tell_started(catalogue, &outcomes, false, notify);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Precision, PriceLink, UnitKind};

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
