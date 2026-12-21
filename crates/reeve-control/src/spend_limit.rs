//! T-CT-901 (F-CT-05, SEQ-CT-05, BR-023, BR-020): the owner's monthly spend limit for paid model calls.
//!
//! Every paid call is **reserved before it starts**. A reservation is a receipt, so the rule is the
//! same for any provider and a cheaper model is never treated differently. The steps:
//!
//! 1. The global pause gate is checked first ([`crate::global_pause::check_call_start`]).
//! 2. The month's use is read from the ledger: money settled plus money reserved and not yet
//!    settled or released, all in whole rupiah.
//! 3. If `use + estimate` is above the cap, nothing is reserved. A hold receipt is written and the
//!    owner gets a decision card ([`hold_card`]). The same happens when the price is unknown, the
//!    cap or ledger cannot be read, or the receipt cannot be written. **Fail closed.**
//! 4. Otherwise one reservation receipt is written, and only then may the caller make the call.
//!
//! Reading the month and writing the reservation happen under one `&mut Ledger`, so two calls can
//! never both see the same free room. Share the ledger between threads with a `Mutex`; the test
//! `concurrent_reservations_never_pass_the_cap` does exactly that. Money that is exactly at the cap
//! is allowed (`use + estimate == cap`); one rupiah more is held.
//!
//! The cap defaults to [`DEFAULT_MONTHLY_CAP`] (Rp100,000, BR-023). Only the owner changes it, with
//! a passkey record ([`set_cap`]). The warning at 80% is reported once, on the reservation that
//! crosses it ([`Reserved::crossed_warning`]).
//!
//! The month is the calendar month in WIB. Library only: no network, no clock of its own (time
//! comes in as Unix seconds), no model calls.

use crate::p2_defs::Choice;
use crate::role::Role;
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{
    append_checked, sha256_hex, verify, Body, GuardError, Ledger, OperationBody, OperationEvent,
    PiiScanner, Store,
};
use reeve_verify::Lang;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Receipt rail for everything in this module.
pub const RAIL: &str = "spend";
/// Rulebook name on the passkey approval of a new cap.
pub const RULEBOOK: &str = "spend_cap";
/// Whole rupiah per workspace per month until the owner sets another cap (BR-023).
pub const DEFAULT_MONTHLY_CAP: u64 = 100_000;
/// Percent of the cap at which the owner gets a warning (BR-023).
pub const WARN_PERCENT: u64 = 80;
const MAX_CALL_ID_CHARS: usize = 64;
const MAX_CREDENTIAL_CHARS: usize = 128;
/// Biggest amount a receipt can carry.
const MAX_AMOUNT: u64 = i64::MAX as u64;

/// How a held call is explained. Nothing was reserved and no call was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HoldReason {
    /// The call would pass the cap, or the cap is already used up.
    CapReached,
    /// The price is not known, so the cost cannot be checked.
    UnknownPrice,
    /// The whole business is paused.
    Paused,
    /// The records cannot be read, verified or written.
    Unreadable,
    /// The same call id is already reserved or finished.
    DuplicateCall,
    /// The call id or the amount is not usable.
    BadRequest,
}

/// A call that was held: nothing reserved, nothing spent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hold {
    pub reason: HoldReason,
    /// Whole rupiah left this month when the call was held. `None` when it could not be read.
    pub remaining: Option<u64>,
}

/// A reservation that was written. The caller may now make the paid call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reserved {
    pub call_id: String,
    pub amount: u64,
    pub remaining_after: u64,
    /// True only on the reservation that moved use from below 80% to 80% or more.
    pub crossed_warning: bool,
}

/// Money this month, in whole rupiah.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Budget {
    pub cap: u64,
    pub settled: u64,
    pub reserved: u64,
}

impl Budget {
    pub fn used(&self) -> u64 {
        self.settled.saturating_add(self.reserved)
    }
    pub fn remaining(&self) -> u64 {
        self.cap.saturating_sub(self.used())
    }
    /// 80% or more of the cap is used. A cap of Rp0 is always at its limit.
    pub fn warning(&self) -> bool {
        warned(self.used(), self.cap)
    }
}

fn warned(used: u64, cap: u64) -> bool {
    u128::from(used) * 100 >= u128::from(cap) * u128::from(WARN_PERCENT)
}

#[derive(Clone, Copy, PartialEq)]
enum CallState {
    Reserved(u64),
    Settled,
    Released,
}

struct Reading {
    budget: Budget,
    calls: HashMap<String, CallState>,
}

