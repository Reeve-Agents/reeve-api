//! Quote follow-up flow (T-DP-948, BP-2.2.3, BP-2.2.3.1, BP-2.2.3.2, F-DP-09, SEQ-DP-09, BR-031).
//!
//! Picks who to follow up and when from quote age, skipping quotes that are won, lost, expired,
//! opted out, or already over the nudge limit. Asks `"Follow up on these quotes?"` once for the
//! due batch, stages approved nudges through the validated outbox for [`dispatch_due_in_scope`]
//! (`BR-031`), and records won/lost outcomes with plain reasons.
//!
//! **After a restart.** The book itself lives in memory, but what the owner was asked, said no to,
//! was sent and opted out of is written to the ledger as marks, the same kind that keep a held
//! message from going out by itself (`outbox::record_asked`, `record_decline`). Each mark is named
//! by one key made from the quote, the number of the nudge and the day (see `mark_key`), so it can
//! be found again from the quote alone. Before every plan and every staging the book reads those
//! marks back ([`QuoteFollowUpBook::restore_from_ledger`]): a declined follow-up is not asked again
//! before its wait is over, a nudge that was sent counts toward the limit and the wait, a customer
//! who opted out is not nudged, and a quote that was won or lost stays closed. An old question does
//! not survive a restart: it is asked again as a new one and nothing is sent without that answer.
//! When the ledger cannot be read, nothing is planned and nothing is staged ([`QuoteError::Unreadable`]).
//! Times read back are at day size, rounded up to the end of the day, so a wait is never shorter
//! than promised.
//!
//! Library only: no network, no clock of its own, no model calls, synthetic data only.

use crate::limits::ActionClass;
use crate::message_stop::stop_queued;
use crate::order_confirm::MessageFate;
use crate::outbox::{
    declined_keys, marked_keys, record_asked, record_decline, record_other_mark, Approval,
    IdempotencyKey, ItemStatus, KeyParts, Origin, Outbox, OutboxError, StageRequest,
    UNDO_WINDOW_SECS,
};
use crate::p2_defs::Choice;
use crate::role::Role;
use reeve_api::requests::wib_timestamp;
use reeve_connectors::mock_build::looks_secret;
use reeve_receipts::{
    append_checked, canonical_json, sha256_hex, Body, DecisionBody, GuardError, Ledger, PiiScanner,
    Store,
};
use reeve_verify::{Gate, GateError, Lang};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Receipt workspace / agent names for quote follow-up events.
pub const WORKSPACE: &str = "quotes";
pub const AGENT: &str = "quote_followup";

/// Default quote age before first follow-up (3 days, `SEQ-DP-09`).
pub const DEFAULT_NUDGE_AFTER_SECS: u64 = 3 * 24 * 60 * 60;
/// Default maximum polite nudges per quote (`BP-2.2.3`).
pub const DEFAULT_MAX_NUDGES: u32 = 2;

const MAX_REASON_CHARS: usize = 240;

fn pick<'a>(lang: Lang, en: &'a str, id: &'a str) -> &'a str {
    match lang {
        Lang::English => en,
        Lang::Indonesian => id,
    }
}

/// Lifecycle state of a tracked quote (`BP-2.2.3.2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuoteState {
    Waiting,
    Won { reason: String, closed_at: u64 },
    Lost { reason: String, closed_at: u64 },
}

/// One quote tracked for polite follow-up (`BP-2.2.3`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuoteRecord {
    pub quote_id: String,
    pub customer_alias: String,
    pub total_rupiah: i64,
    pub sent_at: u64,
    pub valid_until: u64,
    pub opted_out: bool,
    pub nudges_sent: u32,
    pub last_nudged_at: Option<u64>,
    pub state: QuoteState,
}

/// Why a quote was excluded from follow-up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FollowUpExclusion {
    AlreadyWon,
    AlreadyLost,
    Expired,
    OptedOut,
    TooNew,
    MaxNudgesReached,
    AlreadyAsked,
}

/// Owner decision card asking `"Follow up on these quotes?"` once for a batch of due quotes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FollowUpBatchPrompt {
    pub batch_id: String,
    pub quote_ids: Vec<String>,
    pub customer_aliases: Vec<String>,
    pub question_en: String,
    pub question_id: String,
    pub choices_en: Vec<Choice>,
    pub choices_id: Vec<Choice>,
    pub explain_first_en: String,
    pub explain_first_id: String,
    pub created_at: u64,
    pub answered: bool,
}

impl FollowUpBatchPrompt {
    pub fn question(&self, lang: Lang) -> &str {
        match lang {
            Lang::English => &self.question_en,
            Lang::Indonesian => &self.question_id,
        }
    }
}

