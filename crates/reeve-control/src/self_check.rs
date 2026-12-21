//! T-DP-922 (F-DP-06, SEQ-DP-06): scheduled self-checks, and a failed check holds further calls.
//!
//! Every so often (weekly by default) the Auditor checks each approved automation again. This
//! module is the mock of that schedule: no network, no clock of its own (time comes in as Unix
//! seconds, so tests use a fake clock) and no model calls. The check itself comes in as a closure.
//!
//! - **One fact per slot.** A slot is one automation in one interval. The audit result is stored
//!   in the receipt ledger with the run id `self-check:<automation>:<slot>`. A second tick in the
//!   same slot finds that fact and does not run the check again, also after a restart, because
//!   the ledger is the memory and not the process.
//! - **A failed check holds the automation.** The failed audit fact is followed by one `blocked`
//!   operation receipt (rail [`RAIL`], ref [`REF_HOLD`]) that names the automation. From then on
//!   [`check_workflow_call`] says no, and [`crate::dispatch::dispatch_due_in_scope`] consults it
//!   before every item, so the messages stay staged and no connector is called.
//! - **Only a passing check lifts the hold.** A later passing self-check fact for the same
//!   automation clears it. A failing one keeps it. Nobody can lift it by editing a record,
//!   because the chain would break.
//! - **Fail closed.** A ledger that cannot be read, or whose chain does not verify, holds every
//!   call and no check is run on it.
//! - **A failing score is not rounded up.** `planted == 0` fails, and so does any miss.
//!
//! The pause here is per automation. It does not touch the global pause ([`crate::global_pause`])
//! and needs no passkey to lift, because the proof that it is fixed is a passing audit. The owner
//! sees [`failed_check_card`] in plain words. Works the same for rent reminders, invoices, bills,
//! subscription notices and posts.

use crate::p2_defs::{check as check_p2, Choice, OnSilence, P2Template, Undo};
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{
    append_checked, sha256_hex, verify, Body, GuardError, Ledger, OperationBody, OperationEvent,
    PiiScanner, Store,
};
use reeve_verify::ledger_bridge::{append_audit, AuditResult, BridgeError, AUDITOR_POSITION};
use reeve_verify::Lang;
use std::fmt;

/// The rail name on the hold receipt.
pub const RAIL: &str = "self_check";
/// Receipt ref for a hold after a failed self-check.
pub const REF_HOLD: &str = "self_check_hold";
/// Default interval between two self-checks of one automation.
pub const DEFAULT_INTERVAL_DAYS: u64 = 7;
/// WIB is UTC+7.
const WIB_OFFSET_SECS: u64 = 7 * 3600;
const DAY_SECS: u64 = 86_400;

/// One automation that gets a scheduled self-check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub workflow_id: String,
    /// Hex SHA-256 of the approved version the check is about.
    pub version_hash: String,
    /// Audit suite version bound to the check.
    pub suite_version: String,
}

/// What one run of the check found. Counts, not a score: the score is worked out here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CheckRun {
    pub planted: u32,
    pub caught: u32,
}

impl CheckRun {
    /// Passed only when something was planted and all of it was caught.
    pub fn passed(&self) -> bool {
        self.planted > 0 && self.caught == self.planted
    }

    fn score(&self) -> u8 {
        if self.planted == 0 {
            return 0;
        }
        let pct = u64::from(self.caught.min(self.planted)) * 100 / u64::from(self.planted);
        pct as u8
    }
}

/// What happened for one automation in one tick.
#[derive(Debug)]
pub enum SlotReport {
    /// The check ran and passed. A hold, if there was one, is lifted.
    Passed { run_id: String },
    /// The check ran and failed. The automation is now held.
    Failed { run_id: String },
    /// This slot already has its fact. The check was not run again.
    AlreadyDone { run_id: String },
    /// The ledger cannot be read. The check was not run and the automation stays held.
    LedgerUnreadable,
    /// The fact or the hold could not be stored. A failed audit fact without a hold still holds
    /// the automation, see [`check_workflow_call`].
    Unrecorded { run_id: String, why: String },
}

/// Why a call may not start for this automation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelfCheckBlock {
    /// The last self-check failed and no passing one has followed.
    Held,
    /// The ledger cannot be read, so nothing starts.
    Unreadable,
}

impl SelfCheckBlock {
    /// Plain words for the owner.
    pub fn owner_message(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (SelfCheckBlock::Held, Lang::English) => {
                "This automation failed its weekly check, so nothing was sent. It stays paused until a check passes."
            }
            (SelfCheckBlock::Held, Lang::Indonesian) => {
                "Otomatisasi ini gagal pemeriksaan mingguan, jadi tidak ada yang dikirim. Tetap dijeda sampai pemeriksaan lulus."
            }
            (SelfCheckBlock::Unreadable, Lang::English) => {
                "Reeve could not read the result of its weekly check, so nothing was sent."
            }
            (SelfCheckBlock::Unreadable, Lang::Indonesian) => {
                "Reeve tidak bisa membaca hasil pemeriksaan mingguannya, jadi tidak ada yang dikirim."
            }
        }
    }
}

