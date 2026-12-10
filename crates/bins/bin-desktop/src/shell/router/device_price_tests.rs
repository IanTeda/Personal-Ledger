//! Settings › Price Sources' concern of `Root` (#1858): the device's Price Source tests, on a feed
//! of their own that outlives every Ledger, so a Test asked with no Ledger open, or before one
//! closes, still lands its Toast; polling them as `price_responses.rs` polls a Ledger's prices; and
//! telling the page each Ledger that opens or closes. An `impl Root` block.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use gpui::{Context, Task};
use lib_prices::presenter::{DevicePriceTests, PageLedger, Received};

use super::Root;
use super::open_ledger::OpenLedger;
use super::price_responses::PRICE_RESPONSE_POLL;
use crate::shell::view::statusline::STUB_LEDGER_FILE;

/// The device's tests and the task polling them, dropped with the window.
pub(super) struct DeviceTests {
    tests: Rc<RefCell<DevicePriceTests>>,
    _poll: Task<()>,
}

impl Root {
    /// Builds the device's tests on a feed of their own, if one builds, and hosts Settings ›
    /// Price Sources over the device's Price Sources, told the Open Ledger. Called once, after the
    /// Ledger the Client starts on has taken its feed.
    pub(super) fn host_price_sources(&mut self, cx: &mut Context<'_, Self>) {
        let clock = self.presenter.clock();
        self.device_tests = crate::price_feed::feed(cx).map(|feed| DeviceTests {
            tests: Rc::new(RefCell::new(DevicePriceTests::new(
                feed.transport,
                feed.responses,
                self.price_sources.clone(),
                clock.clone(),
            ))),
            _poll: Self::listen_for_device_tests(cx),
        });
        let tests = self
            .device_tests
            .as_ref()
            .map(|device| device.tests.borrow().fetching());
        let ledger = self.price_sources_ledger();
        let sources = self.price_sources.clone();
        let keybindings = self.keybindings.clone();
        self.settings.update(cx, |view, cx| {
            view.host_price_sources((sources, tests), clock, &keybindings, ledger, cx);
        });
    }

    /// What Settings › Price Sources reads of the Open Ledger: its Units, its fetching and its
    /// file's name. `None` with no Ledger open.
    pub(super) fn price_sources_ledger(&self) -> Option<PageLedger> {
        self.open.as_ref().map(page_ledger)
    }

    /// Polls the device's tests for as long as the returned task is held, landing each response,
    /// then pumps the calls waiting their source's call rate out once none is waiting.
    fn listen_for_device_tests(cx: &mut Context<'_, Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            loop {
                // The executor's timer, not `Timer::after`, so headless tests can advance it.
                cx.background_executor().timer(PRICE_RESPONSE_POLL).await;
                loop {
                    let received = this.update(cx, |shell, cx| shell.receive_device_test(cx));
                    match received {
                        Ok(Received::Landed) => {}
                        Ok(Received::Empty) => break,
                        Ok(Received::Gone) | Err(_) => return,
                    }
                }
            }
        })
    }

    /// Lands the next device test response, if one waits: it writes nothing, so it needs no input.
    /// Its Toast is drained onto the stack, and the window repaints, so a Dialog's Test shows its
    /// outcome. Once nothing waits, the queued calls the Clock now allows are sent.
    fn receive_device_test(&mut self, cx: &mut Context<'_, Self>) -> Received {
        let Some(device) = self.device_tests.as_ref() else {
            return Received::Gone;
        };
        let tests = device.tests.clone();
        let mut queue = crate::notices::Queue;
        let received = tests.borrow_mut().land_next(&mut queue);
        if received == Received::Empty {
            tests.borrow_mut().pump(&mut queue);
        }
        self.drain_notices(cx);
        if received == Received::Landed {
            cx.refresh_windows();
        }
        received
    }
}

/// What Settings › Price Sources reads of `open`.
pub(super) fn page_ledger(open: &OpenLedger) -> PageLedger {
    PageLedger {
        ports: open.ports.units(),
        fetching: open
            .prices
            .as_ref()
            .map(|prices| prices.borrow().fetching()),
        file: open.path().and_then(Path::file_name).map_or_else(
            || STUB_LEDGER_FILE.to_string(),
            |name| name.to_string_lossy().into_owned(),
        ),
    }
}
