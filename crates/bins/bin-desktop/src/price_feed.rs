//! Where each Open Ledger gets its price transport (ADR-0062): the composition root installs how
//! to build one (and, for the device's Price Source tests, one of their own), `lib-prices-fetch`'s
//! over the app's Tokio runtime, and a UI test a fake. Each Ledger builds its own, so a response
//! for a closed Ledger's request never reaches the next one.
//! With none installed, nothing is fetched and `f` is offered nowhere.

use std::rc::Rc;

use gpui::{App, Global};

pub use lib_prices_fetch::Feed;

/// How each Open Ledger builds its [`Feed`]; `None` when it can't.
struct Feeds(Rc<dyn Fn() -> Option<Feed>>);

impl Global for Feeds {}

/// How the device builds the [`Feed`] its Price Source tests run on, which outlives every Ledger.
struct DeviceFeeds(Rc<dyn Fn() -> Option<Feed>>);

impl Global for DeviceFeeds {}

/// Builds every Ledger opened from now on a feed from `feeds`.
pub fn install(feeds: impl Fn() -> Option<Feed> + 'static, cx: &mut App) {
    cx.set_global(Feeds(Rc::new(feeds)));
}

/// Builds the device's Price Source tests a feed from `feeds`, once as the Shell is built.
pub fn install_device(feeds: impl Fn() -> Option<Feed> + 'static, cx: &mut App) {
    cx.set_global(DeviceFeeds(Rc::new(feeds)));
}

/// The feed for the device's Price Source tests, if one is installed and builds.
pub(crate) fn device_feed(cx: &App) -> Option<Feed> {
    let feeds = cx.try_global::<DeviceFeeds>()?.0.clone();
    feeds()
}

/// A new feed for a Ledger being opened, if one is installed and builds.
pub(crate) fn feed(cx: &App) -> Option<Feed> {
    let feeds = cx.try_global::<Feeds>()?.0.clone();
    feeds()
}

/// The feed the app fetches through: `lib-prices-fetch`'s on `runtime`, `main`'s Tokio runtime.
pub(crate) fn http(runtime: tokio::runtime::Handle) -> impl Fn() -> Option<Feed> {
    move || lib_prices_fetch::open(runtime.clone())
}