impl fmt::Display for SelfCheckBlock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SelfCheckBlock::Held => write!(f, "self-check failed, automation held"),
            SelfCheckBlock::Unreadable => write!(f, "self-check state cannot be read"),
        }
    }
}

impl std::error::Error for SelfCheckBlock {}

/// Why a tick could not run at all. Nothing was run.
#[derive(Debug)]
pub enum TickError {
    ClockUnavailable,
    /// The interval is zero days.
    BadInterval,
}

impl fmt::Display for TickError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TickError::ClockUnavailable => write!(f, "no clock, no self-check"),
            TickError::BadInterval => write!(f, "interval must be at least one day"),
        }
    }
}

impl std::error::Error for TickError {}

/// The slot number of a moment: whole WIB days since the epoch, divided by the interval.
pub fn slot_of(now: u64, interval_days: u64) -> u64 {
    ((now + WIB_OFFSET_SECS) / DAY_SECS) / interval_days.max(1)
}

/// The run id of one automation in one slot.
pub fn run_id_for(workflow_id: &str, slot: u64) -> String {
    format!("self-check:{workflow_id}:{slot}")
}

/// The automation named in a run id, when it is a self-check run id.
fn workflow_of_run_id(run_id: &str) -> Option<&str> {
    let rest = run_id.strip_prefix("self-check:")?;
    let (workflow, slot) = rest.rsplit_once(':')?;
    (!workflow.is_empty() && slot.bytes().all(|b| b.is_ascii_digit()) && !slot.is_empty())
        .then_some(workflow)
}

/// Run the due self-checks. One check per automation per slot. `run_check` is the mock Auditor:
/// it is called only for an automation that has no fact for this slot and only when the ledger
/// reads and verifies. A failed check writes the failed audit fact and then the hold.
pub fn tick<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    interval_days: u64,
    targets: &[Target],
    mut run_check: impl FnMut(&Target) -> CheckRun,
) -> Result<Vec<(String, SlotReport)>, TickError> {
    let now = now.ok_or(TickError::ClockUnavailable)?;
    if interval_days == 0 {
        return Err(TickError::BadInterval);
    }
    let slot = slot_of(now, interval_days);
    let at = wib_timestamp(now as i64);
    let mut out = Vec::new();
    for target in targets {
        let run_id = run_id_for(&target.workflow_id, slot);
        let report = tick_one(ledger, scanner, &at, &run_id, target, &mut run_check);
        out.push((target.workflow_id.clone(), report));
    }
    Ok(out)
}

fn tick_one<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    at: &str,
    run_id: &str,
    target: &Target,
    run_check: &mut impl FnMut(&Target) -> CheckRun,
) -> SlotReport {
    let Ok(entries) = ledger.store().entries() else {
        return SlotReport::LedgerUnreadable;
    };
    if verify(&entries).is_err() {
        return SlotReport::LedgerUnreadable;
    }
    let done = entries.iter().any(|e| {
        let f = e.fields();
        f.get("kind").and_then(|v| v.as_str()) == Some("receipt")
            && f.get("run_id").and_then(|v| v.as_str()) == Some(run_id)
    });
    if done {
        return SlotReport::AlreadyDone {
            run_id: run_id.to_string(),
        };
    }
    let run = run_check(target);
    let result = AuditResult {
        at,
        run_id,
        version_hash: &target.version_hash,
        passed: run.passed(),
        score: run.score(),
        counts: Some((run.planted, run.caught.min(run.planted))),
        suite_version: Some(&target.suite_version),
    };
    if let Err(e) = append_audit(ledger, scanner, &result) {
        return SlotReport::Unrecorded {
            run_id: run_id.to_string(),
            why: bridge_why(&e),
        };
    }
    if run.passed() {
        return SlotReport::Passed {
            run_id: run_id.to_string(),
        };
    }
    let hold = Body::Operation(OperationBody {
        at: at.to_string(),
        operation_id: target.workflow_id.clone(),
        rail: RAIL.into(),
        event: OperationEvent::Blocked,
        tenant: None,
        amount: None,
        r#ref: Some(REF_HOLD.into()),
        channel: None,
        receipt_hash: sha256_hex(run_id.as_bytes()),
        recipe_version_hash: Some(target.version_hash.clone()),
    });
    match append_checked(ledger, scanner, &hold) {
        Ok(_) => SlotReport::Failed {
            run_id: run_id.to_string(),
        },
        Err(e) => SlotReport::Unrecorded {
            run_id: run_id.to_string(),
            why: guard_why(&e),
        },
    }
}

fn bridge_why(e: &BridgeError) -> String {
    e.to_string()
}

fn guard_why(e: &GuardError) -> String {
    e.to_string()
}

