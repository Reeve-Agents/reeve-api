//! T-VF-853: a ledger that lost its last entries still verifies; an anchor or an off-box copy shows it.

use reeve_receipts::merkle::merkle_root;
use reeve_receipts::tail::{NO_EVIDENCE_EN, NO_EVIDENCE_ID};
use reeve_receipts::*;

fn hash(n: usize) -> String {
    sha256_hex(format!("synthetic-{n}").as_bytes())
}

fn at(n: usize) -> String {
    format!("2026-12-{:02}T09:{:02}:00.000Z", 1 + n / 10, n % 60)
}

fn body(n: usize) -> Body {
    // The first ten are a mix of kinds; the last ten alternate receipts and decisions, so every one
    // of the last entries is something an anchor counts.
    let kind = if n < 10 { n % 4 } else { n % 2 };
    match kind {
        0 => Body::Receipt {
            at: at(n),
            receipt_hash: hash(n),
            run_id: format!("run-{n:03}"),
            verdict: "pass".into(),
            score: None,
            position: None,
            planted: None,
            caught: None,
            suite_version: None,
        },
        1 if n >= 10 => Body::Decision(DecisionBody {
            at: at(n),
            workspace: "demo".into(),
            run_id: format!("run-{n:03}"),
            agent: "operator".into(),
            conversation_id: format!("conv-{n:03}"),
            trace_hash: hash(n),
            action: None,
            action_class: None,
            subject: None,
        }),
        2 => Body::Lifecycle(LifecycleBody {
            at: at(n),
            run_id: format!("run-{n:03}"),
            event: LifecycleEvent::ScheduleStarted,
            operation_id: None,
            reason: None,
            receipt_hash: None,
        }),
        _ => Body::Operation(OperationBody {
            recipe_version_hash: None,
            at: at(n),
            operation_id: format!("op-{n:03}"),
            rail: "mock".into(),
            event: OperationEvent::MessagePrepared,
            tenant: None,
            amount: None,
            r#ref: None,
            channel: None,
            receipt_hash: hash(n),
        }),
    }
}

fn chain(count: usize) -> Vec<Entry> {
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    for n in 0..count {
        ledger.append(&body(n)).unwrap();
    }
    ledger.store().stored.clone()
}

fn leaf_bytes(entries: &[Entry]) -> Vec<[u8; 32]> {
    entries
        .iter()
        .filter_map(|e| {
            let key = match e.fields()["kind"].as_str()? {
                "receipt" => "receipt_hash",
                "decision" => "entry_hash",
                _ => return None,
            };
            let text = e.fields()[key].as_str()?;
            let mut out = [0u8; 32];
            for i in 0..32 {
                out[i] = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok()?;
            }
            Some(out)
        })
        .collect()
}

/// What a published anchor over these entries holds.
fn anchor_of(entries: &[Entry]) -> AnchorBody {
    let leaves = leaf_bytes(entries);
    AnchorBody {
        at: at(30),
        merkle_root: merkle_root(&leaves)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect(),
        leaves: leaves.len() as i64,
        anchor: "local-ledger".into(),
        chain_id: None,
        tx: None,
        from: None,
        explorer: None,
    }
}

#[test]
fn the_problem_a_cut_tail_still_verifies() {
    let full = chain(20);
    let cut = &full[..17];
    assert_eq!(verify(cut), Ok(()));
}

#[test]
fn off_box_copy_reports_the_three_removed_entries() {
    let full = chain(20);
    let cut = &full[..17];
    let verdict = check_tail(cut, &[Evidence::OffBoxCopy(&full)]);
    assert_eq!(
        verdict,
        TailVerdict::Cut {
            source: Source::OffBoxCopy,
            unit: Unit::Entries,
            missing: 3,
            expected: 20,
            found: 17
        }
    );
    assert_eq!(verdict.reported_of(3).as_deref(), Some("3/3"));
}

#[test]
fn anchor_reports_the_three_removed_entries() {
    let full = chain(20);
    let anchor = anchor_of(&full);
    assert_eq!(anchor.leaves, 13);
    let cut = &full[..17];
    let verdict = check_tail(cut, &[Evidence::Anchor(&anchor)]);
    assert_eq!(
        verdict,
        TailVerdict::Cut {
            source: Source::Anchor,
            unit: Unit::AnchoredLeaves,
            missing: 3,
            expected: 13,
            found: 10
        }
    );
    assert_eq!(verdict.reported_of(3).as_deref(), Some("3/3"));
}

