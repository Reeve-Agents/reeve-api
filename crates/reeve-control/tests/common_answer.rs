//! T-DP-949: answer a common question (F-DP-04, F-AG-06, SEQ-DP-04, BR-012, BR-025).
//! Auditor check: plant a wrong price in memory and a date in the past.

use reeve_api::requests::wib_timestamp;
use reeve_control::autonomy::{record_run, RunOutcome, MESSAGE_CLEAN_RUNS};
use reeve_control::common_answer::{
    answer_card, answer_question, ask_owner, ask_to_send, stage_answer, Answered, Held, Question,
    SendError, Shop,
};
use reeve_control::limits::ActionClass;
use reeve_control::memory_facts::{FactSource, HeldWhy, MemoryFacts, ReceiptBook};
use reeve_control::outbox::{IdempotencyKey, KeyParts, Outbox, OutboxError, Queued};
use reeve_control::outbox_gate::{Answer, Answered as CardAnswer, AskDesk, DeskError, Submitted};
use reeve_control::reply_routing::{
    OwnerReason, Release, ReplyPolicy, ReplyStageError, ReplyStanding, Route, Topic,
};
use reeve_control::role::Role;
use reeve_control::saved_answers::{AnswerBook, NewAnswer};
use reeve_receipts::{Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::ledger_bridge::{append_audit, append_decision, AuditResult, DecisionRecord};
use reeve_verify::validator::{Facts, AI_LABEL_EN};
use reeve_verify::{Lang, OwnerDecision};

/// 2027-01-15 in WIB.
const NOW: u64 = 1_800_000_000;
const PRICE: i64 = 900_000;
const WF: &str = "replies";
const VERSION: &str = "0000000000000000000000000000000000000000000000000000000000000001";

struct Rig {
    ledger: Ledger<MemoryStore>,
    scanner: PiiScanner,
    memory: MemoryFacts,
    answers: AnswerBook,
    record: Facts,
}

fn rig() -> Rig {
    Rig {
        ledger: Ledger::open(MemoryStore::default()).unwrap(),
        scanner: PiiScanner::new(["Ani Contoh"]),
        memory: MemoryFacts::new(),
        answers: AnswerBook::new(),
        record: Facts {
            prices: vec![PRICE],
            ..Facts::default()
        },
    }
}

impl Rig {
    /// One owner fact and one saved answer that states it.
    fn save(&mut self, topic: Topic, word: &str, fact: &str, text: &str) -> String {
        let mut book = ReceiptBook {
            ledger: &mut self.ledger,
            scanner: &self.scanner,
            now: Some(NOW),
        };
        let fact = self
            .memory
            .add(&mut book, Role::Owner, fact, FactSource::Owner)
            .unwrap();
        self.answers
            .add(
                &mut book,
                Role::Owner,
                &self.memory,
                NewAnswer {
                    topic,
                    lang: Lang::English,
                    must: &[word],
                    must_not: &[],
                    text,
                    uses: &[&fact],
                },
            )
            .unwrap()
    }

    /// An approved version with enough clean message runs to reply alone.
    fn earn_trust(&mut self) {
        let l = &mut self.ledger;
        append_audit(
            l,
            &self.scanner,
            &AuditResult {
                at: "2026-12-01T09:01:00.000Z",
                run_id: "audit-1",
                version_hash: VERSION,
                passed: true,
                score: 100,
                counts: Some((1, 1)),
                suite_version: Some("suite-v1"),
            },
        )
        .unwrap();
        append_decision(
            l,
            &self.scanner,
            &DecisionRecord {
                at: "2026-12-01T09:02:00.000Z",
                rulebook_id: WF,
                version_hash: VERSION,
                credential_id: "cred-fake-1",
                decision: OwnerDecision::Approved,
            },
        )
        .unwrap();
        for i in 0..MESSAGE_CLEAN_RUNS {
            record_run(
                l,
                &self.scanner,
                Some(1_795_000_000 + u64::from(i)),
                "suite-v1",
                WF,
                VERSION,
                &format!("run-{i}"),
                ActionClass::OutboundMessage,
                RunOutcome::Clean,
            )
            .unwrap();
        }
    }

    fn standing(&self) -> ReplyStanding {
        ReplyStanding::from_ledger(&self.ledger.store().entries().unwrap(), VERSION)
    }

    fn ask(&mut self, question: &str) -> Answered {
        let standing = self.standing();
        let mut book = ReceiptBook {
            ledger: &mut self.ledger,
            scanner: &self.scanner,
            now: Some(NOW),
        };
        let shop = Shop {
            memory: &self.memory,
            answers: &self.answers,
            record: &self.record,
        };
        answer_question(
            &mut book,
            shop,
            ReplyPolicy::DEFAULT,
            &standing,
            question,
            false,
        )
        .unwrap()
    }

    fn stage(&mut self, outbox: &mut Outbox, answered: &Answered) -> Result<(), SendError> {
        self.stage_for(outbox, answered, "event-1", NOW).map(|_| ())
    }

    fn stage_for(
        &mut self,
        outbox: &mut Outbox,
        answered: &Answered,
        event_id: &str,
        now: u64,
    ) -> Result<Queued, SendError> {
        self.stage_beside(&AskDesk::new(), outbox, answered, event_id, now)
    }

    /// [`Rig::stage_for`] with the owner's open cards in view.
    fn stage_beside(
        &mut self,
        desk: &AskDesk,
        outbox: &mut Outbox,
        answered: &Answered,
        event_id: &str,
        now: u64,
    ) -> Result<Queued, SendError> {
        let shop = Shop {
            memory: &self.memory,
            answers: &self.answers,
            record: &self.record,
        };
        stage_answer(
            desk,
            outbox,
            &mut self.ledger,
            &self.scanner,
            Some(now),
            shop,
            ReplyPolicy::DEFAULT,
            answered,
            question(event_id),
            &format!("run-{event_id}"),
            parts(now),
        )
    }

    fn card_for(
        &mut self,
        desk: &mut AskDesk,
        outbox: &mut Outbox,
        answered: &Answered,
        event_id: &str,
        now: u64,
    ) -> Result<Submitted, SendError> {
        let shop = Shop {
            memory: &self.memory,
            answers: &self.answers,
            record: &self.record,
        };
        ask_to_send(
            desk,
            outbox,
            &mut self.ledger,
            &self.scanner,
            Some(now),
            shop,
            answered,
            question(event_id),
            &format!("run-{event_id}"),
            parts(now),
        )
    }
}

fn question(event_id: &str) -> Question<'_> {
    Question {
        source: "test-chat",
        event_id,
    }
}

