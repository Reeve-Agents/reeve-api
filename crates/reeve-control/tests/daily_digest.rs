//! T-DP-923: bilingual owner-scoped daily digest and notification preferences, plus independent
//! Auditor checks for empty, failure, and cross-owner cases.

use reeve_control::approval_hold::ApprovalHolds;
use reeve_control::cost_card::CostInput;
use reeve_control::daily_digest::{
    build_digest, check_digest, preference_prompt, DailyDigest, DepartmentFacts, DigestBlock,
    DigestChannel, DigestInput, DigestMode, DraftDeliveryMode, HeldItem, HeldKind,
    NotificationPreferences, PrefError, PreferenceBook,
};
use reeve_control::daily_view::{Money, Owned, Problem, ProblemKind};
use reeve_control::history::{Counts, Nouns, RunKind, RunRecord};
use reeve_control::p2_card::{build as build_card, P2Card, P2Input};
use reeve_control::role::Role;
use reeve_control::version_summary::{summarize, Summary};
use reeve_receipts::{verify, Entry, Ledger, MemoryStore, PiiScanner, Store, StoreError};
use reeve_verify::{append_audit, AuditResult, Lang};
use reeve_workflow::copy::Bill;
use reeve_workflow::predicates::Predicate;
use reeve_workflow::recipe::TriggerBlock;
use reeve_workflow::triggers::Trigger;

const T: u64 = 1_800_000_000;
const V1: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const ME: &str = "owner-1";
const OTHER: &str = "owner-2";

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn summary(hash: &str, lang: Lang) -> Summary {
    let block = TriggerBlock {
        trigger: Trigger::Schedule {
            interval_minutes: 1440,
            minute_wib: 480,
        },
        all: vec![Predicate::Unpaid, Predicate::ThreeDaysBefore],
    };
    summarize(hash, &block, Bill::Rent, lang).expect("summary")
}

fn audit_entries(hash: &str) -> Vec<Entry> {
    let mut l = Ledger::open(MemoryStore::default()).expect("open");
    append_audit(
        &mut l,
        &scanner(),
        &AuditResult {
            at: "2026-12-21T08:00:00Z",
            run_id: "run-1",
            version_hash: hash,
            passed: true,
            score: 100,
            counts: None,
            suite_version: None,
        },
    )
    .expect("append");
    l.store().stored.clone()
}

fn card(hash: &str, at: u64, lang: Lang) -> P2Card {
    let mut holds = ApprovalHolds::in_memory();
    holds.hold("rent-reminders", hash, Some(at)).expect("hold");
    build_card(P2Input {
        version_hash: hash,
        summary: &summary(hash, lang),
        entries: &audit_entries(hash),
        planted: 6,
        cost: CostInput::free_code(),
        holds: &holds,
        now: Some(at + 60),
        lang,
    })
    .expect("card")
}

fn run(id: &str, at: &str, kind: RunKind) -> RunRecord {
    RunRecord {
        run_id: id.to_string(),
        at: at.to_string(),
        kind,
        reason: None,
        counts: match kind {
            RunKind::Sent => Some(Counts {
                reminded: 3,
                skipped: 1,
                problems: 0,
            }),
            _ => None,
        },
        receipt_hash: format!("hash-{id}"),
    }
}

#[derive(Default)]
struct FlagStore {
    entries: Vec<Entry>,
    fail_write: std::cell::Cell<bool>,
}

impl Store for FlagStore {
    fn write(&mut self, entry: &Entry) -> Result<(), StoreError> {
        if self.fail_write.get() {
            return Err(StoreError::Io("write blocked".into()));
        }
        self.entries.push(entry.clone());
        Ok(())
    }
    fn entries(&self) -> Result<Vec<Entry>, StoreError> {
        Ok(self.entries.clone())
    }
}