/// Result of preparing follow-ups at the current time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FollowUpPlan {
    pub prompt: Option<FollowUpBatchPrompt>,
    pub skipped: Vec<(String, FollowUpExclusion)>,
}

/// Errors from quote follow-up operations.
#[derive(Debug)]
pub enum QuoteError {
    WrongOwner,
    WrongRole,
    ClockUnavailable,
    InvalidInput(&'static str),
    NotFound(String),
    AlreadyClosed(String),
    AlreadyAnswered(String),
    Excluded(FollowUpExclusion),
    Gate(GateError),
    Stage(OutboxError),
    Receipt(GuardError),
    /// The marks in the ledger could not be read (or a mark could not be named). Nothing was
    /// planned or staged.
    Unreadable,
}

impl QuoteError {
    pub fn owner_message(&self, lang: Lang) -> String {
        match self {
            QuoteError::WrongOwner => pick(
                lang,
                "These quotes belong to another business.",
                "Penawaran ini milik usaha lain.",
            )
            .to_string(),
            QuoteError::WrongRole => Role::Staff.refusal(lang).to_string(),
            QuoteError::ClockUnavailable => pick(
                lang,
                "Reeve could not read the time, so no follow-up was prepared.",
                "Reeve tidak bisa membaca waktu, jadi tidak ada tindak lanjut yang disiapkan.",
            )
            .to_string(),
            QuoteError::InvalidInput(_) => pick(
                lang,
                "Please enter a short plain reason before saving.",
                "Mohon isi alasan singkat yang jelas sebelum menyimpan.",
            )
            .to_string(),
            QuoteError::NotFound(_) => pick(
                lang,
                "That quote or follow-up question was not found.",
                "Penawaran atau pertanyaan tindak lanjut itu tidak ditemukan.",
            )
            .to_string(),
            QuoteError::AlreadyClosed(_) => pick(
                lang,
                "This quote is already marked won or lost.",
                "Penawaran ini sudah ditandai menang atau kalah.",
            )
            .to_string(),
            QuoteError::AlreadyAnswered(_) => pick(
                lang,
                "This follow-up question was already answered.",
                "Pertanyaan tindak lanjut ini sudah dijawab.",
            )
            .to_string(),
            QuoteError::Excluded(FollowUpExclusion::AlreadyWon) => pick(
                lang,
                "No follow-up sent: this quote is already won.",
                "Tidak ada tindak lanjut dikirim: penawaran ini sudah menang.",
            )
            .to_string(),
            QuoteError::Excluded(FollowUpExclusion::Expired) => pick(
                lang,
                "No follow-up sent: this quote has expired.",
                "Tidak ada tindak lanjut dikirim: penawaran ini sudah kedaluwarsa.",
            )
            .to_string(),
            QuoteError::Excluded(_) => pick(
                lang,
                "No follow-up sent because this quote is not eligible.",
                "Tidak ada tindak lanjut dikirim karena penawaran ini tidak memenuhi syarat.",
            )
            .to_string(),
            QuoteError::Unreadable => pick(
                lang,
                "Reeve could not read its notes, so no follow-up was prepared or sent.",
                "Reeve tidak bisa membaca catatannya, jadi tidak ada tindak lanjut yang disiapkan atau dikirim.",
            )
            .to_string(),
            QuoteError::Gate(_) | QuoteError::Stage(_) | QuoteError::Receipt(_) => pick(
                lang,
                "Reeve could not prepare the follow-up safely, so nothing was sent.",
                "Reeve tidak bisa menyiapkan tindak lanjut dengan aman, jadi tidak ada yang dikirim.",
            )
            .to_string(),
        }
    }
}

impl fmt::Display for QuoteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            QuoteError::WrongOwner => write!(f, "wrong owner scope"),
            QuoteError::WrongRole => write!(f, "role may not approve quote follow-up"),
            QuoteError::ClockUnavailable => write!(f, "clock unavailable"),
            QuoteError::InvalidInput(w) => write!(f, "invalid quote input: {w}"),
            QuoteError::NotFound(id) => write!(f, "not found: {id}"),
            QuoteError::AlreadyClosed(id) => write!(f, "quote already closed: {id}"),
            QuoteError::AlreadyAnswered(id) => write!(f, "batch already answered: {id}"),
            QuoteError::Excluded(e) => write!(f, "quote excluded from follow-up: {e:?}"),
            QuoteError::Gate(e) => write!(f, "{e}"),
            QuoteError::Stage(e) => write!(f, "{e}"),
            QuoteError::Receipt(e) => write!(f, "{e}"),
            QuoteError::Unreadable => {
                write!(f, "follow-up marks could not be read from the ledger")
            }
        }
    }
}

