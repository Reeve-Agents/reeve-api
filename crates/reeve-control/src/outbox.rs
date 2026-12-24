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
use crate::send_record::{send_trail, SendState};
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{
    append_checked, sha256_hex, Body, DecisionBody, GuardError, Ledger, LifecycleBody,
    LifecycleEvent, PiiScanner, Store,
};
use reeve_verify::{draft_hash, require_receipt, GateError, Lang};
use std::collections::BTreeSet;
use std::fmt;

/// The undo window: 10 minutes (BR-003). TypeScript `UNDO_WINDOW_MS` is `10 * 60_000`
/// (`packages/crew/src/ladder.ts:31`); Rust counts seconds.
pub const UNDO_WINDOW_SECS: u64 = 600;

/// Every key starts with this, so a reader can tell it from any other id.
pub const KEY_PREFIX: &str = "idem_";
/// The start of the reason on the `outbox_staged` receipt of a message sent again. The key of the
/// earlier, unsure send follows it.
pub const RESEND_REASON: &str = "resend_of:";
/// The reason on the staged receipt of a message nobody was asked about.
pub const BY_ITSELF_REASON: &str = "by_itself";
/// Version tag mixed into the key. Changing how a key is built means a new tag.
const KEY_TAG: &str = "reeve.outbox.key.v1";
/// Version tag for the key of a message the owner asked to send again.
const RESEND_TAG: &str = "reeve.outbox.key.resend.v1";
/// Version tag for the key of a message about one declared order.
const ORDER_TAG: &str = "reeve.outbox.key.order.v1";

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

    /// The key for one new send of a message the owner asked to send again. It is built from the
    /// same declared fields plus the key of the send nobody could vouch for, so it is always a
    /// different key, the same on every machine, and never random.
    pub fn derive_resend(
        parts: &KeyParts,
        previous: &IdempotencyKey,
    ) -> Result<IdempotencyKey, OutboxError> {
        check_parts(parts)?;
        let text = format!(
            "{RESEND_TAG}\nresend_of={}\nworkflow_id={}\nversion_hash={}\ntenant_alias={}\naction_class={}\ndue_slot={}",
            previous.0,
            parts.workflow_id,
            parts.version_hash,
            parts.tenant_alias,
            class_name(parts.action_class),
            parts.due_slot
        );
        let hex = sha256_hex(text.as_bytes());
        Ok(IdempotencyKey(format!("{KEY_PREFIX}{}", &hex[..32])))
    }

    /// The key for a message about one order (T-DP-952): one key per order, not one per customer
    /// per day. `order_ref` is an opaque id that stays the same for that order for good. The same
    /// key serves a reply to one incoming question (T-DP-949), with the question's reference. The day
    /// and the workflow version are left out on purpose, so a retry tomorrow or after a new
    /// approval is still the same message. All declared fields must still be well shaped.
    pub fn derive_for_order(
        parts: &KeyParts,
        order_ref: &str,
    ) -> Result<IdempotencyKey, OutboxError> {
        check_parts(parts)?;
        if !word_ok(order_ref, 64, &['-', '_', '.']) {
            return Err(OutboxError::BadField("order_ref"));
        }
        let text = format!(
            "{ORDER_TAG}\nworkflow_id={}\ntenant_alias={}\naction_class={}\norder_ref={order_ref}",
            parts.workflow_id,
            parts.tenant_alias,
            class_name(parts.action_class),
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
        ActionClass::AlwaysAsk => "always_ask",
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
    /// Taken back before it left: the owner undid it, or the customer said STOP
    /// ([`crate::contact_stop::stopped_messages`]). It will never be sent.
    Undone,
    /// The send receipt is stored and the connector was called once (T-CN-850). The item never
    /// shows in [`Outbox::due`] again, so it cannot be dispatched twice.
    Sending,
    /// The connector accepted it and the `message_sent` receipt is stored (T-WF-854).
    Sent,
    /// The connector refused it before anything left. It may be tried again (T-WF-854).
    Failed,
    /// No answer after the send started. Never sent again without the owner (T-WF-854).
    Unknown,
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
    /// Set when the owner asked to send an unsure message again: the key of that earlier send.
    /// The key is then built by [`IdempotencyKey::derive_resend`], and the item gets one try only.
    pub resend_of: Option<IdempotencyKey>,
    /// Set for a message about one order. The key is then built by
    /// [`IdempotencyKey::derive_for_order`].
    pub order_ref: Option<String>,
    /// When the part that wrote it last found it still right. Only a quote needs this, see
    /// [`crate::quote_send::QuoteDesk::check_due`]. Not saved: after a restart it is looked at again.
    pub checked_at: Option<u64>,
}

impl OutboxItem {
    /// True when the key is exactly what the declared fields give (plus the earlier key, for a
    /// message sent again on the owner's word).
    pub fn key_is_declared(&self) -> bool {
        let want = match (&self.resend_of, &self.order_ref) {
            (Some(previous), _) => IdempotencyKey::derive_resend(&self.parts, previous),
            (None, Some(order_ref)) => IdempotencyKey::derive_for_order(&self.parts, order_ref),
            (None, None) => IdempotencyKey::derive(&self.parts),
        };
        matches!(want, Ok(k) if k == self.key)
    }

    /// Most sends allowed under this key: [`crate::send_record::MAX_ATTEMPTS`] for a first send,
    /// exactly 1 for a message sent again because the owner asked.
    pub fn max_attempts(&self) -> usize {
        if self.resend_of.is_some() {
            1
        } else {
            crate::send_record::MAX_ATTEMPTS
        }
    }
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

/// What a successful undo did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Undone {
    pub key: IdempotencyKey,
    pub level_before: Level,
    /// One lower than before (`Ask` stays `Ask`).
    pub level_after: Level,
}

/// Why an undo was refused. In every case the item is unchanged.
#[derive(Debug)]
pub enum UndoRefused {
    /// No such item.
    Missing,
    /// Undone already.
    AlreadyUndone,
    /// The window has closed, so the message is on its way or sent.
    TooLate,
    /// The window has closed and the sender refused the message, so it did not go out.
    NotDelivered,
    /// The clock is not available.
    ClockUnavailable,
    /// The ledger has no staged receipt for this item, so nothing can be recorded against it.
    LedgerUntrusted,
    /// The receipt could not be written, so the item stays as it was.
    Receipt(GuardError),
}

impl UndoRefused {
    /// The words for the owner, in plain business language. Same meaning as the TypeScript
    /// messages (`packages/crew/src/outbox.ts:155-158`).
    pub fn owner_message(&self, lang: Lang) -> &'static str {
        match (self, lang) {
            (UndoRefused::Missing, Lang::Indonesian) => "Item ini tidak ditemukan.",
            (UndoRefused::Missing, Lang::English) => "Reeve could not find this message.",
            (UndoRefused::AlreadyUndone, Lang::Indonesian) => "Sudah dibatalkan.",
            (UndoRefused::AlreadyUndone, Lang::English) => "This was already cancelled.",
            (UndoRefused::TooLate, Lang::Indonesian) => "Sudah terkirim, tidak bisa dibatalkan.",
            (UndoRefused::TooLate, Lang::English) => "Already sent, it can no longer be cancelled.",
            (UndoRefused::NotDelivered, Lang::Indonesian) => {
                "Pesan ini belum terkirim, dan sudah tidak bisa dibatalkan."
            }
            (UndoRefused::NotDelivered, Lang::English) => {
                "This message did not go out, and it can no longer be cancelled."
            }
            (UndoRefused::ClockUnavailable, Lang::Indonesian) => {
                "Belum dibatalkan: Reeve tidak bisa membaca waktu."
            }
            (UndoRefused::ClockUnavailable, Lang::English) => {
                "Not cancelled yet: Reeve could not read the time."
            }
            (UndoRefused::LedgerUntrusted | UndoRefused::Receipt(_), Lang::Indonesian) => {
                "Belum dibatalkan: catatan tidak bisa ditulis. Coba lagi."
            }
            (UndoRefused::LedgerUntrusted | UndoRefused::Receipt(_), Lang::English) => {
                "Not cancelled yet: the record could not be written. Try again."
            }
        }
    }
}

