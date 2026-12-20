//! T-CT-850: the outbox. A validated reminder waits here before anything is sent.
//!
//! Same idea as `packages/crew/src/outbox.ts:35` (`stage`): a message is staged first, gets a due
//! time 10 minutes later (`UNDO_WINDOW_MS`, BR-003) and a receipt is written. What is new in Rust
//! is the **idempotency key**: one stable name for "this reminder, for this person, in this slot",
//! so queueing the same thing twice leaves exactly one entry.
//!
//! - **The key is built only from declared fields**: `workflow_id`, `version_hash`,
//!   `tenant_alias`, `action_class` and `due_slot` (a calendar slot like `2026-12` or
//!   `2026-12-25`, never a clock time). No time of day, no random bytes, no counter. The same
//!   input gives the same key on every machine and after every restart.
//! - **A caller cannot bring its own key.** [`Outbox::stage`] takes an optional supplied key only
//!   to check it: if it is not exactly what the declared fields give, the draft is refused.
//! - **Only a checked draft gets in.** A passing validation receipt for this run and this exact
//!   text must be in the ledger ([`reeve_verify::require_receipt`]). A draft nobody checked, or
//!   changed by one character since, is refused.
//! - **Fail closed.** The `outbox_staged` receipt is written before the item is kept. If the
//!   receipt cannot be written, nothing is staged.
//! - **Restart safe.** The receipt carries the key, so a restarted outbox also sees what was
//!   staged before and does not stage it again.
//!
//! The same steps fit a rent reminder, an invoice, a bill, a subscription notice or a post.
//! Library only: no network, no clock of its own, no model calls. Time comes in as Unix seconds.

use crate::limits::{ActionClass, Level};
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{
    append_checked, sha256_hex, Body, GuardError, Ledger, LifecycleBody, LifecycleEvent,
    PiiScanner, Store,
};
use reeve_verify::{draft_hash, require_receipt, GateError};
use std::fmt;

/// The undo window: 10 minutes (BR-003). TypeScript `UNDO_WINDOW_MS` is `10 * 60_000`
/// (`packages/crew/src/ladder.ts:31`); Rust counts seconds.
pub const UNDO_WINDOW_SECS: u64 = 600;

/// Every key starts with this, so a reader can tell it from any other id.
pub const KEY_PREFIX: &str = "idem_";
/// Version tag mixed into the key. Changing how a key is built means a new tag.
const KEY_TAG: &str = "reeve.outbox.key.v1";

/// The five declared fields a key is built from, and nothing else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyParts {
    /// Which automation, for example `rent-reminders` or `invoice-nudges`.
    pub workflow_id: String,
    /// SHA-256 hex of the approved version.
    pub version_hash: String,
    /// The pseudonym of the person, never a real name, phone or email.
    pub tenant_alias: String,
    pub action_class: ActionClass,
    /// The calendar slot this message is for: `YYYY-MM` or `YYYY-MM-DD`.
    pub due_slot: String,
}

/// The stable name of one staged message.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IdempotencyKey(pub String);

impl IdempotencyKey {
    /// Build the key from the declared fields. Refuses a field that is out of shape (a clock time
    /// in the slot, a version that is not a SHA-256, spaces or line breaks anywhere).
    pub fn derive(parts: &KeyParts) -> Result<IdempotencyKey, OutboxError> {
        check_parts(parts)?;
        let text = format!(
            "{KEY_TAG}\nworkflow_id={}\nversion_hash={}\ntenant_alias={}\naction_class={}\ndue_slot={}",
            parts.workflow_id,
            parts.version_hash,
            parts.tenant_alias,
            class_name(parts.action_class),
            parts.due_slot
        );
        let hex = sha256_hex(text.as_bytes());
        Ok(IdempotencyKey(format!("{KEY_PREFIX}{}", &hex[..32])))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for IdempotencyKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Stable name of an action class, used in the key. These words never change.
pub fn class_name(class: ActionClass) -> &'static str {
    match class {
        ActionClass::OutboundMessage => "outbound_message",
        ActionClass::MoneyChange => "money_change",
        ActionClass::Deletion => "deletion",
        ActionClass::Other => "other",
    }
}

fn word_ok(s: &str, max: usize, extra: &[char]) -> bool {
    !s.is_empty()
        && s.len() <= max
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || extra.contains(&c))
}

