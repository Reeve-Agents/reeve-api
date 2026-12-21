//! T-AG-810 and T-AG-811: the FAILED AUDIT loop between the Auditor, the Builder and the owner.
//!
//! One request moves through these states:
//!
//! ```text
//! Draft -> AUDIT -> Passed audit -> Active            (only with the owner's approval)
//!            |
//!            v
//!       FAILED AUDIT -> Draft            (the Builder fixes; the next round)
//!            |
//!            v  after 3 failed rounds
//!       Owner decision                   (no 4th automated build)
//! ```
//!
//! A round is one build and one audit. The first build is round 1, so the Builder gets at most two
//! fix attempts ([`MAX_ROUNDS`] is 3). After the third failed audit the status moves to the owner's
//! decision and no further build starts. A pass never activates anything by itself: [`Request::activate`]
//! needs the owner's approval of the exact version that was audited.
//!
//! [`drive`] runs the whole loop with a [`Builder`] and an [`AuditorPort`] behind traits, so a test can
//! use an always-failing mock Auditor. Every finished round saves a receipt and words a verdict
//! ([`crate::complete`]). The Builder only ever receives a [`Feedback`] ([`crate::feedback`]).
//!
//! The same loop fits a rent reminder, an invoice, a bill, a subscription notice or a post.

use crate::audit_report::{complete, Completed, RunInfo};
use crate::feedback::Feedback;
use crate::freeze::Frozen;
use crate::ledger_bridge::{DecisionRecord, OwnerDecision};
use crate::verdict_copy::{AuditSummary, Lang};
use crate::version_audit::{
    verify_owner_approval, verify_version_audit, workflow_hash, BoundAudit, VersionAuditError,
};
use reeve_receipts::{Ledger, PiiScanner, Store};
use serde_json::Value;
use std::fmt;

/// The most build-and-audit rounds per request.
pub const MAX_ROUNDS: u32 = 3;

/// Where a version stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Draft,
    Audit,
    FailedAudit,
    /// The audit passed. The owner has not approved yet.
    Passed,
    /// The Builder could not fix it in time. The owner decides.
    OwnerDecision,
    Active,
}

impl Status {
    /// The status name used in the plan and the backlog.
    pub fn name(self) -> &'static str {
        match self {
            Status::Draft => "Draft",
            Status::Audit => "AUDIT",
            Status::FailedAudit => "FAILED AUDIT",
            Status::Passed => "Passed audit",
            Status::OwnerDecision => "Owner decision",
            Status::Active => "Active",
        }
    }
}

/// What follows a failed audit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// The Builder fixes it. `round` is the round that starts.
    Repair { round: u32 },
    /// The cap is reached. The owner decides.
    OwnerDecision,
}

/// A move the state machine refused. The status did not change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransitionError {
    /// The move is not allowed from this status.
    WrongStatus { from: Status, wanted: &'static str },
    /// Three rounds were used. No further automated build.
    CapReached,
    /// Activation needs the owner's approval of the audited version.
    NotApproved,
}

impl fmt::Display for TransitionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TransitionError::WrongStatus { from, wanted } => {
                write!(f, "cannot {wanted} from {}", from.name())
            }
            TransitionError::CapReached => write!(f, "no further automated round"),
            TransitionError::NotApproved => write!(f, "the owner has not approved this version"),
        }
    }
}

impl std::error::Error for TransitionError {}

/// One request's progress.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    status: Status,
    rounds: u32,
    audited: Option<String>,
}

impl Default for Request {
    fn default() -> Self {
        Request::new()
    }
}

impl Request {
    pub fn new() -> Request {
        Request {
            status: Status::Draft,
            rounds: 0,
            audited: None,
        }
    }

    pub fn status(&self) -> Status {
        self.status
    }

    /// Audits started so far.
    pub fn rounds(&self) -> u32 {
        self.rounds
    }

    fn require(&self, from: Status, wanted: &'static str) -> Result<(), TransitionError> {
        if self.status == from {
            Ok(())
        } else {
            Err(TransitionError::WrongStatus {
                from: self.status,
                wanted,
            })
        }
    }

