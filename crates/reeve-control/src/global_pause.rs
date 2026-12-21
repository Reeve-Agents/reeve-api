//! T-CT-900 (F-CT-04, SEQ-CT-04): one switch that stops every new outbound or chargeable call.
//!
//! The owner or a manager presses pause. From that moment **no new call starts**, in any
//! automation. A call that already started is not pulled back: it settles through the existing
//! send path (an answer, a refusal, or the unknown-answer card, see [`crate::send_record`]).
//! Restarting needs an owner or a manager **and** a passkey-approved record.
//!
//! - **The state lives in the receipt ledger**, not in memory. Pause writes one `blocked`
//!   operation receipt (rail `control`, ref [`REF_PAUSE`]). Restart writes one `approval` receipt
//!   (rulebook [`RULEBOOK`]) that names the pause it lifts by that pause's entry hash. So a
//!   restart of the program finds the same state, an old approval cannot lift a newer pause, and
//!   nobody can edit the state without breaking the chain.
//! - **Fail closed.** [`check_call_start`] says yes only when the ledger reads, the chain
//!   verifies and no pause is open. A store that cannot be read, or a chain that does not verify,
//!   blocks every new call. A store that cannot be written blocks them too, because a send must
//!   store its receipt before it goes out (write-ahead).
//! - **Gated where calls start.** [`crate::dispatch::dispatch_due_in_scope`] checks before every item, so
//!   a pause pressed while a sweep is running stops the items after it. Any other call that costs
//!   money or reaches a person goes through [`start_call`].
//! - **No double send at the pause edge.** Pause never touches an item. Items that were waiting
//!   stay `Staged` and go out once after the restart. An item that had started is `Sending`,
//!   `Sent`, `Failed` or `Unknown` and is not due again (T-CN-850, T-WF-854).
//! - **Roles.** Only [`Role::may_decide`] roles may pause or restart. Staff and viewers get a
//!   plain refusal in English and Indonesian, and nothing is written.
//!
//! The passkey ceremony itself is the caller's job (as in [`crate::approval_hold`]): this library
//! checks that a passkey record is present and well formed, binds it to the pause, and stores it.
//! Pause and restart apply to the whole business, so they fit rent reminders, invoices, bills,
//! subscription notices and posts alike. Library only: no network, no clock of its own (time
//! comes in as Unix seconds), no model calls.

use crate::role::Role;
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{
    append_checked, sha256_hex, verify, Body, GuardError, Ledger, OperationBody, OperationEvent,
    PiiScanner, Store,
};
use reeve_verify::Lang;
use std::fmt;

/// The rail name on the pause receipt.
pub const RAIL: &str = "control";
/// The rulebook name on the restart approval.
pub const RULEBOOK: &str = "global_pause";
/// Receipt ref for a pause.
pub const REF_PAUSE: &str = "global_pause";
/// Longest passkey credential id accepted.
const MAX_CREDENTIAL_CHARS: usize = 128;

/// Whether new calls may start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PauseState {
    /// No pause is open.
    Running,
    /// A pause is open. `pause_hash` is the entry hash of the pause receipt; `since` is its time.
    Paused { pause_hash: String, since: String },
    /// The ledger cannot be read or does not verify. Treated like a pause.
    Unreadable,
}

/// Why a new call may not start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PauseBlock {
    Paused,
    Unreadable,
}

impl PauseBlock {
    /// Plain words for the owner.
    pub fn owner_message(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (PauseBlock::Paused, Lang::English) => {
                "Reeve is paused. Nothing new was sent. It waits for the owner or a manager to restart it."
            }
            (PauseBlock::Paused, Lang::Indonesian) => {
                "Reeve sedang dijeda. Tidak ada yang baru terkirim. Menunggu pemilik atau manajer menjalankannya kembali."
            }
            (PauseBlock::Unreadable, Lang::English) => {
                "Reeve could not check whether it is paused, so nothing new was sent."
            }
            (PauseBlock::Unreadable, Lang::Indonesian) => {
                "Reeve tidak bisa memeriksa apakah sedang dijeda, jadi tidak ada yang baru terkirim."
            }
        }
    }
}

impl fmt::Display for PauseBlock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PauseBlock::Paused => write!(f, "global pause is on"),
            PauseBlock::Unreadable => write!(f, "pause state cannot be read"),
        }
    }
}

impl std::error::Error for PauseBlock {}

