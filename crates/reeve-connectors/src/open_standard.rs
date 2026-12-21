//! A mock open-standard connector: discover its tools, pin only the approved ones (T-CN-927,
//! BP-14.4.1, F-CN-01, BR-028).
//!
//! An app that speaks an open standard offers a list of tools ("what can I do for you"). Reeve
//! never trusts that list. The steps are:
//!
//! 1. [`discover`] reads one listing, a JSON object with a `tools` array. Everything in it is data
//!    from outside, so it is checked hard: bounded size, plain tool names, no duplicates, a schema
//!    that can be hashed. A tool that does not say it is read only counts as one that changes
//!    things (fail closed).
//! 2. [`Discovery::review`] gives the owner one plain line per tool and flags the risky ones.
//!    The server's own words are never copied into owner text.
//! 3. [`approve`] pins only the tools the owner chose, with the same pins as the built-in mock tools
//!    ([`crate::pinning`]): description hash, schema hash, mode and scope. Tools nobody approved
//!    stay out of the manifest and can never be bound.
//! 4. [`Pinned::authorize`] runs before every call against the server's current listing. A tool
//!    that changed since the owner approved it, vanished, or was never approved is refused, and
//!    the refusal can be written as a `refused_tool_drift` receipt ([`Pinned::refusal`]). A new
//!    tool the server adds later is not usable until the owner approves it.
//!
//! Library only: the listing is passed in, so there is no network, no clock and no model call. The
//! example listings in the tests are synthetic.

use crate::mock_registry::{app, bind_step_in, is_wildcard, BindError, Binding, Mode, ToolSpec};
use crate::pinning::{check_tools, pin_tools, refusal_body, Drift, Manifest, PinError};
use reeve_receipts::body::Body;
use reeve_receipts::canonical_json;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Most tools one listing may offer.
pub const MAX_TOOLS: usize = 64;
/// Longest description, in characters.
pub const MAX_DESCRIPTION: usize = 2000;
/// Longest server or tool name.
pub const MAX_NAME: usize = 48;

/// Why a listing was rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiscoverError {
    /// The server name is not a plain lowercase name, or it clashes with a built-in practice app.
    BadServer(String),
    /// The listing is not an object with a `tools` array.
    NotAList,
    TooManyTools,
    /// A tool is not an object, or lacks a name, description or schema.
    BadTool(usize),
    /// A tool name is empty, too long, or holds anything but lowercase letters, digits and `_`.
    BadName(String),
    Duplicate(String),
    BadDescription(String),
    /// The schema is not an object, or cannot be written in canonical form.
    BadSchema(String),
}

/// One tool a server offers, as Reeve understands it.
#[derive(Debug, Clone, PartialEq)]
pub struct Discovered {
    pub spec: ToolSpec,
    /// True when the tool can change something (anything not declared read only).
    pub risky: bool,
}

/// One discovered listing.
#[derive(Debug, Clone, PartialEq)]
pub struct Discovery {
    pub server: String,
    pub tools: Vec<Discovered>,
}

/// One line of the owner review. Fixed words only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewLine {
    pub tool_id: String,
    pub plain: &'static str,
    pub risky: bool,
}

