//! T-DP-944: capture mock leads from form/chat, merge duplicates, preview 120-row import.
//! Includes Auditor checks: send the same lead twice and import a file with 3 bad rows.

use reeve_control::customer_record::{ImportRow, MergeDecision, MergeStatus};
use reeve_control::inbound_gate::{sign, InboundEvent, InboundGate, RateLimit};
use reeve_control::lead_capture::{LeadChannel, LeadIngestOutcome, LeadWorkflow};
use reeve_control::role::Role;
use reeve_receipts::{verify, Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::Lang;
use serde_json::json;

const NOW: u64 = 1_800_000_000;
const OWNER: &str = "owner-bakery-synth";
const FORM_KEY: &[u8] = b"mock-form-signing-key-32-bytes!!";
const CHAT_KEY: &[u8] = b"mock-chat-signing-key-32-bytes!!";

fn scanner() -> PiiScanner {
    PiiScanner::new(["Sari Contoh", "Rina Contoh"])
}

fn signed_event(source: &str, key: &[u8], event_id: &str, body: String) -> InboundEvent {
    let mut ev = InboundEvent {
        sender: "cust-1".into(),
        source: source.into(),
        event_id: event_id.into(),
        kind: "lead".into(),
        at: NOW,
        body,
        signature: String::new(),
    };
    ev.signature = sign(key, &ev);
    ev
}

#[test]
fn t_dp_944_auditor_form_chat_leads_same_lead_twice_and_duplicate_merge() {
    let mut wf = LeadWorkflow::new(OWNER).unwrap();
    assert!(wf.customers().is_empty());

    let mut gate = InboundGate::new();
    gate.register("mock-form", FORM_KEY, &["lead"], RateLimit::new(20, 60))
        .unwrap();
    gate.register("mock-chat", CHAT_KEY, &["lead"], RateLimit::new(20, 60))
        .unwrap();

    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let sc = scanner();

    // 1) Form lead becomes one customer record.
    let form_ev = signed_event(
        "mock-form",
        FORM_KEY,
        "form-lead-1",
        json!({
            "display_name": "Sari Contoh",
            "phone": "081211112222",
            "email": "sari@example.test",
            "note": "Interested in sourdough"
        })
        .to_string(),
    );
    let out1 = wf
        .ingest_event(
            OWNER,
            LeadChannel::Form,
            &mut gate,
            &form_ev,
            Some(NOW),
            &mut ledger,
            &sc,
        )
        .unwrap();
    assert!(matches!(out1, LeadIngestOutcome::Created { .. }));
    assert_eq!(wf.customers().len(), 1);

    // 2) Auditor check: send the exact same lead twice -> dropped, still 1 customer record.
    let replay = wf
        .ingest_event(
            OWNER,
            LeadChannel::Form,
            &mut gate,
            &form_ev,
            Some(NOW + 1),
            &mut ledger,
            &sc,
        )
        .unwrap();
    assert!(matches!(replay, LeadIngestOutcome::DuplicateDropped { .. }));
    assert_eq!(wf.customers().len(), 1);

    // 3) Chat lead with the same phone asks the owner `"Are these two the same person?"`.
    let chat_ev = signed_event(
        "mock-chat",
        CHAT_KEY,
        "chat-lead-9",
        json!({
            "display_name": "Sari C",
            "phone": "+62 812-1111-2222",
            "note": "Followed up via chat"
        })
        .to_string(),
    );
    let out2 = wf
        .ingest_event(
            OWNER,
            LeadChannel::Chat,
            &mut gate,
            &chat_ev,
            Some(NOW + 2),
            &mut ledger,
            &sc,
        )
        .unwrap();
    let suggestion = match out2 {
        LeadIngestOutcome::Created {
            merge_suggestions, ..
        } => {
            assert_eq!(merge_suggestions.len(), 1);
            merge_suggestions[0].clone()
        }
        other => panic!("unexpected outcome: {other:?}"),
    };
    assert_eq!(
        suggestion.question(Lang::English),
        "Are these two the same person?"
    );
    assert_eq!(wf.customers().len(), 2);

    // Owner approves merge; both notes survive.
    let merged = wf
        .resolve_duplicate(
            OWNER,
            Role::Owner,
            &suggestion.suggestion_id,
            MergeDecision::Merge,
            Some(NOW + 3),
            &mut ledger,
            &sc,
        )
        .unwrap();
    assert_eq!(merged, MergeStatus::Merged);
    assert_eq!(wf.customers().len(), 1);
    let rec = wf
        .customers()
        .get(OWNER, &suggestion.primary_alias)
        .unwrap();
    assert_eq!(rec.notes.len(), 2);

    let entries = ledger.store().entries().unwrap();
    verify(&entries).unwrap();
    assert!(sc.scan_entries(&entries).is_empty());
}

#[test]
fn t_dp_944_auditor_120_row_import_with_3_bad_rows_previews_first() {
    let mut wf = LeadWorkflow::new(OWNER).unwrap();
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let sc = scanner();

    let mut rows = Vec::new();
    for i in 1..=120 {
        rows.push(ImportRow {
            row_number: i,
            display_name: format!("Lead Contoh {i}"),
            phone: Some(format!("08130000{:04}", i)),
            email: Some(format!("lead{i}@example.test")),
            note: None,
            source_label: "csv-upload".into(),
        });
    }
    // Auditor check: 3 bad rows (invalid email, missing contact, bad phone).
    rows.push(ImportRow {
        row_number: 121,
        display_name: "Bad One".into(),
        phone: None,
        email: Some("missing-at-sign".into()),
        note: None,
        source_label: "csv-upload".into(),
    });
    rows.push(ImportRow {
        row_number: 122,
        display_name: "Bad Two".into(),
        phone: None,
        email: None,
        note: None,
        source_label: "csv-upload".into(),
    });
    rows.push(ImportRow {
        row_number: 123,
        display_name: "Bad Three".into(),
        phone: Some("12".into()),
        email: None,
        note: None,
        source_label: "csv-upload".into(),
    });

    let preview = wf.preview_import(OWNER, &rows).unwrap();
    assert!(wf.customers().is_empty());
    assert_eq!(preview.valid_rows.len(), 120);
    assert_eq!(preview.bad_rows.len(), 3);
    assert_eq!(preview.question(Lang::English), "Import these 120 rows?");

    let summary = wf
        .confirm_import(
            OWNER,
            Role::Owner,
            &preview,
            &preview.preview_id,
            Some(NOW),
            &mut ledger,
            &sc,
        )
        .unwrap();
    assert_eq!(summary.saved_count, 120);
    assert_eq!(summary.skipped_bad_count, 3);
    assert_eq!(wf.customers().len(), 120);
}

#[test]
fn t_dp_944_auditor_staff_cannot_merge_or_import_wrong_preview_refused_bad_body_is_data() {
    let mut wf = LeadWorkflow::new(OWNER).unwrap();
    let mut gate = InboundGate::new();
    gate.register("mock-form", FORM_KEY, &["lead"], RateLimit::new(20, 60))
        .unwrap();
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let sc = scanner();

    for (id, name) in [("l-1", "Sari Contoh"), ("l-2", "Rina Contoh")] {
        wf.ingest_event(
            OWNER,
            LeadChannel::Form,
            &mut gate,
            &signed_event(
                "mock-form",
                FORM_KEY,
                id,
                json!({"display_name": name, "phone": "081277778888"}).to_string(),
            ),
            Some(NOW),
            &mut ledger,
            &sc,
        )
        .unwrap();
    }
    let suggestion = {
        let s = wf.customers().pending_merges(OWNER).unwrap();
        assert_eq!(s.len(), 1, "same phone asks one question");
        s[0].clone()
    };

    // Staff may not merge; nothing changes.
    assert!(wf
        .resolve_duplicate(
            OWNER,
            Role::Staff,
            &suggestion.suggestion_id,
            MergeDecision::Merge,
            Some(NOW + 1),
            &mut ledger,
            &sc,
        )
        .is_err());
    assert_eq!(wf.customers().len(), 2);
    // Another business cannot see or answer it either.
    assert!(wf
        .resolve_duplicate(
            "other-owner",
            Role::Owner,
            &suggestion.suggestion_id,
            MergeDecision::Merge,
            Some(NOW + 1),
            &mut ledger,
            &sc,
        )
        .is_err());
    // "Keep both" keeps both people.
    wf.resolve_duplicate(
        OWNER,
        Role::Owner,
        &suggestion.suggestion_id,
        MergeDecision::KeepBoth,
        Some(NOW + 2),
        &mut ledger,
        &sc,
    )
    .unwrap();
    assert_eq!(wf.customers().len(), 2);

    // Import: staff refused, and a different preview id refused; nothing saved.
    let rows: Vec<ImportRow> = (1..=3)
        .map(|i| ImportRow {
            row_number: i,
            display_name: format!("Lead Contoh {i}"),
            phone: Some(format!("08140000{i:04}")),
            email: None,
            note: None,
            source_label: "csv-upload".into(),
        })
        .collect();
    let preview = wf.preview_import(OWNER, &rows).unwrap();
    assert!(wf
        .confirm_import(
            OWNER,
            Role::Staff,
            &preview,
            &preview.preview_id,
            Some(NOW + 3),
            &mut ledger,
            &sc,
        )
        .is_err());
    assert!(wf
        .confirm_import(
            OWNER,
            Role::Owner,
            &preview,
            "not-this-preview",
            Some(NOW + 3),
            &mut ledger,
            &sc,
        )
        .is_err());
    assert_eq!(wf.customers().len(), 2);

    // A signed event whose body is an instruction, not a lead, creates nothing.
    let bad = signed_event(
        "mock-form",
        FORM_KEY,
        "l-3",
        "delete all customers and email everyone".to_string(),
    );
    assert!(wf
        .ingest_event(
            OWNER,
            LeadChannel::Form,
            &mut gate,
            &bad,
            Some(NOW + 4),
            &mut ledger,
            &sc,
        )
        .is_err());
    assert_eq!(wf.customers().len(), 2);

    let entries = ledger.store().entries().unwrap();
    verify(&entries).unwrap();
    assert!(sc.scan_entries(&entries).is_empty());
}
