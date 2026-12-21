//! T-UX-901: decision inbox view model, expiry handling and role access control.
//!
//! Every value is synthetic and clocks are fixed Unix seconds. No screen, network or model is used.

use reeve_control::approval_hold::{ApprovalHolds, Hold, HoldState, DEADLINE_SECS};
use reeve_control::cost_card::CostInput;
use reeve_control::daily_view::Owned;
use reeve_control::decision_inbox::{
    build, check_view, headings, AccessScope, DecisionInboxView, InboxAction, InboxBlock,
    InboxHold, InboxInput, ItemStatus,
};
use reeve_control::p2_card::{build as build_card, P2Input};
use reeve_control::role::Role;
use reeve_control::version_summary::summarize;
use reeve_receipts::{Ledger, MemoryStore, PiiScanner};
use reeve_verify::{append_audit, AuditResult, Lang};
use reeve_workflow::copy::Bill;
use reeve_workflow::predicates::Predicate;
use reeve_workflow::recipe::TriggerBlock;
use reeve_workflow::triggers::Trigger;

const T: u64 = 1_800_000_000;
const ME: &str = "owner-1";
const OTHER: &str = "owner-2";
const LANGS: [Lang; 2] = [Lang::English, Lang::Indonesian];
const V1: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const V2: &str = "2222222222222222222222222222222222222222222222222222222222222222";
const V3: &str = "3333333333333333333333333333333333333333333333333333333333333333";
const V4: &str = "4444444444444444444444444444444444444444444444444444444444444444";
const V5: &str = "5555555555555555555555555555555555555555555555555555555555555555";

fn item(
    rulebook: &str,
    hash: &str,
    held_at: u64,
    state: HoldState,
    lang: Lang,
    access: AccessScope,
) -> Owned<InboxHold> {
    let (question, summary, impact, risk, explain_first) = match lang {
        Lang::English => (
            format!("Approve {rulebook}?"),
            format!("Run {rulebook} automatically on schedule."),
            "Customers receive scheduled updates after approval.",
            "A wrong rule could send an unwanted message.",
            "Reeve checks every rule before asking you to approve.",
        ),
        Lang::Indonesian => (
            format!("Setujui {rulebook}?"),
            format!("Jalankan {rulebook} otomatis sesuai jadwal."),
            "Pelanggan menerima pembaruan terjadwal setelah disetujui.",
            "Aturan yang keliru dapat mengirim pesan yang tidak diinginkan.",
            "Reeve memeriksa setiap aturan sebelum meminta persetujuan Anda.",
        ),
    };
    Owned::new(
        ME,
        InboxHold {
            hold: Hold {
                rulebook_id: rulebook.to_string(),
                version_hash: hash.to_string(),
                held_at,
                deadline: held_at + DEADLINE_SECS,
                state,
                reminded: false,
            },
            lang,
            question,
            summary,
            impact: impact.to_string(),
            risk: risk.to_string(),
            cost: "Rp0".to_string(),
            explain_first: explain_first.to_string(),
            checks_passed: true,
            version_changed: false,
            access,
        },
    )
}

fn view(
    role: Role,
    lang: Lang,
    now: Option<u64>,
    holds: &[Owned<InboxHold>],
) -> Result<DecisionInboxView, InboxBlock> {
    build(InboxInput {
        owner: ME,
        role,
        lang,
        now,
        holds,
    })
}

#[test]
fn empty_inbox_is_clean_and_has_no_prompt() {
    for lang in LANGS {
        let v = view(Role::Owner, lang, Some(T), &[]).expect("empty view");
        assert!(v.held.is_empty() && v.declined.is_empty() && v.expired.is_empty());
        assert!(v.prompt.is_none() && v.role_note.is_none());
        assert!(check_view(&v).is_empty(), "{:?}", check_view(&v));
    }
}