impl fmt::Display for UndoRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UndoRefused::Missing => write!(f, "no such item"),
            UndoRefused::AlreadyUndone => write!(f, "already undone"),
            UndoRefused::TooLate => write!(f, "window closed"),
            UndoRefused::NotDelivered => write!(f, "window closed, not delivered"),
            UndoRefused::ClockUnavailable => write!(f, "clock not available"),
            UndoRefused::LedgerUntrusted => write!(f, "no staged receipt in the ledger"),
            UndoRefused::Receipt(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for UndoRefused {}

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
    /// The owner said "Don't send" to this message about one order or question.
    Declined,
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
            OutboxError::Declined => {
                "Reeve did not queue this message because you said not to send it."
            }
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
            OutboxError::Declined => write!(f, "the owner said not to send this message"),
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

    /// Rebuild an outbox from items whose status the ledger has already settled (restart).
    pub(crate) fn from_items(items: Vec<OutboxItem>) -> Outbox {
        Outbox { items }
    }

    /// Items a past send refused. The dispatch step may try them again, within its limit.
    pub(crate) fn failed(&self) -> Vec<&OutboxItem> {
        self.items
            .iter()
            .filter(|i| i.status == ItemStatus::Failed)
            .collect()
    }

    /// Mark an item after its send started. Only the dispatch step calls this.
    pub(crate) fn mark(&mut self, key: &IdempotencyKey, status: ItemStatus) {
        if let Some(item) = self.items.iter_mut().find(|i| &i.key == key) {
            item.status = status;
        }
    }

    /// Items whose window has closed and that nobody undid: the only ones that may go out.
    /// Exactly at the due time counts as closed.
    pub fn due(&self, now: u64) -> Vec<&OutboxItem> {
        self.items
            .iter()
            .filter(|i| i.status == ItemStatus::Staged && i.due_at <= now)
            .collect()
    }

    /// Lets a message wait longer than its ten minutes, for example for the morning. Never shorter.
    /// This is not in the receipt or in the saved work: whoever knows the reason says it again after
    /// a restart.
    pub fn wait_until(&mut self, key: &IdempotencyKey, at: u64) {
        let mut waiting = self.items.iter_mut();
        if let Some(i) = waiting.find(|i| &i.key == key && i.status == ItemStatus::Staged) {
            i.due_at = i.due_at.max(at);
        }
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
        self.stage_keyed(ledger, scanner, now, req, None)
    }

    /// [`Outbox::stage`] for a message about one order: staged once per `order_ref`, whatever
    /// the day (see [`IdempotencyKey::derive_for_order`]).
    pub fn stage_for_order<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        req: &StageRequest<'_>,
        order_ref: &str,
    ) -> Result<Queued, OutboxError> {
        self.stage_keyed(ledger, scanner, now, req, Some(order_ref))
    }

    pub(crate) fn stage_keyed<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        req: &StageRequest<'_>,
        order_ref: Option<&str>,
    ) -> Result<Queued, OutboxError> {
        let now = now.ok_or(OutboxError::ClockUnavailable)?;
        if let Origin::Auto(level) = req.origin {
            if level == Level::Ask || level > req.parts.action_class.max_level() {
                return Err(OutboxError::NeedsApproval);
            }
        }
        let key = admit(
            ledger,
            req.run_id,
            &req.parts,
            order_ref,
            req.text,
            req.supplied_key,
        )?;
        if order_ref.is_some() && declined_in_ledger(ledger, &key)? {
            return Err(OutboxError::Declined);
        }
        if self.get(&key).is_some() || staged_in_ledger(ledger, &key)? {
            return Ok(Queued::Duplicate(key));
        }
        // Asked and not answered: only the owner's yes may stage it now.
        if order_ref.is_some()
            && matches!(req.origin, Origin::Auto(_))
            && asked_in_ledger(ledger, &key)?
        {
            return Err(OutboxError::NeedsApproval);
        }
        let text_hash = draft_hash(req.text);
        let body = Body::Lifecycle(LifecycleBody {
            at: wib_timestamp(now as i64),
            run_id: req.run_id.into(),
            event: LifecycleEvent::OutboxStaged,
            operation_id: Some(key.0.clone()),
            reason: matches!(req.origin, Origin::Auto(_)).then(|| BY_ITSELF_REASON.into()),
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
            resend_of: None,
            order_ref: order_ref.map(str::to_string),
            checked_at: None,
        });
        Ok(Queued::New(key))
    }

    /// Stage one new send of a message the owner chose to send again (T-WF-855). The new item
    /// has a new key, the same text and one try only. It waits out the undo window like any
    /// owner-approved message. The `outbox_staged` receipt names the earlier key in its reason.
    /// Staging the same resend twice leaves one item. Only the answer desk calls this.
    pub(crate) fn stage_resend<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: u64,
        unsure: &OutboxItem,
    ) -> Result<Queued, OutboxError> {
        let key = IdempotencyKey::derive_resend(&unsure.parts, &unsure.key)?;
        let run_id = undo_run_id(ledger, &unsure.key).ok_or(OutboxError::LedgerUntrusted)?;
        // The draft must still pass the same check, and must not have been blocked since.
        admit(ledger, &run_id, &unsure.parts, None, &unsure.text, None)?;
        if self.get(&key).is_some() || staged_in_ledger(ledger, &key)? {
            return Ok(Queued::Duplicate(key));
        }
        let body = Body::Lifecycle(LifecycleBody {
            at: wib_timestamp(now as i64),
            run_id,
            event: LifecycleEvent::OutboxStaged,
            operation_id: Some(key.0.clone()),
            reason: Some(format!("{RESEND_REASON}{}", unsure.key.0)),
            receipt_hash: Some(unsure.text_hash.clone()),
        });
        append_checked(ledger, scanner, &body).map_err(OutboxError::Receipt)?;
        self.items.push(OutboxItem {
            key: key.clone(),
            parts: unsure.parts.clone(),
            text: unsure.text.clone(),
            text_hash: unsure.text_hash.clone(),
            staged_at: now,
            due_at: now + UNDO_WINDOW_SECS,
            status: ItemStatus::Staged,
            origin: Origin::OwnerApproved(Approval::new()),
            resend_of: Some(unsure.key.clone()),
            order_ref: unsure.order_ref.clone(),
            checked_at: None,
        });
        Ok(Queued::New(key))
    }

    /// The message was looked at again at `now` and is still right.
    pub(crate) fn mark_checked(&mut self, key: &IdempotencyKey, now: u64) {
        if let Some(item) = self.items.iter_mut().find(|i| i.key == *key) {
            item.checked_at = Some(now);
        }
    }

    /// Undo one staged message inside its window (T-CT-852, BR-002, BR-003).
    ///
    /// Allowed only while the item is staged and `now < due_at`: exactly at the due time is
    /// already too late, as in the TypeScript outbox (`packages/crew/src/outbox.ts:158`). The
    /// `outbox_undone` receipt is written first; if it cannot be written the item stays staged and
    /// the owner is told. On success the item is cancelled for good (it never shows in
    /// [`Outbox::due`]) and `level` drops one step (`Level::Ask` stays at `Ask`).
    ///
    /// `level` is the class level the caller holds today; the new level is returned and the caller
    /// keeps it.
    pub fn undo<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        key: &IdempotencyKey,
        level: Level,
    ) -> Result<Undone, UndoRefused> {
        let now = now.ok_or(UndoRefused::ClockUnavailable)?;
        let item = self
            .items
            .iter_mut()
            .find(|i| &i.key == key)
            .ok_or(UndoRefused::Missing)?;
        match item.status {
            ItemStatus::Undone => return Err(UndoRefused::AlreadyUndone),
            ItemStatus::Staged if item.due_at <= now => return Err(UndoRefused::TooLate),
            ItemStatus::Failed => return Err(UndoRefused::NotDelivered),
            ItemStatus::Sending | ItemStatus::Sent | ItemStatus::Unknown => {
                return Err(UndoRefused::TooLate)
            }
            ItemStatus::Staged => {}
        }
        // The staged receipt must be in the ledger: that is where the run id comes from.
        let run_id = undo_run_id(ledger, key).ok_or(UndoRefused::LedgerUntrusted)?;
        let body = Body::Lifecycle(LifecycleBody {
            at: wib_timestamp(now as i64),
            run_id,
            event: LifecycleEvent::OutboxUndone,
            operation_id: Some(key.0.clone()),
            reason: Some("undo".into()),
            receipt_hash: Some(item.text_hash.clone()),
        });
        append_checked(ledger, scanner, &body).map_err(UndoRefused::Receipt)?;
        item.status = ItemStatus::Undone;
        Ok(Undone {
            key: key.clone(),
            level_before: level,
            level_after: level.one_lower(),
        })
    }

    /// Ends a message that never left, also after its undo window: one that a pause held, or that
    /// the sender refused and would try again. For a customer being erased (T-DP-945), and for
    /// what is no longer true when it would leave. `why` is a short code for the receipt.
    pub fn withdraw<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: u64,
        key: &IdempotencyKey,
        why: &str,
    ) -> Result<(), UndoRefused> {
        let item = self
            .items
            .iter_mut()
            .find(|i| &i.key == key)
            .ok_or(UndoRefused::Missing)?;
        // The ledger decides: a send it knows of may have left, and is never touched again.
        match send_trail(ledger, key).map(|t| t.state) {
            Some(SendState::NotStarted | SendState::Failed) => {}
            Some(SendState::Undone) => {
                item.status = ItemStatus::Undone;
                return Ok(());
            }
            Some(_) => {
                item.status = ItemStatus::Sending;
                return Ok(());
            }
            None => return Err(UndoRefused::LedgerUntrusted),
        }
        let run_id = undo_run_id(ledger, key).ok_or(UndoRefused::LedgerUntrusted)?;
        let body = Body::Lifecycle(LifecycleBody {
            at: wib_timestamp(now as i64),
            run_id,
            event: LifecycleEvent::OutboxUndone,
            operation_id: Some(key.0.clone()),
            reason: Some(why.into()),
            receipt_hash: Some(item.text_hash.clone()),
        });
        append_checked(ledger, scanner, &body).map_err(UndoRefused::Receipt)?;
        item.status = ItemStatus::Undone;
        Ok(())
    }

    /// Empties the text of every message to this customer that is no longer waiting (T-DP-945).
    /// The keys and states stay, so nothing is sent twice; an empty text is never sent again.
    pub(crate) fn remove_texts(&mut self, alias: &str) {
        for item in &mut self.items {
            if item.parts.tenant_alias == alias && item.status != ItemStatus::Staged {
                item.text.clear();
            }
        }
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
    order_ref: Option<&str>,
    text: &str,
    supplied_key: Option<&str>,
) -> Result<IdempotencyKey, OutboxError> {
    let key = match order_ref {
        Some(order_ref) => IdempotencyKey::derive_for_order(parts, order_ref)?,
        None => IdempotencyKey::derive(parts)?,
    };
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

const DECLINE_AGENT: &str = "reeve-outbox";
const DECLINE_ACTION: &str = "message_declined";

/// Why a card was closed without the owner's "Don't send". The message does not leave and its key is
/// spent, exactly as after a "no"; only the receipt says what happened instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// Nobody answered in time.
    Unanswered,
    /// It was about something that is paid.
    Paid,
    /// The person is not on the list any more.
    OffList,
    /// What made it was stopped.
    SwitchedOff,
    /// The customer asked to stop.
    ContactStopped,
    /// It was an answer, and something in it is not so any more.
    AnswerChanged,
}