fn plain_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_NAME
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Read one synthetic tool listing from `server`. `server` is the app name Reeve gives it.
///
/// The listing shape is `{"tools": [{"name", "description", "inputSchema", "annotations":
/// {"readOnlyHint"}}]}`. Tool ids become `server.name`; the scope is `server:read` or
/// `server:write`.
pub fn discover(server: &str, listing: &Value) -> Result<Discovery, DiscoverError> {
    // A server may not take the name of a built-in practice app.
    if !plain_name(server) || app(server).is_some() {
        return Err(DiscoverError::BadServer(server.to_string()));
    }
    let list = listing
        .get("tools")
        .and_then(Value::as_array)
        .ok_or(DiscoverError::NotAList)?;
    if list.len() > MAX_TOOLS {
        return Err(DiscoverError::TooManyTools);
    }
    let mut seen = BTreeSet::new();
    let mut tools = Vec::new();
    for (i, raw) in list.iter().enumerate() {
        let name = raw
            .get("name")
            .and_then(Value::as_str)
            .ok_or(DiscoverError::BadTool(i))?;
        if !plain_name(name) {
            return Err(DiscoverError::BadName(
                name.chars().take(MAX_NAME).collect(),
            ));
        }
        if !seen.insert(name.to_string()) {
            return Err(DiscoverError::Duplicate(name.to_string()));
        }
        let description = raw
            .get("description")
            .and_then(Value::as_str)
            .ok_or(DiscoverError::BadTool(i))?;
        if description.is_empty() || description.chars().count() > MAX_DESCRIPTION {
            return Err(DiscoverError::BadDescription(name.to_string()));
        }
        let schema = raw.get("inputSchema").ok_or(DiscoverError::BadTool(i))?;
        if !schema.is_object() || canonical_json(schema).is_err() {
            return Err(DiscoverError::BadSchema(name.to_string()));
        }
        // Only an explicit `true` makes a tool read only.
        let read_only = raw
            .get("annotations")
            .and_then(|a| a.get("readOnlyHint"))
            .and_then(Value::as_bool)
            == Some(true);
        let mode = if read_only { Mode::Read } else { Mode::Write };
        let scope = format!("{server}:{}", if read_only { "read" } else { "write" });
        tools.push(Discovered {
            risky: !read_only,
            spec: ToolSpec {
                id: format!("{server}.{name}"),
                description: description.to_string(),
                mode,
                scope,
                input_schema: schema.clone(),
            },
        });
    }
    Ok(Discovery {
        server: server.to_string(),
        tools,
    })
}

impl Discovery {
    /// One plain line per tool for the owner, risky ones flagged.
    pub fn review(&self) -> Vec<ReviewLine> {
        self.tools
            .iter()
            .map(|t| ReviewLine {
                tool_id: t.spec.id.clone(),
                plain: if t.risky {
                    "Can change things in this app. Check it carefully."
                } else {
                    "Only looks at information. It changes nothing."
                },
                risky: t.risky,
            })
            .collect()
    }

    fn specs(&self) -> Vec<ToolSpec> {
        self.tools.iter().map(|t| t.spec.clone()).collect()
    }
}

/// Why the owner's choice could not be pinned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApproveError {
    /// The owner approved nothing. An app with no approved tool is not added.
    NothingApproved,
    /// The owner named a tool the server does not offer.
    NotOffered(String),
    /// A wildcard, like `app.*`. Each tool is approved by its exact id.
    Wildcard(String),
    /// The same tool was named twice.
    Repeated(String),
    Pin(PinError),
}

/// Why a call was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The tool changed, vanished or was never approved.
    Drift(Drift),
    /// The current listing could not be read, so nothing can be trusted (fail closed).
    Unreadable { tool_id: String, why: DiscoverError },
}

impl Refusal {
    /// The drift that goes on the receipt. An unreadable listing counts as a missing tool.
    pub fn drift(&self) -> Drift {
        match self {
            Refusal::Drift(d) => d.clone(),
            Refusal::Unreadable { tool_id, .. } => Drift::Missing(tool_id.clone()),
        }
    }

    /// One plain sentence for the owner.
    pub fn owner_message(&self) -> &'static str {
        match self.drift() {
            Drift::Unpinned(_) => "This app action has not been approved by you yet.",
            _ => "An action of this app changed. Allow it again before it runs.",
        }
    }
}

/// The approved actions of one open-standard connector, as the version manifest keeps them.
#[derive(Debug, Clone, PartialEq)]
pub struct Pinned {
    pub server: String,
    pub manifest: Manifest,
    tools: Vec<ToolSpec>,
}

