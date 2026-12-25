//! Due-date schedules in Jakarta time (T-PL-850, T-PL-851, BP-13.1.2, F-PL-04, F-WF-06).
//!
//! A reminder is tied to one approved version and one due day each month (for example rent on the
//! 1st, an invoice on the 31st, a bill on the 15th). It fires `days_before_due` days earlier
//! (3 unless the owner changed it) on the Jakarta calendar, never before 08:00 Jakarta time.
//!
//! - **Calendar.** Jakarta is UTC+7 all year. A due day that a month does not have (31 in
//!   April, 30 in February) moves to the last day of that month. The count back is done on real
//!   calendar days, so month ends and leap years come out right.
//! - **Bound to the approval.** [`Registry::register`] checks that the stored version still
//!   hashes to the approved hash. A schedule never runs an unapproved version.
//! - **One run per slot.** The slot key is the automation, the approved hash and the Jakarta date.
//!   A [`Lease`] hands each key to one scheduler instance. A repeat tick or a second instance
//!   writes one "duplicate ignored" receipt and starts nothing. The in-memory lease is enough for
//!   one process; a shared lock table comes later, so production stays one scheduler.
//!
//! - **Inside the approved scope (BR-031).** Every slot starts through
//!   [`RunStarter::tick_in_scope`], after the audit check. The caller gives a [`ScopeGate`]: the
//!   owner's approved scopes and what each run is about to do. A run outside its scope starts
//!   nothing, writes one `outside_workflow` skip receipt and returns the refusal with its card.
//!   There is no tick without this gate.
//!
//! Library only: no clock, no network. Time is Unix seconds from the caller (`None` when the
//! clock is not available, which starts nothing).

use crate::health::Health;
use crate::p2_defs::P2Template;
use crate::run_start::{
    verify_audited_version, Outcome, RunStarter, ScopedTick, Skip, StartError, Tick, WorkflowRecord,
};
use crate::workflow_scope::{RunPlan, ScopeBook, ScopeRefusal};
use reeve_receipts::{Ledger, LifecycleEvent, PiiScanner, Store};
use reeve_verify::{Lang, VersionAuditError};
use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::sync::{Arc, Mutex};

pub const TIMEZONE: &str = "Asia/Jakarta";
/// Jakarta is UTC+7 all year, no daylight saving.
const WIB_OFFSET_SECS: i64 = 7 * 3600;
/// Nothing is sent before 08:00 Jakarta time (BR-005).
pub const QUIET_UNTIL_SECS: u32 = 8 * 3600;
pub const DEFAULT_DAYS_BEFORE_DUE: u8 = 3;
/// A reminder further than four weeks ahead is almost certainly a typing mistake.
pub const MAX_DAYS_BEFORE_DUE: u8 = 28;
/// The receipt reason for a repeat start of the same slot.
pub const DUPLICATE_REASON: &str = "duplicate_ignored";

/// A calendar day, no time of day.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub struct Date {
    pub year: i64,
    pub month: u32,
    pub day: u32,
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

const MONTHS: [(&str, &str); 12] = [
    ("January", "Januari"),
    ("February", "Februari"),
    ("March", "Maret"),
    ("April", "April"),
    ("May", "Mei"),
    ("June", "Juni"),
    ("July", "Juli"),
    ("August", "Agustus"),
    ("September", "September"),
    ("October", "Oktober"),
    ("November", "November"),
    ("December", "Desember"),
];

pub fn month_word(month: u32, lang: Lang) -> &'static str {
    let month = MONTHS[(month as usize).clamp(1, 12) - 1];
    match lang {
        Lang::English => month.0,
        Lang::Indonesian => month.1,
    }
}

pub fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => {
            if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 {
                29
            } else {
                28
            }
        }
    }
}

