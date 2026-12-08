//! The Desktop's install of `lib-mcp`'s [`AssistantHosting`] (ADR-0068, ADR-0071): a gpui
//! `Global`, installed once by the composition root, with the bound tools beside it for the Shell
//! to run each write on the Open Ledger (ADR-0074). `run` installs [`AssistantHosting::device`],
//! `lib-mcp`'s server on `main`'s Tokio runtime; a UI test installs one over a fake server, so no
//! test binds a socket. With none installed the page stands [`AssistantHosting::detached`]: no
//! file, and a server that never runs.

use std::path::Path;

use gpui::{App, Entity, Global};
use lib_assistant::AssistantId;
use lib_database::AssistantTools;
use lib_mcp::AssistantHosting;

use crate::settings::state::SettingsView;

struct Installed {
    hosting: AssistantHosting,
    /// Every bound tool, whose writes the Shell runs on the Open Ledger's ports.
    tools: AssistantTools,
}

impl Global for Installed {}

/// Hosts the page over `hosting` from now on, the Shell running its writes through `tools`: call
/// before the window opens.
pub fn install(hosting: AssistantHosting, tools: AssistantTools, cx: &mut App) {
    cx.set_global(Installed { hosting, tools });
}

/// The hosting installed, or [`AssistantHosting::detached`] over the tools bound to `clock`.
pub(crate) fn hosting(clock: &lib_core::Clock, cx: &App) -> AssistantHosting {
    cx.try_global::<Installed>().map_or_else(
        || AssistantHosting::detached(&AssistantTools::bound(clock.clone())),
        |installed| installed.hosting.clone(),
    )
}

/// A Ledger opened, at `path` (none for a test's in-memory stores), or closed (`open` false):
/// tells the installed server which file to read from now on, without a restart, and the page
/// whether a Ledger is open (ADR-0068).
pub(crate) fn ledger_opened(
    settings: &Entity<SettingsView>,
    path: Option<&Path>,
    open: bool,
    cx: &mut App,
) {
    if let Some(installed) = cx.try_global::<Installed>() {
        (installed.hosting.ledger)(path);
    }
    settings.update(cx, |view, cx| view.assistants_ledger_open(open.into(), cx));
}

/// The Assistants a request has passed the installed server's bearer check as since the last
/// call, each once; none with no server installed (#1757).
pub(crate) fn take_uses(cx: &App) -> Vec<AssistantId> {
    cx.try_global::<Installed>()
        .map(|installed| installed.hosting.server.take_uses())
        .unwrap_or_default()
}

/// The installed hosting's write channel and bound tools, taken once by the Shell as it starts;
/// none with no hosting installed, or once taken.
pub(crate) fn take_writes(cx: &App) -> Option<(lib_mcp::WriteCalls, AssistantTools)> {
    let installed = cx.try_global::<Installed>()?;
    let calls = installed.hosting.calls.borrow_mut().take()?;
    Some((calls, installed.tools.clone()))
}

/// Stops the installed server as the app quits.
pub(crate) fn stop(cx: &App) {
    if let Some(installed) = cx.try_global::<Installed>() {
        installed.hosting.server.stop();
    }
}