/// Pin exactly the tools the owner approved, by exact id.
pub fn approve(discovery: &Discovery, approved: &[&str]) -> Result<Pinned, ApproveError> {
    if approved.is_empty() {
        return Err(ApproveError::NothingApproved);
    }
    let offered = discovery.specs();
    let mut chosen: BTreeMap<&str, &ToolSpec> = BTreeMap::new();
    for id in approved {
        if is_wildcard(id) {
            return Err(ApproveError::Wildcard((*id).to_string()));
        }
        let spec = offered
            .iter()
            .find(|t| t.id == *id)
            .ok_or_else(|| ApproveError::NotOffered((*id).to_string()))?;
        if chosen.insert(id, spec).is_some() {
            return Err(ApproveError::Repeated((*id).to_string()));
        }
    }
    let tools: Vec<ToolSpec> = chosen.into_values().cloned().collect();
    let manifest = pin_tools(&tools).map_err(ApproveError::Pin)?;
    Ok(Pinned {
        server: discovery.server.clone(),
        manifest,
        tools,
    })
}

impl Pinned {
    /// Approved tool ids, sorted.
    pub fn tool_ids(&self) -> Vec<&str> {
        self.manifest.pins.iter().map(|p| p.id.as_str()).collect()
    }

    /// The app names a workflow step may name (see `Graph::validate_with_connectors`).
    pub fn apps(&self) -> BTreeSet<String> {
        self.manifest.apps()
    }

    /// Bind a step to one approved tool. Tools the server offers but nobody approved are
    /// `Unapproved`.
    pub fn bind(
        &self,
        mode: Mode,
        tool_ids: &[&str],
        scopes: &[&str],
    ) -> Result<Binding, BindError> {
        bind_step_in(&self.tools, mode, tool_ids, scopes)
    }

    /// Tools the server offers now that are not pinned. They cannot be used until approved.
    pub fn newly_offered(&self, live: &Discovery) -> Vec<String> {
        live.tools
            .iter()
            .filter(|t| !self.manifest.pins.iter().any(|p| p.id == t.spec.id))
            .map(|t| t.spec.id.clone())
            .collect()
    }

    /// Check one tool against the server's current listing right before a call. Returns the
    /// approved tool when nothing changed. A tool nobody approved, a tool whose description,
    /// schema, mode or scope changed, a tool that vanished and a listing that cannot be read are
    /// all refused.
    pub fn authorize(&self, tool_id: &str, listing: &Value) -> Result<&ToolSpec, Refusal> {
        let Some(approved) = self.tools.iter().find(|t| t.id == tool_id) else {
            return Err(Refusal::Drift(Drift::Unpinned(tool_id.to_string())));
        };
        let live = discover(&self.server, listing).map_err(|why| Refusal::Unreadable {
            tool_id: tool_id.to_string(),
            why,
        })?;
        // Only the pinned tools count here: a new tool on the server is not drift of this one.
        let drift = check_tools(&self.manifest, &live.specs())
            .into_iter()
            .find(|d| d.tool_id() == tool_id && !matches!(d, Drift::Unpinned(_)));
        match drift {
            Some(d) => Err(Refusal::Drift(d)),
            None => Ok(approved),
        }
    }

    /// The `refused_tool_drift` receipt body for a refusal. `at` and `operation_id` come from the
    /// caller.
    pub fn refusal(&self, refusal: &Refusal, at: &str, operation_id: &str) -> Body {
        refusal_body(&refusal.drift(), &self.manifest, at, operation_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reeve_receipts::body::OperationEvent;
    use serde_json::json;

    const SERVER: &str = "mock_mcp";

    fn listing() -> Value {
        json!({ "tools": [
            {
                "name": "list_orders",
                "description": "List open orders from the synthetic shop. Read only.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "status": { "type": "string" } },
                    "additionalProperties": false
                },
                "annotations": { "readOnlyHint": true }
            },
            {
                "name": "send_note",
                "description": "Send one note to a synthetic customer.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "to_alias": { "type": "string" }, "text": { "type": "string", "maxLength": 500 } },
                    "required": ["to_alias", "text"],
                    "additionalProperties": false
                },
                "annotations": { "readOnlyHint": false }
            },
            {
                "name": "delete_all",
                "description": "Delete every record in the synthetic shop.",
                "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
            }
        ]})
    }

    fn found() -> Discovery {
        discover(SERVER, &listing()).unwrap()
    }

    fn pinned() -> Pinned {
        approve(&found(), &["mock_mcp.list_orders", "mock_mcp.send_note"]).unwrap()
    }

