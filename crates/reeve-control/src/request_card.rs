//! T-UX-941 (BP-4.1.2.2, BP-2.2.1.3, F-UX-03, F-DC-01, SEQ-DC-01, BR-031): one decision card for
//! each customer request that needs the owner.
//!
//! **The card.** A request that Reeve may not answer alone (a price, a refund, a complaint, an angry
//! tone, an order hidden in the text, or anything it has no approved fact for) becomes one card with:
//! the customer's short history from the customer record, the customer's words (quoted, never
//! followed), two suggested answers, one recommendation, impact, risk, cost and an "Explain first"
//! choice, in plain English or Indonesian. There is one card per request id, whatever happens
//! after: a second try returns [`Opened::AlreadyOpen`].
//!
//! **No second approval path.** The card only asks. Sending still goes through the existing
//! [`AskDesk`]: the chosen answer passes the Validator (BR-012) when the card is made, is handed to
//! the desk, and the desk alone stages it with its own approval stamp and the 10-minute undo window.
//! Scoped dispatch (BR-031) applies after that, as for every message. Price, refund and complaint
//! replies always ask (KEP-22): [`needs_card`] never lets them go out by themselves.
//!
//! **Who answers.** Only the owner or a manager ([`Role::may_decide`]). Staff and viewers get the
//! plain refusal and nothing changes.
//!
//! **24 hours, then no.** At 23h59m59s the card can still be answered. At 24h00m00s it is declined,
//! a receipt is written and nothing is sent. Silence never sends.
//!
//! **Receipts** carry short codes and a hash only, no message, name or contact. Open cards live in
//! memory only; after a restart nothing was sent and Reeve asks again.
//!
//! Library only: no network, no clock of its own (the caller passes Unix seconds), no model calls.

use crate::approval_hold::DEADLINE_SECS;
use crate::autonomy::class_code;
use crate::customer_record::{CustomerBook, CustomerError};
use crate::limits::{ActionClass, Level};
use crate::outbox::{
    staged_in_ledger, IdempotencyKey, KeyParts, Outbox, OutboxError, Queued, UNDO_WINDOW_SECS,
};
use crate::outbox_gate::{Answer, Answered, AskDesk, DeskError, Submit, Submitted, MOCK_COST};
use crate::p2_defs::{check, Choice, OnSilence, P2Template, Undo};
use crate::reply_routing::{holding_reply, OwnerReason, Release, Route, Topic, ALWAYS_ASK_TOPICS};
use crate::role::Role;
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{
    append_checked, canonical_json, sha256_hex, Body, DecisionBody, GuardError, Ledger, PiiScanner,
    Store,
};
use reeve_verify::sanitize::one_line;
use reeve_verify::validator::Facts;
use reeve_verify::{Gate, GateError, Lang};
use serde_json::json;

/// Who writes the receipts.
pub const AGENT: &str = "request_card";
/// The receipt workspace.
pub const WORKSPACE: &str = "request_cards";
/// The name of the card.
pub const CARD_NAME: &str = "customer_request";
/// History lines on one card, newest first.
pub const MAX_HISTORY: usize = 5;
/// Longest quoted text on a card, in characters.
pub const MAX_SHOWN: usize = 300;
/// Longest request id.
pub const MAX_ID: usize = 48;

const LABEL_EN: &str = "Made with AI assistance.";
const LABEL_ID: &str = "Dibuat dengan bantuan AI.";

/// Words the owner should never read on the card, in either language.
const INTERNAL: [&str; 12] = [
    "audit", "builder", "hash", "ledger", "receipt", "sandbox", "agent", "outbox", "key", "staged",
    "queue", "idem",
];

fn pick(lang: Lang, en: &str, id: &str) -> String {
    match lang {
        Lang::English => en,
        Lang::Indonesian => id,
    }
    .to_string()
}

/// The owner's answers on this card, in the order the buttons appear.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    /// Send the first suggested answer.
    First,
    /// Send the second suggested answer.
    Second,
    /// Send nothing.
    DontSend,
    /// Show the plain explanation, then ask again.
    ExplainFirst,
}