/// One customer, keyed by the day the reply is queued.
fn parts(now: u64) -> KeyParts {
    KeyParts {
        workflow_id: WF.to_string(),
        version_hash: VERSION.to_string(),
        tenant_alias: "K03".to_string(),
        action_class: ActionClass::OutboundMessage,
        due_slot: wib_timestamp(now as i64)[..10].to_string(),
    }
}

fn why(a: &Answered) -> &Held {
    match a {
        Answered::AskOwner { why, .. } => why,
        other => panic!("expected the owner to be asked, got {other:?}"),
    }
}

fn release(a: &Answered) -> Release {
    match a {
        Answered::Draft {
            route: Route::Draft { release, .. },
            ..
        } => *release,
        other => panic!("expected a draft, got {other:?}"),
    }
}

#[test]
fn a_wrong_price_in_memory_holds_the_reply() {
    let mut r = rig();
    r.save(
        Topic::Price,
        "price",
        "The room is Rp800.000 per month.",
        "Hello. The room is Rp800.000 per month.",
    );
    let got = r.ask("What is the price of the room?");
    let Held::Checks(found) = why(&got) else {
        panic!("{got:?}")
    };
    assert!(found.contains(&HeldWhy::DisagreesWithRecord), "{found:?}");
    assert!(found.contains(&HeldWhy::Rule("R10")), "{found:?}");
    let Answered::AskOwner { suggested, .. } = &got else {
        unreachable!()
    };
    assert!(!suggested.contains("800"), "{suggested}");
    let mut outbox = Outbox::new();
    assert!(matches!(
        r.stage(&mut outbox, &got),
        Err(SendError::NotReady)
    ));
    assert!(outbox.items().is_empty());
}