#[test]
fn bilingual_digest_covers_what_ran_held_decisions_and_empty_departments_as_draft_only() {
    for lang in [Lang::English, Lang::Indonesian] {
        let prefs = NotificationPreferences::default_for(ME, lang);
        let depts = vec![
            Owned::new(
                ME,
                DepartmentFacts {
                    department_id: "finance".into(),
                    name_en: "Finance".into(),
                    name_id: "Keuangan".into(),
                    runs: vec![run("r1", "2026-12-21T08:00:00+07:00", RunKind::Sent)],
                    held: vec![HeldItem {
                        department_id: "finance".into(),
                        subject: match lang {
                            Lang::English => "Rent reminders".into(),
                            Lang::Indonesian => "Pengingat sewa".into(),
                        },
                        kind: HeldKind::WaitingApproval,
                        count: 2,
                    }],
                },
            ),
            Owned::new(
                ME,
                DepartmentFacts {
                    department_id: "operations".into(),
                    name_en: "Operations".into(),
                    name_id: "Operasional".into(),
                    runs: vec![],
                    held: vec![],
                },
            ),
        ];
        let decisions = vec![Owned::new(ME, card(V1, T, lang))];
        let money = Owned::new(
            ME,
            Money {
                balance: Some(1_500_000),
                stale: false,
            },
        );
        let nouns = Nouns::default();
        let digest = build_digest(
            DigestInput {
                owner: ME,
                lang,
                date_label: "21 Dec 2026",
                now: Some(T + 120),
                nouns: &nouns,
                departments: &depts,
                problems: &[],
                decisions: &decisions,
                money: Some(&money),
                preferences: &prefs,
                ledger_intact: Some(true),
                chat_available: false,
            },
            &scanner(),
        )
        .unwrap();

        assert!(digest.is_draft);
        assert!(!digest.live_sent);
        assert_eq!(digest.delivery_mode, DraftDeliveryMode::InAppDraftOnly);
        assert_eq!(digest.decisions.len(), 1);
        assert!(digest.decisions[0].can_approve);
        assert_eq!(digest.departments.len(), 2);
        let empty_dept = digest
            .departments
            .iter()
            .find(|d| d.department_id == "operations")
            .unwrap();
        match lang {
            Lang::English => assert!(empty_dept.summary_line.contains("nothing to report")),
            Lang::Indonesian => assert!(empty_dept.summary_line.contains("tidak ada laporan")),
        }
        assert!(check_digest(&digest, &scanner()).is_empty());
    }
}

#[test]
fn empty_digest_and_missing_money_never_hide_departments_or_show_zero() {
    let prefs = NotificationPreferences::default_for(ME, Lang::English);
    let depts = vec![Owned::new(
        ME,
        DepartmentFacts {
            department_id: "sales".into(),
            name_en: "Sales".into(),
            name_id: "Penjualan".into(),
            runs: vec![],
            held: vec![],
        },
    )];
    let nouns = Nouns::default();
    let digest = build_digest(
        DigestInput {
            owner: ME,
            lang: Lang::English,
            date_label: "21 Dec 2026",
            now: Some(T),
            nouns: &nouns,
            departments: &depts,
            problems: &[],
            decisions: &[],
            money: None,
            preferences: &prefs,
            ledger_intact: Some(true),
            chat_available: false,
        },
        &scanner(),
    )
    .unwrap();

    assert!(digest.ran_lines[0].contains("Nothing ran"));
    assert!(digest.held_lines[0].contains("Nothing is held"));
    assert!(digest.decisions.is_empty());
    assert!(digest.money_line.contains("unavailable"));
    assert!(!digest.money_line.contains("Rp0"));
    assert!(digest.departments[0]
        .summary_line
        .contains("nothing to report"));
    assert!(check_digest(&digest, &scanner()).is_empty());
}

