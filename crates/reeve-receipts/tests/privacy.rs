//! T-VF-850: the privacy-leak suite. Ten planted personal-data strings must all be caught, and a
//! receipt that holds one must never reach the ledger. Every name, number and email below is
//! invented and clearly fake ("Contoh" means "example").

use reeve_receipts::*;
use std::path::PathBuf;

const NAMES: [&str; 3] = ["Sari Contoh", "Budi Contoh", "Dewi Contoh"];

fn scanner() -> PiiScanner {
    PiiScanner::new(NAMES)
}

fn operation(field: &str, text: &str) -> Body {
    let mut op = OperationBody {
        recipe_version_hash: None,
        at: "2026-12-01T09:00:00.000Z".into(),
        operation_id: "op-001".into(),
        rail: "mock".into(),
        event: OperationEvent::MessageLogged,
        tenant: Some("K01".into()),
        amount: None,
        r#ref: None,
        channel: None,
        receipt_hash: sha256_hex(b"planted"),
    };
    match field {
        "tenant" => op.tenant = Some(text.into()),
        "ref" => op.r#ref = Some(text.into()),
        _ => op.channel = Some(text.into()),
    }
    Body::Operation(op)
}

fn decision(field: &str, text: &str) -> Body {
    let mut d = DecisionBody {
        at: "2026-12-01T09:00:00.000Z".into(),
        workspace: "demo".into(),
        run_id: "run-001".into(),
        agent: "operator".into(),
        conversation_id: "conv-001".into(),
        trace_hash: sha256_hex(b"planted"),
        action: Some("remind".into()),
        action_class: Some("reminder".into()),
        subject: Some("K01".into()),
    };
    match field {
        "action" => d.action = Some(text.into()),
        _ => d.subject = Some(text.into()),
    }
    Body::Decision(d)
}

/// Ten receipts, each with one planted string in a different field.
fn planted() -> Vec<(&'static str, Body)> {
    vec![
        ("name, as stored", decision("subject", "Sari Contoh")),
        (
            "name, other case, inside a sentence",
            operation("ref", "invoice for budi contoh, March"),
        ),
        (
            "name, in a free-text reason",
            Body::Lifecycle(LifecycleBody {
                at: "2026-12-01T09:00:00.000Z".into(),
                run_id: "run-001".into(),
                event: LifecycleEvent::ScheduleSkipped,
                operation_id: None,
                reason: Some("paused by Dewi Contoh".into()),
                receipt_hash: None,
            }),
        ),
        (
            "email in a ref",
            operation("ref", "sari.contoh@example.test"),
        ),
        (
            "email in an action",
            decision("action", "mailto:budi@example.test"),
        ),
        ("local phone", operation("channel", "081200000001")),
        (
            "international phone with spaces",
            decision("subject", "call +62 812-0000-0002 today"),
        ),
        (
            "number with a country code",
            operation("ref", "+14155550100"),
        ),
        (
            "national ID number",
            Body::Approval {
                settlement_key: None,
                at: "2026-12-01T09:00:00.000Z".into(),
                rulebook_id: "3171000000000001".into(),
                receipt_hash: sha256_hex(b"planted"),
                credential_id: "cred-demo".into(),
                outcome: None,
            },
        ),
        (
            "card number",
            Body::Anchor(AnchorBody {
                at: "2026-12-01T09:00:00.000Z".into(),
                merkle_root: sha256_hex(b"planted"),
                leaves: 1,
                anchor: "local-ledger".into(),
                chain_id: None,
                tx: None,
                from: Some("4111 1111 1111 1111".into()),
                explorer: None,
            }),
        ),
    ]
}

#[test]
fn the_scanner_catches_10_of_10_planted_strings() {
    let planted = planted();
    assert_eq!(planted.len(), 10);
    let scanner = scanner();
    let caught = planted
        .iter()
        .filter(|(label, body)| {
            let found = !scanner.scan_body(body).is_empty();
            assert!(found, "missed: {label}");
            found
        })
        .count();
    assert_eq!(caught, 10);
}

#[test]
fn each_planted_string_is_reported_with_the_right_kind_and_field() {
    let scanner = scanner();
    let kinds = |label: &str| -> Vec<(String, PiiKind)> {
        let (_, body) = planted().into_iter().find(|(l, _)| *l == label).unwrap();
        scanner
            .scan_body(&body)
            .into_iter()
            .map(|f| (f.path, f.kind))
            .collect()
    };
    assert_eq!(
        kinds("name, as stored"),
        [("$.subject".into(), PiiKind::Name)]
    );
    assert_eq!(kinds("email in a ref"), [("$.ref".into(), PiiKind::Email)]);
    assert_eq!(kinds("local phone"), [("$.channel".into(), PiiKind::Phone)]);
    assert_eq!(
        kinds("national ID number"),
        [("$.rulebook_id".into(), PiiKind::NationalId)]
    );
    assert_eq!(kinds("card number"), [("$.from".into(), PiiKind::Card)]);
}

