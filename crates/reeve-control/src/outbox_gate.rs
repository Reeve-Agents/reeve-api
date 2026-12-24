//! T-CT-851 and T-DC-850: who may send, and what the owner sees while a message waits.
//!
//! **The gate (T-CT-851).** Every message headed for the outbox first meets the action policy
//! (BR-001, BR-003):
//!
//! - A step at **ask** never enters the countdown. It becomes one P2 card, "Approve this action?",
//!   and waits. No receipt is written and nothing is staged until the owner answers. Silence
//!   changes nothing, so the safe default is that nothing is sent.
//! - A step that runs **by itself** (do, do and report, or "ask if unusual" when the case looks
//!   normal) is staged and waits out the 10-minute undo window.
//! - A class that may never rise above ask (refunds, late fees, approving someone, deletions) is
//!   treated as ask whatever level it was given. Routine money is cut to "ask if unusual" at most.
//! - "Send it" does not skip the pause. The approved message is staged like any other, so the
//!   owner still has 10 minutes to undo it, and there is one way out of the outbox, not two.
//!
//! Pending questions live in memory only. After a restart they are gone and nothing was sent, so
//! Reeve asks again at the next check. That is the safe side.
//!
//! **The window card (T-DC-850).** While a staged message waits, [`window_payload`] gives the P2
//! payload for it: who gets the message, the text, the minutes left, the cost (`Rp0` for the mock
//! sender), "Let it send" as the default, "Undo" and "Explain first". It is plain business words:
//! no ids, keys, hashes or technical terms. At the due time the window is closed and there is no
//! payload.
//!
//! Data, copy (English and Indonesian) and checks only. No clock of its own, no network.

use crate::limits::{ActionClass, Level};
use crate::outbox::{
    admit, asked_in_ledger, declined_in_ledger, record_asked, record_decline, record_other_mark,
    staged_in_ledger, Approval, Ended, IdempotencyKey, ItemStatus, KeyParts, Origin, Outbox,
    OutboxError, OutboxItem, Queued, StageRequest, REPLACED_ACTION, UNDO_WINDOW_SECS,
};
use crate::p2_defs::{check, Choice, OnSilence, P2Template, Undo, JARGON};
use reeve_receipts::{Ledger, PiiScanner, Store};
use reeve_verify::Lang;
use serde::{Deserialize, Serialize};

/// The name steps use to find the approval card.
pub const APPROVE_CARD_NAME: &str = "approve_action";
/// The name of the undo-window payload.
pub const WINDOW_CARD_NAME: &str = "undo_window";
/// What the mock sender costs. Real sending costs are `[AWAITING DATA: live send cost]`.
pub const MOCK_COST: &str = "Rp0";

/// Words an owner should never read on these cards, in either language.
const INTERNAL: [&str; 12] = [
    "audit", "builder", "hash", "ledger", "receipt", "sandbox", "agent", "outbox", "key", "staged",
    "queue", "idem",
];

// ---- the gate ----

/// Where a message goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// Run by itself after the undo window.
    Countdown,
    /// Ask the owner first. No countdown.
    AskOwner,
}

/// The level a class may really act at: what it was given, capped by what the class allows.
pub fn effective_level(class: ActionClass, level: Level) -> Level {
    level.min(class.max_level())
}

/// Ask or countdown. `unusual` matters only at "ask if unusual".
pub fn route(class: ActionClass, level: Level, unusual: bool) -> Route {
    match effective_level(class, level) {
        Level::Ask => Route::AskOwner,
        Level::AskIfUnusual if unusual => Route::AskOwner,
        Level::AskIfUnusual | Level::DoAndReport | Level::Do => Route::Countdown,
    }
}

/// The owner's answers to "Approve this action?".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// Send it. It still waits out the undo window.
    SendIt,
    /// Do not send it.
    DontSend,
    /// Show a plain explanation, then ask again.
    ExplainFirst,
    /// A newer version took its place. Not a "no": nothing is said about the owner's wish, and the
    /// same message may be asked again by the one that replaced it.
    Replaced,
    /// Closed for another reason than the owner's "no". It holds like one, with its own receipt.
    Ended(Ended),
}

/// Every answer, in the order the buttons appear.
pub const ANSWERS: [Answer; 3] = [Answer::SendIt, Answer::DontSend, Answer::ExplainFirst];