/// Read whether this automation is held. Anything odd reads as [`SelfCheckBlock::Unreadable`].
///
/// A failed audit with no hold receipt after it also counts as held: if the hold could not be
/// written, the failure still stops calls.
pub fn check_workflow_call<S: Store>(
    ledger: &Ledger<S>,
    workflow_id: &str,
) -> Result<(), SelfCheckBlock> {
    let Ok(entries) = ledger.store().entries() else {
        return Err(SelfCheckBlock::Unreadable);
    };
    if verify(&entries).is_err() {
        return Err(SelfCheckBlock::Unreadable);
    }
    let mut held = false;
    for e in &entries {
        let f = e.fields();
        let text = |k: &str| f.get(k).and_then(|v| v.as_str());
        match text("kind") {
            Some("operation")
                if text("rail") == Some(RAIL)
                    && text("event") == Some("blocked")
                    && text("ref") == Some(REF_HOLD)
                    && text("operation_id") == Some(workflow_id) =>
            {
                held = true;
            }
            Some("receipt")
                if text("position") == Some(AUDITOR_POSITION)
                    && text("run_id").and_then(workflow_of_run_id) == Some(workflow_id) =>
            {
                match text("verdict") {
                    Some("pass") if f.get("score").and_then(|v| v.as_i64()) == Some(100) => {
                        held = false;
                    }
                    // A fail, or a pass that is not a full score, holds.
                    _ => held = true,
                }
            }
            _ => {}
        }
    }
    if held {
        Err(SelfCheckBlock::Held)
    } else {
        Ok(())
    }
}

fn choice(label: &str, recommended: bool) -> Choice {
    Choice {
        label: label.to_string(),
        recommended,
    }
}

/// The P2 card for a failed self-check. Default: keep the automation paused.
pub fn failed_check_card(lang: Lang) -> P2Template {
    match lang {
        Lang::English => P2Template {
            name: "self_check_failed".to_string(),
            question: "A weekly check found a gap. Keep this automation paused?".to_string(),
            choices: vec![
                choice("Keep it paused", true),
                choice("Run it with extra checks", false),
                choice("Ask me tomorrow", false),
                choice("Explain first", false),
            ],
            reason: "The weekly self-check missed a planted mistake, so Reeve cannot vouch for this automation.".to_string(),
            impact: "While paused, no new message from this automation goes out. Waiting messages stay saved and go out after a check passes.".to_string(),
            risk: "Running on could send a wrong message or amount to a customer. Pausing only delays the reminder.".to_string(),
            cost: "Rp0. This is practice mode, nothing really goes out.".to_string(),
            explain_first: "Every week Reeve plants known mistakes in its own work and checks that it catches all of them. This week one slipped through. Reeve stops this automation until a later check catches everything.".to_string(),
            on_silence: OnSilence::Wait,
            silence_after: "The automation stays paused after 18:00 tomorrow".to_string(),
            undo: Undo::No,
        },
        Lang::Indonesian => P2Template {
            name: "self_check_failed".to_string(),
            question: "Pemeriksaan mingguan menemukan celah. Tetap jeda otomatisasi ini?".to_string(),
            choices: vec![
                choice("Tetap jeda", true),
                choice("Jalankan dengan pemeriksaan tambahan", false),
                choice("Tanya saya besok", false),
                choice("Jelaskan dulu", false),
            ],
            reason: "Pemeriksaan mandiri mingguan melewatkan kesalahan yang sengaja ditanam, jadi Reeve tidak bisa menjamin otomatisasi ini.".to_string(),
            impact: "Selama dijeda, tidak ada pesan baru dari otomatisasi ini yang terkirim. Pesan yang menunggu tetap tersimpan dan terkirim setelah pemeriksaan lulus.".to_string(),
            risk: "Jika tetap jalan, pesan atau jumlah yang salah bisa terkirim ke pelanggan. Menjeda hanya menunda pengingat.".to_string(),
            cost: "Rp0. Ini mode latihan, tidak ada yang benar-benar terkirim.".to_string(),
            explain_first: "Tiap minggu Reeve menanam kesalahan yang sudah diketahui di pekerjaannya sendiri dan memeriksa apakah semuanya tertangkap. Minggu ini ada yang lolos. Reeve menghentikan otomatisasi ini sampai pemeriksaan berikutnya menangkap semuanya.".to_string(),
            on_silence: OnSilence::Wait,
            silence_after: "Otomatisasi tetap dijeda setelah pukul 18.00 besok".to_string(),
            undo: Undo::No,
        },
    }
}

/// Problems with the failed-check card in this language. Empty means valid.
pub fn check_failed_check_card(t: &P2Template, lang: Lang) -> Vec<String> {
    let mut bad = check_p2(t);
    let (explain, keep) = match lang {
        Lang::English => ("Explain first", "Keep it paused"),
        Lang::Indonesian => ("Jelaskan dulu", "Tetap jeda"),
    };
    if !t.choices.iter().any(|c| c.label == explain) {
        bad.push("the card must offer explain first".to_string());
    }
    if t.choices
        .iter()
        .any(|c| c.recommended && c.label == explain)
    {
        bad.push("explain first must never be the recommendation".to_string());
    }
    if !t.choices.iter().any(|c| c.recommended && c.label == keep) {
        bad.push(
            "with money or messages involved the recommendation is to stay paused".to_string(),
        );
    }
    if t.on_silence != OnSilence::Wait {
        bad.push("silence must keep the automation paused, never run it".to_string());
    }
    bad
}
