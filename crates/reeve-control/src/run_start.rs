//! Starting a run from a schedule tick (T-WF-850, T-WF-851, BP-13.1.1, F-WF-03, F-WF-05, F-CT-01).
//!
//! A tick says "it is time to look at this automation". [`RunStarter::tick`] decides what happens:
//!
//! - **Only the live version of a scheduled automation starts.** A retired version or a draft is
//!   parked, a trigger that is not a schedule or an unknown automation is ignored. Each of these
//!   writes one receipt and starts nothing.
//! - **Fail closed before every run.** Before a run starts, the stored version is read back,
//!   hashed again and checked against a passing audit receipt for the current suite
//!   ([`verify_audited_version`]); one changed byte or missing audit is refused. The pause switch
//!   ([`PauseFlag`]) and a paused ledger also stop the run. Each refusal writes one receipt and
//!   raises one decision message, "Resume paused automations?" ([`resume_template`]).
//! - **Receipt first.** The "started" receipt is written before [`Outcome::Started`] is returned.
//!   If it cannot be written (a paused ledger refuses every write), nothing starts.
//!
//! The pause switch is minimal on purpose: how the owner sets it from the app is still an open
//! decision. Time comes from the caller as Unix seconds (`None` when the clock is not available).
//! Library only: no network, no clock, no model. The same steps serve a rent reminder, an invoice,
//! a bill, a subscription notice or a post.

use crate::connector_consent::{check_workflow_connectors, ConnectorBlock};
use crate::connector_health::{check_workflow_health, HealthBlock};
use crate::p2_defs::{Choice, OnSilence, P2Template, Undo};
use crate::workflow_scope::{RunPlan, ScopeBook, ScopeRefusal};
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{
    append_checked, sha256_hex, Body, GuardError, Ledger, LifecycleBody, LifecycleEvent,
    PiiScanner, Store,
};
use reeve_verify::{verify_stored_version_audit, BoundAudit, VersionAuditError};
use reeve_workflow::triggers::{validate, Refusal, Trigger};
use std::collections::BTreeSet;
use std::fmt;

/// Where an automation version is in its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkflowState {
    /// Approved by the owner and live.
    Active,
    /// Replaced by a newer version or switched off. Never runs.
    Retired,
    /// Still being written or checked. Never runs.
    Draft,
}

/// What the scheduler knows about one automation.
#[derive(Debug)]
pub struct WorkflowRecord {
    pub id: String,
    pub state: WorkflowState,
    pub trigger: Trigger,
    /// The hash the owner approved.
    pub approved_hash: String,
    /// The stored version, as written when it was frozen.
    pub stored_version: String,
}

/// One schedule tick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tick {
    pub workflow_id: String,
    /// Unix seconds; `None` when the clock is not available.
    pub at: Option<u64>,
}

/// The pause switch. A run never starts while it is on.
#[derive(Debug, Default, Clone)]
pub struct PauseFlag {
    paused: bool,
}

impl PauseFlag {
    pub fn pause(&mut self) {
        self.paused = true;
    }

    pub fn resume(&mut self) {
        self.paused = false;
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }
}

/// Why a tick did not start a run. The short code is what the receipt carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skip {
    /// The version was replaced or switched off.
    Retired,
    /// The automation is still a draft.
    Draft,
    /// The trigger is not a schedule.
    NotSchedule,
    /// The schedule itself is not valid.
    BadSchedule,
    /// No automation has this id.
    Unknown,
    /// Automations are paused.
    Paused,
    /// The stored version no longer matches what the owner approved.
    VersionChanged,
    /// The stored version has no passing audit receipt for the current suite.
    Unaudited,
    /// Three checks in a row failed, so this automation stopped until the owner decides.
    Stopped,
    /// A connector this automation needs was disconnected or blocked as suspect (T-CN-921).
    ConnectorBlocked,
    /// The run goes beyond what the owner approved (BR-031), or nothing is approved for it.
    OutsideScope,
}

impl Skip {
    pub fn code(self) -> &'static str {
        match self {
            Skip::Retired => "retired",
            Skip::Draft => "draft",
            Skip::NotSchedule => "not_schedule",
            Skip::BadSchedule => "bad_schedule",
            Skip::Unknown => "unknown_workflow",
            Skip::Paused => "paused",
            Skip::VersionChanged => "version_changed",
            Skip::Unaudited => "unaudited",
            Skip::Stopped => "stopped_after_failures",
            Skip::ConnectorBlocked => "connector_blocked",
            Skip::OutsideScope => "outside_workflow",
        }
    }

    /// Parked means the owner could still act on it; ignored means it was not for this runtime.
    pub fn is_parked(self) -> bool {
        matches!(self, Skip::Retired | Skip::Draft)
    }
}

/// What a tick did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// A run may start now. The receipt is already written.
    Started { run_id: String },
    /// Nothing started. One receipt was written.
    Skipped(Skip),
}