impl Answer {
    pub fn label(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Answer::SendIt, Lang::English) => "Send it",
            (Answer::SendIt, Lang::Indonesian) => "Kirim",
            (Answer::DontSend, Lang::English) => "Don't send",
            (Answer::DontSend, Lang::Indonesian) => "Jangan kirim",
            (Answer::ExplainFirst, Lang::English) => "Explain first",
            (Answer::ExplainFirst, Lang::Indonesian) => "Jelaskan dulu",
            (Answer::Replaced, Lang::English) => "Replaced",
            (Answer::Replaced, Lang::Indonesian) => "Diganti",
            (Answer::Ended(_), Lang::English) => "Closed",
            (Answer::Ended(_), Lang::Indonesian) => "Ditutup",
        }
    }
}

fn choice(label: &str, recommended: bool) -> Choice {
    Choice {
        label: label.to_string(),
        recommended,
    }
}

/// The "Approve this action?" card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApproveCard {
    pub lang: Lang,
    /// Who the message is for, as the owner knows them.
    pub recipient: String,
    pub template: P2Template,
}

/// Build the card. `subject` is the owner's noun ("the rent reminder", "the invoice") and
/// `recipient` is who gets it.
pub fn approve_card(lang: Lang, subject: &str, recipient: &str) -> ApproveCard {
    let minutes = UNDO_WINDOW_SECS / 60;
    let choices = ANSWERS
        .iter()
        .map(|a| choice(a.label(lang), *a == Answer::SendIt))
        .collect();
    let template = match lang {
        Lang::English => P2Template {
            name: APPROVE_CARD_NAME.to_string(),
            question: "Approve this action?".to_string(),
            choices,
            reason: "Reeve already checked the message, and nothing goes out before you say yes."
                .to_string(),
            impact: format!("If you send it, {subject} goes to {recipient} after a {minutes} minute pause in which you can still undo it."),
            risk: "Someone may already have settled it. If you do not answer, nothing is sent.".to_string(),
            cost: format!("{MOCK_COST}. This is practice mode, nothing really goes out."),
            explain_first: format!("Reeve asks before it sends {subject} to {recipient} because it may not send this one on its own. You decide."),
            on_silence: OnSilence::Wait,
            silence_after: "Nothing is sent, and Reeve asks again at the next check".to_string(),
            undo: Undo::Minutes(minutes as u32),
        },
        Lang::Indonesian => P2Template {
            name: APPROVE_CARD_NAME.to_string(),
            question: "Setujui tindakan ini?".to_string(),
            choices,
            reason: "Reeve sudah memeriksa pesannya, dan tidak ada yang terkirim sebelum Anda setuju.".to_string(),
            impact: format!("Jika Anda kirim, {subject} sampai ke {recipient} setelah jeda {minutes} menit, dan Anda masih bisa membatalkannya."),
            risk: "Mungkin sudah ada yang melunasi. Jika Anda tidak menjawab, tidak ada yang terkirim.".to_string(),
            cost: format!("{MOCK_COST}. Ini mode latihan, tidak ada yang benar-benar terkirim."),
            explain_first: format!("Reeve bertanya dulu sebelum mengirim {subject} ke {recipient} karena yang ini tidak boleh ia kirim sendiri. Anda yang memutuskan."),
            on_silence: OnSilence::Wait,
            silence_after: "Tidak ada yang terkirim, dan Reeve bertanya lagi saat pemeriksaan berikutnya".to_string(),
            undo: Undo::Minutes(minutes as u32),
        },
    };
    ApproveCard {
        lang,
        recipient: recipient.to_string(),
        template,
    }
}

/// Plain-words and shape problems shared by both cards.
fn plain_words(t: &P2Template, extra: &[&str]) -> Vec<String> {
    let all = [
        &t.question,
        &t.reason,
        &t.impact,
        &t.risk,
        &t.cost,
        &t.explain_first,
        &t.silence_after,
    ]
    .iter()
    .map(|s| s.to_lowercase())
    .collect::<Vec<_>>()
    .join(" ");
    let words: Vec<&str> = all.split(|c: char| !c.is_alphanumeric()).collect();
    let mut bad = Vec::new();
    for w in INTERNAL.iter().chain(JARGON.iter()) {
        if words.contains(w) {
            bad.push(format!("internal or technical word: {w}"));
        }
    }
    for hint in extra {
        if all.contains(hint) {
            bad.push(format!("raw id or key in the text: {hint}"));
        }
    }
    bad
}

