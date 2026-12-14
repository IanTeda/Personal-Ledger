//! An in-memory [`AssistantsFile`] and a [`TokenMint`] that makes the same token every time, for
//! the Interactors' tests and the contract's own run, and in-memory answers to the page's other
//! ports and Routers, for the Presenters' tests and a Client's UI tests.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use lib_toast::{Notice, Notify};
use lib_viper::dialog::DialogRouter;

use lib_core::Date;

use crate::entity::{
    Access, Approval, Assistant, AssistantPermission, AssistantSource, DeviceAssistants,
    RefusedFile, Token, TokenHash, name_key,
};
use crate::protocols::{
    AssistantDomain, AssistantPermissions, AssistantServer, AssistantsDialog, AssistantsFile,
    AssistantsOutcome, AssistantsRouter, Clipboard, ServerSwitch, TokenMint,
};
use crate::server::{Reason, ServedAssistant, ServerStatus};
use crate::{Error, Result};

/// The device's configuration files held in memory, holding no Assistants to start, with no modes
/// to check.
#[derive(Debug, Default)]
pub struct InMemoryAssistantsFile {
    device: RefCell<DeviceAssistants>,
    /// What every read and write refuses with, as a device with no file does.
    refusal: RefCell<Option<Error>>,
    writes: Cell<usize>,
    reads: Cell<usize>,
}

impl InMemoryAssistantsFile {
    /// Files already holding `assistants`, none refused.
    pub fn holding(assistants: Vec<Assistant>) -> Self {
        Self {
            device: RefCell::new(DeviceAssistants {
                assistants,
                refused: Vec::new(),
            }),
            ..Self::default()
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

    /// From now on each read reports `refused`, as files failing the ownership check do; a write
    /// to the user's file among them is refused.
    pub fn refuse_files(&self, refused: Vec<RefusedFile>) {
        self.device.borrow_mut().refused = refused;
    }

    fn refused(&self, writing: bool) -> Result<()> {
        match self.refusal.borrow().clone() {
            Some(Error::WriteFailed) if !writing => Ok(()),
            Some(refusal) => Err(refusal),
            None => Ok(()),
        }
    }

    /// The user's own section named `name`, for a write.
    fn users_own(&self, name: &str) -> Result<usize> {
        self.refused(true)?;
        let key = name_key(name);
        self.device
            .borrow()
            .assistants
            .iter()
            .position(|kept| kept.source == AssistantSource::User && name_key(&kept.name) == key)
            .ok_or(Error::NotFound)
    }

    fn wrote(&self) {
        self.writes.set(self.writes.get() + 1);
    }
}

impl AssistantsFile for InMemoryAssistantsFile {
    fn read(&self) -> Result<DeviceAssistants> {
        self.reads.set(self.reads.get() + 1);
        self.refused(false)?;
        Ok(self.device.borrow().clone())
    }

    fn add(&self, name: &str, token_sha256: &TokenHash, created: Date) -> Result<()> {
        self.refused(true)?;
        let mut device = self.device.borrow_mut();
        if device.named(name).is_some() {
            return Err(Error::NameInUse);
        }
        device.assistants.push(Assistant {
            name: name.trim().to_owned(),
            token_sha256: token_sha256.clone(),
            created,
            source: AssistantSource::User,
            log_access: false,
        });
        drop(device);
        self.wrote();
        Ok(())
    }

    fn replace_token(&self, name: &str, token_sha256: &TokenHash) -> Result<()> {
        let at = self.users_own(name)?;
        self.device.borrow_mut().assistants[at].token_sha256 = token_sha256.clone();
        self.wrote();
        Ok(())
    }

    fn set_log_access(&self, name: &str, log_access: bool) -> Result<()> {
        let at = self.users_own(name)?;
        self.device.borrow_mut().assistants[at].log_access = log_access;
        self.wrote();
        Ok(())
    }

    fn remove(&self, name: &str) -> Result<()> {
        let at = self.users_own(name)?;
        self.device.borrow_mut().assistants.remove(at);
        self.wrote();
        Ok(())
    }
}

/// A Ledger's Assistant Permissions held in memory, empty to start.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InMemoryAssistantPermissions {
    pub permissions: Vec<AssistantPermission>,
}

impl InMemoryAssistantPermissions {
    /// `name`'s Permission, made where it has none.
    fn permission_mut(&mut self, name: &str) -> &mut AssistantPermission {
        let key = name_key(name);
        let at = match self
            .permissions
            .iter()
            .position(|permission| name_key(&permission.name) == key)
        {
            Some(at) => at,
            None => {
                self.permissions.push(AssistantPermission::new(name));
                self.permissions.len() - 1
            }
        };
        &mut self.permissions[at]
    }
}

impl AssistantPermissions for InMemoryAssistantPermissions {
    fn list(&self) -> Vec<AssistantPermission> {
        let mut permissions = self.permissions.clone();
        permissions.sort_by_key(|permission| name_key(&permission.name));
        permissions
    }

