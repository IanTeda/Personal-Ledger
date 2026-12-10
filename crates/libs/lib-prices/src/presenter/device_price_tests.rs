//! The device's Price Source tests (#1872): a tester of its own, beside the device's Price Sources
//! rather than any Open Ledger, so Settings › Price Sources tests a source whether or not a Ledger
//! is open. It holds its own [`PriceFetching`] over its own feed, which only ever sends tests, and
//! reads no Units: fetching stays per Ledger (ADR-0062), and a test in flight here survives a
//! Ledger opening or closing. Each Client builds one and polls it as it polls the Open Ledger's
//! [`LedgerPrices`](super::LedgerPrices); a test's form reads its result back from [`Self::fetching`],
//! and a test sent in the background raises its one Toast as it lands.

use std::rc::Rc;
use std::sync::mpsc::{Receiver, TryRecvError};

use lib_core::Clock;
use lib_toast::Notify;

use super::Received;
use super::fetch_text::wait_begun_toast;
use super::price_source_test::PriceSourceTest;
use crate::fetching::{Landing, PriceFetching, PriceResponse, PriceTransport, SharedFetching};
use crate::protocols::SharedPriceSources;

pub struct DevicePriceTests {
    fetching: SharedFetching,
    responses: Receiver<PriceResponse>,
    clock: Clock,
}

impl DevicePriceTests {
    /// The device's tests over `transport`, whose answers arrive on `responses`, on `sources`,
    /// the device's Price Sources, timed by `clock`.
    pub fn new(
        transport: Rc<dyn PriceTransport>,
        responses: Receiver<PriceResponse>,
        sources: SharedPriceSources,
        clock: Clock,
    ) -> Self {
        Self {
            fetching: PriceFetching::shared(transport, sources),
            responses,
            clock,
        }
    }

    /// The fetching every test on the device goes through: a price source form's Test and `t` on
    /// Settings › Price Sources.
    pub fn fetching(&self) -> SharedFetching {
        self.fetching.clone()
    }

    /// Lands at most one response waiting on the feed's channel: a form's test is held for the
    /// form to read, and one sent in the background raises its Toast on `notify`. Nothing is
    /// written, so the Client commits nothing.
    pub fn land_next(&mut self, notify: &mut dyn Notify) -> Received {
        match self.responses.try_recv() {
            Ok(response) => {
                let landing = self
                    .fetching
                    .borrow_mut()
                    .land_device_test(&response, self.clock.now());
                if let Landing::Test(result) = landing {
                    notify.notify(PriceSourceTest::landed_toast(&result, None));
                }
                Received::Landed
            }
            Err(TryRecvError::Empty) => Received::Empty,
            Err(TryRecvError::Disconnected) => Received::Gone,
        }
    }

    /// Releases the queued tests at the Clock's now, raising one *Waiting for…* Info Toast as a
    /// test begins to wait out its source's `Retry-After`.
    pub fn pump(&mut self, notify: &mut dyn Notify) {
        let now = self.clock.now();
        self.fetching.borrow_mut().release(now);
        let toast = wait_begun_toast(&mut self.fetching.borrow_mut(), now);
        if let Some(toast) = toast {
            notify.notify(toast);
        }
    }
}

#[cfg(test)]
mod tests {
    use lib_toast::{Notice, ToastKind};

    use super::*;
    use crate::COINGECKO;
    use crate::fake::{FakeTransport, InMemoryPriceSourcesFile};
    use crate::presenter::test_support;

    fn tests() -> (DevicePriceTests, FakeTransport) {
        test_support::locale();
        let (transport, responses) = FakeTransport::channel();
        let (_, sources) = InMemoryPriceSourcesFile::default().shared();
        let tests = DevicePriceTests::new(
            Rc::new(transport.clone()),
            responses,
            sources,
            test_support::clock(),
        );
        (tests, transport)
    }

    #[test]
    fn a_background_test_lands_its_toast_with_no_ledger_open() {
        let (mut tests, transport) = tests();
        let fetching = tests.fetching();
        let catalogue = fetching.borrow().catalogue();
        let source = catalogue.source(COINGECKO).expect("a built-in");
        let refused = PriceSourceTest::symbol_in_background(
            &fetching,
            &test_support::clock(),
            &catalogue,
            &source,
            "bitcoin",
            (None, "AUD"),
        );
        assert_eq!(refused, None);
        assert_eq!(transport.requests().len(), 1, "the test went out");

        transport.answer_last(200, r#"{"bitcoin":{"aud":92568}}"#);
        let mut notices: Vec<Notice> = Vec::new();
        assert_eq!(tests.land_next(&mut notices), Received::Landed);

        let [Notice::Toast(ToastKind::Info, text)] = notices.as_slice() else {
            panic!("one Info Toast, got {notices:?}");
        };
        assert!(
            text.starts_with("CoinGecko works: bitcoin · 92,568.00 AUD"),
            "{text}"
        );
        assert_eq!(tests.land_next(&mut notices), Received::Empty);
    }
}