    /// Draft -> AUDIT for this version. Starts a round.
    pub fn start_audit(&mut self, version_hash: &str) -> Result<(), TransitionError> {
        self.require(Status::Draft, "start an audit")?;
        if self.rounds >= MAX_ROUNDS {
            return Err(TransitionError::CapReached);
        }
        self.rounds += 1;
        self.audited = Some(version_hash.to_string());
        self.status = Status::Audit;
        Ok(())
    }

    /// AUDIT -> Passed audit, or AUDIT -> FAILED AUDIT.
    pub fn finish_audit(&mut self, passed: bool) -> Result<Status, TransitionError> {
        self.require(Status::Audit, "finish an audit")?;
        self.status = if passed {
            Status::Passed
        } else {
            Status::FailedAudit
        };
        Ok(self.status)
    }

    /// FAILED AUDIT -> Draft (the Builder fixes), or -> Owner decision when the cap is reached.
    pub fn after_failure(&mut self) -> Result<Next, TransitionError> {
        self.require(Status::FailedAudit, "repair")?;
        if self.rounds >= MAX_ROUNDS {
            self.status = Status::OwnerDecision;
            return Ok(Next::OwnerDecision);
        }
        self.status = Status::Draft;
        Ok(Next::Repair {
            round: self.rounds + 1,
        })
    }

    /// Passed audit -> Active. Needs the owner's approval of the version that was audited.
    pub fn activate(&mut self, approval: &DecisionRecord<'_>) -> Result<(), TransitionError> {
        self.require(Status::Passed, "activate")?;
        let same_version = self.audited.as_deref() == Some(approval.version_hash);
        if approval.decision != OwnerDecision::Approved
            || approval.credential_id.trim().is_empty()
            || !same_version
        {
            return Err(TransitionError::NotApproved);
        }
        self.status = Status::Active;
        Ok(())
    }

    /// Passed audit -> Active only when the ledger holds a passing bound audit for `frozen` and
    /// `expected_suite_version` plus a verified owner approval for the same exact version hash.
    pub fn activate_verified<S: Store>(
        &mut self,
        ledger: &Ledger<S>,
        frozen: &Frozen,
        expected_suite_version: &str,
        approval: &DecisionRecord<'_>,
    ) -> Result<BoundAudit, VersionAuditError> {
        if self.status != Status::Passed {
            return Err(VersionAuditError::MissingAudit);
        }
        let actual = workflow_hash(frozen.bundle())?;
        if actual != frozen.hash() {
            return Err(VersionAuditError::VersionMismatch {
                expected: frozen.hash().to_string(),
                actual,
            });
        }
        match self.audited.as_deref() {
            Some(audited) if audited == frozen.hash() => {}
            Some(audited) => {
                return Err(VersionAuditError::VersionMismatch {
                    expected: audited.to_string(),
                    actual: frozen.hash().to_string(),
                });
            }
            None => return Err(VersionAuditError::MissingAudit),
        }
        if approval.decision != OwnerDecision::Approved
            || approval.credential_id.trim().is_empty()
            || approval.version_hash != frozen.hash()
        {
            return Err(VersionAuditError::NotApproved);
        }
        let entries = ledger
            .store()
            .entries()
            .map_err(|_| VersionAuditError::BrokenLedger)?;
        let bound = verify_version_audit(&entries, frozen.hash(), expected_suite_version)?;
        verify_owner_approval(&entries, frozen.hash(), Some(approval.rulebook_id))?;
        self.status = Status::Active;
        Ok(bound)
    }
}

/// Builds a version. It sees feedback only through [`Feedback`].
pub trait Builder {
    /// Build the first version (`None`) or a fix (`Some`). Returns the version hash.
    fn build(&mut self, feedback: Option<&Feedback>) -> String;
}

/// Audits one version.
pub trait AuditorPort {
    fn audit(&mut self, version_hash: &str) -> AuditSummary;
}

