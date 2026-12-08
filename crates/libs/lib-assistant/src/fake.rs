//! An in-memory [`AssistantsFile`] and a [`TokenMint`] that makes the same token every time, for
//! the Interactors' tests and the contract's own run, and in-memory answers to the page's other
//! ports and Routers, for the Presenters' tests and a Client's UI tests.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;

use lib_toast::{Notice, Notify};
use lib_viper::dialog::DialogRouter;

use crate::entity::{Assistant, AssistantId, Token};
use crate::protocols::{
    AssistantDomain, AssistantDomains, AssistantServer, AssistantsDialog, AssistantsFile,
    AssistantsOutcome, AssistantsRouter, Clipboard, ServerSwitch, TokenMint,
};
use crate::server::{Reason, ServedAssistant, ServerStatus};
use crate::{Error, Result};

/// A file held in memory, empty to start, with no modes to check.
#[derive(Debug, Default)]
pub struct InMemoryAssistantsFile {
    assistants: RefCell<Vec<Assistant>>,
    /// What every read and write refuses with, as a loosened or garbled file does.
    refusal: RefCell<Option<Error>>,
    writes: Cell<usize>,
    reads: Cell<usize>,
}

impl InMemoryAssistantsFile {
    /// A file already holding `assistants`.
    pub fn holding(assistants: Vec<Assistant>) -> Self {
        Self {
            assistants: RefCell::new(assistants),
            refusal: RefCell::new(None),
            writes: Cell::new(0),
            reads: Cell::new(0),
        }
    }

    /// How many reads have been made, refused or not.
    pub fn reads(&self) -> usize {
        self.reads.get()
    }

    /// How many writes have landed.
    pub fn writes(&self) -> usize {
        self.writes.get()
    }

    /// From now on every read and write refuses with `refusal`, or none with `None`;
    /// [`Error::WriteFailed`] refuses only the writes, as a full disk does.
    pub fn refuse(&self, refusal: Option<Error>) {
        *self.refusal.borrow_mut() = refusal;
    }

    fn refused(&self, writing: bool) -> Result<()> {
        match self.refusal.borrow().clone() {
            Some(Error::WriteFailed) if !writing => Ok(()),
            Some(refusal) => Err(refusal),
            None => Ok(()),
        }
    }
}

impl AssistantsFile for InMemoryAssistantsFile {
    fn read(&self) -> Result<Vec<Assistant>> {
        self.reads.set(self.reads.get() + 1);
        self.refused(false)?;
        Ok(self.assistants.borrow().clone())
    }

