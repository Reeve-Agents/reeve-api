//! T-VF-813: the proof badge shows the count read from the ledger audit receipt, never typed text.

use reeve_control::proof_badge::{badge, check_badge, BadgeBlock, LABEL_EN, LABEL_ID};
use reeve_receipts::{Body, Entry, Ledger, MemoryStore, PiiScanner};
use reeve_verify::{append_audit, AuditResult, Lang};

const V1: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const V2: &str = "2222222222222222222222222222222222222222222222222222222222222222";

fn ledger() -> Ledger<MemoryStore> {
    Ledger::open(MemoryStore::default()).expect("open")
}

fn add(l: &mut Ledger<MemoryStore>, hash: &str, passed: bool, score: u8) {
    append_audit(
        l,
        &PiiScanner::new(["K03"]),
        &AuditResult {
            at: "2026-12-21T08:00:00Z",
            run_id: "run-1",
            version_hash: hash,
            passed,
            score,
            counts: None,
            suite_version: None,
        },
    )
    .expect("append");
}

fn entries(l: &Ledger<MemoryStore>) -> Vec<Entry> {
    l.store().stored.clone()
}

#[test]
fn shows_label_and_count_from_the_receipt() {
    let mut l = ledger();
    add(&mut l, V1, true, 100);
    let b = badge(&entries(&l), V1, 6, Lang::English).expect("badge");
    assert_eq!(b.text()[0], "Checked by a separate Reeve checker");
    assert_eq!(b.text()[0], LABEL_EN);
    assert!(b.text()[1].contains("caught 6 of 6"), "{:?}", b.text());
    assert!(b.may_approve());
}

#[test]
fn count_follows_the_ledger_not_a_constant() {
    for (planted, caught) in [(4u32, 3u32), (5, 2), (8, 5), (10, 7), (3, 1)] {
        let score = (u64::from(caught) * 100 / u64::from(planted)) as u8;
        let mut l = ledger();
        add(&mut l, V1, false, score);
        let b = badge(&entries(&l), V1, planted, Lang::English).expect("badge");
        assert_eq!(b.caught, caught);
        assert!(
            b.text()[1].contains(&format!("caught {caught} of {planted}")),
            "{:?}",
            b.text()
        );
        assert!(!b.may_approve());
        assert!(b.text()[1].contains("do not approve yet"));
    }
}

#[test]
fn indonesian_copy_has_the_same_count() {
    let mut l = ledger();
    add(&mut l, V1, true, 100);
    let b = badge(&entries(&l), V1, 6, Lang::Indonesian).expect("badge");
    assert_eq!(b.text()[0], LABEL_ID);
    assert!(b.text()[1].contains("menangkap 6 dari 6"), "{:?}", b.text());
}

#[test]
fn newest_result_for_the_version_is_shown() {
    let mut l = ledger();
    add(&mut l, V1, false, 50);
    add(&mut l, V2, true, 100);
    add(&mut l, V1, true, 100);
    let b = badge(&entries(&l), V1, 4, Lang::English).expect("badge");
    assert_eq!(b.caught, 4);
    assert!(b.passed);
    // The other version keeps its own result.
    let other = badge(&entries(&l), V2, 4, Lang::English).expect("badge");
    assert_eq!(other.seq, 1);
}

#[test]
fn no_check_means_no_badge() {
    let l = ledger();
    assert_eq!(
        badge(&entries(&l), V1, 4, Lang::English),
        Err(BadgeBlock::NoCheck)
    );
    let mut l = ledger();
    add(&mut l, V2, true, 100);
    assert_eq!(
        badge(&entries(&l), V1, 4, Lang::English),
        Err(BadgeBlock::NoCheck)
    );
}

#[test]
fn tampered_history_shows_no_badge() {
    let mut l = ledger();
    add(&mut l, V1, false, 50);
    let mut e = entries(&l);
    // Someone edits the saved score upward to make the count look better.
    e[0].fields_mut()
        .insert("score".to_string(), serde_json::json!(100));
    assert_eq!(
        badge(&e, V1, 4, Lang::English),
        Err(BadgeBlock::BrokenHistory)
    );
}

