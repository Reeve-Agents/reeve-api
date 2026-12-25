//! T-DP-950 (BP-4.1.2, F-DP-04, F-AG-03, F-CT-07, SEQ-DP-04, BR-031): pass an unusual question to
//! a person.
//!
//! 1. **Tell the customer.** [`QuestionDesk::ask`] takes a route that went to the owner
//!    ([`Route::ToOwner`]) and returns one short holding reply that says a person will answer
//!    within 24 hours and carries the AI label. Nothing is sent here; the reply goes through the
//!    outbox and the Validator like any other message.
//! 2. **Ask the owner or staff.** The same call returns the card: the question, the customer's last
//!    few history lines and two suggested answers (each checked by the Validator). The question
//!    stays open for 24 hours ([`DEADLINE_SECS`], the same as every owner hold, F-CT-07). After
//!    that it is declined, a receipt says so, and a late answer is refused with a plain reason.
//!    The owner, a manager or staff may answer; a viewer may not. An own answer is checked by the
//!    Validator and gets the AI label if it lacks one.
//! 3. **Remember this answer for next time?** After an answer the desk offers to save it. Only the
//!    owner or a manager may say yes, and only to the offer they saw: the yes carries the proof
//!    of that offer, and the saved fact is built from what the desk stored, never from what the
//!    caller sends now. No yes, a no, a stale offer, an unknown question and a declined question
//!    all leave the business memory as it was.
//!
//! Receipts carry short codes and hashes only: no question text, answer, name or contact.
//! Pending questions live in memory only (BL-004, one process); after a restart the caller asks
//! again for each question that has no answer receipt. Library only: no network, no clock of its
//! own (time comes in as Unix seconds), no model calls.

use crate::approval_hold::DEADLINE_SECS;
use crate::autonomy::class_code;
use crate::limits::ActionClass;
use crate::reply_routing::{words, BusinessMemory, Fact, Route, Topic};
use crate::role::Role;
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{
    append_checked, canonical_json, sha256_hex, short_id, Body, DecisionBody, GuardError, Ledger,
    PiiScanner, Store,
};
use reeve_verify::validator::{passes, Facts, AI_LABELS};
use reeve_verify::Lang;
use serde::{Deserialize, Serialize};
use serde_json::json;

/// The agent name on receipts.
pub const AGENT: &str = "owner_question";
/// The workspace name on receipts.
pub const WORKSPACE: &str = "questions";
/// History lines shown on the card, newest last.
pub const MAX_HISTORY: usize = 5;
/// Longest history line and question shown (characters).
pub const MAX_SHOWN: usize = 300;
/// Most keywords a saved fact asks for.
pub const MAX_KEYWORDS: usize = 2;

/// The words of the third step.
pub fn remember_prompt(lang: Lang) -> &'static str {
    match lang {
        Lang::English => "Remember this answer for next time?",
        Lang::Indonesian => "Ingat jawaban ini untuk lain kali?",
    }
}

/// The one holding reply to the customer. It names the time and carries the AI label.
pub fn holding_with_time(lang: Lang) -> String {
    match lang {
        Lang::English => "Thank you for your message. A person will reply within 24 hours. Made with AI assistance.",
        Lang::Indonesian => "Terima kasih atas pesan Anda. Seseorang akan membalas dalam 24 jam. Dibuat dengan bantuan AI.",
    }
    .to_string()
}

/// What the owner or staff sees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub id: String,
    pub question: String,
    pub history: Vec<String>,
    /// Exactly two suggested answers.
    pub suggestions: [String; 2],
    /// Unix seconds. At this time the question is declined.
    pub deadline: u64,
}

/// What [`QuestionDesk::ask`] returns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    /// For the customer, through the outbox.
    pub holding: String,
    pub card: Card,
}

/// The owner's pick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    First,
    Second,
    Own(String),
}

/// The offer to save an answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offer {
    /// Not saved: the words are always asked for again, see [`remember_prompt`].
    #[serde(skip)]
    pub prompt: &'static str,
    /// The words a future question must contain.
    pub keywords: Vec<String>,
    pub answer: String,
    /// Hand this back with a yes. It changes if anything above changes.
    pub proof: String,
}

/// What [`QuestionDesk::answer`] returns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answered {
    /// The reply for the customer, through the outbox.
    pub reply: String,
    /// `None` when the question has no usable keyword.
    pub offer: Option<Offer>,
}

