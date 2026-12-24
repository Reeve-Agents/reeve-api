//! T-CT-851 and T-DC-850: the ask-or-auto gate, the "Approve this action?" card and the
//! undo-window payload.
//!
//! Every value is invented, and every clock is a fixed fake. The reminder is a rent reminder, one
//! example of a message; the same gate serves an invoice, a bill, a subscription notice or a post.

mod common;
use common::restart::{check_restarts, Accepted, RestartWorld};
use reeve_control::dispatch::MockConnector;
use reeve_control::limits::{ActionClass, Level};
use reeve_control::outbox::{
    audit_items, AuditProblem, Ended, IdempotencyKey, ItemStatus, KeyParts, Origin, Outbox,
    OutboxError, OutboxItem, Queued, StageRequest, UNDO_WINDOW_SECS,
};
use reeve_control::outbox_gate::{
    approve_card, check_approve_card, check_window_payload, effective_level, route, window_payload,
    Answer, Answered, AskDesk, DeskError, Route, Submit, Submitted, WindowAnswer, ANSWERS,
    MOCK_COST, WINDOW_ANSWERS,
};
use reeve_control::p2_defs::{OnSilence, Undo};
use reeve_control::send_record::recover;
use reeve_receipts::{Ledger, MemoryStore, PiiScanner};
use reeve_verify::ledger_bridge::{append_audit, AuditResult};
use reeve_verify::validator::Facts;
use reeve_verify::{draft_hash, Gate, Lang};

const RUN: &str = "run-1";
const TEXT: &str =
    "Halo, sewa kamar K01 sebesar Rp1.250.000 jatuh tempo 2027-01-01. Dibuat dengan bantuan AI.";
const VERSION: &str = "0000000000000000000000000000000000000000000000000000000000000001";
/// A fixed fake "now".
const NOW: u64 = 1_795_000_000;
const SUBJECT: &str = "the rent reminder";
const RECIPIENT: &str = "Room K01";

fn ledger() -> Ledger<MemoryStore> {
    Ledger::open(MemoryStore::default()).expect("empty ledger opens")
}

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn checked_ledger() -> Ledger<MemoryStore> {
    let mut l = ledger();
    let facts = Facts {
        prices: vec![1_250_000],
        max_length: 300,
        ..Facts::default()
    };
    Gate::new(&facts)
        .check(&mut l, &scanner(), "2026-12-01T09:00:00.000Z", RUN, TEXT)
        .expect("the sample draft passes");
    l
}

fn parts(class: ActionClass) -> KeyParts {
    KeyParts {
        workflow_id: "rent-reminders".into(),
        version_hash: VERSION.into(),
        tenant_alias: "t-01".into(),
        action_class: class,
        due_slot: "2027-01".into(),
    }
}

fn submit(class: ActionClass, level: Level, unusual: bool, lang: Lang) -> Submit<'static> {
    Submit {
        run_id: RUN,
        parts: parts(class),
        text: TEXT,
        supplied_key: None,
        level,
        unusual,
        lang,
        subject: SUBJECT,
        recipient: RECIPIENT,
    }
}

fn staged_receipts(l: &Ledger<MemoryStore>) -> usize {
    l.store()
        .stored
        .iter()
        .filter(|e| e.fields().get("event").and_then(|v| v.as_str()) == Some("outbox_staged"))
        .count()
}

struct World {
    ledger: Ledger<MemoryStore>,
    outbox: Outbox,
    desk: AskDesk,
}

fn world() -> World {
    World {
        ledger: checked_ledger(),
        outbox: Outbox::new(),
        desk: AskDesk::new(),
    }
}

impl World {
    fn submit(&mut self, req: &Submit<'_>, now: u64) -> Result<Submitted, OutboxError> {
        self.desk.submit(
            &mut self.outbox,
            &mut self.ledger,
            &scanner(),
            Some(now),
            req,
        )
    }

    fn answer(&mut self, key: &IdempotencyKey, a: Answer, now: u64) -> Result<Answered, DeskError> {
        self.desk.answer(
            &mut self.outbox,
            &mut self.ledger,
            &scanner(),
            Some(now),
            key,
            a,
        )
    }
}

// ---- the route ----

#[test]
fn only_levels_that_run_by_themselves_reach_the_countdown() {
    let c = ActionClass::OutboundMessage;
    assert_eq!(route(c, Level::Ask, false), Route::AskOwner);
    assert_eq!(route(c, Level::Ask, true), Route::AskOwner);
    assert_eq!(route(c, Level::AskIfUnusual, false), Route::Countdown);
    assert_eq!(route(c, Level::AskIfUnusual, true), Route::AskOwner);
    assert_eq!(route(c, Level::DoAndReport, false), Route::Countdown);
    assert_eq!(route(c, Level::Do, false), Route::Countdown);
}

#[test]
fn hard_ask_steps_and_deletion_never_run_by_themselves() {
    for class in [ActionClass::AlwaysAsk, ActionClass::Deletion] {
        for level in [
            Level::Ask,
            Level::AskIfUnusual,
            Level::DoAndReport,
            Level::Do,
        ] {
            assert_eq!(effective_level(class, level), Level::Ask);
            assert_eq!(
                route(class, level, false),
                Route::AskOwner,
                "{class:?} {level:?}"
            );
        }
    }
}

