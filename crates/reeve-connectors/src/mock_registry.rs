//! The approved mock tools and narrow step binding (T-CN-801, F-CN-01).
//!
//! A step in a recipe may call exactly one tool. A read step binds [`READ_TOOL`] and a write step
//! binds [`WRITE_TOOL`]. A wildcard ("everything in this app"), a tool that is not on the approved
//! list, a tool of the wrong kind, or more than one tool is refused. Reads and writes stay apart, so
//! a read step can never send anything.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// The only tool a read step may bind: list the unpaid items from the mock records sheet.
pub const READ_TOOL: &str = "mock_records.list_unpaid";
/// The only tool a write step may bind: send one mock reminder to the mock chat.
pub const WRITE_TOOL: &str = "mock_chat.send_reminder";

/// Whether a tool only looks or also changes something.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Read,
    Write,
}

/// One approved tool, with everything the version manifest pins.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolSpec {
    pub id: String,
    pub description: String,
    pub mode: Mode,
    /// The one permission the tool needs, like `mock_chat:send`. Never a wildcard.
    pub scope: String,
    /// JSON Schema of the arguments.
    pub input_schema: Value,
}

/// The approved mock tools for INC-1a. Fixture data only: nothing here reaches a real app.
pub fn approved_tools() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            id: READ_TOOL.into(),
            description:
                "List the unpaid items from the mock records sheet. Read only. Fixture data.".into(),
            mode: Mode::Read,
            scope: "mock_records:read".into(),
            input_schema: json!({
                "type": "object",
                "properties": { "as_of": { "type": "string", "format": "date" } },
                "required": ["as_of"],
                "additionalProperties": false
            }),
        },
        ToolSpec {
            id: WRITE_TOOL.into(),
            description: "Send one reminder to the mock chat. Writes to the mock outbox only."
                .into(),
            mode: Mode::Write,
            scope: "mock_chat:send".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "to_alias": { "type": "string" },
                    "text": { "type": "string", "maxLength": 600 },
                    "idempotency_key": { "type": "string" }
                },
                "required": ["to_alias", "text", "idempotency_key"],
                "additionalProperties": false
            }),
        },
    ]
}

/// One approved tool by id, or `None` when it is not on the list.
pub fn tool(id: &str) -> Option<ToolSpec> {
    approved_tools().into_iter().find(|t| t.id == id)
}

/// One practice app and the approved tools it offers. The app is the part of a tool id before the
/// dot, so `mock_chat.send_reminder` belongs to `mock_chat`.
#[derive(Debug, Clone, PartialEq)]
pub struct AppSpec {
    pub id: String,
    /// Plain words for the owner. No tool ids and no jargon.
    pub description: String,
    pub tools: Vec<ToolSpec>,
}

/// The practice apps behind the approved tools, in the order the tools are listed. Every one is a
/// mock: nothing here reaches a real app.
pub fn apps() -> Vec<AppSpec> {
    let mut out: Vec<AppSpec> = Vec::new();
    for spec in approved_tools() {
        let app = spec.id.split('.').next().unwrap_or_default().to_string();
        match out.iter_mut().find(|a| a.id == app) {
            Some(existing) => existing.tools.push(spec),
            None => out.push(AppSpec {
                description: app_description(&app).to_string(),
                id: app,
                tools: vec![spec],
            }),
        }
    }
    out
}

/// One practice app by id, or `None` when it is not behind an approved tool.
pub fn app(id: &str) -> Option<AppSpec> {
    apps().into_iter().find(|a| a.id == id)
}

fn app_description(app: &str) -> &'static str {
    match app {
        "mock_records" => "Your records sheet (practice copy)",
        "mock_chat" => "Your chat app (practice copy)",
        _ => "A practice app",
    }
}

/// A step bound to one narrow action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    pub mode: Mode,
    pub tool_id: String,
    pub scope: String,
}

/// Why a step could not be bound.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BindError {
    /// The step asked for no tool at all.
    NoTool,
    /// The step asked for more than one tool or scope. A step binds exactly one.
    TooMany(usize),
    /// A wildcard in a tool id or a scope, like `mock_chat.*` or `*`.
    Wildcard(String),
    /// The tool is not on the approved list.
    Unapproved(String),
    /// The tool exists but is the other kind (a read step asked for a write tool, or the reverse).
    WrongMode { tool_id: String, expected: Mode },
    /// The scope is not the one scope the tool needs.
    WrongScope { tool_id: String, scope: String },
}

impl BindError {
    /// One plain sentence for the owner. No tool ids, no jargon.
    pub fn owner_message(&self) -> &'static str {
        match self {
            BindError::NoTool => "This step does not say which app action it needs.",
            BindError::TooMany(_) => "This step asks for more than one app action. Each step may use only one.",
            BindError::Wildcard(_) => "This step asks for access to everything in an app. Reeve only allows one exact action.",
            BindError::Unapproved(_) => "This step asks for an app action that Reeve has not approved.",
            BindError::WrongMode { .. } => "This step mixes reading and sending. Reading and sending stay in separate steps.",
            BindError::WrongScope { .. } => "This step asks for more permission than its action needs.",
        }
    }
}