fn recommended_is_explain(t: &P2Template, lang: Lang) -> bool {
    t.choices
        .iter()
        .any(|c| c.recommended && c.label == Answer::ExplainFirst.label(lang))
}

/// Problems with an approval card, in plain words. Empty means valid. The Auditor expects this to
/// be empty for the card in both languages.
pub fn check_approve_card(card: &ApproveCard) -> Vec<String> {
    let t = &card.template;
    let mut bad = check(t);
    let want = ANSWERS.map(|a| a.label(card.lang));
    let labels: Vec<&str> = t.choices.iter().map(|c| c.label.as_str()).collect();
    if labels != want {
        bad.push("the options must be send it, don't send, explain first".to_string());
    }
    if recommended_is_explain(t, card.lang) {
        bad.push("explain first must never be the recommendation".to_string());
    }
    if t.on_silence == OnSilence::Proceed {
        bad.push("silence must never send an action that needs approval".to_string());
    }
    if !matches!(t.undo, Undo::Minutes(m) if m > 0) {
        bad.push("the card must say the owner can still undo".to_string());
    }
    bad.extend(plain_words(t, &["idem_"]));
    bad
}

/// One message waiting for the owner. It is not in the outbox. For a message about one order the
/// ledger only holds that the owner was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingApproval {
    pub key: IdempotencyKey,
    pub run_id: String,
    pub parts: KeyParts,
    pub text: String,
    pub asked_at: u64,
    pub card: ApproveCard,
    /// Set for a message about one order, so the answer stages it under the same key.
    pub order_ref: Option<String>,
    /// An earlier message about the same order, and what to say here if the owner declines it.
    pub(crate) earlier: Option<(IdempotencyKey, String)>,
}

/// A message to put through the gate.
#[derive(Debug, Clone)]
pub struct Submit<'a> {
    pub run_id: &'a str,
    pub parts: KeyParts,
    pub text: &'a str,
    pub supplied_key: Option<&'a str>,
    /// The level the owner's policy gives this class now.
    pub level: Level,
    /// Whether the case looks unusual (matters at "ask if unusual").
    pub unusual: bool,
    pub lang: Lang,
    /// The owner's noun for the message, for the card.
    pub subject: &'a str,
    /// Who gets it, as the owner knows them.
    pub recipient: &'a str,
}

/// What the gate did with a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Submitted {
    /// It runs by itself: staged, or already staged earlier.
    Countdown(Queued),
    /// The owner is asked. Nothing is staged.
    Asked(IdempotencyKey),
    /// The owner was already asked about this exact message.
    AlreadyAsked(IdempotencyKey),
}

/// What an answer did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answered {
    /// Approved and staged with its 10-minute window.
    Staged(Queued),
    /// Not sent, and the question is closed.
    NotSent,
    /// Still waiting. The text explains why Reeve asks.
    Explained(String),
}

/// Questions waiting for the owner.
#[derive(Debug, Default)]
pub struct AskDesk {
    pending: Vec<PendingApproval>,
}

impl AskDesk {
    pub fn new() -> AskDesk {
        AskDesk::default()
    }

    /// The desk after a restart ([`crate::saved_work`]).
    pub(crate) fn from_pending(pending: Vec<PendingApproval>) -> AskDesk {
        AskDesk { pending }
    }

    /// Drops what waits for an answer about this customer, with its text. It was never staged, so
    /// nothing is sent (T-DP-945).
    pub(crate) fn forget(&mut self, alias: &str) {
        self.pending.retain(|p| p.parts.tenant_alias != alias);
    }

    pub fn pending(&self) -> &[PendingApproval] {
        &self.pending
    }

    /// True while a card for this key waits for the owner.
    pub fn is_open(&self, key: &IdempotencyKey) -> bool {
        self.pending.iter().any(|p| &p.key == key)
    }

    /// Ties the open card for `key` to an earlier message about the same order. If the owner
    /// declines the earlier one, or already has, this card starts with `note`.
    pub(crate) fn follow_up(
        &mut self,
        key: &IdempotencyKey,
        earlier: IdempotencyKey,
        note: &str,
        declined: bool,
    ) {
        if let Some(p) = self.pending.iter_mut().find(|p| &p.key == key) {
            p.earlier = Some((earlier.clone(), note.to_string()));
        }
        if declined {
            self.say_declined(&earlier);
        }
    }