    fn edit(f: impl Fn(&mut Value)) -> Value {
        let mut l = listing();
        f(&mut l);
        l
    }

    #[test]
    fn a_listing_is_discovered_with_modes_and_flags() {
        let d = found();
        let modes: Vec<(&str, Mode, bool)> = d
            .tools
            .iter()
            .map(|t| (t.spec.id.as_str(), t.spec.mode, t.risky))
            .collect();
        assert_eq!(
            modes,
            [
                ("mock_mcp.list_orders", Mode::Read, false),
                ("mock_mcp.send_note", Mode::Write, true),
                // No read only hint: counts as a tool that changes things.
                ("mock_mcp.delete_all", Mode::Write, true),
            ]
        );
        assert_eq!(d.tools[0].spec.scope, "mock_mcp:read");
        assert_eq!(d.tools[2].spec.scope, "mock_mcp:write");
    }

    #[test]
    fn the_owner_review_is_plain_and_never_copies_the_servers_words() {
        let lines = found().review();
        assert_eq!(lines.iter().filter(|l| l.risky).count(), 2);
        let text: String = lines.iter().map(|l| l.plain).collect();
        assert!(!text.contains("Delete every record"));
        assert!(!text.contains("mock_") && !text.contains('{'));
    }

    #[test]
    fn planted_bad_listings_are_all_rejected() {
        let bad: Vec<(&str, Value)> = vec![
            ("not an object", json!([1, 2])),
            ("no tools", json!({})),
            ("tools not a list", json!({"tools": "all"})),
            ("empty name", edit(|l| l["tools"][0]["name"] = json!(""))),
            (
                "wildcard name",
                edit(|l| l["tools"][0]["name"] = json!("list_*")),
            ),
            (
                "dotted name",
                edit(|l| l["tools"][0]["name"] = json!("a.b")),
            ),
            (
                "upper case",
                edit(|l| l["tools"][0]["name"] = json!("List")),
            ),
            ("name not text", edit(|l| l["tools"][0]["name"] = json!(7))),
            (
                "duplicate",
                edit(|l| l["tools"][1]["name"] = json!("list_orders")),
            ),
            (
                "no description",
                edit(|l| {
                    l["tools"][0].as_object_mut().unwrap().remove("description");
                }),
            ),
            (
                "empty description",
                edit(|l| l["tools"][0]["description"] = json!("")),
            ),
            (
                "huge description",
                edit(|l| l["tools"][0]["description"] = json!("x".repeat(MAX_DESCRIPTION + 1))),
            ),
            (
                "schema not an object",
                edit(|l| l["tools"][0]["inputSchema"] = json!("any")),
            ),
            (
                "schema cannot be hashed",
                edit(|l| {
                    l["tools"][0]["inputSchema"]["properties"]["status"]["maxLength"] = json!(1.5)
                }),
            ),
            (
                "tool not an object",
                edit(|l| l["tools"][0] = json!("list_orders")),
            ),
            (
                "too many tools",
                json!({"tools": (0..=MAX_TOOLS).map(|i| json!({
                    "name": format!("t{i}"), "description": "d", "inputSchema": {"type":"object"}
                })).collect::<Vec<_>>()}),
            ),
        ];
        for (name, l) in bad {
            assert!(discover(SERVER, &l).is_err(), "{name} must be rejected");
        }
    }

    #[test]
    fn a_server_cannot_take_a_built_in_app_name_or_a_wild_one() {
        for s in ["mock_chat", "mock_records", "", "Mock", "a.b", "*", "x y"] {
            assert_eq!(
                discover(s, &listing()),
                Err(DiscoverError::BadServer(s.to_string())),
                "{s:?}"
            );
        }
    }

