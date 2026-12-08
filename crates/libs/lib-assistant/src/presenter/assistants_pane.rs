//! The detail pane Settings › AI assistants docks at X-Large (DESKTOP-148), as Units docks its own:
//! the selected Assistant's ASSISTANT, ACCESS and ACTIVITY groups, or with no Assistants the
//! SERVER group and Add, then ACTIVITY. Built only while docked, as part of the page's view model.

use super::assistants_page::{AssistantsPageEvent, MenuAction, ServerBlock, ServerState};
use super::{access_summary, domain_label, level_label};
use crate::protocols::AssistantDomain;
use crate::{Assistant, msg};

/// The pane's groups in drawn order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantsPane {
    pub groups: Vec<PaneGroup>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaneGroup {
    Assistant(AssistantGroup),
    Access(AccessGroup),
    /// In place of ASSISTANT and ACCESS while there are no Assistants.
    Server(ServerGroup),
    Activity(ActivityGroup),
}

impl PaneGroup {
    /// A stable name for the group, for a Client's element ids and tests.
    pub fn slug(&self) -> &'static str {
        match self {
            Self::Assistant(_) => "assistant",
            Self::Access(_) => "access",
            Self::Server(_) => "server",
            Self::Activity(_) => "activity",
        }
    }
}

/// One fact row: a label over a right-aligned value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fact {
    pub label: String,
    pub value: String,
}

impl Fact {
    fn new(label: String, value: String) -> Self {
        Self { label, value }
    }
}

/// A pane button and the event its click sends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaneButton {
    /// A stable name (`edit-assistant`, `add-assistant`), for a Client's element ids and tests.
    pub slug: &'static str,
    pub label: String,
    pub event: AssistantsPageEvent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantGroup {
    pub heading: String,
    /// The Assistant's name.
    pub title: String,
    /// Its ACCESS summary, as the table's column words it.
    pub meta: String,
    /// Added, Last used and Address.
    pub facts: Vec<Fact>,
    /// Edit and Revoke, the row menu's actions.
    pub buttons: Vec<PaneButton>,
}

/// Each domain's level, one fact row per domain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessGroup {
    pub heading: String,
    pub facts: Vec<Fact>,
}

/// The server's state and address, with Add while `assistants.conf` reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerGroup {
    pub heading: String,
    pub facts: Vec<Fact>,
    pub buttons: Vec<PaneButton>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityGroup {
    pub heading: String,
    pub lines: Vec<ActivityLine>,
    pub note: String,
}

/// A Success or Info outcome landed while docked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityLine {
    /// The local time it landed, `HH:MM`.
    pub time: String,
    pub text: String,
}

/// What the pane reads, gathered once per view model.
pub(super) struct PaneInput<'a> {
    /// The selected Assistant, `None` with no Assistants.
    pub selected: Option<&'a Assistant>,
    pub domains: &'a [AssistantDomain],
    pub server: &'a ServerBlock,
    pub port: u16,
    pub add_available: bool,
    /// The selected Assistant's ADDED and LAST USED, as its row shows them.
    pub added: String,
    pub last_used: String,
    pub activity: &'a [ActivityLine],
}

pub(super) fn assistants_pane(input: &PaneInput<'_>) -> AssistantsPane {
    let mut groups = match input.selected {
        Some(assistant) => vec![
            PaneGroup::Assistant(assistant_group(input, assistant)),
            PaneGroup::Access(access_group(input, assistant)),
        ],
        None => vec![PaneGroup::Server(server_group(input))],
    };
    groups.push(PaneGroup::Activity(ActivityGroup {
        heading: msg::assistant_pane_activity(),
        lines: input.activity.to_vec(),
        note: msg::assistant_pane_activity_note(),
    }));
    AssistantsPane { groups }
}

fn address(input: &PaneInput<'_>) -> String {
    msg::assistant_pane_address_on(&input.port.to_string())
}

fn assistant_group(input: &PaneInput<'_>, assistant: &Assistant) -> AssistantGroup {
    // The address an Assistant connects to while the server is on, else why it can't.
    let reached = match input.server.state {
        ServerState::On => address(input),
        ServerState::Off => msg::assistant_server_off(),
        ServerState::NotRunning => msg::assistant_server_not_running(),
    };
    AssistantGroup {
        heading: msg::assistant_pane_assistant(),
        title: assistant.name.clone(),
        meta: access_summary(&assistant.access, assistant.approve, input.domains),
        facts: vec![
            Fact::new(msg::assistant_column_added(), input.added.clone()),
            Fact::new(msg::assistant_column_last_used(), input.last_used.clone()),
            Fact::new(msg::assistant_field_address(), reached),
        ],
        buttons: MenuAction::ALL
            .into_iter()
            .map(|action| PaneButton {
                slug: action.slug(),
                label: match action {
                    MenuAction::EditAssistant => msg::assistant_pane_edit(),
                    MenuAction::RevokeAssistant => msg::assistant_pane_revoke(),
                },
                event: match action {
                    MenuAction::EditAssistant => AssistantsPageEvent::EditRow(assistant.id),
                    MenuAction::RevokeAssistant => AssistantsPageEvent::RevokeRow(assistant.id),
                },
            })
            .collect(),
    }
}

fn access_group(input: &PaneInput<'_>, assistant: &Assistant) -> AccessGroup {
    AccessGroup {
        heading: msg::assistant_pane_access(),
        facts: input
            .domains
            .iter()
            .map(|domain| {
                Fact::new(
                    domain_label(&domain.key),
                    level_label(assistant.access.get(&domain.key)),
                )
            })
            .collect(),
    }
}

fn server_group(input: &PaneInput<'_>) -> ServerGroup {
    let state = match input.server.state {
        ServerState::On => msg::assistant_pane_state_on(),
        ServerState::Off => msg::assistant_server_off(),
        ServerState::NotRunning => msg::assistant_server_not_running(),
    };
    ServerGroup {
        heading: msg::assistant_pane_server(),
        facts: vec![
            Fact::new(msg::assistant_pane_state(), state),
            Fact::new(msg::assistant_field_address(), address(input)),
        ],
        buttons: if input.add_available {
            vec![PaneButton {
                slug: "add-assistant",
                label: msg::assistant_pane_add(),
                event: AssistantsPageEvent::New,
            }]
        } else {
            Vec::new()
        },
    }
}