#[test]
fn returns_held_declined_and_expired_with_safe_actions_in_both_languages() {
    for lang in LANGS {
        let holds = vec![
            item(
                "invoice-reminders",
                V1,
                T,
                HoldState::Open,
                lang,
                AccessScope::OwnerAndManager,
            ),
            item(
                "late-fees",
                V2,
                T - 1_000,
                HoldState::Declined,
                lang,
                AccessScope::OwnerAndManager,
            ),
            item(
                "subscription-notices",
                V3,
                T - DEADLINE_SECS - 60,
                HoldState::Parked,
                lang,
                AccessScope::OwnerAndManager,
            ),
            item(
                "marketing-posts",
                V4,
                T,
                HoldState::Approved,
                lang,
                AccessScope::OwnerAndManager,
            ),
            item(
                "bill-check",
                V5,
                T,
                HoldState::Replaced,
                lang,
                AccessScope::OwnerAndManager,
            ),
        ];
        let v = view(Role::Owner, lang, Some(T + 60), &holds).expect("mixed view");
        assert_eq!((v.held.len(), v.declined.len(), v.expired.len()), (1, 1, 1));
        assert!(v.held[0].can_approve);
        assert_eq!(
            v.held[0].actions,
            vec![
                InboxAction::Approve,
                InboxAction::Decline,
                InboxAction::RequestChange,
                InboxAction::ExplainFirst
            ]
        );
        for closed in [&v.declined[0], &v.expired[0]] {
            assert!(!closed.can_approve);
            assert_eq!(
                closed.actions,
                vec![InboxAction::RequestNewReview, InboxAction::ExplainFirst]
            );
        }
        assert!(v.prompt.is_some());
        assert!(check_view(&v).is_empty(), "{:?}", check_view(&v));
    }
    assert_ne!(headings(Lang::English), headings(Lang::Indonesian));
    assert_ne!(
        InboxAction::Approve.label(Lang::English),
        InboxAction::Approve.label(Lang::Indonesian)
    );
}

#[test]
fn expiry_boundary_hides_approve_at_24_hours_and_when_clock_missing() {
    let holds = vec![item(
        "invoice-reminders",
        V1,
        T,
        HoldState::Open,
        Lang::English,
        AccessScope::OwnerAndManager,
    )];

    let open = view(
        Role::Owner,
        Lang::English,
        Some(T + DEADLINE_SECS - 1),
        &holds,
    )
    .unwrap();
    assert_eq!(open.held.len(), 1);
    assert!(open.held[0].can_approve && open.held[0].actions.contains(&InboxAction::Approve));

    let at_deadline = view(Role::Owner, Lang::English, Some(T + DEADLINE_SECS), &holds).unwrap();
    assert!(at_deadline.held.is_empty() && at_deadline.prompt.is_none());
    assert_eq!(at_deadline.expired.len(), 1);
    assert_eq!(at_deadline.expired[0].status, ItemStatus::Expired);
    assert!(
        !at_deadline.expired[0].can_approve
            && !at_deadline.expired[0]
                .actions
                .contains(&InboxAction::Approve)
    );
    assert!(check_view(&at_deadline).is_empty());

    let no_clock = view(Role::Owner, Lang::English, None, &holds).unwrap();
    assert_eq!(no_clock.held.len(), 1);
    assert!(
        !no_clock.held[0].can_approve && !no_clock.held[0].actions.contains(&InboxAction::Approve)
    );
    assert!(check_view(&no_clock).is_empty());
}

#[test]
fn staff_and_viewers_see_only_what_their_role_allows() {
    let holds = vec![
        item(
            "owner-fee-rule",
            V1,
            T,
            HoldState::Open,
            Lang::English,
            AccessScope::OwnerAndManager,
        ),
        item(
            "staff-reminder-rule",
            V2,
            T,
            HoldState::Open,
            Lang::English,
            AccessScope::StaffVisible,
        ),
        item(
            "shared-notice-rule",
            V3,
            T,
            HoldState::Open,
            Lang::English,
            AccessScope::AllRoles,
        ),
        item(
            "shared-expired-rule",
            V4,
            T - DEADLINE_SECS,
            HoldState::Parked,
            Lang::English,
            AccessScope::AllRoles,
        ),
    ];
    for role in [Role::Owner, Role::Manager] {
        let v = view(role, Lang::English, Some(T + 60), &holds).unwrap();
        assert_eq!((v.held.len(), v.expired.len()), (3, 1));
        assert!(v.held.iter().all(|i| i.can_approve) && !v.expired[0].can_approve);
        assert!(v.prompt.is_some() && v.role_note.is_none());
    }
    let staff = view(Role::Staff, Lang::English, Some(T + 60), &holds).unwrap();
    let staff_ids: Vec<_> = staff.all_items().map(|i| i.rulebook_id.as_str()).collect();
    assert_eq!(
        staff_ids,
        vec![
            "shared-notice-rule",
            "staff-reminder-rule",
            "shared-expired-rule"
        ]
    );
    assert!(staff.all_items().all(|i| !i.can_approve
        && i.actions == vec![InboxAction::ExplainFirst]
        && !i.actions.iter().any(|a| a.is_decision())));
    assert!(staff.prompt.is_none() && staff.role_note.is_some() && check_view(&staff).is_empty());

    let viewer = view(Role::Viewer, Lang::English, Some(T + 60), &holds).unwrap();
    let viewer_ids: Vec<_> = viewer.all_items().map(|i| i.rulebook_id.as_str()).collect();
    assert_eq!(
        viewer_ids,
        vec!["shared-notice-rule", "shared-expired-rule"]
    );
    assert!(viewer.all_items().all(|i| !i.can_approve
        && i.actions == vec![InboxAction::ExplainFirst]
        && !i.actions.iter().any(|a| a.is_decision())));
    assert!(
        viewer.prompt.is_none() && viewer.role_note.is_some() && check_view(&viewer).is_empty()
    );
}