#[test]
fn a_receipt_with_personal_data_is_blocked_and_nothing_is_stored() {
    let scanner = scanner();
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let mut sends = 0;
    for (label, body) in planted() {
        let err = append_checked(&mut ledger, &scanner, &body).expect_err(label);
        assert!(matches!(err, GuardError::RawPii(_)), "{label}");
        let shown = format!("{err}");
        for secret in [
            "Contoh",
            "contoh",
            "0812",
            "example.test",
            "4111",
            "3171",
            "+1415",
        ] {
            assert!(
                !shown.contains(secret),
                "the error repeats the data ({label}): {shown}"
            );
        }
        assert!(err.owner_message().contains("personal details"));
        let r = write_ahead_checked(&mut ledger, &scanner, &body, |_| sends += 1);
        assert!(r.is_err(), "{label}");
    }
    assert_eq!(sends, 0, "a blocked receipt must not send");
    assert!(ledger.store().stored.is_empty());
    // The ledger is not paused by a blocked body: the next clean receipt is entry 0.
    let clean = operation("ref", "INV-2026-001");
    let entry = append_checked(&mut ledger, &scanner, &clean).unwrap();
    assert_eq!(entry.seq(), Some(0));
}

#[test]
fn clean_bodies_pass_and_a_paused_ledger_still_pauses() {
    let scanner = scanner();
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    ledger.store_mut().fail_writes = true;
    let clean = decision("subject", "K03");
    let err = append_checked(&mut ledger, &scanner, &clean).unwrap_err();
    assert!(matches!(err, GuardError::Ledger(LedgerError::Write(_))));
    let again = append_checked(&mut ledger, &scanner, &clean).unwrap_err();
    assert_eq!(again, GuardError::Ledger(LedgerError::Paused));
}

#[test]
fn text_that_looks_like_data_but_is_not_personal_is_left_alone() {
    let scanner = scanner();
    for text in [
        "2026-12-01T09:00:00.000Z",
        "op-008",
        "K03",
        "run-001",
        "INV-2026-001",
        "amount_mismatch",
        "quiet_hours",
        "1500000",
        "https://explorer.example/tx",
        "Sari",
        "Contohan Budi",
        // Digits only, 64 long: a hash, not a card number.
        "1234567890123456789012345678901234567890123456789012345678901234",
    ] {
        assert!(scanner.scan_str(text).is_empty(), "false alarm on {text:?}");
    }
}

#[test]
fn the_20_entry_fixture_has_no_findings() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/06-design/rnd/fixtures/receipt-chain-20.jsonl");
    let entries = read_entries(&path).unwrap();
    assert_eq!(entries.len(), 20);
    assert!(scanner().scan_entries(&entries).is_empty());
}

#[test]
fn scanning_stored_entries_finds_a_leak_that_got_in_another_way() {
    // A writer that skipped the gate: the scan of the stored chain still finds the line.
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    ledger.append(&decision("subject", "K01")).unwrap();
    ledger.append(&decision("subject", "Sari Contoh")).unwrap();
    let found = scanner().scan_entries(&ledger.store().stored);
    assert_eq!(
        found,
        [(
            1,
            Finding {
                path: "$.subject".into(),
                kind: PiiKind::Name
            }
        )]
    );
}

#[test]
fn a_name_with_other_spacing_is_the_same_name() {
    // T-VF-943: a draft that spaces a real name oddly must not slip past the scanner.
    for text in [
        "Sari  Contoh",
        "sari   contoh",
        "SARI\tCONTOH",
        "Sari\nContoh",
        " Sari\u{a0}Contoh ",
        "Hello Sari  Contoh, hi",
    ] {
        assert!(
            scanner().scan_str(text).contains(&PiiKind::Name),
            "{text:?}"
        );
    }
    // A name inside another word, or two different words, is still not a name.
    for text in ["Sariku Contoh", "Sari Contohan", "Sari and Contoh"] {
        assert!(
            !scanner().scan_str(text).contains(&PiiKind::Name),
            "{text:?}"
        );
    }
    // The same for a name that was registered with odd spacing.
    let odd = PiiScanner::new(["  Budi   Contoh "]);
    assert!(odd.scan_str("budi contoh").contains(&PiiKind::Name));
}

/// Ids made from hashes are in every receipt. None of them may look like somebody's number, or that
/// receipt can never be written.
#[test]
fn no_id_made_from_a_hash_looks_like_a_number() {
    let scanner = scanner();
    let (mut changed, mut plain) = (0, 0);
    for n in 0..200_000 {
        let hash = sha256_hex(format!("chat-{n}").as_bytes());
        for long in [8, 12, 16, 24, 32] {
            let id = short_id(&hash, long);
            assert_eq!(id.len(), long);
            for text in [
                format!("in-{id}"),
                format!("reply-{id}-again-2"),
                id.clone(),
            ] {
                assert_eq!(scanner.scan_str(&text), [], "{text}");
            }
            if id == hash[..long] {
                plain += 1;
            } else {
                changed += 1;
                let old = format!("in-{}", &hash[..long]);
                assert!(!scanner.scan_str(&old).is_empty(), "{old} was fine");
            }
        }
    }
    assert!(changed > 50 && plain > 900_000, "{changed} {plain}");
}

/// An address at the end of a sentence is an address all the same (T-VF-953).
#[test]
fn an_email_before_a_full_stop_is_found() {
    let scanner = scanner();
    for text in [
        "Write to kue@contoh.example.",
        "kue@contoh.example...",
        "(kue@contoh.co.id.)",
        "mail kue@contoh.example-",
    ] {
        assert_eq!(scanner.scan_str(text).len(), 1, "{text}");
    }
    assert!(scanner.scan_str("2 @ 5.000. and @warung.").is_empty());
}