/// Read the pause state from the ledger. Anything odd reads as [`PauseState::Unreadable`].
pub fn pause_state<S: Store>(ledger: &Ledger<S>) -> PauseState {
    let Ok(entries) = ledger.store().entries() else {
        return PauseState::Unreadable;
    };
    if verify(&entries).is_err() {
        return PauseState::Unreadable;
    }
    let mut state = PauseState::Running;
    for e in &entries {
        let f = e.fields();
        let text = |k: &str| f.get(k).and_then(|v| v.as_str());
        match (&state, text("kind")) {
            (PauseState::Running, Some("operation"))
                if text("rail") == Some(RAIL)
                    && text("event") == Some("blocked")
                    && text("ref") == Some(REF_PAUSE) =>
            {
                let Some(hash) = e.entry_hash() else {
                    return PauseState::Unreadable;
                };
                state = PauseState::Paused {
                    pause_hash: hash.to_string(),
                    since: text("at").unwrap_or_default().to_string(),
                };
            }
            (PauseState::Paused { pause_hash, .. }, Some("approval"))
                if text("rulebook_id") == Some(RULEBOOK)
                    && f.get("outcome").is_none()
                    && text("receipt_hash") == Some(pause_hash.as_str())
                    && text("credential_id").is_some_and(|c| !c.is_empty()) =>
            {
                state = PauseState::Running;
            }
            _ => {}
        }
    }
    state
}

/// The gate. `Ok` only when the ledger reads, verifies and no pause is open.
pub fn check_call_start<S: Store>(ledger: &Ledger<S>) -> Result<(), PauseBlock> {
    match pause_state(ledger) {
        PauseState::Running => Ok(()),
        PauseState::Paused { .. } => Err(PauseBlock::Paused),
        PauseState::Unreadable => Err(PauseBlock::Unreadable),
    }
}

/// Start one outbound or chargeable call, but only if the gate is open. `call` is not run at all
/// when paused or unreadable. Use this for any call that is not an outbox send.
pub fn start_call<S: Store, R>(
    ledger: &Ledger<S>,
    call: impl FnOnce() -> R,
) -> Result<R, PauseBlock> {
    check_call_start(ledger)?;
    Ok(call())
}

/// Why a pause or a restart was refused. In every case nothing changed.
#[derive(Debug)]
pub enum PauseError {
    /// Only the owner or a manager may pause or restart.
    WrongRole,
    ClockUnavailable,
    /// Already paused.
    AlreadyPaused,
    /// Not paused, so there is nothing to restart.
    NotPaused,
    /// Restart needs a passkey-approved record and none (or a malformed one) was given.
    NoPasskey,
    /// The ledger cannot be read or does not verify.
    StateUnreadable,
    /// The receipt could not be stored.
    Receipt(GuardError),
}

impl PauseError {
    /// Plain words for the owner, in either language.
    pub fn owner_message(&self, lang: Lang) -> &'static str {
        match (self, lang) {
            (PauseError::WrongRole, Lang::English) => {
                "Only the owner or a manager can pause or restart Reeve. Nothing was changed."
            }
            (PauseError::WrongRole, Lang::Indonesian) => {
                "Hanya pemilik atau manajer yang bisa menjeda atau menjalankan kembali Reeve. Tidak ada yang diubah."
            }
            (PauseError::ClockUnavailable, Lang::English) => {
                "Reeve could not read the time, so nothing was changed."
            }
            (PauseError::ClockUnavailable, Lang::Indonesian) => {
                "Reeve tidak bisa membaca waktu, jadi tidak ada yang diubah."
            }
            (PauseError::AlreadyPaused, Lang::English) => "Reeve is already paused.",
            (PauseError::AlreadyPaused, Lang::Indonesian) => "Reeve sudah dijeda.",
            (PauseError::NotPaused, Lang::English) => "Reeve is not paused. Nothing to restart.",
            (PauseError::NotPaused, Lang::Indonesian) => {
                "Reeve tidak sedang dijeda. Tidak ada yang perlu dijalankan kembali."
            }
            (PauseError::NoPasskey, Lang::English) => {
                "Restarting needs your passkey. Reeve stays paused."
            }
            (PauseError::NoPasskey, Lang::Indonesian) => {
                "Menjalankan kembali perlu passkey Anda. Reeve tetap dijeda."
            }
            (PauseError::StateUnreadable, Lang::English) => {
                "Reeve could not read its records, so it stays stopped. Nothing was changed."
            }
            (PauseError::StateUnreadable, Lang::Indonesian) => {
                "Reeve tidak bisa membaca catatannya, jadi tetap berhenti. Tidak ada yang diubah."
            }
            (PauseError::Receipt(_), Lang::English) => {
                "Not done: the record could not be written. Try again. Nothing goes out while records cannot be written."
            }
            (PauseError::Receipt(_), Lang::Indonesian) => {
                "Belum berhasil: catatan tidak bisa ditulis. Coba lagi. Tidak ada yang terkirim selama catatan tidak bisa ditulis."
            }
        }
    }
}