impl std::error::Error for QuoteError {}

const MARK_WORKFLOW: &str = "quote-followup";
const SENT_ACTION: &str = "followup_sent";
const OPT_OUT_ACTION: &str = "quote_opted_out";
const DAY_SECS: u64 = 86_400;
/// Western Indonesia Time is seven hours ahead of UTC; a mark is named by its WIB day.
const WIB_OFFSET_SECS: u64 = 7 * 3_600;

/// The WIB calendar day of a Unix time, as `YYYY-MM-DD`.
fn wib_day(secs: u64) -> String {
    wib_timestamp(secs as i64).chars().take(10).collect()
}

/// Start of the WIB day that holds `secs`.
fn day_start(secs: u64) -> u64 {
    ((secs + WIB_OFFSET_SECS) / DAY_SECS) * DAY_SECS - WIB_OFFSET_SECS
}

/// One time inside every WIB day from the day of `from` to the day of `to`.
fn days_between(from: u64, to: u64) -> Vec<u64> {
    let start = day_start(from);
    let last = day_start(to.max(from));
    let mut out = Vec::new();
    let mut d = start;
    while d <= last {
        out.push(d + 3_600);
        d += DAY_SECS;
    }
    out
}

/// The name of one mark: the quote, the number of the nudge (0 for the customer's opt-out) and the
/// day. It can be built again after a restart from the quote alone.
fn mark_key(q: &QuoteRecord, nudge: u32, at: u64) -> Result<IdempotencyKey, QuoteError> {
    IdempotencyKey::derive(&KeyParts {
        workflow_id: MARK_WORKFLOW.to_string(),
        version_hash: sha256_hex(format!("{MARK_WORKFLOW}\n{}\n{nudge}", q.quote_id).as_bytes()),
        tenant_alias: q.customer_alias.clone(),
        action_class: ActionClass::OutboundMessage,
        due_slot: wib_day(at),
    })
    .map_err(|_| QuoteError::Unreadable)
}

/// Names one follow-up message. Two quotes of one customer, or two nudges on one day, are two
/// messages; the same nudge twice is one.
fn nudge_ref(q: &QuoteRecord, nudge: u32) -> String {
    let quote = sha256_hex(q.quote_id.as_bytes());
    format!("quote-{}-nudge-{nudge}", &quote[..32])
}

/// Before the last moment the quote is valid, in the reference of its queued message.
const VALID_UNTIL: &str = "_u";

/// The reference of the queued message itself: [`nudge_ref`] and when the quote stops being valid,
/// so the sending gate still knows it after a restart (T-PL-955).
fn queued_ref(q: &QuoteRecord, nudge: u32) -> String {
    format!("{}{VALID_UNTIL}{:x}", nudge_ref(q, nudge), q.valid_until)
}

/// From when a queued follow-up is over. `None` for any other message.
pub(crate) fn over_from(order_ref: &str) -> Option<u64> {
    let (nudge, until) = order_ref.rsplit_once(VALID_UNTIL)?;
    let follow_up = nudge.starts_with("quote-") && nudge.contains("-nudge-");
    follow_up.then(|| u64::from_str_radix(until, 16).ok())?
}

/// What the ledger says about the follow-ups, read in one pass.
struct Marks {
    declined: BTreeSet<String>,
    sent: BTreeSet<String>,
    opted_out: BTreeSet<String>,
    /// Quote id to `true` when it was won, `false` when it was lost.
    closed: BTreeMap<String, bool>,
}

fn load_marks<S: Store>(ledger: &Ledger<S>) -> Result<Marks, QuoteError> {
    let unreadable = |_| QuoteError::Unreadable;
    let declined = declined_keys(ledger).map_err(unreadable)?;
    let sent = marked_keys(ledger, SENT_ACTION).map_err(unreadable)?;
    let opted_out = marked_keys(ledger, OPT_OUT_ACTION).map_err(unreadable)?;
    let entries = ledger
        .store()
        .entries()
        .map_err(|_| QuoteError::Unreadable)?;
    let mut closed = BTreeMap::new();
    for e in &entries {
        let f = e.fields();
        let text_of = |k: &str| f.get(k).and_then(|v| v.as_str());
        if text_of("kind") != Some("decision") || text_of("agent") != Some(AGENT) {
            continue;
        }
        let won = match text_of("action") {
            Some("quote_won") => true,
            Some("quote_lost") => false,
            _ => continue,
        };
        if let Some(id) = text_of("run_id").and_then(|r| r.strip_prefix("quote-")) {
            closed.insert(id.to_string(), won);
        }
    }
    Ok(Marks {
        declined,
        sent,
        opted_out,
        closed,
    })
}