#[test]
fn routine_money_stops_at_ask_if_unusual_and_asks_for_anything_unusual() {
    let c = ActionClass::MoneyChange;
    assert_eq!(effective_level(c, Level::Ask), Level::Ask);
    for level in [Level::AskIfUnusual, Level::DoAndReport, Level::Do] {
        assert_eq!(effective_level(c, level), Level::AskIfUnusual, "{level:?}");
        // A routine amount goes through by itself; anything different asks (KEP-21).
        assert_eq!(route(c, level, false), Route::Countdown, "{level:?}");
        assert_eq!(route(c, level, true), Route::AskOwner, "{level:?}");
    }
    assert_eq!(route(c, Level::Ask, false), Route::AskOwner);
}

// ---- ask: no countdown ----

#[test]
fn an_action_at_ask_makes_one_card_and_never_enters_the_countdown() {
    let mut w = world();
    let r = submit(
        ActionClass::OutboundMessage,
        Level::Ask,
        false,
        Lang::English,
    );
    let out = w.submit(&r, NOW).unwrap();
    let Submitted::Asked(key) = out else {
        panic!("expected a question, got {out:?}");
    };
    assert_eq!(w.desk.pending().len(), 1);
    assert!(w.outbox.items().is_empty(), "nothing is in the outbox");
    assert_eq!(
        staged_receipts(&w.ledger),
        0,
        "no receipt before the owner answers"
    );
    // Wait a whole day: nothing becomes due, because nothing is counting down.
    assert!(w.outbox.due(NOW + 86_400).is_empty());
    assert!(w.outbox.due(NOW + UNDO_WINDOW_SECS).is_empty());
    assert_eq!(w.desk.pending()[0].key, key);
}

#[test]
fn the_approval_card_is_valid_in_both_languages() {
    for lang in [Lang::English, Lang::Indonesian] {
        let card = approve_card(lang, SUBJECT, RECIPIENT);
        assert!(
            check_approve_card(&card).is_empty(),
            "{:?}",
            check_approve_card(&card)
        );
        let t = &card.template;
        assert!((2..=4).contains(&t.choices.len()));
        assert_eq!(t.choices.iter().filter(|c| c.recommended).count(), 1);
        assert_eq!(t.on_silence, OnSilence::Wait, "silence sends nothing");
        assert_eq!(t.undo, Undo::Minutes(10));
        assert!(t.cost.contains(MOCK_COST), "cost: {}", t.cost);
        let explain = Answer::ExplainFirst.label(lang);
        let labels: Vec<_> = t.choices.iter().map(|c| c.label.as_str()).collect();
        assert!(labels.contains(&explain));
        assert!(t
            .choices
            .iter()
            .all(|c| !(c.label == explain && c.recommended)));
        assert_eq!(labels, ANSWERS.map(|a| a.label(lang)));
    }
    let en = approve_card(Lang::English, SUBJECT, RECIPIENT);
    assert_eq!(en.template.question, "Approve this action?");
    assert!(en.template.question.split_whitespace().count() < 20);
}

#[test]
fn the_pending_question_holds_the_same_valid_card() {
    let mut w = world();
    let r = submit(
        ActionClass::OutboundMessage,
        Level::Ask,
        false,
        Lang::Indonesian,
    );
    w.submit(&r, NOW).unwrap();
    let card = &w.desk.pending()[0].card;
    assert!(check_approve_card(card).is_empty());
    assert_eq!(card.template.question, "Setujui tindakan ini?");
    assert!(card.template.impact.contains(RECIPIENT));
}

#[test]
fn asking_twice_keeps_one_question() {
    let mut w = world();
    let r = submit(
        ActionClass::OutboundMessage,
        Level::Ask,
        false,
        Lang::English,
    );
    assert!(matches!(w.submit(&r, NOW).unwrap(), Submitted::Asked(_)));
    assert!(matches!(
        w.submit(&r, NOW + 5).unwrap(),
        Submitted::AlreadyAsked(_)
    ));
    assert_eq!(w.desk.pending().len(), 1);
}

#[test]
fn an_unchecked_draft_is_never_put_in_front_of_the_owner() {
    let mut w = world();
    let mut r = submit(
        ActionClass::OutboundMessage,
        Level::Ask,
        false,
        Lang::English,
    );
    r.text = "Halo, sewa kamar K01 sebesar Rp9.999.999.";
    let err = w.submit(&r, NOW).unwrap_err();
    assert!(matches!(err, OutboxError::NotValidated));
    assert!(w.desk.pending().is_empty());
    assert!(w.outbox.items().is_empty());
}

#[test]
fn no_clock_means_no_question_and_no_message() {
    let mut w = world();
    let r = submit(
        ActionClass::OutboundMessage,
        Level::Ask,
        false,
        Lang::English,
    );
    let err = w
        .desk
        .submit(&mut w.outbox, &mut w.ledger, &scanner(), None, &r)
        .unwrap_err();
    assert!(matches!(err, OutboxError::ClockUnavailable));
    assert!(w.desk.pending().is_empty());
}