#[test]
fn a_date_in_the_past_holds_the_reply() {
    for (said, day) in [
        ("The discount desk is open until 2026-12-31.", "2026-12-31"),
        ("The discount desk is open until 31/12/2026.", "2026-12-31"),
        (
            "The discount desk is open until 31 December 2026.",
            "2026-12-31",
        ),
        (
            "The discount desk is open until December 31, 2026.",
            "2026-12-31",
        ),
        (
            "The discount desk is open until December 2026.",
            "2026-12-31",
        ),
    ] {
        let mut r = rig();
        r.earn_trust();
        r.save(Topic::Schedule, "open", said, said);
        let got = r.ask("Are you open on the weekend?");
        assert_eq!(why(&got), &Held::PastDate(vec![day.to_string()]), "{said}");
    }
    // A date with no year cannot be checked, so it is not guessed.
    let mut r = rig();
    r.save(
        Topic::Schedule,
        "open",
        "We are open until 31 January.",
        "We are open until 31 January.",
    );
    assert_eq!(why(&r.ask("Are you open?")), &Held::UnreadableDate);
    // Today and later are fine, and so is "24/7".
    for said in [
        "We are open until 2027-01-15.",
        "We are open until 30 June 2027.",
        "We are open 24/7, you may visit.",
    ] {
        let mut r = rig();
        r.save(Topic::Schedule, "open", said, said);
        release(&r.ask("Are you open?"));
    }
}

#[test]
fn a_checked_reply_waits_out_the_undo_window() {
    let mut r = rig();
    r.earn_trust();
    r.save(
        Topic::Schedule,
        "open",
        "We are open every day from morning to night.",
        "Yes, we are open every day from morning to night.",
    );
    let got = r.ask("Are you open on the weekend?");
    assert_eq!(release(&got), Release::MayGoOut);
    let mut outbox = Outbox::new();
    r.stage(&mut outbox, &got).unwrap();
    let item = &outbox.items()[0];
    assert!(item.text.ends_with(AI_LABEL_EN), "{}", item.text);
    assert_eq!(item.due_at, NOW + 600);
    assert!(outbox.due(NOW + 599).is_empty());
}

#[test]
fn price_replies_and_new_versions_wait_for_the_owner() {
    let mut r = rig();
    r.earn_trust();
    r.save(
        Topic::Price,
        "price",
        "The room is Rp900.000 per month.",
        "The room is Rp900.000 per month.",
    );
    let got = r.ask("What is the price of the room?");
    assert_eq!(release(&got), Release::OwnerApproves);
    let mut outbox = Outbox::new();
    assert!(matches!(
        r.stage(&mut outbox, &got),
        Err(SendError::Stage(_))
    ));
    assert!(outbox.items().is_empty());
}

#[test]
fn a_fact_changed_after_the_draft_stops_the_send() {
    let mut r = rig();
    r.earn_trust();
    r.save(
        Topic::Schedule,
        "open",
        "We are open every day.",
        "Yes, we are open every day.",
    );
    let got = r.ask("Are you open on the weekend?");
    let mut book = ReceiptBook {
        ledger: &mut r.ledger,
        scanner: &r.scanner,
        now: Some(NOW),
    };
    r.memory
        .edit(&mut book, Role::Owner, "fact-1", "We are closed on Sunday.")
        .unwrap();
    let mut outbox = Outbox::new();
    assert!(matches!(
        r.stage(&mut outbox, &got),
        Err(SendError::ChangedSinceDraft(Held::Outdated))
    ));
    assert!(outbox.items().is_empty());
    assert_eq!(why(&r.ask("Are you open?")), &Held::Outdated);
}

