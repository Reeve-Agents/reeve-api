//! Answer a common question (T-DP-949, F-DP-04, SEQ-DP-04, BR-012, BR-025).
//!
//! The safety screen runs first: refunds, complaints, angry tone and text that gives orders go to
//! the owner. Then the question is matched to one saved answer. Before the reply may move, plain
//! code checks it (BR-025): the Validator against the owner's price record, the facts it states,
//! and its dates against today. A reply that may go out by itself waits out the outbox undo window.
//! Every other drafted reply is put to the owner. Both are counted once per incoming question, so a
//! customer who asks two things on one day can get two replies.
//!
//! Library only: no network, no clock, no model calls.

use reeve_receipts::{sha256_hex, Ledger, PiiScanner, Store};
use reeve_verify::validator::{Facts, AI_LABEL, AI_LABEL_EN};
use reeve_verify::{Gate, GateError, Lang};
use serde_json::json;

use crate::first_enquiry::detect_language;
use crate::limits::{ActionClass, Level};
use crate::memory_facts::{HeldWhy, MemoryFacts, ReceiptBook, ReceiptError, WORKSPACE};
use crate::outbox::{IdempotencyKey, KeyParts, Outbox, OutboxError, Queued};
use crate::outbox_gate::{Answer, Answered as CardAnswer, AskDesk, DeskError, Submit, Submitted};
use crate::p2_defs::Choice;
use crate::reply_routing::{
    holding_reply, route_text, stage_auto_reply_once, BusinessMemory, Fact, OwnerReason,
    ReplyPolicy, ReplyStageError, ReplyStanding, Route,
};
use crate::saved_answers::{AnswerBook, SavedAnswer};
use reeve_api::requests::wib_timestamp;

/// Longest reply Reeve drafts, when the record sets no limit of its own.
pub const MAX_DRAFT: usize = 600;

/// What a reply is checked against.
#[derive(Debug, Clone, Copy)]
pub struct Shop<'a> {
    pub memory: &'a MemoryFacts,
    pub answers: &'a AnswerBook,
    /// The owner's price record and Validator settings.
    pub record: &'a Facts,
}

/// Which incoming question a reply answers: the source it came from and that source's event id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Question<'a> {
    pub source: &'a str,
    pub event_id: &'a str,
}

impl Question<'_> {
    /// An opaque id that is the same every time this question is delivered, also after a restart.
    /// It is never made from the text or a running number. `None` without a source and an id.
    pub fn reference(&self) -> Option<String> {
        let (source, id) = (self.source.trim(), self.event_id.trim());
        if source.is_empty() || id.is_empty() {
            return None;
        }
        let text = format!("{}:{source}{id}", source.len());
        Some(format!("q-{}", &sha256_hex(text.as_bytes())[..32]))
    }
}

/// Why a question goes to the owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Held {
    /// The screen or the match did not give one safe answer.
    Screen(OwnerReason),
    /// A fact the saved answer states was changed or deleted.
    Outdated,
    /// The Validator or the business memory refused the draft.
    Checks(Vec<HeldWhy>),
    /// The draft, or a fact it states, names a day before today.
    PastDate(Vec<String>),
    /// A date plain code cannot place, for example one with no year.
    UnreadableDate,
}

impl Held {
    fn code(&self) -> &'static str {
        match self {
            Held::Screen(reason) => reason.code(),
            Held::Outdated => "outdated_answer",
            Held::Checks(_) => "checks_failed",
            Held::PastDate(_) => "past_date",
            Held::UnreadableDate => "unreadable_date",
        }
    }
}

/// The outcome for one customer question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answered {
    /// The checked reply. Its release says whether the owner approves it first.
    Draft { answer_id: String, route: Route },
    /// Nothing is drafted to send. `suggested` promises nothing.
    AskOwner {
        why: Held,
        answer_id: Option<String>,
        suggested: String,
    },
}

/// The decision message for a held question: the question and its options, recommended first.
pub fn ask_owner(lang: Lang) -> (&'static str, [Choice; 2]) {
    let choice = |label: &str, recommended| Choice {
        label: label.to_string(),
        recommended,
    };
    match lang {
        Lang::English => (
            "Reply to this customer?",
            [
                choice("Send a short holding reply", true),
                choice("I will answer", false),
            ],
        ),
        Lang::Indonesian => (
            "Balas pelanggan ini?",
            [
                choice("Kirim balasan tunggu", true),
                choice("Saya jawab sendiri", false),
            ],
        ),
    }
}