    fn say_declined(&mut self, declined: &IdempotencyKey) {
        for p in &mut self.pending {
            if let Some((_, note)) = p.earlier.take_if(|(key, _)| key == declined) {
                p.card.template.reason = format!("{note} {}", p.card.template.reason);
            }
        }
    }

    /// Put a validated message through the gate. At ask it only creates the card.
    pub fn submit<S: Store>(
        &mut self,
        outbox: &mut Outbox,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        req: &Submit<'_>,
    ) -> Result<Submitted, OutboxError> {
        self.submit_keyed(outbox, ledger, scanner, now, req, None)
    }

    /// [`AskDesk::submit`] for a message about one order: asked or staged once per `order_ref`.
    pub fn submit_for_order<S: Store>(
        &mut self,
        outbox: &mut Outbox,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        req: &Submit<'_>,
        order_ref: &str,
    ) -> Result<Submitted, OutboxError> {
        self.submit_keyed(outbox, ledger, scanner, now, req, Some(order_ref))
    }

    fn submit_keyed<S: Store>(
        &mut self,
        outbox: &mut Outbox,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        req: &Submit<'_>,
        order_ref: Option<&str>,
    ) -> Result<Submitted, OutboxError> {
        let at = now.ok_or(OutboxError::ClockUnavailable)?;
        // The same checks as staging, so the owner is never asked about an unchecked draft.
        let key = admit(
            ledger,
            req.run_id,
            &req.parts,
            order_ref,
            req.text,
            req.supplied_key,
        )?;
        // A message about one order or question: a "no" holds for good. Plain keys are one per
        // customer per day, so that does not apply to them.
        if order_ref.is_some() && declined_in_ledger(ledger, &key)? {
            return Err(OutboxError::Declined);
        }
        // An open card means the owner has not decided. A later check that finds more trust, or
        // nothing unusual any more, does not answer for them.
        if self.is_open(&key) {
            return Ok(Submitted::AlreadyAsked(key));
        }
        let class = req.parts.action_class;
        // A card lost in a restart is still unanswered, so the owner is asked again.
        let asked = order_ref.is_some() && asked_in_ledger(ledger, &key)?;
        let route = if asked {
            Route::AskOwner
        } else {
            route(class, req.level, req.unusual)
        };
        match route {
            Route::Countdown => {
                let stage = StageRequest {
                    run_id: req.run_id,
                    parts: req.parts.clone(),
                    text: req.text,
                    supplied_key: req.supplied_key,
                    origin: Origin::Auto(effective_level(class, req.level)),
                };
                Ok(Submitted::Countdown(outbox.stage_keyed(
                    ledger,
                    scanner,
                    Some(at),
                    &stage,
                    order_ref,
                )?))
            }
            Route::AskOwner => {
                if outbox.get(&key).is_some() || staged_in_ledger(ledger, &key)? {
                    return Ok(Submitted::Countdown(Queued::Duplicate(key)));
                }
                // Written first: a card that could not be written down does not open.
                if order_ref.is_some() && !asked {
                    record_asked(ledger, scanner, Some(at), &key)?;
                }
                self.pending.push(PendingApproval {
                    key: key.clone(),
                    run_id: req.run_id.to_string(),
                    parts: req.parts.clone(),
                    text: req.text.to_string(),
                    asked_at: at,
                    card: approve_card(req.lang, req.subject, req.recipient),
                    order_ref: order_ref.map(str::to_string),
                    earlier: None,
                });
                Ok(Submitted::Asked(key))
            }
        }
    }