/// What [`drive`] needs besides the two sides.
#[derive(Debug, Clone)]
pub struct Config<'a> {
    /// ISO time written on every receipt of this loop.
    pub at: &'a str,
    /// Receipts use `<run_id>-r<round>`.
    pub run_id: &'a str,
    pub lang: Lang,
    /// Strings the Builder must never receive: planted-defect ids, fixture values, test inputs.
    pub withheld: Vec<String>,
}

/// Why the loop stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stop {
    /// Audited and passed. Waiting for the owner's approval.
    Passed,
    /// Three failed rounds. The owner decides.
    OwnerDecision,
    /// The ledger refused a receipt. Nothing moved on.
    NotSaved,
    /// The feedback held a withheld value, so it was not sent. Nothing moved on.
    FeedbackBlocked,
}

impl Stop {
    /// What the owner reads when the loop stops.
    pub fn owner_line(&self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Stop::Passed, Lang::English) => "The checks passed. Waiting for your approval.",
            (Stop::Passed, Lang::Indonesian) => "Pemeriksaan lolos. Menunggu persetujuan Anda.",
            (Stop::OwnerDecision, Lang::English) => {
                "Reeve tried three times and could not fix it. It is your decision now."
            }
            (Stop::OwnerDecision, Lang::Indonesian) => {
                "Reeve sudah mencoba tiga kali dan belum berhasil. Sekarang keputusan ada di Anda."
            }
            (Stop::NotSaved, Lang::English) => {
                "Reeve could not save the result, so it stopped. Nothing went live."
            }
            (Stop::NotSaved, Lang::Indonesian) => {
                "Reeve tidak bisa menyimpan hasilnya, jadi berhenti. Tidak ada yang berjalan."
            }
            (Stop::FeedbackBlocked, Lang::English) => {
                "Reeve stopped the repair to keep the checks private. Nothing went live."
            }
            (Stop::FeedbackBlocked, Lang::Indonesian) => {
                "Reeve menghentikan perbaikan agar pemeriksaan tetap rahasia. Tidak ada yang berjalan."
            }
        }
    }
}

/// What the loop did.
#[derive(Debug, Clone)]
pub struct Outcome {
    pub status: Status,
    pub stop: Stop,
    pub rounds: u32,
    /// One finished audit per round: the verdict and the receipt.
    pub reports: Vec<Completed>,
    /// The payloads sent to the Builder, in order. The first build gets none.
    pub feedback_sent: Vec<Value>,
}

/// Run build, audit and repair until the audit passes, the cap is reached, or something must stop.
pub fn drive<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    builder: &mut dyn Builder,
    auditor: &mut dyn AuditorPort,
    cfg: &Config<'_>,
) -> Outcome {
    let mut req = Request::new();
    let mut feedback: Option<Feedback> = None;
    let mut reports = Vec::new();
    let mut feedback_sent = Vec::new();
    let stop = loop {
        let hash = builder.build(feedback.as_ref());
        if req.start_audit(&hash).is_err() {
            break Stop::OwnerDecision;
        }
        let summary = auditor.audit(&hash);
        let run_id = format!("{}-r{}", cfg.run_id, req.rounds());
        let run = RunInfo {
            at: cfg.at,
            run_id: &run_id,
            version_hash: &hash,
        };
        let done = complete(ledger, scanner, &run, &summary, cfg.lang);
        let saved = done.saved();
        let passed = done.passed();
        reports.push(done);
        if !saved {
            break Stop::NotSaved;
        }
        if req.finish_audit(passed).is_err() {
            break Stop::NotSaved;
        }
        if passed {
            break Stop::Passed;
        }
        match req.after_failure() {
            Ok(Next::Repair { round }) => {
                let next = Feedback::from_summary(&summary, round);
                match next.release(&cfg.withheld) {
                    Ok(payload) => feedback_sent.push(payload),
                    Err(_) => break Stop::FeedbackBlocked,
                }
                feedback = Some(next);
            }
            _ => break Stop::OwnerDecision,
        }
    };
    Outcome {
        status: req.status(),
        stop,
        rounds: req.rounds(),
        reports,
        feedback_sent,
    }
}