#[test]
fn the_shared_twenty_entry_fixture_gives_three_of_three_with_a_copy() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/06-design/rnd/fixtures/receipt-chain-20.jsonl");
    let full = read_entries(&path).unwrap();
    assert_eq!(full.len(), 20);
    let cut = &full[..17];
    assert_eq!(verify(cut), Ok(()));
    let verdict = check_tail(cut, &[Evidence::OffBoxCopy(&full)]);
    assert_eq!(verdict.reported_of(3).as_deref(), Some("3/3"));
}

#[test]
fn every_cut_size_from_one_to_twenty_is_counted_exactly() {
    let full = chain(20);
    let anchor_leaves = leaf_bytes(&full).len();
    for removed in 1..=20usize {
        let cut = &full[..20 - removed];
        let v = check_tail(cut, &[Evidence::OffBoxCopy(&full)]);
        assert_eq!(v.reported_of(removed), Some(format!("{removed}/{removed}")));
        // The anchor counts leaves only, and the last ten entries are all leaves.
        if removed <= 10 {
            let a = anchor_of(&full);
            match check_tail(cut, &[Evidence::Anchor(&a)]) {
                TailVerdict::Cut { missing, .. } => assert_eq!(missing, removed),
                other => panic!("{removed}: {other:?}"),
            }
        }
    }
    assert_eq!(anchor_leaves, 13);
}

#[test]
fn a_ledger_emptied_completely_is_reported_against_a_copy() {
    let full = chain(20);
    let v = check_tail(&[], &[Evidence::OffBoxCopy(&full)]);
    assert_eq!(v.reported_of(20).as_deref(), Some("20/20"));
}

#[test]
fn nothing_removed_is_intact_for_both_kinds_of_evidence() {
    let full = chain(20);
    let anchor = anchor_of(&full);
    let v = check_tail(
        &full,
        &[Evidence::OffBoxCopy(&full), Evidence::Anchor(&anchor)],
    );
    assert_eq!(v, TailVerdict::Intact);
}

#[test]
fn evidence_older_than_the_ledger_is_not_a_problem() {
    let full = chain(20);
    let old_copy = &full[..12];
    let old_anchor = anchor_of(old_copy);
    let v = check_tail(
        &full,
        &[
            Evidence::OffBoxCopy(old_copy),
            Evidence::Anchor(&old_anchor),
        ],
    );
    assert_eq!(v, TailVerdict::Intact);
}

#[test]
fn without_any_evidence_the_cut_cannot_be_seen_and_the_text_says_so() {
    let full = chain(20);
    let cut = &full[..17];
    let v = check_tail(cut, &[]);
    assert_eq!(v, TailVerdict::NoEvidence);
    assert_eq!(v.reported_of(3), None);
    assert!(v.owner_text_en().contains("cannot be proven"));
    assert!(v.owner_text_en().contains("another machine"));
    assert!(v.owner_text_id().contains("tidak bisa dibuktikan"));
    // A full ledger gets the same answer, which is the whole point: the two look alike.
    assert_eq!(check_tail(&full, &[]), v);
}

#[test]
fn an_anchor_cannot_see_a_cut_that_only_removed_lifecycle_entries_but_a_copy_can() {
    let full = chain(20);
    // Entries 5, 6 and 7 are an operation, a lifecycle entry and an operation: none is a leaf.
    let prefix = &full[..8];
    let anchor = anchor_of(prefix);
    let cut = &prefix[..5];
    assert_eq!(leaf_bytes(cut).len(), leaf_bytes(prefix).len());
    assert_eq!(
        check_tail(cut, &[Evidence::Anchor(&anchor)]),
        TailVerdict::Intact
    );
    let v = check_tail(cut, &[Evidence::OffBoxCopy(prefix)]);
    assert_eq!(v.reported_of(3).as_deref(), Some("3/3"));
}