pub fn days_from_civil(d: Date) -> i64 {
    let y = if d.month <= 2 { d.year - 1 } else { d.year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (d.month as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d.day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn civil_from_days(days: i64) -> Date {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    Date { year, month, day }
}

/// The Jakarta calendar day and the seconds since Jakarta midnight for a Unix time.
pub fn wib_day(at: u64) -> (Date, u32) {
    let local = at as i64 + WIB_OFFSET_SECS;
    (
        civil_from_days(local.div_euclid(86_400)),
        local.rem_euclid(86_400) as u32,
    )
}

/// The due date in a month: the due day, or the last day of the month when it is shorter.
pub fn due_date(year: i64, month: u32, due_day: u8) -> Date {
    Date {
        year,
        month,
        day: u32::from(due_day).min(days_in_month(year, month)),
    }
}

/// The day the reminder goes out: `days_before_due` calendar days before the due date.
pub fn reminder_date(due: Date, days_before_due: u8) -> Date {
    civil_from_days(days_from_civil(due) - i64::from(days_before_due))
}

/// Why a schedule was not registered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegisterError {
    /// The stored version does not hash to the approved hash.
    NotApproved,
    /// The stored version has no passing audit receipt for the current suite.
    NotAudited,
    /// The saved check record could not be read or verified.
    Ledger,
    /// The due day must be 1 to 31.
    BadDueDay,
    /// Days before the due date must be 0 to 28.
    BadDaysBefore,
}

impl RegisterError {
    /// One plain line for the owner.
    pub fn owner_message(&self) -> &'static str {
        match self {
            RegisterError::NotApproved => {
                "This version is not the one you approved, so it was not scheduled."
            }
            RegisterError::NotAudited => {
                "This version has not passed the required check yet, so it was not scheduled."
            }
            RegisterError::Ledger => {
                "Reeve could not verify the saved check record, so it was not scheduled."
            }
            RegisterError::BadDueDay => "Pick a due day from 1 to 31.",
            RegisterError::BadDaysBefore => "Pick between 0 and 28 days before the due date.",
        }
    }
}

/// One approved reminder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Schedule {
    pub workflow_id: String,
    pub version_hash: String,
    pub due_day: u8,
    pub days_before_due: u8,
    /// The owner's own noun, for example "rent reminders", used in decision messages.
    pub subject: String,
}

/// The one-run-per-day key.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SlotKey {
    pub workflow_id: String,
    pub version_hash: String,
    pub wib_date: String,
}

impl SlotKey {
    /// The same slot always gives the same text.
    pub fn lock_key(&self) -> String {
        format!(
            "{}|{}|{}",
            self.workflow_id, self.version_hash, self.wib_date
        )
    }
}

/// The approved schedules, one per automation.
#[derive(Debug, Default)]
pub struct Registry {
    schedules: BTreeMap<String, Schedule>,
}

impl Registry {
    pub fn new() -> Registry {
        Registry::default()
    }

    /// Register after the owner's passkey approval and passing audit. `days_before_due` is the
    /// owner's own field; `None` means the default of 3. A new approval of the same automation
    /// replaces the old one.
    #[allow(clippy::too_many_arguments)]
    pub fn register<S: Store>(
        &mut self,
        ledger: &Ledger<S>,
        workflow_id: &str,
        approved_hash: &str,
        stored_version: &str,
        expected_suite_version: &str,
        due_day: u8,
        days_before_due: Option<u8>,
        subject: &str,
    ) -> Result<(), RegisterError> {
        match verify_audited_version(
            ledger,
            stored_version,
            approved_hash,
            expected_suite_version,
        ) {
            Ok(_) => {}
            Err(VersionAuditError::BrokenLedger) => return Err(RegisterError::Ledger),
            Err(
                VersionAuditError::VersionMismatch { .. }
                | VersionAuditError::MalformedVersion(_)
                | VersionAuditError::InvalidVersionHash
                | VersionAuditError::Bundle(_),
            ) => return Err(RegisterError::NotApproved),
            Err(
                VersionAuditError::MissingSuiteVersion
                | VersionAuditError::MissingAudit
                | VersionAuditError::AuditFailed
                | VersionAuditError::NotApproved
                | VersionAuditError::ReceiptSave(_),
            ) => return Err(RegisterError::NotAudited),
        }
        if !(1..=31).contains(&due_day) {
            return Err(RegisterError::BadDueDay);
        }
        let days_before_due = days_before_due.unwrap_or(DEFAULT_DAYS_BEFORE_DUE);
        if days_before_due > MAX_DAYS_BEFORE_DUE {
            return Err(RegisterError::BadDaysBefore);
        }
        self.schedules.insert(
            workflow_id.to_string(),
            Schedule {
                workflow_id: workflow_id.to_string(),
                version_hash: approved_hash.to_string(),
                due_day,
                days_before_due,
                subject: subject.to_string(),
            },
        );
        Ok(())
    }

