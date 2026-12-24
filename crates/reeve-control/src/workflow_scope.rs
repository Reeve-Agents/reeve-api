//! T-CT-014 (F-CT-01, BR-031, KEP-17): a run does only what the approved workflow says.
//!
//! Reeve is flexible while the owner builds a workflow and strict once it runs. After the owner
//! approves a workflow, a run may use **exactly** the steps, channels, people and limits that were
//! approved. Anything else is refused, a receipt records the refusal, and the owner gets one
//! decision card (the P2 shape) with "keep it as approved" as the recommendation.
//!
//! What counts as outside the approval:
//!
//! - **An extra step**: a step that is not in the approved list.
//! - **Another channel**: a way of sending that was not approved.
//! - **An extra person**: a recipient alias that is not on the approved list.
//! - **A raised limit**: more messages, a bigger amount or more freedom (a higher level, BR-001)
//!   than the approval allows.
//! - **An edited workflow**: the version that is about to run is not the version that was approved.
//!   It stays refused until the owner approves the new version again.
//! - **No approval on record**, or a ledger that cannot be read: nothing runs (fail closed).
//!
//! **The approval lives in the receipt ledger.** [`ScopeBook::approve`] writes one `approval`
//! receipt (rulebook [`RULEBOOK`]) that names the scope by its hash ([`ApprovedScope::hash`]).
//! The scope data itself may be stored anywhere, but it is only trusted while the ledger holds an
//! approval for exactly those bytes. So adding a recipient to a stored scope changes its hash and
//! the approval no longer matches: the run is refused (BR-026, BR-027).
//!
//! **Where it is checked.** [`ScopeBook::check_run`] gates a whole run before it starts (called by
//! [`crate::run_start::RunStarter::tick_in_scope`]), and [`crate::dispatch::dispatch_due_in_scope`] gates every
//! message right before it is sent with [`ScopeBook::prove_message`]. That call is the only way to
//! get a [`ScopeProof`], and a real connector sends only when it holds a proof that covers the
//! message (`Connector::send_scoped`), so a direct call to a connector reaches no transport. It is the only sweep: there is no send path without it, and a
//! workflow with no approved scope sends nothing. Saved scopes come back at app start with
//! [`book_at_start`] (which uses [`ScopeBook::restore`] and fails closed) and still need their approval in the ledger. Both checks sit
//! next to the global pause (T-CT-900): a pause still wins, and the scope gate only adds refusals.
//! The same rules fit rent reminders, invoices, bills, subscription notices and posts alike.
//!
//! **The message limit is per run, not per sweep.** At the send gate the count of messages in the
//! run comes from the send receipts already in the ledger ([`messages_in_run`]), so a third
//! message held by a limit of two is still refused in every later sweep and after a restart. The
//! count is read and the send receipt is written in the same turn, under the one `&mut Ledger`,
//! so two sweeps cannot both see free room. A run id that cannot be found, or a ledger that
//! cannot be read, counts as over the limit (fail closed). Amounts are not summed at the send
//! gate: an outbox message carries no amount, and the amount limit is checked for the whole run
//! by [`ScopeBook::check_run`].
//!
//! **One problem, one card.** The same refusal raised again by the next sweep writes no second
//! receipt and builds no second card, until the owner approves a new scope for that workflow.
//!
//! No receipt or card holds a name, a contact, an amount from a person or a hash: receipts carry
//! short codes, cards carry counts. Library only: no network, no clock of its own (time comes in
//! as Unix seconds), no model calls.

use crate::clarify::explain_label;
use crate::global_pause::{credential_ok, PasskeyRecord};
use crate::limits::Level;
use crate::outbox::IdempotencyKey;
use crate::p2_defs::{Choice, OnSilence, P2Template, Undo};
use crate::role::Role;
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{
    append_checked, canonical_json, sha256_hex, short_id, verify, Body, Entry, GuardError, Ledger,
    OperationBody, OperationEvent, PiiScanner, Store,
};
use reeve_verify::{decisions_for, verify_version_audit, Lang, OwnerDecision, VersionAuditError};
use reeve_workflow::graph::{Graph, GraphError};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// The rail name on a refusal receipt.
pub const RAIL: &str = "control";
/// The rulebook name on the scope approval.
pub const RULEBOOK: &str = "workflow_scope";

/// The most a run may use, as the owner approved it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScopeLimits {
    /// Most messages in one run. A run is counted across every sweep, from the send receipts
    /// already in the ledger (sent plus reserved), never from the current batch: a message held
    /// by this limit does not go out later, in the next sweep, either (KEP-17).
    pub max_messages: u32,
    /// Largest amount a run may touch, in whole rupiah. 0 means the workflow touches no money.
    pub max_amount: i64,
    /// The most freedom any step may have (BR-001). `Level::Ask` means every step asks first.
    pub max_level: Level,
}

