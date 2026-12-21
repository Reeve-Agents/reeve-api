//! T-DC-900: Explain first decision data (F-DC-03, SEQ-DC-03).
//!
//! Synthetic data and fixed Unix clocks only. No network, screen or model is used.

use reeve_control::approval_hold::{ApprovalHolds, Hold, HoldState, DEADLINE_SECS};
use reeve_control::clarify::explain_label;
use reeve_control::cost_card::{CostInput, Estimate, Source};
use reeve_control::daily_view::Owned;
use reeve_control::decision_inbox::{
    build as build_inbox, AccessScope, InboxHold, InboxInput, ItemStatus,
};
use reeve_control::explain_first::{build, check_view, hold_unchanged, ExplainBlock, ExplainInput};
use reeve_control::p2_card::{approve_label, build as build_card, P2Card, P2Input};
use reeve_control::role::Role;
use reeve_control::version_summary::summarize;
use reeve_receipts::{Entry, Ledger, MemoryStore, PiiScanner};
use reeve_verify::{append_audit, AuditResult, Lang};
use reeve_workflow::copy::Bill;
use reeve_workflow::predicates::Predicate;
use reeve_workflow::recipe::TriggerBlock;
use reeve_workflow::triggers::Trigger;

const T: u64 = 1_800_000_000;
const ME: &str = "owner-1";
const V1: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const V2: &str = "2222222222222222222222222222222222222222222222222222222222222222";
const LANGS: [Lang; 2] = [Lang::English, Lang::Indonesian];

