//! The Desktop's install of `lib-mcp`'s [`AssistantHosting`] (ADR-0068, ADR-0071): a gpui
//! `Global`, installed once by the composition root with the bound tools it serves, which the
//! Shell also runs each write the hosting's channel sends on over the Open Ledger (ADR-0074). `run`
//! installs [`AssistantHosting::device`], `lib-mcp`'s server on `main`'s Tokio runtime; a UI test
//! installs one over a fake server, so no test binds a socket. With none installed the page stands
//! [`AssistantHosting::detached`]: no file, a server that never runs and no tools bound.

use std::sync::Arc;

use gpui::{App, Global};
use lib_database::AssistantTools;
use lib_mcp::AssistantHosting;

struct Installed(AssistantHosting, Arc<AssistantTools>);

impl Global for Installed {}

/// Hosts the page over `hosting` from now on, the Shell running its writes on `tools`, the ones
/// the hosting's server serves: call before the window opens.
pub fn install(hosting: AssistantHosting, tools: Arc<AssistantTools>, cx: &mut App) {
    cx.set_global(Installed(hosting, tools));
}

/// The hosting installed, or [`AssistantHosting::detached`].
pub(crate) fn hosting(cx: &App) -> AssistantHosting {
    cx.try_global::<Installed>()
        .map_or_else(AssistantHosting::detached, |installed| installed.0.clone())
}

/// The installed hosting's use channel, taken once by the Shell as it starts; none with no
/// hosting installed, or once taken (#1787).
pub(crate) fn take_used(cx: &App) -> Option<lib_mcp::Uses> {
    cx.try_global::<Installed>()?.0.take_used()
}

/// The installed hosting's write channel with the tools that run each call, the channel taken
/// once by the Shell as it starts; none with no hosting installed, or once taken.
pub(crate) fn take_writes(cx: &App) -> Option<(lib_mcp::WriteCalls, Arc<AssistantTools>)> {
    let installed = cx.try_global::<Installed>()?;
    let calls = installed.0.take_writes()?;
    Some((calls, Arc::clone(&installed.1)))
}

/// Stops the installed server as the app quits.
pub(crate) fn stop(cx: &App) {
    if let Some(installed) = cx.try_global::<Installed>() {
        installed.0.server().stop();
    }
}
