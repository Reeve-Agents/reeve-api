//! Quote follow-up flow (T-DP-948, BP-2.2.3, BP-2.2.3.1, BP-2.2.3.2, F-DP-09, SEQ-DP-09, BR-031).
//!
//! Picks who to follow up and when from quote age, skipping quotes that are won, lost, expired,
//! opted out, or already over the nudge limit. Asks `"Follow up on these quotes?"` once for the
//! due batch, stages approved nudges through the validated outbox for [`dispatch_due_in_scope`]
//! (`BR-031`), and records won/lost outcomes with plain reasons.
//!
//! Library only: no network, no clock of its own, no model calls, synthetic data only.

use crate::limits::ActionClass;
use crate::outbox::{Approval, KeyParts, Origin, Outbox, OutboxError, StageRequest};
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
        }
    }
}

impl std::error::Error for QuoteError {}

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
        Ok(())
    }

    pub fn set_opted_out(&mut self, owner: &str, quote_id: &str) -> Result<(), QuoteError> {
        self.check_owner(owner)?;
        let q = self
            .quotes
            .get_mut(quote_id)
            .ok_or_else(|| QuoteError::NotFound(quote_id.to_string()))?;
        q.opted_out = true;
        Ok(())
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
    pub fn plan_follow_ups(
        &mut self,
        owner: &str,
        now: Option<u64>,
    ) -> Result<FollowUpPlan, QuoteError> {
        self.check_owner(owner)?;
        let now = now.ok_or(QuoteError::ClockUnavailable)?;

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

        let mut staged = Vec::new();
        for quote_id in &batch.quote_ids {
            let Some(q) = self.quotes.get(quote_id).cloned() else {
                continue;
            };
            // Re-check right before staging so a quote won or expired after planning never stages.
            if !matches!(q.state, QuoteState::Waiting)
                || now >= q.valid_until
                || q.opted_out
                || q.nudges_sent >= self.max_nudges
            {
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
                .stage(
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
                )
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
        Ok(())
    }
}
