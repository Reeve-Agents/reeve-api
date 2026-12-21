//! Tool pinning in the version manifest (T-CN-803, BR-028).
//!
//! When the owner approves a version, every tool it may call is pinned: the id, the mode, the scope,
//! a hash of the description and a hash of the input schema. Before a call, the live tool list is
//! compared with the pins. A changed description, schema, mode or scope, a missing tool, a duplicate
//! tool or a tool nobody pinned is refused, and the refusal leaves a `refused_tool_drift` receipt.
//! Only hashes are stored, so the manifest carries no private text.

use crate::mock_registry::{Mode, ToolSpec};
use reeve_receipts::body::{Body, OperationBody, OperationEvent};
use reeve_receipts::{canonical_json, sha256_hex};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The reason code written into the refusal receipt.
pub const REFUSED_TOOL_DRIFT: &str = "refused_tool_drift";

/// What is pinned for one tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pin {
    pub id: String,
    pub mode: Mode,
    pub scope: String,
    /// SHA-256 of the description text.
    pub description_hash: String,
    /// SHA-256 of the canonical JSON of the input schema.
    pub schema_hash: String,
}

/// The pinned tool list of one version, sorted by tool id so the same tools always give the same bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub pins: Vec<Pin>,
}

/// Why a tool list could not be pinned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PinError {
    /// Two tools share one id.
    Duplicate(String),
    /// The input schema cannot be written in canonical form (for example a fractional number).
    Schema(String),
}

fn pin_of(t: &ToolSpec) -> Result<Pin, PinError> {
    let schema = canonical_json(&t.input_schema).map_err(|_| PinError::Schema(t.id.clone()))?;
    Ok(Pin {
        id: t.id.clone(),
        mode: t.mode,
        scope: t.scope.clone(),
        description_hash: sha256_hex(t.description.as_bytes()),
        schema_hash: sha256_hex(schema.as_bytes()),
    })
}

/// Pin a tool list for a version manifest.
pub fn pin_tools(tools: &[ToolSpec]) -> Result<Manifest, PinError> {
    let mut by_id = BTreeMap::new();
    for t in tools {
        if by_id.insert(t.id.clone(), pin_of(t)?).is_some() {
            return Err(PinError::Duplicate(t.id.clone()));
        }
    }
    Ok(Manifest {
        pins: by_id.into_values().collect(),
    })
}

impl Manifest {
    /// The app names behind the pins: the part of each tool id before the first dot. A workflow
    /// step may only name one of these (see `Graph::validate_with_connectors`, T-CN-927).
    pub fn apps(&self) -> BTreeSet<String> {
        self.pins
            .iter()
            .map(|p| p.id.split('.').next().unwrap_or_default().to_string())
            .collect()
    }

    /// SHA-256 over the pins, used as the receipt hash of a refusal.
    pub fn hash(&self) -> String {
        let value = serde_json::to_value(self).expect("pins always serialise");
        sha256_hex(
            canonical_json(&value)
                .expect("pins hold only strings")
                .as_bytes(),
        )
    }
}

/// One way the live tool list differs from the pins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Drift {
    /// Pinned, but not offered any more.
    Missing(String),
    /// Offered twice.
    Duplicate(String),
    /// Offered, but never pinned.
    Unpinned(String),
    Description(String),
    Schema(String),
    Mode(String),
    Scope(String),
}

impl Drift {
    pub fn tool_id(&self) -> &str {
        match self {
            Drift::Missing(i)
            | Drift::Duplicate(i)
            | Drift::Unpinned(i)
            | Drift::Description(i)
            | Drift::Schema(i)
            | Drift::Mode(i)
            | Drift::Scope(i) => i,
        }
    }

