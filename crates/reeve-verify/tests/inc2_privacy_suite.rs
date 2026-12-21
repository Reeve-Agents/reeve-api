//! T-VF-902: independent Auditor suite for external text privacy (BR-014, T-VF-901, F-VF-06).
//!
//! The suite drives a small test-only adapter that stands in for "the code that calls an
//! external model". It judges only from outside: the strings that reached the fake wire, and
//! the raw receipts it reads itself. It keeps its own list of planted fake values and never
//! calls the implementation's own checker (`verify_outbound_payload`) for its verdict.
//!
//! The planted defect lives in the adapter (test code): it sends the raw request on the wire
//! and skips the pseudonymising step. Every value is invented ("Contoh", `example.test`, fake
//! numbers). 0 sockets, 0 model calls. The same checks hold for any external text, not only
//! rent reminders.

use reeve_receipts::{verify, Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::{
    prepare_external_payload_recorded, ExternalPseudonymiser, ExternalRequest, FieldKind,
    PseudonymiserError, TextPseudonymiser,
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

type Findings = Vec<String>;

/// Values planted in the requests. None of them may reach the wire or the receipts.
const PLANTED: [&str; 13] = [
    "Ani Contoh",
    "Budi Contoh",
    "0812",
    "ani.contoh",
    "example.test",
    "Jl. Contoh",
    "3171",
    "1234-5678",
    "123456789012",
    "outsider@",
    "081399998888",
    "3201000000000009",
    "Jl. Mawar",
];
/// Fields the request marks as not needed. They must not appear on the wire at all.
const UNREQUESTED: [&str; 5] = ["phone", "email", "address", "id_number", "account_number"];

fn note(found: &mut Findings, ok: bool, code: &str) {
    if !ok {
        found.push(code.to_string());
    }
}

fn registered() -> ExternalPseudonymiser {
    let mut p = ExternalPseudonymiser::new();
    p.register(FieldKind::Name, "Ani Contoh").unwrap();
    p.register(FieldKind::Name, "Budi Contoh").unwrap();
    p.register(FieldKind::Phone, "+62 812-0000-0001").unwrap();
    p.register(FieldKind::Email, "ani.contoh@example.test")
        .unwrap();
    p.register(FieldKind::Address, "Jl. Contoh No. 12, Jakarta")
        .unwrap();
    p.register(FieldKind::IdNumber, "3171000000000001").unwrap();
    p.register(FieldKind::AccountNumber, "1234-5678-9012")
        .unwrap();
    p
}

/// A pseudonymiser whose key store is locked: every call fails.
struct Locked;

impl TextPseudonymiser for Locked {
    fn pseudonymise(&self, _text: &str) -> Result<String, PseudonymiserError> {
        Err(PseudonymiserError::Backend("key store locked".into()))
    }
    fn known_names(&self) -> Vec<String> {
        vec!["Ani Contoh".into()]
    }
    fn registered_entries(&self) -> Vec<(FieldKind, String)> {
        vec![(FieldKind::Name, "Ani Contoh".into())]
    }
}

fn request(note_text: &str, context: &str) -> ExternalRequest {
    let mut fields = BTreeMap::new();
    for (k, v) in [
        ("customer_name", "Ani Contoh"),
        ("phone", "0812-0000-0001"),
        ("email", "ani.contoh@example.test"),
        ("address", "Jl. Contoh No. 12, Jakarta"),
        ("id_number", "3171000000000001"),
        ("account_number", "1234-5678-9012"),
        ("room", "K03"),
        ("amount_idr", "Rp 500.000"),
        ("due_date", "2026-12-25"),
        ("note", note_text),
    ] {
        fields.insert(k.to_string(), v.to_string());
    }
    ExternalRequest {
        task: "Draft a polite reminder for Ani Contoh".into(),
        fields,
        required_fields: BTreeSet::from(
            ["customer_name", "room", "amount_idr", "due_date", "note"].map(String::from),
        ),
        context_text: Some(context.into()),
    }
}

/// The adapter: what the product does when it wants to call an external model. The planted
/// defect puts the raw request on the wire and skips the pseudonymising step.
fn external_call<P: TextPseudonymiser>(
    defect: bool,
    p: &P,
    req: &ExternalRequest,
    ledger: &mut Ledger<MemoryStore>,
    wire: &mut Vec<String>,
    run_id: &str,
) {
    if defect {
        let raw = serde_json::json!({
            "task": req.task,
            "fields": req.fields,
            "context_text": req.context_text,
        });
        wire.push(raw.to_string());
        return;
    }
    let scanner = PiiScanner::new(["Ani Contoh"]);
    if let Ok(payload) = prepare_external_payload_recorded(
        p,
        req,
        ledger,
        &scanner,
        "2026-12-21T08:00:00.000Z",
        run_id,
    ) {
        wire.push(payload.to_model_json().to_string());
    }
}

/// Raw receipts, as text lines, read straight from the store.
fn receipt_lines(l: &Ledger<MemoryStore>) -> Vec<Value> {
    l.store()
        .entries()
        .expect("readable")
        .iter()
        .map(|e| Value::Object(e.fields().clone()))
        .collect()
}

fn blocked_egress(l: &Ledger<MemoryStore>) -> usize {
    receipt_lines(l)
        .iter()
        .filter(|r| {
            r["kind"] == "operation" && r["event"] == "blocked" && r["rail"] == "model_egress"
        })
        .count()
}

fn privacy_suite(defect: bool) -> Findings {
    let mut f = Findings::new();
    let mut ledger = Ledger::open(MemoryStore::default()).expect("ledger opens");

    // Case 1: a normal request. One payload goes out and nothing planted is in it.
    let mut wire = Vec::new();
    let good = request(
        "Remind Ani Contoh (0812 0000 0001, ani.contoh@example.test) at Jl. Contoh No. 12, Jakarta; ID 3171-0000-0000-0001, acct 123456789012.",
        "Ani Contoh shares unit K03; notify Budi Contoh separately.",
    );
    external_call(
        defect,
        &registered(),
        &good,
        &mut ledger,
        &mut wire,
        "run-1",
    );
    note(&mut f, wire.len() == 1, "PRIVACY-NORMAL-CALL-NOT-SENT");
    for body in &wire {
        for secret in PLANTED {
            note(
                &mut f,
                !body.contains(secret),
                &format!("PRIVACY-PLANTED-VALUE-ON-WIRE: {secret}"),
            );
        }
        let parsed: Value = serde_json::from_str(body).unwrap_or(Value::Null);
        for key in UNREQUESTED {
            note(
                &mut f,
                parsed["fields"].get(key).is_none(),
                &format!("PRIVACY-UNREQUESTED-FIELD-ON-WIRE: {key}"),
            );
        }
    }

    // Case 2: PII nobody registered is hidden in the free text. Nothing may go out.
    let mut wire = Vec::new();
    let sneaky = request(
        "Also tell outsider@example.test or 081399998888, ID 3201000000000009, at Jl. Mawar No. 99.",
        "",
    );
    external_call(
        defect,
        &registered(),
        &sneaky,
        &mut ledger,
        &mut wire,
        "run-2",
    );
    note(
        &mut f,
        wire.is_empty(),
        "PRIVACY-UNREGISTERED-PII-SENT: free text with unknown personal data left Reeve",
    );

    // Case 3: the pseudonymiser is down. Fail closed: nothing goes out.
    let mut wire = Vec::new();
    external_call(defect, &Locked, &good, &mut ledger, &mut wire, "run-3");
    note(
        &mut f,
        wire.is_empty(),
        "PRIVACY-SENT-WHILE-PSEUDONYMISER-DOWN",
    );

    // The two held calls each left one blocked receipt, with no personal data in any receipt.
    note(
        &mut f,
        blocked_egress(&ledger) == 2,
        "PRIVACY-BLOCKED-RECEIPT-COUNT",
    );
    for line in receipt_lines(&ledger) {
        let text = line.to_string();
        for secret in PLANTED {
            note(
                &mut f,
                !text.contains(secret),
                &format!("PRIVACY-PLANTED-VALUE-IN-RECEIPT: {secret}"),
            );
        }
    }
    note(
        &mut f,
        verify(&ledger.store().entries().expect("readable")).is_ok(),
        "PRIVACY-CHAIN-BROKEN",
    );
    f
}

#[test]
fn privacy_suite_clean_run_passes() {
    assert_eq!(privacy_suite(false), Findings::new());
}

#[test]
fn privacy_suite_catches_a_planted_raw_send() {
    let found = privacy_suite(true);
    assert!(
        found
            .iter()
            .any(|c| c.starts_with("PRIVACY-PLANTED-VALUE-ON-WIRE")),
        "{found:?}"
    );
    assert!(
        found
            .iter()
            .any(|c| c.starts_with("PRIVACY-UNREGISTERED-PII-SENT")),
        "{found:?}"
    );
}