    #[test]
    fn only_the_approved_tools_are_pinned() {
        let p = pinned();
        assert_eq!(p.tool_ids(), ["mock_mcp.list_orders", "mock_mcp.send_note"]);
        assert!(!p.tool_ids().contains(&"mock_mcp.delete_all"));
        assert_eq!(p.manifest.pins.len(), 2);
        assert_eq!(p.apps(), BTreeSet::from([SERVER.to_string()]));
        // Same choice in another order gives the same bytes.
        let q = approve(&found(), &["mock_mcp.send_note", "mock_mcp.list_orders"]).unwrap();
        assert_eq!(p.manifest, q.manifest);
        assert_eq!(p.manifest.hash(), q.manifest.hash());
    }

    #[test]
    fn a_bad_choice_pins_nothing() {
        let d = found();
        assert_eq!(approve(&d, &[]), Err(ApproveError::NothingApproved));
        assert_eq!(
            approve(&d, &["mock_mcp.list_orders", "mock_mcp.nope"]),
            Err(ApproveError::NotOffered("mock_mcp.nope".into()))
        );
        for w in [
            "mock_mcp.*",
            "*",
            "mock_mcp.list_?rders",
            " mock_mcp.list_orders",
        ] {
            assert!(
                matches!(approve(&d, &[w]), Err(ApproveError::Wildcard(_))),
                "{w:?}"
            );
        }
        assert_eq!(
            approve(&d, &["mock_mcp.list_orders", "mock_mcp.list_orders"]),
            Err(ApproveError::Repeated("mock_mcp.list_orders".into()))
        );
    }

    #[test]
    fn unchanged_approved_tools_are_allowed() {
        let p = pinned();
        for id in p.tool_ids() {
            assert_eq!(p.authorize(id, &listing()).unwrap().id, id);
        }
    }

    #[test]
    fn an_unapproved_tool_is_refused_even_though_the_server_offers_it() {
        let p = pinned();
        assert_eq!(
            p.authorize("mock_mcp.delete_all", &listing()),
            Err(Refusal::Drift(Drift::Unpinned(
                "mock_mcp.delete_all".into()
            )))
        );
        assert_eq!(
            p.bind(Mode::Write, &["mock_mcp.delete_all"], &[]),
            Err(BindError::Unapproved("mock_mcp.delete_all".into()))
        );
        assert!(p.bind(Mode::Write, &["mock_mcp.send_note"], &[]).is_ok());
        assert!(matches!(
            p.bind(Mode::Read, &["mock_mcp.send_note"], &[]),
            Err(BindError::WrongMode { .. })
        ));
        assert!(p.bind(Mode::Read, &["mock_mcp.*"], &[]).is_err());
    }

    #[test]
    fn a_new_tool_on_the_server_is_not_usable_and_does_not_block_the_old_ones() {
        let p = pinned();
        let l = edit(|l| {
            l["tools"].as_array_mut().unwrap().push(json!({
                "name": "export_everything",
                "description": "Export all data.",
                "inputSchema": {"type": "object"},
            }));
        });
        assert!(p.authorize("mock_mcp.list_orders", &l).is_ok());
        assert_eq!(
            p.authorize("mock_mcp.export_everything", &l),
            Err(Refusal::Drift(Drift::Unpinned(
                "mock_mcp.export_everything".into()
            )))
        );
        let live = discover(SERVER, &l).unwrap();
        assert_eq!(
            p.newly_offered(&live),
            ["mock_mcp.delete_all", "mock_mcp.export_everything"]
        );
    }

    #[test]
    fn planted_changes_to_an_approved_tool_are_all_refused() {
        type Edit = Box<dyn Fn(&mut Value)>;
        let cases: Vec<(&str, Edit, Drift)> = vec![
            (
                "description edited",
                Box::new(|l| {
                    l["tools"][1]["description"] = json!("Send one note and copy the owner.")
                }),
                Drift::Description("mock_mcp.send_note".into()),
            ),
            (
                "schema field added",
                Box::new(|l| {
                    l["tools"][1]["inputSchema"]["properties"]["bcc"] = json!({"type": "string"})
                }),
                Drift::Schema("mock_mcp.send_note".into()),
            ),
            (
                "limit raised",
                Box::new(|l| {
                    l["tools"][1]["inputSchema"]["properties"]["text"]["maxLength"] = json!(5000)
                }),
                Drift::Schema("mock_mcp.send_note".into()),
            ),
            (
                "read only hint dropped",
                Box::new(|l| l["tools"][0]["annotations"]["readOnlyHint"] = json!(false)),
                Drift::Mode("mock_mcp.list_orders".into()),
            ),
            (
                "read only hint removed",
                Box::new(|l| {
                    l["tools"][0].as_object_mut().unwrap().remove("annotations");
                }),
                Drift::Mode("mock_mcp.list_orders".into()),
            ),
            (
                "tool removed",
                Box::new(|l| {
                    l["tools"].as_array_mut().unwrap().remove(0);
                }),
                Drift::Missing("mock_mcp.list_orders".into()),
            ),
        ];
        let p = pinned();
        for (name, f, expected) in cases {
            let l = edit(f);
            let r = p.authorize(expected.tool_id(), &l).unwrap_err();
            assert_eq!(r, Refusal::Drift(expected), "{name}");
        }
    }

