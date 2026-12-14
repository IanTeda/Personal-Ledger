//! The detail pane Settings › AI assistants docks at X-Large (DESKTOP-148, redrawn by #1828), as
//! Units docks its own: the selected Assistant's ASSISTANT group, its facts and the line pointing
//! to This Ledger › Permissions in place of levels, then ACTIVITY; with no Assistants the SERVER
//! group and Add, then ACTIVITY. Built only while docked, as part of the page's view model.

use super::assistants_page::{AssistantsPageEvent, MenuAction, ServerBlock, ServerState};
use crate::{Assistant, AssistantSource, msg};

/// The pane's groups in drawn order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantsPane {
    pub groups: Vec<PaneGroup>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaneGroup {
    Assistant(AssistantGroup),
    /// In place of ASSISTANT while there are no Assistants.
    Server(ServerGroup),
    Activity(ActivityGroup),
}

impl PaneGroup {
    /// A stable name for the group, for a Client's element ids and tests.
    pub fn slug(&self) -> &'static str {
        match self {
            Self::Assistant(_) => "assistant",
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
    /// A stable name (`rotate-token`, `add-assistant`), for a Client's element ids and tests.
    pub slug: &'static str,
    pub label: String,
    pub event: AssistantsPageEvent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantGroup {
    pub heading: String,
    /// The Assistant's name.
    pub title: String,
    /// `your configuration file · added 12 Sep 2026`, or the Override's file.
    pub meta: String,
    /// Added, From and Address.
    pub facts: Vec<Fact>,
    /// Its Log Access, with the toggle that turns it on or off; `None` on a Client that serves no
    /// device log.
    pub log_access: Option<LogAccessRow>,
    /// What the Assistant may do is set per Ledger: the line pointing to This Ledger ›
    /// Permissions, naming the Open Ledger.
    pub permissions: String,
    /// Rotate token and Revoke, the row's actions; none for an Override, which can't be changed
    /// here.
    pub buttons: Vec<PaneButton>,
}

/// The pane's Log access row (ADR-0079): the label, the toggle's state in words beside it, and
/// what the log can hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogAccessRow {
    pub label: String,
    pub on: bool,
    /// `On` or `Off`, so the state is never the toggle alone.
    pub value: String,
    pub hint: String,
    pub control: LogAccessControl,
}

/// What the Log access row offers beside its state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogAccessControl {
    /// The user's own Assistant: the toggle, and what a click on it sends.
    Toggle(AssistantsPageEvent),
    /// An Override, which can't be changed here: why there is no toggle.
    Overridden(String),
}

/// The server's state, port and address, with Add while no configuration file is refused.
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
    pub server: &'a ServerBlock,
    pub port: u16,
    pub add_available: bool,
    /// The selected Assistant's ADDED, as its row shows it.
    pub added: String,
    /// The Open Ledger's name, `None` with none open.
    pub ledger: Option<&'a str>,
    pub activity: &'a [ActivityLine],
    /// Whether this Client serves the device log, so the Log access row is drawn.
    pub serves_log: bool,
}

pub(super) fn assistants_pane(input: &PaneInput<'_>) -> AssistantsPane {
    let mut groups = match input.selected {
        Some(assistant) => vec![PaneGroup::Assistant(assistant_group(input, assistant))],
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
    super::token_step::mcp_address(input.port)
}

fn assistant_group(input: &PaneInput<'_>, assistant: &Assistant) -> AssistantGroup {
    // The address an Assistant connects to while the server is on, else why it can't.
    let reached = match input.server.state {
        ServerState::On => address(input),
        ServerState::Off => msg::assistant_server_off(),
        ServerState::NotRunning => msg::assistant_server_not_running(),
    };
    let from = match &assistant.source {
        AssistantSource::User => msg::assistant_pane_your_file(),
        AssistantSource::Override(file) => file.display().to_string(),
    };
    let permissions = match input.ledger {
        Some(ledger) => msg::assistant_pane_permissions(&assistant.name, ledger),
        None => msg::assistant_pane_permissions_no_ledger(&assistant.name),
    };
    AssistantGroup {
        heading: msg::assistant_pane_assistant(),
        title: assistant.name.clone(),
        meta: msg::assistant_pane_meta(&from, &input.added),
        facts: vec![
            Fact::new(msg::assistant_column_added(), input.added.clone()),
            Fact::new(msg::assistant_pane_from(), from),
            Fact::new(msg::assistant_field_address(), reached),
        ],
        permissions,
        log_access: input.serves_log.then(|| log_access_row(assistant)),
        buttons: match assistant.source {
            AssistantSource::User => MenuAction::ALL
                .into_iter()
                .map(|action| PaneButton {
                    slug: action.slug(),
                    label: action.label(),
                    event: action.event(&assistant.name),
                })
                .collect(),
            AssistantSource::Override(_) => Vec::new(),
        },
    }
}

fn log_access_row(assistant: &Assistant) -> LogAccessRow {
    let user = assistant.source == AssistantSource::User;
    LogAccessRow {
        label: msg::assistant_log_label(),
        on: assistant.log_access,
        value: if assistant.log_access {
            msg::assistant_log_on()
        } else {
            msg::assistant_log_off()
        },
        hint: msg::assistant_log_hint(&assistant.name),
        control: if user {
            LogAccessControl::Toggle(AssistantsPageEvent::ToggleLogAccessRow(
                assistant.name.clone(),
            ))
        } else {
            LogAccessControl::Overridden(msg::assistant_log_overridden())
        },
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
            Fact::new(msg::assistant_port_label(), input.port.to_string()),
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