#[test]
fn ask_if_unusual_asks_only_for_an_unusual_case() {
    let mut w = world();
    let normal = submit(
        ActionClass::OutboundMessage,
        Level::AskIfUnusual,
        false,
        Lang::English,
    );
    assert!(matches!(
        w.submit(&normal, NOW).unwrap(),
        Submitted::Countdown(Queued::New(_))
    ));
    let mut w = world();
    let odd = submit(
        ActionClass::OutboundMessage,
        Level::AskIfUnusual,
        true,
        Lang::English,
    );
    assert!(matches!(w.submit(&odd, NOW).unwrap(), Submitted::Asked(_)));
    assert!(w.outbox.items().is_empty());
}

#[test]
fn hard_ask_steps_ask_even_when_the_policy_says_do() {
    let mut w = world();
    let r = submit(ActionClass::AlwaysAsk, Level::Do, false, Lang::English);
    assert!(matches!(w.submit(&r, NOW).unwrap(), Submitted::Asked(_)));
    assert!(w.outbox.items().is_empty());
}

#[test]
fn money_is_cut_to_ask_if_unusual_even_when_the_policy_says_do() {
    let mut w = world();
    let routine = submit(ActionClass::MoneyChange, Level::Do, false, Lang::English);
    assert!(matches!(
        w.submit(&routine, NOW).unwrap(),
        Submitted::Countdown(Queued::New(_))
    ));
    let mut w = world();
    let odd = submit(ActionClass::MoneyChange, Level::Do, true, Lang::English);
    assert!(matches!(w.submit(&odd, NOW).unwrap(), Submitted::Asked(_)));
    assert!(w.outbox.items().is_empty());
}

// ---- auto: the countdown ----

#[test]
fn an_action_that_runs_by_itself_waits_out_the_window() {
    let mut w = world();
    let r = submit(
        ActionClass::OutboundMessage,
        Level::Do,
        false,
        Lang::English,
    );
    let out = w.submit(&r, NOW).unwrap();
    assert!(matches!(out, Submitted::Countdown(Queued::New(_))));
    assert!(w.desk.pending().is_empty());
    let item = &w.outbox.items()[0];
    assert_eq!(item.origin, Origin::Auto(Level::Do));
    assert_eq!(item.due_at, NOW + UNDO_WINDOW_SECS);
    assert!(w.outbox.due(NOW + UNDO_WINDOW_SECS - 1).is_empty());
    assert_eq!(w.outbox.due(NOW + UNDO_WINDOW_SECS).len(), 1);
    assert!(w.outbox.audit().is_empty());
    // The same message again is not staged twice.
    let again = w.submit(&r, NOW + 1).unwrap();
    assert!(matches!(again, Submitted::Countdown(Queued::Duplicate(_))));
    assert_eq!(w.outbox.items().len(), 1);
}

// ---- release only after the owner says yes ----

#[test]
fn send_it_stages_the_message_and_the_window_starts_at_the_answer() {
    let mut w = world();
    let r = submit(
        ActionClass::OutboundMessage,
        Level::Ask,
        false,
        Lang::English,
    );
    let Submitted::Asked(key) = w.submit(&r, NOW).unwrap() else {
        panic!("expected a question");
    };
    let answered = w.answer(&key, Answer::SendIt, NOW + 300).unwrap();
    assert!(matches!(answered, Answered::Staged(Queued::New(_))));
    assert!(w.desk.pending().is_empty());
    let item = &w.outbox.items()[0];
    assert!(matches!(item.origin, Origin::OwnerApproved(_)));
    assert_eq!(item.staged_at, NOW + 300);
    assert_eq!(item.due_at, NOW + 300 + UNDO_WINDOW_SECS);
    assert_eq!(staged_receipts(&w.ledger), 1);
    assert!(w.outbox.audit().is_empty());
}

#[test]
fn dont_send_closes_the_question_and_sends_nothing() {
    let mut w = world();
    let r = submit(
        ActionClass::OutboundMessage,
        Level::Ask,
        false,
        Lang::English,
    );
    let Submitted::Asked(key) = w.submit(&r, NOW).unwrap() else {
        panic!("expected a question");
    };
    assert!(matches!(
        w.answer(&key, Answer::DontSend, NOW + 1).unwrap(),
        Answered::NotSent
    ));
    assert!(w.desk.pending().is_empty());
    assert!(w.outbox.items().is_empty());
    assert_eq!(staged_receipts(&w.ledger), 0);
    assert!(matches!(
        w.answer(&key, Answer::SendIt, NOW + 2),
        Err(DeskError::NotWaiting)
    ));
}

#[test]
fn explain_first_keeps_the_question_open_and_sends_nothing() {
    let mut w = world();
    let r = submit(
        ActionClass::OutboundMessage,
        Level::Ask,
        false,
        Lang::English,
    );
    let Submitted::Asked(key) = w.submit(&r, NOW).unwrap() else {
        panic!("expected a question");
    };
    let Answered::Explained(text) = w.answer(&key, Answer::ExplainFirst, NOW + 1).unwrap() else {
        panic!("expected an explanation");
    };
    assert!(!text.is_empty());
    assert_eq!(w.desk.pending().len(), 1);
    assert!(w.outbox.items().is_empty());
}