#[test]
fn the_screen_and_an_empty_memory_ask_the_owner() {
    let mut r = rig();
    assert_eq!(
        why(&r.ask("What is the price of the room?")),
        &Held::Screen(OwnerReason::NoMatch)
    );
    r.save(
        Topic::Price,
        "price",
        "The room is Rp900.000 per month.",
        "The room is Rp900.000 per month.",
    );
    assert_eq!(
        why(&r.ask("I want a refund of the price")),
        &Held::Screen(OwnerReason::Refund)
    );
    assert_eq!(
        why(&r.ask("Combien coute la chambre?")),
        &Held::Screen(OwnerReason::OtherLanguage)
    );
    for lang in [Lang::English, Lang::Indonesian] {
        let (question, choices) = ask_owner(lang);
        assert!(question.ends_with('?'));
        assert_eq!(choices.iter().filter(|c| c.recommended).count(), 1);
    }
    // Receipts hold codes and hashes, never the question or the reply.
    let entries = format!("{:?}", r.ledger.store().entries().unwrap());
    assert!(!entries.contains("refund of the price"));
    assert!(!entries.contains("per month"));
}

fn trusted_with_two_answers() -> (Rig, Answered, Answered) {
    let mut r = rig();
    r.earn_trust();
    r.save(
        Topic::Schedule,
        "open",
        "We are open every day.",
        "Yes, we are open every day.",
    );
    r.save(
        Topic::Schedule,
        "parking",
        "Parking is behind the building.",
        "Parking is behind the building.",
    );
    let open = r.ask("Are you open on the weekend?");
    let parking = r.ask("Is there parking?");
    (r, open, parking)
}

#[test]
fn two_questions_from_one_customer_on_one_day_each_get_a_reply() {
    let (mut r, open, parking) = trusted_with_two_answers();
    let mut outbox = Outbox::new();
    let first = r.stage_for(&mut outbox, &open, "event-1", NOW).unwrap();
    let second = r.stage_for(&mut outbox, &parking, "event-2", NOW).unwrap();
    // The same words asked again are a new question too: the text is not the key.
    let third = r.stage_for(&mut outbox, &open, "event-3", NOW).unwrap();
    for queued in [&first, &second, &third] {
        assert!(matches!(queued, Queued::New(_)), "{queued:?}");
    }
    assert_eq!(outbox.items().len(), 3);
    assert!(outbox.audit().is_empty());
}

#[test]
fn one_question_delivered_twice_gets_one_reply_also_after_a_restart() {
    let (mut r, open, _) = trusted_with_two_answers();
    let mut outbox = Outbox::new();
    let first = r.stage_for(&mut outbox, &open, "event-1", NOW).unwrap();
    let again = r.stage_for(&mut outbox, &open, "event-1", NOW).unwrap();
    assert_eq!(again, Queued::Duplicate(first.key().clone()));
    assert_eq!(outbox.items().len(), 1);
    // A restart empties the outbox, and the next day changes the day slot.
    for later in [NOW, NOW + 86_400] {
        let mut restarted = Outbox::new();
        let again = r
            .stage_for(&mut restarted, &open, "event-1", later)
            .unwrap();
        assert_eq!(again, Queued::Duplicate(first.key().clone()));
        assert!(restarted.items().is_empty());
    }
}

#[test]
fn a_price_reply_asks_the_owner_once_for_each_question() {
    let mut r = rig();
    r.earn_trust();
    r.save(
        Topic::Price,
        "price",
        "The room is Rp900.000 per month.",
        "The room is Rp900.000 per month.",
    );
    let got = r.ask("What is the price of the room?");
    let mut desk = AskDesk::new();
    let mut outbox = Outbox::new();
    let Submitted::Asked(first) = r
        .card_for(&mut desk, &mut outbox, &got, "event-1", NOW)
        .unwrap()
    else {
        panic!("the owner is asked")
    };
    assert_eq!(
        r.card_for(&mut desk, &mut outbox, &got, "event-1", NOW)
            .unwrap(),
        Submitted::AlreadyAsked(first.clone())
    );
    assert!(matches!(
        r.card_for(&mut desk, &mut outbox, &got, "event-2", NOW),
        Ok(Submitted::Asked(_))
    ));
    assert_eq!(desk.pending().len(), 2);
    assert!(outbox.items().is_empty());

    // The owner says yes: that reply is queued, and the same question never gets a second card.
    let answered = desk
        .answer(
            &mut outbox,
            &mut r.ledger,
            &r.scanner,
            Some(NOW),
            &first,
            Answer::SendIt,
        )
        .unwrap();
    assert!(matches!(answered, CardAnswer::Staged(Queued::New(_))));
    let mut desk = AskDesk::new();
    let mut restarted = Outbox::new();
    assert_eq!(
        r.card_for(&mut desk, &mut restarted, &got, "event-1", NOW + 86_400)
            .unwrap(),
        Submitted::Countdown(Queued::Duplicate(first))
    );
    assert!(desk.pending().is_empty());
}