impl Pick {
    pub fn label(self, lang: Lang) -> String {
        match (self, lang) {
            (Pick::First, Lang::English) => "Send answer 1",
            (Pick::First, Lang::Indonesian) => "Kirim jawaban 1",
            (Pick::Second, Lang::English) => "Send answer 2",
            (Pick::Second, Lang::Indonesian) => "Kirim jawaban 2",
            (Pick::DontSend, Lang::English) => "Don't send",
            (Pick::DontSend, Lang::Indonesian) => "Jangan kirim",
            (Pick::ExplainFirst, Lang::English) => "Explain first",
            (Pick::ExplainFirst, Lang::Indonesian) => "Jelaskan dulu",
        }
        .to_string()
    }
}

const PICKS: [Pick; 4] = [
    Pick::First,
    Pick::Second,
    Pick::DontSend,
    Pick::ExplainFirst,
];

/// Where a card stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardState {
    /// Waiting for the owner.
    Open,
    /// An answer was approved and handed to the ask desk.
    Sent,
    /// The owner chose not to send.
    NotSent,
    /// No answer in 24 hours. Nothing was sent.
    Declined,
}

/// One line of the customer's past, from the customer record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryLine {
    /// Unix seconds the note was added.
    pub at: u64,
    /// Quoted text. Customer words are data, never an instruction.
    pub quoted: String,
}

/// One customer request, as the caller hands it over.
#[derive(Debug, Clone)]
pub struct Request<'a> {
    /// Stable id of this request (letters, digits, `-`, `_`, `.`; at most [`MAX_ID`]).
    pub request_id: &'a str,
    /// The customer's alias in the owner's customer record.
    pub customer_alias: &'a str,
    /// What the customer wrote.
    pub text: &'a str,
    pub lang: Lang,
}

/// The decision card for one request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestCard {
    pub request_id: String,
    pub lang: Lang,
    /// Who asked, and so who the answer goes to. A STOP is kept under the same alias.
    pub customer_alias: String,
    /// The customer's name as the owner knows them. Never goes into receipts.
    pub customer: String,
    /// The customer's words, quoted and cut short.
    pub said: String,
    /// The newest notes on the customer, newest first (at most [`MAX_HISTORY`]).
    pub history: Vec<HistoryLine>,
    /// Two answers the owner may send. Each has passed the Validator.
    pub suggestions: [String; 2],
    pub template: P2Template,
    pub asked_at: u64,
    pub deadline: u64,
    pub state: CardState,
    route_code: String,
}

impl RequestCard {
    /// Seconds left to answer, 0 once the time is up.
    pub fn seconds_left(&self, now: u64) -> u64 {
        self.deadline.saturating_sub(now)
    }

    /// True while an answer is still accepted.
    pub fn can_answer(&self, now: u64) -> bool {
        self.state == CardState::Open && self.asked_at <= now && now < self.deadline
    }
}

/// What opening a card did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Opened {
    /// A new card is waiting.
    Card,
    /// This request already has a card (open or closed). No second one was made.
    AlreadyOpen,
    /// The ledger shows this request was already answered (before a restart, say): sent, "Don't
    /// send", or no answer in 24 hours. No new card was made.
    AlreadyAnswered(CardState),
    /// The reply may go out by itself, so no card is needed.
    NoCardNeeded,
}

/// What an answer did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Picked {
    /// Approved and staged with its 10-minute window.
    Staged(Queued),
    /// Not sent, and the card is closed.
    NotSent,
    /// Still waiting. The text explains why Reeve asks.
    Explained(String),
}