#[test]
fn silence_changes_nothing() {
    let mut w = world();
    let r = submit(
        ActionClass::OutboundMessage,
        Level::Ask,
        false,
        Lang::English,
    );
    w.submit(&r, NOW).unwrap();
    // Days pass with no answer.
    assert!(w.outbox.due(NOW + 7 * 86_400).is_empty());
    assert_eq!(w.desk.pending().len(), 1);
    assert_eq!(staged_receipts(&w.ledger), 0);
}

#[test]
fn a_failed_receipt_leaves_the_question_open_and_sends_nothing() {
    let mut w = world();
    let r = submit(
        ActionClass::OutboundMessage,
        Level::Ask,
        false,
        Lang::English,
    );
    let Submitted::Asked(key) = w.submit(&r, NOW).unwrap() else {
        panic!("expected a question");
    };
    w.ledger.store_mut().fail_writes = true;
    let err = w.answer(&key, Answer::SendIt, NOW + 1).unwrap_err();
    assert!(matches!(err, DeskError::Outbox(OutboxError::Receipt(_))));
    assert!(!err.owner_message().is_empty());
    assert_eq!(w.desk.pending().len(), 1);
    assert!(w.outbox.items().is_empty());
}

#[test]
fn after_a_restart_unanswered_questions_are_gone_and_nothing_was_sent() {
    let mut w = world();
    let r = submit(
        ActionClass::OutboundMessage,
        Level::Ask,
        false,
        Lang::English,
    );
    w.submit(&r, NOW).unwrap();
    let mut restarted = World {
        ledger: w.ledger,
        outbox: Outbox::new(),
        desk: AskDesk::new(),
    };
    assert!(restarted.desk.pending().is_empty());
    assert!(restarted.outbox.items().is_empty());
    assert_eq!(staged_receipts(&restarted.ledger), 0);
    // Reeve asks again at the next check.
    assert!(matches!(
        restarted.submit(&r, NOW + 3_600).unwrap(),
        Submitted::Asked(_)
    ));
}

// ---- nobody can skip the owner by calling the outbox directly ----

#[test]
fn the_outbox_itself_refuses_ask_and_levels_above_the_class_maximum() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    let cases = [
        (ActionClass::OutboundMessage, Level::Ask),
        (ActionClass::MoneyChange, Level::Do),
        (ActionClass::MoneyChange, Level::DoAndReport),
        (ActionClass::Deletion, Level::DoAndReport),
        (ActionClass::AlwaysAsk, Level::AskIfUnusual),
    ];
    for (class, level) in cases {
        let r = StageRequest {
            run_id: RUN,
            parts: parts(class),
            text: TEXT,
            supplied_key: None,
            origin: Origin::Auto(level),
        };
        let err = ob.stage(&mut l, &scanner(), Some(NOW), &r).unwrap_err();
        assert!(
            matches!(err, OutboxError::NeedsApproval),
            "{class:?} {level:?}"
        );
        assert!(err.owner_message().contains("approval"));
    }
    assert!(ob.items().is_empty());
    assert_eq!(staged_receipts(&l), 0);
}

fn item(class: ActionClass, origin: Origin) -> OutboxItem {
    let p = parts(class);
    OutboxItem {
        key: IdempotencyKey::derive(&p).unwrap(),
        parts: p,
        text: TEXT.into(),
        text_hash: draft_hash(TEXT),
        staged_at: NOW,
        due_at: NOW + UNDO_WINDOW_SECS,
        status: ItemStatus::Staged,
        origin,
        resend_of: None,
        order_ref: None,
        checked_at: None,
    }
}

#[test]
fn planted_ask_bypass_is_caught() {
    let bad = item(ActionClass::OutboundMessage, Origin::Auto(Level::Ask));
    assert!(audit_items(&[bad])
        .iter()
        .any(|p| matches!(p, AuditProblem::AskInCountdown(_))));
}

#[test]
fn planted_level_above_the_class_maximum_is_caught() {
    for level in [Level::DoAndReport, Level::Do] {
        let bad = item(ActionClass::MoneyChange, Origin::Auto(level));
        assert!(
            audit_items(&[bad])
                .iter()
                .any(|p| matches!(p, AuditProblem::LevelAboveMax(_))),
            "money {level:?}"
        );
    }
    for level in [Level::AskIfUnusual, Level::DoAndReport, Level::Do] {
        let bad = item(ActionClass::AlwaysAsk, Origin::Auto(level));
        assert!(
            audit_items(&[bad])
                .iter()
                .any(|p| matches!(p, AuditProblem::LevelAboveMax(_))),
            "{level:?}"
        );
    }
}

#[test]
fn clean_auto_items_pass_the_audit() {
    let ok = item(
        ActionClass::OutboundMessage,
        Origin::Auto(Level::DoAndReport),
    );
    assert!(audit_items(&[ok]).is_empty());
}

// ---- the Auditor plants invalid P2 cards ----