/// `YYYY-MM` or `YYYY-MM-DD`, month 01 to 12, day 01 to 31. A clock time never fits.
fn slot_ok(s: &str) -> bool {
    let bytes = s.as_bytes();
    let digits = |r: std::ops::Range<usize>| bytes[r].iter().all(u8::is_ascii_digit);
    let num = |r: std::ops::Range<usize>| s[r].parse::<u32>().unwrap_or(0);
    match bytes.len() {
        7 => digits(0..4) && bytes[4] == b'-' && digits(5..7) && (1..=12).contains(&num(5..7)),
        10 => {
            digits(0..4)
                && bytes[4] == b'-'
                && digits(5..7)
                && bytes[7] == b'-'
                && digits(8..10)
                && (1..=12).contains(&num(5..7))
                && (1..=31).contains(&num(8..10))
        }
        _ => false,
    }
}

fn check_parts(p: &KeyParts) -> Result<(), OutboxError> {
    if !word_ok(&p.workflow_id, 64, &['-', '_', '.']) {
        return Err(OutboxError::BadField("workflow_id"));
    }
    let hex = p.version_hash.len() == 64
        && p.version_hash
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c));
    if !hex {
        return Err(OutboxError::BadField("version_hash"));
    }
    if !word_ok(&p.tenant_alias, 40, &['-', '_']) {
        return Err(OutboxError::BadField("tenant_alias"));
    }
    if !slot_ok(&p.due_slot) {
        return Err(OutboxError::BadField("due_slot"));
    }
    Ok(())
}

/// Proof that the owner said yes. It cannot be built outside this crate, so only the desk in
/// `outbox_gate` can hand one out, and only after an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approval(());

impl Approval {
    pub(crate) fn new() -> Approval {
        Approval(())
    }
}

/// How an item got in. This is what the gate (T-CT-851) records and the audit checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    /// The class runs by itself at this level, so the message waits out the undo window (BR-003).
    /// `Level::Ask` is never valid here: a step at ask needs the owner first.
    Auto(Level),
    /// The owner approved this one message. It still waits out the undo window.
    OwnerApproved(Approval),
}

/// Where an item is. Later steps add the sending states.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemStatus {
    /// Waiting. Nothing has been sent.
    Staged,
}

/// One staged message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboxItem {
    pub key: IdempotencyKey,
    pub parts: KeyParts,
    /// The exact text that passed the check.
    pub text: String,
    pub text_hash: String,
    /// Unix seconds when it was staged.
    pub staged_at: u64,
    /// Unix seconds when the undo window closes: `staged_at + UNDO_WINDOW_SECS`.
    pub due_at: u64,
    pub status: ItemStatus,
    /// How it got in: by itself at some level, or with the owner's yes.
    pub origin: Origin,
}

/// What [`Outbox::stage`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Queued {
    /// A new entry was added and its receipt written.
    New(IdempotencyKey),
    /// The same message was already staged. Nothing was added and nothing was written.
    Duplicate(IdempotencyKey),
}

impl Queued {
    pub fn key(&self) -> &IdempotencyKey {
        match self {
            Queued::New(k) | Queued::Duplicate(k) => k,
        }
    }
}

