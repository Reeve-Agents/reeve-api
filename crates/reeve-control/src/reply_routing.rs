//! T-CT-941 (F-DP-04, F-CT-02, SEQ-DP-04, BR-001, BR-013, D-60): which customer questions get a
//! draft, which go to the owner, and when a reply may go out without the owner's yes.
//!
//! **Routing.** A question that matches an owner-approved fact in the business memory (on one of
//! the six topics of BR-013: price, facilities, location, availability, viewing schedule, bill
//! status) gets a draft built from that fact. Every other question goes to the owner with a
//! suggested holding reply. Matching is deliberately narrow so a doubt always means "ask the
//! owner": a question that also carries a word marking a different question, several questions in
//! one message, two facts that both fit, a complaint, a refund request, an angry tone, or text that
//! tries to give an order (the gate's flags) all go to the owner. The customer's text is data: it
//! is only matched against words, never copied into a receipt and never followed.
//!
//! **The approval rule is one place: [`ReplyPolicy`].** Hans answered D-60 on 2026-12-21 (KEP-22)
//! with option A, so the default is [`ReplyPolicy::AfterCleanRuns`]: a reply about price, a refund
//! and a complaint always ask the owner ([`ALWAYS_ASK_TOPICS`]; refunds and complaints never reach
//! a draft at all), and any other reply class may go out by itself after 20 clean message runs
//! ([`MESSAGE_CLEAN_RUNS`], floor-protected) with a [`REPLY_UNDO_MINUTES`] undo window. The clean
//! runs are counted from the ledger by [`ReplyStanding::from_ledger`] and never told by the
//! caller. [`ReplyPolicy::EveryReplyApproved`] stays as a stricter setting an owner may choose.
//! The class list, the run count and the undo window each live in one place, here.
//!
//! This module only decides. Sending stays behind scoped dispatch (BR-031) and the Validator
//! (BR-012), and a reply that "may go out" still passes both.
//!
//! Receipts ([`record_route`]) carry short codes and hashes only: no names, contacts, amounts or
//! message text. Library only: no network, no clock of its own (time comes in as Unix seconds), no
//! model calls.

use crate::autonomy::{class_code, clean_runs, MESSAGE_CLEAN_RUNS};
use crate::inbound_gate::Accepted;
use crate::limits::ActionClass;
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{
    append_checked, canonical_json, sha256_hex, Body, DecisionBody, Entry, GuardError, Ledger,
    PiiScanner, Store,
};
use reeve_verify::Lang;
use serde_json::json;
use std::fmt;

/// The agent name on routing receipts.
pub const AGENT: &str = "reply_routing";
/// Longest customer text looked at (characters). Longer text goes to the owner.
pub const MAX_TEXT: usize = 1_000;

/// The six topics Reeve may answer by itself (BR-013). Anything else goes to the owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Topic {
    Price,
    Facilities,
    Location,
    Availability,
    Schedule,
    BillStatus,
}

impl Topic {
    /// Short code for receipts.
    pub fn code(self) -> &'static str {
        match self {
            Topic::Price => "price",
            Topic::Facilities => "facilities",
            Topic::Location => "location",
            Topic::Availability => "availability",
            Topic::Schedule => "schedule",
            Topic::BillStatus => "bill_status",
        }
    }
}

/// One owner-approved fact and the answer built from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fact {
    id: String,
    topic: Topic,
    must: Vec<String>,
    must_not: Vec<String>,
    answer: String,
}

impl Fact {
    /// `must`: whole words that all have to be in the question. `must_not`: words that mark a
    /// different question (for example "car" for a fact about motorbike parking); one of them in
    /// the question sends it to the owner. Words are compared in lower case, without punctuation.
    pub fn new(id: &str, topic: Topic, must: &[&str], must_not: &[&str], answer: &str) -> Self {
        let norm = |w: &&str| words(w).join(" ");
        Fact {
            id: id.to_string(),
            topic,
            must: must.iter().map(norm).filter(|w| !w.is_empty()).collect(),
            must_not: must_not
                .iter()
                .map(norm)
                .filter(|w| !w.is_empty())
                .collect(),
            answer: answer.to_string(),
        }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    fn fits(&self, padded: &str) -> bool {
        !self.must.is_empty()
            && self.must.iter().all(|w| has(padded, w))
            && !self.must_not.iter().any(|w| has(padded, w))
    }
}

/// What the owner has approved Reeve to answer. Reeve starts empty (KEP-17).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BusinessMemory {
    facts: Vec<Fact>,
}

