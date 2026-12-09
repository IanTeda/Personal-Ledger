//! The Assistant-use concern of `Root`: each use the MCP server sends, dated on the UI thread as
//! the Last used of the Assistant's Assistant Permission in the Open Ledger, at most once a day
//! (ADR-0076). The server runs on Tokio and never writes (ADR-0071), so it pushes each use over a
//! channel the Shell awaits, as it awaits writes (#1787). A use that dates the Permission is one
//! input through `input::offer`, so its one commit writes it outside History; one that dates
//! nothing (no Ledger open, no Permission, or dated today already) commits nothing. An `impl Root`
//! block.

use gpui::Context;
use lib_assistant::RecordUses;

use super::Root;

impl Root {
    /// Awaits the server's uses for the window's life, dating each on the Open Ledger; stops once
    /// the window has gone or no server can send any more. Called once, by
    /// `shell::router::build`.
    pub fn start_assistant_uses(&self, cx: &mut Context<'_, Self>) {
        let Some(mut uses) = crate::assistant::take_used(cx) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            while let Some(used) = uses.recv().await {
                let dated = this.update(cx, |shell, cx| {
                    let Some(ledger) = shell.open.as_ref() else {
                        return;
                    };
                    let permissions = ledger.ports.assistant_permissions();
                    let today = shell.presenter.clock().today();
                    crate::input::offer(cx, |_| {
                        let wrote = RecordUses { used, today }.run(&mut *permissions.borrow_mut());
                        ((), wrote)
                    });
                });
                if dated.is_err() {
                    break;
                }
            }
        })
        .detach();
    }
}
