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
//! The class list, the run count and the undo window each live in one place, here. A draft that
//! states an amount of money counts as a price reply, whatever its topic says ([`subject_of`]).
//!
//! **The hold and the undo.** A reply that may go out by itself is not sent at once. It reaches the
//! outbox only through [`stage_auto_reply`], which reads the standing again from the ledger and
//! refuses refunds, complaints and anything that is not a may-go-out draft. It then waits the
//! undo window of the outbox (10 minutes, BR-003, equal to [`REPLY_UNDO_MINUTES`]). [`undo_held_reply`]
//! inside the window cancels the send and records an undo run, so the clean-run count starts
//! again. After the window the reply leaves only through scoped dispatch (BR-031) and the
//! Validator (BR-012). The 24-hour owner approval hold is a different step and is not used here.
//!
//! Receipts ([`record_route`]) carry short codes and hashes only: no names, contacts, amounts or
//! message text. Library only: no network, no clock of its own (time comes in as Unix seconds), no
//! model calls.

use crate::autonomy::{
    class_code, clean_runs, record_run, AutonomyError, RunOutcome, MESSAGE_CLEAN_RUNS,
};
use crate::inbound_gate::Accepted;
use crate::limits::{ActionClass, Level};
use crate::outbox::{
    undo_run_id, IdempotencyKey, ItemStatus, KeyParts, Origin, Outbox, OutboxError, Queued,
    StageRequest, UndoRefused, Undone, UNDO_WINDOW_SECS,
};
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{
    append_checked, canonical_json, sha256_hex, short_id, Body, DecisionBody, Entry, GuardError,
    Ledger, PiiScanner, Store,
};
use reeve_verify::figures::{figures_in, Kind as FigureKind};
use reeve_verify::validator::rupiah_in;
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
    /// A copy with one more fact (T-DP-950). A fact with an id already here is not added twice.
    pub fn with_fact(&self, fact: Fact) -> BusinessMemory {
        let mut facts = self.facts.clone();
        if !facts.iter().any(|f| f.id() == fact.id()) {
            facts.push(fact);
        }
        BusinessMemory { facts }
    }
    /// True when a fact with this id is already approved.
    pub fn knows(&self, id: &str) -> bool {
        self.facts.iter().any(|f| f.id() == id)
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

    /// Who decides about a reply on this subject. The refund, complaint and angry-tone subjects
    /// ask the owner under every policy, so a later change to the router cannot open them. The
    /// router never gives a draft for them; this is the second lock.
    ///
    /// This follows the general rule Hans set for D-61 (KEP-22, 2026-12-21): a crucial action
    /// always asks (money leaving, something that cannot be undone, a promise to a customer or a
    /// legal matter, or something different from past clean runs); a settled routine step inside
    /// the approved workflow may run without asking. A refund is always crucial. A reply on these
    /// subjects is a promise or a dispute, so no run count opens it.
    pub fn release(self, subject: ReplySubject, standing: &ReplyStanding) -> Release {
        let topic = match subject {
            ReplySubject::Refund | ReplySubject::Complaint | ReplySubject::AngryTone => {
                return Release::OwnerApproves
            }
            ReplySubject::Topic(t) => t,
        };
        let may_go = match self {
            ReplyPolicy::EveryReplyApproved => false,
            ReplyPolicy::AfterCleanRuns { needed } => {
                !ALWAYS_ASK_TOPICS.contains(&topic)
                    && standing.clean_runs >= needed.max(MESSAGE_CLEAN_RUNS)
            }
        };
        if may_go {
            Release::MayGoOut
        } else {
            Release::OwnerApproves
        }
    }
}

/// What a customer reply is about, for the approval rule. Refund and complaint are subjects of
/// their own, and so is an angry tone, so [`ReplyPolicy::release`] can refuse them by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplySubject {
    Topic(Topic),
    Refund,
    Complaint,
    AngryTone,
}

/// What a drafted reply is about. A reply that states an amount of money is about price, whatever
/// topic its fact was filed under, so a price never goes out without the owner's yes (D-60).
pub fn subject_of(topic: Topic, text: &str) -> ReplySubject {
    ReplySubject::Topic(if states_amount(text) {
        Topic::Price
    } else {
        topic
    })
}