    fn write(&self, assistants: &[Assistant]) -> Result<()> {
        self.refused(true)?;
        *self.assistants.borrow_mut() = assistants.to_vec();
        self.writes.set(self.writes.get() + 1);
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

/// An in-memory MCP server: it answers each start with [`Self::answer`]'s status (On by default),
/// and keeps every list of Assistants and every Ledger it is handed, for a test to read back. No socket is bound,
/// so a UI test can switch it on (ADR-0071).
#[derive(Debug, Default)]
pub struct FakeServer {
    /// What the next start answers in place of On, such as `NotRunning(AddrInUse)`.
    refusal: Cell<Option<Reason>>,
    status: Cell<Option<ServerStatus>>,
    handed: RefCell<Vec<Vec<ServedAssistant>>>,
    used: RefCell<Vec<AssistantId>>,
    ledgers: RefCell<Vec<Option<PathBuf>>>,
}

impl FakeServer {
    /// Each start from now on is Not running for `reason`, or On again with `None`.
    pub fn answer(&self, reason: Option<Reason>) {
        self.refusal.set(reason);
    }

    /// A request from `id` passed the bearer check, as [`AssistantServer::take_uses`] next reports.
    pub fn used_by(&self, id: AssistantId) {
        let mut used = self.used.borrow_mut();
        if !used.contains(&id) {
            used.push(id);
        }
    }

    /// Every list of Assistants handed over, oldest first.
    pub fn handed(&self) -> Vec<Vec<ServedAssistant>> {
        self.handed.borrow().clone()
    }

    /// Every Ledger the server was pointed at, oldest first, `None` for none open.
    pub fn ledgers(&self) -> Vec<Option<PathBuf>> {
        self.ledgers.borrow().clone()
    }
}

impl AssistantServer for FakeServer {
    fn start(&self, port: u16) -> ServerStatus {
        if let Some(on @ ServerStatus::On { .. }) = self.status.get() {
            return on;
        }
        let status = match self.refusal.get() {
            Some(reason) => ServerStatus::NotRunning(reason),
            None => ServerStatus::On { port },
        };
        self.status.set(Some(status));
        status
    }

    fn stop(&self) {
        self.status.set(None);
    }

    fn status(&self) -> ServerStatus {
        self.status.get().unwrap_or(ServerStatus::Off)
    }

    fn set_assistants(&self, assistants: Vec<ServedAssistant>) {
        self.handed.borrow_mut().push(assistants);
    }

    fn take_uses(&self) -> Vec<AssistantId> {
        std::mem::take(&mut *self.used.borrow_mut())
    }

    fn set_ledger(&self, ledger: Option<PathBuf>) {
        self.ledgers.borrow_mut().push(ledger);
    }
}

/// The seven domains with Assistant Tools (ADR-0070), Transactions declaring a write tool, as the
/// mockups draw them, so a test sees Read & write offered on one and dim on the rest.
#[derive(Debug, Clone, Copy, Default)]
pub struct SampleDomains;

impl AssistantDomains for SampleDomains {
    fn domains(&self) -> Vec<AssistantDomain> {
        [
            "accounts",
            "categories",
            "payees",
            "tags",
            "transactions",
            "budgets",
            "bills",
        ]
        .into_iter()
        .map(|key| AssistantDomain {
            key: key.to_owned(),
            writes: key == "transactions",
        })
        .collect()
    }
}

/// The server switch, keeping each value written; [`Self::fail`] makes the writes refuse.
#[derive(Debug, Default)]
pub struct RecordingSwitch {
    written: RefCell<Vec<bool>>,
    fails: Cell<bool>,
}

impl RecordingSwitch {
    pub fn fail(&self) {
        self.fails.set(true);
    }

    /// Each value written, oldest first.
    pub fn written(&self) -> Vec<bool> {
        self.written.borrow().clone()
    }
}

impl ServerSwitch for RecordingSwitch {
    fn write_enabled(&self, enabled: bool) -> Result<()> {
        if self.fails.get() {
            return Err(Error::WriteFailed);
        }
        self.written.borrow_mut().push(enabled);
        Ok(())
    }
}

/// A clipboard keeping each text copied.
#[derive(Debug, Default)]
pub struct RecordingClipboard {
    copied: RefCell<Vec<String>>,
}

impl RecordingClipboard {
    pub fn copied(&self) -> Vec<String> {
        self.copied.borrow().clone()
    }
}

impl Clipboard for RecordingClipboard {
    fn copy(&self, text: &str) {
        self.copied.borrow_mut().push(text.to_owned());
    }
}

/// A Router for the page that opens every Dialog asked for and keeps what it was asked, for a
/// test to read back.
#[derive(Debug, Default)]
pub struct RecordingRouter {
    pub opened: Vec<AssistantsDialog>,
    pub notices: Vec<Notice>,
}

impl Notify for RecordingRouter {
    fn notify(&mut self, notice: Notice) {
        self.notices.push(notice);
    }
}

impl AssistantsRouter for RecordingRouter {
    fn open_dialog(&mut self, dialog: AssistantsDialog) -> bool {
        self.opened.push(dialog);
        true
    }
}

/// A Dialog's Router keeping how it closed and the Notices it raised.
#[derive(Debug, Default)]
pub struct RecordingDialogRouter {
    pub closed: Vec<Option<AssistantsOutcome>>,
    pub notices: Vec<Notice>,
}

impl Notify for RecordingDialogRouter {
    fn notify(&mut self, notice: Notice) {
        self.notices.push(notice);
    }
}

impl DialogRouter<AssistantsOutcome> for RecordingDialogRouter {
    fn close(&mut self, outcome: Option<AssistantsOutcome>) {
        self.closed.push(outcome);
    }
}