#[test]
fn a_question_without_a_source_id_is_not_queued() {
    let (mut r, open, _) = trusted_with_two_answers();
    let mut outbox = Outbox::new();
    assert!(matches!(
        r.stage_for(&mut outbox, &open, "  ", NOW),
        Err(SendError::NoQuestionId)
    ));
    assert!(outbox.items().is_empty());
}

/// A saved answer that has not earned auto-send, with its card open on the desk.
fn waiting_card() -> (Rig, AskDesk, Outbox, IdempotencyKey) {
    let mut r = rig();
    r.save(
        Topic::Schedule,
        "open",
        "We are open every day from morning to night.",
        "Yes, we are open every day from morning to night.",
    );
    let got = r.ask(WEEKEND);
    let mut desk = AskDesk::new();
    let mut outbox = Outbox::new();
    let Submitted::Asked(key) = r
        .card_for(&mut desk, &mut outbox, &got, "event-1", NOW)
        .unwrap()
    else {
        panic!("the owner is asked")
    };
    (r, desk, outbox, key)
}

const WEEKEND: &str = "Are you open on the weekend?";

fn dont_send(
    r: &mut Rig,
    desk: &mut AskDesk,
    outbox: &mut Outbox,
    key: &IdempotencyKey,
) -> Result<CardAnswer, DeskError> {
    desk.answer(
        outbox,
        &mut r.ledger,
        &r.scanner,
        Some(NOW),
        key,
        Answer::DontSend,
    )
}

fn declined_to_stage(result: &Result<Queued, SendError>) -> bool {
    matches!(
        result,
        Err(SendError::Stage(ReplyStageError::Outbox(
            OutboxError::Declined
        )))
    )
}

#[test]
fn a_declined_reply_is_not_asked_again_or_sent_even_after_a_restart() {
    let (mut r, mut desk, mut outbox, key) = waiting_card();
    dont_send(&mut r, &mut desk, &mut outbox, &key).unwrap();
    // The same question delivered again, before and after a restart.
    for _ in 0..2 {
        let got = r.ask(WEEKEND);
        assert!(matches!(
            r.card_for(&mut desk, &mut outbox, &got, "event-1", NOW),
            Err(SendError::Ask(OutboxError::Declined))
        ));
        desk = AskDesk::new();
        outbox = Outbox::new();
    }
    r.earn_trust();
    let got = r.ask(WEEKEND);
    let staged = r.stage_for(&mut outbox, &got, "event-1", NOW + 86_400);
    assert!(declined_to_stage(&staged), "{staged:?}");
    assert!(desk.pending().is_empty());
    assert!(outbox.items().is_empty());
    // Another question is not held back.
    assert!(matches!(
        r.stage_for(&mut outbox, &got, "event-2", NOW),
        Ok(Queued::New(_))
    ));
}

#[test]
fn an_open_card_holds_the_reply_back_until_the_owner_answers() {
    let (mut r, mut desk, mut outbox, key) = waiting_card();
    r.earn_trust();
    let got = r.ask(WEEKEND);
    assert!(matches!(
        r.stage_beside(&desk, &mut outbox, &got, "event-1", NOW),
        Err(SendError::CardOpen)
    ));
    assert!(outbox.items().is_empty());

    assert!(matches!(
        dont_send(&mut r, &mut desk, &mut outbox, &key),
        Ok(CardAnswer::NotSent)
    ));
    let staged = r.stage_beside(&desk, &mut outbox, &got, "event-1", NOW);
    assert!(declined_to_stage(&staged), "{staged:?}");
    assert!(outbox.items().is_empty());
}