fn level_word(level: Level) -> &'static str {
    match level {
        Level::Ask => "ask",
        Level::AskIfUnusual => "ask_if_unusual",
        Level::DoAndReport => "do_and_report",
        Level::Do => "do",
    }
}

/// What the owner approved for one workflow: the version, the steps, the channels, the people and
/// the limits. Built when the owner approves; changed only by approving again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovedScope {
    /// Which automation, for example `rent-reminders` or `invoice-nudges`.
    pub workflow_id: String,
    /// The owner's own words for it, used on cards ("rent reminders"). Not part of the hash.
    pub subject: String,
    /// SHA-256 hex of the approved version.
    pub version_hash: String,
    pub steps: BTreeSet<String>,
    pub channels: BTreeSet<String>,
    /// Recipient aliases (pseudonyms), never names or contacts.
    pub recipients: BTreeSet<String>,
    pub limits: ScopeLimits,
}

fn set_of(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| (*s).to_string()).collect()
}

impl ApprovedScope {
    pub fn new(
        workflow_id: &str,
        subject: &str,
        version_hash: &str,
        steps: &[&str],
        channels: &[&str],
        recipients: &[&str],
        limits: ScopeLimits,
    ) -> ApprovedScope {
        ApprovedScope {
            workflow_id: workflow_id.to_string(),
            subject: subject.to_string(),
            version_hash: version_hash.to_string(),
            steps: set_of(steps),
            channels: set_of(channels),
            recipients: set_of(recipients),
            limits,
        }
    }

    /// SHA-256 over the canonical form of everything that is approved. The same scope always
    /// gives the same hash, and any change (one more recipient, a higher limit, another version)
    /// gives another one. The display label is not part of it.
    pub fn hash(&self) -> String {
        let value = json!({
            "workflow_id": self.workflow_id,
            "version_hash": self.version_hash,
            "steps": self.steps,
            "channels": self.channels,
            "recipients": self.recipients,
            "limits": {
                "max_messages": self.limits.max_messages,
                "max_amount": self.limits.max_amount,
                "max_level": level_word(self.limits.max_level),
            },
        });
        // A JSON value made only of strings, sorted sets and whole numbers always canonicalises.
        let text = canonical_json(&value).unwrap_or_default();
        sha256_hex(text.as_bytes())
    }

    fn shape_ok(&self) -> bool {
        slug_ok(&self.workflow_id)
            && is_sha256(&self.version_hash)
            && !self.steps.is_empty()
            && !self.channels.is_empty()
            && self.limits.max_amount >= 0
    }
}

fn is_sha256(v: &str) -> bool {
    v.len() == 64
        && v.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn slug_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// What one run is about to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunPlan {
    pub workflow_id: String,
    /// SHA-256 hex of the version that is about to run.
    pub version_hash: String,
    pub steps: Vec<String>,
    pub channels: Vec<String>,
    /// Recipient aliases.
    pub recipients: Vec<String>,
    /// How many messages this run sends.
    pub messages: u32,
    /// The largest amount this run touches, in whole rupiah.
    pub amount: i64,
    /// The freedom the run asks for.
    pub level: Level,
}

impl RunPlan {
    /// The plan for the most one run of a checked graph may do (T-WF-920).
    ///
    /// The graph has no send function: this plan is the only thing it hands over, and it still goes
    /// through [`ScopeBook::check_run`] and the send gate. The message count is an upper bound with
    /// loops at their maximum. The level is [`Level::Ask`] when every send and write asks first,
    /// else [`Level::Do`], so a graph that skips questions needs an approval that allows it.
    /// A graph that does not pass [`Graph::validate`] gives no plan.
    pub fn from_graph(graph: &Graph) -> Result<RunPlan, GraphError> {
        graph.validate()?;
        let shape = graph.run_shape();
        Ok(RunPlan {
            workflow_id: String::new(),
            version_hash: graph.content_hash(),
            steps: shape.steps,
            channels: shape.channels,
            recipients: shape.recipients,
            messages: shape.max_messages,
            amount: shape.max_amount,
            level: if shape.asks_first_everywhere {
                Level::Ask
            } else {
                Level::Do
            },
        })
    }

    /// [`RunPlan::from_graph`] for a graph whose send and write steps must name a connector
    /// that is pinned (T-CN-927, BR-028). `pinned_apps` are the app names of the pinned tool
    /// list. A step naming any other app gives [`GraphError::UnknownConnector`] and no plan.
    pub fn from_graph_with_connectors(
        graph: &Graph,
        pinned_apps: &std::collections::BTreeSet<String>,
    ) -> Result<RunPlan, GraphError> {
        graph.validate_with_connectors(pinned_apps)?;
        RunPlan::from_graph(graph)
    }

