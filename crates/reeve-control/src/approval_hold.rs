//! The approval deadline (T-DC-804, T-DC-805, T-CT-806).
//!
//! A new version of an automation waits for the owner's passkey. This module keeps that wait safe:
//!
//! - **Nothing goes live without a yes and a passing check.** [`ApprovalHolds::may_run`] says yes
//!   only when the owner approved this exact version, the receipt ledger agrees, and a passing
//!   audit receipt exists for this stored version and suite version. A held, declined, parked,
//!   replaced or unaudited version runs 0 times, across restarts and scheduler ticks.
//! - **24 hours, then no.** [`crate::approval_settlement::Settlements::expire`] declines every hold whose deadline has passed
//!   and writes a receipt for it. At 23h59m59s the hold is still open; at 24h00m00s it is declined.
//! - **One reminder.** [`ApprovalHolds::send_due_reminders`] sends at most one reminder per hold
//!   through the mock chat, 1 hour before the deadline. The message carries only the deadline.
//! - **Parked, never deleted.** After the deadline the version stays in the held inbox as parked.
//!   There is no way to remove a hold in this module.
//! - **If in doubt, do not release.** No clock, a store that cannot be read or written, or a ledger
//!   that does not verify all answer "do not run" and change nothing.
//!
//! Time is passed in by the caller as Unix seconds (`None` when the clock is not available).
//! Library only: no network, no clock of its own. The same steps fit a rent reminder, an invoice,
//! a subscription notice or a marketing post.

use reeve_api::requests::wib_timestamp;
use reeve_receipts::{short_id, verify, Entry, Ledger, PiiScanner, Store};
use reeve_verify::ledger_bridge::{decisions_for, BridgeError, OwnerDecision};
use reeve_verify::{BoundAudit, Gate, GateError, Lang, MockChat, VersionAuditError};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::PathBuf;

/// The owner has 24 hours (F-CT-07, Hans 2026-12-20).
pub const DEADLINE_SECS: u64 = 86_400;
/// The one reminder goes out this long before the deadline.
pub const REMINDER_LEAD_SECS: u64 = 3_600;
/// Who is named on a decline the deadline made. It is not a passkey, so a reader can tell a
/// timeout from an owner's own decline.
pub const SYSTEM_CREDENTIAL: &str = "reeve-deadline";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HoldState {
    /// Waiting for the owner. Does not run.
    Open,
    /// The owner approved with a passkey. The only state that can run.
    Approved,
    /// The owner said no. Does not run.
    Declined,
    /// Owner asked for a revision. It cannot run.
    ChangeRequested,
    /// No answer in 24 hours: declined and kept in the held inbox. Does not run.
    Parked,
    /// A newer version came in while this one waited, so its approval is refused.
    Replaced,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hold {
    pub rulebook_id: String,
    pub version_hash: String,
    pub held_at: u64,
    pub deadline: u64,
    pub state: HoldState,
    pub reminded: bool,
}

#[derive(Debug)]
pub enum HoldError {
    /// The clock is not available, so nothing is decided.
    ClockUnavailable,
    /// The hold list could not be read or saved.
    Storage(String),
    /// The version hash is not a SHA-256 hex.
    BadVersion,
    /// This version is already held.
    AlreadyHeld,
    /// No hold for this version (for example the item changed after it was held).
    UnknownVersion,
    /// The hold is no longer open, so it cannot be approved or declined.
    NotOpen(HoldState),
    /// The deadline has passed. The sweep declines it.
    PastDeadline,
    /// The owner's answer is on record, but the hold list could not be saved after it.
    AnswerSaved,
    /// The receipt could not be written, so nothing changed.
    Receipt(BridgeError),
    /// The ledger could not be read or does not verify.
    Ledger,
    /// The reminder was refused by the checks in front of the chat.
    Reminder(GateError),
    /// The version has no valid passing audit for the current suite.
    Audit(VersionAuditError),
}

impl HoldError {
    /// The words for the owner. Technical detail stays in `Display`.
    pub fn owner_message(&self) -> &'static str {
        match self {
            HoldError::PastDeadline | HoldError::NotOpen(HoldState::Parked) => {
                "The review expired after 24 hours. Nothing was started."
            }
            HoldError::Audit(e) => e.owner_message(Lang::English),
            HoldError::NotOpen(HoldState::Approved) => {
                "You already approved this. Your first answer stands."
            }
            HoldError::NotOpen(HoldState::Declined) => {
                "You already said no. Nothing runs from this version."
            }
            HoldError::NotOpen(HoldState::ChangeRequested) => {
                "You already asked for a change. Nothing runs from this version."
            }
            HoldError::NotOpen(HoldState::Replaced) => {
                "A newer version replaced this one. Nothing runs from this one."
            }
            HoldError::AnswerSaved => {
                "Your answer is written down, but Reeve could not update its list. Check it again before you change anything."
            }
            _ => {
                "Reeve could not update this review just now. Nothing was released. It stays on hold."
            }
        }
    }

    pub fn owner_message_indonesian(&self) -> &'static str {
        match self {
            HoldError::PastDeadline | HoldError::NotOpen(HoldState::Parked) => {
                "Tinjauan berakhir setelah 24 jam. Tidak ada tindakan yang dimulai."
            }
            HoldError::Audit(e) => e.owner_message(Lang::Indonesian),
            HoldError::NotOpen(HoldState::Approved) => {
                "Anda sudah menyetujui ini. Jawaban pertama Anda yang berlaku."
            }
            HoldError::NotOpen(HoldState::Declined) => {
                "Anda sudah menolak. Tidak ada yang berjalan dari versi ini."
            }
            HoldError::NotOpen(HoldState::ChangeRequested) => {
                "Anda sudah meminta perubahan. Tidak ada yang berjalan dari versi ini."
            }
            HoldError::NotOpen(HoldState::Replaced) => {
                "Versi yang lebih baru sudah menggantikan ini. Tidak ada yang berjalan dari versi ini."
            }
            HoldError::AnswerSaved => {
                "Jawaban Anda sudah dicatat, tetapi Reeve belum bisa memperbarui daftarnya. Periksa lagi sebelum mengubah apa pun."
            }
            _ => "Reeve belum dapat memperbarui tinjauan ini. Tidak ada tindakan yang dimulai.",
        }
    }
}

