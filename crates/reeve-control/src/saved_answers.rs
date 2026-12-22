//! Saved answers, and what happens to them when a fact changes (T-AG-941, F-AG-06, SEQ-AG-06).
//!
//! A saved answer is a reply the owner approved, tied to the facts it states. It keeps the wording
//! of each fact as it was when the answer was saved, so an answer whose fact was changed or deleted
//! is outdated by comparison, however the change was made. An outdated answer is never used to
//! reply. The owner decides: update it, retire it, or leave it held.
//!
//! Library only: no network, no clock, no model calls.

use reeve_receipts::Store;
use reeve_verify::validator::rupiah_in;
use reeve_verify::Lang;
use serde_json::json;

use crate::memory_facts::{MemoryFacts, ReceiptBook, WORKSPACE};
use crate::p2_defs::Choice;
use crate::reply_routing::{words, Topic};
use crate::role::Role;

/// Longest saved answer, in characters.
pub const MAX_ANSWER_CHARS: usize = 500;

/// A fact as it read when the answer was saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FactRef {
    pub id: String,
    pub sentence: String,
}

/// One reply the owner approved for a kind of question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedAnswer {
    pub id: String,
    pub topic: Topic,
    pub lang: Lang,
    /// Words the question has to hold, all of them.
    pub must: Vec<String>,
    /// Words that mark a different question.
    pub must_not: Vec<String>,
    pub text: String,
    pub uses: Vec<FactRef>,
    pub retired: bool,
}

impl SavedAnswer {
    /// True when a fact it states no longer reads the same, or is gone.
    pub fn outdated(&self, memory: &MemoryFacts) -> bool {
        self.uses.iter().any(|used| changed(used, memory))
    }

    pub fn fact_ids(&self) -> Vec<&str> {
        self.uses.iter().map(|u| u.id.as_str()).collect()
    }
}

fn sentence_of<'a>(memory: &'a MemoryFacts, id: &str) -> Option<&'a str> {
    memory
        .list()
        .iter()
        .find(|f| f.id == id)
        .map(|f| f.sentence.as_str())
}

fn changed(used: &FactRef, memory: &MemoryFacts) -> bool {
    sentence_of(memory, &used.id) != Some(used.sentence.as_str())
}

/// What the owner gives to save an answer.
#[derive(Debug, Clone, Copy)]
pub struct NewAnswer<'a> {
    pub topic: Topic,
    pub lang: Lang,
    pub must: &'a [&'a str],
    pub must_not: &'a [&'a str],
    pub text: &'a str,
    /// Ids of the confirmed facts the text states.
    pub uses: &'a [&'a str],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnswerRefusal {
    NotAllowed,
    /// Empty, too long, or no word to match a question on.
    BadText,
    PersonalData,
    NoFact,
    UnconfirmedFact,
    NotFound,
    NoReceipt,
}

/// One answer a changed fact touches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Affected {
    pub answer_id: String,
    pub old_text: String,
    /// The same answer with the new price. `None` when plain code cannot write it safely: the fact
    /// changed in more than its price, it was deleted, or another fact in the answer has that price.
    pub new_text: Option<String>,
}

/// The one question for the owner after a fact changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateQuestion {
    pub fact_id: String,
    pub answers: Vec<Affected>,
}

impl UpdateQuestion {
    fn can_update(&self) -> bool {
        self.answers.iter().any(|a| a.new_text.is_some())
    }

    pub fn question(&self, lang: Lang) -> &'static str {
        match (self.can_update(), lang) {
            (true, Lang::English) => "Update the old answers to the new price?",
            (true, Lang::Indonesian) => "Perbarui jawaban lama ke harga baru?",
            (false, Lang::English) => "A fact changed. What should happen to the old answers?",
            (false, Lang::Indonesian) => {
                "Sebuah fakta berubah. Bagaimana dengan jawaban yang lama?"
            }
        }
    }

    /// The options, the recommended one first. Each pairs with the [`UpdateChoice`] it stands for.
    pub fn choices(&self, lang: Lang) -> Vec<(UpdateChoice, Choice)> {
        let en = lang == Lang::English;
        let choice = |c: UpdateChoice, en_label: &str, id_label: &str, recommended: bool| {
            let label = if en { en_label } else { id_label }.to_string();
            (c, Choice { label, recommended })
        };
        let retire = choice(UpdateChoice::Retire, "Retire them", "Hapus jawaban", false);
        if self.can_update() {
            vec![
                choice(UpdateChoice::Replace, "Update them", "Perbarui", true),
                retire,
                choice(UpdateChoice::KeepHeld, "Not now", "Nanti saja", false),
            ]
        } else {
            vec![
                choice(
                    UpdateChoice::KeepHeld,
                    "I will rewrite them",
                    "Saya tulis ulang",
                    true,
                ),
                retire,
            ]
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateChoice {
    Replace,
    Retire,
    /// Cancel the update. The answers stay as written and stay held.
    KeepHeld,
}

/// What a decision did, by answer id.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Decided {
    pub replaced: Vec<String>,
    pub retired: Vec<String>,
    /// Left as written and still not used to reply.
    pub held: Vec<String>,
}

/// The saved answers of one business. It starts empty (KEP-17).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AnswerBook {
    answers: Vec<SavedAnswer>,
    issued: u64,
}

