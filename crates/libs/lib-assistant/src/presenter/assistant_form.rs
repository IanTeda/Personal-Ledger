//! The Add and Edit assistant Dialogs (16y·new, 16y, 16y·edit): one form, Edit pre-filled from the
//! Assistant.
//!
//! - The fields, in `Tab` order: Name, then one row per domain with Assistant Tools, each Off ·
//!   Read · Read & write (ADR-0070). `j`/`k` (or `↓`/`↑`) step the domain rows and `←`/`→` the
//!   focused row's level. A new Assistant starts every domain on Read.
//! - Read & write is offered only where the domain declares a write tool; elsewhere it is dim and
//!   choosing it raises an Info Toast instead.
//! - Approve changes (ADR-0073), after the domains: Ask each time (a new Assistant's) or Don't
//!   ask, stepped with `←`/`→` and reached from the last domain with `j`. It is dim, and changes
//!   nothing, while no domain is on Read & write; with Don't ask chosen a warning replaces its hint.
//! - The name is required, trimmed, and unique on the device ignoring case, checked live.
//! - Add writes on Create, then shows the address and the whole token once, with `c` to copy it.
//!   Closing it any way, `Esc` included, drops the token for good: the Dialog closes with the
//!   Added outcome either way, since the Assistant is already kept.
//!
//! Every Add and Edit hands the server the Assistants afresh.

use std::rc::Rc;

use lib_list_cursor::{Step, step};
use lib_toast::{Notice, ToastKind};
use lib_viper::dialog::{DialogInput, DialogKeys, DialogRouter};
use lib_viper::keymap::{BACK, LIST_NEXT, LIST_PREVIOUS, NEXT_FIELD};
use lib_viper::presenter::{DialogPresenter, Presenter};
use lib_viper::text_field::TextField;
use lib_viper::view::{Choice, DialogFrame, DialogHint, Hint, TextFieldView};

use super::access::{approval_label, level_label};
use super::token_step::{TokenAction, TokenStep};
use super::{domain_label, refusal_text};
use crate::interactor::hand_over;
use crate::interactor::{AddAssistant, EditAssistant};
use crate::protocols::{AssistantChange, AssistantDomain, AssistantPorts, AssistantsOutcome};
use crate::{Access, AccessLevels, Approval, Assistant, AssistantDraft, AssistantId, msg};

/// The levels in the order `←`/`→` step them.
const LEVELS: [Access; 3] = [Access::Off, Access::Read, Access::ReadWrite];

/// Approve changes' segments, in the order `←`/`→` step them.
const APPROVALS: [Approval; 2] = [Approval::Ask, Approval::Auto];

/// The form's fields, in `Tab` order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AssistantField {
    #[default]
    Name,
    /// The domain row at this index of the domain list.
    Domain(usize),
    /// Approve changes, after the last domain.
    Approve,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssistantFormEvent {
    /// A Dialog command or typed key, read for the focused field (see the module docs). After
    /// Create, `c` copies the token and `select` closes.
    Input(DialogInput),
    /// A click on a field.
    Focus(AssistantField),
    /// A click on a domain row's segment.
    SetLevel(usize, Access),
    /// A click on an Approve changes segment.
    SetApprove(Approval),
    /// The Copy token button, after Create.
    CopyToken,
    /// Create or Save on the form; Done after Create.
    Confirm,
    Cancel,
    /// Edit's **Revoke assistant…**: closes Edit, dropping its unsaved changes, asking the page
    /// for Revoke assistant on the Assistant. Add has no such button, so ignores it.
    Revoke,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantFormViewModel {
    pub frame: DialogFrame,
    pub name: TextFieldView,
    /// The name's problem, checked live: a name another Assistant has.
    pub name_error: Option<String>,
    pub access: AccessField,
    pub approve: ApproveField,
    pub callout: String,
    /// Why the last confirm was refused.
    pub refusal: Option<String>,
    /// Edit, rather than Add.
    pub editing: bool,
    /// Edit's destructive **Revoke assistant…** label, at the footer's left; `None` on Add.
    pub revoke: Option<String>,
    pub focused: AssistantField,
    /// Add after Create: the connection details, shown this once.
    pub created: Option<CreatedView>,
    /// The status line's legend while the Dialog is open.
    pub hints: Vec<Hint>,
}

/// The Access field: one row per domain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessField {
    pub label: String,
    /// The levels in segment order, Off · Read · Read & write.
    pub levels: Vec<Choice<Access>>,
    pub rows: Vec<DomainRow>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DomainRow {
    pub key: String,
    pub label: String,
    pub level: Access,
    /// Why Read & write is dim, for its tooltip; `None` where the domain offers it.
    pub no_write: Option<String>,
    pub focused: bool,
}

/// Approve changes (ADR-0073): Ask each time · Don't ask.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApproveField {
    pub label: String,
    /// The segments, Ask each time · Don't ask.
    pub choices: Vec<Choice<Approval>>,
    pub value: Approval,
    /// No domain is on Read & write, so the choice changes nothing and can't be changed.
    pub dim: bool,
    /// The line under the field: its hint, or the warning while Don't ask is chosen.
    pub note: String,
    /// `note` is the Don't ask warning, drawn as one.
    pub warning: bool,
    pub focused: bool,
}

