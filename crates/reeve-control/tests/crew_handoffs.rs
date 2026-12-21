//! T-AG-922 Auditor suite: a candidate crew of Operator, Worker, Validator and Ask.
//!
//! A crew is only a proposal until `activate` accepts it. The planted defects here are the ways a
//! crew could skip a validation (KEP-17): a check marked skipped, a check removed, money checked
//! only by an AI model, a handoff that reaches the outbox without the Validator, no Worker to
//! Validator step, and an Ask role that can write. None of them may ever give an `ActiveCrew`.
//! The running crew is tested through the real gate: a clean draft is staged, a bad draft is
//! rewritten once, a draft that fails twice is never staged and the owner gets a P2 card.
//!
//! The AI check and the Worker are fixed fakes. Every value is invented, the clock is a fixed
//! fake, 0 model calls, 0 sockets.

use reeve_control::crew::{
    check_failed_twice_card, failed_twice_card, ActiveCrew, AiCheck, AiVerdict, AskReply,
    AskRequest, AskTool, Candidate, Check, CheckKind, Context, CrewRole, Handoff, Outcome, Party,
    Problem, Worker, MAX_DRAFTS,
};
use reeve_receipts::{verify, Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::validator::Facts;
use reeve_verify::{GateError, Lang, Outbox};
use std::cell::RefCell;

const RUN: &str = "run-crew";
const AT: &str = "2026-12-01T09:00:00.000Z";
const CLEAN: &str =
    "Halo, tagihan 2027-01 sebesar Rp750.000 jatuh tempo 2027-01-10. Dibuat dengan bantuan AI.";
const WRONG_PRICE: &str =
    "Halo, tagihan 2027-01 sebesar Rp900.000 jatuh tempo 2027-01-10. Dibuat dengan bantuan AI.";
const ALL: [Context; 5] = [
    Context::Money,
    Context::Recipient,
    Context::Date,
    Context::Wording,
    Context::Tone,
];

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn facts() -> Facts {
    Facts {
        prices: vec![750_000],
        max_length: 300,
        ..Facts::default()
    }
}

fn ledger() -> Ledger<MemoryStore> {
    Ledger::open(MemoryStore::default()).expect("empty ledger opens")
}

/// Plays a fixed list of drafts and remembers which rule ids it was told about.
struct Scripted {
    drafts: Vec<&'static str>,
    told: Vec<Vec<String>>,
}

impl Scripted {
    fn new(drafts: &[&'static str]) -> Scripted {
        Scripted {
            drafts: drafts.to_vec(),
            told: Vec::new(),
        }
    }
}

impl Worker for Scripted {
    fn draft(&mut self, attempt: u8, broken: &[String]) -> String {
        self.told.push(broken.to_vec());
        self.drafts[usize::from(attempt) - 1].to_string()
    }
}

/// An AI check that answers from a script, one answer per call, then passes.
struct ScriptedAi {
    answers: RefCell<Vec<AiVerdict>>,
    calls: RefCell<Vec<Context>>,
}

impl ScriptedAi {
    fn new(answers: &[AiVerdict]) -> ScriptedAi {
        let mut a = answers.to_vec();
        a.reverse();
        ScriptedAi {
            answers: RefCell::new(a),
            calls: RefCell::new(Vec::new()),
        }
    }
}

impl AiCheck for ScriptedAi {
    fn review(&self, context: Context, _text: &str) -> AiVerdict {
        self.calls.borrow_mut().push(context);
        self.answers.borrow_mut().pop().unwrap_or(AiVerdict::Pass)
    }
}

fn crew() -> ActiveCrew {
    Candidate::propose(&ALL)
        .activate()
        .expect("the standard crew activates")
}

fn events<S: Store>(l: &Ledger<S>, event: &str) -> usize {
    l.store()
        .entries()
        .expect("entries")
        .iter()
        .filter(|e| e.fields().get("event").and_then(|v| v.as_str()) == Some(event))
        .count()
}

fn run(
    crew: &ActiveCrew,
    l: &mut Ledger<MemoryStore>,
    outbox: &mut Outbox,
    ai: &ScriptedAi,
    worker: &mut Scripted,
) -> Outcome {
    crew.run(l, &scanner(), outbox, &facts(), ai, worker, AT, RUN)
}

// ---- activation: every planted skipped validation is refused ----

#[test]
fn the_standard_crew_activates_and_hands_off_in_order() {
    let c = crew();
    let has = |from: Party, to: Party| c.handoffs().iter().any(|h| h.from == from && h.to == to);
    assert!(has(
        Party::Role(CrewRole::Operator),
        Party::Role(CrewRole::Worker)
    ));
    assert!(has(
        Party::Role(CrewRole::Worker),
        Party::Role(CrewRole::Validator)
    ));
    assert!(has(Party::Role(CrewRole::Validator), Party::Outbox));
    assert!(has(
        Party::Role(CrewRole::Validator),
        Party::Role(CrewRole::Worker)
    ));
    assert!(has(Party::Owner, Party::Role(CrewRole::Ask)));
    // The outbox has exactly one way in.
    assert!(c
        .handoffs()
        .iter()
        .filter(|h| h.to == Party::Outbox)
        .all(|h| h.from == Party::Role(CrewRole::Validator)));
}

#[test]
fn money_recipient_and_date_get_code_checks_and_wording_and_tone_get_ai() {
    let cand = Candidate::propose(&ALL);
    for k in &cand.checks {
        let want = if k.context.needs_code() {
            CheckKind::Code
        } else {
            CheckKind::Ai
        };
        assert_eq!(k.kind, want, "{:?}", k.context);
        assert!(!k.skipped);
    }
}

#[test]
fn a_skipped_check_never_activates_for_any_context() {
    for &ctx in &ALL {
        let mut cand = Candidate::propose(&ALL);
        for k in cand.checks.iter_mut().filter(|k| k.context == ctx) {
            k.skipped = true;
        }
        let err = cand.activate().expect_err("a skipped check must refuse");
        assert!(err.contains(&Problem::Skipped(ctx)), "{ctx:?}: {err:?}");
    }
}

#[test]
fn a_removed_check_never_activates_for_any_context() {
    for &ctx in &ALL {
        let mut cand = Candidate::propose(&ALL);
        cand.checks.retain(|k| k.context != ctx);
        let err = cand.activate().expect_err("a missing check must refuse");
        assert!(err.contains(&Problem::Unchecked(ctx)), "{ctx:?}: {err:?}");
    }
}

#[test]
fn a_crew_with_no_checks_never_activates() {
    let mut cand = Candidate::propose(&ALL);
    cand.checks.clear();
    let err = cand.activate().expect_err("no checks must refuse");
    assert!(err.contains(&Problem::NoChecks));
}

#[test]
fn exact_facts_checked_only_by_ai_never_activate() {
    for ctx in [Context::Money, Context::Recipient, Context::Date] {
        let mut cand = Candidate::propose(&ALL);
        for k in cand.checks.iter_mut().filter(|k| k.context == ctx) {
            k.kind = CheckKind::Ai;
        }
        let err = cand.activate().expect_err("AI only must refuse");
        assert!(err.contains(&Problem::AiOnly(ctx)), "{ctx:?}: {err:?}");
    }
    // A skipped code check next to an AI check does not count as a code check.
    let mut cand = Candidate::propose(&ALL);
    cand.checks.push(Check {
        context: Context::Money,
        kind: CheckKind::Ai,
        skipped: false,
    });
    for k in cand
        .checks
        .iter_mut()
        .filter(|k| k.context == Context::Money && k.kind == CheckKind::Code)
    {
        k.skipped = true;
    }
    let err = cand
        .activate()
        .expect_err("skipped code beside AI must refuse");
    assert!(err.contains(&Problem::AiOnly(Context::Money)));
}

#[test]
fn only_the_validator_may_hand_a_draft_to_the_outbox() {
    for from in [
        Party::Role(CrewRole::Worker),
        Party::Role(CrewRole::Operator),
        Party::Role(CrewRole::Ask),
        Party::Owner,
    ] {
        let mut cand = Candidate::propose(&ALL);
        cand.handoffs.push(Handoff {
            from,
            to: Party::Outbox,
            label: "straight to the outbox".to_string(),
        });
        let err = cand.activate().expect_err("a side door must refuse");
        assert!(
            err.contains(&Problem::OutboxNotFromValidator(from)),
            "{from:?}: {err:?}"
        );
    }
}

#[test]
fn a_crew_that_never_sends_drafts_to_the_validator_never_activates() {
    let mut cand = Candidate::propose(&ALL);
    cand.handoffs.retain(|h| {
        !(h.from == Party::Role(CrewRole::Worker) && h.to == Party::Role(CrewRole::Validator))
    });
    let err = cand.activate().expect_err("no validator step must refuse");
    assert!(err.contains(&Problem::NoValidatorStep));
}

#[test]
fn an_ask_role_that_can_write_never_activates() {
    for tool in [AskTool::SendMessage, AskTool::WriteReceipt] {
        let mut cand = Candidate::propose(&ALL);
        cand.ask_tools.push(tool);
        let err = cand.activate().expect_err("a writing tool must refuse");
        assert!(
            err.contains(&Problem::AskCanWrite(tool)),
            "{tool:?}: {err:?}"
        );
    }
}

#[test]
fn every_problem_has_a_plain_reason() {
    let all = [
        Problem::NoChecks,
        Problem::Unchecked(Context::Date),
        Problem::Skipped(Context::Money),
        Problem::AiOnly(Context::Recipient),
        Problem::OutboxNotFromValidator(Party::Owner),
        Problem::NoValidatorStep,
        Problem::AskCanWrite(AskTool::SendMessage),
    ];
    for p in all {
        let r = p.reason();
        assert!(r.ends_with('.') && r.split_whitespace().count() < 15, "{r}");
    }
}

// ---- running crew: clean twin and planted bad drafts ----

#[test]
fn a_clean_draft_is_checked_by_code_and_ai_then_staged() {
    let c = crew();
    let mut l = ledger();
    let mut outbox = Outbox::default();
    let ai = ScriptedAi::new(&[]);
    let mut w = Scripted::new(&[CLEAN]);
    let out = run(&c, &mut l, &mut outbox, &ai, &mut w);
    assert!(matches!(out, Outcome::Staged { attempts: 1 }), "{out:?}");
    assert_eq!(outbox.staged(), [CLEAN.to_string()]);
    assert_eq!(events(&l, "validator_passed"), 1);
    assert_eq!(events(&l, "outbox_staged"), 1);
    // The AI check looked at wording and tone only.
    assert_eq!(*ai.calls.borrow(), vec![Context::Wording, Context::Tone]);
    assert!(verify(&l.store().entries().expect("entries")).is_ok());
}

#[test]
fn a_bad_draft_goes_back_to_the_worker_once_and_the_fixed_draft_is_staged() {
    let c = crew();
    let mut l = ledger();
    let mut outbox = Outbox::default();
    let ai = ScriptedAi::new(&[]);
    let mut w = Scripted::new(&[WRONG_PRICE, CLEAN]);
    let out = run(&c, &mut l, &mut outbox, &ai, &mut w);
    assert!(matches!(out, Outcome::Staged { attempts: 2 }), "{out:?}");
    assert!(w.told[0].is_empty(), "the first draft gets no broken rules");
    assert!(!w.told[1].is_empty(), "the rewrite is told what broke");
    assert_eq!(outbox.staged(), [CLEAN.to_string()]);
    assert_eq!(events(&l, "validator_failed"), 1);
    assert_eq!(events(&l, "validator_passed"), 1);
    assert_eq!(events(&l, "outbox_staged"), 1);
}

#[test]
fn a_draft_that_fails_twice_is_never_staged() {
    let c = crew();
    let mut l = ledger();
    let mut outbox = Outbox::default();
    let ai = ScriptedAi::new(&[]);
    let mut w = Scripted::new(&[WRONG_PRICE, WRONG_PRICE]);
    let out = run(&c, &mut l, &mut outbox, &ai, &mut w);
    match out {
        Outcome::HeldForOwner {
            attempts,
            last_codes,
        } => {
            assert_eq!(attempts, MAX_DRAFTS);
            assert!(!last_codes.is_empty());
        }
        other => panic!("expected a hold, got {other:?}"),
    }
    assert!(outbox.staged().is_empty());
    assert_eq!(events(&l, "validator_failed"), 2);
    assert_eq!(events(&l, "outbox_staged"), 0);
    // Even a later direct try cannot stage either draft.
    for text in [WRONG_PRICE, CLEAN] {
        let err = outbox
            .stage(&mut l, &scanner(), AT, RUN, text)
            .expect_err("the held run must not stage");
        assert!(
            matches!(err, GateError::HeldForOwner | GateError::NoReceipt),
            "{err:?}"
        );
    }
    assert!(outbox.staged().is_empty());
    assert_eq!(events(&l, "outbox_staged"), 0);
}

#[test]
fn an_ai_pass_cannot_rescue_a_draft_that_breaks_a_code_rule() {
    let c = crew();
    let mut l = ledger();
    let mut outbox = Outbox::default();
    let ai = ScriptedAi::new(&[]);
    let mut w = Scripted::new(&[WRONG_PRICE, WRONG_PRICE]);
    let out = run(&c, &mut l, &mut outbox, &ai, &mut w);
    assert!(matches!(out, Outcome::HeldForOwner { .. }), "{out:?}");
    assert!(outbox.staged().is_empty());
}

#[test]
fn an_ai_fail_or_unsure_holds_a_draft_the_code_check_passed() {
    for bad in [AiVerdict::Fail, AiVerdict::Unsure] {
        let c = crew();
        let mut l = ledger();
        let mut outbox = Outbox::default();
        // Wording says bad on the first draft, then everything passes.
        let ai = ScriptedAi::new(&[bad]);
        let mut w = Scripted::new(&[CLEAN, CLEAN]);
        let out = run(&c, &mut l, &mut outbox, &ai, &mut w);
        assert!(
            matches!(out, Outcome::Staged { attempts: 2 }),
            "{bad:?}: {out:?}"
        );
        assert!(
            w.told[1].iter().any(|code| code.starts_with("AI_")),
            "{:?}",
            w.told
        );
        assert_eq!(events(&l, "validator_failed"), 1, "{bad:?}");
    }
}

#[test]
fn two_ai_failures_hold_the_draft_for_the_owner() {
    let c = crew();
    let mut l = ledger();
    let mut outbox = Outbox::default();
    let ai = ScriptedAi::new(&[AiVerdict::Fail, AiVerdict::Pass, AiVerdict::Fail]);
    let mut w = Scripted::new(&[CLEAN, CLEAN]);
    let out = run(&c, &mut l, &mut outbox, &ai, &mut w);
    assert!(matches!(out, Outcome::HeldForOwner { .. }), "{out:?}");
    assert!(outbox.staged().is_empty());
}

// ---- Ask is read only ----

#[test]
fn ask_answers_questions_with_read_only_tools() {
    let c = crew();
    match c.ask(&AskRequest::Question("When is the next reminder?".into())) {
        AskReply::ReadOnly(tools) => {
            assert!(!tools.is_empty());
            assert!(tools.iter().all(|t| !t.writes()), "{tools:?}");
        }
        other => panic!("expected a read only route, got {other:?}"),
    }
}

#[test]
fn ask_refuses_to_act_and_writes_nothing() {
    let c = crew();
    let l = ledger();
    let before = l.store().entries().expect("entries").len();
    match c.ask(&AskRequest::Act("Send the reminder now".into())) {
        AskReply::Refused { en, id } => {
            assert!(!en.is_empty() && !id.is_empty());
            assert!(en.ends_with('.') && id.ends_with('.'));
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
    assert_eq!(l.store().entries().expect("entries").len(), before);
}

// ---- the owner card ----

#[test]
fn the_failed_twice_card_is_valid_in_both_languages() {
    for lang in [Lang::English, Lang::Indonesian] {
        let t = failed_twice_card(lang);
        assert!(check_failed_twice_card(&t, lang).is_empty(), "{lang:?}");
        assert_eq!(t.choices.iter().filter(|c| c.recommended).count(), 1);
        assert!(t.cost.starts_with("Rp0"));
    }
}

#[test]
fn a_card_that_recommends_explain_first_or_sends_on_silence_is_flagged() {
    let mut t = failed_twice_card(Lang::English);
    for c in &mut t.choices {
        c.recommended = c.label == "Explain first";
    }
    assert!(!check_failed_twice_card(&t, Lang::English).is_empty());
    let mut t = failed_twice_card(Lang::English);
    t.on_silence = reeve_control::p2_defs::OnSilence::Proceed;
    assert!(!check_failed_twice_card(&t, Lang::English).is_empty());
}