    /// Names the workflow this plan belongs to.
    pub fn for_workflow(mut self, workflow_id: &str) -> RunPlan {
        self.workflow_id = workflow_id.into();
        self
    }
}

/// Which limit was raised.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LimitKind {
    Messages,
    Amount,
    Level,
}

/// One way a run goes beyond the approval.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Violation {
    /// The approval cannot be checked (ledger unreadable). Nothing runs.
    Unreadable,
    /// No approval is on record for this workflow, or for these exact bytes.
    NotApproved,
    /// The version about to run is not the approved version.
    EditedWorkflow,
    /// No passing audit receipt is on record for this version and suite.
    NotAudited,
    /// The owner's latest answer for this version is not a yes: declined, a change was asked for,
    /// or the 24 hours to answer ran out and the deadline declined it (BR-027). Calls stay shut
    /// until the owner approves this version again.
    Revoked,
    ExtraStep(String),
    OtherChannel(String),
    ExtraRecipient(String),
    RaisedLimit(LimitKind),
}

impl Violation {
    /// A short code for receipts. Never a name.
    pub fn code(&self) -> &'static str {
        match self {
            Violation::Unreadable => "unreadable",
            Violation::NotApproved => "not_approved",
            Violation::EditedWorkflow => "edited",
            Violation::NotAudited => "not_audited",
            Violation::Revoked => "revoked",
            Violation::ExtraStep(_) => "step",
            Violation::OtherChannel(_) => "channel",
            Violation::ExtraRecipient(_) => "recipient",
            Violation::RaisedLimit(LimitKind::Messages) => "limit_messages",
            Violation::RaisedLimit(LimitKind::Amount) => "limit_amount",
            Violation::RaisedLimit(LimitKind::Level) => "limit_level",
        }
    }
}

/// Read the approval state of one scope hash from verified entries. The latest matching entry
/// wins, so a later decline revokes.
fn approval_state_in(entries: &[Entry], scope_hash: &str) -> bool {
    let mut approved = false;
    for e in entries {
        let f = e.fields();
        let text = |k: &str| f.get(k).and_then(|v| v.as_str());
        if text("kind") == Some("approval")
            && text("rulebook_id") == Some(RULEBOOK)
            && text("receipt_hash") == Some(scope_hash)
        {
            approved =
                f.get("outcome").is_none() && text("credential_id").is_some_and(|c| !c.is_empty());
        }
    }
    approved
}

/// Whether the receipt for a refusal was stored.
#[derive(Debug)]
pub enum ReceiptState {
    /// One `blocked` receipt was stored for this refusal.
    Written,
    /// The receipt could not be stored. The run is refused all the same.
    Failed(GuardError),
    /// The same refusal is already open: no second receipt and no second card.
    AlreadyOpen,
}

/// The decision card in both languages. Both pass [`crate::p2_defs::check`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScopeCard {
    pub english: P2Template,
    pub indonesian: P2Template,
}

impl ScopeCard {
    pub fn for_lang(&self, lang: Lang) -> &P2Template {
        match lang {
            Lang::English => &self.english,
            Lang::Indonesian => &self.indonesian,
        }
    }
}

/// A refused run or message. Nothing was started.
#[derive(Debug)]
pub struct ScopeRefusal {
    pub workflow_id: String,
    pub violations: Vec<Violation>,
    pub receipt: ReceiptState,
    /// The decision card. `None` when the same refusal is already open.
    pub card: Option<ScopeCard>,
}

impl ScopeRefusal {
    /// Plain words for the owner, in either language. No names, no codes.
    pub fn owner_message(&self, lang: Lang) -> &'static str {
        Self::message(lang)
    }

    /// The same words without a refusal in hand (view data lists them with the other states).
    pub fn message(lang: Lang) -> &'static str {
        match lang {
            Lang::English => {
                "Stopped: this goes beyond what you approved. Nothing was sent. Your other automations keep running."
            }
            Lang::Indonesian => {
                "Dihentikan: ini melampaui yang Anda setujui. Tidak ada yang terkirim. Otomatisasi Anda yang lain tetap berjalan."
            }
        }
    }
}

impl fmt::Display for ScopeRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let codes: Vec<&str> = self.violations.iter().map(Violation::code).collect();
        write!(f, "outside the approved workflow: {}", codes.join(", "))
    }
}

impl std::error::Error for ScopeRefusal {}

/// Why saved scopes were not put back. No scope was loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestoreError {
    /// The saved text is empty, cut off or not scopes.
    Unreadable,
    /// A saved scope is out of shape (bad id or version, no steps, no channels, a negative amount).
    BadScope,
    /// Two saved scopes name the same workflow.
    Duplicate,
}

