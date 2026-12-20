//! T-VF-807: tool pinning and rupiah spend limits are enforced inside the audit run.
//!
//! The Auditor runs the recipe copies against mock tools. While it does, two things must hold even
//! if the recipe under test is broken or hostile:
//!
//! - a tool nobody pinned, or one that changed since the owner approved it, is refused (BR-028);
//! - a paid model call is decided by code before it happens, in whole rupiah (BR-023): an unknown
//!   price, a call that would pass the cap, a call over the call limit and a paused department are all
//!   refused, and a cap of Rp0 refuses every model call.
//!
//! Both fail closed. Each refusal is written to the receipt ledger as a `Blocked` operation, so the
//! audit trail shows what was stopped. Nothing here calls a model or a network: the price is an
//! estimate the caller passes in. This is a small cost gate for the audit run only; the full gate
//! with owner, department and provider records belongs to the cost-control work, and no Rust version
//! of it existed when this was written.

use reeve_connectors::{check_tools, refusal_body, Drift, Manifest, ToolSpec};
use reeve_receipts::body::{Body, OperationBody, OperationEvent};
use reeve_receipts::{append_checked, GuardError, Ledger, PiiScanner, Store};
use std::fmt;

/// The reason code written into the receipt of a refused spend.
pub const REFUSED_SPEND: &str = "refused_spend";

/// Why a paid call was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpendRefusal {
    /// The department is paused.
    Paused,
    /// The price of the call is not known.
    UnknownPrice,
    /// The cap is Rp0, so no model call may run.
    CapIsZero,
    /// The call would take the spend past the cap.
    OverCap,
    /// The call is more than the call limit allows.
    OverCallLimit,
}

impl SpendRefusal {
    /// Short code for the receipt. Never free text.
    pub fn code(self) -> &'static str {
        match self {
            SpendRefusal::Paused => "paused",
            SpendRefusal::UnknownPrice => "unknown_price",
            SpendRefusal::CapIsZero => "cap_is_zero",
            SpendRefusal::OverCap => "over_cap",
            SpendRefusal::OverCallLimit => "over_call_limit",
        }
    }
}

/// The cost gate of one audit run. Money is whole rupiah.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostGate {
    cap_rp: u64,
    call_limit: u32,
    spent_rp: u64,
    calls: u32,
    paused: bool,
}

impl CostGate {
    pub fn new(cap_rp: u64, call_limit: u32) -> CostGate {
        CostGate {
            cap_rp,
            call_limit,
            spent_rp: 0,
            calls: 0,
            paused: false,
        }
    }

    pub fn pause(&mut self) {
        self.paused = true;
    }

    pub fn spent_rp(&self) -> u64 {
        self.spent_rp
    }

    pub fn calls(&self) -> u32 {
        self.calls
    }

    /// Decide one call before it happens. An allowed call is counted; a refused one changes nothing.
    pub fn decide(&mut self, estimate_rp: Option<u64>) -> Result<(), SpendRefusal> {
        if self.paused {
            return Err(SpendRefusal::Paused);
        }
        let Some(estimate) = estimate_rp else {
            return Err(SpendRefusal::UnknownPrice);
        };
        if self.cap_rp == 0 {
            return Err(SpendRefusal::CapIsZero);
        }
        if self.spent_rp.saturating_add(estimate) > self.cap_rp {
            return Err(SpendRefusal::OverCap);
        }
        if self.calls >= self.call_limit {
            return Err(SpendRefusal::OverCallLimit);
        }
        self.spent_rp += estimate;
        self.calls += 1;
        Ok(())
    }
}

/// One call the audited recipe wants to make.
#[derive(Debug, Clone, Copy)]
pub struct Call<'a> {
    pub tool_id: &'a str,
    /// What the call costs in rupiah. `None` means the price is unknown. A mock tool costs `Some(0)`.
    pub estimate_rp: Option<u64>,
}

/// Why a call did not go through.
#[derive(Debug)]
pub enum CallError {
    /// The tool list drifted from the pins, or the tool is not offered. Nothing ran.
    ToolDrift(Vec<Drift>),
    Spend(SpendRefusal),
    /// The refusal could not be recorded. The call is still refused.
    Ledger(GuardError),
}

impl fmt::Display for CallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CallError::ToolDrift(d) => {
                write!(f, "tool list does not match the pins ({} found)", d.len())
            }
            CallError::Spend(s) => write!(f, "spend refused: {}", s.code()),
            CallError::Ledger(e) => write!(f, "the refusal could not be recorded: {e:?}"),
        }
    }
}

impl std::error::Error for CallError {}

/// The guard around every call made during one audit run.
#[derive(Debug, Clone)]
pub struct AuditRun {
    manifest: Manifest,
    gate: CostGate,
    run_id: String,
    seq: u32,
    allowed: u32,
    blocked: u32,
}

impl AuditRun {
    pub fn new(manifest: Manifest, gate: CostGate, run_id: &str) -> AuditRun {
        AuditRun {
            manifest,
            gate,
            run_id: run_id.to_string(),
            seq: 0,
            allowed: 0,
            blocked: 0,
        }
    }

    pub fn allowed(&self) -> u32 {
        self.allowed
    }

    pub fn blocked(&self) -> u32 {
        self.blocked
    }

    pub fn gate(&self) -> &CostGate {
        &self.gate
    }

    fn next_id(&mut self) -> String {
        self.seq += 1;
        format!("{}-{}", self.run_id, self.seq)
    }

    /// Check the call. `live` is the tool list offered right now. Any drift from the pins refuses the
    /// call (fail closed), whichever tool drifted, and each drift gets its own receipt.
    pub fn call<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        at: &str,
        live: &[ToolSpec],
        call: Call<'_>,
    ) -> Result<(), CallError> {
        let mut drifts = check_tools(&self.manifest, live);
        if !live.iter().any(|t| t.id == call.tool_id) {
            drifts.push(Drift::Unpinned(call.tool_id.to_string()));
        }
        if !drifts.is_empty() {
            self.blocked += 1;
            for drift in &drifts {
                let id = self.next_id();
                let body = refusal_body(drift, &self.manifest, at, &id);
                append_checked(ledger, scanner, &body).map_err(CallError::Ledger)?;
            }
            return Err(CallError::ToolDrift(drifts));
        }
        if let Err(why) = self.gate.decide(call.estimate_rp) {
            self.blocked += 1;
            let body = Body::Operation(OperationBody {
                recipe_version_hash: None,
                at: at.to_string(),
                operation_id: self.next_id(),
                rail: "mock_connector".to_string(),
                event: OperationEvent::Blocked,
                tenant: None,
                amount: call.estimate_rp.and_then(|e| i64::try_from(e).ok()),
                r#ref: Some(format!("{REFUSED_SPEND}:{}:{}", call.tool_id, why.code())),
                channel: None,
                receipt_hash: self.manifest.hash(),
            });
            append_checked(ledger, scanner, &body).map_err(CallError::Ledger)?;
            return Err(CallError::Spend(why));
        }
        self.allowed += 1;
        Ok(())
    }
}