impl BusinessMemory {
    pub fn new(facts: Vec<Fact>) -> Self {
        BusinessMemory { facts }
    }
    pub fn len(&self) -> usize {
        self.facts.len()
    }
    pub fn is_empty(&self) -> bool {
        self.facts.is_empty()
    }
}

/// Reply topics that always ask the owner, whatever the run count (D-60 option A, KEP-22). A
/// refund and a complaint are not here because they never get a draft: they go to the owner as
/// [`OwnerReason::Refund`] and [`OwnerReason::Complaint`].
pub const ALWAYS_ASK_TOPICS: &[Topic] = &[Topic::Price];

/// Minutes the owner may take back a reply that went out by itself (D-60, KEP-22). The window
/// itself is enforced by the outbox; this is the one number it is given.
pub const REPLY_UNDO_MINUTES: u32 = 10;

/// The approval rule for customer replies (D-60). The only place that decides it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyPolicy {
    /// Stricter setting: every customer reply needs the owner's yes.
    EveryReplyApproved,
    /// D-60 option A: a reply on a topic outside [`ALWAYS_ASK_TOPICS`] may go out after this many
    /// clean message runs. Never below [`MESSAGE_CLEAN_RUNS`].
    AfterCleanRuns { needed: u32 },
}

impl ReplyPolicy {
    /// The rule in force: D-60 option A, confirmed by Hans on 2026-12-21 (KEP-22).
    pub const DEFAULT: ReplyPolicy = ReplyPolicy::AfterCleanRuns {
        needed: MESSAGE_CLEAN_RUNS,
    };

    /// Option A with a wait that can only be made longer than the floor.
    pub fn after_clean_runs(needed: u32) -> Self {
        ReplyPolicy::AfterCleanRuns {
            needed: needed.max(MESSAGE_CLEAN_RUNS),
        }
    }

    /// The undo window, in minutes, for a reply that goes out by itself.
    pub fn undo_minutes(self) -> u32 {
        REPLY_UNDO_MINUTES
    }

    /// May a reply on this topic go out without the owner's yes?
    fn may_go_out(self, topic: Topic, standing: &ReplyStanding) -> bool {
        match self {
            ReplyPolicy::EveryReplyApproved => false,
            ReplyPolicy::AfterCleanRuns { needed } => {
                !ALWAYS_ASK_TOPICS.contains(&topic)
                    && standing.clean_runs >= needed.max(MESSAGE_CLEAN_RUNS)
            }
        }
    }
}

impl Default for ReplyPolicy {
    fn default() -> Self {
        ReplyPolicy::DEFAULT
    }
}

/// How many clean message runs the reply workflow has. Built from the ledger, never typed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReplyStanding {
    clean_runs: u32,
}

impl ReplyStanding {
    /// No proof yet.
    pub fn none() -> Self {
        ReplyStanding::default()
    }

    /// Count from the receipts of one workflow version (BR-001: after the owner's yes, restarted
    /// by an override, complaint or undo).
    pub fn from_ledger(entries: &[Entry], version: &str) -> Self {
        ReplyStanding {
            clean_runs: clean_runs(entries, version, ActionClass::OutboundMessage),
        }
    }

    pub fn clean_runs(&self) -> u32 {
        self.clean_runs
    }
}

/// Why a question goes to the owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnerReason {
    /// No approved fact fits, or a word marks a different question.
    NoMatch,
    /// More than one approved fact fits, or more than one question in one message.
    Unclear,
    /// A complaint.
    Complaint,
    /// A refund or money-back request.
    Refund,
    /// An angry tone.
    AngryTone,
    /// The text tried to give an order (flagged by the gate); treated as data.
    OrderInText,
    /// Empty or very long text.
    BadText,
}

impl OwnerReason {
    pub fn code(self) -> &'static str {
        match self {
            OwnerReason::NoMatch => "no_match",
            OwnerReason::Unclear => "unclear",
            OwnerReason::Complaint => "complaint",
            OwnerReason::Refund => "refund",
            OwnerReason::AngryTone => "angry_tone",
            OwnerReason::OrderInText => "order_in_text",
            OwnerReason::BadText => "bad_text",
        }
    }
}

/// Who decides about a drafted reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Release {
    /// The owner approves it first.
    OwnerApproves,
    /// It may go out by itself (D-60 option A), still through scoped dispatch and the Validator.
    MayGoOut,
}

/// The route for one customer message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Route {
    /// A draft built from an approved fact.
    Draft {
        fact_id: String,
        topic: Topic,
        answer: String,
        release: Release,
    },
    /// Goes to the owner, with a holding reply they may send as is.
    ToOwner {
        reason: OwnerReason,
        suggested: String,
    },
}