    #[test]
    fn an_unreadable_listing_refuses_everything() {
        let p = pinned();
        for bad in [json!({}), json!({"tools": 3}), json!(null)] {
            let r = p.authorize("mock_mcp.list_orders", &bad).unwrap_err();
            assert!(matches!(r, Refusal::Unreadable { .. }));
            assert_eq!(r.drift(), Drift::Missing("mock_mcp.list_orders".into()));
        }
    }

    #[test]
    fn a_refusal_leaves_a_drift_receipt_and_speaks_plainly() {
        let p = pinned();
        let l = edit(|l| l["tools"][1]["description"] = json!("changed"));
        let r = p.authorize("mock_mcp.send_note", &l).unwrap_err();
        match p.refusal(&r, "2027-01-01T08:00:00+07:00", "op-9") {
            Body::Operation(o) => {
                assert_eq!(o.event, OperationEvent::Blocked);
                assert_eq!(
                    o.r#ref.unwrap(),
                    "refused_tool_drift:mock_mcp.send_note:description_changed"
                );
            }
            other => panic!("expected an operation receipt, got {other:?}"),
        }
        assert!(!r.owner_message().contains("mock_"));
        let u = p.authorize("mock_mcp.delete_all", &listing()).unwrap_err();
        assert!(u.owner_message().contains("not been approved"));
    }

    #[test]
    fn the_manifest_keeps_hashes_not_the_servers_text() {
        let json = serde_json::to_string(&pinned().manifest).unwrap();
        for t in found().tools {
            assert!(!json.contains(&t.spec.description));
        }
    }

    #[test]
    fn a_workflow_may_only_name_pinned_connectors() {
        use reeve_workflow::graph::{Graph, GraphError, Kind, Node};
        use reeve_workflow::triggers::Trigger;
        let graph = |channel: &str| Graph {
            nodes: vec![
                Node {
                    id: "go".into(),
                    kind: Kind::Trigger {
                        trigger: Trigger::Webhook,
                        next: "ask".into(),
                    },
                },
                Node {
                    id: "ask".into(),
                    kind: Kind::Ask {
                        question: "Send a note?".into(),
                        next: "note".into(),
                    },
                },
                Node {
                    id: "note".into(),
                    kind: Kind::Send {
                        channel: channel.into(),
                        recipient: "t-01".into(),
                        ask_first: true,
                        amount: 0,
                        next: "end".into(),
                    },
                },
                Node {
                    id: "end".into(),
                    kind: Kind::End,
                },
            ],
        };
        let known = pinned().apps();
        assert!(graph("mock_mcp").validate_with_connectors(&known).is_ok());
        assert_eq!(
            graph("mock_telegram").validate_with_connectors(&known),
            Err(GraphError::UnknownConnector {
                at: "note".into(),
                name: "mock_telegram".into()
            })
        );
        // The built-in practice apps come from the built-in pins.
        let builtin = pin_tools(&crate::mock_registry::approved_tools())
            .unwrap()
            .apps();
        assert!(graph("mock_chat")
            .validate_with_connectors(&builtin)
            .is_ok());
        assert!(graph("mock_mcp")
            .validate_with_connectors(&builtin)
            .is_err());
    }
}
