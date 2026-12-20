//! T-VF-803: the Auditor starts from the frozen bundle and the owner's rule text only.
//!
//! Every value here is invented. The Builder session below stands in for whatever the Builder
//! keeps (notes, prompt history); the test proves none of it reaches the Auditor.

use reeve_receipts::{Ledger, MemoryStore, PiiScanner};
use reeve_verify::{audit_of, bundle_hash, AuditorContext, BootError};
use serde_json::{json, Value};

const RULES: &str = "Send reminders on the 1st. Never promise a discount.";
const BUILDER_NOTE: &str =
    "BUILDER-SESSION-MARKER-7731 I chose this wording because the owner seemed upset";

/// Everything the Builder holds while it works.
struct BuilderSession {
    notes: String,
    prompt_history: Vec<String>,
    output: Value,
}

fn session() -> BuilderSession {
    BuilderSession {
        notes: BUILDER_NOTE.into(),
        prompt_history: vec![
            format!("system: {BUILDER_NOTE}"),
            "user: draft the notice".into(),
        ],
        output: json!({"steps": [{"name": "Send notice", "text": "Halo, sewa jatuh tempo."}]}),
    }
}

fn boot(b: &Value) -> Result<AuditorContext, BootError> {
    AuditorContext::boot(b, &bundle_hash(b).unwrap(), RULES)
}

#[test]
fn the_auditor_inputs_hold_only_the_bundle_and_the_rules() {
    let s = session();
    let ctx = boot(&s.output).expect("boots");
    let inputs = ctx.inputs();
    assert_eq!(inputs.as_object().unwrap().len(), 2);
    assert_eq!(inputs["bundle"], s.output);
    assert_eq!(inputs["owner_rules"], RULES);
    let text = inputs.to_string();
    assert!(!text.contains("BUILDER-SESSION-MARKER-7731"));
    assert!(
        !s.notes.is_empty() && !s.prompt_history.is_empty(),
        "the session had state to leak"
    );
}

#[test]
fn changing_the_builder_session_afterwards_changes_nothing() {
    let mut s = session();
    let ctx = boot(&s.output).unwrap();
    let before = ctx.inputs();
    s.notes.push_str(" and more notes");
    s.prompt_history.push("system: new idea".into());
    s.output["steps"][0]["text"] = json!("Changed after freezing");
    assert_eq!(ctx.inputs(), before, "the context holds its own copy");
}

#[test]
fn two_auditors_from_the_same_inputs_are_the_same() {
    let s = session();
    assert_eq!(boot(&s.output).unwrap(), boot(&s.output).unwrap());
}

#[test]
fn builder_only_fields_refuse_to_boot_at_any_depth() {
    for key in [
        "builder_notes",
        "reasoning",
        "Chain-Of-Thought",
        "scratchpad",
        "systemPrompt",
        "prompt",
    ] {
        let mut top = session().output;
        top[key] = json!(BUILDER_NOTE);
        let mut deep = session().output;
        deep["steps"][0][key] = json!(BUILDER_NOTE);
        for b in [top, deep] {
            let hash = bundle_hash(&b).unwrap();
            let err = AuditorContext::boot(&b, &hash, RULES).unwrap_err();
            assert!(matches!(err, BootError::BuilderField(_)), "{key}: {err}");
        }
    }
}

#[test]
fn a_bundle_changed_after_freezing_refuses_to_boot() {
    let mut b = session().output;
    let frozen = bundle_hash(&b).unwrap();
    b["steps"][0]["text"] = json!("Halo, sewa Rp1 saja.");
    assert_eq!(
        AuditorContext::boot(&b, &frozen, RULES).unwrap_err(),
        BootError::NotFrozen
    );
    assert_eq!(
        AuditorContext::boot(&b, "not-a-hash", RULES).unwrap_err(),
        BootError::NotFrozen
    );
}

#[test]
fn empty_rule_text_refuses_to_boot() {
    let b = session().output;
    let hash = bundle_hash(&b).unwrap();
    for rules in ["", "   \n"] {
        assert_eq!(
            AuditorContext::boot(&b, &hash, rules).unwrap_err(),
            BootError::NoRules
        );
    }
}

#[test]
fn the_verdict_is_recorded_for_the_frozen_version() {
    let b = session().output;
    let ctx = boot(&b).unwrap();
    let mut l = Ledger::open(MemoryStore::default()).unwrap();
    let entry = ctx
        .record(
            &mut l,
            &PiiScanner::new(["Ani Contoh"]),
            "2026-12-01T09:00:00.000Z",
            "run-1",
            true,
            92,
        )
        .unwrap();
    assert_eq!(audit_of(&entry), Some((ctx.version_hash(), true, Some(92))));
    assert_eq!(ctx.version_hash(), bundle_hash(&b).unwrap());
}
