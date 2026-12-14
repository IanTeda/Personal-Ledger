//! The Desktop's install of `lib-mcp`'s [`AssistantHosting`] (ADR-0068, ADR-0071): a gpui
//! `Global`, installed once by the composition root with the bound tools it serves, which the
//! Shell also runs each write the hosting's channel sends on over the Open Ledger (ADR-0074). `run`
//! installs [`AssistantHosting::device`], `lib-mcp`'s server on `main`'s Tokio runtime, serving
//! the device's tools from [`device_tools`] beside the Ledger's (ADR-0079); a UI test
//! installs one over a fake server, so no test binds a socket. With none installed the page stands
//! [`AssistantHosting::detached`]: no file, a server that never runs and no tools bound.

use std::sync::Arc;

use gpui::{App, Global};
use lib_database::AssistantTools;
use lib_logs::assistant::LogReads;
use lib_mcp::AssistantHosting;
use lib_viper::assistant::{DeviceToolbox, DeviceTools};

struct Installed(AssistantHosting, Arc<AssistantTools>);

impl Global for Installed {}

/// The device's tools the server serves beside the Ledger's (ADR-0079): `read_log` over the log
/// capture `logs`, its entries' local times and each call's day read through `clock`.
pub fn device_tools(
    logs: lib_tracing::LogBuffer,
    clock: lib_core::Clock,
) -> Arc<dyn DeviceToolbox> {
    let reads = LogReads {
        log: Arc::new(lib_tracing::CaptureLog::new(logs)),
        clock: clock.clone(),
    };
    Arc::new(DeviceTools::new(reads, lib_logs::assistant::tools(), clock))
}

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

#[cfg(test)]
mod tests {
    use lib_core::{Clock, Date, TimeOfDay, Timestamp};
    use serde_json::json;

    use super::*;

    #[test]
    fn the_device_tools_read_the_log_the_logs_page_shows() {
        let logs = lib_tracing::LogBuffer::new(lib_tracing::LOG_CAPACITY);
        logs.push(lib_tracing::LogEntry {
            seq: 0,
            time: Timestamp::at(Date::ymd(2026, 12, 14), TimeOfDay::hms(9, 30, 0)),
            level: tracing::Level::WARN,
            target: "bin_desktop::shell".into(),
            message: "The Ledger couldn't open".into(),
            fields: Vec::new(),
        });
        let tools = device_tools(logs, Clock::fixed(Date::ymd(2026, 12, 14)));
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("a current-thread runtime builds");

        let read = runtime.block_on(tools.call("read_log", json!({})));

        assert_eq!(
            tools
                .tools()
                .iter()
                .map(|tool| tool.name)
                .collect::<Vec<_>>(),
            ["read_log"]
        );
        assert_eq!(
            read,
            Ok(json!({ "entries": [{
                "time": "2026-12-14T09:30:00",
                "level": "warn",
                "target": "bin_desktop::shell",
                "message": "The Ledger couldn't open",
                "fields": {},
            }] }))
        );
    }
}