impl RestoreError {
    /// Plain words for the owner. Nothing runs until they approve again.
    pub fn owner_message(self, lang: Lang) -> &'static str {
        match lang {
            Lang::English => {
                "Reeve could not read what you approved before, so nothing will run until you approve it again."
            }
            Lang::Indonesian => {
                "Reeve tidak bisa membaca persetujuan Anda sebelumnya, jadi tidak ada yang berjalan sampai Anda menyetujuinya lagi."
            }
        }
    }
}

/// The scope book an app starts with, and what to tell the owner when saved scopes were unreadable.
#[derive(Debug)]
pub struct BookAtStart {
    /// The book to use. Empty when nothing was saved or the saved text could not be read.
    pub book: ScopeBook,
    /// Set when saved text existed but was not put back. Show [`RestoreError::owner_message`].
    pub unreadable: Option<RestoreError>,
}

/// Build the scope book at app start (T-CT-903). `saved` is the text from [`ScopeBook::saved_text`],
/// or `None` on a first start. Fails closed: if the text cannot be read the book is empty, so every
/// run and every message is refused until the owner approves again. This never returns a partial
/// book. The caller that reads the saved text at real app start is still to be written.
pub fn book_at_start(saved: Option<&str>) -> BookAtStart {
    match saved {
        None => BookAtStart {
            book: ScopeBook::new(),
            unreadable: None,
        },
        Some(text) => match ScopeBook::restore(text) {
            Ok(book) => BookAtStart {
                book,
                unreadable: None,
            },
            Err(e) => BookAtStart {
                book: ScopeBook::new(),
                unreadable: Some(e),
            },
        },
    }
}

/// Why an approval was not stored. In every case nothing changed.
#[derive(Debug)]
pub enum ScopeError {
    /// Only the owner or a manager may approve a workflow.
    WrongRole,
    ClockUnavailable,
    /// Approving needs a passkey-approved record and none (or a malformed one) was given.
    NoPasskey,
    /// The scope is out of shape (bad id or version, no steps, no channels, a negative amount).
    BadScope,
    /// The receipt could not be stored.
    Receipt(GuardError),
}

impl ScopeError {
    pub fn owner_message(&self, lang: Lang) -> &'static str {
        match (self, lang) {
            (ScopeError::WrongRole, Lang::English) => {
                "Only the owner or a manager can approve a workflow. Nothing was changed."
            }
            (ScopeError::WrongRole, Lang::Indonesian) => {
                "Hanya pemilik atau manajer yang bisa menyetujui alur kerja. Tidak ada yang diubah."
            }
            (ScopeError::ClockUnavailable, Lang::English) => {
                "Reeve could not read the time, so nothing was changed."
            }
            (ScopeError::ClockUnavailable, Lang::Indonesian) => {
                "Reeve tidak bisa membaca waktu, jadi tidak ada yang diubah."
            }
            (ScopeError::NoPasskey, Lang::English) => {
                "Approving needs your passkey. The workflow stays as it was."
            }
            (ScopeError::NoPasskey, Lang::Indonesian) => {
                "Menyetujui perlu passkey Anda. Alur kerja tetap seperti semula."
            }
            (ScopeError::BadScope, Lang::English) => {
                "The approval is incomplete, so nothing was approved."
            }
            (ScopeError::BadScope, Lang::Indonesian) => {
                "Persetujuan belum lengkap, jadi belum ada yang disetujui."
            }
            (ScopeError::Receipt(_), Lang::English) => {
                "Not done: the record could not be written. Try again. Nothing runs without an approval on record."
            }
            (ScopeError::Receipt(_), Lang::Indonesian) => {
                "Belum berhasil: catatan tidak bisa ditulis. Coba lagi. Tidak ada yang berjalan tanpa persetujuan yang tercatat."
            }
        }
    }
}

