//! T-AG-941: keep answers up to date (F-AG-06, SEQ-AG-06).
//! Auditor check: change a price used in three answers and cancel the update.

use reeve_control::common_answer::{answer_question, Answered, Held, Shop};
use reeve_control::memory_facts::{FactSource, MemoryFacts, ReceiptBook};
use reeve_control::reply_routing::{ReplyPolicy, ReplyStanding, Route, Topic};
use reeve_control::role::Role;
use reeve_control::saved_answers::{
    AnswerBook, AnswerRefusal, NewAnswer, UpdateChoice, UpdateQuestion,
};
use reeve_receipts::{verify, Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::validator::Facts;
use reeve_verify::Lang;

const NOW: u64 = 1_800_000_000;
const OLD_FACT: &str = "The room is Rp900.000 per month.";
const NEW_FACT: &str = "The room is Rp1.000.000 per month.";
const WORDS: [&str; 3] = ["price", "cost", "rate"];

struct Rig {
    ledger: Ledger<MemoryStore>,
    scanner: PiiScanner,
    memory: MemoryFacts,
    answers: AnswerBook,
}

/// One price fact used in three saved answers.
fn rig() -> Rig {
    let mut r = Rig {
        ledger: Ledger::open(MemoryStore::default()).unwrap(),
        scanner: PiiScanner::new(["Ani Contoh"]),
        memory: MemoryFacts::new(),
        answers: AnswerBook::new(),
    };
    let mut book = ReceiptBook {
        ledger: &mut r.ledger,
        scanner: &r.scanner,
        now: Some(NOW),
    };
    let fact = r
        .memory
        .add(&mut book, Role::Owner, OLD_FACT, FactSource::Owner)
        .unwrap();
    for (word, text) in WORDS.iter().zip([
        "The room is Rp900.000 per month.",
        "It costs Rp 900.000 each month.",
        "Our rate: Rp900000 a month.",
    ]) {
        r.answers
            .add(
                &mut book,
                Role::Owner,
                &r.memory,
                NewAnswer {
                    topic: Topic::Price,
                    lang: Lang::English,
                    must: &[word],
                    must_not: &[],
                    text,
                    uses: &[&fact],
                },
            )
            .unwrap();
    }
    r
}

impl Rig {
    fn change_price(&mut self, sentence: &str) -> Option<UpdateQuestion> {
        let mut book = ReceiptBook {
            ledger: &mut self.ledger,
            scanner: &self.scanner,
            now: Some(NOW),
        };
        self.memory
            .edit(&mut book, Role::Owner, "fact-1", sentence)
            .unwrap();
        self.answers.update_question(&self.memory, "fact-1")
    }

    fn decide(
        &mut self,
        by: Role,
        choice: UpdateChoice,
    ) -> Result<reeve_control::saved_answers::Decided, AnswerRefusal> {
        let mut book = ReceiptBook {
            ledger: &mut self.ledger,
            scanner: &self.scanner,
            now: Some(NOW),
        };
        self.answers
            .decide(&mut book, by, &self.memory, "fact-1", choice)
    }

    fn ask(&mut self, word: &str, price: i64) -> Answered {
        let mut book = ReceiptBook {
            ledger: &mut self.ledger,
            scanner: &self.scanner,
            now: Some(NOW),
        };
        let record = Facts {
            prices: vec![price],
            ..Facts::default()
        };
        let shop = Shop {
            memory: &self.memory,
            answers: &self.answers,
            record: &record,
        };
        answer_question(
            &mut book,
            shop,
            ReplyPolicy::DEFAULT,
            &ReplyStanding::none(),
            &format!("What is the {word} of the room?"),
            false,
        )
        .unwrap()
    }
}

fn texts(book: &AnswerBook) -> Vec<String> {
    book.list().iter().map(|a| a.text.clone()).collect()
}

#[test]
fn a_cancelled_update_changes_nothing_and_sends_nothing_old() {
    let mut r = rig();
    let before = texts(&r.answers);
    let question = r.change_price(NEW_FACT).unwrap();
    assert_eq!(question.answers.len(), 3);
    assert_eq!(
        question.question(Lang::English),
        "Update the old answers to the new price?"
    );
    assert!(question.question(Lang::Indonesian).ends_with('?'));
    let choices = question.choices(Lang::English);
    assert_eq!(choices.len(), 3);
    assert_eq!(choices.iter().filter(|(_, c)| c.recommended).count(), 1);

    let done = r.decide(Role::Owner, UpdateChoice::KeepHeld).unwrap();
    assert_eq!(done.held.len(), 3);
    assert!(done.replaced.is_empty() && done.retired.is_empty());
    assert_eq!(texts(&r.answers), before, "never changed silently");
    // Not one of them answers a customer, with the old or the new price on record.
    for word in WORDS {
        for price in [900_000, 1_000_000] {
            let got = r.ask(word, price);
            assert!(
                matches!(
                    got,
                    Answered::AskOwner {
                        why: Held::Outdated,
                        ..
                    }
                ),
                "{got:?}"
            );
        }
    }
    // The question stays open until the owner settles it.
    assert_eq!(
        r.answers
            .update_question(&r.memory, "fact-1")
            .map(|q| q.answers.len()),
        Some(3)
    );
}

#[test]
fn an_approved_update_rewrites_all_three_prices() {
    let mut r = rig();
    r.change_price(NEW_FACT).unwrap();
    assert_eq!(
        r.decide(Role::Staff, UpdateChoice::Replace),
        Err(AnswerRefusal::NotAllowed)
    );
    let done = r.decide(Role::Owner, UpdateChoice::Replace).unwrap();
    assert_eq!(done.replaced.len(), 3);
    assert_eq!(
        texts(&r.answers),
        [
            "The room is Rp1.000.000 per month.",
            "It costs Rp 1.000.000 each month.",
            "Our rate: Rp1000000 a month.",
        ]
    );
    assert_eq!(r.answers.update_question(&r.memory, "fact-1"), None);
    for word in WORDS {
        let got = r.ask(word, 1_000_000);
        let Answered::Draft {
            route: Route::Draft { answer, .. },
            ..
        } = got
        else {
            panic!("{got:?}")
        };
        assert!(answer.contains("1.000.000") || answer.contains("1000000"));
    }
    assert!(verify(&r.ledger.store().entries().unwrap()).is_ok());
}

#[test]
fn retired_answers_stay_out_of_use() {
    let mut r = rig();
    r.change_price(NEW_FACT).unwrap();
    let done = r.decide(Role::Owner, UpdateChoice::Retire).unwrap();
    assert_eq!(done.retired.len(), 3);
    assert!(r.answers.list().iter().all(|a| a.retired));
    assert!(matches!(
        r.ask("price", 1_000_000),
        Answered::AskOwner { .. }
    ));
}

#[test]
fn a_change_beyond_the_price_is_never_rewritten_by_code() {
    let mut r = rig();
    let question = r.change_price("The room is Rp1.000.000 per week.").unwrap();
    assert!(question.answers.iter().all(|a| a.new_text.is_none()));
    assert_eq!(question.choices(Lang::Indonesian).len(), 2);
    let done = r.decide(Role::Owner, UpdateChoice::Replace).unwrap();
    assert_eq!(done.held.len(), 3);
    let mut book = ReceiptBook {
        ledger: &mut r.ledger,
        scanner: &r.scanner,
        now: Some(NOW),
    };
    r.answers
        .rewrite(
            &mut book,
            Role::Owner,
            &r.memory,
            "answer-1",
            "The room is Rp1.000.000 per week.",
        )
        .unwrap();
    assert!(!r.answers.get("answer-1").unwrap().outdated(&r.memory));
    assert!(r.answers.get("answer-2").unwrap().outdated(&r.memory));
}

#[test]
fn a_deleted_fact_outdates_its_answers() {
    let mut r = rig();
    let mut book = ReceiptBook {
        ledger: &mut r.ledger,
        scanner: &r.scanner,
        now: Some(NOW),
    };
    r.memory.delete(&mut book, Role::Owner, "fact-1").unwrap();
    let question = r.answers.update_question(&r.memory, "fact-1").unwrap();
    assert_eq!(question.answers.len(), 3);
    assert!(question.answers.iter().all(|a| a.new_text.is_none()));
}
