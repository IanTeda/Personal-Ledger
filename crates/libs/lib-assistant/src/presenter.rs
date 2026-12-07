//! One Presenter per AI assistants View (#1741): the page, the Add and Edit assistant form and the
//! Revoke assistant confirmation. Each takes events through `handle` and builds a plain-data view
//! model through `view_model`, its text already localised from [`crate::msg`], so a View only
//! draws, and both Clients host the same Presenters (ADR-0071). They share the ports as
//! [`AssistantPorts`]; the page asks for its Dialogs through the
//! [`AssistantsRouter`](crate::protocols::AssistantsRouter), and each Dialog closes through
//! `lib-viper`'s `DialogRouter`.
//!
//! The MCP server never reads `assistants.conf`, so every start, Add, Edit and Revoke hands it the
//! Assistants afresh ([`hand_over`]).

mod access;
mod assistant_form;
mod assistants_page;
mod revoke_assistant;

use access::{access_summary, domain_label};
pub use assistant_form::{
    AccessField, ApproveField, AssistantField, AssistantFormEvent, AssistantFormPresenter,
    AssistantFormViewModel, CreatedView, DomainRow,
};
pub use assistants_page::{
    AssistantRow, AssistantsPageEvent, AssistantsPagePresenter, AssistantsPageViewModel,
    ServerBlock, ServerState,
};
pub use revoke_assistant::{RevokeAssistantEvent, RevokeAssistantPresenter, RevokeViewModel};

use crate::protocols::AssistantPorts;
use crate::server::ServedAssistant;
use crate::{Assistant, Error, msg};

/// Each Assistant as the server checks a request against it.
fn served(assistants: &[Assistant]) -> Vec<ServedAssistant> {
    assistants
        .iter()
        .map(|assistant| ServedAssistant {
            id: assistant.id,
            name: assistant.name.clone(),
            token_hash: assistant.token_sha256.clone(),
            access: assistant.access.clone(),
            approve: assistant.approve,
        })
        .collect()
}

/// Hands the server the Assistants kept now. A file that won't read hands it none, so an
/// Assistant just revoked can't stay served.
fn hand_over(ports: &AssistantPorts) {
    let assistants = ports.file.read().unwrap_or_else(|error| {
        tracing::warn!(%error, "Handed the Assistant server no Assistants: the file didn't read");
        Vec::new()
    });
    ports.server.set_assistants(served(&assistants));
}

/// The Message for a refusal of Add, Edit or Revoke.
fn refusal_text(error: &Error) -> String {
    match error {
        Error::NotFound(_) => msg::assistant_refusal_gone(),
        Error::NotRestricted { path, fix } => {
            msg::assistant_refusal_not_restricted(&path.display().to_string(), fix.mode())
        }
        Error::Unreadable => msg::assistant_refusal_unreadable(),
        Error::NoFile => msg::assistant_refusal_no_file(),
        Error::WriteFailed => msg::assistant_refusal_write_failed(),
        error @ Error::NameRequired => {
            debug_assert!(
                false,
                "a blank name only keeps the form from confirming: {error:?}"
            );
            tracing::error!(
                error = ?error,
                "An Assistant write was refused with an error it never returns"
            );
            msg::assistant_refusal_write_failed()
        }
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use std::rc::Rc;

    use lib_core::Clock;
    use lib_viper::dialog::{DialogKeys, dialog_keymap};
    use lib_viper::keymap::KeyBindingConfig;

    use crate::Assistant;
    use crate::fake::{
        FakeServer, FixedMint, InMemoryAssistantsFile, RecordingClipboard, RecordingSwitch,
        SampleDomains,
    };
    use crate::interactor::test_support::day;
    use crate::protocols::AssistantPorts;

    /// Composes this crate's layer into the process Locale, which every test that reads text
    /// needs.
    pub fn locale() {
        lib_locale::init_with_layers("en-US", &[crate::msg::LAYER]);
    }

    /// The fakes behind the ports, for a test to read back.
    pub struct Fakes {
        pub file: Rc<InMemoryAssistantsFile>,
        pub server: Rc<FakeServer>,
        pub switch: Rc<RecordingSwitch>,
        pub clipboard: Rc<RecordingClipboard>,
        pub ports: AssistantPorts,
    }

    /// The ports over a file holding `assistants`, the seven sample domains with Transactions the
    /// one that writes, a server that binds, and today 7 December 2026.
    pub fn fakes(assistants: Vec<Assistant>) -> Fakes {
        locale();
        let file = Rc::new(InMemoryAssistantsFile::holding(assistants));
        let server = Rc::new(FakeServer::default());
        let switch = Rc::new(RecordingSwitch::default());
        let clipboard = Rc::new(RecordingClipboard::default());
        let ports = AssistantPorts {
            file: file.clone(),
            mint: Rc::new(FixedMint([7; 32])),
            server: server.clone(),
            domains: Rc::new(SampleDomains),
            switch: switch.clone(),
            clipboard: clipboard.clone(),
            clock: Clock::fixed(day("2026-12-07")),
        };
        Fakes {
            file,
            server,
            switch,
            clipboard,
            ports,
        }
    }

    /// The Dialog keys a Dialog's legend reads, bound as `lib-shell`'s defaults bind them.
    pub fn dialog_keys() -> DialogKeys {
        DialogKeys::of(&dialog_keymap(&KeyBindingConfig::default()))
    }
}
