//! Mock lead capture and duplicate-merge flow (T-DP-944, BP-2.1.1.1, BP-2.1.1.2, BP-2.1.1.3,
//! F-DP-09, F-CN-15, SEQ-CN-15).
//!
//! Exercises W1 [`CustomerBook`] together with [`InboundGate`] (`T-CN-925`) so mock leads from a
//! form or chat arrive through the signed gate, become one customer record per person, drop
//! duplicates, ask the owner on possible duplicates, and preview 120-row imports before saving.
//!
//! Library only: no network, no clock of its own, no model calls, synthetic data only.

use crate::customer_record::{
    CaptureOutcome, CustomerBook, CustomerError, CustomerRecord, ImportPreview, ImportRow,
    ImportSummary, LeadInput, MergeDecision, MergeStatus, MergeSuggestion, RecordSource,
};
use crate::inbound_gate::{Accepted, HoldReason, InboundEvent, InboundGate, Verdict};
use crate::role::Role;
use reeve_receipts::{Ledger, PiiScanner, Store};
use serde::Deserialize;
use std::fmt;

/// Source channel kind for a mock inbound lead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeadChannel {
    Form,
    Chat,
}

impl LeadChannel {
    fn as_record_source(self) -> RecordSource {
        match self {
            LeadChannel::Form => RecordSource::Form,
            LeadChannel::Chat => RecordSource::Chat,
        }
    }
}

#[derive(Debug, Deserialize)]
struct LeadPayload {
    display_name: String,
    #[serde(default)]
    phone: Option<String>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    note: Option<String>,
}

/// Outcome of feeding a raw inbound form/chat event through the gate and customer book.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LeadIngestOutcome {
    Created {
        record: CustomerRecord,
        merge_suggestions: Vec<MergeSuggestion>,
    },
    DuplicateDropped {
        existing_alias: Option<String>,
    },
    HeldAtGate(HoldReason),
    QueuedAtGate,
    DroppedAtGate,
}

/// Errors from the lead capture flow.
#[derive(Debug)]
pub enum LeadFlowError {
    MalformedPayload,
    Customer(CustomerError),
    Gate(String),
}

impl fmt::Display for LeadFlowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LeadFlowError::MalformedPayload => write!(f, "malformed lead payload"),
            LeadFlowError::Customer(e) => write!(f, "{e}"),
            LeadFlowError::Gate(why) => write!(f, "inbound gate error: {why}"),
        }
    }
}

impl std::error::Error for LeadFlowError {}

impl From<CustomerError> for LeadFlowError {
    fn from(err: CustomerError) -> Self {
        LeadFlowError::Customer(err)
    }
}

/// End-to-end mock lead capture workflow backed by [`InboundGate`] and [`CustomerBook`].
#[derive(Debug)]
pub struct LeadWorkflow {
    customers: CustomerBook,
}

impl LeadWorkflow {
    /// Start empty (`KEP-17`).
    pub fn new(owner: &str) -> Result<Self, LeadFlowError> {
        Ok(Self {
            customers: CustomerBook::new(owner)?,
        })
    }

    pub fn customers(&self) -> &CustomerBook {
        &self.customers
    }

    pub(crate) fn customers_mut(&mut self) -> &mut CustomerBook {
        &mut self.customers
    }

    /// Admit a signed form or chat event through [`InboundGate`] and capture it as one customer
    /// record (`BP-2.1.1.1`, `BP-2.1.1.2`).
    #[allow(clippy::too_many_arguments)]
    pub fn ingest_event<S: Store>(
        &mut self,
        owner: &str,
        channel: LeadChannel,
        gate: &mut InboundGate,
        event: &InboundEvent,
        now: Option<u64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<LeadIngestOutcome, LeadFlowError> {
        let admitted = gate
            .admit(ledger, scanner, now, event)
            .map_err(|e| LeadFlowError::Gate(e.to_string()))?;

        let accepted = match admitted {
            Verdict::Accepted(a) => a,
            Verdict::Duplicate => {
                return Ok(LeadIngestOutcome::DuplicateDropped {
                    existing_alias: None,
                });
            }
            Verdict::Held(reason) => return Ok(LeadIngestOutcome::HeldAtGate(reason)),
            Verdict::Queued { .. } => return Ok(LeadIngestOutcome::QueuedAtGate),
            Verdict::Dropped => return Ok(LeadIngestOutcome::DroppedAtGate),
        };

        let done =
            self.ingest_admitted(owner, channel, &accepted, &event.body, now, ledger, scanner);
        if matches!(&done, Err(e) if !matches!(e, LeadFlowError::MalformedPayload)) {
            gate.forget(&accepted);
        }
        done
    }

    /// Capture a lead the gate already accepted. A caller that admitted the event itself (the
    /// event hub, `T-WF-940`) comes in here, so there is one gate and no second way in.
    #[allow(clippy::too_many_arguments)]
    pub fn ingest_admitted<S: Store>(
        &mut self,
        owner: &str,
        channel: LeadChannel,
        accepted: &Accepted,
        body: &str,
        now: Option<u64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<LeadIngestOutcome, LeadFlowError> {
        let payload: LeadPayload =
            serde_json::from_str(body).map_err(|_| LeadFlowError::MalformedPayload)?;

        let input = LeadInput {
            source: channel.as_record_source(),
            source_label: accepted.source().to_string(),
            source_event_id: accepted.event_id().to_string(),
            display_name: payload.display_name,
            phone: payload.phone,
            email: payload.email,
            note: payload.note,
        };

        match self
            .customers
            .capture_lead(owner, input, now, ledger, scanner)?
        {
            CaptureOutcome::Created {
                record,
                merge_suggestions,
            } => Ok(LeadIngestOutcome::Created {
                record,
                merge_suggestions,
            }),
            CaptureOutcome::DuplicateEvent { existing_alias } => {
                Ok(LeadIngestOutcome::DuplicateDropped {
                    existing_alias: Some(existing_alias),
                })
            }
        }
    }

    /// Resolve a pending duplicate question (`Owner` or `Manager` only).
    #[allow(clippy::too_many_arguments)]
    pub fn resolve_duplicate<S: Store>(
        &mut self,
        owner: &str,
        role: Role,
        suggestion_id: &str,
        decision: MergeDecision,
        now: Option<u64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<MergeStatus, LeadFlowError> {
        Ok(self.customers.resolve_merge(
            owner,
            role,
            suggestion_id,
            decision,
            now,
            ledger,
            scanner,
        )?)
    }

    /// Preview an import batch (e.g. 120 rows) without saving anything (`BP-2.1.1.3`).
    pub fn preview_import(
        &self,
        owner: &str,
        rows: &[ImportRow],
    ) -> Result<ImportPreview, LeadFlowError> {
        Ok(self.customers.preview_import(owner, rows)?)
    }

    /// Confirm and save a previously previewed import (`Owner` or `Manager` only).
    #[allow(clippy::too_many_arguments)]
    pub fn confirm_import<S: Store>(
        &mut self,
        owner: &str,
        role: Role,
        preview: &ImportPreview,
        approved_preview_id: &str,
        now: Option<u64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<ImportSummary, LeadFlowError> {
        Ok(self.customers.confirm_import(
            owner,
            role,
            preview,
            approved_preview_id,
            now,
            ledger,
            scanner,
        )?)
    }
}