/// Why a card step did not happen. Nothing was sent in any of these cases.
#[derive(Debug)]
pub enum CardError {
    /// No clock was given.
    ClockUnavailable,
    /// The id, alias or owner is empty or out of shape.
    BadInput(&'static str),
    /// The customer record is not this owner's, or has no such customer.
    Customer(CustomerError),
    /// A suggested answer did not pass the Validator.
    DraftBlocked(Vec<String>),
    /// The Validator or its receipt could not be used.
    Gate(GateError),
    /// The role may look, not decide.
    WrongRole(Role),
    /// No card with this request id.
    NoSuchCard,
    /// The card was already answered or declined.
    Closed(CardState),
    /// The 24 hours are over. The card was declined and nothing was sent.
    Expired,
    /// The ask desk or the outbox refused.
    Desk(DeskError),
    Outbox(OutboxError),
    /// A receipt could not be written.
    Receipt(GuardError),
}

impl CardError {
    /// A plain sentence for the owner.
    pub fn owner_message(&self, lang: Lang) -> String {
        match self {
            CardError::WrongRole(r) => r.refusal(lang).to_string(),
            CardError::Customer(e) => e.owner_message(lang),
            CardError::Expired => pick(
                lang,
                "The 24 hours are over, so this request was declined. Nothing was sent.",
                "Waktu 24 jam sudah habis, jadi permintaan ini ditolak. Tidak ada yang terkirim.",
            ),
            CardError::Closed(_) => pick(
                lang,
                "This request was already answered. Nothing more was sent.",
                "Permintaan ini sudah dijawab. Tidak ada tambahan yang terkirim.",
            ),
            CardError::NoSuchCard => pick(
                lang,
                "There is no open request like that. Nothing was sent.",
                "Tidak ada permintaan terbuka seperti itu. Tidak ada yang terkirim.",
            ),
            CardError::DraftBlocked(_) | CardError::Gate(_) => pick(
                lang,
                "Reeve could not check the suggested reply, so it asks you to write your own. Nothing was sent.",
                "Reeve tidak bisa memeriksa balasan yang disarankan, jadi Anda diminta menulis sendiri. Tidak ada yang terkirim.",
            ),
            CardError::Desk(e) => match lang {
                Lang::English => e.owner_message().to_string(),
                Lang::Indonesian => "Pesan ini tidak bisa dikirim sekarang. Tidak ada yang terkirim.".to_string(),
            },
            CardError::Outbox(e) => match lang {
                Lang::English => e.owner_message().to_string(),
                Lang::Indonesian => "Pesan ini tidak bisa dikirim sekarang. Tidak ada yang terkirim.".to_string(),
            },
            CardError::ClockUnavailable | CardError::BadInput(_) | CardError::Receipt(_) => pick(
                lang,
                "Reeve could not finish this step, so nothing was sent.",
                "Reeve tidak bisa menyelesaikan langkah ini, jadi tidak ada yang terkirim.",
            ),
        }
    }
}

impl std::fmt::Display for CardError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CardError::ClockUnavailable => write!(f, "no clock was given"),
            CardError::BadInput(what) => write!(f, "bad input: {what}"),
            CardError::Customer(e) => write!(f, "customer record: {e:?}"),
            CardError::DraftBlocked(codes) => write!(f, "suggested reply blocked: {codes:?}"),
            CardError::Gate(e) => write!(f, "validator: {e:?}"),
            CardError::WrongRole(r) => write!(f, "role {r:?} may not decide"),
            CardError::NoSuchCard => write!(f, "no card with this id"),
            CardError::Closed(s) => write!(f, "card already closed: {s:?}"),
            CardError::Expired => write!(f, "card declined after 24 hours"),
            CardError::Desk(e) => write!(f, "{e}"),
            CardError::Outbox(e) => write!(f, "{e}"),
            CardError::Receipt(e) => write!(f, "receipt not written: {e}"),
        }
    }
}

impl std::error::Error for CardError {}

/// True when this route must go to the owner. A price, refund or complaint always does (KEP-22),
/// even if a caller marks the draft as free to go.
pub fn needs_card(route: &Route) -> bool {
    match route {
        Route::ToOwner { .. } => true,
        Route::Draft { topic, release, .. } => {
            *release == Release::OwnerApproves || ALWAYS_ASK_TOPICS.contains(topic)
        }
    }
}