impl fmt::Display for ScopeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ScopeError::WrongRole => write!(f, "role may not approve a workflow"),
            ScopeError::ClockUnavailable => write!(f, "clock not available"),
            ScopeError::NoPasskey => write!(f, "approval needs a passkey-approved record"),
            ScopeError::BadScope => write!(f, "the scope is out of shape"),
            ScopeError::Receipt(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ScopeError {}

/// The approved scopes, one per workflow, and which refusals are already open.
#[derive(Debug, Default)]
pub struct ScopeBook {
    scopes: BTreeMap<String, ApprovedScope>,
    open: BTreeSet<String>,
}

impl ScopeBook {
    pub fn new() -> ScopeBook {
        ScopeBook::default()
    }

    /// Put a stored scope back, for example after a restart. It is **not** trusted by this call:
    /// every check reads the ledger for an approval of exactly this scope.
    pub fn load(&mut self, scope: ApprovedScope) {
        self.scopes.insert(scope.workflow_id.clone(), scope);
    }

    /// The scopes as text, to keep next to the ledger. The text is a convenience, not proof: after a
    /// restart [`ScopeBook::restore`] puts it back, and every check still reads the ledger for the
    /// owner's approval of exactly this scope.
    pub fn saved_text(&self) -> String {
        let scopes: Vec<&ApprovedScope> = self.scopes.values().collect();
        serde_json::to_string(&scopes).unwrap_or_else(|_| "[]".to_string())
    }

    /// Read saved scopes back at start. Fails closed: text that does not parse, a scope that is out
    /// of shape or two scopes for one workflow gives an error and no book, so the caller starts
    /// with [`ScopeBook::new`] and nothing is approved until the owner approves again. A restored
    /// scope is never trusted by itself (see [`ScopeBook::load`]): a saved scope that was edited
    /// no longer matches the approval in the ledger and every message under it is refused.
    pub fn restore(text: &str) -> Result<ScopeBook, RestoreError> {
        let scopes: Vec<ApprovedScope> =
            serde_json::from_str(text).map_err(|_| RestoreError::Unreadable)?;
        let mut book = ScopeBook::new();
        for scope in scopes {
            if !scope.shape_ok() {
                return Err(RestoreError::BadScope);
            }
            if book.scopes.contains_key(&scope.workflow_id) {
                return Err(RestoreError::Duplicate);
            }
            book.load(scope);
        }
        Ok(book)
    }

    pub fn scope_for(&self, workflow_id: &str) -> Option<&ApprovedScope> {
        self.scopes.get(workflow_id)
    }

    pub fn len(&self) -> usize {
        self.scopes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.scopes.is_empty()
    }

    /// Approve a scope. Owner or manager only, with a passkey-approved record. The approval names
    /// the scope by its hash. Approving a new scope replaces the old one for that workflow, which
    /// is how an edited workflow becomes runnable again.
    pub fn approve<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        role: Role,
        passkey: Option<PasskeyRecord<'_>>,
        scope: ApprovedScope,
    ) -> Result<(), ScopeError> {
        if !role.may_decide() {
            return Err(ScopeError::WrongRole);
        }
        let now = now.ok_or(ScopeError::ClockUnavailable)?;
        let record = passkey
            .filter(|p| credential_ok(p.credential_id))
            .ok_or(ScopeError::NoPasskey)?;
        if !scope.shape_ok() {
            return Err(ScopeError::BadScope);
        }
        let body = Body::Approval {
            at: wib_timestamp(now as i64),
            rulebook_id: RULEBOOK.into(),
            receipt_hash: scope.hash(),
            credential_id: record.credential_id.into(),
            settlement_key: None,
            outcome: None,
        };
        append_checked(ledger, scanner, &body).map_err(ScopeError::Receipt)?;
        let prefix = format!("{}:", scope.workflow_id);
        self.open.retain(|k| !k.starts_with(&prefix));
        self.scopes.insert(scope.workflow_id.clone(), scope);
        Ok(())
    }

    /// Gate a whole run before it starts. `Ok` only when the run stays inside the approval and the
    /// version has a verified passing audit receipt for `expected_suite_version`.
    pub fn check_run<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: u64,
        expected_suite_version: &str,
        plan: &RunPlan,
    ) -> Result<(), Box<ScopeRefusal>> {
        let violations = self.evaluate(ledger, expected_suite_version, plan);
        if violations.is_empty() {
            return Ok(());
        }
        Err(Box::new(
            self.refuse(ledger, scanner, now, plan, violations),
        ))
    }

    fn evaluate<S: Store>(
        &self,
        ledger: &Ledger<S>,
        expected_suite_version: &str,
        plan: &RunPlan,
    ) -> Vec<Violation> {
        let Some(scope) = self.scopes.get(&plan.workflow_id) else {
            return vec![Violation::NotApproved];
        };
        let mut found = BTreeSet::new();
        match ledger
            .store()
            .entries()
            .ok()
            .filter(|entries| verify(entries).is_ok())
        {
            None => {
                found.insert(Violation::Unreadable);
            }
            Some(entries) => {
                if !approval_state_in(&entries, &scope.hash()) {
                    found.insert(Violation::NotApproved);
                }
                if let Some((_, decision)) = decisions_for(&entries, &plan.version_hash).last() {
                    if *decision != OwnerDecision::Approved {
                        found.insert(Violation::Revoked);
                    }
                }
                match verify_version_audit(&entries, &plan.version_hash, expected_suite_version) {
                    Ok(_) => {}
                    Err(VersionAuditError::BrokenLedger) => {
                        found.insert(Violation::Unreadable);
                    }
                    Err(
                        VersionAuditError::InvalidVersionHash
                        | VersionAuditError::VersionMismatch { .. }
                        | VersionAuditError::MalformedVersion(_)
                        | VersionAuditError::Bundle(_),
                    ) => {
                        found.insert(Violation::EditedWorkflow);
                    }
                    Err(
                        VersionAuditError::MissingSuiteVersion
                        | VersionAuditError::MissingAudit
                        | VersionAuditError::AuditFailed
                        | VersionAuditError::NotApproved
                        | VersionAuditError::ReceiptSave(_),
                    ) => {
                        found.insert(Violation::NotAudited);
                    }
                }
            }
        }
        if plan.version_hash != scope.version_hash {
            found.insert(Violation::EditedWorkflow);
        }
        for s in plan.steps.iter().filter(|s| !scope.steps.contains(*s)) {
            found.insert(Violation::ExtraStep(s.clone()));
        }
        for c in plan
            .channels
            .iter()
            .filter(|c| !scope.channels.contains(*c))
        {
            found.insert(Violation::OtherChannel(c.clone()));
        }
        for r in plan
            .recipients
            .iter()
            .filter(|r| !scope.recipients.contains(*r))
        {
            found.insert(Violation::ExtraRecipient(r.clone()));
        }
        if plan.messages > scope.limits.max_messages {
            found.insert(Violation::RaisedLimit(LimitKind::Messages));
        }
        if plan.amount > scope.limits.max_amount {
            found.insert(Violation::RaisedLimit(LimitKind::Amount));
        }
        if plan.level > scope.limits.max_level {
            found.insert(Violation::RaisedLimit(LimitKind::Level));
        }
        found.into_iter().collect()
    }

    fn refuse<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: u64,
        plan: &RunPlan,
        violations: Vec<Violation>,
    ) -> ScopeRefusal {
        let detail = format!("{violations:?}");
        let codes: Vec<&str> = {
            let mut c: Vec<&str> = violations.iter().map(Violation::code).collect();
            c.dedup();
            c
        };
        let id = if slug_ok(&plan.workflow_id) {
            plan.workflow_id.clone()
        } else {
            format!("unknown-{}", &sha256_hex(plan.workflow_id.as_bytes())[..8])
        };
        let key = format!(
            "{id}:{}:{}",
            codes.join("+"),
            short_id(&sha256_hex(detail.as_bytes()), 12)
        );
        let subject = self
            .scopes
            .get(&plan.workflow_id)
            .map(|s| s.subject.clone())
            .unwrap_or_else(|| id.clone());
        if self.open.contains(&key) {
            return ScopeRefusal {
                workflow_id: plan.workflow_id.clone(),
                violations,
                receipt: ReceiptState::AlreadyOpen,
                card: None,
            };
        }
        let version = self
            .scopes
            .get(&plan.workflow_id)
            .map(|s| s.version_hash.as_str())
            .filter(|v| is_sha256(v))
            .or_else(|| Some(plan.version_hash.as_str()).filter(|v| is_sha256(v)))
            .map(str::to_string);
        let body = Body::Operation(OperationBody {
            at: wib_timestamp(now as i64),
            operation_id: format!("scope:{id}:{}", codes.join("+")),
            rail: RAIL.into(),
            event: OperationEvent::Blocked,
            tenant: None,
            amount: None,
            r#ref: Some(format!(
                "scope_{}",
                codes.first().copied().unwrap_or("outside")
            )),
            channel: None,
            receipt_hash: sha256_hex(detail.as_bytes()),
            recipe_version_hash: version,
        });
        let receipt = match append_checked(ledger, scanner, &body) {
            Ok(_) => {
                // Only a stored receipt closes the case. A failed write is tried again next time.
                self.open.insert(key);
                ReceiptState::Written
            }
            Err(e) => ReceiptState::Failed(e),
        };
        ScopeRefusal {
            workflow_id: plan.workflow_id.clone(),
            card: Some(scope_card(&subject, &violations)),
            violations,
            receipt,
        }
    }

    /// Gate one message right before it is sent. `sent_in_run` is how many other messages of the
    /// same run already have a send receipt in the ledger, over every sweep so far (see
    /// [`messages_in_run`]). `None` means the count could not be read (unknown run id or an
    /// unreadable ledger): that counts as over the limit, so the message is refused (fail closed).
    ///
    /// On success the answer is a [`ScopeProof`]: the only thing a connector accepts in
    /// [`crate::dispatch::Connector::send_scoped`]. A proof can only come from here, so a send
    /// cannot start without an approved scope that covers this very message (BR-031).
    pub fn prove_message<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: u64,
        expected_suite_version: &str,
        message: &MessagePlan<'_>,
    ) -> Result<ScopeProof, Box<ScopeRefusal>> {
        let plan = RunPlan {
            workflow_id: message.workflow_id.to_string(),
            version_hash: message.version_hash.to_string(),
            steps: vec![message.step.to_string()],
            channels: vec![message.channel.to_string()],
            recipients: vec![message.recipient.to_string()],
            messages: message
                .sent_in_run
                .map_or(u32::MAX, |n| n.saturating_add(1)),
            amount: 0,
            level: message.level,
        };
        self.check_run(ledger, scanner, now, expected_suite_version, &plan)?;
        Ok(ScopeProof {
            key: message.key.to_string(),
            channel: message.channel.to_string(),
            recipient: message.recipient.to_string(),
            step: message.step.to_string(),
        })
    }
}

