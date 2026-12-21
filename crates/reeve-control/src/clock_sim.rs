//! A synthetic clock for the due-date scheduler (T-WF-807, BP-11.3.2.2, F-PL-03, F-WF-06).
//!
//! [`Simulation::run`] walks a made-up calendar one day at a time and ticks the real
//! [`Scheduler`] at fixed times of day, so a whole month of reminders can be checked in
//! milliseconds. Nothing here reads a clock, sends a message or touches a network: time is a
//! number the simulation hands to the scheduler, and every tenant is an invented pseudonym.
//!
//! What it checks, by running the same code a real tick runs:
//!
//! - a reminder starts only on the day that is `days_before_due` before the due date, and only
//!   once the Jakarta time is 08:00 or later (ticks before 08:00 start nothing);
//! - a tenant who has paid is skipped: payment is applied at 00:00 on the day it arrives, which
//!   removes that tenant's schedule from the [`Registry`] (the scheduler itself knows nothing
//!   about money; the caller decides when a tenant stops being reminded);
//! - nothing starts twice: every tick is repeated by a second scheduler that shares the lease
//!   (a restarted or second copy of the service), and each repeat must be ignored.
//!
//! The report lists every reminder with its date, time, run id and idempotency key
//! ([`SlotKey::lock_key`]), so a test can compare exact dates, counts and keys. The same steps
//! serve a rent reminder, an invoice, a bill, a subscription notice or a post.

use crate::global_pause::PasskeyRecord;
use crate::limits::Level;
use crate::role::Role;
use crate::run_start::{WorkflowRecord, WorkflowState};
use crate::schedule::{wib_day, Date, Lease, MemoryLease, Scheduler, ScopeGate, SlotOutcome};
use crate::workflow_scope::{ApprovedScope, RunPlan, ScopeBook, ScopeLimits};
use reeve_receipts::{Ledger, MemoryStore, PiiScanner};
use reeve_workflow::triggers::Trigger;
use std::collections::BTreeSet;
use std::sync::Arc;

const SECS_PER_DAY: i64 = 86_400;
const WIB_OFFSET_SECS: i64 = 7 * 3600;
/// The one step and channel every simulated reminder uses.
const SIM_STEP: &str = "send_reminder";
const SIM_CHANNEL: &str = "whatsapp";

/// One invented customer with one due day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tenant {
    /// A pseudonym such as "K03".
    pub name: String,
    pub due_day: u8,
    /// `None` means the default of 3 days.
    pub days_before_due: Option<u8>,
    /// The day the money arrives, applied at 00:00 Jakarta time on that day. `None` means this
    /// tenant does not pay during the simulated month.
    pub paid_on: Option<Date>,
}

impl Tenant {
    pub fn new(name: &str, due_day: u8) -> Tenant {
        Tenant {
            name: name.to_string(),
            due_day,
            days_before_due: None,
            paid_on: None,
        }
    }

    pub fn days_before(mut self, days: u8) -> Tenant {
        self.days_before_due = Some(days);
        self
    }

    pub fn paid_on(mut self, date: Date) -> Tenant {
        self.paid_on = Some(date);
        self
    }

    /// The automation id used for this tenant. Lower case, because an approved scope names its
    /// automation with a lower-case id (BR-031).
    pub fn workflow_id(&self) -> String {
        format!("rent-{}", self.name.to_lowercase())
    }
}

/// One reminder the scheduler started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fired {
    pub tenant: String,
    /// The Jakarta date the reminder started on.
    pub date: Date,
    /// Seconds since 00:00 Jakarta time when it started.
    pub secs_of_day: u32,
    /// The idempotency key of the slot.
    pub key: String,
    pub run_id: String,
}

/// What a simulated month did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// Every reminder that started, in time order.
    pub fired: Vec<Fired>,
    /// Payments applied, each removing that tenant's schedule: name and the day it was applied.
    pub payments_applied: Vec<(String, Date)>,
    /// Repeats the lease turned away.
    pub duplicates_ignored: usize,
    /// Ticks run before 08:00 Jakarta time.
    pub early_ticks: usize,
    /// Ticks run before 08:00 that started or ignored anything. Must be zero.
    pub early_ticks_with_effect: usize,
    /// Every tick run, early or not, across both schedulers.
    pub ticks: usize,
    /// Reminders the scheduler skipped (stopped or changed version). Must be zero here.
    pub skipped: usize,
}

/// A month on a made-up clock.
#[derive(Debug, Clone)]
pub struct Simulation {
    /// First simulated Jakarta date.
    pub first_day: Date,
    /// How many days to walk.
    pub days: u32,
    /// Times of day, as seconds since 00:00 Jakarta time, when every scheduler ticks.
    pub tick_times: Vec<u32>,
    pub tenants: Vec<Tenant>,
}

impl Simulation {
    /// Ticks at 00:00, 07:59, 08:00, 08:01, noon and 23:59 on each day.
    pub fn new(first_day: Date, days: u32, tenants: Vec<Tenant>) -> Simulation {
        Simulation {
            first_day,
            days,
            tick_times: vec![
                0,
                7 * 3600 + 59 * 60,
                8 * 3600,
                8 * 3600 + 60,
                12 * 3600,
                86_399,
            ],
            tenants,
        }
    }

