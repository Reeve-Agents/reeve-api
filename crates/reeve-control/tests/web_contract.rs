//! T-UX-902: web view integration contract tests (F-UX-06, SEQ-UX-06).
//!
//! Verifies loading, offline, error and ready states, serde JSON stability, approval stripping and
//! plain bilingual copy without rendering any screen or choosing a UI framework (D-07 open).

use reeve_control::approval_hold::{Hold, HoldState, DEADLINE_SECS};
use reeve_control::clarify::explain_label;
use reeve_control::daily_view::Owned;
use reeve_control::decision_inbox::{
    build as build_inbox, AccessScope, DecisionInboxView, InboxAction, InboxBlock, InboxHold,
    InboxInput,
};
use reeve_control::explain_first::{
    build as build_explain, check_view as check_explain, ExplainBlock, ExplainFirstView,
    ExplainInput,
};
use reeve_control::limits::Level;
use reeve_control::p2_card::approve_label;
use reeve_control::role::Role;
use reeve_control::spend_limit::{Budget, Hold as SpendHold, HoldReason};
use reeve_control::status_view::{build as build_status, Checkpoint, Facts, Lease, RunOutcome};
use reeve_control::web_contract::{
    check_contract, deadline_contract_view, from_explain_result, from_inbox_result,
    health_status_view, spend_limit_view, workflow_scope_view, DeadlineContractView, Inc2Screen,
    WebErrorKind, WebView, CONTRACT_VERSION, INSTALLABLE_PWA,
};
use reeve_control::workflow_scope::{ApprovedScope, RunPlan, ScopeBook, ScopeLimits, Violation};
use reeve_receipts::{Ledger, MemoryStore, PiiScanner};
use reeve_verify::ledger_bridge::{append_audit, AuditResult};
use reeve_verify::Lang;

const T: u64 = 1_800_000_000;
const ME: &str = "owner-1";
const V1: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const LANGS: [Lang; 2] = [Lang::English, Lang::Indonesian];
const SCREENS: [Inc2Screen; 9] = [
    Inc2Screen::DailyView,
    Inc2Screen::DecisionInbox,
    Inc2Screen::ExplainFirst,
    Inc2Screen::Deadline,
    Inc2Screen::SpendLimit,
    Inc2Screen::WorkflowScope,
    Inc2Screen::HealthStatus,
    Inc2Screen::BusinessMemory,
    Inc2Screen::SharedList,
];

fn sample_inbox(lang: Lang) -> DecisionInboxView {
    let (question, summary, impact, risk, explain) = match lang {
        Lang::English => (
            "Approve invoice reminders?",
            "Send invoice reminders 3 days before due date.",
            "Customers receive reminders once approved.",
            "A wrong rule could send an unwanted message.",
            "Reeve prepares reminders and asks before sending.",
        ),
        Lang::Indonesian => (
            "Setujui pengingat faktur?",
            "Kirim pengingat faktur 3 hari sebelum jatuh tempo.",
            "Pelanggan menerima pengingat setelah disetujui.",
            "Aturan yang keliru bisa mengirim pesan yang tidak diinginkan.",
            "Reeve menyiapkan pengingat dan bertanya sebelum mengirim.",
        ),
    };
    let holds = [Owned::new(
        ME,
        InboxHold {
            hold: Hold {
                rulebook_id: "invoice-reminders".to_string(),
                version_hash: V1.to_string(),
                held_at: T,
                deadline: T + DEADLINE_SECS,
                state: HoldState::Open,
                reminded: false,
            },
            lang,
            question: question.to_string(),
            summary: summary.to_string(),
            impact: impact.to_string(),
            risk: risk.to_string(),
            cost: "Rp0".to_string(),
            explain_first: explain.to_string(),
            checks_passed: true,
            version_changed: false,
            access: AccessScope::OwnerAndManager,
        },
    )];
    build_inbox(InboxInput {
        owner: ME,
        role: Role::Owner,
        lang,
        now: Some(T + 60),
        holds: &holds,
    })
    .expect("inbox")
}

