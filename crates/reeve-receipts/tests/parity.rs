//! T-VF-852: parity with the TypeScript `packages/receipts`.
//! The 20-entry chain below is built by Rust, written to `receipt-chain-20.jsonl`, and the TypeScript
//! test `packages/receipts/test/rust-parity.test.ts` verifies the same file and runs the same
//! mutations. Synthetic data only. To rewrite the fixture after a deliberate change:
//! `REEVE_UPDATE_FIXTURES=1 cargo test -p reeve-receipts --test parity`.

use reeve_receipts::*;
use serde_json::Value;
use std::path::PathBuf;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/06-design/rnd/fixtures")
        .join(name)
}

fn hash(n: usize) -> String {
    sha256_hex(format!("synthetic-{n}").as_bytes())
}

fn at(n: usize) -> String {
    format!("2026-12-{:02}T09:{:02}:00.000Z", 1 + n / 10, n % 60)
}

fn op(n: usize, event: OperationEvent) -> OperationBody {
    OperationBody {
        recipe_version_hash: None,
        at: at(n),
        operation_id: format!("op-{:03}", n / 2),
        rail: "mock".into(),
        event,
        tenant: None,
        amount: None,
        r#ref: None,
        channel: None,
        receipt_hash: hash(n),
    }
}

/// One entry of every kind and every optional field, so a field that hashes differently shows up here.
fn bodies() -> Vec<Body> {
    use OperationEvent::*;
    let decision = |n: usize, full: bool| {
        Body::Decision(DecisionBody {
            at: at(n),
            workspace: "demo".into(),
            run_id: format!("run-{n:03}"),
            agent: "operator".into(),
            conversation_id: format!("conv-{n:03}"),
            trace_hash: hash(n),
            action: full.then(|| "hold".into()),
            action_class: full.then(|| "reminder".into()),
            subject: full.then(|| "K03".into()),
        })
    };
    let anchor = |n: usize, full: bool| {
        Body::Anchor(AnchorBody {
            at: at(n),
            merkle_root: hash(n),
            leaves: 4,
            anchor: if full {
                "testnet".into()
            } else {
                "local-ledger".into()
            },
            chain_id: full.then_some(10143),
            tx: full.then(|| hash(n + 100)),
            from: full.then(|| "demo-wallet".into()),
            explorer: full.then(|| "https://explorer.example/tx".into()),
        })
    };
    let life = |n: usize,
                event: LifecycleEvent,
                operation_id: Option<&str>,
                reason: Option<&str>,
                receipt_hash: Option<String>| {
        Body::Lifecycle(LifecycleBody {
            at: at(n),
            run_id: format!("run-{n:03}"),
            event,
            operation_id: operation_id.map(String::from),
            reason: reason.map(String::from),
            receipt_hash,
        })
    };
    use LifecycleEvent::*;
    vec![
        Body::Receipt {
            at: at(0),
            receipt_hash: hash(0),
            run_id: "run-000".into(),
            verdict: "pass".into(),
            score: None,
            position: None,
            planted: None,
            caught: None,
            suite_version: None,
        },
        Body::Approval {
            settlement_key: None,
            at: at(1),
            rulebook_id: "rent-reminders".into(),
            receipt_hash: hash(0),
            credential_id: "cred-demo-01".into(),
            outcome: None,
        },
        Body::Operation(op(2, SendStarted)),
        Body::Operation(OperationBody {
            tenant: Some("K03".into()),
            channel: Some("mock".into()),
            ..op(3, MessageSent)
        }),
        decision(4, true),
        decision(5, false),
        Body::Operation(OperationBody {
            tenant: Some("K03".into()),
            amount: Some(1_500_000),
            r#ref: Some("INV-007".into()),
            ..op(6, InvoiceCreated)
        }),
        Body::Operation(OperationBody {
            amount: Some(1_500_000),
            ..op(7, PaymentReceived)
        }),
        anchor(8, false),
        anchor(9, true),
        Body::Operation(op(10, ExceptionRaised)),
        Body::Operation(OperationBody {
            r#ref: Some("Bill \"March\" caf\u{e9} \u{1f600}".into()),
            ..op(11, Blocked)
        }),
        life(12, ScheduleStarted, None, None, None),
        Body::Operation(OperationBody {
            channel: Some("whatsapp_link".into()),
            ..op(13, MessagePrepared)
        }),
        life(14, ValidatorPassed, None, None, Some(hash(14))),
        life(15, ValidatorFailed, None, Some("amount_mismatch"), None),
        life(
            16,
            ScheduleSkipped,
            Some("op-008"),
            Some("quiet_hours"),
            None,
        ),
        life(17, OutboxStaged, Some("op-008"), None, Some(hash(17))),
        Body::Operation(op(18, RulesUpgraded)),
        life(
            19,
            OutboxUndone,
            Some("op-009"),
            Some("duplicate"),
            Some(hash(19)),
        ),
    ]
}