#[test]
fn the_worst_answer_wins_when_there_are_several() {
    let full = chain(20);
    let cut = &full[..17];
    let old_copy = &full[..15];
    let long_copy = &full[..];
    let v = check_tail(
        cut,
        &[
            Evidence::OffBoxCopy(old_copy),
            Evidence::OffBoxCopy(long_copy),
        ],
    );
    assert_eq!(v.reported_of(3).as_deref(), Some("3/3"));
    // The same two in the other order give the same answer.
    let w = check_tail(
        cut,
        &[
            Evidence::OffBoxCopy(long_copy),
            Evidence::OffBoxCopy(old_copy),
        ],
    );
    assert_eq!(v, w);
}

#[test]
fn a_rewritten_entry_is_reported_as_different_not_as_a_short_tail() {
    let full = chain(20);
    // A different history of the same length: change entry 5 and rebuild the chain after it.
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    for n in 0..20 {
        let mut b = body(n);
        if n == 5 {
            if let Body::Operation(op) = &mut b {
                op.operation_id = "op-other".into();
            }
        }
        ledger.append(&b).unwrap();
    }
    let other = ledger.store().stored.clone();
    let v = check_tail(&other[..17], &[Evidence::OffBoxCopy(&full)]);
    match v {
        TailVerdict::Diverged { source, reason } => {
            assert_eq!(source, Source::OffBoxCopy);
            assert!(reason.contains("entry 5"), "{reason}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_anchor_that_does_not_match_the_first_leaves_is_reported_as_different() {
    let full = chain(20);
    let mut anchor = anchor_of(&full);
    anchor.merkle_root = hash(999);
    assert!(matches!(
        check_tail(&full, &[Evidence::Anchor(&anchor)]),
        TailVerdict::Diverged {
            source: Source::Anchor,
            ..
        }
    ));
    // An uppercase root is the same root.
    let mut upper = anchor_of(&full);
    upper.merkle_root = upper.merkle_root.to_ascii_uppercase();
    assert_eq!(
        check_tail(&full, &[Evidence::Anchor(&upper)]),
        TailVerdict::Intact
    );
}

#[test]
fn a_negative_anchor_count_is_refused() {
    let full = chain(20);
    let mut anchor = anchor_of(&full);
    anchor.leaves = -1;
    assert!(matches!(
        check_tail(&full, &[Evidence::Anchor(&anchor)]),
        TailVerdict::Diverged {
            source: Source::Anchor,
            ..
        }
    ));
}

#[test]
fn a_broken_ledger_is_reported_before_the_tail_is_looked_at() {
    let full = chain(20);
    let mut bad = full[..17].to_vec();
    bad[4].fields_mut().insert("run_id".into(), "x".into());
    match check_tail(&bad, &[Evidence::OffBoxCopy(&full)]) {
        TailVerdict::ChainBroken(b) => assert_eq!(b.index, 4),
        other => panic!("{other:?}"),
    }
    // Without evidence the answer stays the plain one, whatever the ledger looks like.
    assert_eq!(check_tail(&bad, &[]), TailVerdict::NoEvidence);
}

#[test]
fn a_damaged_off_box_copy_is_not_trusted() {
    let full = chain(20);
    let mut bad_copy = full.clone();
    bad_copy[19]
        .fields_mut()
        .insert("run_id".into(), "x".into());
    assert!(matches!(
        check_tail(&full[..17], &[Evidence::OffBoxCopy(&bad_copy)]),
        TailVerdict::Diverged {
            source: Source::OffBoxCopy,
            ..
        }
    ));
}

#[test]
fn owner_text_says_the_count_in_both_languages_and_stays_plain() {
    let full = chain(20);
    let v = check_tail(&full[..17], &[Evidence::OffBoxCopy(&full)]);
    let en = v.owner_text_en();
    let id = v.owner_text_id();
    assert!(en.contains("last 3 of 20 entries"), "{en}");
    assert!(id.contains("3 dari 20 entri"), "{id}");
    let banned = ["hash", "merkle", "anchor", "chain", "seq", "json", "sha"];
    let all = [
        en,
        id,
        NO_EVIDENCE_EN.to_string(),
        NO_EVIDENCE_ID.to_string(),
        TailVerdict::Intact.owner_text_en(),
        TailVerdict::Intact.owner_text_id(),
    ];
    for text in all {
        let lower = text.to_lowercase();
        for word in banned {
            assert!(!lower.contains(word), "{word} in: {text}");
        }
        assert!(!text.contains('\u{2014}'), "em dash in: {text}");
    }
}
