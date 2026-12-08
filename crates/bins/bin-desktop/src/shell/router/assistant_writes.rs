//! The Assistant-write concern of `Root` (ADR-0074, ADR-0075): each write tool's call the MCP
//! server sends, run on the UI thread against the Open Ledger's ports as one input through
//! `input::send`, so its commit, the cascade reload, the one `LedgerChanged` and its History entry
//! come as any input's do. The call's Toast and History label are the tool's Message naming the
//! Assistant, raised on the bin's Notice queue. An `impl Root` block.

use gpui::Context;
use lib_viper::assistant::{ToolFailure, WriteAnswer};

use super::Root;
use crate::notices::Queue;

impl Root {
    /// Awaits the server's write calls for the window's life, running each between the user's
    /// inputs, never inside one; stops once the window has gone or no server can send any more.
    /// Called once, by `shell::router::build`.
    pub fn start_assistant_writes(&self, cx: &mut Context<'_, Self>) {
        let Some((mut calls, tools)) = crate::assistant::take_writes(cx) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            while let Some(call) = calls.recv().await {
                let ran = this.update(cx, |shell, cx| {
                    let open = shell.ledger_path().map(std::path::Path::to_path_buf);
                    call.answer(open.as_deref(), |tool, arguments, assistant| {
                        crate::input::send(cx, |_| match (&shell.open, open.as_deref()) {
                            (Some(ledger), Some(path)) => tools.write(
                                &ledger.ports,
                                tool,
                                arguments,
                                assistant,
                                path,
                                &mut Queue,
                            ),
                            // `answer` only runs a call for the Ledger open now.
                            _ => WriteAnswer::Failed(ToolFailure::LedgerChanged),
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