/// Add assistant after Create (16y).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatedView {
    pub title: String,
    pub name: String,
    pub access_label: String,
    pub access: String,
    pub address_label: String,
    /// The MCP server's loopback address, on the port start-up read.
    pub address: String,
    pub token_label: String,
    /// The whole token, shown this once.
    pub token: String,
    pub copy: String,
    pub copy_token: String,
    pub done: String,
    pub shown_once: String,
    pub callout: String,
}

pub struct AssistantFormPresenter {
    ports: AssistantPorts,
    keys: DialogKeys,
    /// The Assistant an Edit saves, with its name as it opened.
    editing: Option<(AssistantId, String)>,
    /// Every other Assistant's name, lowercased, for the uniqueness check.
    others: Vec<String>,
    domains: Rc<[AssistantDomain]>,
    name: TextField,
    levels: AccessLevels,
    approve: Approval,
    focused: AssistantField,
    refusal: Option<String>,
    /// After Create, the token shown once.
    created: TokenStep,
}

impl AssistantFormPresenter {
    /// A fresh Add form, every domain on Read, showing the server's port in the address after
    /// Create; `keys` are the Dialog keymap's chords, which its hints show. `None` while
    /// `assistants.conf` won't read, when Add is Unavailable.
    pub fn add(ports: AssistantPorts, keys: DialogKeys) -> Option<Self> {
        let others = names(&ports.file.read().ok()?, None);
        let domains = Rc::clone(&ports.domains);
        let levels = domains
            .iter()
            .map(|domain| (domain.key.as_str(), Access::Read))
            .collect();
        Some(Self {
            created: TokenStep::new(&ports),
            ports,
            keys,
            editing: None,
            others,
            domains,
            name: TextField::single_line(""),
            levels,
            approve: Approval::Ask,
            focused: AssistantField::Name,
            refusal: None,
        })
    }

    /// The Edit form pre-filled from Assistant `id`, or `None` when it is gone or the file won't
    /// read.
    pub fn edit(ports: AssistantPorts, id: AssistantId, keys: DialogKeys) -> Option<Self> {
        let assistants = ports.file.read().ok()?;
        let assistant = assistants.iter().find(|kept| kept.id == id)?.clone();
        let domains = Rc::clone(&ports.domains);
        Some(Self {
            others: names(&assistants, Some(id)),
            created: TokenStep::new(&ports),
            keys,
            editing: Some((id, assistant.name.clone())),
            domains,
            name: TextField::single_line(assistant.name),
            levels: assistant.access,
            approve: assistant.approve,
            focused: AssistantField::Name,
            refusal: None,
            ports,
        })
    }
}

/// The lowercased names of `assistants` but `except`.
fn names(assistants: &[Assistant], except: Option<AssistantId>) -> Vec<String> {
    assistants
        .iter()
        .filter(|kept| Some(kept.id) != except)
        .map(|kept| kept.name.to_lowercase())
        .collect()
}

impl Presenter for AssistantFormPresenter {
    type Event = AssistantFormEvent;
    type ViewModel = AssistantFormViewModel;
    type Router<'r> = dyn DialogRouter<AssistantsOutcome> + 'r;

    fn handle(&mut self, event: AssistantFormEvent, router: &mut Self::Router<'_>) {
        if self.created.is_shown() {
            return self.handle_created(event, router);
        }
        match event {
            AssistantFormEvent::Input(input) => self.input(input, router),
            AssistantFormEvent::Focus(field) => {
                if self.fields().contains(&field) {
                    self.focused = field;
                }
            }
            AssistantFormEvent::SetLevel(row, level) => {
                if row < self.domains.len() {
                    self.focused = AssistantField::Domain(row);
                    self.set_level(row, level, router);
                }
            }
            AssistantFormEvent::SetApprove(approve) => {
                self.focused = AssistantField::Approve;
                self.set_approve(approve);
            }
            AssistantFormEvent::CopyToken => {}
            AssistantFormEvent::Confirm => self.save(router),
            AssistantFormEvent::Cancel => router.close(None),
            AssistantFormEvent::Revoke => {
                if let Some((id, _)) = &self.editing {
                    router.close(Some(AssistantsOutcome::Assistant {
                        change: AssistantChange::RevokeAsked,
                        id: *id,
                    }));
                }
            }
        }
    }

