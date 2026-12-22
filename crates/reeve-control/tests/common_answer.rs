//! T-DP-949: answer a common question (F-DP-04, F-AG-06, SEQ-DP-04, BR-012, BR-025).
//! Auditor check: plant a wrong price in memory and a date in the past.

use reeve_control::autonomy::{record_run, RunOutcome, MESSAGE_CLEAN_RUNS};
use reeve_control::common_answer::{
    answer_question, ask_owner, stage_answer, Answered, Held, SendError, Shop,
};
use reeve_control::limits::ActionClass;
use reeve_control::memory_facts::{FactSource, HeldWhy, MemoryFacts, ReceiptBook};
use reeve_control::outbox::{KeyParts, Outbox};
use reeve_control::reply_routing::{
    OwnerReason, Release, ReplyPolicy, ReplyStanding, Route, Topic,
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
        let shop = Shop {
            memory: &self.memory,
            answers: &self.answers,
            record: &self.record,
        };
        let parts = KeyParts {
            workflow_id: WF.to_string(),
            version_hash: VERSION.to_string(),
            tenant_alias: "K03".to_string(),
            action_class: ActionClass::OutboundMessage,
            due_slot: "2027-01-15".to_string(),
        };
        stage_answer(
            outbox,
            &mut self.ledger,
            &self.scanner,
            Some(NOW),
            shop,
            ReplyPolicy::DEFAULT,
            answered,
            "run-reply",
            parts,
        )
        .map(|_| ())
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
