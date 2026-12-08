//! The Assistant-write concern of `Root` (ADR-0074, ADR-0075): each write tool's call the MCP
//! server sends, run on the UI thread against the Open Ledger's ports as one input through
//! `input::send`, so its commit, the cascade reload, the one `LedgerChanged` and its History entry
//! come as any input's do. The call's Toast and History label are the tool's Message naming the
//! Assistant, raised on the bin's Notice queue. An `impl Root` block.

use gpui::Context;

use super::Root;
use crate::notices::Queue;

impl Root {
    /// Awaits the server's write calls for the window's life, running each between the user's
    /// inputs, never inside one; stops once the window has gone or no server can send any more.
    /// Called once, by `shell::router::build`.
    pub fn start_assistant_writes(&self, cx: &mut Context<'_, Self>) {
        let Some(mut writes) = crate::assistant::take_writes(cx) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            while let Some(call) = writes.next().await {
                let ran = this.update(cx, |shell, cx| {
                    let path = shell.ledger_path().map(std::path::Path::to_path_buf);
                    let open = shell
                        .open
                        .as_ref()
                        .zip(path.as_deref())
                        .map(|(ledger, path)| (path, (ledger, path)));
                    call.answer(open, |(ledger, path), tool, arguments, assistant| {
                        crate::input::send(cx, |_| {
                            writes.tools().write(
                                &ledger.ports,
                                tool,
                                arguments,
                                assistant,
                                path,
                                &mut Queue,
                            )
                        })
                    });
                });
                if ran.is_err() {
                    break;
                }
            }
        })
        .detach();
    }
}