impl fmt::Display for PauseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PauseError::WrongRole => write!(f, "role may not pause or restart"),
            PauseError::ClockUnavailable => write!(f, "clock not available"),
            PauseError::AlreadyPaused => write!(f, "already paused"),
            PauseError::NotPaused => write!(f, "not paused"),
            PauseError::NoPasskey => write!(f, "restart needs a passkey-approved record"),
            PauseError::StateUnreadable => write!(f, "pause state cannot be read"),
            PauseError::Receipt(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for PauseError {}

/// The passkey record the caller got from the owner's ceremony.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PasskeyRecord<'a> {
    /// The credential id the ceremony reported (an opaque id, never a name or contact).
    pub credential_id: &'a str,
}

pub(crate) fn credential_ok(c: &str) -> bool {
    !c.is_empty()
        && c.len() <= MAX_CREDENTIAL_CHARS
        && c.chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
}

fn role_word(role: Role) -> &'static str {
    match role {
        Role::Owner => "owner",
        Role::Manager => "manager",
        Role::Staff => "staff",
        Role::Viewer => "viewer",
    }
}

/// Press pause. Owner or manager only. Pausing twice is refused, not written twice.
pub fn pause<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    role: Role,
) -> Result<(), PauseError> {
    if !role.may_decide() {
        return Err(PauseError::WrongRole);
    }
    let now = now.ok_or(PauseError::ClockUnavailable)?;
    match pause_state(ledger) {
        PauseState::Running => {}
        PauseState::Paused { .. } => return Err(PauseError::AlreadyPaused),
        PauseState::Unreadable => return Err(PauseError::StateUnreadable),
    }
    let body = Body::Operation(OperationBody {
        at: wib_timestamp(now as i64),
        operation_id: format!("{RULEBOOK}:{}", role_word(role)),
        rail: RAIL.into(),
        event: OperationEvent::Blocked,
        tenant: None,
        amount: None,
        r#ref: Some(REF_PAUSE.into()),
        channel: None,
        receipt_hash: sha256_hex(RULEBOOK.as_bytes()),
        recipe_version_hash: None,
    });
    append_checked(ledger, scanner, &body)
        .map(|_| ())
        .map_err(PauseError::Receipt)
}

/// Restart. Owner or manager only, with a passkey-approved record. The approval is tied to the
/// open pause, so it cannot be reused for a later one.
pub fn resume<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    role: Role,
    passkey: Option<PasskeyRecord<'_>>,
) -> Result<(), PauseError> {
    if !role.may_decide() {
        return Err(PauseError::WrongRole);
    }
    let now = now.ok_or(PauseError::ClockUnavailable)?;
    let pause_hash = match pause_state(ledger) {
        PauseState::Paused { pause_hash, .. } => pause_hash,
        PauseState::Running => return Err(PauseError::NotPaused),
        PauseState::Unreadable => return Err(PauseError::StateUnreadable),
    };
    let record = passkey
        .filter(|p| credential_ok(p.credential_id))
        .ok_or(PauseError::NoPasskey)?;
    let body = Body::Approval {
        at: wib_timestamp(now as i64),
        rulebook_id: RULEBOOK.into(),
        receipt_hash: pause_hash,
        credential_id: record.credential_id.into(),
        settlement_key: None,
        outcome: None,
    };
    append_checked(ledger, scanner, &body)
        .map(|_| ())
        .map_err(PauseError::Receipt)
}

/// One plain line for the status screen. No hashes, no ids.
pub fn status_line(state: &PauseState, lang: Lang) -> &'static str {
    match (state, lang) {
        (PauseState::Running, Lang::English) => "Reeve is running.",
        (PauseState::Running, Lang::Indonesian) => "Reeve sedang berjalan.",
        (PauseState::Paused { .. }, l) => PauseBlock::Paused.owner_message(l),
        (PauseState::Unreadable, l) => PauseBlock::Unreadable.owner_message(l),
    }
}