impl AnswerBook {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn list(&self) -> &[SavedAnswer] {
        &self.answers
    }

    pub fn get(&self, id: &str) -> Option<&SavedAnswer> {
        self.answers.iter().find(|a| a.id == id)
    }

    fn position(&self, id: &str) -> Result<usize, AnswerRefusal> {
        self.answers
            .iter()
            .position(|a| a.id == id && !a.retired)
            .ok_or(AnswerRefusal::NotFound)
    }

    pub fn add<S: Store>(
        &mut self,
        book: &mut ReceiptBook<'_, S>,
        by: Role,
        memory: &MemoryFacts,
        new: NewAnswer<'_>,
    ) -> Result<String, AnswerRefusal> {
        if !by.may_decide() {
            return Err(AnswerRefusal::NotAllowed);
        }
        let text = check_text(new.text, book)?;
        let tidy = |list: &[&str]| -> Vec<String> {
            list.iter()
                .map(|w| words(w).join(" "))
                .filter(|w| !w.is_empty())
                .collect()
        };
        let must = tidy(new.must);
        if must.is_empty() {
            return Err(AnswerRefusal::BadText);
        }
        let mut uses = Vec::new();
        for id in new.uses {
            let fact = memory
                .list()
                .iter()
                .find(|f| f.id == *id)
                .ok_or(AnswerRefusal::NoFact)?;
            if !fact.confirmed {
                return Err(AnswerRefusal::UnconfirmedFact);
            }
            uses.push(FactRef {
                id: fact.id.clone(),
                sentence: fact.sentence.clone(),
            });
        }
        let id = format!("answer-{}", self.issued + 1);
        write(book, "answer_saved", &id, &text)?;
        self.issued += 1;
        self.answers.push(SavedAnswer {
            id: id.clone(),
            topic: new.topic,
            lang: new.lang,
            must,
            must_not: tidy(new.must_not),
            text,
            uses,
            retired: false,
        });
        Ok(id)
    }

    /// The saved answers a changed or deleted fact touches, with the question for the owner.
    /// `None` when every answer that states this fact still matches it.
    pub fn update_question(&self, memory: &MemoryFacts, fact_id: &str) -> Option<UpdateQuestion> {
        let now = sentence_of(memory, fact_id);
        let answers: Vec<Affected> = self
            .answers
            .iter()
            .filter(|a| !a.retired)
            .filter_map(|a| {
                let used = a
                    .uses
                    .iter()
                    .find(|u| u.id == fact_id && changed(u, memory))?;
                Some(Affected {
                    answer_id: a.id.clone(),
                    old_text: a.text.clone(),
                    new_text: now
                        .filter(|_| !shares_price(a, used))
                        .and_then(|new| reprice(&a.text, &used.sentence, new)),
                })
            })
            .collect();
        (!answers.is_empty()).then(|| UpdateQuestion {
            fact_id: fact_id.to_string(),
            answers,
        })
    }

    /// Carry out the owner's answer to [`Self::update_question`].
    pub fn decide<S: Store>(
        &mut self,
        book: &mut ReceiptBook<'_, S>,
        by: Role,
        memory: &MemoryFacts,
        fact_id: &str,
        choice: UpdateChoice,
    ) -> Result<Decided, AnswerRefusal> {
        if !by.may_decide() {
            return Err(AnswerRefusal::NotAllowed);
        }
        let question = self
            .update_question(memory, fact_id)
            .ok_or(AnswerRefusal::NotFound)?;
        let mut done = Decided::default();
        for affected in question.answers {
            let at = self.position(&affected.answer_id)?;
            let id = affected.answer_id;
            match (choice, affected.new_text) {
                (UpdateChoice::Replace, Some(text)) => {
                    write(book, "answer_replaced", &id, &text)?;
                    let answer = &mut self.answers[at];
                    answer.text = text;
                    let current = sentence_of(memory, fact_id).unwrap_or_default();
                    for used in answer.uses.iter_mut().filter(|u| u.id == fact_id) {
                        used.sentence = current.to_string();
                    }
                    done.replaced.push(id);
                }
                (UpdateChoice::Retire, _) => {
                    write(book, "answer_retired", &id, &affected.old_text)?;
                    self.answers[at].retired = true;
                    done.retired.push(id);
                }
                _ => {
                    write(book, "answer_held", &id, &affected.old_text)?;
                    done.held.push(id);
                }
            }
        }
        Ok(done)
    }