/// True when the owner marked this quote as won or lost.
pub(crate) fn quote_closed<S: Store>(
    ledger: &Ledger<S>,
    quote_id: &str,
) -> Result<bool, QuoteError> {
    Ok(load_marks(ledger)?.closed.contains_key(quote_id))
}

/// Owner-scoped quote follow-up book (`KEP-17`: starts empty).
#[derive(Debug, Clone)]
pub struct QuoteFollowUpBook {
    owner: String,
    nudge_after_secs: u64,
    max_nudges: u32,
    quotes: BTreeMap<String, QuoteRecord>,
    order: Vec<String>,
    batches: BTreeMap<String, FollowUpBatchPrompt>,
    asked_quotes: BTreeSet<String>,
    next_batch: u64,
}

impl QuoteFollowUpBook {
    /// Start an empty quote follow-up book (`KEP-17`).
    pub fn new(owner: &str) -> Result<Self, QuoteError> {
        if owner.trim().is_empty() {
            return Err(QuoteError::WrongOwner);
        }
        Ok(Self {
            owner: owner.trim().to_string(),
            nudge_after_secs: DEFAULT_NUDGE_AFTER_SECS,
            max_nudges: DEFAULT_MAX_NUDGES,
            quotes: BTreeMap::new(),
            order: Vec::new(),
            batches: BTreeMap::new(),
            asked_quotes: BTreeSet::new(),
            next_batch: 1,
        })
    }

    pub fn with_policy(mut self, nudge_after_secs: u64, max_nudges: u32) -> Self {
        self.nudge_after_secs = nudge_after_secs.max(60);
        self.max_nudges = max_nudges.max(1);
        self
    }

    pub fn is_empty(&self) -> bool {
        self.quotes.is_empty()
    }

    pub fn get(&self, owner: &str, quote_id: &str) -> Result<&QuoteRecord, QuoteError> {
        self.check_owner(owner)?;
        self.quotes
            .get(quote_id)
            .ok_or_else(|| QuoteError::NotFound(quote_id.to_string()))
    }

    fn check_owner(&self, owner: &str) -> Result<(), QuoteError> {
        if owner.trim().is_empty() || owner.trim() != self.owner {
            return Err(QuoteError::WrongOwner);
        }
        Ok(())
    }

    /// Record a sent quote for follow-up tracking (`KEP-17`).
    pub fn add_sent_quote(
        &mut self,
        owner: &str,
        quote_id: &str,
        customer_alias: &str,
        total_rupiah: i64,
        sent_at: u64,
        valid_until: u64,
    ) -> Result<(), QuoteError> {
        self.check_owner(owner)?;
        if quote_id.trim().is_empty()
            || customer_alias.trim().is_empty()
            || looks_secret(quote_id)
            || looks_secret(customer_alias)
            || total_rupiah < 0
            || valid_until <= sent_at
        {
            return Err(QuoteError::InvalidInput("quote details"));
        }
        if self.quotes.contains_key(quote_id) {
            return Err(QuoteError::InvalidInput("duplicate quote_id"));
        }
        self.order.push(quote_id.to_string());
        self.quotes.insert(
            quote_id.to_string(),
            QuoteRecord {
                quote_id: quote_id.to_string(),
                customer_alias: customer_alias.to_string(),
                total_rupiah,
                sent_at,
                valid_until,
                opted_out: false,
                nudges_sent: 0,
                last_nudged_at: None,
                state: QuoteState::Waiting,
            },
        );
        self.share_opt_outs();
        Ok(())
    }