#[test]
fn planted_invalid_approval_cards_are_caught() {
    let lang = Lang::English;
    let good = approve_card(lang, SUBJECT, RECIPIENT);
    assert!(check_approve_card(&good).is_empty());
    let explain = Answer::ExplainFirst.label(lang);

    let mut c = good.clone();
    for ch in &mut c.template.choices {
        ch.recommended = ch.label == explain;
    }
    assert!(check_approve_card(&c)
        .iter()
        .any(|p| p.contains("explain first must never")));

    let mut c = good.clone();
    c.template.choices[1].recommended = true;
    assert!(!check_approve_card(&c).is_empty(), "two recommendations");

    let mut c = good.clone();
    c.template.choices.retain(|ch| ch.label != explain);
    assert!(!check_approve_card(&c).is_empty(), "no explain first");

    let mut c = good.clone();
    c.template.choices.push(c.template.choices[1].clone());
    c.template.choices.push(c.template.choices[1].clone());
    assert!(!check_approve_card(&c).is_empty(), "five options");

    let mut c = good.clone();
    c.template.impact = String::new();
    assert!(!check_approve_card(&c).is_empty(), "empty impact");

    let mut c = good.clone();
    c.template.risk = "The payload could hit the webhook twice.".into();
    assert!(!check_approve_card(&c).is_empty(), "jargon");

    let mut c = good.clone();
    c.template.impact = "Key idem_40078b46ed6be28846bd58348ae10f4c goes out.".into();
    assert!(!check_approve_card(&c).is_empty(), "raw key");

    let mut c = good.clone();
    c.template.on_silence = OnSilence::Proceed;
    assert!(check_approve_card(&c)
        .iter()
        .any(|p| p.contains("silence must never send")));

    let mut c = good.clone();
    c.template.undo = Undo::No;
    assert!(!check_approve_card(&c).is_empty(), "no undo");

    let mut c = good.clone();
    c.template.question = "Approve this action, and tell me everything about what Reeve plans to do with the message today when it runs?".into();
    assert!(!check_approve_card(&c).is_empty(), "long question");

    let mut c = good;
    c.template.choices.swap(0, 1);
    assert!(!check_approve_card(&c).is_empty(), "wrong order");
}

// ---- the undo-window payload ----

fn staged(w: &mut World) -> OutboxItem {
    let r = submit(
        ActionClass::OutboundMessage,
        Level::Do,
        false,
        Lang::English,
    );
    w.submit(&r, NOW).unwrap();
    w.outbox.items()[0].clone()
}

#[test]
fn the_payload_shows_ten_minutes_when_staged() {
    let mut w = world();
    let it = staged(&mut w);
    for lang in [Lang::English, Lang::Indonesian] {
        let p = window_payload(&it, Some(NOW), lang, SUBJECT, RECIPIENT).unwrap();
        assert_eq!(p.remaining_secs, 600);
        assert_eq!(p.remaining_minutes, 10);
        assert_eq!(p.recipient, RECIPIENT);
        assert_eq!(p.text, TEXT);
        assert!(
            check_window_payload(&p).is_empty(),
            "{:?}",
            check_window_payload(&p)
        );
        let t = &p.template;
        assert!(t.question.contains("10"));
        assert!(t.cost.contains("Rp0"));
        assert_eq!(
            t.on_silence,
            OnSilence::Proceed,
            "send when the window closes"
        );
        assert_eq!(t.undo, Undo::Minutes(10));
        let labels: Vec<_> = t.choices.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(labels, WINDOW_ANSWERS.map(|a| a.label(lang)));
        assert!(t
            .choices
            .iter()
            .any(|c| c.recommended && c.label == WindowAnswer::LetItSend.label(lang)));
    }
    let en = window_payload(&it, Some(NOW), Lang::English, SUBJECT, RECIPIENT).unwrap();
    let labels: Vec<_> = en
        .template
        .choices
        .iter()
        .map(|c| c.label.as_str())
        .collect();
    assert!(labels.contains(&"Undo") && labels.contains(&"Explain first"));
}

/// The countdown at the edges: visible at 09:59 into the window, closed at 10:00.
#[test]
fn the_countdown_is_visible_at_0959_and_closed_at_1000() {
    let mut w = world();
    let it = staged(&mut w);
    let at =
        |elapsed: u64| window_payload(&it, Some(NOW + elapsed), Lang::English, SUBJECT, RECIPIENT);
    let p = at(599).expect("visible at 09:59");
    assert_eq!(p.remaining_secs, 1);
    assert_eq!(p.remaining_minutes, 1);
    assert!(p.template.question.contains("1 minute?"));
    assert!(check_window_payload(&p).is_empty());
    assert!(at(600).is_none(), "closed at 10:00");
    assert!(at(601).is_none());
    assert!(at(86_400).is_none());
}

#[test]
fn minutes_left_round_up() {
    let mut w = world();
    let it = staged(&mut w);
    let mins = |elapsed: u64| {
        window_payload(&it, Some(NOW + elapsed), Lang::English, SUBJECT, RECIPIENT)
            .unwrap()
            .remaining_minutes
    };
    assert_eq!(mins(0), 10);
    assert_eq!(mins(1), 10);
    assert_eq!(mins(60), 9);
    assert_eq!(mins(539), 2);
    assert_eq!(mins(540), 1);
    assert_eq!(mins(599), 1);
}

#[test]
fn no_payload_without_a_clock() {
    let mut w = world();
    let it = staged(&mut w);
    assert!(window_payload(&it, None, Lang::English, SUBJECT, RECIPIENT).is_none());
}