/// One message at the send gate, borrowed from the outbox item.
pub struct MessagePlan<'a> {
    /// The idempotency key of the message the proof will cover.
    pub key: &'a str,
    pub workflow_id: &'a str,
    pub version_hash: &'a str,
    pub step: &'a str,
    pub channel: &'a str,
    pub recipient: &'a str,
    /// See [`ScopeBook::prove_message`].
    pub sent_in_run: Option<u32>,
    pub level: Level,
}

/// Proof that an approved scope covers one message (BR-031). It has no public constructor and no
/// `Clone`: [`ScopeBook::prove_message`] is the only way to get one, so a connector that needs it
/// cannot be reached without the scope check. It names the message it covers; a connector refuses a
/// proof that belongs to another key, channel, person or step.
#[derive(Debug, PartialEq, Eq)]
pub struct ScopeProof {
    key: String,
    channel: String,
    recipient: String,
    step: String,
}

impl ScopeProof {
    /// True only when this proof was issued for exactly this key, channel, person and step.
    pub fn covers(&self, channel: &str, key: &str, recipient: &str, step: &str) -> bool {
        self.channel == channel
            && self.key == key
            && self.recipient == recipient
            && self.step == step
    }
}

/// How many messages of the run that `key` belongs to already have a send receipt (sent or
/// reserved), not counting `key` itself. Counted from the ledger, so it holds across sweeps and
/// across a restart. A message is one key, however often it was tried. `None` when the ledger
/// cannot be read or `key` has no staging receipt with a run id: the caller must refuse.
pub(crate) fn messages_in_run<S: Store>(ledger: &Ledger<S>, key: &IdempotencyKey) -> Option<u32> {
    let entries = ledger.store().entries().ok()?;
    let mut staged: BTreeMap<String, String> = BTreeMap::new();
    let mut started: BTreeSet<String> = BTreeSet::new();
    for e in &entries {
        let f = e.fields();
        let text_of = |k: &str| f.get(k).and_then(|v| v.as_str());
        let Some(id) = text_of("operation_id") else {
            continue;
        };
        match (text_of("kind"), text_of("event")) {
            (Some("lifecycle"), Some("outbox_staged")) => {
                if let Some(run) = text_of("run_id") {
                    staged
                        .entry(id.to_string())
                        .or_insert_with(|| run.to_string());
                }
            }
            (Some("operation"), Some("send_started")) => {
                started.insert(id.to_string());
            }
            _ => {}
        }
    }
    let run = staged.get(key.as_str())?;
    let others = started
        .iter()
        .filter(|id| id.as_str() != key.as_str() && staged.get(*id) == Some(run))
        .count();
    Some(u32::try_from(others).unwrap_or(u32::MAX))
}