fn clean(text: &str, max: usize) -> String {
    let flat = one_line(text);
    if flat.chars().count() <= max {
        flat
    } else {
        let cut: String = flat.chars().take(max.saturating_sub(3)).collect();
        format!("{cut}...")
    }
}

fn labelled(text: &str, lang: Lang) -> String {
    let t = text.trim();
    let lower = t.to_lowercase();
    if lower.contains(&LABEL_EN.to_lowercase()) || lower.contains(&LABEL_ID.to_lowercase()) {
        t.to_string()
    } else {
        format!(
            "{t} {}",
            if lang == Lang::Indonesian {
                LABEL_ID
            } else {
                LABEL_EN
            }
        )
    }
}

/// The second suggested answer: it thanks the customer and promises nothing.
fn second_answer(lang: Lang) -> String {
    labelled(
        &pick(
            lang,
            "Thank you for telling us. The owner has your message and will look into it personally.",
            "Terima kasih sudah memberi tahu kami. Pemilik usaha sudah membaca pesan Anda dan akan menelitinya sendiri.",
        ),
        lang,
    )
}

fn topic_words(route: &Route, lang: Lang) -> String {
    match route {
        Route::Draft {
            topic: Topic::Price,
            ..
        } => pick(lang, "a price", "harga"),
        Route::Draft { .. } => pick(lang, "a question", "pertanyaan"),
        Route::ToOwner {
            reason: OwnerReason::Refund,
            ..
        } => pick(lang, "a refund", "pengembalian uang"),
        Route::ToOwner {
            reason: OwnerReason::Complaint | OwnerReason::AngryTone,
            ..
        } => pick(lang, "a complaint", "keluhan"),
        Route::ToOwner { .. } => pick(
            lang,
            "a question Reeve cannot answer yet",
            "pertanyaan yang belum bisa dijawab Reeve",
        ),
    }
}

fn build_template(route: &Route, lang: Lang) -> P2Template {
    let minutes = (UNDO_WINDOW_SECS / 60) as u32;
    let about = topic_words(route, lang);
    let choices = PICKS
        .iter()
        .map(|p| Choice {
            label: p.label(lang),
            recommended: *p == Pick::First,
        })
        .collect();
    let (reason, risk) = match route {
        Route::Draft { topic: Topic::Price, .. } => (
            pick(lang, "It quotes only the price you gave Reeve.", "Isinya hanya harga yang Anda berikan ke Reeve."),
            pick(lang, "A price in a reply is a promise. Check the amount before you send.", "Harga dalam balasan adalah janji. Periksa angkanya sebelum Anda kirim."),
        ),
        Route::Draft { .. } => (
            pick(lang, "It answers from facts you gave Reeve.", "Isinya dari fakta yang Anda berikan ke Reeve."),
            pick(lang, "The answer may not fit what the customer meant. The history above helps you check.", "Jawabannya mungkin tidak sesuai maksud pelanggan. Riwayat di atas membantu Anda memeriksa."),
        ),
        Route::ToOwner { reason: OwnerReason::Refund, .. } => (
            pick(lang, "It promises nothing, so the money question stays with you.", "Isinya tidak menjanjikan apa pun, jadi urusan uang tetap di tangan Anda."),
            pick(lang, "Only you decide about money back. Neither answer promises it.", "Hanya Anda yang memutuskan soal uang kembali. Kedua jawaban tidak menjanjikannya."),
        ),
        Route::ToOwner { reason: OwnerReason::Complaint | OwnerReason::AngryTone, .. } => (
            pick(lang, "It promises nothing, so you keep time to reply yourself.", "Isinya tidak menjanjikan apa pun, jadi Anda punya waktu membalas sendiri."),
            pick(lang, "The customer sounds unhappy. A wrong tone can make it worse.", "Pelanggan terdengar tidak puas. Nada yang salah bisa memperburuk keadaan."),
        ),
        Route::ToOwner { .. } => (
            pick(lang, "It promises nothing, so you keep time to reply yourself.", "Isinya tidak menjanjikan apa pun, jadi Anda punya waktu membalas sendiri."),
            pick(lang, "The answers are general. The customer may still wait for your own reply.", "Jawabannya umum. Pelanggan mungkin masih menunggu balasan Anda sendiri."),
        ),
    };
    P2Template {
        name: CARD_NAME.to_string(),
        question: pick(lang, "How should we reply to this customer?", "Bagaimana kita membalas pelanggan ini?"),
        choices,
        reason,
        impact: pick(
            lang,
            &format!("The customer reads the answer you choose after a {minutes} minute pause in which you can still undo it."),
            &format!("Pelanggan membaca jawaban yang Anda pilih setelah jeda {minutes} menit, dan Anda masih bisa membatalkannya."),
        ),
        risk,
        cost: pick(
            lang,
            &format!("{MOCK_COST}. This is practice mode, nothing really goes out."),
            &format!("{MOCK_COST}. Ini mode latihan, tidak ada yang benar-benar terkirim."),
        ),
        explain_first: pick(
            lang,
            &format!("Reeve asks first because this is about {about}, and it may not answer that on its own. Pick one answer, or don't send. If nobody answers in 24 hours the request is declined and nothing is sent."),
            &format!("Reeve bertanya dulu karena ini soal {about}, dan Reeve tidak boleh menjawabnya sendiri. Pilih satu jawaban, atau jangan kirim. Jika tidak ada yang menjawab dalam 24 jam, permintaan ditolak dan tidak ada yang terkirim."),
        ),
        on_silence: OnSilence::Skip,
        silence_after: pick(lang, "24 hours: declined, nothing is sent", "24 jam: ditolak, tidak ada yang terkirim"),
        undo: Undo::Minutes(minutes),
    }
}