    /// Record the owner's answer. `SendIt` stages the message (window starts now); the others
    /// never send. If staging fails, the question stays open. `DontSend` on a message about one
    /// order or question is written to the ledger first; if that fails, the question stays open.
    pub fn answer<S: Store>(
        &mut self,
        outbox: &mut Outbox,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        key: &IdempotencyKey,
        answer: Answer,
    ) -> Result<Answered, DeskError> {
        let i = self
            .pending
            .iter()
            .position(|p| &p.key == key)
            .ok_or(DeskError::NotWaiting)?;
        match answer {
            Answer::ExplainFirst => Ok(Answered::Explained(
                self.pending[i].card.template.explain_first.clone(),
            )),
            Answer::DontSend => {
                if self.pending[i].order_ref.is_some() {
                    record_decline(ledger, scanner, now, key).map_err(DeskError::Outbox)?;
                }
                self.pending.remove(i);
                self.say_declined(key);
                Ok(Answered::NotSent)
            }
            Answer::Replaced | Answer::Ended(_) => {
                // Its own receipt: it is not the owner's "no". After "replaced" the key stays free.
                let action = match answer {
                    Answer::Ended(why) => why.action(),
                    _ => REPLACED_ACTION,
                };
                if self.pending[i].order_ref.is_some() {
                    record_other_mark(ledger, scanner, now, key, action)
                        .map_err(DeskError::Outbox)?;
                }
                self.pending.remove(i);
                self.say_declined(key);
                Ok(Answered::NotSent)
            }
            Answer::SendIt => {
                let p = &self.pending[i];
                let stage = StageRequest {
                    run_id: &p.run_id,
                    parts: p.parts.clone(),
                    text: &p.text,
                    supplied_key: Some(p.key.as_str()),
                    origin: Origin::OwnerApproved(Approval::new()),
                };
                let queued = outbox
                    .stage_keyed(ledger, scanner, now, &stage, p.order_ref.as_deref())
                    .map_err(DeskError::Outbox)?;
                self.pending.remove(i);
                Ok(Answered::Staged(queued))
            }
        }
    }
}

/// Why an answer could not be applied.
#[derive(Debug)]
pub enum DeskError {
    /// No open question for that message (already answered, or Reeve restarted).
    NotWaiting,
    /// Staging failed. The question stays open and nothing was sent.
    Outbox(OutboxError),
}

impl DeskError {
    pub fn owner_message(&self) -> &'static str {
        match self {
            DeskError::NotWaiting => "That question is no longer open. Nothing was sent.",
            DeskError::Outbox(e) => e.owner_message(),
        }
    }
}

impl std::fmt::Display for DeskError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DeskError::NotWaiting => write!(f, "no open question for this message"),
            DeskError::Outbox(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for DeskError {}

// ---- the undo-window payload ----

/// The owner's answers while a message waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowAnswer {
    /// Leave it. It goes out when the time is up.
    LetItSend,
    /// Stop it now.
    Undo,
    ExplainFirst,
}

/// Every answer, in the order the buttons appear.
pub const WINDOW_ANSWERS: [WindowAnswer; 3] = [
    WindowAnswer::LetItSend,
    WindowAnswer::Undo,
    WindowAnswer::ExplainFirst,
];

impl WindowAnswer {
    pub fn label(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (WindowAnswer::LetItSend, Lang::English) => "Let it send",
            (WindowAnswer::LetItSend, Lang::Indonesian) => "Biarkan terkirim",
            (WindowAnswer::Undo, Lang::English) => "Undo",
            (WindowAnswer::Undo, Lang::Indonesian) => "Urungkan",
            (WindowAnswer::ExplainFirst, Lang::English) => "Explain first",
            (WindowAnswer::ExplainFirst, Lang::Indonesian) => "Jelaskan dulu",
        }
    }
}

/// What the owner sees while a staged message waits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowPayload {
    pub lang: Lang,
    pub recipient: String,
    /// The exact message, as checked.
    pub text: String,
    /// Seconds until the window closes. Always at least 1 while the payload exists.
    pub remaining_secs: u64,
    /// The same, rounded up to whole minutes (1 to 10).
    pub remaining_minutes: u32,
    pub template: P2Template,
}

