//! Auditor suite for T-VF-901: pseudonymise external text before any model call.
//!
//! Uses only synthetic, obviously fake data ("Contoh", example.test, fake numbers).

use reeve_receipts::{verify, Ledger, MemoryStore, OperationEvent, PiiScanner, Store};
use reeve_verify::{
    prepare_external_payload, prepare_external_payload_recorded, verify_outbound_payload,
    ExternalPseudonymiser, ExternalRequest, FieldKind, HoldReason, Lang, OutboundPayload,
    PseudonymiserError, TextPseudonymiser, EGRESS_RAIL,
};
use std::collections::{BTreeMap, BTreeSet};

fn sample_pseudonymiser() -> ExternalPseudonymiser {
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

fn synthetic_request() -> ExternalRequest {
    let mut fields = BTreeMap::new();
    fields.insert("customer_name".into(), "Ani Contoh".into());
    fields.insert("phone".into(), "0812-0000-0001".into());
    fields.insert("email".into(), "ani.contoh@example.test".into());
    fields.insert("address".into(), "Jl. Contoh No. 12, Jakarta".into());
    fields.insert("id_number".into(), "3171000000000001".into());
    fields.insert("account_number".into(), "1234-5678-9012".into());
    fields.insert("room".into(), "K03".into());
    fields.insert("amount_idr".into(), "Rp 500.000".into());
    fields.insert("due_date".into(), "2026-12-25".into());
    fields.insert(
        "note".into(),
        "Remind Ani Contoh (0812 0000 0001, ani.contoh@example.test) at Jl. Contoh No. 12, Jakarta; ID 3171-0000-0000-0001, acct 123456789012."
            .into(),
    );

    let required_fields = BTreeSet::from([
        "customer_name".to_string(),
        "room".to_string(),
        "amount_idr".to_string(),
        "due_date".to_string(),
        "note".to_string(),
    ]);

    ExternalRequest {
        task: "Draft a polite rent reminder for Ani Contoh".into(),
        fields,
        required_fields,
        context_text: Some("Ani Contoh shares unit K03; notify Budi Contoh separately.".into()),
    }
}

struct FailingPseudonymiser;

impl TextPseudonymiser for FailingPseudonymiser {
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

struct PassthroughPseudonymiser {
    names: Vec<String>,
}

impl TextPseudonymiser for PassthroughPseudonymiser {
    fn pseudonymise(&self, text: &str) -> Result<String, PseudonymiserError> {
        Ok(text.to_string())
    }
    fn known_names(&self) -> Vec<String> {
        self.names.clone()
    }
    fn registered_entries(&self) -> Vec<(FieldKind, String)> {
        self.names
            .iter()
            .map(|n| (FieldKind::Name, n.clone()))
            .collect()
    }
}

#[test]
fn minimises_fields_pseudonymises_all_six_categories_and_maps_reply_back_locally() {
    let p = sample_pseudonymiser();
    let req = synthetic_request();
    let outbound = prepare_external_payload(&p, &req).expect("clean outbound payload");

    // Unrequested identifying fields are omitted completely.
    for omitted in ["phone", "email", "address", "id_number", "account_number"] {
        assert!(
            !outbound.fields.contains_key(omitted),
            "must omit {omitted}"
        );
        assert!(outbound.omitted_fields.contains(&omitted.to_string()));
    }
    assert_eq!(outbound.fields.get("room").map(String::as_str), Some("K03"));
    assert_eq!(
        outbound.fields.get("amount_idr").map(String::as_str),
        Some("Rp 500.000")
    );
    assert_eq!(
        outbound.fields.get("due_date").map(String::as_str),
        Some("2026-12-25")
    );

    let serialized = serde_json::to_string(&outbound.to_model_json()).unwrap();
    for secret in [
        "Ani Contoh",
        "Budi Contoh",
        "0812",
        "ani.contoh",
        "example.test",
        "Jl. Contoh",
        "3171",
        "1234-5678",
        "123456789012",
    ] {
        assert!(
            !serialized.contains(secret),
            "leaked {secret}: {serialized}"
        );
    }

    assert!(serialized.contains("[person A]"));
    assert!(serialized.contains("[person B]"));
    assert!(serialized.contains("[phone A]"));
    assert!(serialized.contains("[email A]"));
    assert!(serialized.contains("[address A]"));
    assert!(serialized.contains("[id A]"));
    assert!(serialized.contains("[account A]"));

    // Simulate an external model reply using the pseudonyms, then map back locally.
    let model_reply = "Halo [person A], tagihan kamar K03 Rp 500.000 (kontak [phone A] / [email A], alamat [address A], ID [id A], rek [account A]). Catatan: [person B] tidak terpengaruh.";
    let local_full = p.map_reply_local(model_reply).unwrap();
    assert!(local_full.contains("Ani Contoh"));
    assert!(local_full.contains("Budi Contoh"));
    assert!(local_full.contains("+62 812-0000-0001"));
    assert!(local_full.contains("ani.contoh@example.test"));
    assert!(local_full.contains("Jl. Contoh No. 12, Jakarta"));
    assert!(local_full.contains("3171000000000001"));
    assert!(local_full.contains("1234-5678-9012"));

    // Recipient-scoped restore reveals only that recipient's name.
    let for_ani = p.restore_for_recipient(model_reply, "Ani Contoh").unwrap();
    assert!(for_ani.contains("Ani Contoh"));
    assert!(!for_ani.contains("Budi Contoh"));
    assert!(for_ani.contains("[person B]"));
    assert!(for_ani.contains("[account A]"));
}

#[test]
fn planted_unregistered_fields_are_caught_and_held_across_all_categories() {
    let p = sample_pseudonymiser();
    let planted_cases = [
        (
            "email",
            "Send copy to outsider@example.test please.",
            FieldKind::Email,
        ),
        ("phone", "Call 081399998888 before noon.", FieldKind::Phone),
        (
            "id_nik",
            "Check NIK 3201000000000009 first.",
            FieldKind::IdNumber,
        ),
        (
            "id_npwp",
            "Tax ID 12.345.678.9-012.000 attached.",
            FieldKind::IdNumber,
        ),
        (
            "address_id",
            "Deliver to Jl. Mawar No. 99 today.",
            FieldKind::Address,
        ),
        (
            "address_en",
            "Send courier to 42 Example Street.",
            FieldKind::Address,
        ),
        (
            "account_grouped",
            "Transfer to 9988-7766-5544.",
            FieldKind::AccountNumber,
        ),
        (
            "account_labeled",
            "Pay to VA 8800123456.",
            FieldKind::AccountNumber,
        ),
        (
            "card",
            "Card 4111 1111 1111 1111 failed.",
            FieldKind::AccountNumber,
        ),
    ];

    for (label, text, expected_kind) in planted_cases {
        let mut req = ExternalRequest {
            task: "Draft reminder".into(),
            fields: BTreeMap::from([("note".into(), text.into())]),
            required_fields: BTreeSet::from(["note".into()]),
            context_text: None,
        };
        let err = prepare_external_payload(&p, &req).expect_err(label);
        match &err {
            HoldReason::SurvivingPii(hits) => {
                assert!(
                    hits.iter().any(|h| h.kind == expected_kind),
                    "{label}: got {hits:?}"
                );
            }
            other => panic!("{label}: unexpected {other:?}"),
        }
        let shown = format!("{err}");
        assert!(!shown.contains("outsider"), "{label}: {shown}");
        assert!(!shown.contains("0813"), "{label}: {shown}");
        assert!(!shown.contains("Mawar"), "{label}: {shown}");
        assert!(!shown.contains("8800"), "{label}: {shown}");
        assert!(!err.owner_message(Lang::English).is_empty());
        assert!(!err.owner_message(Lang::Indonesian).is_empty());

        // Sensitive key with non-alias value is also held even if short.
        req.fields
            .insert("account_number".into(), "88001234".into());
        req.required_fields.insert("account_number".into());
        assert!(matches!(
            prepare_external_payload(&p, &req),
            Err(HoldReason::SurvivingPii(_))
        ));
    }
}

#[test]
fn leaky_or_failing_pseudonymiser_fails_closed_and_writes_clean_hold_receipt() {
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let scanner = PiiScanner::new(["Ani Contoh", "Budi Contoh"]);

    // 1. A broken pseudonymiser that leaves a known name unredacted is caught by PiiScanner.
    let leaky = PassthroughPseudonymiser {
        names: vec!["Ani Contoh".into()],
    };
    let req = synthetic_request();
    let err = prepare_external_payload_recorded(
        &leaky,
        &req,
        &mut ledger,
        &scanner,
        "2026-12-21T08:00:00.000Z",
        "run-001",
    )
    .unwrap_err();
    assert!(matches!(err, HoldReason::SurvivingPii(_)));

    // 2. A pseudonymiser that errors fails closed and records a blocked receipt.
    let err2 = prepare_external_payload_recorded(
        &FailingPseudonymiser,
        &req,
        &mut ledger,
        &scanner,
        "2026-12-21T08:01:00.000Z",
        "run-002",
    )
    .unwrap_err();
    assert!(matches!(err2, HoldReason::PseudonymiserFailed(_)));

    let entries = ledger.store().entries().unwrap();
    assert_eq!(entries.len(), 2);
    verify(&entries).unwrap();
    assert_eq!(
        entries[0].fields().get("rail").and_then(|v| v.as_str()),
        Some(EGRESS_RAIL)
    );
    assert_eq!(
        entries[0].fields().get("event").and_then(|v| v.as_str()),
        Some("blocked")
    );
    assert_eq!(
        entries[1].fields().get("ref").and_then(|v| v.as_str()),
        Some("pseudonymiser_error")
    );
    assert_ne!(OperationEvent::Blocked, OperationEvent::MessageSent);

    // 3. If the ledger refuses writes, the call still fails closed with ReceiptFailed.
    ledger.store_mut().fail_writes = true;
    let err3 = prepare_external_payload_recorded(
        &FailingPseudonymiser,
        &req,
        &mut ledger,
        &scanner,
        "2026-12-21T08:02:00.000Z",
        "run-003",
    )
    .unwrap_err();
    assert!(matches!(err3, HoldReason::ReceiptFailed(_)));

    // 4. Direct verification of a tampered outbound payload also fails closed.
    let p = sample_pseudonymiser();
    let mut bad = OutboundPayload {
        task: "Remind [person A]".into(),
        fields: BTreeMap::from([("note".into(), "Call +62 812-0000-0001".into())]),
        context_text: None,
        omitted_fields: vec![],
    };
    assert!(matches!(
        verify_outbound_payload(&p, &bad),
        Err(HoldReason::SurvivingPii(_))
    ));
    bad.fields.insert("note".into(), "Call [phone A]".into());
    assert!(verify_outbound_payload(&p, &bad).is_ok());
}

#[test]
fn rejects_invalid_registrations_and_empty_tasks() {
    let mut p = ExternalPseudonymiser::new();
    assert_eq!(
        p.register(FieldKind::Name, "   "),
        Err(PseudonymiserError::EmptyValue(FieldKind::Name))
    );
    assert_eq!(
        p.register(FieldKind::Name, "[person A]"),
        Err(PseudonymiserError::AliasCollision)
    );
    let req = ExternalRequest {
        task: "   ".into(),
        fields: BTreeMap::new(),
        required_fields: BTreeSet::new(),
        context_text: None,
    };
    assert_eq!(
        prepare_external_payload(&p, &req),
        Err(HoldReason::InvalidRequest)
    );
}