/// The owner's answer to "Remember this answer for next time?".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Consent {
    Yes { proof: String, topic: Topic },
    No,
}

/// Why a step was refused. Nothing was sent; only a refusal receipt may have been written.
#[derive(Debug)]
pub enum QuestionError {
    /// The route has a draft, so this is not an unusual question.
    NotUnusual,
    /// A suggestion is empty, the same as the other, or fails the Validator.
    BadSuggestion,
    /// The answer text is empty or fails the Validator.
    BadAnswer,
    /// This message already has a question.
    AlreadyAsked,
    /// No open question has this id.
    NotWaiting,
    /// 24 hours passed. The question was declined and nothing was sent.
    Expired,
    /// Already answered.
    AlreadyAnswered,
    /// This role may not do this.
    WrongRole,
    /// The offer is not the one the owner saw, or there is none.
    NotConfirmed,
    ClockUnavailable,
    Receipt(GuardError),
}

impl QuestionError {
    /// The plain words for the owner. No ids, hashes or field names.
    pub fn owner_message(&self, lang: Lang) -> &'static str {
        match (self, lang) {
            (QuestionError::Expired, Lang::English) => "This question was declined after 24 hours without an answer. Nothing was sent. Ask Reeve to raise it again if you still want to answer.",
            (QuestionError::Expired, Lang::Indonesian) => "Pertanyaan ini ditolak setelah 24 jam tanpa jawaban. Tidak ada yang dikirim. Minta Reeve mengangkatnya lagi jika Anda masih ingin menjawab.",
            (QuestionError::WrongRole, Lang::English) => "This role may not do this. Nothing changed.",
            (QuestionError::WrongRole, Lang::Indonesian) => "Peran ini tidak boleh melakukan ini. Tidak ada yang berubah.",
            (QuestionError::NotConfirmed, Lang::English) => "Reeve did not save this because the owner did not confirm it. Nothing changed.",
            (QuestionError::NotConfirmed, Lang::Indonesian) => "Reeve tidak menyimpan ini karena pemilik belum mengonfirmasi. Tidak ada yang berubah.",
            (QuestionError::AlreadyAnswered, Lang::English) => "This question was already answered. Reeve kept the first answer.",
            (QuestionError::AlreadyAnswered, Lang::Indonesian) => "Pertanyaan ini sudah dijawab. Reeve memakai jawaban pertama.",
            (QuestionError::BadAnswer | QuestionError::BadSuggestion, Lang::English) => "That text does not pass Reeve's check. Please change it. Nothing was sent.",
            (QuestionError::BadAnswer | QuestionError::BadSuggestion, Lang::Indonesian) => "Teks itu tidak lolos pemeriksaan Reeve. Mohon ubah. Tidak ada yang dikirim.",
            (_, Lang::English) => "This question is not open, so Reeve did nothing. Nothing was sent.",
            (_, Lang::Indonesian) => "Pertanyaan ini tidak terbuka, jadi Reeve tidak melakukan apa pun. Tidak ada yang dikirim.",
        }
    }
}

impl std::fmt::Display for QuestionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            QuestionError::Receipt(e) => write!(f, "{e}"),
            other => write!(f, "{other:?}"),
        }
    }
}