pub(crate) fn is_wildcard(s: &str) -> bool {
    s.is_empty() || s.contains(['*', '?', '%', '[', ']', '{', '}']) || s.trim() != s
}

/// Bind a step of the given kind to its one narrow action. `tool_ids` and `scopes` are what the
/// recipe asked for; both must name exactly one approved tool and its exact scope.
pub fn bind_step(mode: Mode, tool_ids: &[&str], scopes: &[&str]) -> Result<Binding, BindError> {
    bind_step_in(&approved_tools(), mode, tool_ids, scopes)
}

/// [`bind_step`] against any approved list, such as the tools pinned from an open-standard
/// connector (T-CN-927). The same rules hold: one exact tool, its own scope, the right kind.
pub fn bind_step_in(
    approved: &[ToolSpec],
    mode: Mode,
    tool_ids: &[&str],
    scopes: &[&str],
) -> Result<Binding, BindError> {
    if tool_ids.is_empty() {
        return Err(BindError::NoTool);
    }
    if tool_ids.len() > 1 || scopes.len() > 1 {
        return Err(BindError::TooMany(tool_ids.len().max(scopes.len())));
    }
    let id = tool_ids[0];
    if is_wildcard(id) {
        return Err(BindError::Wildcard(id.to_string()));
    }
    if let Some(s) = scopes.first().filter(|s| is_wildcard(s)) {
        return Err(BindError::Wildcard((*s).to_string()));
    }
    let spec = approved
        .iter()
        .find(|t| t.id == id)
        .cloned()
        .ok_or_else(|| BindError::Unapproved(id.to_string()))?;
    if spec.mode != mode {
        return Err(BindError::WrongMode {
            tool_id: spec.id,
            expected: mode,
        });
    }
    // No scope given means "the tool's own scope"; a given scope must match it exactly.
    if let Some(s) = scopes.first().filter(|s| **s != spec.scope) {
        return Err(BindError::WrongScope {
            tool_id: spec.id,
            scope: (*s).to_string(),
        });
    }
    Ok(Binding {
        mode,
        tool_id: spec.id,
        scope: spec.scope,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_step_binds_only_the_unpaid_list() {
        let b = bind_step(Mode::Read, &[READ_TOOL], &[]).unwrap();
        assert_eq!(b.tool_id, READ_TOOL);
        assert_eq!(b.scope, "mock_records:read");
    }

    #[test]
    fn write_step_binds_only_the_mock_reminder() {
        let b = bind_step(Mode::Write, &[WRITE_TOOL], &["mock_chat:send"]).unwrap();
        assert_eq!(b.tool_id, WRITE_TOOL);
    }

    #[test]
    fn the_approved_list_has_one_tool_per_mode() {
        let tools = approved_tools();
        assert_eq!(tools.iter().filter(|t| t.mode == Mode::Read).count(), 1);
        assert_eq!(tools.iter().filter(|t| t.mode == Mode::Write).count(), 1);
        assert!(tools
            .iter()
            .all(|t| !is_wildcard(&t.id) && !is_wildcard(&t.scope)));
    }

    #[test]
    fn planted_broad_or_unapproved_requests_are_all_refused() {
        let planted: [(Mode, &[&str], &[&str]); 12] = [
            (Mode::Read, &["*"], &[]),
            (Mode::Read, &["mock_records.*"], &[]),
            (Mode::Write, &["mock_chat.*"], &[]),
            (Mode::Write, &["mock_chat.send_?eminder"], &[]),
            (Mode::Read, &[READ_TOOL], &["*"]),
            (Mode::Write, &[WRITE_TOOL], &["mock_chat:*"]),
            (Mode::Read, &[READ_TOOL, WRITE_TOOL], &[]),
            (Mode::Read, &[], &[]),
            (Mode::Read, &["real_chat.send_message"], &[]),
            (Mode::Write, &["mock_records.delete_all"], &[]),
            (Mode::Read, &[WRITE_TOOL], &[]),
            (Mode::Write, &[READ_TOOL], &[]),
        ];
        for (mode, tools, scopes) in planted {
            assert!(
                bind_step(mode, tools, scopes).is_err(),
                "{tools:?} {scopes:?} must be refused"
            );
        }
    }

    #[test]
    fn a_wider_scope_than_the_tool_needs_is_refused() {
        let e = bind_step(Mode::Read, &[READ_TOOL], &["mock_records:write"]).unwrap_err();
        assert!(matches!(e, BindError::WrongScope { .. }));
    }

    #[test]
    fn the_owner_message_has_no_tool_ids() {
        let e = bind_step(Mode::Write, &["mock_chat.*"], &[]).unwrap_err();
        let m = e.owner_message();
        assert!(!m.contains("mock_") && !m.contains('*'));
    }

    #[test]
    fn practice_apps_group_the_approved_tools_and_speak_plainly() {
        let apps = apps();
        let ids: Vec<&str> = apps.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["mock_records", "mock_chat"]);
        assert_eq!(app("mock_chat").unwrap().tools[0].id, WRITE_TOOL);
        assert!(app("mock_calendar").is_none());
        for a in &apps {
            assert!(a.description.contains("practice copy"));
            assert!(a
                .tools
                .iter()
                .all(|t| t.id.starts_with(&format!("{}.", a.id))));
        }
    }
}