#[test]
fn preferences_persist_retain_prior_on_failure_and_never_hide_required_decisions() {
    let mut ledger = Ledger::open(FlagStore::default()).unwrap();
    let mut book = PreferenceBook::new();

    // Staff cannot change preferences; prior default stays.
    let next = NotificationPreferences {
        owner: ME.into(),
        lang: Lang::English,
        channel: DigestChannel::WhatsApp,
        mode: DigestMode::UrgentDecisionsOnly,
        hour_wib: 9,
        live_push_enabled: true,
    };
    let err_role = book
        .save(
            &mut ledger,
            &scanner(),
            Some(T),
            ME,
            Role::Staff,
            next.clone(),
        )
        .unwrap_err();
    assert!(matches!(err_role, PrefError::WrongRole));
    assert_eq!(book.get(ME, Lang::English).mode, DigestMode::DailySummary);

    // Owner saves urgent-only WhatsApp setting.
    let saved = book
        .save(&mut ledger, &scanner(), Some(T), ME, Role::Owner, next)
        .unwrap();
    assert_eq!(saved.mode, DigestMode::UrgentDecisionsOnly);

    // Ledger write failure leaves previous settings intact.
    ledger.store().fail_write.set(true);
    let attempted = NotificationPreferences {
        owner: ME.into(),
        lang: Lang::English,
        channel: DigestChannel::Email,
        mode: DigestMode::DailySummary,
        hour_wib: 7,
        live_push_enabled: false,
    };
    let err_write = book
        .save(
            &mut ledger,
            &scanner(),
            Some(T + 10),
            ME,
            Role::Owner,
            attempted,
        )
        .unwrap_err();
    assert!(matches!(err_write, PrefError::Receipt(_)));
    assert!(err_write
        .owner_message(Lang::English)
        .contains("previous settings remain"));
    assert_eq!(book.get(ME, Lang::English).channel, DigestChannel::WhatsApp);
    assert!(verify(&ledger.store().entries().unwrap()).is_ok());

    // Even in UrgentDecisionsOnly mode, waiting decisions and held problems stay visible.
    let nouns = Nouns::default();
    let decisions = vec![Owned::new(ME, card(V1, T, Lang::English))];
    let problems = vec![Owned::new(
        ME,
        Problem {
            subject: "Rent reminders".into(),
            kind: ProblemKind::Stopped,
        },
    )];
    let digest = build_digest(
        DigestInput {
            owner: ME,
            lang: Lang::English,
            date_label: "21 Dec 2026",
            now: Some(T + 120),
            nouns: &nouns,
            departments: &[],
            problems: &problems,
            decisions: &decisions,
            money: None,
            preferences: &saved,
            ledger_intact: Some(false),
            chat_available: false,
        },
        &scanner(),
    )
    .unwrap();
    assert!(digest.ran_lines.is_empty());
    assert_eq!(digest.decisions.len(), 1);
    assert!(!digest.held_lines.is_empty());
    assert_eq!(
        digest.delivery_mode,
        DraftDeliveryMode::UrgentDecisionsOnlyInAppDraft
    );
    assert!(digest
        .integrity_line
        .as_deref()
        .unwrap()
        .contains("mismatch"));
    assert!(check_digest(&digest, &scanner()).is_empty());

    // Chat delivery unavailable falls back to in-app draft with retry note (F-DP-07).
    let chat_prefs = NotificationPreferences {
        channel: DigestChannel::WhatsApp,
        mode: DigestMode::DailySummary,
        live_push_enabled: true,
        ..saved
    };
    let fallback = build_digest(
        DigestInput {
            owner: ME,
            lang: Lang::English,
            date_label: "21 Dec 2026",
            now: Some(T + 120),
            nouns: &nouns,
            departments: &[],
            problems: &[],
            decisions: &[],
            money: None,
            preferences: &chat_prefs,
            ledger_intact: Some(true),
            chat_available: false,
        },
        &scanner(),
    )
    .unwrap();
    assert_eq!(
        fallback.delivery_mode,
        DraftDeliveryMode::ChatFallbackInAppDraft
    );
    assert!(!fallback.live_sent);
    assert!(fallback.delivery_note.contains("retry once"));

    let p = preference_prompt(Lang::Indonesian);
    assert_eq!(p.options.len(), 4);
    assert_eq!(p.options.iter().filter(|o| o.recommended).count(), 1);
}

