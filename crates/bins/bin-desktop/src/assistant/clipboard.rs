//! The Desktop's answer to `lib-assistant`'s `Clipboard` port, the one device port it keeps:
//! `lib-mcp` answers the rest over `lib-config` and the OS random source for both Clients
//! (ADR-0071).

use gpui::{AsyncApp, ClipboardItem};
use lib_assistant::Clipboard;

/// gpui's clipboard, reached from a Presenter that holds no gpui context: each copy is a task on
/// the foreground executor, which writes once the running update has ended.
#[derive(Clone)]
pub(crate) struct DesktopClipboard(pub(crate) AsyncApp);

impl Clipboard for DesktopClipboard {
    fn copy(&self, text: &str) {
        let text = text.to_owned();
        self.0
            .spawn(async move |cx| {
                // An app already gone has no clipboard to write.
                let _ = cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(text)));
            })
            .detach();
    }
}