fn build_chain() -> Vec<Entry> {
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    for body in bodies() {
        ledger.append(&body).unwrap();
    }
    ledger.store().stored.clone()
}

fn as_text(entries: &[Entry]) -> String {
    entries.iter().map(|e| e.line().unwrap() + "\n").collect()
}

#[test]
fn canonical_vectors_match_typescript() {
    let text = std::fs::read_to_string(fixture("canonical-vectors.json")).unwrap();
    let vectors: Vec<Value> = serde_json::from_str(&text).unwrap();
    assert!(vectors.len() >= 10);
    for v in vectors {
        let got = canonical_json(&v["input"]).unwrap();
        assert_eq!(got, v["canonical"].as_str().unwrap(), "case: {}", v["name"]);
    }
}

#[test]
fn rust_chain_matches_the_fixture_and_verifies() {
    let chain = build_chain();
    assert_eq!(chain.len(), 20);
    assert_eq!(verify(&chain), Ok(()));
    let path = fixture("receipt-chain-20.jsonl");
    if std::env::var("REEVE_UPDATE_FIXTURES").is_ok() {
        std::fs::write(&path, as_text(&chain)).unwrap();
    }
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        as_text(&chain),
        "fixture differs: rerun with REEVE_UPDATE_FIXTURES=1 if the change is deliberate"
    );
    // The file route is what the `verify-ledger` command and the TypeScript test use.
    assert_eq!(verify(&read_entries(&path).unwrap()), Ok(()));
}

/// Change one value so the type stays the same.
fn mutated(value: &Value) -> Value {
    match value {
        Value::String(s) => Value::String(format!("{s}x")),
        Value::Number(n) => Value::from(n.as_i64().unwrap() + 1),
        other => panic!("unexpected field value {other}"),
    }
}

#[test]
fn changing_any_field_of_any_entry_breaks_the_chain_at_that_entry() {
    let chain = build_chain();
    let mut cases = 0;
    for i in 0..chain.len() {
        let keys: Vec<String> = chain[i].fields().keys().cloned().collect();
        for key in &keys {
            let mut bad = chain.clone();
            let new = mutated(&bad[i].fields()[key]);
            bad[i].fields_mut().insert(key.clone(), new);
            let b = verify(&bad).expect_err("a changed field must be caught");
            assert_eq!(
                (b.index, b.seq),
                (i, bad[i].seq()),
                "changed {key} of entry {i}"
            );
            cases += 1;

            let mut bad = chain.clone();
            bad[i].fields_mut().remove(key);
            assert_eq!(
                verify(&bad)
                    .expect_err("a removed field must be caught")
                    .index,
                i,
                "removed {key} of entry {i}"
            );
            cases += 1;
        }
        let mut bad = chain.clone();
        bad[i]
            .fields_mut()
            .insert("extra".into(), Value::Bool(true));
        assert_eq!(
            verify(&bad)
                .expect_err("an added field must be caught")
                .index,
            i
        );
        cases += 1;
    }
    assert!(cases > 300, "only {cases} cases ran");
}

#[test]
fn swapping_any_two_entries_breaks_the_chain_at_the_first_of_them() {
    let chain = build_chain();
    for i in 0..chain.len() {
        for j in i + 1..chain.len() {
            let mut bad = chain.clone();
            bad.swap(i, j);
            let b = verify(&bad).expect_err("a swap must be caught");
            // Reported like TypeScript: the seq the entry now at position i claims, which is j.
            assert_eq!((b.index, b.seq), (i, Some(j as i64)), "swapped {i} and {j}");
        }
    }
}

#[test]
fn removing_an_entry_from_the_middle_is_caught_but_cutting_the_tail_is_not() {
    let chain = build_chain();
    let mut bad = chain.clone();
    bad.remove(7);
    let b = verify(&bad).expect_err("a missing entry must be caught");
    assert_eq!((b.index, b.seq), (7, Some(8)));
    // Same limit as TypeScript: nothing after the cut points back. An anchor or a copy elsewhere covers this.
    assert_eq!(verify(&chain[..19]), Ok(()));
}
