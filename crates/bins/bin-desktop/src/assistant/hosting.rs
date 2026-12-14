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
        log: Arc::new(crate::settings::logs::CaptureLog::new(logs)),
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
    use lib_viper::assistant::AssistantToolbox;
    use serde_json::json;

    use super::*;

    /// Each row of `docs/settings.md`'s AI assistants tool table, in order, as its name and its
    /// Domain cell: a device tool's cell is reduced to `(this device)`, its setting's label left
    /// out, and a Ledger tool's is lowercased to the descriptor's `domain`.
    fn documented_tools() -> Vec<(String, String)> {
        let settings = include_str!("../../../../../docs/settings.md");
        let section = settings
            .split_once("\n## AI assistants\n")
            .expect("docs/settings.md has an AI assistants section")
            .1;
        let section = section.split("\n## ").next().unwrap_or(section);
        section
            .lines()
            .filter_map(|line| {
                let cells: Vec<&str> = line.split('|').map(str::trim).collect();
                let name = cells.get(1)?.strip_prefix('`')?.strip_suffix('`')?;
                let domain = cells.get(2)?;
                let domain = if domain.ends_with("(this device)") {
                    "(this device)".to_string()
                } else {
                    domain.to_lowercase()
                };
                Some((name.to_string(), domain))
            })
            .collect()
    }

    #[test]
    fn the_tool_table_lists_the_ledger_tools_then_the_device_tools() {
        let logs = lib_tracing::LogBuffer::new(lib_tracing::LOG_CAPACITY);
        let clock = Clock::fixed(Date::ymd(2026, 12, 14));
        let ledger: Vec<(String, String)> =
            AssistantToolbox::tools(&AssistantTools::bound(clock.clone()))
                .iter()
                .map(|tool| (tool.name.to_string(), tool.domain.to_string()))
                .collect();
        let device: Vec<(String, String)> = device_tools(logs, clock)
            .tools()
            .iter()
            .map(|tool| (tool.name.to_string(), "(this device)".to_string()))
            .collect();
        let bound: Vec<(String, String)> = ledger.into_iter().chain(device).collect();

        assert_eq!(
            documented_tools(),
            bound,
            "docs/settings.md's AI assistants table and the Assistant toolboxes (AssistantTools::bound, \
             then device_tools) differ: a new tool goes in both (ADR-0069), and a device tool's \
             row ends with (this device)"
        );
    }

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