    /// The customer asked to be left alone (`BP-2.2.3.1`). The choice is written to the ledger
    /// first, so it holds after a restart; if it cannot be written it is not applied.
    pub fn set_opted_out<S: Store>(
        &mut self,
        owner: &str,
        quote_id: &str,
        now: Option<u64>,
        outbox: &mut Outbox,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<MessageFate, QuoteError> {
        self.check_owner(owner)?;
        let now = now.ok_or(QuoteError::ClockUnavailable)?;
        let alias = self
            .quotes
            .get(quote_id)
            .ok_or_else(|| QuoteError::NotFound(quote_id.to_string()))?
            .customer_alias
            .clone();
        let theirs: Vec<QuoteRecord> = self
            .quotes
            .values()
            .filter(|q| q.customer_alias == alias)
            .cloned()
            .collect();
        for q in &theirs {
            let key = mark_key(q, 0, q.sent_at)?;
            record_other_mark(ledger, scanner, Some(now), &key, OPT_OUT_ACTION)
                .map_err(QuoteError::Stage)?;
            if let Some(slot) = self.quotes.get_mut(&q.quote_id) {
                slot.opted_out = true;
            }
        }
        Ok(self.take_back(outbox, ledger, scanner, now, &theirs))
    }

    /// Stops the follow-ups on these quotes that are queued and have not left.
    fn take_back<S: Store>(
        &self,
        outbox: &mut Outbox,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: u64,
        quotes: &[QuoteRecord],
    ) -> MessageFate {
        let refs: Vec<String> = quotes
            .iter()
            .flat_map(|q| (1..=self.max_nudges).map(|n| nudge_ref(q, n)))
            .collect();
        let waiting: Vec<IdempotencyKey> = outbox
            .items()
            .iter()
            .filter(|i| i.status == ItemStatus::Staged)
            .filter(|i| {
                let ours = i
                    .order_ref
                    .as_deref()
                    .and_then(|r| r.split_once(VALID_UNTIL));
                ours.is_some_and(|(nudge, _)| refs.iter().any(|r| r == nudge))
            })
            .map(|i| i.key.clone())
            .collect();
        let mut fate = MessageFate::NoneWaiting;
        for key in &waiting {
            match stop_queued(outbox, ledger, scanner, Some(now), key) {
                MessageFate::NoneWaiting => {}
                MessageFate::Stopped if fate != MessageFate::MayBeOut => {
                    fate = MessageFate::Stopped;
                }
                MessageFate::Stopped => {}
                MessageFate::MayBeOut => fate = MessageFate::MayBeOut,
            }
        }
        fate
    }

    /// Read back from the ledger what happened to these quotes before a restart: nudges that were
    /// sent (they count toward the limit and the wait), follow-ups the owner said no to (they wait
    /// before the next question), customers who opted out, and quotes that were won or lost. Memory
    /// that is newer is kept. Planning and staging call this first; a ledger that cannot be read
    /// stops them ([`QuoteError::Unreadable`]).
    pub fn restore_from_ledger<S: Store>(
        &mut self,
        owner: &str,
        now: Option<u64>,
        ledger: &Ledger<S>,
    ) -> Result<(), QuoteError> {
        self.check_owner(owner)?;
        let now = now.ok_or(QuoteError::ClockUnavailable)?;
        let marks = load_marks(ledger)?;
        let max = self.max_nudges;
        for id in self.order.clone() {
            let Some(q) = self.quotes.get(&id).cloned() else {
                continue;
            };
            let days = days_between(q.sent_at, now);
            let mut nudges = 0u32;
            let mut last: Option<u64> = None;
            for n in 1..=max {
                for &d in &days {
                    let key = mark_key(&q, n, d)?;
                    let end = day_start(d) + DAY_SECS;
                    if marks.sent.contains(key.as_str()) {
                        nudges = nudges.max(n);
                        last = last.max(Some(end));
                    }
                    if marks.declined.contains(key.as_str()) {
                        last = last.max(Some(end));
                    }
                }
            }
            let opted_out = marks
                .opted_out
                .contains(mark_key(&q, 0, q.sent_at)?.as_str());
            if let Some(slot) = self.quotes.get_mut(&id) {
                slot.nudges_sent = slot.nudges_sent.max(nudges);
                if slot.last_nudged_at.is_none() {
                    slot.last_nudged_at = last;
                }
                slot.opted_out |= opted_out;
                if matches!(slot.state, QuoteState::Waiting) {
                    if let Some(won) = marks.closed.get(&id) {
                        let reason = "recorded before a restart".to_string();
                        slot.state = if *won {
                            QuoteState::Won {
                                reason,
                                closed_at: 0,
                            }
                        } else {
                            QuoteState::Lost {
                                reason,
                                closed_at: 0,
                            }
                        };
                    }
                }
            }
        }
        self.share_opt_outs();
        Ok(())
    }

    /// An opt-out is the customer's, so it holds for each of their quotes.
    fn share_opt_outs(&mut self) {
        let out: BTreeSet<String> = self
            .quotes
            .values()
            .filter(|q| q.opted_out)
            .map(|q| q.customer_alias.clone())
            .collect();
        for q in self.quotes.values_mut() {
            q.opted_out |= out.contains(&q.customer_alias);
        }
    }

    /// Check whether a single quote is eligible for follow-up right now (`BP-2.2.3.1`).
    pub fn check_eligibility(
        &self,
        owner: &str,
        quote_id: &str,
        now: Option<u64>,
    ) -> Result<(), QuoteError> {
        self.check_owner(owner)?;
        let now = now.ok_or(QuoteError::ClockUnavailable)?;
        let q = self
            .quotes
            .get(quote_id)
            .ok_or_else(|| QuoteError::NotFound(quote_id.to_string()))?;
        if let Some(reason) = self.exclusion_reason(q, now) {
            return Err(QuoteError::Excluded(reason));
        }
        Ok(())
    }

    fn exclusion_reason(&self, q: &QuoteRecord, now: u64) -> Option<FollowUpExclusion> {
        match &q.state {
            QuoteState::Won { .. } => return Some(FollowUpExclusion::AlreadyWon),
            QuoteState::Lost { .. } => return Some(FollowUpExclusion::AlreadyLost),
            QuoteState::Waiting => {}
        }
        if now >= q.valid_until {
            return Some(FollowUpExclusion::Expired);
        }
        if q.opted_out {
            return Some(FollowUpExclusion::OptedOut);
        }
        if q.nudges_sent >= self.max_nudges {
            return Some(FollowUpExclusion::MaxNudgesReached);
        }
        if self.asked_quotes.contains(&q.quote_id) {
            return Some(FollowUpExclusion::AlreadyAsked);
        }
        let reference_time = q.last_nudged_at.unwrap_or(q.sent_at);
        if now.saturating_sub(reference_time) < self.nudge_after_secs {
            return Some(FollowUpExclusion::TooNew);
        }
        None
    }

    /// Select due quotes from quote age and ask `"Follow up on these quotes?"` once (`BP-2.2.3.1`).
    pub fn plan_follow_ups<S: Store>(
        &mut self,
        owner: &str,
        now: Option<u64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<FollowUpPlan, QuoteError> {
        self.check_owner(owner)?;
        let now = now.ok_or(QuoteError::ClockUnavailable)?;
        self.restore_from_ledger(owner, Some(now), ledger)?;

        let mut due_ids = Vec::new();
        let mut due_aliases = Vec::new();
        let mut skipped = Vec::new();

        for id in &self.order {
            let Some(q) = self.quotes.get(id) else {
                continue;
            };
            match self.exclusion_reason(q, now) {
                None => {
                    due_ids.push(q.quote_id.clone());
                    due_aliases.push(q.customer_alias.clone());
                }
                Some(reason) => skipped.push((q.quote_id.clone(), reason)),
            }
        }

        if due_ids.is_empty() {
            return Ok(FollowUpPlan {
                prompt: None,
                skipped,
            });
        }

        // The question is written down first. A restart forgets the open question, and this is what
        // shows it was asked; nothing is sent by it.
        for id in &due_ids {
            let q = self.quotes.get(id).cloned().ok_or(QuoteError::Unreadable)?;
            let key = mark_key(&q, q.nudges_sent + 1, now)?;
            record_asked(ledger, scanner, Some(now), &key).map_err(QuoteError::Stage)?;
        }
        let batch_id = format!("fq-{:04}", self.next_batch);
        self.next_batch += 1;
        for id in &due_ids {
            self.asked_quotes.insert(id.clone());
        }

        let prompt = FollowUpBatchPrompt {
            batch_id: batch_id.clone(),
            quote_ids: due_ids,
            customer_aliases: due_aliases,
            question_en: "Follow up on these quotes?".to_string(),
            question_id: "Tindak lanjuti penawaran ini?".to_string(),
            choices_en: vec![
                Choice {
                    label: "Follow up once".to_string(),
                    recommended: true,
                },
                Choice {
                    label: "Skip for now".to_string(),
                    recommended: false,
                },
                Choice {
                    label: "Explain first".to_string(),
                    recommended: false,
                },
            ],
            choices_id: vec![
                Choice {
                    label: "Tindak lanjuti sekali".to_string(),
                    recommended: true,
                },
                Choice {
                    label: "Lewati dulu".to_string(),
                    recommended: false,
                },
                Choice {
                    label: "Jelaskan dulu".to_string(),
                    recommended: false,
                },
            ],
            explain_first_en:
                "Only waiting quotes inside their validity date and under the nudge limit are listed. Won, lost, expired, and opted-out quotes are skipped."
                    .to_string(),
            explain_first_id:
                "Hanya penawaran menunggu yang masih berlaku dan di bawah batas pengingat yang dimasukkan. Penawaran menang, kalah, kedaluwarsa, atau menolak dilewati."
                    .to_string(),
            created_at: now,
            answered: false,
        };
        self.batches.insert(batch_id, prompt.clone());
        Ok(FollowUpPlan {
            prompt: Some(prompt),
            skipped,
        })
    }

    /// Approve a follow-up batch (`Owner` or `Manager` only) and stage validated drafts into
    /// [`Outbox`] for `BR-031` scoped dispatch. Re-checks won/lost/expired right before staging.
    #[allow(clippy::too_many_arguments)]
    pub fn approve_and_stage<S: Store>(
        &mut self,
        owner: &str,
        role: Role,
        batch_id: &str,
        workflow_id: &str,
        version_hash: &str,
        due_slot: &str,
        now: Option<u64>,
        gate: &Gate<'_>,
        outbox: &mut Outbox,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<Vec<String>, QuoteError> {
        self.check_owner(owner)?;
        if !role.may_decide() {
            return Err(QuoteError::WrongRole);
        }
        let now = now.ok_or(QuoteError::ClockUnavailable)?;
        let now_i64 = i64::try_from(now).map_err(|_| QuoteError::ClockUnavailable)?;
        let at = wib_timestamp(now_i64);

        let batch = self
            .batches
            .get(batch_id)
            .cloned()
            .ok_or_else(|| QuoteError::NotFound(batch_id.to_string()))?;
        if batch.answered {
            return Err(QuoteError::AlreadyAnswered(batch_id.to_string()));
        }
        // Read the marks again right before staging: a customer may have opted out, or a quote may
        // have been won, since the question was asked. A ledger that cannot be read stages nothing.
        self.restore_from_ledger(owner, Some(now), ledger)?;

        let mut staged = Vec::new();
        for quote_id in &batch.quote_ids {
            let Some(q) = self.quotes.get(quote_id).cloned() else {
                continue;
            };
            // Re-check right before staging so a quote won or expired after planning never stages.
            // The message waits out the undo window first, so the quote must outlast that too.
            if !matches!(q.state, QuoteState::Waiting)
                || now.saturating_add(UNDO_WINDOW_SECS) >= q.valid_until
                || q.opted_out
                || q.nudges_sent >= self.max_nudges
            {
                continue;
            }
            // An earlier try at this same yes was cut off after this quote.
            if q.last_nudged_at.is_some_and(|at| at >= batch.created_at) {
                staged.push(quote_id.clone());
                continue;
            }

            let text = format!(
                "Halo {}, menindaklanjuti penawaran {} Anda. Kabari jika ada pertanyaan. Dibuat dengan bantuan AI.",
                q.customer_alias, q.quote_id
            );
            let run_id = format!("followup-{}", q.quote_id);
            gate.check(ledger, scanner, &at, &run_id, &text)
                .map_err(QuoteError::Gate)?;
            outbox
                .stage_for_order(
                    ledger,
                    scanner,
                    Some(now),
                    &StageRequest {
                        run_id: &run_id,
                        parts: KeyParts {
                            workflow_id: workflow_id.to_string(),
                            version_hash: version_hash.to_string(),
                            tenant_alias: q.customer_alias.clone(),
                            action_class: ActionClass::OutboundMessage,
                            due_slot: due_slot.to_string(),
                        },
                        text: &text,
                        supplied_key: None,
                        origin: Origin::OwnerApproved(Approval::new()),
                    },
                    &queued_ref(&q, q.nudges_sent + 1),
                )
                .map_err(QuoteError::Stage)?;
            // Written down before the count moves, so a restart still knows this nudge was sent.
            let key = mark_key(&q, q.nudges_sent + 1, now)?;
            record_other_mark(ledger, scanner, Some(now), &key, SENT_ACTION)
                .map_err(QuoteError::Stage)?;

            if let Some(slot) = self.quotes.get_mut(quote_id) {
                slot.nudges_sent += 1;
                slot.last_nudged_at = Some(now);
            }
            staged.push(quote_id.clone());
        }

        self.close_batch(batch_id);
        Ok(staged)
    }

    /// Release the quotes of an answered batch so a later round can ask again once the wait
    /// has passed (the nudge limit still applies).
    fn close_batch(&mut self, batch_id: &str) {
        if let Some(b) = self.batches.get_mut(batch_id) {
            b.answered = true;
            for id in &b.quote_ids {
                self.asked_quotes.remove(id);
            }
        }
    }

    /// Owner chose "Skip for now" (`Owner` or `Manager` only): nothing is staged or sent, the
    /// quotes wait one more nudge interval before Reeve asks again, and the choice is logged.
    pub fn decline_batch<S: Store>(
        &mut self,
        owner: &str,
        role: Role,
        batch_id: &str,
        now: Option<u64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<(), QuoteError> {
        self.check_owner(owner)?;
        if !role.may_decide() {
            return Err(QuoteError::WrongRole);
        }
        let now = now.ok_or(QuoteError::ClockUnavailable)?;
        let now_i64 = i64::try_from(now).map_err(|_| QuoteError::ClockUnavailable)?;
        let at = wib_timestamp(now_i64);
        let batch = self
            .batches
            .get(batch_id)
            .cloned()
            .ok_or_else(|| QuoteError::NotFound(batch_id.to_string()))?;
        if batch.answered {
            return Err(QuoteError::AlreadyAnswered(batch_id.to_string()));
        }
        let trace_hash = sha256_hex(
            canonical_json(&json!({
                "batch_id": batch_id,
                "quotes": batch.quote_ids,
                "choice": "skip",
            }))
            .expect("canonical")
            .as_bytes(),
        );
        append_checked(
            ledger,
            scanner,
            &Body::Decision(DecisionBody {
                at,
                workspace: WORKSPACE.to_string(),
                run_id: format!("followup-skip-{batch_id}"),
                agent: AGENT.to_string(),
                conversation_id: "followup".to_string(),
                trace_hash,
                action: Some("followup_skipped".to_string()),
                action_class: None,
                subject: None,
            }),
        )
        .map_err(QuoteError::Receipt)?;
        // The "no" is written per quote, so it holds after a restart.
        for id in &batch.quote_ids {
            if let Some(q) = self.quotes.get(id).cloned() {
                let key = mark_key(&q, q.nudges_sent + 1, now)?;
                record_decline(ledger, scanner, Some(now), &key).map_err(QuoteError::Stage)?;
            }
        }
        for id in &batch.quote_ids {
            if let Some(q) = self.quotes.get_mut(id) {
                q.last_nudged_at = Some(now);
            }
        }
        self.close_batch(batch_id);
        Ok(())
    }

    /// Mark a quote won or lost with a plain reason (`BP-2.2.3.2`).
    #[allow(clippy::too_many_arguments)]
    pub fn mark_outcome<S: Store>(
        &mut self,
        owner: &str,
        role: Role,
        quote_id: &str,
        won: bool,
        reason: &str,
        now: Option<u64>,
        outbox: &mut Outbox,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<MessageFate, QuoteError> {
        self.check_owner(owner)?;
        if !role.may_decide() {
            return Err(QuoteError::WrongRole);
        }
        let now = now.ok_or(QuoteError::ClockUnavailable)?;
        let now_i64 = i64::try_from(now).map_err(|_| QuoteError::ClockUnavailable)?;
        let at = wib_timestamp(now_i64);

        let clean_reason = reason.trim();
        if clean_reason.is_empty()
            || clean_reason.chars().count() > MAX_REASON_CHARS
            || looks_secret(clean_reason)
        {
            return Err(QuoteError::InvalidInput("outcome reason"));
        }

        let q = self
            .quotes
            .get(quote_id)
            .ok_or_else(|| QuoteError::NotFound(quote_id.to_string()))?;
        if !matches!(q.state, QuoteState::Waiting) {
            return Err(QuoteError::AlreadyClosed(quote_id.to_string()));
        }
        let alias = q.customer_alias.clone();
        let closed = q.clone();

        let trace_hash = sha256_hex(
            canonical_json(&json!({
                "quote_id": quote_id,
                "won": won,
                "reason_hash": sha256_hex(clean_reason.as_bytes()),
            }))
            .expect("canonical")
            .as_bytes(),
        );
        append_checked(
            ledger,
            scanner,
            &Body::Decision(DecisionBody {
                at,
                workspace: WORKSPACE.to_string(),
                run_id: format!("quote-{quote_id}"),
                agent: AGENT.to_string(),
                conversation_id: "followup".to_string(),
                trace_hash,
                action: Some(if won { "quote_won" } else { "quote_lost" }.to_string()),
                action_class: None,
                subject: Some(alias),
            }),
        )
        .map_err(QuoteError::Receipt)?;

        let slot = self.quotes.get_mut(quote_id).expect("checked above");
        slot.state = if won {
            QuoteState::Won {
                reason: clean_reason.to_string(),
                closed_at: now,
            }
        } else {
            QuoteState::Lost {
                reason: clean_reason.to_string(),
                closed_at: now,
            }
        };
        Ok(self.take_back(outbox, ledger, scanner, now, &[closed]))
    }
}