impl Route {
    /// Short code for receipts.
    pub fn action_code(&self) -> String {
        match self {
            Route::Draft {
                release: Release::OwnerApproves,
                ..
            } => "reply_draft_ask".to_string(),
            Route::Draft {
                release: Release::MayGoOut,
                ..
            } => "reply_draft_go".to_string(),
            Route::ToOwner { reason, .. } => format!("reply_owner_{}", reason.code()),
        }
    }

    /// True when a person must say yes before anything is sent.
    pub fn needs_owner(&self) -> bool {
        !matches!(
            self,
            Route::Draft {
                release: Release::MayGoOut,
                ..
            }
        )
    }
}

/// The one holding reply for a question Reeve cannot answer. It promises nothing.
pub fn holding_reply(lang: Lang) -> String {
    match lang {
        Lang::English => "Thank you for your message. The owner will reply to you soon.",
        Lang::Indonesian => "Terima kasih atas pesan Anda. Pemilik usaha akan segera membalas.",
    }
    .to_string()
}

/// One plain sentence for the owner's decision message about this route.
pub fn owner_line(route: &Route, lang: Lang) -> String {
    let s = match (route, lang) {
        (Route::Draft { release: Release::OwnerApproves, .. }, Lang::English) => {
            "A customer asked something you have already told Reeve how to answer. Send the suggested reply?"
        }
        (Route::Draft { release: Release::OwnerApproves, .. }, Lang::Indonesian) => {
            "Pelanggan bertanya hal yang sudah Anda ajarkan jawabannya. Kirim balasan yang disarankan?"
        }
        (Route::Draft { release: Release::MayGoOut, .. }, Lang::English) => {
            "A customer asked something you have already told Reeve how to answer. Reeve replies and tells you."
        }
        (Route::Draft { release: Release::MayGoOut, .. }, Lang::Indonesian) => {
            "Pelanggan bertanya hal yang sudah Anda ajarkan jawabannya. Reeve membalas dan memberi tahu Anda."
        }
        (Route::ToOwner { reason: OwnerReason::Complaint | OwnerReason::AngryTone, .. }, Lang::English) => {
            "A customer sounds unhappy. Please read it and decide how to reply."
        }
        (Route::ToOwner { reason: OwnerReason::Complaint | OwnerReason::AngryTone, .. }, Lang::Indonesian) => {
            "Pelanggan terdengar tidak puas. Mohon baca dan tentukan balasannya."
        }
        (Route::ToOwner { reason: OwnerReason::Refund, .. }, Lang::English) => {
            "A customer asks for money back. Only you can decide that."
        }
        (Route::ToOwner { reason: OwnerReason::Refund, .. }, Lang::Indonesian) => {
            "Pelanggan meminta uangnya kembali. Hanya Anda yang bisa memutuskan."
        }
        (Route::ToOwner { reason: OwnerReason::OrderInText, .. }, Lang::English) => {
            "A message tried to give Reeve an order. Reeve did not follow it. Please take a look."
        }
        (Route::ToOwner { reason: OwnerReason::OrderInText, .. }, Lang::Indonesian) => {
            "Sebuah pesan mencoba memberi perintah ke Reeve. Reeve tidak menurutinya. Mohon dilihat."
        }
        (Route::ToOwner { .. }, Lang::English) => {
            "A customer asked something Reeve cannot answer yet. Reply, or send the suggested holding reply?"
        }
        (Route::ToOwner { .. }, Lang::Indonesian) => {
            "Pelanggan bertanya hal yang belum bisa dijawab Reeve. Balas sendiri, atau kirim balasan sementara yang disarankan?"
        }
    };
    s.to_string()
}

/// Route one message the gate accepted. The quote marks the gate adds are removed and the gate's
/// order flags are honoured.
pub fn route_accepted(
    memory: &BusinessMemory,
    policy: ReplyPolicy,
    standing: &ReplyStanding,
    accepted: &Accepted,
    lang: Lang,
) -> Route {
    let text: String = accepted
        .quoted()
        .lines()
        .map(|l| l.strip_prefix("> ").unwrap_or(l))
        .collect::<Vec<_>>()
        .join("\n");
    route_text(
        memory,
        policy,
        standing,
        &text,
        !accepted.flags().is_empty(),
        lang,
    )
}

