//! An in-memory [`AssistantsFile`] and a [`TokenMint`] that makes the same token every time, for
//! the Interactors' tests and the contract's own run.

use std::cell::RefCell;

use crate::Result;
use crate::entity::{Assistant, Token};
use crate::protocols::{AssistantsFile, TokenMint};

/// A file held in memory, empty to start, with no modes to check.
#[derive(Debug, Default)]
pub struct InMemoryAssistantsFile {
    assistants: RefCell<Vec<Assistant>>,
}

impl InMemoryAssistantsFile {
    /// A file already holding `assistants`.
    pub fn holding(assistants: Vec<Assistant>) -> Self {
        Self {
            assistants: RefCell::new(assistants),
        }
    }
}

impl AssistantsFile for InMemoryAssistantsFile {
    fn read(&self) -> Result<Vec<Assistant>> {
        Ok(self.assistants.borrow().clone())
    }

    fn write(&self, assistants: &[Assistant]) -> Result<()> {
        *self.assistants.borrow_mut() = assistants.to_vec();
        Ok(())
    }
}

/// Mints the token of its 32 bytes, every time.
#[derive(Debug, Clone, Copy)]
pub struct FixedMint(pub [u8; 32]);

impl TokenMint for FixedMint {
    fn mint(&self) -> Token {
        Token::from_bytes(&self.0)
    }
}