#[test]
fn a_no_that_cannot_be_written_down_keeps_the_card_open() {
    let (mut r, mut desk, mut outbox, key) = waiting_card();
    r.earn_trust();
    let got = r.ask(WEEKEND);
    r.ledger.store_mut().fail_writes = true;
    assert!(matches!(
        dont_send(&mut r, &mut desk, &mut outbox, &key),
        Err(DeskError::Outbox(OutboxError::Receipt(_)))
    ));
    assert_eq!(desk.pending().len(), 1);
    assert!(r
        .stage_beside(&desk, &mut outbox, &got, "event-1", NOW)
        .is_err());
    assert!(outbox.items().is_empty());

    r.ledger.store_mut().fail_writes = false;
    r.ledger.resume().unwrap();
    assert!(matches!(
        dont_send(&mut r, &mut desk, &mut outbox, &key),
        Ok(CardAnswer::NotSent)
    ));
    assert!(desk.pending().is_empty());
}

/// Audit 2026-12-22: a price under another topic went out alone, because the rule read the topic
/// only. A price always asks the owner (D-60), however it is written.
#[test]
fn a_price_under_another_topic_still_asks_the_owner() {
    for price in [
        "Rp900.000",
        "Rp 900 ribu",
        "900rb",
        "900 ribu",
        "900k",
        "IDR 900,000",
        "IDR900000",
        "900.000",
        "900000 rupiah",
        "900 thousand",
        "$60",
        "60 USD",
        "USD60",
    ] {
        let mut r = rig();
        r.earn_trust();
        let said = format!("Parking is {price} per month.");
        r.save(Topic::Facilities, "parking", &said, &said);
        match r.ask("Is there parking?") {
            Answered::AskOwner { .. } => {}
            got => assert_eq!(release(&got), Release::OwnerApproves, "{said}"),
        }
    }
    // Numbers that are no price still go out.
    for said in [
        "Parking is for 20 bikes.",
        "Parking is open 24/7.",
        "Parking is free until 30 June 2027.",
        "Parking is at 12 Example Street, 100 m from the gate.",
        "Parking opens at 08.00.",
    ] {
        let mut r = rig();
        r.earn_trust();
        r.save(Topic::Facilities, "parking", said, said);
        assert_eq!(
            release(&r.ask("Is there parking?")),
            Release::MayGoOut,
            "{said}"
        );
    }
}

/// Audit 2026-12-22: these ways to write a past day were read as a later day or not at all.
#[test]
fn a_past_date_is_held_however_it_is_written() {
    for said in [
        "We are open until the 1st of January 2027.",
        "We are open 1-5 January 2027.",
        "We are open 1 - 5 January 2027.",
        "We are open from 1 to 5 January 2027.",
        "We are open until 20/12/26.",
        "We are open until 20-12-26.",
        "We are open until 20-Dec-2026.",
        "We are open until 20 Dec '26.",
        "We are open until 12/2026.",
        "We are open until 20 Agt 2026.",
        "We are open until 20 Ags 2026.",
        "We are open until 20 Nop 2026.",
        "We are open until 20 Peb 2026.",
        "We are open until 20Dec2026.",
        "We are open until 2026/12/20.",
        "We are open until 20 December 2026.",
    ] {
        let mut r = rig();
        r.earn_trust();
        r.save(Topic::Schedule, "open", said, said);
        let got = r.ask("Are you open?");
        assert!(
            matches!(
                &got,
                Answered::AskOwner {
                    why: Held::PastDate(_) | Held::UnreadableDate,
                    ..
                }
            ),
            "{said}: {got:?}"
        );
    }
}

/// Audit 2026-12-22: a card waits up to a day, so the owner may press "Send it" on an old text.
fn send_it(
    r: &mut Rig,
    desk: &mut AskDesk,
    outbox: &mut Outbox,
    key: &IdempotencyKey,
    now: u64,
) -> Result<CardAnswer, SendError> {
    let shop = Shop {
        memory: &r.memory,
        answers: &r.answers,
        record: &r.record,
    };
    answer_card(
        desk,
        outbox,
        &mut r.ledger,
        &r.scanner,
        Some(now),
        shop,
        key,
        Answer::SendIt,
    )
}