impl Ended {
    pub const ALL: [Ended; 6] = [
        Ended::Unanswered,
        Ended::Paid,
        Ended::OffList,
        Ended::SwitchedOff,
        Ended::ContactStopped,
        Ended::AnswerChanged,
    ];

    /// The action in the receipt.
    pub fn action(self) -> &'static str {
        match self {
            Ended::Unanswered => "message_unanswered",
            Ended::Paid => "message_paid",
            Ended::OffList => "message_off_list",
            Ended::SwitchedOff => "message_switched_off",
            Ended::ContactStopped => "message_contact_stopped",
            Ended::AnswerChanged => "message_answer_changed",
        }
    }
}

fn spends_the_key(action: &str) -> bool {
    action == DECLINE_ACTION || Ended::ALL.iter().any(|e| e.action() == action)
}
const ASKED_ACTION: &str = "message_asked";
const CANCELLED_ACTION: &str = "order_cancelled";
/// A card taken back because a newer version took its place. Not a "no".
pub const REPLACED_ACTION: &str = "message_replaced";

/// Writes down the owner's "Don't send" for one key, so it holds after a restart. The receipt
/// carries a code and the key only.
pub(crate) fn record_decline<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    key: &IdempotencyKey,
) -> Result<(), OutboxError> {
    record_mark(ledger, scanner, now, key, DECLINE_ACTION)
}