#[test]
fn loading_offline_and_error_states_serialize_with_stable_fields_and_no_approval() {
    for lang in LANGS {
        for screen in SCREENS {
            let loading: WebView<DecisionInboxView> = WebView::loading(screen, lang);
            assert!(!loading.can_approve());
            assert!(check_contract(&loading).is_empty());
            let json = serde_json::to_value(&loading).expect("serialize loading");
            assert_eq!(json["state"], "loading");
            assert_eq!(json["contract_version"], CONTRACT_VERSION);
            assert_eq!(json["installable_pwa"], INSTALLABLE_PWA);
            assert_eq!(json["can_approve"], false);
            assert!(json.get("cancel_label").is_some());
            let back: WebView<DecisionInboxView> =
                serde_json::from_value(json).expect("deserialize loading");
            assert_eq!(back, loading);

            let offline: WebView<DecisionInboxView> = WebView::offline(screen, lang);
            assert!(!offline.can_approve());
            assert!(check_contract(&offline).is_empty());
            let json = serde_json::to_value(&offline).expect("serialize offline");
            assert_eq!(json["state"], "offline");
            assert_eq!(json["can_approve"], false);
            assert!(json.get("next_step").is_some() && json.get("retry_label").is_some());
            let back: WebView<DecisionInboxView> =
                serde_json::from_value(json).expect("deserialize offline");
            assert_eq!(back, offline);

            for kind in [
                WebErrorKind::SessionExpired,
                WebErrorKind::Unauthorized,
                WebErrorKind::OtherOwner,
                WebErrorKind::VersionChanged,
                WebErrorKind::ClockUnavailable,
                WebErrorKind::WrongLanguage,
                WebErrorKind::Unavailable,
            ] {
                let err: WebView<DecisionInboxView> = WebView::error(screen, lang, kind);
                assert!(!err.can_approve());
                assert!(
                    check_contract(&err).is_empty(),
                    "{kind:?}: {:?}",
                    check_contract(&err)
                );
                let json = serde_json::to_value(&err).expect("serialize error");
                assert_eq!(json["state"], "error");
                assert_eq!(json["can_approve"], false);
                if kind == WebErrorKind::SessionExpired {
                    assert_eq!(json["prompt"]["options"].as_array().unwrap().len(), 3);
                }
                let back: WebView<DecisionInboxView> =
                    serde_json::from_value(json).expect("deserialize error");
                assert_eq!(back, err);
            }
        }
    }
}

#[test]
fn offline_cached_inbox_strips_approval_and_marks_stale() {
    for lang in LANGS {
        let ready = from_inbox_result(lang, Ok(sample_inbox(lang)));
        assert!(ready.can_approve());
        assert!(check_contract(&ready).is_empty());

        let offline = WebView::offline_cached(Inc2Screen::DecisionInbox, lang, sample_inbox(lang));
        assert!(!offline.can_approve());
        assert!(
            check_contract(&offline).is_empty(),
            "{:?}",
            check_contract(&offline)
        );
        let json = serde_json::to_value(&offline).expect("serialize offline cached");
        assert_eq!(json["state"], "offline");
        assert_eq!(json["can_approve"], false);
        assert_eq!(json["cached"]["held"][0]["can_approve"], false);
        assert!(json["stale_note"].as_str().is_some_and(|s| !s.is_empty()));
        if let WebView::Offline(state) = &offline {
            let cached = state.cached.as_ref().unwrap();
            assert!(!cached.held[0].actions.contains(&InboxAction::Approve));
        }
        let roundtrip: WebView<DecisionInboxView> =
            serde_json::from_value(json).expect("deserialize offline cached");
        assert_eq!(roundtrip, offline);
    }
}