    fn view_model(&self) -> AssistantFormViewModel {
        let (title, submit, callout) = match &self.editing {
            Some((_, name)) => (
                msg::assistant_edit_title(name),
                msg::assistant_edit_submit(),
                msg::assistant_edit_callout(),
            ),
            None => (
                msg::assistant_add_title(),
                msg::assistant_add_submit(),
                msg::assistant_add_callout(),
            ),
        };
        AssistantFormViewModel {
            frame: DialogFrame {
                title,
                submit,
                can_confirm: self.can_confirm(),
                destructive: false,
                hints: self.frame_hints(),
            },
            name: self.name_view(),
            name_error: self.name_taken().then(|| {
                msg::assistant_name_taken(
                    &self
                        .name
                        .text()
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" "),
                )
            }),
            access: AccessField {
                label: msg::assistant_field_access(),
                levels: LEVELS
                    .iter()
                    .map(|level| Choice {
                        value: *level,
                        label: level_label(*level),
                    })
                    .collect(),
                rows: self
                    .domains
                    .iter()
                    .enumerate()
                    .map(|(at, domain)| {
                        let label = domain_label(&domain.key);
                        DomainRow {
                            key: domain.key.clone(),
                            level: self.levels.get(&domain.key),
                            no_write: (!domain.writes).then(|| msg::assistant_no_write(&label)),
                            label,
                            focused: self.focused == AssistantField::Domain(at),
                        }
                    })
                    .collect(),
            },
            approve: self.approve_view(),
            callout,
            refusal: self.refusal.clone(),
            editing: self.editing.is_some(),
            revoke: self.editing.as_ref().map(|_| msg::assistant_edit_revoke()),
            focused: self.focused,
            created: self.created.view(
                |assistant| msg::assistant_created_title(&assistant.name),
                |_| msg::assistant_created_callout(),
            ),
            hints: self.hints(),
        }
    }
}

impl DialogPresenter for AssistantFormPresenter {
    type Outcome = AssistantsOutcome;

    fn input_event(input: DialogInput) -> AssistantFormEvent {
        AssistantFormEvent::Input(input)
    }

    fn confirm_event() -> AssistantFormEvent {
        AssistantFormEvent::Confirm
    }

    fn cancel_event() -> AssistantFormEvent {
        AssistantFormEvent::Cancel
    }

    /// A named form whose name no other Assistant has; Done, after Create.
    fn can_confirm(&self) -> bool {
        self.created.is_shown() || (!self.name.text().trim().is_empty() && !self.name_taken())
    }

    /// `j`/`k` step the domain rows while one, or Approve changes, is focused, rather than typing.
    fn steps_list(&self) -> bool {
        !self.created.is_shown()
            && matches!(
                self.focused,
                AssistantField::Domain(_) | AssistantField::Approve
            )
    }

    fn text_field(&self) -> Option<TextFieldView> {
        (!self.created.is_shown() && self.focused == AssistantField::Name).then(|| self.name_view())
    }
}

impl AssistantFormPresenter {
    fn name_view(&self) -> TextFieldView {
        self.name.view(
            msg::assistant_field_name(),
            msg::assistant_name_placeholder(),
            self.focused == AssistantField::Name,
        )
    }

    /// Whether the name, as it would be kept, is another Assistant's, ignoring case.
    fn name_taken(&self) -> bool {
        let name = self
            .name
            .text()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        !name.is_empty() && self.others.contains(&name)
    }

    fn fields(&self) -> Vec<AssistantField> {
        std::iter::once(AssistantField::Name)
            .chain((0..self.domains.len()).map(AssistantField::Domain))
            .chain(std::iter::once(AssistantField::Approve))
            .collect()
    }

    /// Whether Approve changes is dim: no listed domain is on Read & write, so the Assistant has no
    /// change to approve.
    fn approve_dim(&self) -> bool {
        !self
            .domains
            .iter()
            .any(|domain| self.levels.get(&domain.key) == Access::ReadWrite)
    }

    /// Sets Approve changes, unless it is dim.
    fn set_approve(&mut self, approve: Approval) {
        if !self.approve_dim() {
            self.approve = approve;
        }
    }

    fn approve_view(&self) -> ApproveField {
        let dim = self.approve_dim();
        let warning = !dim && self.approve == Approval::Auto;
        let note = if warning {
            let name = self
                .name
                .text()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            if name.is_empty() {
                msg::assistant_approve_warning_unnamed()
            } else {
                msg::assistant_approve_warning(&name)
            }
        } else {
            msg::assistant_approve_hint()
        };
        ApproveField {
            label: msg::assistant_field_approve(),
            choices: APPROVALS
                .iter()
                .map(|approve| Choice {
                    value: *approve,
                    label: approval_label(*approve),
                })
                .collect(),
            value: self.approve,
            dim,
            note,
            warning,
            focused: self.focused == AssistantField::Approve,
        }
    }