fn month_of(now: u64) -> Option<String> {
    let at = wib_timestamp(i64::try_from(now).ok()?);
    Some(at.get(..7)?.to_string())
}

fn call_id_ok(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_CALL_ID_CHARS
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Read the month from the ledger. `None` when it cannot be read or verified.
fn read<S: Store>(ledger: &Ledger<S>, month: &str) -> Option<Reading> {
    let entries = ledger.store().entries().ok()?;
    verify(&entries).ok()?;
    let mut cap = DEFAULT_MONTHLY_CAP;
    let mut pending: Vec<(String, u64)> = vec![];
    let mut calls: HashMap<String, CallState> = HashMap::new();
    let mut settled: u64 = 0;
    for e in &entries {
        let f = e.fields();
        let text = |k: &str| f.get(k).and_then(|v| v.as_str());
        match text("kind") {
            Some("operation") if text("rail") == Some(RAIL) => {
                let amount = f.get("amount").and_then(|v| v.as_u64()).unwrap_or(0);
                let r = text("ref").unwrap_or_default();
                let id = text("operation_id")
                    .unwrap_or_default()
                    .trim_start_matches("spend:")
                    .to_string();
                if r.starts_with("spend:cap:") {
                    pending.push((e.entry_hash()?.to_string(), amount));
                } else if r.ends_with(month) {
                    match (text("event"), r.split(':').nth(1)) {
                        (Some("send_started"), Some("reserve")) => {
                            calls.insert(id, CallState::Reserved(amount));
                        }
                        (Some("message_logged"), Some("settle")) => {
                            if let Some(CallState::Reserved(_)) = calls.get(&id) {
                                settled = settled.checked_add(amount)?;
                                calls.insert(id, CallState::Settled);
                            }
                        }
                        (Some("credit_kept"), Some("release")) => {
                            if let Some(CallState::Reserved(_)) = calls.get(&id) {
                                calls.insert(id, CallState::Released);
                            }
                        }
                        _ => {}
                    }
                }
            }
            Some("approval") if text("rulebook_id") == Some(RULEBOOK) => {
                let ok = f.get("outcome").is_none()
                    && text("credential_id").is_some_and(|c| !c.is_empty());
                let hit = pending
                    .iter()
                    .find(|(h, _)| Some(h.as_str()) == text("receipt_hash"));
                if let (true, Some((_, amount))) = (ok, hit) {
                    cap = *amount;
                }
            }
            _ => {}
        }
    }
    let mut reserved: u64 = 0;
    for s in calls.values() {
        if let CallState::Reserved(a) = s {
            reserved = reserved.checked_add(*a)?;
        }
    }
    Some(Reading {
        budget: Budget {
            cap,
            settled,
            reserved,
        },
        calls,
    })
}

/// The budget for the month that contains `now`. `None` when it cannot be read.
pub fn budget<S: Store>(ledger: &Ledger<S>, now: Option<u64>) -> Option<Budget> {
    read(ledger, &month_of(now?)?).map(|r| r.budget)
}

fn op<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: u64,
    id: &str,
    event: OperationEvent,
    kind: &str,
    amount: u64,
) -> Result<reeve_receipts::Entry, GuardError> {
    let month = month_of(now).unwrap_or_default();
    let body = Body::Operation(OperationBody {
        at: wib_timestamp(now as i64),
        operation_id: format!("spend:{id}"),
        rail: RAIL.into(),
        event,
        tenant: None,
        amount: i64::try_from(amount).ok(),
        r#ref: Some(format!("spend:{kind}:{month}")),
        channel: None,
        receipt_hash: sha256_hex(RULEBOOK.as_bytes()),
        recipe_version_hash: None,
    });
    append_checked(ledger, scanner, &body)
}

fn hold<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    id: &str,
    estimate: u64,
    reason: HoldReason,
    remaining: Option<u64>,
) -> Hold {
    // Best effort: a held call is already stopped, the receipt only tells the owner why.
    if let (Some(n), true) = (now, call_id_ok(id)) {
        let _ = op(
            ledger,
            scanner,
            n,
            id,
            OperationEvent::Blocked,
            "hold",
            estimate.min(MAX_AMOUNT),
        );
    }
    Hold { reason, remaining }
}

/// Write a hold receipt for a call that a caller stopped on its own (for example a price check
/// that found no usable route). Nothing is reserved. Returns the hold to show the owner.
pub fn record_hold<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    call_id: &str,
    reason: HoldReason,
) -> Hold {
    let remaining = budget(ledger, now).map(|b| b.remaining());
    hold(ledger, scanner, now, call_id, 0, reason, remaining)
}