/// Why a message was not staged. Nothing was added in any of these cases.
#[derive(Debug)]
pub enum OutboxError {
    /// One of the declared fields is out of shape. The name is the field.
    BadField(&'static str),
    /// A supplied key is not the one the declared fields give (a time, a random value, a typo).
    KeyNotDeclared,
    /// The text is empty.
    EmptyText,
    /// The step is at "ask" (or above what its class may reach): the owner decides first.
    NeedsApproval,
    /// No passing check for this run and this exact text.
    NotValidated,
    /// The ledger chain does not verify.
    LedgerUntrusted,
    /// The clock is not available.
    ClockUnavailable,
    /// The receipt could not be written, so nothing was staged.
    Receipt(GuardError),
}

impl OutboxError {
    /// The words for the owner. Field names, keys and hashes stay out.
    pub fn owner_message(&self) -> &'static str {
        match self {
            OutboxError::BadField(_) | OutboxError::KeyNotDeclared | OutboxError::EmptyText => {
                "Reeve did not queue this message because its details were incomplete."
            }
            OutboxError::NeedsApproval => {
                "Reeve did not queue this message because it needs your approval first."
            }
            OutboxError::NotValidated | OutboxError::LedgerUntrusted => {
                "Reeve did not queue this message because it was not checked first."
            }
            OutboxError::ClockUnavailable => {
                "Reeve did not queue this message because it could not read the time."
            }
            OutboxError::Receipt(e) => e.owner_message(),
        }
    }
}

impl fmt::Display for OutboxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OutboxError::BadField(name) => write!(f, "bad field: {name}"),
            OutboxError::KeyNotDeclared => write!(f, "key is not built from the declared fields"),
            OutboxError::EmptyText => write!(f, "empty text"),
            OutboxError::NeedsApproval => write!(f, "step is at ask: the owner decides first"),
            OutboxError::NotValidated => write!(f, "no validation receipt for this draft"),
            OutboxError::LedgerUntrusted => write!(f, "ledger chain does not verify"),
            OutboxError::ClockUnavailable => write!(f, "clock not available"),
            OutboxError::Receipt(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for OutboxError {}

/// One request to stage a message.
#[derive(Debug, Clone)]
pub struct StageRequest<'a> {
    pub run_id: &'a str,
    pub parts: KeyParts,
    /// The exact text that passed the check.
    pub text: &'a str,
    /// A key the caller computed itself. Only checked, never used: it must equal the derived key.
    pub supplied_key: Option<&'a str>,
    /// Who let it in. [`Origin::Auto`] with `Level::Ask` is refused.
    pub origin: Origin,
}

/// Messages waiting for their window to close. The only way in is [`Outbox::stage`].
#[derive(Debug, Default)]
pub struct Outbox {
    items: Vec<OutboxItem>,
}

impl Outbox {
    pub fn new() -> Outbox {
        Outbox::default()
    }

    pub fn items(&self) -> &[OutboxItem] {
        &self.items
    }

    pub fn get(&self, key: &IdempotencyKey) -> Option<&OutboxItem> {
        self.items.iter().find(|i| &i.key == key)
    }

    /// Items whose window has closed and that nobody undid: the only ones that may go out.
    /// Exactly at the due time counts as closed.
    pub fn due(&self, now: u64) -> Vec<&OutboxItem> {
        self.items
            .iter()
            .filter(|i| i.status == ItemStatus::Staged && i.due_at <= now)
            .collect()
    }

    /// Stage a validated message once. `now` is Unix seconds, `None` when the clock is not
    /// available (nothing is staged then).
    pub fn stage<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        req: &StageRequest<'_>,
    ) -> Result<Queued, OutboxError> {
        let now = now.ok_or(OutboxError::ClockUnavailable)?;
        if let Origin::Auto(level) = req.origin {
            if level == Level::Ask || level > req.parts.action_class.max_level() {
                return Err(OutboxError::NeedsApproval);
            }
        }
        let key = admit(ledger, req.run_id, &req.parts, req.text, req.supplied_key)?;
        if self.get(&key).is_some() || staged_in_ledger(ledger, &key)? {
            return Ok(Queued::Duplicate(key));
        }
        let text_hash = draft_hash(req.text);
        let body = Body::Lifecycle(LifecycleBody {
            at: wib_timestamp(now as i64),
            run_id: req.run_id.into(),
            event: LifecycleEvent::OutboxStaged,
            operation_id: Some(key.0.clone()),
            reason: None,
            receipt_hash: Some(text_hash.clone()),
        });
        append_checked(ledger, scanner, &body).map_err(OutboxError::Receipt)?;
        self.items.push(OutboxItem {
            key: key.clone(),
            parts: req.parts.clone(),
            text: req.text.into(),
            text_hash,
            staged_at: now,
            due_at: now + UNDO_WINDOW_SECS,
            status: ItemStatus::Staged,
            origin: req.origin.clone(),
        });
        Ok(Queued::New(key))
    }

    /// Problems in the current items (see [`audit_items`]). Empty means clean.
    pub fn audit(&self) -> Vec<AuditProblem> {
        audit_items(&self.items)
    }
}