    /// Short code for the receipt. Never free text.
    pub fn code(&self) -> &'static str {
        match self {
            Drift::Missing(_) => "missing",
            Drift::Duplicate(_) => "duplicate",
            Drift::Unpinned(_) => "unpinned",
            Drift::Description(_) => "description_changed",
            Drift::Schema(_) => "schema_changed",
            Drift::Mode(_) => "mode_changed",
            Drift::Scope(_) => "scope_changed",
        }
    }
}

/// Compare the live tool list with the pins. An empty result means nothing drifted. A schema that
/// cannot be hashed counts as drift (fails closed).
pub fn check_tools(manifest: &Manifest, live: &[ToolSpec]) -> Vec<Drift> {
    let mut found = Vec::new();
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    for t in live {
        *seen.entry(t.id.as_str()).or_default() += 1;
    }
    for (id, n) in &seen {
        if *n > 1 {
            found.push(Drift::Duplicate((*id).to_string()));
        }
    }
    for t in live {
        if seen[t.id.as_str()] > 1 {
            continue;
        }
        let Some(pin) = manifest.pins.iter().find(|p| p.id == t.id) else {
            found.push(Drift::Unpinned(t.id.clone()));
            continue;
        };
        match pin_of(t) {
            Err(_) => found.push(Drift::Schema(t.id.clone())),
            Ok(now) => {
                if now.description_hash != pin.description_hash {
                    found.push(Drift::Description(t.id.clone()));
                }
                if now.schema_hash != pin.schema_hash {
                    found.push(Drift::Schema(t.id.clone()));
                }
                if now.mode != pin.mode {
                    found.push(Drift::Mode(t.id.clone()));
                }
                if now.scope != pin.scope {
                    found.push(Drift::Scope(t.id.clone()));
                }
            }
        }
    }
    for p in &manifest.pins {
        if !seen.contains_key(p.id.as_str()) {
            found.push(Drift::Missing(p.id.clone()));
        }
    }
    found
}