/// Reserve room for one paid call. `estimate` is whole rupiah and `None` means the price is
/// unknown. `Ok` is the only answer that lets the call start.
pub fn reserve<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    call_id: &str,
    estimate: Option<u64>,
) -> Result<Reserved, Hold> {
    let h = |ledger: &mut Ledger<S>, r, rem| {
        hold(ledger, scanner, now, call_id, estimate.unwrap_or(0), r, rem)
    };
    let (Some(n), true) = (now, call_id_ok(call_id)) else {
        return Err(h(ledger, HoldReason::BadRequest, None));
    };
    match crate::global_pause::check_call_start(ledger) {
        Ok(()) => {}
        Err(crate::global_pause::PauseBlock::Paused) => {
            return Err(h(ledger, HoldReason::Paused, None));
        }
        Err(crate::global_pause::PauseBlock::Unreadable) => {
            return Err(Hold {
                reason: HoldReason::Unreadable,
                remaining: None,
            });
        }
    }
    let Some(reading) = month_of(n).and_then(|m| read(ledger, &m)) else {
        return Err(Hold {
            reason: HoldReason::Unreadable,
            remaining: None,
        });
    };
    let b = reading.budget;
    let remaining = Some(b.remaining());
    if reading.calls.contains_key(call_id) {
        return Err(h(ledger, HoldReason::DuplicateCall, remaining));
    }
    let Some(amount) = estimate else {
        return Err(h(ledger, HoldReason::UnknownPrice, remaining));
    };
    if amount > MAX_AMOUNT || amount > b.remaining() {
        return Err(h(ledger, HoldReason::CapReached, remaining));
    }
    if op(
        ledger,
        scanner,
        n,
        call_id,
        OperationEvent::SendStarted,
        "reserve",
        amount,
    )
    .is_err()
    {
        return Err(Hold {
            reason: HoldReason::Unreadable,
            remaining,
        });
    }
    Ok(Reserved {
        call_id: call_id.to_string(),
        amount,
        remaining_after: b.remaining() - amount,
        crossed_warning: !b.warning() && warned(b.used() + amount, b.cap),
    })
}

/// Why a settle or release was refused. Nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinishError {
    /// No open reservation with this id this month.
    NotReserved,
    Unreadable,
}

fn finish<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    call_id: &str,
    event: OperationEvent,
    kind: &str,
    amount: Option<u64>,
) -> Result<(), FinishError> {
    let n = now.ok_or(FinishError::Unreadable)?;
    let reading = month_of(n)
        .and_then(|m| read(ledger, &m))
        .ok_or(FinishError::Unreadable)?;
    let Some(CallState::Reserved(reserved)) = reading.calls.get(call_id).copied() else {
        return Err(FinishError::NotReserved);
    };
    let amount = amount.unwrap_or(reserved).min(MAX_AMOUNT);
    op(ledger, scanner, n, call_id, event, kind, amount)
        .map(|_| ())
        .map_err(|_| FinishError::Unreadable)
}

/// The call finished and cost `actual` rupiah (`None`: price still unknown, so the reserved amount
/// stays as the cost, the safe side). The actual cost counts even if it is above the reservation.
pub fn settle<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    call_id: &str,
    actual: Option<u64>,
) -> Result<(), FinishError> {
    finish(
        ledger,
        scanner,
        now,
        call_id,
        OperationEvent::MessageLogged,
        "settle",
        actual,
    )
}

/// The call never started or was cancelled, so its room goes back to the month.
pub fn release<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    call_id: &str,
) -> Result<(), FinishError> {
    finish(
        ledger,
        scanner,
        now,
        call_id,
        OperationEvent::CreditKept,
        "release",
        None,
    )
}

/// Why a cap change was refused. Nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapError {
    /// Only the owner changes the cap.
    WrongRole,
    ClockUnavailable,
    NoPasskey,
    Receipt,
}

impl CapError {
    pub fn owner_message(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (CapError::WrongRole, Lang::English) => {
                "Only the owner can change the monthly budget. Nothing was changed."
            }
            (CapError::WrongRole, Lang::Indonesian) => {
                "Hanya pemilik yang bisa mengubah anggaran bulanan. Tidak ada yang diubah."
            }
            (CapError::NoPasskey, Lang::English) => {
                "Changing the monthly budget needs your passkey. The budget stays as it was."
            }
            (CapError::NoPasskey, Lang::Indonesian) => {
                "Mengubah anggaran bulanan perlu passkey Anda. Anggaran tetap seperti semula."
            }
            (CapError::ClockUnavailable | CapError::Receipt, Lang::English) => {
                "Not done: Reeve could not record the change. The budget stays as it was."
            }
            (CapError::ClockUnavailable | CapError::Receipt, Lang::Indonesian) => {
                "Belum berhasil: Reeve tidak bisa mencatat perubahan. Anggaran tetap seperti semula."
            }
        }
    }
}