#[test]
fn the_payload_has_no_raw_id_key_or_hash() {
    let mut w = world();
    let it = staged(&mut w);
    for lang in [Lang::English, Lang::Indonesian] {
        let p = window_payload(&it, Some(NOW + 30), lang, SUBJECT, RECIPIENT).unwrap();
        let t = &p.template;
        let shown = [
            &t.question,
            &t.reason,
            &t.impact,
            &t.risk,
            &t.cost,
            &t.explain_first,
            &t.silence_after,
            &p.recipient,
            &p.text,
        ]
        .map(|s| s.to_lowercase())
        .join(" ");
        assert!(!shown.contains("idem_"));
        assert!(!shown.contains(it.key.as_str()));
        assert!(!shown.contains(&it.text_hash));
        assert!(!shown.contains("outbox"));
        assert!(!shown.contains("idempotency"));
        assert!(!shown.contains("hash"));
    }
}

#[test]
fn planted_invalid_window_payloads_are_caught() {
    let mut w = world();
    let it = staged(&mut w);
    let good = window_payload(&it, Some(NOW + 10), Lang::English, SUBJECT, RECIPIENT).unwrap();
    assert!(check_window_payload(&good).is_empty());

    let mut p = good.clone();
    p.template.choices.retain(|c| c.label != "Undo");
    assert!(!check_window_payload(&p).is_empty(), "no Undo button");

    let mut p = good.clone();
    p.template.choices.retain(|c| c.label != "Explain first");
    assert!(!check_window_payload(&p).is_empty(), "no Explain first");

    let mut p = good.clone();
    for c in &mut p.template.choices {
        c.recommended = c.label == "Explain first";
    }
    assert!(check_window_payload(&p)
        .iter()
        .any(|m| m.contains("explain first must never")));

    let mut p = good.clone();
    p.template.on_silence = OnSilence::Wait;
    assert!(check_window_payload(&p)
        .iter()
        .any(|m| m.contains("send when the window closes")));

    let mut p = good.clone();
    p.template.cost = "12.000".into();
    assert!(!check_window_payload(&p).is_empty(), "cost not Rp0");

    let mut p = good.clone();
    p.remaining_minutes = 3;
    assert!(!check_window_payload(&p).is_empty(), "minutes mismatch");

    let mut p = good.clone();
    p.template.undo = Undo::No;
    assert!(!check_window_payload(&p).is_empty(), "no undo");

    let mut p = good.clone();
    p.template.impact = format!("Key {} goes out.", it.key.as_str());
    assert!(!check_window_payload(&p).is_empty(), "raw key shown");

    let mut p = good.clone();
    p.template.risk = "The webhook payload may fire twice.".into();
    assert!(!check_window_payload(&p).is_empty(), "technical words");

    let mut p = good;
    p.recipient = it.text_hash.clone();
    p.text = it.text_hash.clone();
    assert!(!check_window_payload(&p).is_empty(), "raw hash as text");
}

// ---- no clock or random source in the gate ----

#[test]
fn the_gate_source_has_no_clock_or_random_source() {
    let src = include_str!("../src/outbox_gate.rs");
    let code: String = src
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    for word in [
        "SystemTime",
        "Instant",
        "UNIX_EPOCH",
        "rand::",
        "thread_rng",
        "getrandom",
        "Uuid",
        "uuid::",
        "::now(",
    ] {
        assert!(!code.contains(word), "outbox_gate.rs must not use {word}");
    }
}

// ---- "Don't send" holds for good, for a message about one order or question ----

#[test]
fn an_open_card_stops_the_same_order_from_counting_down() {
    let mut w = world();
    let class = ActionClass::OutboundMessage;
    let submit_at = |w: &mut World, level| {
        w.desk.submit_for_order(
            &mut w.outbox,
            &mut w.ledger,
            &scanner(),
            Some(NOW),
            &submit(class, level, false, Lang::English),
            "order-1",
        )
    };
    let Ok(Submitted::Asked(key)) = submit_at(&mut w, Level::Ask) else {
        panic!("expected a question");
    };
    assert!(matches!(
        submit_at(&mut w, Level::Do),
        Ok(Submitted::AlreadyAsked(k)) if k == key
    ));
    assert_eq!(staged_receipts(&w.ledger), 0);

    w.answer(&key, Answer::DontSend, NOW + 1).unwrap();
    assert!(matches!(
        submit_at(&mut w, Level::Do),
        Err(OutboxError::Declined)
    ));
    assert_eq!(staged_receipts(&w.ledger), 0);
}