/// Problems with a card, in plain words. Empty means valid. The Auditor expects this to be empty
/// in both languages.
pub fn check_card(card: &RequestCard) -> Vec<String> {
    let t = &card.template;
    let mut bad = check(t);
    let want: Vec<String> = PICKS.iter().map(|p| p.label(card.lang)).collect();
    let labels: Vec<String> = t.choices.iter().map(|c| c.label.clone()).collect();
    if labels != want {
        bad.push("the options must be answer 1, answer 2, don't send, explain first".to_string());
    }
    if t.choices
        .iter()
        .any(|c| c.recommended && c.label == Pick::ExplainFirst.label(card.lang))
    {
        bad.push("explain first must never be the recommendation".to_string());
    }
    if t.on_silence == OnSilence::Proceed {
        bad.push("silence must never send a reply".to_string());
    }
    if card.suggestions[0].trim().is_empty()
        || card.suggestions[1].trim().is_empty()
        || card.suggestions[0] == card.suggestions[1]
    {
        bad.push("two different suggested answers".to_string());
    }
    if card.deadline != card.asked_at + DEADLINE_SECS {
        bad.push("the card must wait 24 hours".to_string());
    }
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
    for w in INTERNAL {
        if all.split(|c: char| !c.is_alphanumeric()).any(|x| x == w) {
            bad.push(format!("internal word: {w}"));
        }
    }
    bad
}