    fn input(&mut self, input: DialogInput, router: &mut dyn DialogRouter<AssistantsOutcome>) {
        match input {
            DialogInput::NextField => self.cycle(1),
            DialogInput::PreviousField => self.cycle(self.fields().len() - 1),
            DialogInput::SelectNext => self.step_row(true),
            DialogInput::SelectPrevious => self.step_row(false),
            DialogInput::Select | DialogInput::Submit => self.save(router),
            DialogInput::Left | DialogInput::Right => match self.focused {
                AssistantField::Domain(row) => {
                    self.step_level(row, input == DialogInput::Right, router);
                }
                AssistantField::Approve => {
                    let at = APPROVALS
                        .iter()
                        .position(|approve| *approve == self.approve)
                        .unwrap_or(0);
                    let next = step(at, APPROVALS.len(), towards(input == DialogInput::Right));
                    self.set_approve(APPROVALS[next]);
                }
                AssistantField::Name => {}
            },
            DialogInput::Text(edit) => {
                if self.focused == AssistantField::Name {
                    self.name.edit(edit);
                    self.refusal = None;
                }
            }
        }
    }

    fn cycle(&mut self, by: usize) {
        let fields = self.fields();
        let at = fields
            .iter()
            .position(|field| *field == self.focused)
            .unwrap_or(0);
        self.focused = fields[(at + by) % fields.len()];
    }

    /// Steps the domain rows, stopping at either end: from Name, down reaches the first, and from
    /// the last, Approve changes.
    fn step_row(&mut self, down: bool) {
        let count = self.domains.len();
        self.focused = match (self.focused, down) {
            (AssistantField::Name, true) if count > 0 => AssistantField::Domain(0),
            (AssistantField::Name, true) => AssistantField::Approve,
            (AssistantField::Name, false) => AssistantField::Name,
            (AssistantField::Domain(row), true) if row + 1 < count => {
                AssistantField::Domain(row + 1)
            }
            (AssistantField::Domain(_) | AssistantField::Approve, true) => AssistantField::Approve,
            (AssistantField::Domain(0), false) => AssistantField::Name,
            (AssistantField::Domain(row), false) => AssistantField::Domain(row - 1),
            (AssistantField::Approve, false) => match count.checked_sub(1) {
                Some(last) => AssistantField::Domain(last),
                None => AssistantField::Name,
            },
        };
    }

    fn step_level(
        &mut self,
        row: usize,
        right: bool,
        router: &mut dyn DialogRouter<AssistantsOutcome>,
    ) {
        let Some(domain) = self.domains.get(row) else {
            return;
        };
        let at = LEVELS
            .iter()
            .position(|level| *level == self.levels.get(&domain.key))
            .unwrap_or(0);
        let next = step(at, LEVELS.len(), towards(right));
        self.set_level(row, LEVELS[next], router);
    }

    /// Sets a domain's level; Read & write on a domain with no write tool raises an Info Toast
    /// and changes nothing.
    fn set_level(
        &mut self,
        row: usize,
        level: Access,
        router: &mut dyn DialogRouter<AssistantsOutcome>,
    ) {
        let Some(domain) = self.domains.get(row) else {
            return;
        };
        if level == Access::ReadWrite && !domain.writes {
            router.notify(Notice::Toast(
                ToastKind::Info,
                msg::assistant_no_write(&domain_label(&domain.key)),
            ));
            return;
        }
        self.levels.set(&domain.key, level);
    }

    /// Adds or edits through the Interactors and hands the server the Assistants. Add stays open
    /// on the token; Edit closes. A refusal stays on the form, a file's as an Error Toast too.
    fn save(&mut self, router: &mut dyn DialogRouter<AssistantsOutcome>) {
        if !self.can_confirm() {
            return;
        }
        let draft = AssistantDraft {
            name: self.name.text().to_owned(),
            access: self.levels.clone(),
            approve: self.approve,
        };
        let outcome = match &self.editing {
            Some((id, _)) => EditAssistant { id: *id, draft }
                .run(&*self.ports.file)
                .map(|assistant| (assistant, None)),
            None => AddAssistant {
                draft,
                today: self.ports.clock.today(),
            }
            .run(&*self.ports.file, &*self.ports.mint)
            .map(|added| (added.assistant.clone(), Some(added))),
        };
        match outcome {
            Ok((assistant, added)) => {
                hand_over(&self.ports);
                // What it did lands as the Dialog closes: the page Toasts it, or puts it in ACTIVITY.
                match added {
                    Some(added) => self.created.show(added.assistant, added.token),
                    None => router.close(Some(AssistantsOutcome::Assistant {
                        change: AssistantChange::Edited,
                        id: assistant.id,
                    })),
                }
            }
            Err(refusal) => {
                let text = refusal_text(&refusal);
                router.notify(Notice::Toast(ToastKind::Error, text.clone()));
                self.refusal = Some(text);
            }
        }
    }