/// A card closed for another reason holds like a "no", also after a restart, but no receipt says that
/// the owner said no.
#[test]
fn a_card_closed_without_a_no_says_why_and_holds() {
    for why in Ended::ALL {
        let mut w = world();
        let req = submit(
            ActionClass::OutboundMessage,
            Level::Ask,
            false,
            Lang::English,
        );
        let ask = |w: &mut World| {
            let (at, desk) = (Some(NOW), &mut AskDesk::new());
            desk.submit_for_order(
                &mut w.outbox,
                &mut w.ledger,
                &scanner(),
                at,
                &req,
                "order-1",
            )
        };
        let Ok(Submitted::Asked(key)) = w.desk.submit_for_order(
            &mut w.outbox,
            &mut w.ledger,
            &scanner(),
            Some(NOW),
            &req,
            "order-1",
        ) else {
            panic!("expected a question");
        };
        assert!(matches!(
            w.answer(&key, Answer::Ended(why), NOW + 1),
            Ok(Answered::NotSent)
        ));
        assert!(matches!(ask(&mut w), Err(OutboxError::Declined)), "{why:?}");
        let said = |action: &str| {
            let stored = &w.ledger.store().stored;
            stored
                .iter()
                .any(|e| e.fields().get("action").and_then(|v| v.as_str()) == Some(action))
        };
        assert!(said(why.action()) && !said("message_declined"), "{why:?}");
    }
}

#[test]
fn a_no_to_a_daily_key_does_not_block_another_message_that_day() {
    let mut w = world();
    let req = submit(
        ActionClass::OutboundMessage,
        Level::Ask,
        false,
        Lang::English,
    );
    let Ok(Submitted::Asked(key)) = w.submit(&req, NOW) else {
        panic!("expected a question");
    };
    w.answer(&key, Answer::DontSend, NOW + 1).unwrap();
    assert!(matches!(
        w.submit(&req, NOW + 2),
        Ok(Submitted::Asked(k)) if k == key
    ));
    assert!(matches!(
        w.answer(&key, Answer::SendIt, NOW + 3),
        Ok(Answered::Staged(Queued::New(_)))
    ));
}

#[test]
fn a_question_about_an_order_is_not_open_until_it_is_written_down() {
    let mut w = world();
    let r = submit(
        ActionClass::OutboundMessage,
        Level::Ask,
        false,
        Lang::English,
    );
    let ask = |w: &mut World| {
        w.desk.submit_for_order(
            &mut w.outbox,
            &mut w.ledger,
            &scanner(),
            Some(NOW),
            &r,
            "order-1",
        )
    };
    w.ledger.store_mut().fail_writes = true;
    let failed = ask(&mut w);
    assert!(matches!(failed, Err(OutboxError::Receipt(_))), "{failed:?}");
    assert!(w.desk.pending().is_empty());

    w.ledger.store_mut().fail_writes = false;
    w.ledger.resume().unwrap();
    assert!(matches!(ask(&mut w), Ok(Submitted::Asked(_))));
    assert_eq!(w.desk.pending().len(), 1);
}

// ---- the same steps with and without a restart ----

const SUITE: &str = "suite-v1";

