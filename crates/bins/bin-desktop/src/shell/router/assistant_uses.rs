//! The Assistant-use concern of `Root`: draining the MCP server's uses on the UI thread and
//! handing them to Settings › AI assistants, which dates each one's Last used (#1757). The server
//! runs on Tokio and never writes `assistants.conf` (ADR-0071), so the Shell polls it, as it polls
//! the writer's failures. An `impl Root` block.

use std::time::Duration;

use gpui::Context;

use super::Root;

/// How often the Shell takes the server's uses. Last used is a day, so a second late is soon
/// enough. Public so the headless tests advance past exactly this.
#[doc(hidden)]
pub const ASSISTANT_USE_POLL: Duration = Duration::from_secs(1);

impl Root {
    /// Hands Settings the Assistants used since the last poll, every [`ASSISTANT_USE_POLL`] for
    /// the window's life; a poll with none touches nothing, so nothing redraws. Stops once the
    /// window, and with it the Shell, has gone. Called once, by `shell::router::build`.
    pub fn start_assistant_uses(&self, cx: &mut Context<'_, Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                // The executor's timer, not `Timer::after`, so headless tests can advance it.
                cx.background_executor().timer(ASSISTANT_USE_POLL).await;
                let polled = this.update(cx, |shell, cx| {
                    let used = crate::assistant::take_uses(cx);
                    if !used.is_empty() {
                        shell
                            .settings
                            .update(cx, |view, cx| view.assistants_used(used, cx));
                    }
                });
                if polled.is_err() {
                    break;
                }
            }
        })
        .detach();
    }
}
