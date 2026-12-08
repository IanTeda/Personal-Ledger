//! The TUI's answers to `lib-assistant`'s `Clipboard` port, the one device port it keeps:
//! `lib-mcp` answers the rest over `lib-config` and the OS random source for both Clients
//! (ADR-0071).

use lib_assistant::Clipboard;
use tokio::sync::mpsc::UnboundedSender;

use crate::view::Action;

/// The Shell's copy, reached from a Presenter that holds no Shell: each copy is an
/// [`Action::CopyText`] on the Shell's channel, which the Shell runs through its `Outside` seam and
/// answers with its own Toast.
#[derive(Clone)]
pub struct ShellClipboard(pub UnboundedSender<Action>);

impl Clipboard for ShellClipboard {
    fn copy(&self, text: &str) {
        // A Shell already gone has no clipboard to write.
        let _ = self.0.send(Action::CopyText(text.to_owned()));
    }
}

/// Copies nowhere: for a page built with no Shell behind it.
#[derive(Debug, Clone, Copy)]
pub struct NoClipboard;

impl Clipboard for NoClipboard {
    fn copy(&self, _text: &str) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_reaches_the_shell_as_copy_text() {
        let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();

        ShellClipboard(sender).copy("plk_secret");

        assert_eq!(
            receiver.try_recv().ok(),
            Some(Action::CopyText("plk_secret".to_owned()))
        );
    }
}