#[test]
fn receipt_without_score_shows_no_count() {
    let mut l = ledger();
    l.append(&Body::Receipt {
        at: "2026-12-21T08:00:00Z".into(),
        receipt_hash: V1.into(),
        run_id: "run-1".into(),
        verdict: "pass".into(),
        score: None,
        position: Some("Auditor".into()),
        planted: None,
        caught: None,
        suite_version: None,
    })
    .expect("append");
    assert_eq!(
        badge(&entries(&l), V1, 4, Lang::English),
        Err(BadgeBlock::NoScore)
    );
}

#[test]
fn receipt_from_someone_else_is_not_a_check() {
    let mut l = ledger();
    l.append(&Body::Receipt {
        at: "2026-12-21T08:00:00Z".into(),
        receipt_hash: V1.into(),
        run_id: "run-1".into(),
        verdict: "pass".into(),
        score: Some(100),
        position: Some("Builder".into()),
        planted: None,
        caught: None,
        suite_version: None,
    })
    .expect("append");
    assert_eq!(
        badge(&entries(&l), V1, 4, Lang::English),
        Err(BadgeBlock::NoCheck)
    );
}

#[test]
fn nothing_planted_or_inexact_count_is_refused() {
    let mut l = ledger();
    add(&mut l, V1, false, 33);
    // 3 planted: caught 1 gives 33, exact.
    assert_eq!(badge(&entries(&l), V1, 3, Lang::English).unwrap().caught, 1);
    // 4 planted: no whole count gives 33.
    assert_eq!(
        badge(&entries(&l), V1, 4, Lang::English),
        Err(BadgeBlock::CountNotExact)
    );
    assert_eq!(
        badge(&entries(&l), V1, 0, Lang::English),
        Err(BadgeBlock::NothingPlanted)
    );
    // 200 planted: two counts give the same score, so it is not exact.
    let mut l = ledger();
    add(&mut l, V1, false, 1);
    assert_eq!(
        badge(&entries(&l), V1, 200, Lang::English),
        Err(BadgeBlock::CountNotExact)
    );
}

#[test]
fn pass_with_missing_catches_is_refused() {
    let mut l = ledger();
    add(&mut l, V1, true, 75);
    assert_eq!(
        badge(&entries(&l), V1, 4, Lang::English),
        Err(BadgeBlock::Disagrees)
    );
}

#[test]
fn stale_badge_is_refused_after_a_new_result() {
    let mut l = ledger();
    add(&mut l, V1, false, 50);
    let b = badge(&entries(&l), V1, 4, Lang::English).expect("badge");
    assert!(b.show(&entries(&l)).is_ok());
    add(&mut l, V1, true, 100);
    assert_eq!(b.show(&entries(&l)), Err(BadgeBlock::Stale));
}

#[test]
fn planted_hardcoded_count_is_caught() {
    let mut l = ledger();
    add(&mut l, V1, false, 50);
    let mut b = badge(&entries(&l), V1, 4, Lang::English).expect("badge");
    assert!(check_badge(&b).is_empty());
    // A card that prints a fixed "4 of 4" while the ledger says 2 of 4.
    b.result_line = "The checker added 4 test mistakes on purpose and caught 4 of 4.".into();
    assert_eq!(b.show(&entries(&l)), Err(BadgeBlock::Stale));
    b.caught = 2;
    b.result_line = "All good.".into();
    assert!(!check_badge(&b).is_empty());
}

#[test]
fn planted_internal_words_and_title_change_are_caught() {
    let mut l = ledger();
    add(&mut l, V1, true, 100);
    let good = badge(&entries(&l), V1, 4, Lang::English).expect("badge");
    for bad in [
        "Audit receipt: caught 4 of 4",
        "Ledger says caught 4 of 4",
        "Hash ok, caught 4 of 4",
    ] {
        let mut b = good.clone();
        b.result_line = bad.to_string();
        assert!(!check_badge(&b).is_empty(), "{bad}");
    }
    let mut b = good.clone();
    b.label = "Looks fine".into();
    assert!(!check_badge(&b).is_empty());
}

