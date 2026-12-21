//! T-CT-802: the held approval card for one audited version, and its passkey switch.
//!
//! Every value is invented. No clock, network or model is used.

use reeve_control::approval_hold::{ApprovalHolds, HoldState, DEADLINE_SECS};
use reeve_control::approval_settlement::Settlements;
use reeve_control::clarify::explain_label;
use reeve_control::cost_card::{CostBlock, CostInput, Estimate, Source};
use reeve_control::p2_card::{approve_label, build, check_card, P2Block, P2Card, P2Input};
use reeve_control::proof_badge::BadgeBlock;
use reeve_control::version_summary::{summarize, Summary, SummaryError};
use reeve_receipts::{Entry, Ledger, MemoryStore, PiiScanner};
use reeve_verify::ledger_bridge::OwnerDecision;
use reeve_verify::{append_audit, AuditResult, Lang};
use reeve_workflow::copy::{contains_jargon, Bill};
use reeve_workflow::predicates::Predicate;
use reeve_workflow::recipe::TriggerBlock;
use reeve_workflow::triggers::Trigger;

const T: u64 = 1_800_000_000;
const V1: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const V2: &str = "2222222222222222222222222222222222222222222222222222222222222222";
const LANGS: [Lang; 2] = [Lang::English, Lang::Indonesian];

fn block() -> TriggerBlock {
    TriggerBlock {
        trigger: Trigger::Schedule {
            interval_minutes: 1440,
            minute_wib: 480,
        },
        all: vec![Predicate::Unpaid, Predicate::ThreeDaysBefore],
    }
}

fn summary(hash: &str, lang: Lang) -> Summary {
    summarize(hash, &block(), Bill::Rent, lang).expect("summary")
}

fn ledger() -> Ledger<MemoryStore> {
    Ledger::open(MemoryStore::default()).expect("open")
}

fn scanner() -> PiiScanner {
    PiiScanner::new(["K03"])
}

