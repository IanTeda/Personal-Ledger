//! Settings › Permissions (DESKTOP-226–228, TUI-100, #1831, ADR-0076): what each Assistant may do
//! with the Open Ledger. The ASSISTANTS list holds every Assistant on this device and every
//! Assistant Permission whose name this device doesn't know, tagged not on this device, A–Z by
//! name key; under it the selected Assistant's level per domain (Off · Read · Read & write, Read &
//! write dim where the domain has no write tool, ADR-0070), Approve changes (dim while no domain is
//! on Read & write, ADR-0073) and, while it has a Permission, Remove from this Ledger….
//!
//! An Assistant with no Permission shows every domain Off; setting a level or Approve changes on
//! it makes one, as the port does. Each change is one write through the port, which the Client's
//! input commits as one History entry, named by the `Notice::Changed` raised here. The Ledger's
//! Permissions are read on every draw, so Undo and an Assistant's use show at once; the device's
//! Assistants are read when the page is built and on [`PermissionsPageEvent::Reload`], since that
//! file is on disk. A device file that won't read lists the Ledger's Permissions alone, none
//! tagged, since which are on this device can't be known.
//!
//! The selection is a name key, so it survives a reload; the keyboard is on the list or, after
//! `tab`, on the domains, where `j`/`k` move between domains and `←`/`→` step the level.

use std::collections::BTreeMap;

use lib_core::DateStyle;
use lib_list_cursor::{Step, resolve, step};
use lib_locale::format::format_date;
use lib_toast::{Notice, ToastKind};
use lib_viper::display::PageDisplay;
use lib_viper::keymap::{KeyBindingConfig, Keymap, MOVE_DOWN, MOVE_UP};
use lib_viper::presenter::{PagePresenter, Presenter};
use lib_viper::view::{Choice, Hint};

use super::access::{access_summary, approval_label, domain_label, level_label};
use crate::interactor::{SetApprove, SetLevel};
use crate::keymap::{
    PERMISSIONS_APPROVE, PERMISSIONS_FOCUS, PERMISSIONS_LEVEL_NEXT, PERMISSIONS_LEVEL_PREV,
    PERMISSIONS_REMOVE, permissions_page_keymap,
};
use crate::protocols::serves_log;
use crate::protocols::{PermissionsOutcome, PermissionsPorts, PermissionsRouter};
use crate::{Access, AccessLevels, Approval, AssistantPermission, Error, msg, name_key};

/// The levels in segment order.
const LEVELS: [Access; 3] = [Access::Off, Access::Read, Access::ReadWrite];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PermissionsPageEvent {
    /// `j`/`k` and the other movement keys: the Assistant, or with the domains focused the domain.
    Move(Step),
    /// A click on a row, by its name key: selects it and hands the keyboard back to the list.
    Select(String),
    /// `tab`: between the list and the selected Assistant's domains.
    ToggleFocus,
    /// `Esc` with the domains focused: back to the list.
    Back,
    /// `←`/`→` (`h`/`l`) with the domains focused: the focused domain's level one step down or up.
    Level(Step),
    /// A click on a level's segment: sets that domain's level for the selected Assistant.
    SetLevel { domain: String, level: Access },
    /// `a`: Approve changes, Ask each time ⇄ Don't ask, for the selected Assistant.
    ToggleApprove,
    /// A click on an Approve changes segment.
    SetApprove(Approval),
    /// `x` and **Remove from this Ledger…**: opens the Dialog on the selected Assistant.
    Remove,
    /// `permissions remove <name>`: opens it on the Assistant named, ignoring case.
    RemoveNamed(String),
    /// The page was entered: reads the device's Assistants again, as one may have been added or
    /// revoked on Settings › AI assistants since.
    Reload,
    /// Remove from this Ledger closed, with what it did or `None` when cancelled.
    DialogClosed(Option<PermissionsOutcome>),
}

/// Where the keyboard is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PermissionsFocus {
    #[default]
    Assistants,
    Domains,
}