/// True when the owner said "Don't send" to this key (see [`record_decline`]), or its card was closed
/// for another reason that holds for good ([`Ended`]).
pub(crate) fn declined_in_ledger<S: Store>(
    ledger: &Ledger<S>,
    key: &IdempotencyKey,
) -> Result<bool, OutboxError> {
    marked_as(ledger, key, spends_the_key)
}

/// True when the message of this key is over for good: the owner's "Don't send", or one of the
/// reasons in [`Ended`]. A card taken back because it was replaced is not that.
pub fn owner_said_no<S: Store>(
    ledger: &Ledger<S>,
    key: &IdempotencyKey,
) -> Result<bool, OutboxError> {
    declined_in_ledger(ledger, key)
}

/// Writes down that the owner was asked about this key. A restart forgets the open card, and
/// this receipt is what keeps the message from going out without the answer.
pub(crate) fn record_asked<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    key: &IdempotencyKey,
) -> Result<(), OutboxError> {
    record_mark(ledger, scanner, now, key, ASKED_ACTION)
}

/// True when the owner was once asked about this key (see [`record_asked`]).
pub(crate) fn asked_in_ledger<S: Store>(
    ledger: &Ledger<S>,
    key: &IdempotencyKey,
) -> Result<bool, OutboxError> {
    marked_in_ledger(ledger, key, ASKED_ACTION)
}