    /// After Create: `c` or Copy token copies it; anything that closes drops it first.
    fn handle_created(
        &mut self,
        event: AssistantFormEvent,
        router: &mut dyn DialogRouter<AssistantsOutcome>,
    ) {
        let action = match event {
            AssistantFormEvent::CopyToken => TokenAction::Copy,
            AssistantFormEvent::Confirm | AssistantFormEvent::Cancel => TokenAction::Close,
            AssistantFormEvent::Input(input) => TokenAction::of_input(&input),
            AssistantFormEvent::Focus(_)
            | AssistantFormEvent::Revoke
            | AssistantFormEvent::SetLevel(..)
            | AssistantFormEvent::SetApprove(_) => TokenAction::Ignore,
        };
        if let Some(assistant) = self.created.handle(action, router) {
            router.close(Some(AssistantsOutcome::Assistant {
                change: AssistantChange::Added,
                id: assistant.id,
            }));
        }
    }

    /// The form's keys besides its submit (16y·new): the next field, a level, a domain and cancel;
    /// after Create, copy the token and close. The level arrows are no Dialog command, so their
    /// chord is the keys themselves.
    fn frame_hints(&self) -> Vec<DialogHint> {
        if self.created.is_shown() {
            return TokenStep::frame_hints();
        }
        vec![
            DialogHint::new(&[NEXT_FIELD], lib_locale::msg::dialog_hint_next_field()),
            DialogHint::key("\u{2190}/\u{2192}", msg::assistant_hint_level()),
            DialogHint::new(&[LIST_NEXT, LIST_PREVIOUS], msg::assistant_hint_domain()),
            DialogHint::new(&[BACK], lib_locale::msg::dialog_hint_cancel()),
        ]
    }

    /// The status line: confirm, then the frame's keys; after Create, the token step's keys alone.
    fn hints(&self) -> Vec<Hint> {
        if self.created.is_shown() {
            return TokenStep::hints(&self.keys);
        }
        self.keys
            .status_legend(lib_locale::msg::dialog_hint_confirm(), &self.frame_hints())
    }
}