    /// The owner writes the answer again. Its facts are read again as they are now.
    pub fn rewrite<S: Store>(
        &mut self,
        book: &mut ReceiptBook<'_, S>,
        by: Role,
        memory: &MemoryFacts,
        id: &str,
        text: &str,
    ) -> Result<(), AnswerRefusal> {
        if !by.may_decide() {
            return Err(AnswerRefusal::NotAllowed);
        }
        let at = self.position(id)?;
        let text = check_text(text, book)?;
        let mut uses = Vec::new();
        for used in &self.answers[at].uses {
            // A deleted fact is no longer stated by the new wording.
            if let Some(fact) = memory.list().iter().find(|f| f.id == used.id) {
                if !fact.confirmed {
                    return Err(AnswerRefusal::UnconfirmedFact);
                }
                uses.push(FactRef {
                    id: fact.id.clone(),
                    sentence: fact.sentence.clone(),
                });
            }
        }
        write(book, "answer_rewritten", id, &text)?;
        self.answers[at].text = text;
        self.answers[at].uses = uses;
        Ok(())
    }
}

fn check_text<S: Store>(text: &str, book: &ReceiptBook<'_, S>) -> Result<String, AnswerRefusal> {
    let text = text.trim();
    if text.is_empty()
        || text.chars().count() > MAX_ANSWER_CHARS
        || text.chars().any(char::is_control)
    {
        return Err(AnswerRefusal::BadText);
    }
    if !book.scanner.scan_str(text).is_empty() {
        return Err(AnswerRefusal::PersonalData);
    }
    Ok(text.to_string())
}

fn write<S: Store>(
    book: &mut ReceiptBook<'_, S>,
    code: &str,
    answer_id: &str,
    text: &str,
) -> Result<(), AnswerRefusal> {
    book.write(WORKSPACE, code, &json!({"id": answer_id, "text": text}))
        .map_err(|_| AnswerRefusal::NoReceipt)
}

/// `Rp900.000` and the other plain ways to write one amount, paired with the same way of writing
/// the other.
fn forms(from: i64, to: i64) -> [(String, String); 4] {
    let dotted = |n: i64| {
        let s = n.to_string();
        let mut out = String::new();
        for (i, c) in s.chars().enumerate() {
            if i > 0 && (s.len() - i).is_multiple_of(3) {
                out.push('.');
            }
            out.push(c);
        }
        out
    };
    [
        (format!("Rp{}", dotted(from)), format!("Rp{}", dotted(to))),
        (format!("Rp {}", dotted(from)), format!("Rp {}", dotted(to))),
        (format!("Rp{from}"), format!("Rp{to}")),
        (format!("Rp {from}"), format!("Rp {to}")),
    ]
}

/// Replace one whole amount. A match that runs on into more digits is another amount.
fn swap(text: &str, from: i64, to: i64) -> String {
    let mut out = text.to_string();
    for (old, new) in forms(from, to) {
        let mut done = String::new();
        let mut rest = out.as_str();
        while let Some(at) = rest.find(&old) {
            let after = &rest[at + old.len()..];
            let mut next = after.chars();
            let runs_on = match next.next() {
                Some(c) if c.is_ascii_digit() => true,
                Some('.') | Some(',') => next.next().is_some_and(|c| c.is_ascii_digit()),
                _ => false,
            };
            done.push_str(&rest[..at]);
            done.push_str(if runs_on { &old } else { &new });
            rest = after;
        }
        done.push_str(rest);
        out = done;
    }
    out
}

/// True when another fact the answer states names the same amount, so code cannot tell which of the
/// two a price in the text belongs to.
fn shares_price(answer: &SavedAnswer, used: &FactRef) -> bool {
    let amounts = rupiah_in(&used.sentence);
    answer
        .uses
        .iter()
        .filter(|other| other.id != used.id)
        .any(|other| {
            rupiah_in(&other.sentence)
                .iter()
                .any(|n| amounts.contains(n))
        })
}

/// The answer with the new price, only when the fact changed in its price and in nothing else.
fn reprice(answer: &str, old_fact: &str, new_fact: &str) -> Option<String> {
    let (old, new) = (rupiah_in(old_fact), rupiah_in(new_fact));
    let ([old], [new]) = (old.as_slice(), new.as_slice()) else {
        return None;
    };
    let (old, new) = (*old as i64, *new as i64);
    if old == new || swap(old_fact, old, new) != new_fact {
        return None;
    }
    let text = swap(answer, old, new);
    let left = rupiah_in(&text);
    (text != answer && !left.iter().any(|n| *n as i64 == old)).then_some(text)
}