#[test]
fn ready_contracts_reuse_inbox_spend_limit_workflow_scope_and_status() {
    for lang in LANGS {
        let inbox = from_inbox_result(lang, Ok(sample_inbox(lang)));
        let inbox_json = serde_json::to_value(&inbox).expect("inbox json");
        assert_eq!(inbox_json["state"], "ready");
        assert_eq!(inbox_json["screen"], "decision_inbox");
        let inbox_back: WebView<DecisionInboxView> =
            serde_json::from_value(inbox_json).expect("inbox back");
        assert_eq!(inbox_back, inbox);

        let blocked = from_inbox_result(lang, Err(InboxBlock::NoOwner));
        assert!(!blocked.can_approve());
        assert!(check_contract(&blocked).is_empty());

        let spend_hold = SpendHold {
            reason: HoldReason::CapReached,
            remaining: Some(0),
        };
        let budget = Budget {
            cap: 100_000,
            settled: 100_000,
            reserved: 0,
        };
        let spend = spend_limit_view(lang, &spend_hold, Some(&budget));
        assert!(!spend.can_approve());
        assert!(
            check_contract(&spend).is_empty(),
            "{:?}",
            check_contract(&spend)
        );
        let spend_json = serde_json::to_value(&spend).expect("spend json");
        assert_eq!(spend_json["screen"], "spend_limit");
        assert_eq!(
            serde_json::from_value::<WebView<_>>(spend_json).expect("spend back"),
            spend
        );

        let mut ledger = Ledger::open(MemoryStore::default()).expect("open");
        let scanner = PiiScanner::new(["K03"]);
        append_audit(
            &mut ledger,
            &scanner,
            &AuditResult {
                at: "2026-12-21T08:00:00Z",
                run_id: "r1",
                version_hash: V1,
                passed: true,
                score: 100,
                counts: Some((1, 1)),
                suite_version: Some("suite-v1"),
            },
        )
        .expect("audit");
        let mut book = ScopeBook::new();
        let scope = ApprovedScope::new(
            "invoice-reminders",
            "invoice reminders",
            V1,
            &["prepare", "send"],
            &["telegram"],
            &["K01"],
            ScopeLimits {
                max_messages: 5,
                max_amount: 0,
                max_level: Level::Ask,
            },
        );
        book.approve(
            &mut ledger,
            &scanner,
            Some(T),
            Role::Owner,
            Some(reeve_control::global_pause::PasskeyRecord {
                credential_id: "cred-1",
            }),
            scope,
        )
        .expect("approve");
        let refusal = book
            .check_run(
                &mut ledger,
                &scanner,
                T + 60,
                "suite-v1",
                &RunPlan {
                    workflow_id: "invoice-reminders".into(),
                    version_hash: V1.into(),
                    steps: vec!["prepare".into(), "extra_step".into()],
                    channels: vec!["telegram".into()],
                    recipients: vec!["K01".into()],
                    messages: 1,
                    amount: 0,
                    level: Level::Ask,
                },
            )
            .expect_err("must refuse");
        let scope_view = workflow_scope_view(lang, &refusal);
        assert!(!scope_view.can_approve());
        assert!(
            check_contract(&scope_view).is_empty(),
            "{:?}",
            check_contract(&scope_view)
        );
        let scope_json = serde_json::to_value(&scope_view).expect("scope json");
        assert_eq!(scope_json["screen"], "workflow_scope");
        assert_eq!(
            serde_json::from_value::<WebView<_>>(scope_json).expect("scope back"),
            scope_view
        );
        assert!(matches!(
            refusal.violations.as_slice(),
            [Violation::ExtraStep(_)]
        ));

        let deadline_hold = Hold {
            rulebook_id: "invoice-reminders".to_string(),
            version_hash: V1.to_string(),
            held_at: T,
            deadline: T + DEADLINE_SECS,
            state: HoldState::Open,
            reminded: false,
        };
        let deadline_ok = deadline_contract_view(&deadline_hold, Some(T + 60), lang);
        assert!(deadline_ok.can_approve());
        assert!(check_contract(&deadline_ok).is_empty());
        let deadline_json = serde_json::to_value(&deadline_ok).expect("deadline json");
        assert_eq!(deadline_json["screen"], "deadline");
        assert_eq!(
            serde_json::from_value::<WebView<DeadlineContractView>>(deadline_json)
                .expect("deadline back"),
            deadline_ok
        );
        let deadline_no_clock = deadline_contract_view(&deadline_hold, None, lang);
        assert!(!deadline_no_clock.can_approve());
        assert!(check_contract(&deadline_no_clock).is_empty());

        let status = build_status(Facts {
            paused: false,
            runs: &[RunOutcome::Healthy],
            checkpoint: Checkpoint::Ready,
            lease: Lease::Available,
            connector_error: None,
            cost_minor: Some(0),
        });
        let health = health_status_view(lang, status);
        assert!(check_contract(&health).is_empty());
        let health_json = serde_json::to_value(&health).expect("health json");
        assert_eq!(health_json["screen"], "health_status");

        let inbox_view = sample_inbox(lang);
        let explain = build_explain(ExplainInput {
            inbox: &inbox_view,
            version_hash: V1,
            card: None,
            hold: None,
        })
        .expect("explain");
        let explain_ready = from_explain_result(lang, Ok(explain.clone()));
        assert!(explain_ready.can_approve());
        assert!(check_contract(&explain_ready).is_empty());
        let explain_json = serde_json::to_value(&explain_ready).expect("explain json");
        assert_eq!(explain_json["state"], "ready");
        assert_eq!(explain_json["screen"], "explain_first");
        assert_eq!(explain_json["data"]["settled"], false);
        assert_eq!(
            serde_json::from_value::<WebView<ExplainFirstView>>(explain_json)
                .expect("explain back"),
            explain_ready
        );

        let explain_offline = WebView::offline_cached(Inc2Screen::ExplainFirst, lang, explain);
        assert!(!explain_offline.can_approve());
        assert!(check_contract(&explain_offline).is_empty());
        if let WebView::Offline(state) = &explain_offline {
            let cached = state.cached.as_ref().unwrap();
            assert!(check_explain(cached).is_empty());
            assert!(!cached
                .decision_options
                .iter()
                .any(|o| o.label == approve_label(lang) && o.recommended));
        }

        let explain_changed = from_explain_result(lang, Err(ExplainBlock::ActionChanged));
        assert!(!explain_changed.can_approve());
        assert!(check_contract(&explain_changed).is_empty());
        assert!(matches!(
            explain_changed,
            WebView::Error(s) if s.kind == WebErrorKind::VersionChanged
        ));

        let explain_no_owner = from_explain_result(lang, Err(ExplainBlock::NoOwner));
        assert!(!explain_no_owner.can_approve());
        assert!(check_contract(&explain_no_owner).is_empty());
        assert!(matches!(
            explain_no_owner,
            WebView::Error(s) if s.kind == WebErrorKind::SessionExpired && s.prompt.is_some()
        ));
    }
}

#[test]
fn contract_checker_catches_planted_defects() {
    let mut bad_offline: WebView<DecisionInboxView> =
        WebView::offline(Inc2Screen::DecisionInbox, Lang::English);
    if let WebView::Offline(s) = &mut bad_offline {
        s.can_approve = true;
        s.installable_pwa = true;
        s.message = "JSON payload failed.".to_string();
    }
    let errs = check_contract(&bad_offline);
    assert!(errs.iter().any(|e| e.contains("PWA")));
    assert!(errs.iter().any(|e| e.contains("offline state must never")));
    assert!(errs.iter().any(|e| e.contains("technical word")));

    let mut bad_err: WebView<DecisionInboxView> = WebView::error(
        Inc2Screen::DecisionInbox,
        Lang::English,
        WebErrorKind::SessionExpired,
    );
    if let WebView::Error(s) = &mut bad_err {
        let p = s.prompt.as_mut().unwrap();
        p.options[0].recommended = false;
        p.options
            .iter_mut()
            .find(|o| o.label == explain_label(Lang::English))
            .unwrap()
            .recommended = true;
    }
    assert!(check_contract(&bad_err)
        .iter()
        .any(|e| e.contains("P2 option rules")));
}