/// The page as drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionsPageViewModel {
    pub heading: String,
    /// `2 of 4 assistants have access`, for the heading's meta and the TUI's scope note.
    pub count: String,
    /// A–Z by name key.
    pub rows: Vec<PermissionRow>,
    /// The selected row's name key.
    pub selected: Option<String>,
    /// What shows in place of the list while there is no Assistant.
    pub empty: Option<String>,
    pub note: String,
    pub focus: PermissionsFocus,
    /// The selected Assistant's levels, Approve changes and Remove; `None` with no rows.
    pub detail: Option<PermissionDetail>,
    pub hints: Vec<Hint>,
    /// Whether Remove from this Ledger is open.
    pub dialog_open: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionRow {
    /// The name key the row is selected by.
    pub key: String,
    pub name: String,
    /// `read & write 2 · read 4 of 7`, `no access`, with `· no ask` on Don't ask and `· log` while
    /// it has Log Access on this device.
    pub summary: String,
    /// `last used 9 Dec 2026` or `never used here`.
    pub last_used: String,
    /// `not on this device`, for a Permission whose name this device doesn't know.
    pub not_on_device: Option<String>,
    pub has_permission: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionDetail {
    /// `CLAUDE CODE ON THIS LEDGER`'s text, its case left to the View.
    pub heading: String,
    pub name: String,
    /// For a name not on this device: its levels still apply wherever a device has it.
    pub not_on_device: Option<String>,
    /// The levels in segment order, Off · Read · Read & write.
    pub levels: Vec<Choice<Access>>,
    pub domains: Vec<PermissionDomain>,
    pub approve: PermissionApprove,
    /// **Remove from this Ledger…**, only while the Assistant has a Permission.
    pub remove: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionDomain {
    pub key: String,
    pub label: String,
    pub level: Access,
    /// Why Read & write is dim, for its tooltip; `None` where the domain offers it.
    pub no_write: Option<String>,
    /// The domain the keyboard is on, while the domains are focused.
    pub focused: bool,
}

/// Approve changes (ADR-0073): Ask each time · Don't ask.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionApprove {
    pub label: String,
    pub choices: Vec<Choice<Approval>>,
    pub value: Approval,
    /// No domain is on Read & write, so the choice changes nothing and isn't taken.
    pub dim: bool,
    /// Its hint, or the warning while Don't ask is chosen.
    pub note: String,
    pub warning: bool,
}

/// One row as gathered: the name as shown, its Permission, and whether the device knows it.
struct Gathered {
    name: String,
    permission: Option<AssistantPermission>,
    on_device: bool,
    /// Its Log Access on this device (ADR-0079), which ACCESS ends `· log` for.
    log_access: bool,
}

/// Every row by name key, as one event or one draw gathers them.
type Rows = BTreeMap<String, Gathered>;

pub struct PermissionsPagePresenter {
    ports: PermissionsPorts,
    keymap: Keymap<PermissionsPageEvent>,
    /// The device's Assistants' names and Log Access as last read; `None` while the file won't
    /// read.
    device: Option<Vec<(String, bool)>>,
    selected: Option<String>,
    focus: PermissionsFocus,
    /// The domain the keyboard is on, by its place in the domain list.
    domain: usize,
    dialog_open: bool,
    date_style: Option<DateStyle>,
}

impl PermissionsPagePresenter {
    /// The page over `ports`, its keys built from `config`. It reads the device's Assistants now.
    pub fn new(ports: PermissionsPorts, config: &KeyBindingConfig) -> Self {
        let device = read_device(&ports);
        Self {
            ports,
            keymap: permissions_page_keymap(config),
            device,
            selected: None,
            focus: PermissionsFocus::Assistants,
            domain: 0,
            dialog_open: false,
            date_style: None,
        }
    }
}

/// The names of the device's Assistants with their Log Access, `None` while the file won't read.
fn read_device(ports: &PermissionsPorts) -> Option<Vec<(String, bool)>> {
    ports.file.read().ok().map(|device| {
        device
            .assistants
            .into_iter()
            .map(|kept| (kept.name, kept.log_access))
            .collect()
    })
}

impl Presenter for PermissionsPagePresenter {
    type Event = PermissionsPageEvent;
    type ViewModel = PermissionsPageViewModel;
    type Router<'r> = dyn PermissionsRouter + 'r;

    /// A key that has nothing to act on is refused, so it falls to Settings: `h`/`l` with the list
    /// focused move between the index and the page, and `Esc` steps back to the index.
    fn takes(&self, event: &PermissionsPageEvent) -> bool {
        match event {
            PermissionsPageEvent::Level(_) => self.focus == PermissionsFocus::Domains,
            PermissionsPageEvent::Back => self.focus == PermissionsFocus::Domains,
            PermissionsPageEvent::ToggleFocus | PermissionsPageEvent::ToggleApprove => {
                let rows = self.gathered();
                self.selected_key(&rows).is_some()
            }
            PermissionsPageEvent::Remove => {
                let rows = self.gathered();
                self.selected_permission(&rows).is_some()
            }
            _ => true,
        }
    }

    /// Gathers the rows only in the arms that read them, so a key that reads none (`Back`,
    /// `ToggleFocus`, `Reload`, `DialogClosed`) gathers nothing.
    fn handle(&mut self, event: PermissionsPageEvent, router: &mut Self::Router<'_>) {
        match event {
            PermissionsPageEvent::Move(step) => {
                let rows = self.gathered();
                self.step(step, &rows);
            }
            PermissionsPageEvent::Select(key) => {
                let rows = self.gathered();
                if rows.contains_key(&key) {
                    self.selected = Some(key);
                    self.focus = PermissionsFocus::Assistants;
                }
            }
            PermissionsPageEvent::ToggleFocus => {
                self.focus = match self.focus {
                    PermissionsFocus::Assistants if !self.ports.domains.is_empty() => {
                        PermissionsFocus::Domains
                    }
                    _ => PermissionsFocus::Assistants,
                };
            }
            PermissionsPageEvent::Back => self.focus = PermissionsFocus::Assistants,
            PermissionsPageEvent::Level(towards) => {
                let rows = self.gathered();
                if let Some(domain) = self.ports.domains.get(self.domain).cloned() {
                    let level = self.level(&domain.key, &rows);
                    let at = LEVELS.iter().position(|kept| *kept == level).unwrap_or(0);
                    let next = LEVELS[step(at, LEVELS.len(), towards)];
                    self.set_level(&domain.key, next, &rows, router);
                }
            }
            PermissionsPageEvent::SetLevel { domain, level } => {
                let rows = self.gathered();
                if let Some(at) = self.ports.domains.iter().position(|d| d.key == domain) {
                    self.domain = at;
                    self.set_level(&domain, level, &rows, router);
                }
            }
            PermissionsPageEvent::ToggleApprove => {
                let rows = self.gathered();
                let next = match self.approve(&rows) {
                    Approval::Ask => Approval::Auto,
                    Approval::Auto => Approval::Ask,
                };
                self.set_approve(next, &rows, router);
            }
            PermissionsPageEvent::SetApprove(approve) => {
                let rows = self.gathered();
                self.set_approve(approve, &rows, router);
            }
            PermissionsPageEvent::Remove => {
                let rows = self.gathered();
                if let Some(permission) = self.selected_permission(&rows) {
                    self.open_remove(&permission.name, router);
                }
            }
            PermissionsPageEvent::RemoveNamed(name) => {
                let rows = self.gathered();
                let key = name_key(&name);
                let found = rows
                    .get(&key)
                    .and_then(|row| row.permission.as_ref())
                    .map(|permission| permission.name.clone());
                match found {
                    Some(permission_name) => {
                        self.selected = Some(key);
                        self.open_remove(&permission_name, router);
                    }
                    None => router.notify(Notice::Status(msg::assistant_no_such_assistant(
                        name.trim(),
                    ))),
                }
            }
            PermissionsPageEvent::Reload => self.device = read_device(&self.ports),
            PermissionsPageEvent::DialogClosed(outcome) => {
                self.dialog_open = false;
                if let Some(PermissionsOutcome::Removed { name }) = outcome {
                    router.notify(Notice::Toast(
                        ToastKind::Success,
                        msg::assistant_permissions_toast_removed(&name, &self.ports.ledger_name()),
                    ));
                }
            }
        }
    }

    fn view_model(&self) -> PermissionsPageViewModel {
        let gathered = self.gathered();
        let selected = self.selected_key(&gathered);
        let rows: Vec<PermissionRow> = gathered
            .iter()
            .map(|(key, row)| self.row(key, row))
            .collect();
        let with_access = gathered
            .values()
            .filter(|row| {
                row.permission
                    .as_ref()
                    .is_some_and(|permission| self.has_access(&permission.levels))
            })
            .count();
        let detail = selected
            .as_ref()
            .and_then(|key| gathered.get(key))
            .map(|row| self.detail(row));
        PermissionsPageViewModel {
            heading: msg::assistant_permissions_heading(),
            count: msg::assistant_permissions_count(
                i64::try_from(rows.len()).unwrap_or(i64::MAX),
                &with_access.to_string(),
            ),
            empty: rows.is_empty().then(msg::assistant_permissions_empty),
            rows,
            selected,
            note: msg::assistant_permissions_note(),
            focus: self.focus,
            detail,
            hints: self.hints(),
            dialog_open: self.dialog_open,
        }
    }
}

impl PagePresenter for PermissionsPagePresenter {
    type Outcome = PermissionsOutcome;

    fn dialog_closed(outcome: Option<PermissionsOutcome>) -> Option<PermissionsPageEvent> {
        Some(PermissionsPageEvent::DialogClosed(outcome))
    }

    fn keymap(&self) -> &Keymap<PermissionsPageEvent> {
        &self.keymap
    }

    fn rebind(&mut self, keys: &KeyBindingConfig) {
        self.keymap = permissions_page_keymap(keys);
    }

    fn display(&mut self, display: &PageDisplay) {
        self.date_style = display.date_style;
    }
}

impl PermissionsPagePresenter {
    /// Every row by name key: the device's Assistants, then each Permission joined to the one of
    /// its name or added as not on this device.
    fn gathered(&self) -> Rows {
        let mut rows = BTreeMap::new();
        for (name, log_access) in self.device.iter().flatten() {
            rows.insert(
                name_key(name),
                Gathered {
                    name: name.clone(),
                    permission: None,
                    on_device: true,
                    log_access: *log_access,
                },
            );
        }
        for permission in self.ports.permissions.borrow().list() {
            let row = rows
                .entry(name_key(&permission.name))
                .or_insert_with(|| Gathered {
                    name: permission.name.clone(),
                    permission: None,
                    // A device file that won't read tags none.
                    on_device: self.device.is_none(),
                    log_access: false,
                });
            row.permission = Some(permission);
        }
        rows
    }

    /// The selected row's name key: the stored one while it is listed, else the first.
    fn selected_key(&self, rows: &Rows) -> Option<String> {
        resolve(rows.keys().cloned(), self.selected.clone())
    }

    fn selected_row<'r>(&self, rows: &'r Rows) -> Option<&'r Gathered> {
        rows.get(&self.selected_key(rows)?)
    }

    fn selected_permission<'r>(&self, rows: &'r Rows) -> Option<&'r AssistantPermission> {
        self.selected_row(rows)?.permission.as_ref()
    }

    /// The selected Assistant's level on `domain`, Off with no Permission.
    fn level(&self, domain: &str, rows: &Rows) -> Access {
        self.selected_permission(rows)
            .map_or(Access::Off, |permission| permission.levels.get(domain))
    }

    fn approve(&self, rows: &Rows) -> Approval {
        self.selected_permission(rows)
            .map_or(Approval::Ask, |permission| permission.approve)
    }

    /// Whether any listed domain is above Off.
    fn has_access(&self, levels: &AccessLevels) -> bool {
        self.ports
            .domains
            .iter()
            .any(|domain| levels.get(&domain.key) != Access::Off)
    }

    /// Whether any listed domain is on Read & write, without which Approve changes is dim.
    fn writes(&self, levels: &AccessLevels) -> bool {
        self.ports
            .domains
            .iter()
            .any(|domain| levels.get(&domain.key) == Access::ReadWrite)
    }

    fn step(&mut self, towards: Step, rows: &Rows) {
        match self.focus {
            PermissionsFocus::Assistants => {
                let keys: Vec<String> = rows.keys().cloned().collect();
                let at = self
                    .selected_key(rows)
                    .and_then(|key| keys.iter().position(|listed| *listed == key));
                if let Some(at) = at {
                    self.selected = keys.get(step(at, keys.len(), towards)).cloned();
                }
            }
            PermissionsFocus::Domains => {
                self.domain = step(self.domain, self.ports.domains.len(), towards);
            }
        }
    }

    /// Sets the selected Assistant's level on `domain`, one write named for History. Read & write
    /// on a domain with no write tool raises an Info Toast and changes nothing; the level it
    /// already has writes nothing.
    fn set_level(
        &mut self,
        domain: &str,
        level: Access,
        rows: &Rows,
        router: &mut dyn PermissionsRouter,
    ) {
        let Some(row) = self.selected_row(rows) else {
            return;
        };
        let Some(listed) = self.ports.domains.iter().find(|d| d.key == domain) else {
            return;
        };
        if level == Access::ReadWrite && !listed.writes {
            router.notify(Notice::Toast(
                ToastKind::Info,
                msg::assistant_no_write(&domain_label(domain)),
            ));
            return;
        }
        let current = row
            .permission
            .as_ref()
            .map_or(Access::Off, |permission| permission.levels.get(domain));
        if current == level {
            return;
        }
        let written = SetLevel {
            name: row.name.clone(),
            domain: domain.to_owned(),
            level,
        }
        .run(
            &mut *self.ports.permissions.borrow_mut(),
            &self.ports.domains,
        );
        match written {
            Ok(()) => {}
            Err(Error::NoWriteTool) => {
                router.notify(Notice::Toast(
                    ToastKind::Info,
                    msg::assistant_no_write(&domain_label(domain)),
                ));
                return;
            }
            Err(refusal) => {
                debug_assert!(
                    false,
                    "Set level is refused so only by the checks above: {refusal:?}"
                );
                tracing::error!(error = ?refusal, "Set level was refused with an error it never returns");
                return;
            }
        }
        router.notify(Notice::Changed(msg::assistant_permissions_changed_level(
            &row.name,
            &level_label(level),
            &domain_label(domain),
        )));
    }

    /// Sets the selected Assistant's Approve changes, one write named for History; refused with a
    /// status note while no domain is on Read & write.
    fn set_approve(&mut self, approve: Approval, rows: &Rows, router: &mut dyn PermissionsRouter) {
        let Some(row) = self.selected_row(rows) else {
            return;
        };
        let (writes, current) = row.permission.as_ref().map_or((false, Approval::Ask), |p| {
            (self.writes(&p.levels), p.approve)
        });
        if !writes {
            router.notify(Notice::Status(msg::assistant_permissions_approve_dim()));
            return;
        }
        if current == approve {
            return;
        }
        let written = SetApprove {
            name: row.name.clone(),
            approve,
        }
        .run(&mut *self.ports.permissions.borrow_mut());
        match written {
            Ok(()) => {}
            Err(Error::ApproveNeedsWrite) => {
                router.notify(Notice::Status(msg::assistant_permissions_approve_dim()));
                return;
            }
            Err(refusal) => {
                debug_assert!(
                    false,
                    "Set approve is refused so only by the check above: {refusal:?}"
                );
                tracing::error!(error = ?refusal, "Set approve was refused with an error it never returns");
                return;
            }
        }
        router.notify(Notice::Changed(msg::assistant_permissions_changed_approve(
            &row.name,
            &approval_label(approve),
        )));
    }

    fn open_remove(&mut self, name: &str, router: &mut dyn PermissionsRouter) {
        if router.open_remove(name) {
            self.dialog_open = true;
        }
    }

    fn row(&self, key: &str, row: &Gathered) -> PermissionRow {
        let summary = match &row.permission {
            Some(permission) if self.has_access(&permission.levels) => {
                access_summary(&permission.levels, permission.approve, &self.ports.domains)
            }
            _ => msg::assistant_permissions_no_access(),
        };
        let summary = if row.log_access && serves_log(&self.ports.device_domains) {
            msg::assistant_access_log(&summary)
        } else {
            summary
        };
        let last_used = row
            .permission
            .as_ref()
            .and_then(|permission| permission.last_used)
            .map_or_else(msg::assistant_permissions_never_used, |day| {
                msg::assistant_permissions_last_used(&format_date(day, self.date_style))
            });
        PermissionRow {
            key: key.to_owned(),
            name: row.name.clone(),
            summary,
            last_used,
            not_on_device: (!row.on_device).then(msg::assistant_permissions_not_on_device),
            has_permission: row.permission.is_some(),
        }
    }

    fn detail(&self, row: &Gathered) -> PermissionDetail {
        let levels = row
            .permission
            .as_ref()
            .map(|permission| permission.levels.clone())
            .unwrap_or_default();
        let approve = row
            .permission
            .as_ref()
            .map_or(Approval::Ask, |permission| permission.approve);
        let dim = !self.writes(&levels);
        let warning = approve == Approval::Auto && !dim;
        PermissionDetail {
            heading: msg::assistant_permissions_detail_heading(&row.name),
            name: row.name.clone(),
            not_on_device: (!row.on_device)
                .then(|| msg::assistant_permissions_not_on_device_note(&row.name)),
            levels: LEVELS
                .iter()
                .map(|level| Choice {
                    value: *level,
                    label: level_label(*level),
                })
                .collect(),
            domains: self
                .ports
                .domains
                .iter()
                .enumerate()
                .map(|(at, domain)| {
                    let label = domain_label(&domain.key);
                    PermissionDomain {
                        key: domain.key.clone(),
                        level: levels.get(&domain.key),
                        no_write: (!domain.writes).then(|| msg::assistant_no_write(&label)),
                        label,
                        focused: self.focus == PermissionsFocus::Domains && at == self.domain,
                    }
                })
                .collect(),
            approve: PermissionApprove {
                label: msg::assistant_field_approve(),
                choices: [Approval::Ask, Approval::Auto]
                    .into_iter()
                    .map(|value| Choice {
                        value,
                        label: approval_label(value),
                    })
                    .collect(),
                value: approve,
                dim,
                note: if warning {
                    msg::assistant_approve_warning(&row.name)
                } else {
                    msg::assistant_approve_hint()
                },
                warning,
            },
            remove: row
                .permission
                .is_some()
                .then(msg::assistant_permissions_remove_button),
        }
    }

    fn hints(&self) -> Vec<Hint> {
        let (moves, tab) = match self.focus {
            PermissionsFocus::Assistants => (
                msg::assistant_hint_row(),
                msg::assistant_permissions_hint_domains(),
            ),
            PermissionsFocus::Domains => (
                msg::assistant_hint_domain(),
                msg::assistant_permissions_hint_assistants(),
            ),
        };
        vec![
            Hint::new(self.keymap.hint_chords(&[MOVE_DOWN, MOVE_UP]), moves),
            Hint::new(self.keymap.hint_chord(PERMISSIONS_FOCUS), tab),
            Hint::new(
                self.keymap
                    .hint_chords(&[PERMISSIONS_LEVEL_PREV, PERMISSIONS_LEVEL_NEXT]),
                msg::assistant_hint_level(),
            ),
            Hint::new(
                self.keymap.hint_chord(PERMISSIONS_APPROVE),
                msg::assistant_permissions_hint_approve(),
            ),
            Hint::new(
                self.keymap.hint_chord(PERMISSIONS_REMOVE),
                msg::assistant_permissions_hint_remove(),
            ),
        ]
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use lib_toast::Notify;

    use super::super::test_support::{fakes, locale};
    use super::*;
    use crate::Assistant;
    use crate::fake::InMemoryAssistantPermissions;
    use crate::interactor::test_support::{day, kept};
    use crate::protocols::AssistantPermissions as _;

    /// Opens every Remove asked for and keeps what it was asked.
    #[derive(Default)]
    struct Router {
        removes: Vec<String>,
        notices: Vec<Notice>,
    }

    impl Notify for Router {
        fn notify(&mut self, notice: Notice) {
            self.notices.push(notice);
        }
    }

    impl PermissionsRouter for Router {
        fn open_remove(&mut self, name: &str) -> bool {
            self.removes.push(name.to_owned());
            true
        }
    }

    struct Page {
        presenter: PermissionsPagePresenter,
        permissions: Rc<RefCell<InMemoryAssistantPermissions>>,
        router: Router,
    }

    impl Page {
        fn send(&mut self, event: PermissionsPageEvent) {
            if self.presenter.takes(&event) {
                self.presenter.handle(event, &mut self.router);
            }
        }

        fn view(&self) -> PermissionsPageViewModel {
            self.presenter.view_model()
        }

        fn changed(&self) -> Vec<String> {
            self.router
                .notices
                .iter()
                .filter_map(|notice| match notice {
                    Notice::Changed(label) => Some(label.clone()),
                    _ => None,
                })
                .collect()
        }

        fn permission(&self, name: &str) -> Option<AssistantPermission> {
            self.permissions
                .borrow()
                .permissions
                .iter()
                .find(|permission| name_key(&permission.name) == name_key(name))
                .cloned()
        }
    }

    /// The page over a device keeping Claude Code and Desk, and a Ledger giving Claude Code Read
    /// on Tags and Transactions and Old laptop agent, a name this device doesn't know, Read on Bills.
    fn page() -> Page {
        let fakes = fakes(vec![kept("Claude Code"), kept("Desk")]);
        let permissions = Rc::new(RefCell::new(InMemoryAssistantPermissions {
            permissions: vec![
                AssistantPermission {
                    name: "Claude Code".into(),
                    levels: [("tags", Access::Read), ("transactions", Access::Read)]
                        .into_iter()
                        .collect(),
                    approve: Approval::Ask,
                    last_used: Some(day("2026-12-07")),
                },
                AssistantPermission {
                    name: "Old laptop agent".into(),
                    levels: [("bills", Access::Read)].into_iter().collect(),
                    approve: Approval::Ask,
                    last_used: None,
                },
            ],
        }));
        let ports =
            PermissionsPorts::over(&fakes.ports, permissions.clone(), Some("teda.pldb".into()));
        Page {
            presenter: PermissionsPagePresenter::new(ports, &KeyBindingConfig::default()),
            permissions,
            router: Router::default(),
        }
    }

    #[test]
    fn the_rows_are_the_devices_assistants_and_the_ledgers_names_it_doesnt_know() {
        let page = page();
        let view = page.view();

        let rows: Vec<_> = view
            .rows
            .iter()
            .map(|row| {
                (
                    row.name.as_str(),
                    row.summary.as_str(),
                    row.last_used.as_str(),
                    row.not_on_device.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                (
                    "Claude Code",
                    "read · 2 of 7",
                    "last used Dec 7, 2026",
                    None
                ),
                ("Desk", "no access", "never used here", None),
                (
                    "Old laptop agent",
                    "read · 1 of 7",
                    "never used here",
                    Some("not on this device")
                ),
            ]
        );
        assert_eq!(view.count, "2 of 3 assistants have access");
        assert_eq!(view.selected.as_deref(), Some("claude code"));
    }

    #[test]
    fn an_assistant_with_no_permission_is_off_everywhere_and_has_no_remove() {
        let mut page = page();
        page.send(PermissionsPageEvent::Select("desk".into()));
        let detail = page.view().detail.expect("Desk is selected");

        assert!(
            detail
                .domains
                .iter()
                .all(|domain| domain.level == Access::Off)
        );
        assert_eq!(detail.remove, None);
        assert!(detail.approve.dim);
        assert!(!page.presenter.takes(&PermissionsPageEvent::Remove));
    }

    #[test]
    fn a_name_not_on_this_device_says_its_levels_still_apply_elsewhere() {
        let mut page = page();
        page.send(PermissionsPageEvent::Move(Step::Last));
        let detail = page.view().detail.expect("Old laptop agent is selected");

        assert_eq!(detail.name, "Old laptop agent");
        assert_eq!(
            detail.not_on_device.as_deref(),
            Some(
                "Old laptop agent isn't on this device. Its levels still apply wherever a device has an Assistant of that name."
            )
        );
        assert!(detail.remove.is_some());
    }

    #[test]
    fn setting_a_level_on_an_assistant_with_no_permission_creates_it_as_one_change() {
        let mut page = page();
        page.send(PermissionsPageEvent::Select("desk".into()));
        page.send(PermissionsPageEvent::ToggleFocus);
        page.send(PermissionsPageEvent::Move(Step::Next));
        page.send(PermissionsPageEvent::Level(Step::Next));

        let desk = page
            .permission("Desk")
            .expect("the level made a Permission");
        assert_eq!(desk.levels.get("categories"), Access::Read);
        assert_eq!(page.changed(), ["Desk set to Read on Categories"]);
        assert_eq!(page.view().rows[1].summary, "read · 1 of 7");
        assert_eq!(page.view().count, "3 of 3 assistants have access");
    }

    #[test]
    fn a_click_on_a_segment_sets_that_domains_level() {
        let mut page = page();
        page.send(PermissionsPageEvent::SetLevel {
            domain: "transactions".into(),
            level: Access::ReadWrite,
        });

        let claude = page.permission("Claude Code").expect("kept");
        assert_eq!(claude.levels.get("transactions"), Access::ReadWrite);
        assert_eq!(
            page.changed(),
            ["Claude Code set to Read & write on Transactions"]
        );
    }

    #[test]
    fn read_and_write_on_a_domain_with_no_write_tool_raises_an_info_toast_and_writes_nothing() {
        let mut page = page();
        page.send(PermissionsPageEvent::SetLevel {
            domain: "tags".into(),
            level: Access::ReadWrite,
        });

        assert_eq!(
            page.permission("Claude Code")
                .expect("kept")
                .levels
                .get("tags"),
            Access::Read
        );
        assert_eq!(
            page.router.notices,
            [Notice::Toast(
                ToastKind::Info,
                "Assistants can't change Tags yet".into()
            )]
        );
    }

    #[test]
    fn the_level_keys_are_the_domains_only_once_tab_focuses_them() {
        let mut page = page();
        assert!(
            !page
                .presenter
                .takes(&PermissionsPageEvent::Level(Step::Next))
        );

        page.send(PermissionsPageEvent::ToggleFocus);
        assert_eq!(page.view().focus, PermissionsFocus::Domains);
        assert!(page.view().detail.expect("selected").domains[0].focused);
        page.send(PermissionsPageEvent::Level(Step::Next));
        assert_eq!(
            page.permission("Claude Code")
                .expect("kept")
                .levels
                .get("accounts"),
            Access::Read
        );

        page.send(PermissionsPageEvent::Back);
        assert_eq!(page.view().focus, PermissionsFocus::Assistants);
    }

    #[test]
    fn approve_changes_is_dim_and_refused_until_a_domain_is_on_read_and_write() {
        let mut page = page();
        assert!(page.view().detail.expect("selected").approve.dim);
        page.send(PermissionsPageEvent::ToggleApprove);
        assert_eq!(
            page.permission("Claude Code").expect("kept").approve,
            Approval::Ask
        );
        assert!(matches!(page.router.notices[..], [Notice::Status(_)]));

        page.send(PermissionsPageEvent::SetLevel {
            domain: "transactions".into(),
            level: Access::ReadWrite,
        });
        assert!(!page.view().detail.expect("selected").approve.dim);
        page.send(PermissionsPageEvent::ToggleApprove);

        assert_eq!(
            page.permission("Claude Code").expect("kept").approve,
            Approval::Auto
        );
        assert_eq!(
            page.changed().last().map(String::as_str),
            Some("Claude Code set to Don't ask")
        );
        let detail = page.view().detail.expect("selected");
        assert!(detail.approve.warning);
        assert_eq!(
            page.view().rows[0].summary,
            "read & write 1 · read 1 of 7 · no ask"
        );
    }

    #[test]
    fn access_ends_log_while_the_device_gives_the_assistant_log_access() {
        let fakes = fakes(vec![
            Assistant {
                log_access: true,
                ..kept("Claude Code")
            },
            Assistant {
                log_access: true,
                ..kept("Desk")
            },
        ]);
        let permissions = Rc::new(RefCell::new(InMemoryAssistantPermissions::default()));
        permissions
            .borrow_mut()
            .set_level("Claude Code", "tags", Access::Read);
        let ports = PermissionsPorts::over(&fakes.ports, permissions, None);
        let page = PermissionsPagePresenter::new(ports, &KeyBindingConfig::default());

        let summaries: Vec<_> = page
            .view_model()
            .rows
            .into_iter()
            .map(|row| row.summary)
            .collect();
        assert_eq!(summaries, ["read · 1 of 7 · log", "no access · log"]);
    }

    #[test]
    fn access_ends_no_log_without_the_log_device_domain() {
        let mut fakes = fakes(vec![Assistant {
            log_access: true,
            ..kept("Claude Code")
        }]);
        fakes.ports.device_domains = Rc::new([]);
        let permissions = Rc::new(RefCell::new(InMemoryAssistantPermissions::default()));
        let ports = PermissionsPorts::over(&fakes.ports, permissions, None);
        let page = PermissionsPagePresenter::new(ports, &KeyBindingConfig::default());

        let summaries: Vec<_> = page
            .view_model()
            .rows
            .into_iter()
            .map(|row| row.summary)
            .collect();
        assert_eq!(summaries, ["no access"]);
    }

    #[test]
    fn remove_opens_the_dialog_on_the_selected_or_named_assistant() {
        let mut page = page();
        page.send(PermissionsPageEvent::Remove);
        page.send(PermissionsPageEvent::RemoveNamed(
            " old LAPTOP agent ".into(),
        ));
        page.send(PermissionsPageEvent::RemoveNamed("Desk".into()));

        assert_eq!(page.router.removes, ["Claude Code", "Old laptop agent"]);
        assert_eq!(page.view().selected.as_deref(), Some("old laptop agent"));
        assert_eq!(
            page.router.notices,
            [Notice::Status("No Assistant is named Desk".into())]
        );
    }

    #[test]
    fn a_removal_toasts_naming_the_ledger_and_a_name_not_on_this_device_leaves_the_list() {
        let mut page = page();
        page.send(PermissionsPageEvent::Move(Step::Last));
        page.permissions.borrow_mut().remove("Old laptop agent");
        page.send(PermissionsPageEvent::DialogClosed(Some(
            PermissionsOutcome::Removed {
                name: "Old laptop agent".into(),
            },
        )));

        assert_eq!(
            page.router.notices,
            [Notice::Toast(
                ToastKind::Success,
                "Removed Old laptop agent from teda.pldb".into()
            )]
        );
        let names: Vec<_> = page.view().rows.into_iter().map(|row| row.name).collect();
        assert_eq!(names, ["Claude Code", "Desk"]);
    }

    #[test]
    fn reload_reads_the_devices_assistants_again() {
        locale();
        let mut page = page();
        let fakes = fakes(vec![kept("Claude Code"), kept("Zed")]);
        page.presenter.ports.file = fakes.ports.file.clone();
        page.send(PermissionsPageEvent::Reload);

        let names: Vec<_> = page.view().rows.into_iter().map(|row| row.name).collect();
        assert_eq!(names, ["Claude Code", "Old laptop agent", "Zed"]);
    }
}