fn checked(hash: &str, passed: bool, score: u8) -> Vec<Entry> {
    let mut l = ledger();
    append_audit(
        &mut l,
        &scanner(),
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
    l.store().stored.clone()
}

fn held(hash: &str) -> ApprovalHolds {
    let mut h = ApprovalHolds::in_memory();
    h.hold("rent-reminders", hash, Some(T)).expect("hold");
    h
}

fn free() -> CostInput {
    CostInput::free_code()
}

struct World {
    entries: Vec<Entry>,
    holds: ApprovalHolds,
    summary: Summary,
}

fn world(lang: Lang) -> World {
    World {
        entries: checked(V1, true, 100),
        holds: held(V1),
        summary: summary(V1, lang),
    }
}

fn make(w: &World, cost: CostInput, now: Option<u64>, lang: Lang) -> Result<P2Card, P2Block> {
    build(P2Input {
        version_hash: V1,
        summary: &w.summary,
        entries: &w.entries,
        planted: 6,
        cost,
        holds: &w.holds,
        now,
        lang,
    })
}

#[test]
fn an_audited_version_makes_one_card_with_every_field() {
    for lang in LANGS {
        let w = world(lang);
        let c = make(&w, free(), Some(T + 60), lang).expect("card");
        assert!(!c.question.is_empty());
        assert!(c.summary.len() >= 3, "{:?}", c.summary);
        assert!(c.summary[0].contains("WIB"));
        assert_eq!(c.proof.len(), 2);
        assert!(c.proof[1].contains("6"));
        assert!(c.cost.iter().any(|l| l.contains("Rp0")));
        assert!(!c.default_line.is_empty());
        assert!(!c.undo_line.is_empty());
        assert_eq!(c.deadline, T + DEADLINE_SECS);
        assert!(c.all_fields_render());
        assert!(c.passkey_enabled());
        assert!(check_card(&c).is_empty(), "{:?}", check_card(&c));
    }
}

#[test]
fn the_options_are_two_to_four_with_one_recommended_and_the_shared_explain_label() {
    for lang in LANGS {
        let w = world(lang);
        let c = make(&w, free(), Some(T), lang).unwrap();
        assert!((2..=4).contains(&c.options.len()));
        assert_eq!(c.options.iter().filter(|o| o.recommended).count(), 1);
        assert_eq!(c.options[0].label, approve_label(lang));
        assert!(c.options[0].recommended);
        assert!(c.options.iter().any(|o| o.label == explain_label(lang)));
    }
}

#[test]
fn the_default_says_nothing_runs_and_matches_the_hold_deadline() {
    let en = make(&world(Lang::English), free(), Some(T), Lang::English).unwrap();
    assert!(en.default_line.contains("nothing runs"));
    assert!(en.default_line.contains("24 hours"));
    assert_eq!(DEADLINE_SECS, 24 * 3600);
    let id = make(&world(Lang::Indonesian), free(), Some(T), Lang::Indonesian).unwrap();
    assert!(id.default_line.contains("24 jam"));
}

#[test]
fn the_undo_line_says_every_reminder_still_asks_first() {
    let en = make(&world(Lang::English), free(), Some(T), Lang::English).unwrap();
    assert!(en.undo_line.contains("waits for your OK"));
    let id = make(&world(Lang::Indonesian), free(), Some(T), Lang::Indonesian).unwrap();
    assert!(id.undo_line.contains("menunggu persetujuan"));
}

#[test]
fn the_passkey_stays_off_until_every_p2_field_renders() {
    for lang in LANGS {
        let w = world(lang);
        let ok = make(&w, free(), Some(T), lang).unwrap();
        assert!(ok.passkey_enabled());

        let mut c = ok.clone();
        c.question = "  ".into();
        assert!(!c.passkey_enabled(), "question");

        let mut c = ok.clone();
        c.summary.clear();
        assert!(!c.passkey_enabled(), "summary");

        let mut c = ok.clone();
        c.summary[1] = String::new();
        assert!(!c.passkey_enabled(), "a blank summary line");

        let mut c = ok.clone();
        c.proof.clear();
        assert!(!c.passkey_enabled(), "proof");

        let mut c = ok.clone();
        c.cost.clear();
        assert!(!c.passkey_enabled(), "cost");

        let mut c = ok.clone();
        c.options.truncate(1);
        assert!(!c.passkey_enabled(), "options");

        let mut c = ok.clone();
        c.default_line = String::new();
        assert!(!c.passkey_enabled(), "default");

        let mut c = ok.clone();
        c.undo_line = " ".into();
        assert!(!c.passkey_enabled(), "undo");

        let mut c = ok.clone();
        for o in &mut c.options {
            o.recommended = false;
        }
        assert!(!c.passkey_enabled(), "no recommended option");
        assert!(!check_card(&c).is_empty());

        let mut c = ok.clone();
        c.options.retain(|o| o.label != approve_label(lang));
        assert!(!c.passkey_enabled(), "no passkey option");
    }
}

#[test]
fn a_failed_check_shows_the_card_but_keeps_the_passkey_off() {
    for lang in LANGS {
        let mut w = world(lang);
        w.entries = checked(V1, false, 50);
        let c = make(&w, free(), Some(T), lang).expect("card");
        assert!(c.all_fields_render());
        assert!(!c.passkey_enabled());
        assert!(!c.options[0].recommended);
        assert!(c.options[1].recommended, "Not yet is recommended");
        assert!(check_card(&c).is_empty(), "{:?}", check_card(&c));
    }
}

#[test]
fn a_cost_above_the_cap_keeps_the_passkey_off() {
    let over = CostInput {
        estimate: Some(Estimate::Measured {
            rupiah: 50_000,
            source: Source::Model,
        }),
        monthly_cap: Some(10_000),
    };
    for lang in LANGS {
        let w = world(lang);
        let c = make(&w, over, Some(T), lang).expect("card");
        assert!(!c.passkey_enabled());
        assert!(c.options[1].recommended);
        assert!(check_card(&c).is_empty(), "{:?}", check_card(&c));
    }
}

#[test]
fn a_cost_inside_a_paid_cap_turns_the_passkey_on() {
    let fits = CostInput {
        estimate: Some(Estimate::Measured {
            rupiah: 5_000,
            source: Source::Model,
        }),
        monthly_cap: Some(10_000),
    };
    let w = world(Lang::English);
    assert!(make(&w, fits, Some(T), Lang::English)
        .unwrap()
        .passkey_enabled());
}

#[test]
fn a_missing_cost_or_check_makes_no_card() {
    let w = world(Lang::English);
    let no_cost = CostInput {
        estimate: None,
        monthly_cap: Some(0),
    };
    assert_eq!(
        make(&w, no_cost, Some(T), Lang::English),
        Err(P2Block::Cost(CostBlock::MissingEstimate))
    );
    let mut w = world(Lang::English);
    w.entries = checked(V2, true, 100);
    assert_eq!(
        make(&w, free(), Some(T), Lang::English),
        Err(P2Block::Badge(BadgeBlock::NoCheck))
    );
    w.entries = Vec::new();
    assert_eq!(
        make(&w, free(), Some(T), Lang::English),
        Err(P2Block::Badge(BadgeBlock::NoCheck))
    );
}

#[test]
fn a_history_that_does_not_verify_makes_no_card() {
    let mut w = world(Lang::English);
    w.entries[0]
        .fields_mut()
        .insert("score".to_string(), serde_json::json!(10));
    assert_eq!(
        make(&w, free(), Some(T), Lang::English),
        Err(P2Block::Badge(BadgeBlock::BrokenHistory))
    );
}

#[test]
fn a_summary_for_another_version_is_refused() {
    let mut w = world(Lang::English);
    w.summary = summary(V2, Lang::English);
    assert_eq!(
        make(&w, free(), Some(T), Lang::English),
        Err(P2Block::Summary(SummaryError::Stale))
    );
}

#[test]
fn parts_in_another_language_are_refused() {
    let w = world(Lang::English);
    assert_eq!(
        make(&w, free(), Some(T), Lang::Indonesian),
        Err(P2Block::MixedLanguage)
    );
}

#[test]
fn a_version_that_is_not_on_hold_makes_no_card() {
    let mut w = world(Lang::English);
    w.holds = ApprovalHolds::in_memory();
    assert_eq!(
        make(&w, free(), Some(T), Lang::English),
        Err(P2Block::NotHeld)
    );
}

#[test]
fn a_closed_hold_makes_no_card() {
    // Declined.
    let mut w = world(Lang::English);
    let held = std::mem::replace(&mut w.holds, ApprovalHolds::in_memory());
    let settlement = Settlements::open(held, ledger()).unwrap();
    settlement
        .answer(&scanner(), V1, "passkey-1", T + 10, OwnerDecision::Declined)
        .unwrap();
    w.holds = settlement.into_parts().unwrap().0;
    assert_eq!(
        make(&w, free(), Some(T + 20), Lang::English),
        Err(P2Block::NotOpen(HoldState::Declined))
    );

    // Replaced by a newer version of the same rulebook.
    let mut w = world(Lang::English);
    w.holds.hold("rent-reminders", V2, Some(T + 100)).unwrap();
    assert_eq!(
        make(&w, free(), Some(T + 200), Lang::English),
        Err(P2Block::NotOpen(HoldState::Replaced))
    );

    // Parked after the 24 hours.
    let mut w = world(Lang::English);
    let mut l = ledger();
    let service = Settlements::open(w.holds, l).unwrap();
    service.expire(&scanner(), Some(T + DEADLINE_SECS)).unwrap();
    (w.holds, l) = service.into_parts().unwrap();
    drop(l);
    assert_eq!(
        make(&w, free(), Some(T + DEADLINE_SECS + 1), Lang::English),
        Err(P2Block::NotOpen(HoldState::Parked))
    );
}

#[test]
fn past_the_deadline_makes_no_card_even_before_the_sweep() {
    let w = world(Lang::English);
    assert_eq!(
        make(&w, free(), Some(T + DEADLINE_SECS), Lang::English),
        Err(P2Block::PastDeadline)
    );
    assert!(make(&w, free(), Some(T + DEADLINE_SECS - 1), Lang::English).is_ok());
}

#[test]
fn no_clock_makes_no_card() {
    let w = world(Lang::English);
    assert_eq!(make(&w, free(), None, Lang::English), Err(P2Block::NoClock));
}

#[test]
fn a_card_for_another_version_is_refused_when_shown() {
    let w = world(Lang::English);
    let c = make(&w, free(), Some(T), Lang::English).unwrap();
    assert!(c.show(V1).is_ok());
    assert_eq!(c.show(V2), Err(P2Block::Stale));
}

#[test]
fn every_block_has_a_plain_message_in_both_languages() {
    let blocks = [
        P2Block::NotHeld,
        P2Block::NotOpen(HoldState::Declined),
        P2Block::PastDeadline,
        P2Block::NoClock,
        P2Block::Stale,
        P2Block::MixedLanguage,
        P2Block::Summary(SummaryError::Stale),
        P2Block::Badge(BadgeBlock::NoCheck),
        P2Block::Cost(CostBlock::MissingEstimate),
    ];
    for b in blocks {
        for lang in LANGS {
            let m = b.owner_message(lang);
            assert!(!m.is_empty());
            assert_eq!(contains_jargon(m), None, "{m}");
        }
    }
}

#[test]
fn the_card_text_has_no_technical_or_internal_words() {
    for lang in LANGS {
        let w = world(lang);
        let c = make(&w, free(), Some(T), lang).unwrap();
        assert_eq!(contains_jargon(&c.text()), None);
        let lower = c.text().to_lowercase();
        let words: Vec<&str> = lower.split(|ch: char| !ch.is_alphanumeric()).collect();
        for w in [
            "audit", "builder", "hash", "ledger", "receipt", "sandbox", "agent",
        ] {
            assert!(!words.contains(&w), "{w}");
        }
    }
}

#[test]
fn check_card_finds_a_jargon_word_and_a_long_question() {
    let w = world(Lang::English);
    let mut c = make(&w, free(), Some(T), Lang::English).unwrap();
    c.undo_line = "Reminders go out as a webhook.".into();
    assert!(!check_card(&c).is_empty());
    let mut c = make(&w, free(), Some(T), Lang::English).unwrap();
    c.question = "Please decide whether you would like to turn on this very long version of all of your rules today right now".into();
    assert!(!check_card(&c).is_empty());
}