/// One message: who gets it, which month, which order it is about, and its level.
#[derive(Debug, Clone, Copy)]
struct Message(&'static str, &'static str, Option<&'static str>, Level);

#[derive(Debug)]
enum GateStep {
    /// Reeve's own check wants to send this message.
    Check(Message, u64),
    /// Reeve's check runs again, and then the owner answers the card.
    Answer(Message, Answer, u64),
    /// The owner taps Undo.
    Undo(Message, u64),
    /// Everything that is due goes out.
    Sweep(u64),
}

/// Saved: the ledger and the queued messages. The desk with its open cards is memory.
struct GateWorld(World);

impl GateWorld {
    fn check(&mut self, m: &Message, at: u64) -> (IdempotencyKey, String) {
        let Message(who, slot, order, level) = *m;
        let r = Submit {
            parts: KeyParts {
                tenant_alias: who.into(),
                due_slot: slot.into(),
                ..parts(ActionClass::OutboundMessage)
            },
            ..submit(ActionClass::OutboundMessage, level, false, Lang::English)
        };
        let key = match order {
            Some(o) => IdempotencyKey::derive_for_order(&r.parts, o).unwrap(),
            None => IdempotencyKey::derive(&r.parts).unwrap(),
        };
        let World {
            desk,
            outbox,
            ledger,
        } = &mut self.0;
        let now = Some(NOW + at);
        let got = match order {
            Some(o) => desk.submit_for_order(outbox, ledger, &scanner(), now, &r, o),
            None => desk.submit(outbox, ledger, &scanner(), now, &r),
        };
        let said = match got {
            Ok(Submitted::Asked(_) | Submitted::AlreadyAsked(_)) => "the owner is asked".into(),
            Ok(Submitted::Countdown(Queued::New(_))) => "counting down".into(),
            Ok(Submitted::Countdown(Queued::Duplicate(_))) => "handled before".into(),
            Err(e) => format!("refused: {}", e.owner_message()),
        };
        (key, said)
    }
}

impl RestartWorld for GateWorld {
    type Step = GateStep;

    fn new() -> Self {
        let mut w = world();
        append_audit(
            &mut w.ledger,
            &scanner(),
            &AuditResult {
                at: "2026-12-01T09:01:00.000Z",
                run_id: RUN,
                version_hash: VERSION,
                passed: true,
                score: 100,
                counts: Some((1, 1)),
                suite_version: Some(SUITE),
            },
        )
        .unwrap();
        GateWorld(w)
    }

    fn restarted(self) -> Self {
        let mut ledger = self.0.ledger;
        let items = self.0.outbox.items().to_vec();
        let back = recover(items, &mut ledger, &scanner(), Some(NOW + 1)).unwrap();
        assert!(back.held.is_empty() && back.cards.is_empty(), "{back:?}");
        GateWorld(World {
            ledger,
            outbox: back.outbox,
            desk: AskDesk::new(),
        })
    }

    fn step(&mut self, step: &GateStep) -> Vec<String> {
        match step {
            GateStep::Check(m, at) => vec![self.check(m, *at).1],
            GateStep::Answer(m, answer, at) => {
                let (key, _) = self.check(m, *at);
                vec![match self.0.answer(&key, *answer, NOW + at) {
                    Ok(Answered::Staged(_)) => "will be sent".into(),
                    Ok(Answered::NotSent) => "will not be sent".into(),
                    Ok(Answered::Explained(why)) => why,
                    Err(e) => e.owner_message().into(),
                }]
            }
            GateStep::Undo(m, at) => {
                let (key, _) = self.check(m, *at);
                let World { outbox, ledger, .. } = &mut self.0;
                match outbox.undo(ledger, &scanner(), Some(NOW + at), &key, Level::Do) {
                    Ok(_) => vec!["undone".into()],
                    Err(e) => vec![e.owner_message(Lang::English).into()],
                }
            }
            GateStep::Sweep(at) => {
                let mut mock = MockConnector::new();
                common::sweep_in_covering_scope(
                    &mut self.0.outbox,
                    &mut self.0.ledger,
                    &scanner(),
                    Some(NOW + at),
                    SUITE,
                    &mut mock,
                )
                .unwrap();
                let sent = mock.calls().iter().map(|c| {
                    let key = IdempotencyKey(c.idempotency_key.clone());
                    let slot = &self.0.outbox.get(&key).unwrap().parts.due_slot;
                    format!("{} gets {slot}", c.tenant_alias)
                });
                sent.collect()
            }
        }
    }

    fn open(&self) -> Vec<String> {
        let card = |p: &reeve_control::outbox_gate::PendingApproval| {
            format!("card {} {}", p.parts.tenant_alias, p.parts.due_slot)
        };
        self.0.desk.pending().iter().map(card).collect()
    }
}

#[test]
fn the_gate_goes_the_same_with_a_restart_at_any_point() {
    use GateStep::{Check, Sweep, Undo};
    let ask = Message("t-01", "2027-01", None, Level::Ask);
    let order = Message("t-02", "2027-01", Some("order-1"), Level::Ask);
    // The class has earned its trust meanwhile. The owner's "no" to this order still holds.
    let order_later = Message("t-02", "2027-01", Some("order-1"), Level::Do);
    // An order the owner has not answered about: more trust does not answer for them.
    let waiting = Message("t-05", "2027-01", Some("order-2"), Level::Ask);
    let waiting_later = Message("t-05", "2027-01", Some("order-2"), Level::Do);
    let own = Message("t-03", "2027-01", None, Level::Do);
    let stopped = Message("t-04", "2027-01", None, Level::Do);
    let steps = [
        Check(ask, 0),
        GateStep::Answer(ask, Answer::ExplainFirst, 10),
        GateStep::Answer(ask, Answer::SendIt, 20),
        Check(ask, 30),
        Check(order, 40),
        GateStep::Answer(order, Answer::DontSend, 50),
        Check(order, 60),
        Check(order_later, 70),
        Check(own, 80),
        Check(stopped, 90),
        Undo(stopped, 100),
        Undo(stopped, 105),
        Check(stopped, 110),
        Sweep(300),
        Sweep(1_000),
        Sweep(1_100),
        Check(ask, 1_200),
        Check(own, 1_300),
        Check(waiting, 1_400),
        Check(waiting_later, 1_500),
        Sweep(3_000),
    ];
    let because = "an open card is memory only; nothing was sent, and the next check asks again";
    check_restarts::<GateWorld>(
        &steps,
        &[
            Accepted {
                normally: "saw [the owner is asked] open [card t-01 2027-01]",
                after_restart: "saw [the owner is asked] open []",
                because,
            },
            Accepted {
                normally: "saw [the owner is asked] open [card t-02 2027-01]",
                after_restart: "saw [the owner is asked] open []",
                because,
            },
            Accepted {
                normally: "saw [the owner is asked] open [card t-05 2027-01]",
                after_restart: "saw [the owner is asked] open []",
                because,
            },
            Accepted {
                normally: "saw [] open [card t-05 2027-01]",
                after_restart: "saw [] open []",
                because,
            },
            Accepted {
                normally: "saw [Reeve asks before it sends the rent reminder to Room K01 because it may not send this one on its own. You decide.] open [card t-01 2027-01]",
                after_restart: "saw [Reeve asks before it sends the rent reminder to Room K01 because it may not send this one on its own. You decide.] open []",
                because,
            },
        ],
    );
    // The steps are worth comparing: two messages leave, once each, and nobody else hears.
    let mut w = GateWorld::new();
    let seen: Vec<_> = steps.iter().map(|s| w.step(s)).collect();
    assert_eq!(seen[14], ["t-01 gets 2027-01", "t-03 gets 2027-01"]);
    assert!(seen[13].is_empty() && seen[15].is_empty() && seen[20].is_empty());
}