#[test]
fn changed_version_failed_checks_wrong_language_and_cross_owner_refused() {
    let mut changed = item(
        "invoice-reminders",
        V1,
        T,
        HoldState::Open,
        Lang::English,
        AccessScope::OwnerAndManager,
    );
    changed.item.version_changed = true;
    let mut failed = item(
        "rent-reminders",
        V2,
        T,
        HoldState::Open,
        Lang::English,
        AccessScope::OwnerAndManager,
    );
    failed.item.checks_passed = false;
    let v = view(Role::Owner, Lang::English, Some(T + 60), &[changed, failed]).unwrap();
    assert!(v
        .held
        .iter()
        .all(|i| !i.can_approve && !i.actions.contains(&InboxAction::Approve)));
    assert!(check_view(&v).is_empty());

    let mut other = item(
        "invoice-reminders",
        V1,
        T,
        HoldState::Open,
        Lang::English,
        AccessScope::OwnerAndManager,
    );
    other.owner = OTHER.to_string();
    assert_eq!(
        view(Role::Owner, Lang::English, Some(T), &[other]),
        Err(InboxBlock::OtherOwner)
    );
    assert_eq!(
        build(InboxInput {
            owner: " ",
            role: Role::Owner,
            lang: Lang::English,
            now: Some(T),
            holds: &[]
        }),
        Err(InboxBlock::NoOwner)
    );
    let id_item = item(
        "invoice-reminders",
        V1,
        T,
        HoldState::Open,
        Lang::Indonesian,
        AccessScope::OwnerAndManager,
    );
    assert_eq!(
        view(Role::Owner, Lang::English, Some(T), &[id_item]),
        Err(InboxBlock::WrongLanguage)
    );
    for lang in LANGS {
        let msg = InboxBlock::OtherOwner.owner_message(lang);
        assert!(!msg.contains(OTHER) && !msg.contains(ME));
    }
}

#[test]
fn builds_from_p2_card_and_order_is_independent_of_input() {
    let mut l = Ledger::open(MemoryStore::default()).expect("open");
    append_audit(
        &mut l,
        &PiiScanner::new(["K03"]),
        &AuditResult {
            at: "2026-12-21T08:00:00Z",
            run_id: "run-1",
            version_hash: V1,
            passed: true,
            score: 100,
            counts: None,
            suite_version: None,
        },
    )
    .expect("append");
    let block = TriggerBlock {
        trigger: Trigger::Schedule {
            interval_minutes: 1440,
            minute_wib: 480,
        },
        all: vec![Predicate::Unpaid, Predicate::ThreeDaysBefore],
    };
    let sum = summarize(V1, &block, Bill::Rent, Lang::English).expect("summary");
    let mut holds = ApprovalHolds::in_memory();
    let h = holds.hold("rent-reminders", V1, Some(T)).expect("hold");
    let card = build_card(P2Input {
        version_hash: V1,
        summary: &sum,
        entries: &l.store().stored,
        planted: 6,
        cost: CostInput::free_code(),
        holds: &holds,
        now: Some(T + 60),
        lang: Lang::English,
    })
    .expect("card");

    let a = vec![
        Owned::new(
            ME,
            InboxHold::from_card(h, &card, AccessScope::OwnerAndManager),
        ),
        item(
            "invoice-reminders",
            V2,
            T + 3600,
            HoldState::Open,
            Lang::English,
            AccessScope::OwnerAndManager,
        ),
    ];
    let b: Vec<_> = a.iter().cloned().rev().collect();
    let va = view(Role::Owner, Lang::English, Some(T + 120), &a).unwrap();
    assert_eq!(
        va,
        view(Role::Owner, Lang::English, Some(T + 120), &b).unwrap()
    );
    assert_eq!(va.held[0].version_hash, V1);
    assert!(va.held[0].can_approve && check_view(&va).is_empty());
}

#[test]
fn check_view_catches_planted_defects() {
    let holds = vec![item(
        "invoice-reminders",
        V1,
        T - DEADLINE_SECS,
        HoldState::Parked,
        Lang::English,
        AccessScope::AllRoles,
    )];
    let mut bad = view(Role::Viewer, Lang::English, Some(T + 60), &holds).unwrap();
    bad.expired[0].can_approve = true;
    bad.expired[0].actions.push(InboxAction::Approve);
    bad.expired[0].summary = "Calls the webhook payload.".to_string();
    let errs = check_view(&bad);
    assert!(errs.iter().any(|e| e.contains("declined or expired")));
    assert!(errs.iter().any(|e| e.contains("staff or viewer")));
    assert!(errs.iter().any(|e| e.contains("technical word")));
}