/// True when a text seems to state an amount of money. Wider than the Validator's `rupiah_in`, which
/// has to read the amount: here a doubt only means that the owner is asked.
fn states_amount(text: &str) -> bool {
    const MONEY: &[&str] = &[
        "rp", "idr", "rupiah", "ribu", "juta", "jt", "thousand", "million", "usd", "dollar",
        "dollars", "eur", "euro", "euros", "sgd", "myr",
    ];
    if !rupiah_in(text).is_empty()
        || figures_in(text).iter().any(|f| {
            matches!(
                f.kind,
                FigureKind::Money | FigureKind::Currency | FigureKind::Percent
            )
        })
        || text.contains(['$', '\u{20ac}', '\u{a3}', '\u{a5}'])
    {
        return true;
    }
    let text = text.to_lowercase();
    // Runs of digits (with the dots and commas inside them) and runs of letters.
    let mut runs: Vec<String> = Vec::new();
    let mut open = false;
    for c in text.chars() {
        let number = c.is_ascii_digit();
        let joins = runs.last().filter(|_| open).is_some_and(|run| {
            if run.starts_with(|f: char| f.is_ascii_digit()) {
                number || matches!(c, '.' | ',')
            } else {
                c.is_alphabetic()
            }
        });
        match runs.last_mut() {
            Some(run) if joins => run.push(c),
            _ if number || c.is_alphabetic() => runs.push(c.to_string()),
            _ => {
                open = false;
                continue;
            }
        }
        open = true;
    }
    runs.iter().enumerate().any(|(i, run)| {
        if MONEY.contains(&run.as_str()) {
            return true;
        }
        let run = run.trim_end_matches(['.', ',']);
        if !run.starts_with(|c: char| c.is_ascii_digit()) {
            return false;
        }
        let parts: Vec<&str> = run.split(['.', ',']).collect();
        let grouped = parts.len() > 1 && parts[1..].iter().all(|p| p.len() == 3);
        let round = run.len() >= 5 && run.ends_with("000");
        grouped || round || matches!(runs.get(i + 1).map(String::as_str), Some("k" | "rb"))
    })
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
    /// The question is in a language Reeve does not write in (T-DP-946): only English and
    /// Indonesian.
    OtherLanguage,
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
            OwnerReason::OtherLanguage => "other_language",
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
            release: policy.release(subject_of(f.topic, &f.answer), standing),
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
pub(crate) fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// Whole-word (or whole-phrase) test on text already joined as `" w1 w2 "`.
pub(crate) fn has(padded: &str, phrase: &str) -> bool {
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
        conversation_id: short_id(&sha256_hex(message_id.as_bytes()), 16),
        trace_hash: trace,
        action: Some(action),
        action_class: Some(class_code(ActionClass::OutboundMessage).to_string()),
        subject: None,
    });
    append_checked(ledger, scanner, &body)
        .map(|_| ())
        .map_err(RouteError::Receipt)
}

// --- the hold and the undo (D-60 option A, KEP-22) ---

// The outbox owns the one undo window (BR-003). The reply rule and the outbox must name the same
// number of minutes, so a change in one is caught here at build time.
const _: () = assert!(UNDO_WINDOW_SECS == REPLY_UNDO_MINUTES as u64 * 60);

/// Why a reply was not queued to go out by itself.
#[derive(Debug)]
pub enum ReplyStageError {
    /// The route is not a draft that may go out by itself. Refund, complaint and every route to
    /// the owner end here; so does a draft that waits for the owner's yes.
    NotAnAutoReply,
    /// Only the outbound message class may use this path.
    WrongClass,
    /// The text is not the approved draft word for word.
    TextIsNotTheDraft,
    /// The ledger could not be read.
    LedgerUnreadable,
    /// The ledger no longer shows enough clean runs for this policy. The route was stale.
    NotEnoughCleanRuns,
    /// The outbox refused it (no validation receipt, clock, receipt write failed).
    Outbox(OutboxError),
}

impl fmt::Display for ReplyStageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReplyStageError::NotAnAutoReply => write!(f, "this reply needs the owner first"),
            ReplyStageError::WrongClass => write!(f, "not an outbound message"),
            ReplyStageError::TextIsNotTheDraft => write!(f, "the text is not the approved draft"),
            ReplyStageError::LedgerUnreadable => write!(f, "the ledger could not be read"),
            ReplyStageError::NotEnoughCleanRuns => write!(f, "not enough clean runs yet"),
            ReplyStageError::Outbox(e) => write!(f, "the outbox refused it: {e}"),
        }
    }
}

impl std::error::Error for ReplyStageError {}