/// Writes down that the order behind this key was cancelled, so its event arriving again after a
/// restart does not reserve stock or confirm it.
pub(crate) fn record_cancelled<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    key: &IdempotencyKey,
) -> Result<(), OutboxError> {
    record_mark(ledger, scanner, now, key, CANCELLED_ACTION)
}

/// True when the order behind this key was cancelled (see [`record_cancelled`]).
pub(crate) fn cancelled_in_ledger<S: Store>(
    ledger: &Ledger<S>,
    key: &IdempotencyKey,
) -> Result<bool, OutboxError> {
    marked_in_ledger(ledger, key, CANCELLED_ACTION)
}

/// Writes down a mark with an action of the caller's own (for example a follow-up that was sent),
/// in the same shape as the asked and declined marks. The receipt carries a code and the key only.
pub(crate) fn record_other_mark<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    key: &IdempotencyKey,
    action: &str,
) -> Result<(), OutboxError> {
    record_mark(ledger, scanner, now, key, action)
}

/// Every key the owner said "Don't send" to, read in one pass (see [`record_decline`]).
pub(crate) fn declined_keys<S: Store>(ledger: &Ledger<S>) -> Result<BTreeSet<String>, OutboxError> {
    keys_marked(ledger, spends_the_key)
}

/// Every key marked with `action` by [`record_other_mark`], read in one pass. A ledger that cannot
/// be read is an error, never an empty answer.
pub(crate) fn marked_keys<S: Store>(
    ledger: &Ledger<S>,
    action: &str,
) -> Result<BTreeSet<String>, OutboxError> {
    keys_marked(ledger, |a| a == action)
}