/// Set the monthly cap in whole rupiah. Owner only, with a passkey record. The new cap counts only
/// after both receipts are stored, so a failed write leaves the old cap in place.
pub fn set_cap<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    role: Role,
    cap: u64,
    credential_id: Option<&str>,
) -> Result<(), CapError> {
    if role != Role::Owner {
        return Err(CapError::WrongRole);
    }
    let n = now.ok_or(CapError::ClockUnavailable)?;
    let credential = credential_id
        .filter(|c| {
            !c.is_empty()
                && c.len() <= MAX_CREDENTIAL_CHARS
                && c.chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
        })
        .ok_or(CapError::NoPasskey)?;
    let entry = op(
        ledger,
        scanner,
        n,
        "cap",
        OperationEvent::RulesUpgraded,
        "cap",
        cap.min(MAX_AMOUNT),
    )
    .map_err(|_| CapError::Receipt)?;
    let hash = entry.entry_hash().ok_or(CapError::Receipt)?.to_string();
    let approval = Body::Approval {
        at: wib_timestamp(n as i64),
        rulebook_id: RULEBOOK.into(),
        receipt_hash: hash,
        credential_id: credential.into(),
        settlement_key: None,
        outcome: None,
    };
    append_checked(ledger, scanner, &approval)
        .map(|_| ())
        .map_err(|_| CapError::Receipt)
}

fn rupiah(n: u64, lang: Lang) -> String {
    let sep = if lang == Lang::English { ',' } else { '.' };
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(sep);
        }
        out.push(c);
    }
    format!("Rp{out}")
}

/// The one plain line for the owner about this month, for example "Rp80,000 of Rp100,000 used".
pub fn status_line(b: &Budget, lang: Lang) -> String {
    let (used, cap) = (rupiah(b.used(), lang), rupiah(b.cap, lang));
    match lang {
        Lang::English => format!("{used} of {cap} monthly budget used."),
        Lang::Indonesian => format!("{used} dari anggaran bulanan {cap} terpakai."),
    }
}

/// The warning shown once at 80%.
pub fn warning_line(b: &Budget, lang: Lang) -> String {
    match lang {
        Lang::English => format!(
            "Heads up: {} Work still runs. At the limit, new paid work waits for you.",
            status_line(b, lang)
        ),
        Lang::Indonesian => format!(
            "Perhatian: {} Pekerjaan tetap berjalan. Saat batas tercapai, pekerjaan berbayar yang baru menunggu Anda.",
            status_line(b, lang)
        ),
    }
}

/// The decision card for a held call: a plain question, 2 to 4 options, one recommended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoldCard {
    pub question: String,
    pub detail: String,
    pub options: Vec<Choice>,
}

/// The card for a hold. `None` for holds the owner cannot act on here (a duplicate or bad request).
pub fn hold_card(h: &Hold, b: Option<&Budget>, lang: Lang) -> Option<HoldCard> {
    let c = |label: &str, recommended: bool| Choice {
        label: label.into(),
        recommended,
    };
    let en = lang == Lang::English;
    let (question, detail) = match (h.reason, b) {
        (HoldReason::CapReached, Some(b)) => (
            if en {
                "The monthly AI budget is used up. What should Reeve do?"
            } else {
                "Anggaran AI bulan ini sudah habis. Apa yang harus Reeve lakukan?"
            },
            status_line(b, lang),
        ),
        (HoldReason::UnknownPrice, _) => (
            if en {
                "Reeve does not know what this work costs, so it is on hold. What should it do?"
            } else {
                "Reeve belum tahu biaya pekerjaan ini, jadi ditahan. Apa yang harus dilakukan?"
            },
            if en {
                "Nothing was spent.".into()
            } else {
                "Tidak ada uang yang terpakai.".into()
            },
        ),
        _ => return None,
    };
    let options = if en {
        vec![
            c("Wait until next month", true),
            c("Raise the monthly budget", false),
            c("Explain first", false),
        ]
    } else {
        vec![
            c("Tunggu sampai bulan depan", true),
            c("Naikkan anggaran bulanan", false),
            c("Jelaskan dulu", false),
        ]
    };
    Some(HoldCard {
        question: question.into(),
        detail,
        options,
    })
}