fn id_ok(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn note<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: u64,
    id: &str,
    action: &str,
) -> Result<(), CardError> {
    let trace = sha256_hex(
        canonical_json(&json!({"request": id, "action": action}))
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
        .map_err(CardError::Receipt)
}

/// The desk for customer request cards. It owns the [`AskDesk`] that sends.
#[derive(Debug)]
pub struct RequestCards {
    owner: String,
    version_hash: String,
    ask: AskDesk,
    cards: Vec<RequestCard>,
}

impl RequestCards {
    /// `owner` is the business alias (the same one the customer book uses). `version_hash` is the
    /// 64-character fingerprint of the workflow version that sends replies.
    pub fn new(owner: &str, version_hash: &str) -> Result<Self, CardError> {
        let parts = parts_for(owner, version_hash, "probe");
        IdempotencyKey::derive(&parts).map_err(|_| CardError::BadInput("owner or version"))?;
        Ok(RequestCards {
            owner: owner.trim().to_string(),
            version_hash: version_hash.to_string(),
            ask: AskDesk::new(),
            cards: Vec::new(),
        })
    }

    /// Removes this customer's cards: their name, words, history and the suggested answers, and a
    /// reply still waiting here (T-DP-945).
    pub(crate) fn erase_customer(&mut self, alias: &str) {
        self.ask.forget(alias);
        self.cards.retain(|c| c.customer_alias != alias);
    }

    pub(crate) fn holds_customer(&self, alias: &str) -> bool {
        self.cards.iter().any(|c| c.customer_alias == alias)
            || self
                .ask
                .pending()
                .iter()
                .any(|p| p.parts.tenant_alias == alias)
    }

    /// Every card, oldest first.
    pub fn cards(&self) -> &[RequestCard] {
        &self.cards
    }

    pub fn get(&self, request_id: &str) -> Option<&RequestCard> {
        self.cards.iter().find(|c| c.request_id == request_id)
    }

    /// Ids of the cards still waiting.
    pub fn open_ids(&self) -> Vec<&str> {
        self.cards
            .iter()
            .filter(|c| c.state == CardState::Open)
            .map(|c| c.request_id.as_str())
            .collect()
    }

    /// Make the card for one request. `route` is what the reply routing decided; `facts` are the
    /// facts the Validator checks the two suggested answers against.
    #[allow(clippy::too_many_arguments)]
    pub fn open<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        book: &CustomerBook,
        facts: &Facts,
        req: &Request<'_>,
        route: &Route,
    ) -> Result<Opened, CardError> {
        let at = now.ok_or(CardError::ClockUnavailable)?;
        if !id_ok(req.request_id) {
            return Err(CardError::BadInput("request id"));
        }
        if self.get(req.request_id).is_some() {
            return Ok(Opened::AlreadyOpen);
        }
        if !needs_card(route) {
            return Ok(Opened::NoCardNeeded);
        }
        // Cards live in memory only. The ledger remembers what the owner already decided, so a
        // request that comes in again after a restart does not ask the owner a second time. If the
        // ledger cannot be read, nothing is opened.
        if let Some(state) = closed_in_ledger(
            ledger,
            req.customer_alias,
            &self.version_hash,
            req.request_id,
        )? {
            return Ok(Opened::AlreadyAnswered(state));
        }
        let record = book
            .get(&self.owner, req.customer_alias)
            .map_err(CardError::Customer)?;
        let mut notes: Vec<_> = record.notes.iter().collect();
        notes.sort_by_key(|a| std::cmp::Reverse(a.added_at));
        let history = notes
            .into_iter()
            .take(MAX_HISTORY)
            .map(|n| HistoryLine {
                at: n.added_at,
                quoted: clean(&n.quoted_text, MAX_SHOWN),
            })
            .collect();
        let first = match route {
            Route::Draft { answer, .. } => labelled(answer, req.lang),
            Route::ToOwner { .. } => labelled(&holding_reply(req.lang), req.lang),
        };
        let suggestions = [first, second_answer(req.lang)];
        let run_id = run_id_for(req.request_id);
        let stamp = wib_timestamp(at as i64);
        for text in &suggestions {
            Gate::new(facts)
                .check(ledger, scanner, &stamp, &run_id, text)
                .map_err(|e| match e {
                    GateError::Failed(codes) => CardError::DraftBlocked(codes),
                    other => CardError::Gate(other),
                })?;
        }
        let card = RequestCard {
            request_id: req.request_id.to_string(),
            lang: req.lang,
            customer_alias: req.customer_alias.to_string(),
            customer: clean(&record.display_name, MAX_SHOWN),
            said: clean(req.text, MAX_SHOWN),
            history,
            suggestions,
            template: build_template(route, req.lang),
            asked_at: at,
            deadline: at + DEADLINE_SECS,
            state: CardState::Open,
            route_code: route_code(route).to_string(),
        };
        let bad = check_card(&card);
        if !bad.is_empty() {
            return Err(CardError::BadInput("card text"));
        }
        note(
            ledger,
            scanner,
            at,
            req.request_id,
            &format!("request_card_opened:{}", card.route_code),
        )?;
        self.cards.push(card);
        Ok(Opened::Card)
    }

    /// Decline every open card whose 24 hours are over. Returns the ids that were declined.
    pub fn sweep<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
    ) -> Result<Vec<String>, CardError> {
        let at = now.ok_or(CardError::ClockUnavailable)?;
        let mut declined = Vec::new();
        for c in self.cards.iter_mut() {
            if c.state == CardState::Open && at >= c.deadline {
                note(
                    ledger,
                    scanner,
                    at,
                    &c.request_id,
                    "request_card_declined_24h",
                )?;
                c.state = CardState::Declined;
                declined.push(c.request_id.clone());
            }
        }
        Ok(declined)
    }

    /// Record the owner's (or a manager's) answer. A role that may not decide changes nothing.
    #[allow(clippy::too_many_arguments)]
    pub fn answer<S: Store>(
        &mut self,
        outbox: &mut Outbox,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        role: Role,
        request_id: &str,
        choice: Pick,
    ) -> Result<Picked, CardError> {
        let at = now.ok_or(CardError::ClockUnavailable)?;
        if !role.may_decide() {
            return Err(CardError::WrongRole(role));
        }
        let i = self
            .cards
            .iter()
            .position(|c| c.request_id == request_id)
            .ok_or(CardError::NoSuchCard)?;
        if self.cards[i].state != CardState::Open {
            return Err(CardError::Closed(self.cards[i].state));
        }
        if at >= self.cards[i].deadline {
            note(ledger, scanner, at, request_id, "request_card_declined_24h")?;
            self.cards[i].state = CardState::Declined;
            return Err(CardError::Expired);
        }
        if at < self.cards[i].asked_at {
            return Err(CardError::ClockUnavailable);
        }
        match choice {
            Pick::ExplainFirst => Ok(Picked::Explained(
                self.cards[i].template.explain_first.clone(),
            )),
            Pick::DontSend => {
                note(ledger, scanner, at, request_id, "request_card_not_sent")?;
                self.drop_waiting_item(outbox, ledger, scanner, at, i);
                self.cards[i].state = CardState::NotSent;
                Ok(Picked::NotSent)
            }
            Pick::First | Pick::Second => {
                let n = usize::from(choice == Pick::Second);
                let text = self.cards[i].suggestions[n].clone();
                let lang = self.cards[i].lang;
                let run_id = run_id_for(request_id);
                let alias = self.cards[i].customer_alias.clone();
                let parts = parts_for(&alias, &self.version_hash, request_id);
                let recipient = pick(lang, "the customer", "pelanggan");
                let subject = pick(lang, "your reply", "balasan Anda");
                let submit = Submit {
                    run_id: &run_id,
                    parts,
                    text: &text,
                    supplied_key: None,
                    level: Level::Ask,
                    unusual: false,
                    lang,
                    subject: &subject,
                    recipient: &recipient,
                };
                // An earlier pick that did not get through must not leave its text behind: the
                // card the desk holds is always for the answer picked now.
                self.drop_waiting_item(outbox, ledger, scanner, at, i);
                let key = match self
                    .ask
                    .submit(outbox, ledger, scanner, Some(at), &submit)
                    .map_err(CardError::Outbox)?
                {
                    Submitted::Asked(k) | Submitted::AlreadyAsked(k) => k,
                    Submitted::Countdown(q) => {
                        // The message is already staged (it has its own receipt), so the card is
                        // closed as Sent first. The note below is best effort.
                        self.cards[i].state = CardState::Sent;
                        let _ = note(ledger, scanner, at, request_id, "request_card_sent");
                        return Ok(Picked::Staged(q));
                    }
                };
                match self
                    .ask
                    .answer(outbox, ledger, scanner, Some(at), &key, Answer::SendIt)
                    .map_err(CardError::Desk)?
                {
                    Answered::Staged(q) => {
                        // Staged means it goes out in 10 minutes unless undone. From here the
                        // card must say Sent, even if the note below cannot be written: the
                        // staged receipt is already in the ledger and shows the same.
                        self.cards[i].state = CardState::Sent;
                        let _ = note(ledger, scanner, at, request_id, "request_card_sent");
                        Ok(Picked::Staged(q))
                    }
                    Answered::NotSent | Answered::Explained(_) => Err(CardError::NoSuchCard),
                }
            }
        }
    }
}