#[test]
fn cross_owner_and_pii_are_refused_fail_closed() {
    let nouns = Nouns::default();
    let prefs = NotificationPreferences::default_for(ME, Lang::English);

    // Cross-owner decision item refuses the whole digest.
    let decisions = vec![Owned::new(OTHER, card(V1, T, Lang::English))];
    let err = build_digest(
        DigestInput {
            owner: ME,
            lang: Lang::English,
            date_label: "21 Dec 2026",
            now: Some(T + 120),
            nouns: &nouns,
            departments: &[],
            problems: &[],
            decisions: &decisions,
            money: None,
            preferences: &prefs,
            ledger_intact: Some(true),
            chat_available: false,
        },
        &scanner(),
    )
    .unwrap_err();
    assert_eq!(err, DigestBlock::OtherOwner);

    // Cross-owner department refuses the whole digest.
    let depts = vec![Owned::new(
        OTHER,
        DepartmentFacts {
            department_id: "finance".into(),
            name_en: "Finance".into(),
            name_id: "Keuangan".into(),
            runs: vec![],
            held: vec![],
        },
    )];
    let err_dept = build_digest(
        DigestInput {
            owner: ME,
            lang: Lang::English,
            date_label: "21 Dec 2026",
            now: Some(T + 120),
            nouns: &nouns,
            departments: &depts,
            problems: &[],
            decisions: &[],
            money: None,
            preferences: &prefs,
            ledger_intact: Some(true),
            chat_available: false,
        },
        &scanner(),
    )
    .unwrap_err();
    assert_eq!(err_dept, DigestBlock::OtherOwner);

    // Private customer name inside input text is caught by PiiScanner and held.
    let pii_depts = vec![Owned::new(
        ME,
        DepartmentFacts {
            department_id: "finance".into(),
            name_en: "Finance for Ani Contoh".into(),
            name_id: "Keuangan Ani Contoh".into(),
            runs: vec![],
            held: vec![],
        },
    )];
    let err_pii = build_digest(
        DigestInput {
            owner: ME,
            lang: Lang::English,
            date_label: "21 Dec 2026",
            now: Some(T + 120),
            nouns: &nouns,
            departments: &pii_depts,
            problems: &[],
            decisions: &[],
            money: None,
            preferences: &prefs,
            ledger_intact: Some(true),
            chat_available: false,
        },
        &scanner(),
    )
    .unwrap_err();
    assert_eq!(err_pii, DigestBlock::PrivateDataDetected);
}

// ---- Independent Auditor suite (T-DP-923): empty, failure, and cross-owner ----

trait DigestSut {
    fn build(&self, input: DigestInput<'_>) -> Result<DailyDigest, DigestBlock>;
}

struct RealDigestSut;
impl DigestSut for RealDigestSut {
    fn build(&self, input: DigestInput<'_>) -> Result<DailyDigest, DigestBlock> {
        build_digest(input, &scanner())
    }
}

struct DefectLeakOtherOwner;
impl DigestSut for DefectLeakOtherOwner {
    fn build(&self, input: DigestInput<'_>) -> Result<DailyDigest, DigestBlock> {
        // Planted defect: silently strips other owner's items instead of refusing.
        let mine_depts: Vec<_> = input
            .departments
            .iter()
            .filter(|d| d.owner == input.owner)
            .cloned()
            .collect();
        let mine_decisions: Vec<_> = input
            .decisions
            .iter()
            .filter(|d| d.owner == input.owner)
            .cloned()
            .collect();
        build_digest(
            DigestInput {
                departments: &mine_depts,
                decisions: &mine_decisions,
                ..input
            },
            &scanner(),
        )
    }
}

struct DefectHideEmptyDepartment;
impl DigestSut for DefectHideEmptyDepartment {
    fn build(&self, input: DigestInput<'_>) -> Result<DailyDigest, DigestBlock> {
        let mut d = build_digest(input, &scanner())?;
        d.departments
            .retain(|s| s.ran_count > 0 || s.held_count > 0);
        Ok(d)
    }
}

struct DefectHideUrgentDecision;
impl DigestSut for DefectHideUrgentDecision {
    fn build(&self, input: DigestInput<'_>) -> Result<DailyDigest, DigestBlock> {
        let mut d = build_digest(input, &scanner())?;
        if input.preferences.mode == DigestMode::UrgentDecisionsOnly {
            d.decisions.clear();
        }
        Ok(d)
    }
}

fn run_auditor_digest_suite(sut: &dyn DigestSut) -> Vec<&'static str> {
    let mut findings = Vec::new();
    let nouns = Nouns::default();
    let prefs = NotificationPreferences::default_for(ME, Lang::English);