/// Hold a reply that may go out by itself for the undo window ([`REPLY_UNDO_MINUTES`]).
///
/// This is the only way a reply from [`route_text`] reaches the outbox. It checks again, from the
/// ledger and not from the route, that the policy still lets this reply go: a stale route cannot
/// open a reply that now needs the owner. A refund or a complaint never has a
/// [`Release::MayGoOut`] route, and [`ReplyPolicy::release`] refuses them by name as well. The
/// reply then waits in the outbox; after the window it leaves only through scoped dispatch
/// (`dispatch_due_in_scope`, BR-031) and the Validator (BR-012). The text must have passed the
/// validation gate for this run, as for any queued message.
#[allow(clippy::too_many_arguments)]
pub fn stage_auto_reply<S: Store>(
    outbox: &mut Outbox,
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    policy: ReplyPolicy,
    route: &Route,
    run_id: &str,
    parts: KeyParts,
    text: &str,
) -> Result<Queued, ReplyStageError> {
    stage_auto_reply_once(
        outbox, ledger, scanner, now, policy, route, run_id, parts, text, None,
    )
}

/// [`stage_auto_reply`], staged once per `reference` when there is one (an opaque id of the
/// incoming question), not once per customer per day.
#[allow(clippy::too_many_arguments)]
pub(crate) fn stage_auto_reply_once<S: Store>(
    outbox: &mut Outbox,
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    policy: ReplyPolicy,
    route: &Route,
    run_id: &str,
    parts: KeyParts,
    text: &str,
    reference: Option<&str>,
) -> Result<Queued, ReplyStageError> {
    let Route::Draft {
        topic,
        answer,
        release: Release::MayGoOut,
        ..
    } = route
    else {
        return Err(ReplyStageError::NotAnAutoReply);
    };
    if parts.action_class != ActionClass::OutboundMessage {
        return Err(ReplyStageError::WrongClass);
    }
    if text != answer {
        return Err(ReplyStageError::TextIsNotTheDraft);
    }
    let entries = ledger
        .store()
        .entries()
        .map_err(|_| ReplyStageError::LedgerUnreadable)?;
    let standing = ReplyStanding::from_ledger(&entries, &parts.version_hash);
    if policy.release(subject_of(*topic, text), &standing) != Release::MayGoOut {
        return Err(ReplyStageError::NotEnoughCleanRuns);
    }
    let req = StageRequest {
        run_id,
        parts,
        text,
        supplied_key: None,
        origin: Origin::Auto(Level::Do),
    };
    outbox
        .stage_keyed(ledger, scanner, now, &req, reference)
        .map_err(ReplyStageError::Outbox)
}

/// Why an undo of a held reply failed.
#[derive(Debug)]
pub enum ReplyUndoError {
    /// The outbox refused the undo (too late, unknown, receipt not written).
    Refused(UndoRefused),
    /// The reply is cancelled, but the setback could not be recorded. Call again: the second call
    /// only records the setback.
    SetbackNotRecorded(AutonomyError),
    /// The ledger has no staged receipt for this reply.
    LedgerUntrusted,
}

impl fmt::Display for ReplyUndoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReplyUndoError::Refused(e) => write!(f, "undo refused: {e:?}"),
            ReplyUndoError::SetbackNotRecorded(e) => {
                write!(
                    f,
                    "the reply is cancelled, the setback is not recorded: {e:?}"
                )
            }
            ReplyUndoError::LedgerUntrusted => write!(f, "no staged receipt for this reply"),
        }
    }
}

impl std::error::Error for ReplyUndoError {}

/// The owner takes back a held reply inside the window. The send is cancelled for good and the
/// run counts as not clean (`RunOutcome::Undo`), so the clean-run count starts again (BR-001).
/// After the window the outbox refuses, and nothing is recorded.
#[allow(clippy::too_many_arguments)]
pub fn undo_held_reply<S: Store>(
    outbox: &mut Outbox,
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    suite_version: &str,
    key: &IdempotencyKey,
    level: Level,
) -> Result<Undone, ReplyUndoError> {
    let item = outbox
        .get(key)
        .ok_or(ReplyUndoError::Refused(UndoRefused::Missing))?;
    let parts = item.parts.clone();
    let already = item.status == ItemStatus::Undone;
    let undone = if already {
        Undone {
            key: key.clone(),
            level_before: level,
            level_after: level.one_lower(),
        }
    } else {
        outbox
            .undo(ledger, scanner, now, key, level)
            .map_err(ReplyUndoError::Refused)?
    };
    let run_id = undo_run_id(ledger, key).ok_or(ReplyUndoError::LedgerUntrusted)?;
    record_run(
        ledger,
        scanner,
        now,
        suite_version,
        &parts.workflow_id,
        &parts.version_hash,
        &run_id,
        parts.action_class,
        RunOutcome::Undo,
    )
    .map_err(ReplyUndoError::SetbackNotRecorded)?;
    Ok(undone)
}