fn entries(hash: &str, passed: bool, score: u8) -> Vec<Entry> {
    let mut l = Ledger::open(MemoryStore::default()).expect("open");
    append_audit(
        &mut l,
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
    l.store().stored.clone()
}

fn card(
    holds: &ApprovalHolds,
    hash: &str,
    bill: Bill,
    lang: Lang,
    passed: bool,
    cost: CostInput,
) -> P2Card {
    let block = TriggerBlock {
        trigger: Trigger::Schedule {
            interval_minutes: 1440,
            minute_wib: 480,
        },
        all: vec![Predicate::Unpaid, Predicate::ThreeDaysBefore],
    };
    let sum = summarize(hash, &block, bill, lang).expect("summary");
    build_card(P2Input {
        version_hash: hash,
        summary: &sum,
        entries: &entries(hash, passed, if passed { 100 } else { 50 }),
        planted: 6,
        cost,
        holds,
        now: Some(T + 60),
        lang,
    })
    .expect("card")
}

fn synthetic_hold(rulebook: &str, hash: &str, state: HoldState, lang: Lang) -> Owned<InboxHold> {
    let (question, summary, impact, risk, explain) = match lang {
        Lang::English => (
            format!("Approve {rulebook}?"),
            format!("Send {rulebook} on schedule after your approval."),
            "Customers receive scheduled reminders once approved.",
            "A wrong rule could send an unwanted message.",
            "Reeve prepares each message and waits for your approval first.",
        ),
        Lang::Indonesian => (
            format!("Setujui {rulebook}?"),
            format!("Kirim {rulebook} sesuai jadwal setelah Anda menyetujui."),
            "Pelanggan menerima pengingat terjadwal setelah disetujui.",
            "Aturan yang keliru bisa mengirim pesan yang tidak diinginkan.",
            "Reeve menyiapkan tiap pesan dan menunggu persetujuan Anda dulu.",
        ),
    };
    Owned::new(
        ME,
        InboxHold {
            hold: Hold {
                rulebook_id: rulebook.to_string(),
                version_hash: hash.to_string(),
                held_at: T,
                deadline: T + DEADLINE_SECS,
                state,
                reminded: false,
            },
            lang,
            question,
            summary,
            impact: impact.to_string(),
            risk: risk.to_string(),
            cost: "Rp0".to_string(),
            explain_first: explain.to_string(),
            checks_passed: true,
            version_changed: false,
            access: AccessScope::AllRoles,
        },
    )
}

#[test]
fn explain_first_keeps_options_recommendation_and_hold_unchanged_in_both_languages() {
    for lang in LANGS {
        let mut holds = ApprovalHolds::in_memory();
        let hold_before = holds.hold("invoice-reminders", V1, Some(T)).expect("hold");
        let card = card(
            &holds,
            V1,
            Bill::Invoice,
            lang,
            true,
            CostInput::free_code(),
        );
        let inbox_items = [Owned::new(
            ME,
            InboxHold::from_card(hold_before.clone(), &card, AccessScope::OwnerAndManager),
        )];
        let inbox_before = build_inbox(InboxInput {
            owner: ME,
            role: Role::Owner,
            lang,
            now: Some(T + 60),
            holds: &inbox_items,
        })
        .expect("inbox");

        let view = build(ExplainInput {
            inbox: &inbox_before,
            version_hash: V1,
            card: Some(&card),
            hold: Some(&hold_before),
        })
        .expect("explain");

        assert!(!view.settled);
        assert!(view.can_approve);
        assert_eq!(view.hold_state, HoldState::Open);
        assert!((2..=4).contains(&view.review_prompt.options.len()));
        assert!((2..=4).contains(&view.decision_options.len()));
        assert_eq!(
            view.review_prompt
                .options
                .iter()
                .filter(|o| o.recommended)
                .count(),
            1
        );
        assert_eq!(
            view.decision_options
                .iter()
                .filter(|o| o.recommended)
                .count(),
            1
        );
        assert!(!view
            .review_prompt
            .options
            .iter()
            .any(|o| o.label == explain_label(lang) && o.recommended));
        assert!(!view
            .decision_options
            .iter()
            .any(|o| o.label == explain_label(lang) && o.recommended));
        assert_eq!(view.decision_options, card.options);
        assert!(hold_unchanged(&hold_before, holds.get(V1).unwrap()));
        assert!(check_view(&view).is_empty(), "{:?}", check_view(&view));
    }
}

#[test]
fn failed_checks_missing_clock_and_closed_holds_never_gain_approval() {
    for lang in LANGS {
        let mut holds = ApprovalHolds::in_memory();
        let hold = holds
            .hold("subscription-notices", V1, Some(T))
            .expect("hold");
        let blocked_card = card(
            &holds,
            V1,
            Bill::Bill,
            lang,
            false,
            CostInput {
                estimate: Some(Estimate::Measured {
                    rupiah: 50_000,
                    source: Source::Model,
                }),
                monthly_cap: Some(10_000),
            },
        );
        let held_items = [Owned::new(
            ME,
            InboxHold::from_card(hold.clone(), &blocked_card, AccessScope::OwnerAndManager),
        )];

        let no_clock_inbox = build_inbox(InboxInput {
            owner: ME,
            role: Role::Owner,
            lang,
            now: None,
            holds: &held_items,
        })
        .expect("no clock inbox");
        let blocked_view = build(ExplainInput {
            inbox: &no_clock_inbox,
            version_hash: V1,
            card: Some(&blocked_card),
            hold: Some(&hold),
        })
        .expect("blocked explain");
        assert!(!blocked_view.can_approve && !blocked_view.settled);
        assert!(!blocked_view
            .decision_options
            .iter()
            .any(|o| o.label == approve_label(lang) && o.recommended));
        assert!(check_view(&blocked_view).is_empty());

        for (state, expected_status) in [
            (HoldState::Declined, ItemStatus::Declined),
            (HoldState::Parked, ItemStatus::Expired),
        ] {
            let closed_items = [synthetic_hold("marketing-posts", V2, state, lang)];
            let closed_inbox = build_inbox(InboxInput {
                owner: ME,
                role: Role::Owner,
                lang,
                now: Some(T + 120),
                holds: &closed_items,
            })
            .expect("closed inbox");
            let closed_view = build(ExplainInput {
                inbox: &closed_inbox,
                version_hash: V2,
                card: None,
                hold: Some(&closed_items[0].item.hold),
            })
            .expect("closed explain");
            assert!(!closed_view.can_approve && !closed_view.settled);
            assert_eq!(closed_view.status, expected_status);
            assert_eq!(closed_view.hold_state, state);
            assert_eq!(closed_view.decision_options.len(), 2);
            assert!(hold_unchanged(
                &closed_items[0].item.hold,
                &closed_items[0].item.hold
            ));
            assert!(check_view(&closed_view).is_empty());
        }
    }
}

#[test]
fn staff_and_viewers_read_explanation_without_decision_options() {
    for role in [Role::Staff, Role::Viewer] {
        for lang in LANGS {
            let items = [synthetic_hold(
                "invoice-reminders",
                V1,
                HoldState::Open,
                lang,
            )];
            let inbox = build_inbox(InboxInput {
                owner: ME,
                role,
                lang,
                now: Some(T + 60),
                holds: &items,
            })
            .expect("inbox");
            let view = build(ExplainInput {
                inbox: &inbox,
                version_hash: V1,
                card: None,
                hold: Some(&items[0].item.hold),
            })
            .expect("staff explain");
            assert!(!view.settled && !view.can_approve);
            assert!(view.decision_options.is_empty());
            assert!(view.role_note.is_some());
            assert_eq!(view.review_prompt.options.len(), 3);
            assert!(check_view(&view).is_empty(), "{:?}", check_view(&view));
        }
    }
}

#[test]
fn changed_action_unavailable_explanation_and_mismatches_fail_closed() {
    let mut holds = ApprovalHolds::in_memory();
    let hold_v1 = holds.hold("invoice-reminders", V1, Some(T)).expect("hold");
    let card_v1 = card(
        &holds,
        V1,
        Bill::Invoice,
        Lang::English,
        true,
        CostInput::free_code(),
    );

    let items_v2 = [synthetic_hold(
        "invoice-reminders",
        V2,
        HoldState::Open,
        Lang::English,
    )];
    let inbox_v2 = build_inbox(InboxInput {
        owner: ME,
        role: Role::Owner,
        lang: Lang::English,
        now: Some(T + 60),
        holds: &items_v2,
    })
    .expect("inbox v2");
    assert_eq!(
        build(ExplainInput {
            inbox: &inbox_v2,
            version_hash: V2,
            card: Some(&card_v1),
            hold: None,
        }),
        Err(ExplainBlock::ActionChanged)
    );
    assert_eq!(
        build(ExplainInput {
            inbox: &inbox_v2,
            version_hash: V2,
            card: None,
            hold: Some(&hold_v1),
        }),
        Err(ExplainBlock::ActionChanged)
    );

    let mut missing_explain =
        synthetic_hold("invoice-reminders", V1, HoldState::Open, Lang::English);
    missing_explain.item.explain_first = "   ".to_string();
    let inbox_missing = build_inbox(InboxInput {
        owner: ME,
        role: Role::Owner,
        lang: Lang::English,
        now: Some(T + 60),
        holds: &[missing_explain],
    })
    .expect("inbox missing");
    assert_eq!(
        build(ExplainInput {
            inbox: &inbox_missing,
            version_hash: V1,
            card: None,
            hold: None,
        }),
        Err(ExplainBlock::Unavailable)
    );

    let card_id = card(
        &holds,
        V1,
        Bill::Invoice,
        Lang::Indonesian,
        true,
        CostInput::free_code(),
    );
    let items_en = [synthetic_hold(
        "invoice-reminders",
        V1,
        HoldState::Open,
        Lang::English,
    )];
    let inbox_en = build_inbox(InboxInput {
        owner: ME,
        role: Role::Owner,
        lang: Lang::English,
        now: Some(T + 60),
        holds: &items_en,
    })
    .expect("inbox en");
    assert_eq!(
        build(ExplainInput {
            inbox: &inbox_en,
            version_hash: V1,
            card: Some(&card_id),
            hold: None,
        }),
        Err(ExplainBlock::WrongLanguage)
    );
    assert_eq!(
        build(ExplainInput {
            inbox: &inbox_en,
            version_hash: V2,
            card: None,
            hold: None,
        }),
        Err(ExplainBlock::NotFound)
    );
    let mut empty_owner = inbox_en.clone();
    empty_owner.owner = " ".to_string();
    assert_eq!(
        build(ExplainInput {
            inbox: &empty_owner,
            version_hash: V1,
            card: None,
            hold: None,
        }),
        Err(ExplainBlock::NoOwner)
    );
    for lang in LANGS {
        assert!(!ExplainBlock::ActionChanged.owner_message(lang).is_empty());
        assert!(!ExplainBlock::Unavailable.owner_message(lang).is_empty());
    }
}

#[test]
fn check_view_catches_planted_defects() {
    let items = [synthetic_hold(
        "invoice-reminders",
        V1,
        HoldState::Parked,
        Lang::English,
    )];
    let inbox = build_inbox(InboxInput {
        owner: ME,
        role: Role::Owner,
        lang: Lang::English,
        now: Some(T + 60),
        holds: &items,
    })
    .expect("inbox");
    let mut bad = build(ExplainInput {
        inbox: &inbox,
        version_hash: V1,
        card: None,
        hold: Some(&items[0].item.hold),
    })
    .expect("view");
    bad.settled = true;
    bad.review_prompt.options[0].recommended = false;
    bad.review_prompt.options[2].recommended = true;
    bad.decision_options.pop();
    bad.summary = "Reads the webhook payload.".to_string();

    let errs = check_view(&bad);
    assert!(errs.iter().any(|e| e.contains("never settle")));
    assert!(errs
        .iter()
        .any(|e| e.contains("never recommend Explain first")));
    assert!(errs.iter().any(|e| e.contains("2 to 4 labelled options")));
    assert!(errs.iter().any(|e| e.contains("technical word")));
}