#[test]
fn a_fact_changed_while_the_card_waits_stops_send_it() {
    let (mut r, mut desk, mut outbox, key) = waiting_card();
    let mut book = ReceiptBook {
        ledger: &mut r.ledger,
        scanner: &r.scanner,
        now: Some(NOW),
    };
    r.memory
        .edit(&mut book, Role::Owner, "fact-1", "We are closed on Sunday.")
        .unwrap();
    let got = send_it(&mut r, &mut desk, &mut outbox, &key, NOW + 60);
    assert!(
        matches!(got, Err(SendError::ChangedSinceDraft(Held::Outdated))),
        "{got:?}"
    );
    assert!(outbox.items().is_empty());
    assert!(desk.is_open(&key));
    // The owner can still close it, and it stays closed.
    dont_send(&mut r, &mut desk, &mut outbox, &key).unwrap();
    assert!(!desk.is_open(&key));
}

#[test]
fn a_price_changed_or_a_day_passed_while_the_card_waits_stops_send_it() {
    let card = |fact: &str, topic, word: &str| {
        let mut r = rig();
        r.save(topic, word, fact, fact);
        let got = r.ask(&format!("What is the {word} of the room?"));
        let (mut desk, mut outbox) = (AskDesk::new(), Outbox::new());
        let Submitted::Asked(key) = r
            .card_for(&mut desk, &mut outbox, &got, "event-1", NOW)
            .unwrap()
        else {
            panic!("the owner is asked")
        };
        (r, desk, outbox, key)
    };
    let (mut r, mut desk, mut outbox, key) =
        card("The room is Rp900.000 per month.", Topic::Price, "price");
    r.record.prices = vec![950_000];
    let got = send_it(&mut r, &mut desk, &mut outbox, &key, NOW + 60);
    assert!(
        matches!(got, Err(SendError::ChangedSinceDraft(Held::Checks(_)))),
        "{got:?}"
    );
    assert!(outbox.items().is_empty());
    // An unchanged price is sent as before.
    r.record.prices = vec![PRICE];
    let sent = send_it(&mut r, &mut desk, &mut outbox, &key, NOW + 60);
    assert!(matches!(sent, Ok(CardAnswer::Staged(_))), "{sent:?}");

    let (mut r, mut desk, mut outbox, key) =
        card("The offer ends 15 January 2027.", Topic::Schedule, "offer");
    let got = send_it(&mut r, &mut desk, &mut outbox, &key, NOW + 86_400);
    assert!(
        matches!(got, Err(SendError::ChangedSinceDraft(Held::PastDate(_)))),
        "{got:?}"
    );
    assert!(outbox.items().is_empty());
}

#[test]
fn an_unanswered_card_lost_in_a_restart_never_becomes_an_auto_reply() {
    let (mut r, _lost_desk, _lost_outbox, _) = waiting_card();
    let mut desk = AskDesk::new();
    let mut outbox = Outbox::new();
    r.earn_trust();
    let got = r.ask(WEEKEND);
    let staged = r.stage_for(&mut outbox, &got, "event-1", NOW + 86_400);
    assert!(
        matches!(
            staged,
            Err(SendError::Stage(ReplyStageError::Outbox(
                OutboxError::NeedsApproval
            )))
        ),
        "{staged:?}"
    );
    assert!(outbox.items().is_empty());

    // The owner is asked again, and their yes stages it as usual.
    let Submitted::Asked(key) = r
        .card_for(&mut desk, &mut outbox, &got, "event-1", NOW + 86_400)
        .unwrap()
    else {
        panic!("the owner is asked again")
    };
    let sent = desk.answer(
        &mut outbox,
        &mut r.ledger,
        &r.scanner,
        Some(NOW + 86_400),
        &key,
        Answer::SendIt,
    );
    assert!(matches!(sent, Ok(CardAnswer::Staged(_))));
    assert_eq!(outbox.items().len(), 1);
}