fn keys_marked<S: Store>(
    ledger: &Ledger<S>,
    fits: impl Fn(&str) -> bool,
) -> Result<BTreeSet<String>, OutboxError> {
    let entries = ledger
        .store()
        .entries()
        .map_err(|_| OutboxError::LedgerUntrusted)?;
    Ok(entries
        .iter()
        .filter_map(|e| {
            let f = e.fields();
            let text_of = |k: &str| f.get(k).and_then(|v| v.as_str());
            (text_of("kind") == Some("decision")
                && text_of("agent") == Some(DECLINE_AGENT)
                && text_of("action").is_some_and(&fits))
            .then(|| text_of("conversation_id").map(str::to_string))
            .flatten()
        })
        .collect())
}

fn record_mark<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    key: &IdempotencyKey,
    action: &str,
) -> Result<(), OutboxError> {
    let now = now.ok_or(OutboxError::ClockUnavailable)?;
    let body = Body::Decision(DecisionBody {
        at: wib_timestamp(now as i64),
        workspace: DECLINE_AGENT.to_string(),
        run_id: key.0.clone(),
        agent: DECLINE_AGENT.to_string(),
        conversation_id: key.0.clone(),
        trace_hash: sha256_hex(format!("{action}\n{}", key.0).as_bytes()),
        action: Some(action.to_string()),
        action_class: None,
        subject: None,
    });
    append_checked(ledger, scanner, &body)
        .map(|_| ())
        .map_err(OutboxError::Receipt)
}