impl std::error::Error for QuestionError {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum State {
    Open,
    Answered { offer: Option<Offer> },
    Settled,
    Declined,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Pending {
    id: String,
    message_id: String,
    question: String,
    keywords: Vec<String>,
    suggestions: [String; 2],
    deadline: u64,
    state: State,
}

/// The unusual questions waiting for a person. In memory; [`crate::saved_work`] writes them down.
#[derive(Debug, Default)]
pub struct QuestionDesk {
    items: Vec<Pending>,
}

const STOP: &[&str] = &[
    "the", "and", "you", "your", "what", "when", "where", "which", "this", "that", "with", "have",
    "does", "there", "please", "hello", "thanks", "apa", "apakah", "yang", "dan", "ada", "bisa",
    "untuk", "dengan", "tolong", "halo", "terima", "kasih", "saya", "kami", "anda",
];

/// The longest significant words of the question, at most [`MAX_KEYWORDS`], in the order they
/// were written. Long words tend to be the subject ("rabbit"), short ones tend to be filler.
fn keywords_of(question: &str) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for w in words(question) {
        if w.chars().count() >= 4 && !STOP.contains(&w.as_str()) && !all.contains(&w) {
            all.push(w);
        }
    }
    let mut by_len: Vec<(usize, usize)> = all
        .iter()
        .enumerate()
        .map(|(i, w)| (w.chars().count(), i))
        .collect();
    by_len.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut keep: Vec<usize> = by_len.iter().take(MAX_KEYWORDS).map(|(_, i)| *i).collect();
    keep.sort_unstable();
    keep.into_iter().map(|i| all[i].clone()).collect()
}

/// The id of the question about one message.
pub fn question_id(message_id: &str) -> String {
    short_id(&sha256_hex(message_id.as_bytes()), 16)
}

fn two_that_fit(two: [&str; 2], facts: &Facts) -> Result<[String; 2], QuestionError> {
    let [a, b] = two.map(str::trim);
    if a.is_empty() || b.is_empty() || a == b || !passes(a, facts) || !passes(b, facts) {
        return Err(QuestionError::BadSuggestion);
    }
    Ok([a.to_string(), b.to_string()])
}

fn shown(s: &str) -> String {
    s.chars().take(MAX_SHOWN).collect()
}

fn labelled(text: &str, lang: Lang) -> String {
    let t = text.trim();
    let lower = t.to_lowercase();
    if AI_LABELS.iter().any(|l| lower.contains(&l.to_lowercase())) {
        return t.to_string();
    }
    match lang {
        Lang::English => format!("{t} Made with AI assistance."),
        Lang::Indonesian => format!("{t} Dibuat dengan bantuan AI."),
    }
}

fn proof_of(id: &str, keywords: &[String], answer: &str) -> String {
    sha256_hex(
        canonical_json(&json!({"q": id, "keywords": keywords, "answer": answer}))
            .unwrap_or_default()
            .as_bytes(),
    )
}

fn note<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: u64,
    id: &str,
    action: &str,
) -> Result<(), QuestionError> {
    let trace = sha256_hex(
        canonical_json(&json!({"question": id, "action": action}))
            .unwrap_or_default()
            .as_bytes(),
    );
    let body = Body::Decision(DecisionBody {
        at: wib_timestamp(now as i64),
        workspace: WORKSPACE.to_string(),
        run_id: id.to_string(),
        agent: AGENT.to_string(),
        conversation_id: id.to_string(),
        trace_hash: trace,
        action: Some(action.to_string()),
        action_class: Some(class_code(ActionClass::OutboundMessage).to_string()),
        subject: None,
    });
    append_checked(ledger, scanner, &body)
        .map(|_| ())
        .map_err(QuestionError::Receipt)
}

impl QuestionDesk {
    /// For writing down and reading back ([`crate::saved_work`]).
    pub(crate) fn items(&self) -> &[Pending] {
        &self.items
    }

    pub(crate) fn from_items(items: Vec<Pending>) -> QuestionDesk {
        QuestionDesk { items }
    }

    pub fn new() -> QuestionDesk {
        QuestionDesk::default()
    }

    /// Changes the words of every question that did not come from these messages, where `edit`
    /// gives other words. Only for the erase of one customer (T-PL-969).
    pub fn edit_other_questions(
        &mut self,
        mine: &std::collections::BTreeSet<String>,
        edit: &dyn Fn(&str) -> String,
    ) {
        for p in self
            .items
            .iter_mut()
            .filter(|p| !mine.contains(&p.message_id))
        {
            p.question = edit(&p.question);
            // A word that was made from the words that changed is not a keyword any more.
            p.keywords.retain(|k| edit(k) == *k);
        }
    }

    /// Erases the questions that came from these messages, with their words, open or not. Only
    /// for the erase of one customer (T-PL-969): the receipts of what was asked stay.
    pub fn forget_messages(&mut self, messages: &std::collections::BTreeSet<String>) {
        self.items.retain(|p| !messages.contains(&p.message_id));
    }

    /// Ids of the questions waiting for an answer.
    pub fn open_ids(&self) -> Vec<&str> {
        self.items
            .iter()
            .filter(|p| p.state == State::Open)
            .map(|p| p.id.as_str())
            .collect()
    }