    /// Run the whole month. `ledger`, `stored_version` and `approved_hash` are an approved,
    /// audited, frozen version (every tenant uses the same one). Returns an error text if a tick or
    /// a registration fails.
    pub fn run(
        &self,
        ledger: &mut Ledger<MemoryStore>,
        stored_version: &str,
        approved_hash: &str,
        expected_suite_version: &str,
    ) -> Result<Report, String> {
        let lease = MemoryLease::new();
        let mut primary = Scheduler::new(Arc::new(lease.clone()) as Arc<dyn Lease>);
        let mut replica = Scheduler::new(Arc::new(lease.clone()) as Arc<dyn Lease>);
        let mut records = Vec::new();
        for t in &self.tenants {
            for s in [&mut primary, &mut replica] {
                s.registry
                    .register(
                        ledger,
                        &t.workflow_id(),
                        approved_hash,
                        stored_version,
                        expected_suite_version,
                        t.due_day,
                        t.days_before_due,
                        "rent reminders",
                    )
                    .map_err(|e| e.owner_message().to_string())?;
            }
            records.push(WorkflowRecord {
                id: t.workflow_id(),
                state: WorkflowState::Active,
                trigger: Trigger::Schedule {
                    interval_minutes: 1440,
                    minute_wib: 480,
                },
                approved_hash: approved_hash.to_string(),
                stored_version: stored_version.to_string(),
            });
        }
        let scanner = PiiScanner::new(["Ani Contoh"]);
        // The owner approves one reminder per tenant before the month starts (BR-031). The
        // credential is an invented one: the simulation never talks to a real passkey.
        let day0 = days_from_civil(self.first_day);
        let first_midnight = (day0 * SECS_PER_DAY - WIB_OFFSET_SECS) as u64;
        let mut book = ScopeBook::new();
        for t in &self.tenants {
            let scope = ApprovedScope::new(
                &t.workflow_id(),
                "rent reminders",
                approved_hash,
                &[SIM_STEP],
                &[SIM_CHANNEL],
                &[t.name.to_lowercase().as_str()],
                ScopeLimits {
                    max_messages: 1,
                    max_amount: 0,
                    max_level: Level::DoAndReport,
                },
            );
            book.approve(
                ledger,
                &scanner,
                Some(first_midnight),
                Role::Owner,
                Some(PasskeyRecord {
                    credential_id: "cred-sim-1",
                }),
                scope,
            )
            .map_err(|e| format!("{e:?}"))?;
        }
        let plan_for = |workflow_id: &str| RunPlan {
            workflow_id: workflow_id.to_string(),
            version_hash: approved_hash.to_string(),
            steps: vec![SIM_STEP.to_string()],
            channels: vec![SIM_CHANNEL.to_string()],
            recipients: vec![workflow_id
                .strip_prefix("rent-")
                .unwrap_or(workflow_id)
                .to_string()],
            messages: 1,
            amount: 0,
            level: Level::DoAndReport,
        };
        let mut report = Report::default();
        let mut removed: BTreeSet<String> = BTreeSet::new();
        for i in 0..self.days as i64 {
            let midnight = ((day0 + i) * SECS_PER_DAY - WIB_OFFSET_SECS) as u64;
            let (today, _) = wib_day(midnight);
            // Payments arrive at 00:00, before any reminder time of that day.
            for t in &self.tenants {
                if t.paid_on.is_some_and(|d| d == today) && removed.insert(t.name.clone()) {
                    primary.registry.remove(&t.workflow_id());
                    replica.registry.remove(&t.workflow_id());
                    report.payments_applied.push((t.name.clone(), today));
                }
            }
            for &secs in &self.tick_times {
                let now = midnight + secs as u64;
                let early = secs < 8 * 3600;
                for sched in [&mut primary, &mut replica] {
                    report.ticks += 1;
                    if early {
                        report.early_ticks += 1;
                    }
                    let out = sched
                        .tick(
                            ledger,
                            &scanner,
                            &records,
                            Some(now),
                            expected_suite_version,
                            &mut ScopeGate {
                                book: &mut book,
                                plan_for: &plan_for,
                            },
                        )
                        .map_err(|e| e.owner_message().to_string())?;
                    if early && !out.is_empty() {
                        report.early_ticks_with_effect += 1;
                    }
                    for r in out {
                        match r.outcome {
                            SlotOutcome::Started { run_id } => {
                                let tenant = self
                                    .tenants
                                    .iter()
                                    .find(|t| t.workflow_id() == r.slot.workflow_id)
                                    .map_or_else(|| r.slot.workflow_id.clone(), |t| t.name.clone());
                                let (date, secs_of_day) = wib_day(now);
                                report.fired.push(Fired {
                                    tenant,
                                    date,
                                    secs_of_day,
                                    key: r.slot.lock_key(),
                                    run_id,
                                });
                            }
                            SlotOutcome::Duplicate => report.duplicates_ignored += 1,
                            SlotOutcome::Skipped(_) => report.skipped += 1,
                        }
                    }
                }
            }
        }
        reeve_receipts::verify(&ledger.store().stored).map_err(|e| format!("{e:?}"))?;
        Ok(report)
    }
}

/// Days since 1970-01-01 for a calendar date.
fn days_from_civil(d: Date) -> i64 {
    let (y, m) = (d.year, d.month as i64);
    let (yy, mm) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = yy.div_euclid(400);
    let yoe = yy - era * 400;
    let doy = (153 * mm + 2) / 5 + d.day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}