    pub fn remove(&mut self, workflow_id: &str) {
        self.schedules.remove(workflow_id);
    }

    /// Every registered schedule.
    pub fn iter(&self) -> impl Iterator<Item = &Schedule> {
        self.schedules.values()
    }

    pub fn get(&self, workflow_id: &str) -> Option<&Schedule> {
        self.schedules.get(workflow_id)
    }

    /// The schedules whose reminder day is today in Jakarta and whose time is 08:00 or later.
    /// Before 08:00 Jakarta time this is always empty.
    pub fn due_at(&self, now: u64) -> Vec<(&Schedule, SlotKey)> {
        let (today, secs) = wib_day(now);
        if secs < QUIET_UNTIL_SECS {
            return Vec::new();
        }
        // The due date is in this month or the next (a reminder reaches back at most 28 days).
        let (ny, nm) = if today.month == 12 {
            (today.year + 1, 1)
        } else {
            (today.year, today.month + 1)
        };
        self.schedules
            .values()
            .filter(|s| {
                [(today.year, today.month), (ny, nm)]
                    .into_iter()
                    .any(|(y, m)| {
                        reminder_date(due_date(y, m, s.due_day), s.days_before_due) == today
                    })
            })
            .map(|s| {
                let key = SlotKey {
                    workflow_id: s.workflow_id.clone(),
                    version_hash: s.version_hash.clone(),
                    wib_date: today.to_string(),
                };
                (s, key)
            })
            .collect()
    }
}

/// Hands each slot key to one caller. A real shared lock table replaces the in-memory one later.
pub trait Lease: Send + Sync {
    /// `true` for the first caller of a key, `false` for every later one.
    fn claim(&self, key: &str) -> bool;
    /// Give a key back, for example when the start could not be recorded and may be tried again.
    fn release(&self, key: &str);
}

/// A lease kept in memory. Clones share the same keys, so two schedulers in one process can use
/// one lease.
#[derive(Debug, Clone, Default)]
pub struct MemoryLease {
    claimed: Arc<Mutex<HashSet<String>>>,
}

impl MemoryLease {
    pub fn new() -> MemoryLease {
        MemoryLease::default()
    }
}

impl Lease for MemoryLease {
    fn claim(&self, key: &str) -> bool {
        self.claimed
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key.to_string())
    }

    fn release(&self, key: &str) {
        self.claimed
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(key);
    }
}

/// What happened to one slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlotOutcome {
    Started {
        run_id: String,
    },
    Skipped(Skip),
    /// Another tick or another scheduler already has this slot.
    Duplicate,
}

#[derive(Debug)]
pub struct SlotResult {
    pub slot: SlotKey,
    pub outcome: SlotOutcome,
    pub card: Option<P2Template>,
    /// Why the run was refused as outside the approved scope (BR-031), with the owner's decision
    /// card. `None` for every other outcome, and when the same refusal is already open.
    pub refusal: Option<Box<ScopeRefusal>>,
}

/// What a scheduled run is checked against before it starts (BR-031): the owner's approved scopes
/// and what each run is about to do. A scheduled run has no other way in, so there is no tick
/// without a gate.
pub struct ScopeGate<'a> {
    pub book: &'a mut ScopeBook,
    /// What the run of this workflow is about to do: steps, channels, recipients, message count,
    /// amount and level. The version in the plan is ignored: the scheduler always uses the
    /// version it is about to run (the approved hash of the record).
    pub plan_for: &'a dyn Fn(&str) -> RunPlan,
}

/// Turns the clock into starts: finds due slots, claims each once, then asks the run starter.
pub struct Scheduler {
    pub registry: Registry,
    pub starter: RunStarter,
    /// Counts failed checks per automation and stops one after three in a row.
    pub health: Health,
    lease: Arc<dyn Lease>,
}