/// Route one question and check the draft. Writes one receipt with a code, never the message.
pub fn answer_question<S: Store>(
    book: &mut ReceiptBook<'_, S>,
    shop: Shop<'_>,
    policy: ReplyPolicy,
    standing: &ReplyStanding,
    text: &str,
    order_flagged: bool,
) -> Result<Answered, ReceiptError> {
    let today = book.today()?;
    let answered = decide(shop, policy, standing, text, order_flagged, &today);
    let (code, about) = match &answered {
        Answered::Draft { answer_id, .. } => ("answer_drafted", json!({"answer": answer_id})),
        Answered::AskOwner { why, answer_id, .. } => (
            "answer_held",
            json!({"why": why.code(), "answer": answer_id}),
        ),
    };
    book.write(WORKSPACE, code, &about)?;
    Ok(answered)
}

fn decide(
    shop: Shop<'_>,
    policy: ReplyPolicy,
    standing: &ReplyStanding,
    text: &str,
    order_flagged: bool,
    today: &str,
) -> Answered {
    let detected = detect_language(text);
    let lang = detected.unwrap_or(Lang::English);
    let held = |why: Held, answer_id: Option<String>| Answered::AskOwner {
        why,
        answer_id,
        suggested: holding_reply(lang),
    };
    let screen = route_text(
        &BusinessMemory::default(),
        policy,
        standing,
        text,
        order_flagged,
        lang,
    );
    if let Route::ToOwner { reason, .. } = screen {
        if reason != OwnerReason::NoMatch {
            return held(Held::Screen(reason), None);
        }
    }
    if detected.is_none() {
        return held(Held::Screen(OwnerReason::OtherLanguage), None);
    }
    // Outdated answers stay in the match, so the owner hears that one is waiting for them.
    let saved: Vec<Fact> = shop
        .answers
        .list()
        .iter()
        .filter(|a| !a.retired && a.lang == lang)
        .map(|a| {
            let must: Vec<&str> = a.must.iter().map(String::as_str).collect();
            let must_not: Vec<&str> = a.must_not.iter().map(String::as_str).collect();
            Fact::new(&a.id, a.topic, &must, &must_not, &labelled(a))
        })
        .collect();
    let route = route_text(
        &BusinessMemory::new(saved),
        policy,
        standing,
        text,
        order_flagged,
        lang,
    );
    let (id, draft) = match &route {
        Route::Draft {
            fact_id, answer, ..
        } => (fact_id.clone(), answer.clone()),
        Route::ToOwner { reason, .. } => return held(Held::Screen(*reason), None),
    };
    let Some(saved) = shop.answers.get(&id) else {
        return held(Held::Screen(OwnerReason::NoMatch), None);
    };
    match check(shop, saved, &draft, today) {
        Ok(()) => Answered::Draft {
            answer_id: id,
            route,
        },
        Err(why) => held(why, Some(id)),
    }
}

/// The saved text with the AI label (R15).
fn labelled(answer: &SavedAnswer) -> String {
    let label = match answer.lang {
        Lang::English => AI_LABEL_EN,
        Lang::Indonesian => AI_LABEL,
    };
    // The owner's own capital letters count: "Made with AI assistance" is the label too.
    if answer.text.to_lowercase().contains(&label.to_lowercase()) {
        answer.text.clone()
    } else {
        format!("{} {label}", answer.text)
    }
}

fn check(shop: Shop<'_>, saved: &SavedAnswer, draft: &str, today: &str) -> Result<(), Held> {
    if saved.outdated(shop.memory) {
        return Err(Held::Outdated);
    }
    shop.memory
        .check_reply(draft, &saved.fact_ids(), &bounded(shop.record))
        .map_err(Held::Checks)?;
    let stated = saved.uses.iter().map(|u| u.sentence.as_str());
    let mut past = Vec::new();
    for text in std::iter::once(draft).chain(stated) {
        for date in dates(text) {
            match date {
                Some(day) if day.as_str() < today => past.push(day),
                Some(_) => {}
                None => return Err(Held::UnreadableDate),
            }
        }
    }
    past.sort();
    past.dedup();
    if past.is_empty() {
        Ok(())
    } else {
        Err(Held::PastDate(past))
    }
}