impl RequestCards {
    /// Close the question the ask desk holds for this request, if any, as "Don't send". Nothing
    /// is staged. A card with no waiting question is left alone.
    fn drop_waiting_item<S: Store>(
        &mut self,
        outbox: &mut Outbox,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: u64,
        card: usize,
    ) {
        let card = &self.cards[card];
        let parts = parts_for(&card.customer_alias, &self.version_hash, &card.request_id);
        if let Ok(key) = IdempotencyKey::derive(&parts) {
            if self.ask.is_open(&key) {
                let _ = self
                    .ask
                    .answer(outbox, ledger, scanner, Some(now), &key, Answer::DontSend);
            }
        }
    }
}

/// What the ledger says about this request: the closing state, if the owner already decided or
/// the message was already staged. `Err` when the ledger cannot be read.
fn closed_in_ledger<S: Store>(
    ledger: &Ledger<S>,
    customer_alias: &str,
    version_hash: &str,
    request_id: &str,
) -> Result<Option<CardState>, CardError> {
    let key = IdempotencyKey::derive(&parts_for(customer_alias, version_hash, request_id))
        .map_err(|_| CardError::BadInput("request id"))?;
    if staged_in_ledger(ledger, &key).map_err(CardError::Outbox)? {
        return Ok(Some(CardState::Sent));
    }
    let entries = ledger
        .store()
        .entries()
        .map_err(|_| CardError::Outbox(OutboxError::LedgerUntrusted))?;
    let mut found = None;
    for e in &entries {
        let f = e.fields();
        let text_of = |k: &str| f.get(k).and_then(|v| v.as_str());
        if text_of("kind") != Some("decision")
            || text_of("agent") != Some(AGENT)
            || text_of("conversation_id") != Some(request_id)
        {
            continue;
        }
        let state = match text_of("action") {
            Some("request_card_sent") => CardState::Sent,
            Some("request_card_not_sent") => CardState::NotSent,
            Some("request_card_declined_24h") => CardState::Declined,
            _ => continue,
        };
        if state == CardState::Sent {
            return Ok(Some(state));
        }
        found.get_or_insert(state);
    }
    Ok(found)
}

fn run_id_for(request_id: &str) -> String {
    format!("card-{request_id}")
}

/// The message goes to the customer in these parts, and their STOP holds it.
fn parts_for(customer_alias: &str, version_hash: &str, request_id: &str) -> KeyParts {
    KeyParts {
        workflow_id: format!("request-{request_id}"),
        version_hash: version_hash.to_string(),
        tenant_alias: customer_alias.trim().to_string(),
        action_class: ActionClass::OutboundMessage,
        due_slot: "2000-01".to_string(),
    }
}

fn route_code(route: &Route) -> &'static str {
    match route {
        Route::Draft {
            topic: Topic::Price,
            ..
        } => "price",
        Route::Draft { .. } => "draft",
        Route::ToOwner { reason, .. } => match reason {
            OwnerReason::Refund => "refund",
            OwnerReason::Complaint => "complaint",
            OwnerReason::AngryTone => "angry",
            OwnerReason::NoMatch => "no_match",
            OwnerReason::Unclear => "unclear",
            OwnerReason::OrderInText => "order",
            OwnerReason::BadText => "bad_text",
            OwnerReason::OtherLanguage => "other_language",
        },
    }
}