impl Scheduler {
    pub fn new(lease: Arc<dyn Lease>) -> Scheduler {
        Scheduler {
            registry: Registry::new(),
            starter: RunStarter::new(),
            health: Health::new(),
            lease,
        }
    }

    /// Handle one clock tick. Before 08:00 Jakarta time, or with no clock, nothing starts. Every
    /// run is checked against the approved scope before it starts (BR-031): a run outside it
    /// starts nothing, writes one refusal receipt and shows up as `Skipped(Skip::OutsideScope)`.
    pub fn tick<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        records: &[WorkflowRecord],
        now: Option<u64>,
        expected_suite_version: &str,
        gate: &mut ScopeGate<'_>,
    ) -> Result<Vec<SlotResult>, StartError> {
        let now = now.ok_or(StartError::ClockUnavailable)?;
        let due: Vec<(Schedule, SlotKey)> = self
            .registry
            .due_at(now)
            .into_iter()
            .map(|(s, k)| (s.clone(), k))
            .collect();
        let mut out = Vec::new();
        for (schedule, slot) in due {
            let lock = slot.lock_key();
            if !self.lease.claim(&lock) {
                RunStarter::receipt(
                    ledger,
                    scanner,
                    now,
                    format!("slot-{}-{}", schedule.workflow_id, slot.wib_date),
                    LifecycleEvent::ScheduleSkipped,
                    Some(DUPLICATE_REASON),
                )?;
                out.push(SlotResult {
                    slot,
                    outcome: SlotOutcome::Duplicate,
                    card: None,
                    refusal: None,
                });
                continue;
            }
            let result = self.start(
                ledger,
                scanner,
                records,
                &schedule,
                now,
                expected_suite_version,
                gate,
            );
            let result = match result {
                Ok(r) => r,
                Err(e) => {
                    // Nothing was recorded, so let the next tick try this slot again.
                    self.lease.release(&lock);
                    self.health
                        .failure(&schedule.workflow_id, &schedule.subject);
                    return Err(e);
                }
            };
            if matches!(result.result.outcome, Outcome::Started { .. }) {
                self.health.success(&schedule.workflow_id);
            }
            let (outcome, card) = match result.result.outcome {
                Outcome::Started { run_id } => {
                    (SlotOutcome::Started { run_id }, result.result.card)
                }
                Outcome::Skipped(s) => (SlotOutcome::Skipped(s), result.result.card),
            };
            out.push(SlotResult {
                slot,
                outcome,
                card,
                refusal: result.refusal,
            });
        }
        Ok(out)
    }

    #[allow(clippy::too_many_arguments)]
    fn start<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        records: &[WorkflowRecord],
        schedule: &Schedule,
        now: u64,
        expected_suite_version: &str,
        gate: &mut ScopeGate<'_>,
    ) -> Result<ScopedTick, StartError> {
        let plain = |result| ScopedTick {
            result,
            refusal: None,
        };
        if self.health.is_stopped(&schedule.workflow_id) {
            let run_id = format!("tick-{}-{now}", schedule.workflow_id);
            return self
                .starter
                .skip(
                    ledger,
                    scanner,
                    now,
                    run_id,
                    Skip::Stopped,
                    &schedule.subject,
                )
                .map(plain);
        }
        // A schedule only runs the version it was approved for.
        let current = records
            .iter()
            .find(|r| r.id == schedule.workflow_id)
            .map(|r| r.approved_hash.as_str());
        if current.is_some_and(|h| h != schedule.version_hash) {
            let run_id = format!("tick-{}-{now}", schedule.workflow_id);
            return self
                .starter
                .skip(
                    ledger,
                    scanner,
                    now,
                    run_id,
                    Skip::VersionChanged,
                    &schedule.workflow_id,
                )
                .map(plain);
        }
        let plan = RunPlan {
            version_hash: current.unwrap_or(&schedule.version_hash).to_string(),
            ..(gate.plan_for)(&schedule.workflow_id)
        };
        self.starter.tick_in_scope(
            ledger,
            scanner,
            records,
            &Tick {
                workflow_id: schedule.workflow_id.clone(),
                at: Some(now),
            },
            &schedule.subject,
            expected_suite_version,
            (&mut *gate.book, &plan),
        )
    }
}