/// The record with a length limit, so R19 has one to check against.
fn bounded(record: &Facts) -> Facts {
    let mut record = record.clone();
    if record.max_length == 0 {
        record.max_length = MAX_DRAFT;
    }
    record
}

#[derive(Debug)]
pub enum SendError {
    /// Held, or waiting for the owner: nothing goes out by itself.
    NotReady,
    /// The question has no source or no event id, so a second delivery could not be told apart.
    NoQuestionId,
    /// The facts, the record or the day moved since the draft was made.
    ChangedSinceDraft(Held),
    ClockUnavailable,
    /// The Validator did not write a pass for this exact text (BR-012).
    Validator(GateError),
    Stage(ReplyStageError),
    /// The owner could not be asked. Nothing was queued.
    Ask(OutboxError),
    /// The owner still has the card for this question. Nothing was queued.
    CardOpen,
    /// The card is gone, or its reply could not be queued.
    Card(DeskError),
}

/// A draft that passed the checks again, just before it is queued or put to the owner.
struct Ready<'a> {
    route: &'a Route,
    answer: &'a str,
    lang: Lang,
    reference: String,
}

fn today<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
) -> Result<String, SendError> {
    ReceiptBook {
        ledger,
        scanner,
        now,
    }
    .today()
    .map_err(|_| SendError::ClockUnavailable)
}

/// The Validator's pass for this exact text, on the record (BR-012).
fn validate<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    shop: Shop<'_>,
    run_id: &str,
    text: &str,
) -> Result<(), SendError> {
    let at = wib_timestamp(now.ok_or(SendError::ClockUnavailable)? as i64);
    Gate::new(&bounded(shop.record))
        .check(ledger, scanner, &at, run_id, text)
        .map_err(SendError::Validator)?;
    Ok(())
}

fn recheck<'a, S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    shop: Shop<'_>,
    answered: &'a Answered,
    question: Question<'_>,
    run_id: &str,
) -> Result<Ready<'a>, SendError> {
    let Answered::Draft { answer_id, route } = answered else {
        return Err(SendError::NotReady);
    };
    let Route::Draft { answer, .. } = route else {
        return Err(SendError::NotReady);
    };
    let reference = question.reference().ok_or(SendError::NoQuestionId)?;
    let today = today(ledger, scanner, now)?;
    let saved = shop
        .answers
        .get(answer_id)
        .filter(|a| !a.retired && labelled(a) == *answer)
        .ok_or(SendError::ChangedSinceDraft(Held::Outdated))?;
    check(shop, saved, answer, &today).map_err(SendError::ChangedSinceDraft)?;
    validate(ledger, scanner, now, shop, run_id, answer)?;
    Ok(Ready {
        route,
        answer,
        lang: saved.lang,
        reference,
    })
}

/// Queue a reply that may go out by itself, checked again first. One reply per `question`: a second
/// delivery of it queues nothing. It waits out the undo window (BR-003) and is sent later through
/// scoped dispatch (BR-031). Nothing is queued while the owner's card for the question is open on
/// `desk`, or after they said "Don't send" to it.
#[allow(clippy::too_many_arguments)]
pub fn stage_answer<S: Store>(
    desk: &AskDesk,
    outbox: &mut Outbox,
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    shop: Shop<'_>,
    policy: ReplyPolicy,
    answered: &Answered,
    question: Question<'_>,
    run_id: &str,
    parts: KeyParts,
) -> Result<Queued, SendError> {
    let ready = recheck(ledger, scanner, now, shop, answered, question, run_id)?;
    let key = IdempotencyKey::derive_for_order(&parts, &ready.reference)
        .map_err(|e| SendError::Stage(ReplyStageError::Outbox(e)))?;
    if desk.is_open(&key) {
        return Err(SendError::CardOpen);
    }
    stage_auto_reply_once(
        outbox,
        ledger,
        scanner,
        now,
        policy,
        ready.route,
        run_id,
        parts,
        ready.answer,
        Some(&ready.reference),
    )
    .map_err(SendError::Stage)
}

