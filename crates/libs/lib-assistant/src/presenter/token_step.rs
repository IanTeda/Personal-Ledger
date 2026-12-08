//! The token shown once (16y, 16y·rotated): Add assistant's last step after Create and Rotate
//! token's after Rotate. It holds the token until the Dialog closes, so the two Dialogs copy it,
//! drop it and draw it one way; each keeps only its title, callout and outcome.

use std::rc::Rc;

use lib_toast::Notice;
use lib_viper::dialog::{DialogInput, DialogKeys, DialogRouter};
use lib_viper::keymap::BACK;
use lib_viper::text_field::TextEdit;
use lib_viper::view::{DialogHint, Hint};

use super::{CreatedView, access_summary};
use crate::protocols::{AssistantDomain, AssistantPorts, AssistantsOutcome, Clipboard};
use crate::{Assistant, Token, msg};

/// What a Dialog's event asks of the step while the token shows.
pub(super) enum TokenAction {
    /// `c` or Copy token.
    Copy,
    /// Done, `Enter` or `Esc`: anything that closes the Dialog.
    Close,
    Ignore,
}

impl TokenAction {
    /// A Dialog command or typed key: `c` copies, `select` and `submit` close.
    pub(super) fn of_input(input: &DialogInput) -> Self {
        match input {
            DialogInput::Text(TextEdit::Insert('c')) => Self::Copy,
            DialogInput::Select | DialogInput::Submit => Self::Close,
            _ => Self::Ignore,
        }
    }
}

/// The MCP server's loopback address an Assistant connects to, shown by the token step and the pane.
pub(super) fn mcp_address(port: u16) -> String {
    format!("http://127.0.0.1:{port}/mcp")
}

pub(super) struct TokenStep {
    clipboard: Rc<dyn Clipboard>,
    domains: Rc<[AssistantDomain]>,
    /// The MCP server's loopback address, built once from the port as the Dialog opened.
    address: String,
    /// Set when the token is first known and taken as the Dialog closes, so it is shown once.
    shown: Option<(Assistant, Token)>,
}

impl TokenStep {
    pub(super) fn new(ports: &AssistantPorts) -> Self {
        Self {
            clipboard: Rc::clone(&ports.clipboard),
            domains: Rc::clone(&ports.domains),
            address: mcp_address(ports.port.get()),
            shown: None,
        }
    }

    pub(super) fn show(&mut self, assistant: Assistant, token: Token) {
        self.shown = Some((assistant, token));
    }

    pub(super) fn is_shown(&self) -> bool {
        self.shown.is_some()
    }

    /// Copies the token, or drops it and returns its Assistant for the Dialog to close on.
    pub(super) fn handle(
        &mut self,
        action: TokenAction,
        router: &mut dyn DialogRouter<AssistantsOutcome>,
    ) -> Option<Assistant> {
        match action {
            TokenAction::Copy => {
                if let Some((_, token)) = &self.shown {
                    self.clipboard.copy(token.expose_secret());
                    router.notify(Notice::Status(msg::assistant_token_copied()));
                }
                None
            }
            TokenAction::Close => self.shown.take().map(|(assistant, _)| assistant),
            TokenAction::Ignore => None,
        }
    }

    /// The step's keys on its frame, `c` copy token · `esc` close; `c` is no Dialog command, so its
    /// chord is the key itself.
    pub(super) fn frame_hints() -> Vec<DialogHint> {
        vec![
            DialogHint::key("c", msg::assistant_hint_copy_token()),
            DialogHint::new(&[BACK], msg::assistant_hint_close()),
        ]
    }

    /// The step's status line: its frame's keys alone, since it has no confirm.
    pub(super) fn hints(keys: &DialogKeys) -> Vec<Hint> {
        keys.legend(&Self::frame_hints())
    }

    /// The connection details while the token shows, under the Dialog's own title and callout.
    pub(super) fn view(
        &self,
        title: impl FnOnce(&Assistant) -> String,
        callout: impl FnOnce(&Assistant) -> String,
    ) -> Option<CreatedView> {
        let (assistant, token) = self.shown.as_ref()?;
        Some(CreatedView {
            title: title(assistant),
            name: assistant.name.clone(),
            access_label: msg::assistant_field_access(),
            access: access_summary(&assistant.access, assistant.approve, &self.domains),
            address_label: msg::assistant_field_address(),
            address: self.address.clone(),
            token_label: msg::assistant_field_token(),
            token: token.expose_secret().to_owned(),
            copy: msg::assistant_copy(),
            copy_token: msg::assistant_copy_token(),
            done: msg::assistant_done(),
            shown_once: msg::assistant_shown_once(),
            callout: callout(assistant),
        })
    }
}