fn marked_in_ledger<S: Store>(
    ledger: &Ledger<S>,
    key: &IdempotencyKey,
    action: &str,
) -> Result<bool, OutboxError> {
    marked_as(ledger, key, |a| a == action)
}

fn marked_as<S: Store>(
    ledger: &Ledger<S>,
    key: &IdempotencyKey,
    fits: impl Fn(&str) -> bool,
) -> Result<bool, OutboxError> {
    let entries = ledger
        .store()
        .entries()
        .map_err(|_| OutboxError::LedgerUntrusted)?;
    Ok(entries.iter().any(|e| {
        let f = e.fields();
        let text_of = |k: &str| f.get(k).and_then(|v| v.as_str());
        text_of("kind") == Some("decision")
            && text_of("agent") == Some(DECLINE_AGENT)
            && text_of("action").is_some_and(&fits)
            && text_of("conversation_id") == Some(key.as_str())
    }))
}

/// The run id on the key's `outbox_staged` receipt, so the undo receipt joins the same run.
pub(crate) fn undo_run_id<S: Store>(ledger: &Ledger<S>, key: &IdempotencyKey) -> Option<String> {
    let entries = ledger.store().entries().ok()?;
    entries.iter().find_map(|e| {
        let f = e.fields();
        let text_of = |k: &str| f.get(k).and_then(|v| v.as_str());
        (text_of("kind") == Some("lifecycle")
            && text_of("event") == Some("outbox_staged")
            && text_of("operation_id") == Some(key.as_str()))
        .then(|| text_of("run_id").map(String::from))
        .flatten()
    })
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
        if !item.key_is_declared() {
            out.push(AuditProblem::KeyNotDeclared(name.clone()));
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