impl fmt::Display for HoldError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HoldError::ClockUnavailable => write!(f, "the clock is not available"),
            HoldError::Storage(m) => write!(f, "hold storage failed: {m}"),
            HoldError::BadVersion => write!(f, "version hash is not a SHA-256 hex"),
            HoldError::AlreadyHeld => write!(f, "this version is already held"),
            HoldError::UnknownVersion => write!(f, "no hold for this version"),
            HoldError::NotOpen(s) => write!(f, "the hold is {s:?}, not open"),
            HoldError::PastDeadline => write!(f, "the deadline has passed"),
            HoldError::AnswerSaved => write!(f, "the answer is on record, the hold list is not"),
            HoldError::Receipt(e) => write!(f, "{e}"),
            HoldError::Ledger => write!(f, "the ledger could not be read or does not verify"),
            HoldError::Reminder(e) => write!(f, "{e}"),
            HoldError::Audit(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for HoldError {}

/// One line of the held inbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldItem {
    pub rulebook_id: String,
    pub version_hash: String,
    pub state: HoldState,
    pub title: &'static str,
    pub note: String,
}

fn is_hash(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn at(secs: u64) -> String {
    wib_timestamp(secs as i64)
}

/// The holds, saved to disk after every change so a restart finds them as they were.
#[derive(Debug, Default)]
pub struct ApprovalHolds {
    holds: Vec<Hold>,
    path: Option<PathBuf>,
    /// Makes every save fail, to test that nothing is released when storage is down.
    pub fail_saves: bool,
}

impl ApprovalHolds {
    /// Holds kept in memory only, for tests.
    pub fn in_memory() -> ApprovalHolds {
        ApprovalHolds::default()
    }

    /// Open the hold file. A missing file is an empty list; an unreadable one is an error and the
    /// caller must treat every version as held.
    pub fn open(path: impl Into<PathBuf>) -> Result<ApprovalHolds, HoldError> {
        let path = path.into();
        let holds = match std::fs::read_to_string(&path) {
            Ok(text) => {
                serde_json::from_str(&text).map_err(|e| HoldError::Storage(e.to_string()))?
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(HoldError::Storage(e.to_string())),
        };
        Ok(ApprovalHolds {
            holds,
            path: Some(path),
            fail_saves: false,
        })
    }

    pub fn holds(&self) -> &[Hold] {
        &self.holds
    }

    pub fn get(&self, version_hash: &str) -> Option<&Hold> {
        self.holds.iter().find(|h| h.version_hash == version_hash)
    }

    fn save(&self) -> Result<(), HoldError> {
        if self.fail_saves {
            return Err(HoldError::Storage("save refused (test)".into()));
        }
        let Some(path) = &self.path else {
            return Ok(());
        };
        let io = |e: std::io::Error| HoldError::Storage(e.to_string());
        let text =
            serde_json::to_string(&self.holds).map_err(|e| HoldError::Storage(e.to_string()))?;
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, text).map_err(io)?;
        std::fs::File::open(&tmp)
            .and_then(|f| f.sync_all())
            .map_err(io)?;
        std::fs::rename(&tmp, path).map_err(io)
    }

    /// Change the list and save it. If the save fails the change is undone.
    fn commit<T>(&mut self, change: impl FnOnce(&mut Vec<Hold>) -> T) -> Result<T, HoldError> {
        let backup = self.holds.clone();
        let out = change(&mut self.holds);
        if let Err(e) = self.save() {
            self.holds = backup;
            return Err(e);
        }
        Ok(out)
    }

    /// Hold a new version for the owner's answer. Any older version of the same rulebook that is
    /// still open is replaced, so an approval of the old one is refused.
    pub fn hold(
        &mut self,
        rulebook_id: &str,
        version_hash: &str,
        now: Option<u64>,
    ) -> Result<Hold, HoldError> {
        let now = now.ok_or(HoldError::ClockUnavailable)?;
        if !is_hash(version_hash) {
            return Err(HoldError::BadVersion);
        }
        if self.get(version_hash).is_some() {
            return Err(HoldError::AlreadyHeld);
        }
        let hold = Hold {
            rulebook_id: rulebook_id.to_string(),
            version_hash: version_hash.to_string(),
            held_at: now,
            deadline: now + DEADLINE_SECS,
            state: HoldState::Open,
            reminded: false,
        };
        let added = hold.clone();
        self.commit(|holds| {
            for h in holds.iter_mut() {
                if h.rulebook_id == added.rulebook_id && h.state == HoldState::Open {
                    h.state = HoldState::Replaced;
                }
            }
            holds.push(added);
        })?;
        Ok(hold)
    }

    pub(crate) fn open_hold(&self, version_hash: &str, now: u64) -> Result<&Hold, HoldError> {
        let hold = self.get(version_hash).ok_or(HoldError::UnknownVersion)?;
        if hold.state != HoldState::Open {
            return Err(HoldError::NotOpen(hold.state));
        }
        if now >= hold.deadline {
            return Err(HoldError::PastDeadline);
        }
        Ok(hold)
    }

    /// Apply a verified settlement receipt to the local cache.
    pub(crate) fn apply_settlement(
        &mut self,
        version_hash: &str,
        decision: OwnerDecision,
    ) -> Result<(), HoldError> {
        let state = match decision {
            OwnerDecision::Approved => HoldState::Approved,
            OwnerDecision::Declined => HoldState::Declined,
            OwnerDecision::ChangeRequested => HoldState::ChangeRequested,
        };
        self.commit(|holds| {
            if let Some(h) = holds.iter_mut().find(|h| h.version_hash == version_hash) {
                if h.state == HoldState::Open {
                    h.state = state;
                }
            }
        })
    }

    pub(crate) fn apply_expiry(&mut self, version_hash: &str) -> Result<(), HoldError> {
        self.commit(|holds| {
            if let Some(h) = holds.iter_mut().find(|h| h.version_hash == version_hash) {
                if h.state == HoldState::Open {
                    h.state = HoldState::Parked;
                }
            }
        })
    }

    fn check_approved_entries(
        &self,
        entries: &[Entry],
        version_hash: &str,
    ) -> Result<(), HoldError> {
        let hold = self.get(version_hash).ok_or(HoldError::UnknownVersion)?;
        if hold.state != HoldState::Approved {
            return Err(HoldError::NotOpen(hold.state));
        }
        let key = crate::approval_settlement::key(&hold.rulebook_id, version_hash);
        let matching = entries
            .iter()
            .filter(|entry| {
                let f = entry.fields();
                f.get("settlement_key").and_then(|v| v.as_str()) == Some(key.as_str())
                    && f.get("rulebook_id").and_then(|v| v.as_str())
                        == Some(hold.rulebook_id.as_str())
                    && reeve_verify::decision_of(entry)
                        == Some((version_hash, OwnerDecision::Approved))
            })
            .count();
        let total_for_key = entries
            .iter()
            .filter(|entry| {
                entry
                    .fields()
                    .get("settlement_key")
                    .and_then(|v| v.as_str())
                    == Some(key.as_str())
            })
            .count();
        let latest_approved = matches!(
            decisions_for(entries, version_hash).last(),
            Some((_, OwnerDecision::Approved))
        );
        if matching == 1 && total_for_key == 1 && latest_approved {
            Ok(())
        } else {
            Err(HoldError::Ledger)
        }
    }

    /// Verify owner approval and a passing audit receipt bound to the exact `stored_version`,
    /// `version_hash` and `expected_suite_version`. Fails closed on any missing or invalid check.
    pub fn check_may_run<S: Store>(
        &self,
        ledger: &Ledger<S>,
        stored_version: &str,
        version_hash: &str,
        expected_suite_version: &str,
        now: Option<u64>,
    ) -> Result<BoundAudit, HoldError> {
        if now.is_none() {
            return Err(HoldError::ClockUnavailable);
        }
        let entries = entries_of(ledger)?;
        self.check_approved_entries(&entries, version_hash)?;
        reeve_verify::verify_stored_version_audit(
            &entries,
            stored_version,
            Some(version_hash),
            expected_suite_version,
        )
        .map_err(HoldError::Audit)
    }

    /// May the scheduler run this version now? Yes only when the owner approved this exact version,
    /// the settlement ledger agrees, and a verified passing audit receipt exists for
    /// `stored_version` and `expected_suite_version`. Every doubt answers no.
    pub fn may_run<S: Store>(
        &self,
        ledger: &Ledger<S>,
        stored_version: &str,
        version_hash: &str,
        expected_suite_version: &str,
        now: Option<u64>,
    ) -> bool {
        self.check_may_run(
            ledger,
            stored_version,
            version_hash,
            expected_suite_version,
            now,
        )
        .is_ok()
    }

    /// Send the one reminder for each open hold that is inside its last hour. A hold is marked as
    /// reminded before the message goes out, so it can never get a second one, even if the first
    /// could not be delivered. Returns the versions reminded by this call.
    pub fn send_due_reminders<S: Store>(
        &mut self,
        chat: &mut MockChat,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        gate: &Gate<'_>,
        now: Option<u64>,
    ) -> Result<Vec<String>, HoldError> {
        let now = now.ok_or(HoldError::ClockUnavailable)?;
        let due: Vec<Hold> = self
            .holds
            .iter()
            .filter(|h| {
                h.state == HoldState::Open
                    && !h.reminded
                    && now < h.deadline
                    && now + REMINDER_LEAD_SECS >= h.deadline
            })
            .cloned()
            .collect();
        let stamp = at(now);
        let mut sent = Vec::new();
        for hold in due {
            self.commit(|holds| {
                if let Some(h) = holds
                    .iter_mut()
                    .find(|h| h.version_hash == hold.version_hash)
                {
                    h.reminded = true;
                }
            })?;
            let text = reminder_text(&hold);
            let run_id = format!("reminder-{}", short_id(&hold.version_hash, 12));
            gate.check(ledger, scanner, &stamp, &run_id, &text)
                .map_err(HoldError::Reminder)?;
            chat.deliver(ledger, &run_id, &text)
                .map_err(HoldError::Reminder)?;
            sent.push(hold.version_hash);
        }
        Ok(sent)
    }

    /// What the owner sees in the held inbox: waiting versions and parked ones. Parked versions
    /// stay here until the owner asks for them again.
    pub fn held_inbox(&self) -> Vec<HeldItem> {
        self.holds
            .iter()
            .filter_map(|h| {
                let (title, note) = match h.state {
                    HoldState::Open => (
                        "Waiting for your review",
                        format!(
                            "Review it before {}. If you do nothing it is declined and nothing goes live.",
                            at(h.deadline)
                        ),
                    ),
                    HoldState::Parked => (
                        "Parked, not live",
                        "You did not answer in 24 hours, so it was declined and nothing went live. It stays here until you ask for it again."
                            .to_string(),
                    ),
                    _ => return None,
                };
                Some(HeldItem {
                    rulebook_id: h.rulebook_id.clone(),
                    version_hash: h.version_hash.clone(),
                    state: h.state,
                    title,
                    note,
                })
            })
            .collect()
    }
}

/// The reminder: the deadline and what happens if nothing is done. No names, numbers or amounts.
pub fn reminder_text(hold: &Hold) -> String {
    format!(
        "Still want this change? Please look it over and answer before {}. If you do nothing it is declined and nothing goes live. Made with AI assistance.",
        at(hold.deadline)
    )
}

fn entries_of<S: Store>(ledger: &Ledger<S>) -> Result<Vec<Entry>, HoldError> {
    let entries = ledger.store().entries().map_err(|_| HoldError::Ledger)?;
    verify(&entries).map_err(|_| HoldError::Ledger)?;
    Ok(entries)
}