/// The checks every message passes before it is queued or put in front of the owner: declared
/// fields only, a key that matches them, some text, and a passing check for this run and this
/// exact text. Returns the key.
pub(crate) fn admit<S: Store>(
    ledger: &Ledger<S>,
    run_id: &str,
    parts: &KeyParts,
    text: &str,
    supplied_key: Option<&str>,
) -> Result<IdempotencyKey, OutboxError> {
    let key = IdempotencyKey::derive(parts)?;
    if let Some(given) = supplied_key {
        if given != key.as_str() {
            return Err(OutboxError::KeyNotDeclared);
        }
    }
    if text.trim().is_empty() {
        return Err(OutboxError::EmptyText);
    }
    require_receipt(ledger, run_id, text).map_err(|e| match e {
        GateError::LedgerUntrusted => OutboxError::LedgerUntrusted,
        _ => OutboxError::NotValidated,
    })?;
    Ok(key)
}

/// True when the ledger already holds an `outbox_staged` receipt for this key. This is what keeps
/// a restarted outbox from staging the same message again.
pub(crate) fn staged_in_ledger<S: Store>(
    ledger: &Ledger<S>,
    key: &IdempotencyKey,
) -> Result<bool, OutboxError> {
    let entries = ledger
        .store()
        .entries()
        .map_err(|_| OutboxError::LedgerUntrusted)?;
    Ok(entries.iter().any(|e| {
        let f = e.fields();
        let text_of = |k: &str| f.get(k).and_then(|v| v.as_str());
        text_of("kind") == Some("lifecycle")
            && text_of("event") == Some("outbox_staged")
            && text_of("operation_id") == Some(key.as_str())
    }))
}

/// A problem the audit found in a set of items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuditProblem {
    /// Two entries share one key.
    DuplicateKey(String),
    /// An entry's key is not what its declared fields give (random bytes, a time, a typo).
    KeyNotDeclared(String),
    /// An entry's text does not match the hash recorded for it.
    TextChanged(String),
    /// An entry's due time is not exactly the window after it was staged.
    WrongWindow(String),
    /// An entry that runs by itself sits at "ask": it skipped the owner.
    AskInCountdown(String),
    /// An entry runs by itself at a level its class may never reach.
    LevelAboveMax(String),
}

/// The checks the Auditor plants defects against. Pure: reads the items and nothing else.
pub fn audit_items(items: &[OutboxItem]) -> Vec<AuditProblem> {
    let mut out = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let name = item.key.0.clone();
        if items[..i].iter().any(|o| o.key == item.key) {
            out.push(AuditProblem::DuplicateKey(name.clone()));
        }
        match IdempotencyKey::derive(&item.parts) {
            Ok(k) if k == item.key => {}
            _ => out.push(AuditProblem::KeyNotDeclared(name.clone())),
        }
        if draft_hash(&item.text) != item.text_hash {
            out.push(AuditProblem::TextChanged(name.clone()));
        }
        if item.due_at != item.staged_at + UNDO_WINDOW_SECS {
            out.push(AuditProblem::WrongWindow(name.clone()));
        }
        if let Origin::Auto(level) = item.origin {
            if level == Level::Ask {
                out.push(AuditProblem::AskInCountdown(name.clone()));
            } else if level > item.parts.action_class.max_level() {
                out.push(AuditProblem::LevelAboveMax(name));
            }
        }
    }
    out
}