    /// Open one question. `suggestions` are the two answers Reeve proposes; `history` is the
    /// customer's past lines, oldest first. `facts` is what the Validator checks against.
    #[allow(clippy::too_many_arguments)]
    pub fn ask<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        message_id: &str,
        question: &str,
        history: &[&str],
        route: &Route,
        suggestions: [&str; 2],
        facts: &Facts,
        lang: Lang,
    ) -> Result<Asked, QuestionError> {
        let now = now.ok_or(QuestionError::ClockUnavailable)?;
        if !matches!(route, Route::ToOwner { .. }) {
            return Err(QuestionError::NotUnusual);
        }
        let id = question_id(message_id);
        if message_id.trim().is_empty() || self.items.iter().any(|p| p.id == id) {
            return Err(QuestionError::AlreadyAsked);
        }
        let suggestions = two_that_fit(suggestions, facts)?;
        let holding = holding_with_time(lang);
        if !passes(&holding, facts) {
            return Err(QuestionError::BadSuggestion);
        }
        note(ledger, scanner, now, &id, "question_asked")?;
        let deadline = now + DEADLINE_SECS;
        let card = Card {
            id: id.clone(),
            question: shown(question),
            history: history
                .iter()
                .rev()
                .take(MAX_HISTORY)
                .rev()
                .map(|h| shown(h))
                .collect(),
            suggestions,
            deadline,
        };
        self.items.push(Pending {
            id,
            message_id: message_id.to_string(),
            question: question.to_string(),
            keywords: keywords_of(question),
            suggestions: card.suggestions.clone(),
            deadline,
            state: State::Open,
        });
        Ok(Asked { holding, card })
    }

    /// Opens a question again whose answer never left, or one that got an answer without a question
    /// to the owner. It waits 24 hours, as if it came in now. One that a person closed, or that nobody
    /// answered in time, stays closed.
    #[allow(clippy::too_many_arguments)]
    pub fn open_again<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        message_id: &str,
        question: &str,
        suggestions: [&str; 2],
        facts: &Facts,
    ) -> Result<(), QuestionError> {
        let now = now.ok_or(QuestionError::ClockUnavailable)?;
        if message_id.trim().is_empty() {
            return Err(QuestionError::NotWaiting);
        }
        let suggestions = two_that_fit(suggestions, facts)?;
        let id = question_id(message_id);
        let known = self.items.iter().position(|p| p.id == id);
        match known.map(|n| &self.items[n].state) {
            None | Some(State::Answered { .. }) => {}
            Some(State::Open) => return Err(QuestionError::AlreadyAsked),
            Some(State::Settled | State::Declined) => return Err(QuestionError::NotWaiting),
        }
        note(ledger, scanner, now, &id, "question_reopened")?;
        let open = Pending {
            id,
            message_id: message_id.to_string(),
            question: question.to_string(),
            keywords: keywords_of(question),
            suggestions,
            deadline: now + DEADLINE_SECS,
            state: State::Open,
        };
        match known {
            Some(n) => self.items[n] = open,
            None => self.items.push(open),
        }
        Ok(())
    }

    /// Every open question waits this many seconds longer: Reeve was not running, and only the time
    /// in which it runs counts as the 24 hours. A question that is closed does not change.
    pub fn give_time(&mut self, secs: u64) {
        for p in self.items.iter_mut().filter(|p| p.state == State::Open) {
            p.deadline = p.deadline.saturating_add(secs);
        }
    }

    /// Decline every open question whose 24 hours have passed. Returns how many.
    pub fn sweep<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
    ) -> Result<usize, QuestionError> {
        let now = now.ok_or(QuestionError::ClockUnavailable)?;
        let mut n = 0;
        for p in self.items.iter_mut() {
            if p.state == State::Open && now >= p.deadline {
                note(ledger, scanner, now, &p.id, "question_declined_24h")?;
                p.state = State::Declined;
                n += 1;
            }
        }
        Ok(n)
    }

    fn find(&mut self, id: &str) -> Option<&mut Pending> {
        self.items.iter_mut().find(|p| p.id == id)
    }

    /// A person answers. The reply is returned for the outbox; nothing is sent here.
    #[allow(clippy::too_many_arguments)]
    pub fn answer<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        id: &str,
        role: Role,
        choice: Choice,
        facts: &Facts,
        lang: Lang,
    ) -> Result<Answered, QuestionError> {
        let now = now.ok_or(QuestionError::ClockUnavailable)?;
        if matches!(role, Role::Viewer) {
            return Err(QuestionError::WrongRole);
        }
        self.sweep(ledger, scanner, Some(now))?;
        let p = self.find(id).ok_or(QuestionError::NotWaiting)?;
        match p.state {
            State::Declined => return Err(QuestionError::Expired),
            State::Open => {}
            _ => return Err(QuestionError::AlreadyAnswered),
        }
        let (reply, code) = match choice {
            Choice::First => (p.suggestions[0].clone(), "question_answered_first"),
            Choice::Second => (p.suggestions[1].clone(), "question_answered_second"),
            Choice::Own(text) => {
                if text.trim().is_empty() {
                    return Err(QuestionError::BadAnswer);
                }
                let t = labelled(&text, lang);
                if !passes(&t, facts) {
                    return Err(QuestionError::BadAnswer);
                }
                (t, "question_answered_own")
            }
        };
        let offer = (!p.keywords.is_empty()).then(|| Offer {
            prompt: remember_prompt(lang),
            keywords: p.keywords.clone(),
            answer: reply.clone(),
            proof: proof_of(&p.id, &p.keywords, &reply),
        });
        let pid = p.id.clone();
        p.state = State::Answered {
            offer: offer.clone(),
        };
        note(ledger, scanner, now, &pid, code)?;
        Ok(Answered {
            reply,
            offer: offer.map(|o| Offer {
                prompt: remember_prompt(Lang::English),
                ..o
            }),
        })
    }

    /// The owner's answer to the offer. Returns the business memory with the new fact, or the
    /// same memory when the owner said no.
    #[allow(clippy::too_many_arguments)]
    pub fn remember<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        id: &str,
        role: Role,
        consent: Consent,
        memory: &BusinessMemory,
    ) -> Result<BusinessMemory, QuestionError> {
        let now = now.ok_or(QuestionError::ClockUnavailable)?;
        if !role.may_decide() {
            return Err(QuestionError::WrongRole);
        }
        let p = self.find(id).ok_or(QuestionError::NotWaiting)?;
        let offer = match &p.state {
            State::Answered { offer: Some(o) } => o.clone(),
            _ => return Err(QuestionError::NotConfirmed),
        };
        let pid = p.id.clone();
        match consent {
            Consent::No => {
                p.state = State::Settled;
                note(ledger, scanner, now, &pid, "fact_not_saved_owner_said_no")?;
                Ok(memory.clone())
            }
            Consent::Yes { proof, topic } => {
                if proof != offer.proof {
                    note(ledger, scanner, now, &pid, "fact_not_saved_not_confirmed")?;
                    return Err(QuestionError::NotConfirmed);
                }
                let must: Vec<&str> = offer.keywords.iter().map(String::as_str).collect();
                let fact = Fact::new(&format!("learned:{pid}"), topic, &must, &[], &offer.answer);
                p.state = State::Settled;
                note(ledger, scanner, now, &pid, "fact_saved")?;
                Ok(memory.with_fact(fact))
            }
        }
    }

    /// A person looked at the question and wants no answer to go out. It is closed for good, with
    /// a receipt.
    pub fn no_answer<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        id: &str,
        role: Role,
    ) -> Result<(), QuestionError> {
        let now = now.ok_or(QuestionError::ClockUnavailable)?;
        if matches!(role, Role::Viewer) {
            return Err(QuestionError::WrongRole);
        }
        self.sweep(ledger, scanner, Some(now))?;
        let p = self.find(id).ok_or(QuestionError::NotWaiting)?;
        match p.state {
            State::Declined => return Err(QuestionError::Expired),
            State::Open => {}
            _ => return Err(QuestionError::AlreadyAnswered),
        }
        note(ledger, scanner, now, id, "question_closed_no_answer")?;
        p.state = State::Settled;
        Ok(())
    }

    /// The two answers proposed for a question, and when it is declined without one.
    pub fn offer_of(&self, id: &str) -> Option<(&[String; 2], u64)> {
        let p = self.items.iter().find(|p| p.id == id)?;
        Some((&p.suggestions, p.deadline))
    }

    /// The message id of an open or settled question, for the caller's own bookkeeping.
    pub fn message_of(&self, id: &str) -> Option<&str> {
        self.items
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.message_id.as_str())
    }

    /// The customer's question as it was received, for the card.
    pub fn question_of(&self, id: &str) -> Option<&str> {
        self.items
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.question.as_str())
    }
}