/// Right steps along a choice, Left back, clamped at either end.
fn towards(right: bool) -> Step {
    if right { Step::Next } else { Step::Prev }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{Fakes, dialog_keys, fakes};
    use lib_viper::text_field::TextEdit;

    use super::*;
    use crate::fake::{FixedMint, RecordingDialogRouter};
    use crate::interactor::test_support::{day, kept};
    use crate::protocols::{AssistantsFile as _, TokenMint as _};
    use crate::{Error, TokenHash};

    struct Dialog {
        presenter: AssistantFormPresenter,
        router: RecordingDialogRouter,
        fakes: Fakes,
    }

    impl Dialog {
        fn add(assistants: Vec<Assistant>) -> Self {
            let fakes = fakes(assistants);
            Self {
                presenter: AssistantFormPresenter::add(fakes.ports.clone(), dialog_keys())
                    .expect("the file reads"),
                router: RecordingDialogRouter::default(),
                fakes,
            }
        }

        fn edit(assistants: Vec<Assistant>, id: u32) -> Self {
            let fakes = fakes(assistants);
            Self {
                presenter: AssistantFormPresenter::edit(
                    fakes.ports.clone(),
                    AssistantId(id),
                    dialog_keys(),
                )
                .expect("the Assistant is kept"),
                router: RecordingDialogRouter::default(),
                fakes,
            }
        }

        fn send(&mut self, event: AssistantFormEvent) {
            self.presenter.handle(event, &mut self.router);
        }

        fn input(&mut self, input: DialogInput) {
            self.send(AssistantFormEvent::Input(input));
        }

        fn type_name(&mut self, name: &str) {
            for edit in lib_viper::typed(name) {
                self.input(DialogInput::Text(edit));
            }
        }

        fn view(&self) -> AssistantFormViewModel {
            self.presenter.view_model()
        }

        fn level(&self, key: &str) -> Access {
            self.view()
                .access
                .rows
                .into_iter()
                .find(|row| row.key == key)
                .map(|row| row.level)
                .expect("a listed domain")
        }
    }

    fn token() -> String {
        FixedMint([7; 32]).mint().expose_secret().to_owned()
    }

    #[test]
    fn a_new_assistant_starts_every_domain_on_read_with_read_and_write_dim_where_unwritten() {
        let dialog = Dialog::add(Vec::new());

        let rows = dialog.view().access.rows;

        assert_eq!(rows.len(), 7);
        assert!(rows.iter().all(|row| row.level == Access::Read));
        let dim: Vec<(&str, Option<&str>)> = rows
            .iter()
            .map(|row| (row.key.as_str(), row.no_write.as_deref()))
            .collect();
        assert_eq!(dim[4], ("transactions", None));
        assert_eq!(
            dim[5],
            ("budgets", Some("Assistants can't change Budgets yet"))
        );
    }

    #[test]
    fn choosing_a_dim_read_and_write_raises_an_info_toast_and_keeps_the_level() {
        let mut dialog = Dialog::add(Vec::new());

        dialog.send(AssistantFormEvent::SetLevel(5, Access::ReadWrite));

        assert_eq!(dialog.level("budgets"), Access::Read);
        assert_eq!(
            dialog.router.notices,
            [Notice::Toast(
                ToastKind::Info,
                "Assistants can't change Budgets yet".into()
            )]
        );
        dialog.send(AssistantFormEvent::SetLevel(4, Access::ReadWrite));
        assert_eq!(dialog.level("transactions"), Access::ReadWrite);
    }

    #[test]
    fn the_arrows_step_the_focused_rows_level_and_j_k_the_rows() {
        let mut dialog = Dialog::add(Vec::new());
        assert!(!dialog.presenter.steps_list(), "typing on the name");

        dialog.input(DialogInput::SelectNext);
        assert!(dialog.presenter.steps_list());
        assert_eq!(dialog.view().focused, AssistantField::Domain(0));
        dialog.input(DialogInput::Left);
        assert_eq!(dialog.level("accounts"), Access::Off);
        dialog.input(DialogInput::Left);
        assert_eq!(dialog.level("accounts"), Access::Off, "stops at Off");
        for _ in 0..4 {
            dialog.input(DialogInput::SelectNext);
        }
        dialog.input(DialogInput::Right);
        assert_eq!(dialog.level("transactions"), Access::ReadWrite);
        dialog.input(DialogInput::NextField);
        dialog.input(DialogInput::Right);
        assert_eq!(dialog.level("budgets"), Access::Read, "dim, so refused");
    }

    #[test]
    fn create_adds_hands_over_and_shows_the_token_once() {
        let mut dialog = Dialog::add(vec![kept(1, "a")]);
        dialog.type_name(" Claude  Code ");
        dialog.send(AssistantFormEvent::SetLevel(0, Access::Off));

        dialog.send(AssistantFormEvent::Confirm);

        let kept_now = dialog.fakes.file.read().expect("the in-memory file reads");
        let added = kept_now.last().expect("the new Assistant");
        assert_eq!(added.name, "Claude Code");
        assert_eq!(added.created, day("2026-12-07"));
        assert_eq!(added.access.get("accounts"), Access::Off);
        assert_eq!(added.token_sha256, TokenHash::of(&token()));
        let handed = dialog.fakes.server.handed();
        assert_eq!(handed.len(), 1, "set_assistants after Add");
        assert_eq!(handed[0].len(), 2);
        assert!(dialog.router.closed.is_empty(), "stays open on the token");
        let created = dialog.view().created.expect("the token step");
        assert_eq!(created.token, token());
        assert_eq!(created.address, "http://127.0.0.1:7421/mcp");
        assert_eq!(created.access, "read · 6 of 7");
        assert!(
            dialog.router.notices.is_empty(),
            "the page lands the outcome as the Dialog closes"
        );
    }

    #[test]
    fn c_copies_the_token_and_closing_any_way_drops_it_for_good() {
        for close in [AssistantFormEvent::Cancel, AssistantFormEvent::Confirm] {
            let mut dialog = Dialog::add(Vec::new());
            dialog.type_name("Claude Code");
            dialog.input(DialogInput::Select);

            dialog.input(DialogInput::Text(TextEdit::Insert('c')));
            assert_eq!(dialog.fakes.clipboard.copied(), [token()]);

            dialog.send(close.clone());

            assert_eq!(
                dialog.router.closed,
                [Some(AssistantsOutcome::Assistant {
                    change: AssistantChange::Added,
                    id: AssistantId(1),
                })],
                "{close:?} lands the Added outcome"
            );
            let view = dialog.view();
            assert_eq!(view.created, None, "never shown again");
            assert!(!format!("{view:?}").contains(&token()));
            dialog.send(AssistantFormEvent::CopyToken);
            assert_eq!(dialog.fakes.clipboard.copied().len(), 1);
        }
    }

    #[test]
    fn a_blank_or_taken_name_keeps_create_from_confirming() {
        let mut dialog = Dialog::add(vec![kept(1, "Claude Code")]);
        assert!(!dialog.presenter.can_confirm());

        dialog.type_name("claude code");

        assert!(!dialog.presenter.can_confirm());
        assert_eq!(
            dialog.view().name_error.as_deref(),
            Some("An Assistant named claude code is already on this device")
        );
        dialog.send(AssistantFormEvent::Confirm);
        assert_eq!(dialog.fakes.file.read().map(|kept| kept.len()), Ok(1));
        assert!(dialog.fakes.server.handed().is_empty());
    }

    #[test]
    fn a_file_that_wont_write_is_an_error_toast_and_the_form_stays() {
        let mut dialog = Dialog::add(Vec::new());
        dialog.fakes.file.refuse(Some(Error::WriteFailed));
        dialog.type_name("Claude Code");

        dialog.send(AssistantFormEvent::Confirm);

        assert_eq!(
            dialog.router.notices,
            [Notice::Toast(
                ToastKind::Error,
                "The assistants file couldn't be written".into()
            )]
        );
        assert_eq!(dialog.view().created, None);
        assert!(dialog.router.closed.is_empty());
        assert!(dialog.fakes.server.handed().is_empty());
    }

    #[test]
    fn edit_saves_the_name_and_levels_keeps_the_token_and_hands_over() {
        let mut dialog = Dialog::edit(vec![kept(1, "a"), kept(2, "b")], 2);
        assert_eq!(dialog.view().name.text, "b");
        assert_eq!(dialog.level("tags"), Access::Read);
        assert_eq!(dialog.level("bills"), Access::Off);
        dialog.input(DialogInput::Text(TextEdit::Backspace));
        dialog.type_name("Desk");
        dialog.send(AssistantFormEvent::SetLevel(4, Access::ReadWrite));

        dialog.input(DialogInput::Submit);

        let edited = dialog.fakes.file.read().expect("the in-memory file reads");
        assert_eq!(edited[1].name, "Desk");
        assert_eq!(edited[1].access.get("transactions"), Access::ReadWrite);
        assert_eq!(edited[1].token_sha256, TokenHash::of("b"));
        assert_eq!(
            dialog.fakes.server.handed().len(),
            1,
            "set_assistants after Edit"
        );
        assert_eq!(
            dialog.router.closed,
            [Some(AssistantsOutcome::Assistant {
                change: AssistantChange::Edited,
                id: AssistantId(2),
            })]
        );
        assert_eq!(dialog.view().created, None, "Edit shows no token");
    }

    #[test]
    fn revoke_on_edit_closes_dropping_the_changes_and_asks_for_revoke_on_the_assistant() {
        let mut dialog = Dialog::edit(vec![kept(1, "a"), kept(2, "b")], 2);
        assert_eq!(dialog.view().revoke.as_deref(), Some("Revoke assistant…"));
        dialog.type_name("Desk");
        dialog.send(AssistantFormEvent::SetLevel(4, Access::ReadWrite));

        dialog.send(AssistantFormEvent::Revoke);

        assert_eq!(
            dialog.router.closed,
            [Some(AssistantsOutcome::Assistant {
                change: AssistantChange::RevokeAsked,
                id: AssistantId(2),
            })]
        );
        let kept_now = dialog.fakes.file.read().expect("the in-memory file reads");
        assert_eq!(kept_now[1].name, "b", "the unsaved name is dropped");
        assert_eq!(kept_now[1].access.get("transactions"), Access::Off);
        assert!(dialog.fakes.server.handed().is_empty(), "nothing saved");
        assert!(dialog.router.notices.is_empty());
    }

    #[test]
    fn add_offers_no_revoke_and_ignores_one() {
        let mut dialog = Dialog::add(Vec::new());
        assert_eq!(dialog.view().revoke, None);

        dialog.send(AssistantFormEvent::Revoke);
        assert!(dialog.router.closed.is_empty());

        dialog.type_name("Claude Code");
        dialog.send(AssistantFormEvent::Confirm);
        assert_eq!(dialog.view().revoke, None, "nor does the token step");
        dialog.send(AssistantFormEvent::Revoke);
        assert!(dialog.router.closed.is_empty(), "the token stays shown");
    }

    #[test]
    fn edit_may_keep_its_own_name_in_another_case() {
        let mut dialog = Dialog::edit(vec![kept(1, "Desk")], 1);
        for _ in 0..4 {
            dialog.input(DialogInput::Text(TextEdit::Backspace));
        }
        dialog.type_name("DESK");

        assert!(dialog.presenter.can_confirm());
    }

    #[test]
    fn edit_on_an_assistant_gone_builds_no_dialog() {
        let fakes = fakes(vec![kept(1, "a")]);
        assert!(AssistantFormPresenter::edit(fakes.ports, AssistantId(9), dialog_keys()).is_none());
    }

    const HINT: &str = "With Ask each time, the assistant asks you before each change it makes; \
                        an assistant that can't ask is refused.";

    #[test]
    fn approve_changes_starts_on_ask_each_time_dim_while_no_domain_is_on_read_and_write() {
        let mut dialog = Dialog::add(Vec::new());

        let approve = dialog.view().approve;
        assert_eq!(approve.label, "Approve changes");
        let labels: Vec<_> = approve.choices.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(labels, ["Ask each time", "Don't ask"]);
        assert_eq!(approve.value, Approval::Ask);
        assert!(approve.dim, "every domain is on Read");
        assert_eq!((approve.note.as_str(), approve.warning), (HINT, false));

        dialog.send(AssistantFormEvent::SetApprove(Approval::Auto));
        dialog.input(DialogInput::Right);
        assert_eq!(
            dialog.view().approve.value,
            Approval::Ask,
            "dim changes nothing"
        );
        assert_eq!(dialog.view().focused, AssistantField::Approve);
        assert!(dialog.router.notices.is_empty(), "and raises no Toast");
    }

    #[test]
    fn dont_ask_with_a_domain_on_read_and_write_replaces_the_hint_with_a_warning() {
        let mut dialog = Dialog::add(Vec::new());
        dialog.send(AssistantFormEvent::SetLevel(4, Access::ReadWrite));
        assert!(!dialog.view().approve.dim);

        dialog.send(AssistantFormEvent::SetApprove(Approval::Auto));

        let approve = dialog.view().approve;
        assert_eq!(approve.value, Approval::Auto);
        assert!(approve.warning);
        assert_eq!(
            approve.note,
            "This assistant will change the domains on Read & write without asking. Each change \
             can still be undone."
        );
        dialog.send(AssistantFormEvent::Focus(AssistantField::Name));
        dialog.type_name(" Claude  Code ");
        assert_eq!(
            dialog.view().approve.note,
            "Claude Code will change the domains on Read & write without asking. Each change can \
             still be undone."
        );
        dialog.send(AssistantFormEvent::Focus(AssistantField::Approve));
        dialog.input(DialogInput::Left);
        let approve = dialog.view().approve;
        assert_eq!(
            (approve.value, approve.note.as_str()),
            (Approval::Ask, HINT)
        );
    }

    #[test]
    fn approve_changes_follows_the_last_domain_by_tab_and_by_j_and_steps_with_the_arrows() {
        let mut dialog = Dialog::add(Vec::new());
        dialog.send(AssistantFormEvent::SetLevel(4, Access::ReadWrite));
        dialog.send(AssistantFormEvent::Focus(AssistantField::Domain(6)));

        dialog.input(DialogInput::SelectNext);
        assert_eq!(dialog.view().focused, AssistantField::Approve);
        assert!(dialog.presenter.steps_list(), "j/k step rather than type");
        dialog.input(DialogInput::SelectNext);
        assert_eq!(
            dialog.view().focused,
            AssistantField::Approve,
            "stops at the end"
        );
        dialog.input(DialogInput::Right);
        assert_eq!(dialog.view().approve.value, Approval::Auto);
        dialog.input(DialogInput::Right);
        assert_eq!(
            dialog.view().approve.value,
            Approval::Auto,
            "stops at Don't ask"
        );
        dialog.input(DialogInput::SelectPrevious);
        assert_eq!(dialog.view().focused, AssistantField::Domain(6));
        dialog.input(DialogInput::NextField);
        dialog.input(DialogInput::NextField);
        assert_eq!(
            dialog.view().focused,
            AssistantField::Name,
            "Tab wraps after it"
        );
    }

    #[test]
    fn create_keeps_dont_ask_and_hands_it_to_the_server_and_the_summary_says_no_ask() {
        let mut dialog = Dialog::add(Vec::new());
        dialog.type_name("Claude Code");
        dialog.send(AssistantFormEvent::SetLevel(4, Access::ReadWrite));
        dialog.send(AssistantFormEvent::SetApprove(Approval::Auto));

        dialog.send(AssistantFormEvent::Confirm);

        let kept = dialog.fakes.file.read().expect("the in-memory file reads");
        assert_eq!(kept[0].approve, Approval::Auto);
        assert_eq!(dialog.fakes.server.handed()[0][0].approve, Approval::Auto);
        assert_eq!(
            dialog.view().created.expect("the token step").access,
            "read & write 1 · read 6 of 7 · no ask"
        );
    }

    #[test]
    fn edit_opens_on_the_assistants_approve_changes_and_saves_a_change_to_it() {
        let auto = Assistant {
            access: [("transactions", Access::ReadWrite)].into_iter().collect(),
            approve: Approval::Auto,
            ..kept(1, "Desk")
        };
        let mut dialog = Dialog::edit(vec![auto], 1);
        let approve = dialog.view().approve;
        assert_eq!((approve.value, approve.warning), (Approval::Auto, true));

        dialog.send(AssistantFormEvent::SetApprove(Approval::Ask));
        dialog.send(AssistantFormEvent::Confirm);

        let kept = dialog.fakes.file.read().expect("the in-memory file reads");
        assert_eq!(kept[0].approve, Approval::Ask);
        assert_eq!(dialog.fakes.server.handed()[0][0].approve, Approval::Ask);
    }

    #[test]
    fn the_legends_read_the_decided_keys() {
        let mut dialog = Dialog::add(Vec::new());
        let legend = |dialog: &Dialog| {
            dialog
                .view()
                .hints
                .into_iter()
                .map(|hint| format!("{} {}", hint.chord, hint.action))
                .collect::<Vec<_>>()
                .join(" · ")
        };
        assert_eq!(
            legend(&dialog),
            "enter confirm · tab next field · \u{2190}/\u{2192} level · j/k domain · esc cancel"
        );
        assert_eq!(
            dialog.view().frame.hints.len(),
            4,
            "the frame lists every key but the submit"
        );
        dialog.type_name("x");
        dialog.input(DialogInput::Select);
        assert_eq!(legend(&dialog), "c copy token · esc close");
        assert_eq!(dialog.view().frame.hints.len(), 2);
    }
}