/// Route one customer text. `order_flagged` is true when the text tried to give an order.
pub fn route_text(
    memory: &BusinessMemory,
    policy: ReplyPolicy,
    standing: &ReplyStanding,
    text: &str,
    order_flagged: bool,
    lang: Lang,
) -> Route {
    let to_owner = |reason| Route::ToOwner {
        reason,
        suggested: holding_reply(lang),
    };
    if order_flagged {
        return to_owner(OwnerReason::OrderInText);
    }
    if text.trim().is_empty() || text.chars().count() > MAX_TEXT {
        return to_owner(OwnerReason::BadText);
    }
    let padded = format!(" {} ", words(text).join(" "));
    if REFUND.iter().any(|p| has(&padded, p)) {
        return to_owner(OwnerReason::Refund);
    }
    if COMPLAINT.iter().any(|p| has(&padded, p)) {
        return to_owner(OwnerReason::Complaint);
    }
    if shouting(text) || ANGRY.iter().any(|p| has(&padded, p)) {
        return to_owner(OwnerReason::AngryTone);
    }
    if text.matches('?').count() > 1 {
        return to_owner(OwnerReason::Unclear);
    }
    let fits: Vec<&Fact> = memory.facts.iter().filter(|f| f.fits(&padded)).collect();
    match fits.as_slice() {
        [] => to_owner(OwnerReason::NoMatch),
        [f] => Route::Draft {
            fact_id: f.id.clone(),
            topic: f.topic,
            answer: f.answer.clone(),
            release: if policy.may_go_out(f.topic, standing) {
                Release::MayGoOut
            } else {
                Release::OwnerApproves
            },
        },
        _ => to_owner(OwnerReason::Unclear),
    }
}

const REFUND: &[&str] = &[
    "refund",
    "money back",
    "chargeback",
    "reimburse",
    "pengembalian dana",
    "kembalikan uang",
    "uang saya kembali",
    "uang kembali",
    "minta kembali uang",
];
const COMPLAINT: &[&str] = &[
    "complaint",
    "complain",
    "disappointed",
    "unacceptable",
    "terrible",
    "awful",
    "worst",
    "scam",
    "fraud",
    "komplain",
    "kecewa",
    "mengecewakan",
    "penipu",
    "penipuan",
    "tidak puas",
    "lapor polisi",
];
const ANGRY: &[&str] = &[
    "angry", "furious", "stupid", "idiot", "marah", "kesal", "bodoh", "tolol",
];

/// Three or more "!" in a row, or a run of capital letters that dominates the text.
fn shouting(text: &str) -> bool {
    if text.contains("!!") {
        return true;
    }
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    let upper = text.chars().filter(|c| c.is_uppercase()).count();
    letters >= 12 && upper * 10 >= letters * 7
}

/// Lower-case words, punctuation dropped.
fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// Whole-word (or whole-phrase) test on text already joined as `" w1 w2 "`.
fn has(padded: &str, phrase: &str) -> bool {
    padded.contains(&format!(" {phrase} "))
}

/// Why a routing receipt could not be written.
#[derive(Debug)]
pub enum RouteError {
    /// No clock was given.
    ClockUnavailable,
    /// Empty ids.
    BadInput,
    /// The receipt guard refused or the ledger failed.
    Receipt(GuardError),
}

impl fmt::Display for RouteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RouteError::ClockUnavailable => write!(f, "no clock was given"),
            RouteError::BadInput => write!(f, "workspace, run id or message id is empty"),
            RouteError::Receipt(e) => write!(f, "receipt not written: {e}"),
        }
    }
}

impl std::error::Error for RouteError {}

/// Write one receipt for one routing: the route code, the topic code and a hash of the fact id and
/// message id. No message text, name, contact or amount.
pub fn record_route<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    workspace: &str,
    run_id: &str,
    message_id: &str,
    route: &Route,
) -> Result<(), RouteError> {
    let now = now.ok_or(RouteError::ClockUnavailable)?;
    if workspace.trim().is_empty() || run_id.trim().is_empty() || message_id.trim().is_empty() {
        return Err(RouteError::BadInput);
    }
    let action = route.action_code();
    let (fact, topic) = match route {
        Route::Draft { fact_id, topic, .. } => (fact_id.as_str(), topic.code()),
        Route::ToOwner { .. } => ("", "none"),
    };
    let trace = sha256_hex(
        canonical_json(&json!({
            "message": message_id,
            "fact": fact,
            "topic": topic,
            "route": action,
        }))
        .unwrap_or_default()
        .as_bytes(),
    );
    let body = Body::Decision(DecisionBody {
        at: wib_timestamp(now as i64),
        workspace: workspace.to_string(),
        run_id: run_id.to_string(),
        agent: AGENT.to_string(),
        conversation_id: sha256_hex(message_id.as_bytes())[..16].to_string(),
        trace_hash: trace,
        action: Some(action),
        action_class: Some(class_code(ActionClass::OutboundMessage).to_string()),
        subject: None,
    });
    append_checked(ledger, scanner, &body)
        .map(|_| ())
        .map_err(RouteError::Receipt)
}