/// The payload for a staged message, or `None` once the window is closed (at the due time or
/// later), when the message is no longer waiting, or when the clock is not available.
pub fn window_payload(
    item: &OutboxItem,
    now: Option<u64>,
    lang: Lang,
    subject: &str,
    recipient: &str,
) -> Option<WindowPayload> {
    let now = now?;
    if item.status != ItemStatus::Staged || now >= item.due_at {
        return None;
    }
    let remaining_secs = (item.due_at - now).min(UNDO_WINDOW_SECS);
    let remaining_minutes = remaining_secs.div_ceil(60) as u32;
    let choices = WINDOW_ANSWERS
        .iter()
        .map(|a| choice(a.label(lang), *a == WindowAnswer::LetItSend))
        .collect();
    // An undo drops one level (BR-002): only a step that lands on "ask" or "ask if unusual" comes
    // back with a question.
    let asks_next = !matches!(item.origin, Origin::Auto(Level::Do | Level::DoAndReport));
    let after_undo = match (lang, asks_next) {
        (Lang::English, true) => "If you undo it, Reeve asks you first next time.",
        (Lang::English, false) => "If you undo it, Reeve does a little less on its own after that.",
        (Lang::Indonesian, true) => "Jika Anda urungkan, Reeve bertanya dulu pada kali berikutnya.",
        (Lang::Indonesian, false) => {
            "Jika Anda urungkan, setelah itu Reeve sedikit lebih jarang bertindak sendiri."
        }
    };
    let template = match lang {
        Lang::English => {
            let unit = if remaining_minutes == 1 { "minute" } else { "minutes" };
            P2Template {
                name: WINDOW_CARD_NAME.to_string(),
                question: format!("Send {subject} to {recipient} in {remaining_minutes} {unit}?"),
                choices,
                reason: "Reeve already checked this message. You can stop it until the time is up.".to_string(),
                impact: format!("{recipient} gets the message when the time is up."),
                risk: format!("After that it cannot be taken back. {after_undo}"),
                cost: format!("{MOCK_COST}. This is practice mode, nothing really goes out."),
                explain_first: "Reeve holds each message for 10 minutes before it goes out, so you have time to stop it. If you do nothing, it goes out when the time is up.".to_string(),
                on_silence: OnSilence::Proceed,
                silence_after: format!("In {remaining_minutes} {unit}, when the time is up"),
                undo: Undo::Minutes(remaining_minutes),
            }
        }
        Lang::Indonesian => P2Template {
            name: WINDOW_CARD_NAME.to_string(),
            question: format!("Kirim {subject} ke {recipient} dalam {remaining_minutes} menit?"),
            choices,
            reason: "Reeve sudah memeriksa pesan ini. Anda masih bisa menghentikannya sampai waktunya habis.".to_string(),
            impact: format!("{recipient} menerima pesan ini saat waktunya habis."),
            risk: format!("Setelah itu pesan tidak bisa ditarik. {after_undo}"),
            cost: format!("{MOCK_COST}. Ini mode latihan, tidak ada yang benar-benar terkirim."),
            explain_first: "Reeve menahan setiap pesan 10 menit sebelum terkirim, supaya Anda sempat menghentikannya. Jika Anda tidak berbuat apa-apa, pesan terkirim saat waktunya habis.".to_string(),
            on_silence: OnSilence::Proceed,
            silence_after: format!("Dalam {remaining_minutes} menit, saat waktunya habis"),
            undo: Undo::Minutes(remaining_minutes),
        },
    };
    Some(WindowPayload {
        lang,
        recipient: recipient.to_string(),
        text: item.text.clone(),
        remaining_secs,
        remaining_minutes,
        template,
    })
}

/// Problems with a window payload, in plain words. Empty means valid. Checks the P2 shape, that
/// "Undo" and "Explain first" are there, the default is to send when the window closes, and that
/// no raw key, hash or technical word is shown.
pub fn check_window_payload(p: &WindowPayload) -> Vec<String> {
    let t = &p.template;
    let mut bad = check(t);
    let want = WINDOW_ANSWERS.map(|a| a.label(p.lang));
    let labels: Vec<&str> = t.choices.iter().map(|c| c.label.as_str()).collect();
    if labels != want {
        bad.push("the options must be let it send, undo, explain first".to_string());
    }
    if recommended_is_explain(t, p.lang) {
        bad.push("explain first must never be the recommendation".to_string());
    }
    if t.on_silence != OnSilence::Proceed {
        bad.push("the default must be to send when the window closes".to_string());
    }
    if t.undo != Undo::Minutes(p.remaining_minutes) || p.remaining_minutes == 0 {
        bad.push("the undo time must match the minutes left".to_string());
    }
    if p.remaining_secs == 0 || p.remaining_secs.div_ceil(60) as u32 != p.remaining_minutes {
        bad.push("remaining time is wrong".to_string());
    }
    if !t.cost.contains(MOCK_COST) {
        bad.push("practice mode cost must say Rp0".to_string());
    }
    bad.extend(plain_words(t, &["idem_"]));
    let hex_run = p
        .text
        .split(|c: char| !c.is_ascii_hexdigit())
        .any(|w| w.len() >= 32);
    if hex_run || p.recipient.trim().is_empty() || p.text.trim().is_empty() {
        bad.push("recipient and text must be plain, with no raw id".to_string());
    }
    bad
}
