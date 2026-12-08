//! The Assistant-use concern of `Root`: each use the MCP server sends, handed on the UI thread to
//! Settings › AI assistants, which dates the Assistant's Last used (#1757). The server runs on
//! Tokio and never writes `assistants.conf` (ADR-0071), so it pushes each use over a channel the
//! Shell awaits, as it awaits writes (#1787). An `impl Root` block.

use gpui::Context;

use super::Root;

impl Root {
    /// Awaits the server's uses for the window's life, handing each to Settings; stops once the
    /// window has gone or no server can send any more. Called once, by `shell::router::build`.
    pub fn start_assistant_uses(&self, cx: &mut Context<'_, Self>) {
        let Some(mut uses) = crate::assistant::take_used(cx) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            while let Some(used) = uses.recv().await {
                let handed = this.update(cx, |shell, cx| {
                    shell
                        .settings
                        .update(cx, |view, cx| view.assistants_used(vec![used], cx));
                });
                if handed.is_err() {
                    break;
                }
            }
        })
        .detach();
    }
}