/// Put a drafted reply to the owner, checked again first: one card per `question`. Price replies
/// and replies without enough clean runs go this way (D-60). Nothing is staged until they answer.
#[allow(clippy::too_many_arguments)]
pub fn ask_to_send<S: Store>(
    desk: &mut AskDesk,
    outbox: &mut Outbox,
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    shop: Shop<'_>,
    answered: &Answered,
    question: Question<'_>,
    run_id: &str,
    parts: KeyParts,
) -> Result<Submitted, SendError> {
    if parts.action_class != ActionClass::OutboundMessage {
        return Err(SendError::Stage(ReplyStageError::WrongClass));
    }
    let ready = recheck(ledger, scanner, now, shop, answered, question, run_id)?;
    let (subject, recipient) = match ready.lang {
        Lang::English => ("the reply to a customer", "the customer"),
        Lang::Indonesian => ("balasan untuk pelanggan", "pelanggan"),
    };
    let request = Submit {
        run_id,
        parts,
        text: ready.answer,
        supplied_key: None,
        level: Level::Ask,
        unusual: false,
        lang: ready.lang,
        subject,
        recipient,
    };
    desk.submit_for_order(outbox, ledger, scanner, now, &request, &ready.reference)
        .map_err(SendError::Ask)
}

/// The owner's answer to a card from [`ask_to_send`]. "Send it" checks the text again first: a
/// fact, a price or the day may have moved while the card waited. Then nothing is queued, the card
/// stays open, and the owner can still press "Don't send".
#[allow(clippy::too_many_arguments)]
pub fn answer_card<S: Store>(
    desk: &mut AskDesk,
    outbox: &mut Outbox,
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    shop: Shop<'_>,
    key: &IdempotencyKey,
    answer: Answer,
) -> Result<CardAnswer, SendError> {
    if matches!(answer, Answer::SendIt) {
        let (text, run_id) = desk
            .pending()
            .iter()
            .find(|p| p.key == *key)
            .map(|p| (p.text.clone(), p.run_id.clone()))
            .ok_or(SendError::Card(DeskError::NotWaiting))?;
        let mut found = Err(Held::Outdated);
        let today = today(ledger, scanner, now)?;
        for saved in shop.answers.list() {
            if !saved.retired && labelled(saved) == text {
                found = check(shop, saved, &text, &today);
                if found.is_ok() {
                    break;
                }
            }
        }
        found.map_err(SendError::ChangedSinceDraft)?;
        validate(ledger, scanner, now, shop, &run_id, &text)?;
    }
    desk.answer(outbox, ledger, scanner, now, key, answer)
        .map_err(SendError::Card)
}

const MONTHS: &[(&str, u32)] = &[
    ("january", 1),
    ("januari", 1),
    ("jan", 1),
    ("february", 2),
    ("februari", 2),
    ("feb", 2),
    ("march", 3),
    ("maret", 3),
    ("mar", 3),
    ("april", 4),
    ("apr", 4),
    ("may", 5),
    ("mei", 5),
    ("june", 6),
    ("juni", 6),
    ("jun", 6),
    ("july", 7),
    ("juli", 7),
    ("jul", 7),
    ("august", 8),
    ("agustus", 8),
    ("aug", 8),
    ("agu", 8),
    ("september", 9),
    ("sept", 9),
    ("sep", 9),
    ("october", 10),
    ("oktober", 10),
    ("oct", 10),
    ("okt", 10),
    ("november", 11),
    ("nov", 11),
    ("december", 12),
    ("desember", 12),
    ("dec", 12),
    ("des", 12),
    ("peb", 2),
    ("pebruari", 2),
    ("agt", 8),
    ("ags", 8),
    ("nop", 11),
    ("nopember", 11),
];