#[test]
fn every_message_is_plain_in_both_languages() {
    let all = [
        BadgeBlock::NoCheck,
        BadgeBlock::BrokenHistory,
        BadgeBlock::NoScore,
        BadgeBlock::NothingPlanted,
        BadgeBlock::CountNotExact,
        BadgeBlock::Disagrees,
        BadgeBlock::Stale,
    ];
    for b in all {
        for lang in [Lang::English, Lang::Indonesian] {
            let m = b.owner_message(lang);
            let low = m.to_lowercase();
            for w in [
                "audit", "builder", "hash", "ledger", "receipt", "sandbox", "agent",
            ] {
                assert!(!low.contains(w), "{b:?} {lang:?}: {m}");
            }
            assert_eq!(reeve_workflow::copy::contains_jargon(m), None, "{m}");
        }
    }
}

#[test]
fn all_built_badges_pass_the_checks_in_both_languages() {
    for lang in [Lang::English, Lang::Indonesian] {
        for (passed, score) in [(true, 100u8), (false, 50)] {
            let mut l = ledger();
            add(&mut l, V1, passed, score);
            let b = badge(&entries(&l), V1, 4, lang).expect("badge");
            assert!(check_badge(&b).is_empty(), "{:?}", check_badge(&b));
        }
    }
}

fn add_counts(
    l: &mut Ledger<MemoryStore>,
    hash: &str,
    passed: bool,
    score: u8,
    counts: Option<(u32, u32)>,
) {
    append_audit(
        l,
        &PiiScanner::new(["K03"]),
        &AuditResult {
            at: "2026-12-21T08:00:00Z",
            run_id: "run-1",
            version_hash: hash,
            passed,
            score,
            counts,
            suite_version: None,
        },
    )
    .expect("append");
}

#[test]
fn raw_count_is_read_directly_even_above_100_planted() {
    let mut l = ledger();
    // 250 planted, 248 caught: the score alone (99) fits several counts.
    add_counts(&mut l, V1, false, 99, Some((250, 248)));
    let b = badge(&entries(&l), V1, 0, Lang::English).expect("badge");
    assert_eq!((b.planted, b.caught), (250, 248));
    assert!(b.result_line.contains("caught 248 of 250"));
    assert!(!b.may_approve());
    assert!(b.show(&entries(&l)).is_ok());
}

#[test]
fn raw_count_wins_over_the_number_the_caller_passes() {
    let mut l = ledger();
    add_counts(&mut l, V1, true, 100, Some((6, 6)));
    let b = badge(&entries(&l), V1, 9, Lang::English).expect("badge");
    assert_eq!((b.planted, b.caught), (6, 6));
    assert!(b.may_approve());
}

#[test]
fn old_receipt_without_counts_still_reads_through_the_score() {
    let mut l = ledger();
    add_counts(&mut l, V1, true, 100, None);
    let b = badge(&entries(&l), V1, 5, Lang::English).expect("badge");
    assert_eq!((b.planted, b.caught), (5, 5));
    // Above 100 planted the old way stays refused.
    let mut l = ledger();
    add_counts(&mut l, V1, false, 1, None);
    assert_eq!(
        badge(&entries(&l), V1, 200, Lang::English),
        Err(BadgeBlock::CountNotExact)
    );
}

#[test]
fn zero_planted_in_the_receipt_is_nothing_to_count() {
    let mut l = ledger();
    add_counts(&mut l, V1, false, 0, Some((0, 0)));
    assert_eq!(
        badge(&entries(&l), V1, 4, Lang::English),
        Err(BadgeBlock::NothingPlanted)
    );
}

#[test]
fn score_that_disagrees_with_the_saved_count_is_refused() {
    let mut l = ledger();
    // 3 of 4 is 75, not 90.
    add_counts(&mut l, V1, false, 90, Some((4, 3)));
    assert_eq!(
        badge(&entries(&l), V1, 4, Lang::English),
        Err(BadgeBlock::Disagrees)
    );
}

#[test]
fn pass_with_missing_catches_in_the_saved_count_is_refused() {
    let mut l = ledger();
    add_counts(&mut l, V1, true, 75, Some((4, 3)));
    assert_eq!(
        badge(&entries(&l), V1, 4, Lang::English),
        Err(BadgeBlock::Disagrees)
    );
}

#[test]
fn tampered_count_breaks_the_history() {
    let mut l = ledger();
    add_counts(&mut l, V1, true, 100, Some((6, 6)));
    let mut e = entries(&l);
    e[0].fields_mut()
        .insert("caught".to_string(), serde_json::json!(5));
    assert_eq!(
        badge(&e, V1, 6, Lang::English),
        Err(BadgeBlock::BrokenHistory)
    );
}
