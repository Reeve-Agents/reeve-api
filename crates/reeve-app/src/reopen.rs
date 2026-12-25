//! A question whose answer never left opens again (T-CN-955). A customer who asked something is not
//! left without an answer because the business changed a fact, an automation or its mind.
//!
//! It opens again when the answer was on its way, or on a card, and ended because a fact in it
//! changed, its automation was stopped or replaced, or the owner took it back. It does not when the
//! customer wrote STOP or is off the list, when the owner closed the question, and when nobody
//! answered for a day.
//!
//! The first button then has the owner's words with what is so now. Pressing it is looking at them,
//! so the kept answer is right again too.

use crate::answers::{Class, Saved};
use crate::core::Core;
use crate::decide::{suggestions, with_label};
use crate::plan::Both;
use crate::state::No;
use reeve_control::outbox::{KeyParts, OutboxItem};
use reeve_control::owner_question::{question_id, QuestionError};
use reeve_receipts::Entry;
use reeve_verify::validator::{passes, Facts};
use std::collections::BTreeSet;

/// The run of an answer to a customer: this, and the id of the question.
pub(crate) const REPLY: &str = "reply-";

/// An answer that is about to end without leaving.
pub(crate) struct Reply {
    alias: String,
    question: String,
    /// The words it had, with the facts in them as they were. `None`: the owner does not want them
    /// any more.
    words: Option<Saved>,
}

impl Reply {
    pub(crate) fn question(&self) -> &str {
        &self.question
    }

    pub(crate) fn without_words(self) -> Reply {
        Reply {
            words: None,
            ..self
        }
    }
}

impl Core {
    /// What is needed to ask again about this message. `None`: it is not an answer. Called before a
    /// fact in it changes.
    pub(crate) fn reply_of(&self, to: &KeyParts, run_id: &str, text: &str) -> Option<Reply> {
        Some(Reply {
            alias: to.tenant_alias.clone(),
            question: run_id.strip_prefix(REPLY)?.to_string(),
            words: Some(Saved {
                id: String::new(),
                class: Class::Other,
                words: BTreeSet::new(),
                question: String::new(),
                asked_by: BTreeSet::new(),
                answer: text.to_string(),
                given: 0,
                says: self.state.answers.facts_in(text),
                look: None,
            }),
        })
    }

    pub(crate) fn reply_in(&self, item: &OutboxItem) -> Option<Reply> {
        let run = self.run_of_message(item)?;
        self.reply_of(&item.parts, &run, &item.text)
    }

    /// The line of the chat this question came from, also when nobody was asked about it.
    fn line_of(&self, question: &str) -> Option<usize> {
        let desk = self.day.questions.message_of(question);
        if let Some(n) = desk.and_then(|id| id.strip_prefix("chat-")?.parse().ok()) {
            return Some(n);
        }
        let lines = 0..self.chat.said().len();
        lines
            .rev()
            .find(|n| question_id(&format!("chat-{n}")) == question)
    }

    /// Opens the question of an answer that did not leave. False: there is nothing to ask, or nobody
    /// to answer any more.
    pub(crate) fn open_again(&mut self, reply: Reply, now: u64) -> Result<bool, No> {
        let Reply {
            alias,
            question,
            words,
        } = reply;
        let Some(line) = self.line_of(&question) else {
            return Ok(false);
        };
        if self.person(&alias).is_none() || self.has_stopped(&alias, now) {
            return Ok(false);
        }
        let text = self.chat.said()[line].text.clone();
        let facts = self.reply_facts(self.person(&alias).map(|p| p.amount));
        let usual = suggestions(&text, self.language());
        // What is in the owner's answers is read from there. Other words of theirs are kept with the
        // question for as long as it is open.
        let own = words.filter(|own| {
            self.same_question(&text).is_none()
                && !usual.contains(&own.answer)
                && self.words_now(own, &facts).is_some()
        });
        let offers = self.two_answers(own.as_ref(), &text, &facts);
        let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
        let opened = self.day.questions.open_again(
            ledger,
            &self.scanner,
            Some(now),
            &format!("chat-{line}"),
            &text,
            [&offers[0], &offers[1]],
            &facts,
        );
        match opened {
            Ok(()) => {}
            // It is open, or the owner closed it.
            Err(QuestionError::AlreadyAsked | QuestionError::NotWaiting) => return Ok(false),
            Err(e) => return Err(No::stopped_by(&e)),
        }
        // The next answer to it is another one, also for the count.
        let run = format!("{REPLY}{question}");
        for trust in self.state.answers.trust.values_mut() {
            trust.runs.retain(|r| r.id != run);
        }
        self.state.answers.reopened.insert(question, own);
        let name = self.name_of(&alias);
        self.tell(
            now,
            Both {
                en: format!("The question of {name} is open again: the answer did not leave"),
                id: format!("Pertanyaan {name} terbuka lagi: jawabannya tidak jadi terkirim"),
            },
        );
        Ok(true)
    }

    pub(crate) fn times_reopened(&self, question: &str) -> usize {
        let of_it = |e: &&Entry| {
            let text = |k: &str| e.fields().get(k).and_then(|v| v.as_str());
            text("conversation_id") == Some(question) && text("action") == Some("question_reopened")
        };
        self.receipts_known().iter().filter(of_it).count()
    }

    /// These words with what is so now, when they may go to somebody with these facts.
    pub(crate) fn words_now(&self, a: &Saved, facts: &Facts) -> Option<String> {
        let now = if self.outdated(a) {
            self.state.answers.rewritten(a)?
        } else {
            a.answer.clone()
        };
        passes(&with_label(&now, self.language()), facts).then_some(now)
    }
}