    fn set_level(&mut self, name: &str, domain: &str, level: Access) {
        self.permission_mut(name).levels.set(domain, level);
    }

    fn set_approve(&mut self, name: &str, approve: Approval) {
        self.permission_mut(name).approve = approve;
    }

    fn remove(&mut self, name: &str) {
        let key = name_key(name);
        self.permissions
            .retain(|permission| name_key(&permission.name) != key);
    }

    fn record_use(&mut self, name: &str, date: Date) {
        let key = name_key(name);
        if let Some(permission) = self
            .permissions
            .iter_mut()
            .find(|permission| name_key(&permission.name) == key)
        {
            permission.last_used = Some(date);
        }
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
    ledgers: RefCell<Vec<Option<PathBuf>>>,
}

impl FakeServer {
    /// Each start from now on is Not running for `reason`, or On again with `None`.
    pub fn answer(&self, reason: Option<Reason>) {
        self.refusal.set(reason);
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

    /// Refused as [`Self::answer`]'s reason says, leaving the server where it was.
    fn move_to(&self, port: u16) -> Result<()> {
        if !matches!(self.status.get(), Some(ServerStatus::On { .. })) {
            return Ok(());
        }
        if let Some(reason) = self.refusal.get() {
            return Err(Error::PortTaken { port, reason });
        }
        self.status.set(Some(ServerStatus::On { port }));
        Ok(())
    }

    fn status(&self) -> ServerStatus {
        self.status.get().unwrap_or(ServerStatus::Off)
    }

    fn set_assistants(&self, assistants: Vec<ServedAssistant>) {
        self.handed.borrow_mut().push(assistants);
    }

    fn set_ledger(&self, ledger: Option<PathBuf>) {
        self.ledgers.borrow_mut().push(ledger);
    }
}

/// A Presenter fixture: seven domains with Assistant Tools (ADR-0070), Transactions alone writing,
/// so a test sees Read & write offered on one and dim on the rest. Not the real list, which comes
/// from the bound tools; only this crate's tests read it.
pub fn sample_domains() -> Rc<[AssistantDomain]> {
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

/// The server switch and port, keeping each value written; [`Self::fail`] makes the writes
/// refuse, and [`Self::override_port`] sets the port above the file.
#[derive(Debug, Default)]
pub struct RecordingSwitch {
    written: RefCell<Vec<bool>>,
    ports: RefCell<Vec<u16>>,
    fails: Cell<bool>,
    port_override: RefCell<Option<String>>,
    enabled_override: RefCell<Option<String>>,
}

impl RecordingSwitch {
    pub fn fail(&self) {
        self.fails.set(true);
    }

    /// Each switch value written, oldest first.
    pub fn written(&self) -> Vec<bool> {
        self.written.borrow().clone()
    }

    /// Each port written, oldest first.
    pub fn ports(&self) -> Vec<u16> {
        self.ports.borrow().clone()
    }

    /// From now on `source`, such as `PERSONAL_LEDGER_AI_ASSISTANTS__PORT`, sets the port.
    pub fn override_port(&self, source: &str) {
        *self.port_override.borrow_mut() = Some(source.to_owned());
    }

    /// From now on `source`, such as `PERSONAL_LEDGER_AI_ASSISTANTS__ENABLED`, sets the switch.
    pub fn override_enabled(&self, source: &str) {
        *self.enabled_override.borrow_mut() = Some(source.to_owned());
    }

    fn refused(&self) -> Result<()> {
        if self.fails.get() {
            return Err(Error::WriteFailed);
        }
        Ok(())
    }
}

impl ServerSwitch for RecordingSwitch {
    fn write_enabled(&self, enabled: bool) -> Result<()> {
        self.refused()?;
        self.written.borrow_mut().push(enabled);
        Ok(())
    }

    fn write_port(&self, port: u16) -> Result<()> {
        self.refused()?;
        self.ports.borrow_mut().push(port);
        Ok(())
    }

    fn port_override(&self) -> Option<String> {
        self.port_override.borrow().clone()
    }

    fn enabled_override(&self) -> Option<String> {
        self.enabled_override.borrow().clone()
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