/// The words of a text for [`dates`]: "20-Dec-2026" and "20Dec2026" become three words, and "the"
/// and "of" are dropped, so "the 1st of January" reads as "1st January".
fn date_words(text: &str) -> Vec<String> {
    let text = text
        .to_lowercase()
        .replace(['\u{2013}', '\u{2014}'], "-")
        .replace(" / ", "/");
    let is_month = |w: &str| MONTHS.iter().any(|(name, _)| *name == w);
    let mut out = Vec::new();
    for token in text.split(|c: char| c.is_whitespace() || matches!(c, ',' | '(' | ')' | ';' | ':'))
    {
        let token = token.trim_matches(|c: char| !c.is_alphanumeric());
        if token.is_empty() || matches!(token, "of" | "the") {
            continue;
        }
        let mut runs: Vec<String> = Vec::new();
        let mut last: Option<bool> = None;
        for c in token.chars() {
            if !c.is_alphanumeric() {
                last = None;
                continue;
            }
            let digit = c.is_numeric();
            match runs.last_mut() {
                Some(run) if last == Some(digit) => run.push(c),
                _ => runs.push(c.to_string()),
            }
            last = Some(digit);
        }
        if runs.len() > 1 && runs.iter().any(|r| is_month(r)) {
            out.extend(runs);
        } else {
            out.push(token.to_string());
        }
    }
    out
}

/// Every date a text names, as `YYYY-MM-DD`. `None` for one that cannot be placed. A month with a
/// year and no day counts as the last day of that month.
fn dates(text: &str) -> Vec<Option<String>> {
    let tokens = date_words(text);
    let number = |t: &str| -> Option<u32> {
        (!t.is_empty() && t.len() <= 4 && t.bytes().all(|b| b.is_ascii_digit()))
            .then(|| t.parse().ok())
            .flatten()
    };
    // "1-5" before a month is a range: its last day counts.
    let day = |t: &str| {
        let t = t.rsplit('-').next().unwrap_or(t);
        let t = ["st", "nd", "rd", "th"]
            .iter()
            .find_map(|end| t.strip_suffix(end))
            .unwrap_or(t);
        number(t).filter(|d| t.len() <= 2 && (1..=31).contains(d))
    };
    let year = |t: &str| number(t).filter(|y| t.len() == 4 && (1900..2200).contains(y));
    let place = |y: u32, m: u32, d: u32| -> Option<String> {
        let last = match m {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400)) => 29,
            2 => 28,
            _ => return None,
        };
        (1..=last)
            .contains(&d)
            .then(|| format!("{y:04}-{m:02}-{d:02}"))
    };
    let month_end = |y: u32, m: u32| (28..=31).rev().find_map(|d| place(y, m, d));
    let mut out = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        let at = |k: usize| tokens.get(k).map(String::as_str);
        if let Some(&(_, month)) = MONTHS.iter().find(|(name, _)| name == token) {
            let before = i.checked_sub(1).and_then(at).and_then(day);
            let after = at(i + 1).and_then(day);
            match (before, after) {
                (Some(d), _) => out.push(at(i + 1).and_then(year).and_then(|y| place(y, month, d))),
                (None, Some(d)) => {
                    out.push(at(i + 2).and_then(year).and_then(|y| place(y, month, d)))
                }
                (None, None) => {
                    if let Some(y) = at(i + 1).and_then(year) {
                        out.push(month_end(y, month));
                    }
                }
            }
            continue;
        }
        let parts: Vec<&str> = token.split(['-', '/', '.']).collect();
        let numbers: Option<Vec<u32>> = parts.iter().map(|p| number(p)).collect();
        match (numbers.as_deref(), parts.as_slice()) {
            (Some([y, m, d]), [first, _, _]) if first.len() == 4 => out.push(place(*y, *m, *d)),
            (Some([d, m, y]), [_, _, last]) if last.len() == 4 => out.push(place(*y, *m, *d)),
            // "20/12/26": which part is the year is a guess.
            (Some([_, _, _]), all) if all.iter().all(|p| p.len() <= 2) => out.push(None),
            (Some([m, y]), [_, last]) if (1..=12).contains(m) && year(last).is_some() => {
                out.push(month_end(*y, *m))
            }
            (Some([y, m]), [first, _]) if (1..=12).contains(m) && year(first).is_some() => {
                out.push(month_end(*y, *m))
            }
            // A day and a month in either order. "24/7" means all day, every day.
            (Some([a, b]), [_, _])
                if token.contains('/')
                    && token != "24/7"
                    && (1..=31).contains(a.max(b))
                    && (1..=12).contains(a.min(b)) =>
            {
                out.push(None)
            }
            _ => {}
        }
    }
    out
}