/// A tick that was also checked against the approved scope (BR-031).
#[derive(Debug)]
pub struct ScopedTick {
    pub result: TickResult,
    /// Why the run was refused, with the decision card in both languages. `None` when the run
    /// started, or when the same refusal is already open.
    pub refusal: Option<Box<ScopeRefusal>>,
}

/// The result of one tick: what happened and any decision message raised.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TickResult {
    pub outcome: Outcome,
    pub card: Option<P2Template>,
}

#[derive(Debug)]
pub enum StartError {
    /// The clock is not available, so nothing is decided and nothing is written.
    ClockUnavailable,
    /// The receipt ledger could not be read or verified, so nothing runs.
    Ledger,
    /// The receipt could not be written, so nothing started.
    Receipt(GuardError),
}

impl StartError {
    /// The words for the owner.
    pub fn owner_message(&self) -> &'static str {
        match self {
            StartError::Ledger => {
                "Reeve could not verify the saved check record, so nothing ran."
            }
            StartError::ClockUnavailable | StartError::Receipt(_) => {
                "Reeve could not record this check, so nothing ran. It will try again at the next check."
            }
        }
    }
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StartError::ClockUnavailable => write!(f, "the clock is not available"),
            StartError::Ledger => write!(f, "the saved check record could not be verified"),
            StartError::Receipt(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for StartError {}

/// T-VF-900: verify the stored version matches `approved_hash` AND has a passing audit receipt in
/// `ledger` for `expected_suite_version`. Fails closed on any missing or mismatched field.
pub fn verify_audited_version<S: Store>(
    ledger: &Ledger<S>,
    stored_version: &str,
    approved_hash: &str,
    expected_suite_version: &str,
) -> Result<BoundAudit, VersionAuditError> {
    let entries = ledger
        .store()
        .entries()
        .map_err(|_| VersionAuditError::BrokenLedger)?;
    verify_stored_version_audit(
        &entries,
        stored_version,
        Some(approved_hash),
        expected_suite_version,
    )
}

fn choice(label: &str, recommended: bool) -> Choice {
    Choice {
        label: label.to_string(),
        recommended,
    }
}

/// The decision message "Resume paused automations?". Keeping them paused is the recommendation and
/// the safe default: a resume never skips the version check, so waiting costs nothing.
pub fn resume_template(subject: &str, cause: Skip) -> P2Template {
    let (reason, risk) = match cause {
        Skip::VersionChanged => (
            "The saved version no longer matches what you approved, so it stays stopped.",
            "If you resume, Reeve still refuses this version until you approve it again.",
        ),
        _ => (
            "Nothing changed since the pause, so waiting costs nothing.",
            "Resuming sends reminders again, starting at the next check.",
        ),
    };
    P2Template {
        name: "resume_paused".to_string(),
        question: "Resume paused automations?".to_string(),
        choices: vec![choice("Keep paused", true), choice("Resume", false)],
        reason: reason.to_string(),
        impact: format!("Nothing about {subject} runs while it is paused."),
        risk: risk.to_string(),
        cost: "free".to_string(),
        explain_first: format!(
            "Reeve stopped {subject} on purpose and checks again before every run."
        ),
        on_silence: OnSilence::Wait,
        silence_after: "08:00 tomorrow".to_string(),
        undo: Undo::Minutes(60),
    }
}

fn label(id: &str) -> String {
    format!("unknown-{}", &sha256_hex(id.as_bytes())[..8])
}

/// Decides every tick. Keeps which decision messages are still open so one problem raises one
/// message, not one per tick.
#[derive(Debug, Default)]
pub struct RunStarter {
    pub pause: PauseFlag,
    open_cards: BTreeSet<String>,
}

impl RunStarter {
    pub fn new() -> RunStarter {
        RunStarter::default()
    }

    /// The owner answered a "Resume paused automations?" message. A later problem raises a new one.
    pub fn close_card(&mut self, key: &str) {
        self.open_cards.remove(key);
    }

    pub fn open_cards(&self) -> Vec<&str> {
        self.open_cards.iter().map(String::as_str).collect()
    }

    pub(crate) fn receipt<S: Store>(
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        at: u64,
        run_id: String,
        event: LifecycleEvent,
        reason: Option<&str>,
    ) -> Result<(), StartError> {
        append_checked(
            ledger,
            scanner,
            &Body::Lifecycle(LifecycleBody {
                at: wib_timestamp(at as i64),
                run_id,
                event,
                operation_id: None,
                reason: reason.map(str::to_string),
                receipt_hash: None,
            }),
        )
        .map(|_| ())
        .map_err(StartError::Receipt)
    }

    pub(crate) fn skip<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        at: u64,
        run_id: String,
        why: Skip,
        subject: &str,
    ) -> Result<TickResult, StartError> {
        Self::receipt(
            ledger,
            scanner,
            at,
            run_id,
            LifecycleEvent::ScheduleSkipped,
            Some(why.code()),
        )?;
        let card = matches!(why, Skip::Paused | Skip::VersionChanged).then(|| {
            let key = if why == Skip::Paused {
                "paused".to_string()
            } else {
                format!("version:{subject}")
            };
            (key, resume_template(subject, why))
        });
        let card = card.and_then(|(key, t)| self.open_cards.insert(key).then_some(t));
        Ok(TickResult {
            outcome: Outcome::Skipped(why),
            card,
        })
    }

    /// Decide one tick, and check the whole run against what the owner approved before it starts
    /// (BR-031). `plan` is what the run is about to do: its version, steps, channels, recipients,
    /// message count, amount and level. A run that goes beyond the approval, or has no approval in
    /// the book or the ledger, is skipped with [`Skip::OutsideScope`], one receipt is written and
    /// no "started" receipt exists. The pause and the version check still come first. `subject` is
    /// the owner's own noun for the automation, for example "rent reminders", used in the decision
    /// message. `expected_suite_version` must match the passing audit receipt in `ledger`. There
    /// is no tick without this check: a run starts only inside the owner's approval.
    #[allow(clippy::too_many_arguments)]
    pub fn tick_in_scope<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        records: &[WorkflowRecord],
        tick: &Tick,
        subject: &str,
        expected_suite_version: &str,
        gate: (&mut ScopeBook, &RunPlan),
    ) -> Result<ScopedTick, StartError> {
        let plain = |result: TickResult| ScopedTick {
            result,
            refusal: None,
        };
        let at = tick.at.ok_or(StartError::ClockUnavailable)?;
        let Some(rec) = records.iter().find(|r| r.id == tick.workflow_id) else {
            let run_id = format!("tick-{}-{at}", label(&tick.workflow_id));
            return self
                .skip(ledger, scanner, at, run_id, Skip::Unknown, subject)
                .map(plain);
        };
        let run_id = format!("tick-{}-{at}", rec.id);
        let early = match rec.state {
            WorkflowState::Retired => Some(Skip::Retired),
            WorkflowState::Draft => Some(Skip::Draft),
            WorkflowState::Active => match validate(&rec.trigger) {
                Ok(()) => None,
                Err(Refusal::ScheduleOnly) => Some(Skip::NotSchedule),
                Err(_) => Some(Skip::BadSchedule),
            },
        };
        if let Some(why) = early {
            return self
                .skip(ledger, scanner, at, run_id, why, subject)
                .map(plain);
        }
        if self.pause.is_paused() {
            return self
                .skip(ledger, scanner, at, run_id, Skip::Paused, subject)
                .map(plain);
        }
        match verify_audited_version(
            ledger,
            &rec.stored_version,
            &rec.approved_hash,
            expected_suite_version,
        ) {
            Ok(_) => {}
            Err(VersionAuditError::BrokenLedger) => return Err(StartError::Ledger),
            Err(
                VersionAuditError::VersionMismatch { .. }
                | VersionAuditError::MalformedVersion(_)
                | VersionAuditError::InvalidVersionHash
                | VersionAuditError::Bundle(_),
            ) => {
                let key = rec.id.clone();
                return self
                    .skip(ledger, scanner, at, run_id, Skip::VersionChanged, &key)
                    .map(plain);
            }
            Err(
                VersionAuditError::MissingSuiteVersion
                | VersionAuditError::MissingAudit
                | VersionAuditError::AuditFailed
                | VersionAuditError::NotApproved
                | VersionAuditError::ReceiptSave(_),
            ) => {
                return self
                    .skip(ledger, scanner, at, run_id, Skip::Unaudited, subject)
                    .map(plain);
            }
        }
        // The whole run is checked before the "started" receipt exists (BR-031). The plan is
        // always judged for the workflow that is starting, so one approval cannot cover a run
        // of another workflow.
        let (book, plan) = gate;
        let plan = RunPlan {
            workflow_id: rec.id.clone(),
            ..plan.clone()
        };
        match check_workflow_connectors(ledger, &rec.id, &plan.channels) {
            Ok(()) => {}
            Err(ConnectorBlock::Unreadable) => return Err(StartError::Ledger),
            Err(_) => {
                return self
                    .skip(ledger, scanner, at, run_id, Skip::ConnectorBlocked, subject)
                    .map(plain);
            }
        }
        match check_workflow_health(ledger, at, &plan.channels, &rec.id) {
            Ok(()) => {}
            Err(HealthBlock::Unreadable) => return Err(StartError::Ledger),
            Err(_) => {
                return self
                    .skip(ledger, scanner, at, run_id, Skip::ConnectorBlocked, subject)
                    .map(plain);
            }
        }
        if let Err(why) = book.check_run(ledger, scanner, at, expected_suite_version, &plan) {
            let result = self.skip(ledger, scanner, at, run_id, Skip::OutsideScope, subject)?;
            return Ok(ScopedTick {
                result,
                refusal: Some(why),
            });
        }
        Self::receipt(
            ledger,
            scanner,
            at,
            run_id.clone(),
            LifecycleEvent::ScheduleStarted,
            None,
        )?;
        Ok(ScopedTick {
            result: TickResult {
                outcome: Outcome::Started { run_id },
                card: None,
            },
            refusal: None,
        })
    }
}