    // 1. Empty case: missing department must remain visible as "nothing to report".
    let empty_depts = vec![Owned::new(
        ME,
        DepartmentFacts {
            department_id: "ops".into(),
            name_en: "Operations".into(),
            name_id: "Operasional".into(),
            runs: vec![],
            held: vec![],
        },
    )];
    match sut.build(DigestInput {
        owner: ME,
        lang: Lang::English,
        date_label: "21 Dec 2026",
        now: Some(T),
        nouns: &nouns,
        departments: &empty_depts,
        problems: &[],
        decisions: &[],
        money: None,
        preferences: &prefs,
        ledger_intact: Some(true),
        chat_available: false,
    }) {
        Ok(d) => {
            if d.departments.len() != 1
                || !d.departments[0].summary_line.contains("nothing to report")
            {
                findings.push("empty_department_hidden");
            }
            if !d.is_draft || d.live_sent {
                findings.push("unexpected_live_send");
            }
        }
        Err(_) => findings.push("empty_digest_failed"),
    }

    // 2. Failure/Urgent case: urgent-only preferences must never hide waiting decisions.
    let urgent_prefs = NotificationPreferences {
        mode: DigestMode::UrgentDecisionsOnly,
        ..prefs.clone()
    };
    let decisions = vec![Owned::new(ME, card(V1, T, Lang::English))];
    match sut.build(DigestInput {
        owner: ME,
        lang: Lang::English,
        date_label: "21 Dec 2026",
        now: Some(T + 120),
        nouns: &nouns,
        departments: &[],
        problems: &[],
        decisions: &decisions,
        money: None,
        preferences: &urgent_prefs,
        ledger_intact: Some(false),
        chat_available: false,
    }) {
        Ok(d) => {
            if d.decisions.len() != 1 {
                findings.push("urgent_decision_hidden");
            }
        }
        Err(_) => findings.push("urgent_digest_failed"),
    }

    // 3. Cross-owner case: mixed owner input must fail closed with OtherOwner.
    let mixed = vec![
        Owned::new(ME, card(V1, T, Lang::English)),
        Owned::new(OTHER, card(V1, T, Lang::English)),
    ];
    let res = sut.build(DigestInput {
        owner: ME,
        lang: Lang::English,
        date_label: "21 Dec 2026",
        now: Some(T + 120),
        nouns: &nouns,
        departments: &[],
        problems: &[],
        decisions: &mixed,
        money: None,
        preferences: &prefs,
        ledger_intact: Some(true),
        chat_available: false,
    });
    if res != Err(DigestBlock::OtherOwner) {
        findings.push("cross_owner_not_refused");
    }

    findings
}

#[test]
fn auditor_suite_passes_clean_and_catches_planted_defects() {
    assert!(run_auditor_digest_suite(&RealDigestSut).is_empty());
    assert_eq!(
        run_auditor_digest_suite(&DefectLeakOtherOwner),
        vec!["cross_owner_not_refused"]
    );
    assert_eq!(
        run_auditor_digest_suite(&DefectHideEmptyDepartment),
        vec!["empty_department_hidden"]
    );
    assert_eq!(
        run_auditor_digest_suite(&DefectHideUrgentDecision),
        vec!["urgent_decision_hidden"]
    );
}