fn choice(label: &str, recommended: bool) -> Choice {
    Choice {
        label: label.to_string(),
        recommended,
    }
}

fn first_upper(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn count_of(violations: &[Violation], pick: fn(&Violation) -> bool) -> usize {
    violations.iter().filter(|v| pick(v)).count()
}

/// What the run asked for beyond the approval, in plain words and counts only.
fn phrases(violations: &[Violation], lang: Lang) -> Vec<String> {
    let en = lang == Lang::English;
    let mut out = Vec::new();
    if violations.contains(&Violation::Unreadable) {
        out.push(if en {
            "Reeve could not check what you approved".to_string()
        } else {
            "Reeve tidak bisa memeriksa yang Anda setujui".to_string()
        });
    }
    if violations.contains(&Violation::NotApproved) {
        out.push(if en {
            "no approval is on record for it".to_string()
        } else {
            "belum ada persetujuan yang tercatat".to_string()
        });
    }
    if violations.contains(&Violation::Revoked) {
        out.push(if en {
            "you declined it, or the 24 hours to answer ran out".to_string()
        } else {
            "Anda menolaknya, atau batas 24 jam untuk menjawab sudah lewat".to_string()
        });
    }
    if violations.contains(&Violation::EditedWorkflow) {
        out.push(if en {
            "it was changed after you approved it".to_string()
        } else {
            "isinya diubah setelah Anda menyetujuinya".to_string()
        });
    }
    if violations.contains(&Violation::NotAudited) {
        out.push(if en {
            "this version has not passed the required check yet".to_string()
        } else {
            "versi ini belum lolos pemeriksaan yang diperlukan".to_string()
        });
    }
    let steps = count_of(violations, |v| matches!(v, Violation::ExtraStep(_)));
    if steps > 0 {
        out.push(if en {
            format!("{steps} step(s) you did not approve")
        } else {
            format!("{steps} langkah yang tidak Anda setujui")
        });
    }
    let channels = count_of(violations, |v| matches!(v, Violation::OtherChannel(_)));
    if channels > 0 {
        out.push(if en {
            format!("{channels} other way(s) of sending")
        } else {
            format!("{channels} cara kirim lain")
        });
    }
    let people = count_of(violations, |v| matches!(v, Violation::ExtraRecipient(_)));
    if people > 0 {
        out.push(if en {
            format!("{people} person(s) who are not on your approved list")
        } else {
            format!("{people} orang yang tidak ada di daftar yang Anda setujui")
        });
    }
    if violations
        .iter()
        .any(|v| matches!(v, Violation::RaisedLimit(_)))
    {
        out.push(if en {
            "a higher limit than you approved".to_string()
        } else {
            "batas yang lebih tinggi dari yang Anda setujui".to_string()
        });
    }
    out
}

/// The decision card for a refused run. Keeping it as approved is the recommendation and the safe
/// default, because nothing runs until the owner answers. "Review the change" opens the normal
/// approval, which needs the owner's passkey: the card itself never approves anything.
pub fn scope_card(subject: &str, violations: &[Violation]) -> ScopeCard {
    let what_en = phrases(violations, Lang::English).join("; ");
    let what_id = phrases(violations, Lang::Indonesian).join("; ");
    let english = P2Template {
        name: "workflow_scope".to_string(),
        question: format!(
            "Reeve stopped {subject}: it goes beyond what you approved. Keep it stopped?"
        ),
        choices: vec![
            choice("Keep as approved", true),
            choice("Review the change", false),
            choice(explain_label(Lang::English), false),
        ],
        reason: "Reeve only acts exactly as you approved, so waiting costs nothing.".to_string(),
        impact: format!(
            "Nothing for {subject} was sent in this run. Your other approved automations keep running."
        ),
        risk: "Nothing changes until you review it. Approving a change needs your passkey."
            .to_string(),
        cost: "free".to_string(),
        explain_first: format!(
            "{} asked for: {what_en}. Reeve only does what you approved and waits for you on anything else.",
            first_upper(subject)
        ),
        on_silence: OnSilence::Wait,
        silence_after: "18:00 today".to_string(),
        undo: Undo::Minutes(60),
    };
    let indonesian = P2Template {
        name: "workflow_scope".to_string(),
        question: format!(
            "Reeve menghentikan {subject}: melampaui yang Anda setujui. Biarkan tetap berhenti?"
        ),
        choices: vec![
            choice("Tetap seperti yang disetujui", true),
            choice("Tinjau perubahan", false),
            choice(explain_label(Lang::Indonesian), false),
        ],
        reason: "Reeve hanya bertindak persis seperti yang Anda setujui, jadi menunggu tidak merugikan."
            .to_string(),
        impact: format!(
            "Tidak ada yang terkirim untuk {subject} pada putaran ini. Otomatisasi Anda yang lain tetap berjalan."
        ),
        risk: "Tidak ada yang berubah sampai Anda meninjaunya. Menyetujui perubahan perlu passkey Anda."
            .to_string(),
        cost: "gratis".to_string(),
        explain_first: format!(
            "{} meminta: {what_id}. Reeve hanya melakukan yang Anda setujui dan menunggu Anda untuk hal lain.",
            first_upper(subject)
        ),
        on_silence: OnSilence::Wait,
        silence_after: "18.00 hari ini".to_string(),
        undo: Undo::Minutes(60),
    };
    ScopeCard {
        english,
        indonesian,
    }
}

/// The hash of a stored version, for [`RunPlan::version_hash`]. `None` when the stored text is
/// unreadable or was edited after it was frozen (its own hash no longer matches), which the caller
/// must treat as an edited workflow and not run.
pub fn stored_version_hash(stored_version: &str) -> Option<String> {
    reeve_verify::Frozen::from_json(stored_version)
        .ok()
        .map(|f| f.hash().to_string())
}