/// The receipt for a refused call: a `Blocked` operation on the mock connector rail. `at` and
/// `operation_id` come from the caller (no clock here). The `ref` holds `refused_tool_drift`, the
/// tool id and the short drift code.
pub fn refusal_body(drift: &Drift, manifest: &Manifest, at: &str, operation_id: &str) -> Body {
    Body::Operation(OperationBody {
        recipe_version_hash: None,
        at: at.to_string(),
        operation_id: operation_id.to_string(),
        rail: "mock_connector".to_string(),
        event: OperationEvent::Blocked,
        tenant: None,
        amount: None,
        r#ref: Some(format!(
            "{REFUSED_TOOL_DRIFT}:{}:{}",
            drift.tool_id(),
            drift.code()
        )),
        channel: None,
        receipt_hash: manifest.hash(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock_registry::{approved_tools, READ_TOOL, WRITE_TOOL};
    use serde_json::json;

    fn pinned() -> Manifest {
        pin_tools(&approved_tools()).unwrap()
    }

    fn drift_with(edit: impl Fn(&mut Vec<ToolSpec>)) -> Vec<Drift> {
        let mut live = approved_tools();
        edit(&mut live);
        check_tools(&pinned(), &live)
    }

    #[test]
    fn an_unchanged_list_does_not_drift() {
        assert!(check_tools(&pinned(), &approved_tools()).is_empty());
    }

    #[test]
    fn the_manifest_is_the_same_bytes_every_time() {
        let mut reversed = approved_tools();
        reversed.reverse();
        assert_eq!(pin_tools(&reversed).unwrap(), pinned());
        assert_eq!(pinned().hash(), pinned().hash());
    }

    #[test]
    fn changing_one_schema_field_is_refused_as_tool_drift() {
        let d = drift_with(|l| l[1].input_schema["properties"]["text"]["maxLength"] = json!(6000));
        assert_eq!(d, vec![Drift::Schema(WRITE_TOOL.into())]);
        let body = refusal_body(&d[0], &pinned(), "2027-01-01T08:00:00+07:00", "op-1");
        match body {
            Body::Operation(o) => {
                assert_eq!(o.event, OperationEvent::Blocked);
                assert_eq!(
                    o.r#ref.unwrap(),
                    "refused_tool_drift:mock_chat.send_reminder:schema_changed"
                );
            }
            other => panic!("expected an operation receipt, got {other:?}"),
        }
    }

    #[test]
    fn planted_pin_defects_are_all_caught() {
        type Edit = Box<dyn Fn(&mut Vec<ToolSpec>)>;
        let cases: Vec<(&str, Edit, Drift)> = vec![
            (
                "description edited",
                Box::new(|l| l[0].description.push_str(" Also deletes.")),
                Drift::Description(READ_TOOL.into()),
            ),
            (
                "description case",
                Box::new(|l| l[0].description = l[0].description.to_uppercase()),
                Drift::Description(READ_TOOL.into()),
            ),
            (
                "schema field added",
                Box::new(|l| l[1].input_schema["properties"]["bcc"] = json!({"type": "string"})),
                Drift::Schema(WRITE_TOOL.into()),
            ),
            (
                "schema field removed",
                Box::new(|l| {
                    l[1].input_schema["required"] = json!(["to_alias", "text"]);
                }),
                Drift::Schema(WRITE_TOOL.into()),
            ),
            (
                "extra properties allowed",
                Box::new(|l| l[0].input_schema["additionalProperties"] = json!(true)),
                Drift::Schema(READ_TOOL.into()),
            ),
            (
                "type widened",
                Box::new(|l| {
                    l[0].input_schema["properties"]["as_of"]["type"] = json!("string|null")
                }),
                Drift::Schema(READ_TOOL.into()),
            ),
            (
                "read became write",
                Box::new(|l| l[0].mode = Mode::Write),
                Drift::Mode(READ_TOOL.into()),
            ),
            (
                "write became read",
                Box::new(|l| l[1].mode = Mode::Read),
                Drift::Mode(WRITE_TOOL.into()),
            ),
            (
                "scope widened",
                Box::new(|l| l[1].scope = "mock_chat:*".into()),
                Drift::Scope(WRITE_TOOL.into()),
            ),
            (
                "scope swapped",
                Box::new(|l| l[0].scope = "mock_records:write".into()),
                Drift::Scope(READ_TOOL.into()),
            ),
            (
                "tool missing",
                Box::new(|l| {
                    l.remove(0);
                }),
                Drift::Missing(READ_TOOL.into()),
            ),
            (
                "tool duplicated",
                Box::new(|l| {
                    let t = l[1].clone();
                    l.push(t);
                }),
                Drift::Duplicate(WRITE_TOOL.into()),
            ),
            (
                "tool added",
                Box::new(|l| {
                    let mut t = l[0].clone();
                    t.id = "mock_records.delete_all".into();
                    l.push(t);
                }),
                Drift::Unpinned("mock_records.delete_all".into()),
            ),
            (
                "tool renamed",
                Box::new(|l| l[0].id = "mock_records.list_all".into()),
                Drift::Unpinned("mock_records.list_all".into()),
            ),
            (
                "fractional number in schema",
                Box::new(|l| l[1].input_schema["properties"]["text"]["maxLength"] = json!(600.5)),
                Drift::Schema(WRITE_TOOL.into()),
            ),
        ];
        for (name, edit, expected) in cases {
            let d = drift_with(edit);
            assert!(
                d.contains(&expected),
                "{name}: expected {expected:?}, got {d:?}"
            );
        }
    }

    #[test]
    fn two_tools_with_one_id_cannot_be_pinned() {
        let mut l = approved_tools();
        l.push(l[0].clone());
        assert_eq!(pin_tools(&l), Err(PinError::Duplicate(READ_TOOL.into())));
    }

    #[test]
    fn the_manifest_keeps_hashes_not_text() {
        let json = serde_json::to_string(&pinned()).unwrap();
        for t in approved_tools() {
            assert!(!json.contains(&t.description));
        }
    }
}
