//! Downtime and repeated failures for schedules (T-WF-852, BP-13.1.2, F-WF-03, F-PL-04, BR-019).
//!
//! Two safe habits, both for any due-date reminder (rent, invoices, bills, subscriptions, posts):
//!
//! - **Missed windows.** If Reeve was offline on a reminder day, it never starts a backdated run
//!   by itself. [`Health::recover`] finds the days that were missed, writes one "skipped, missed"
//!   receipt for each, and raises at most one decision message per automation. When the due day is
//!   today or already gone, the reminder is stale and skipping is recommended. Silence means skip.
//! - **Three failures in a row.** A check that fails to record its receipt counts as a failure. The
//!   third one in a row stops that automation and raises one message: try again or keep it
//!   stopped. A success in between starts the count again. While stopped, every tick writes one
//!   "stopped" receipt and starts nothing.
//!
//! Library only: no clock, no network. Time is Unix seconds from the caller.

use crate::p2_defs::{check, Choice, OnSilence, P2Template, Undo};
use crate::run_start::{RunStarter, StartError};
use crate::schedule::{
    due_date, reminder_date, wib_day, Date, Registry, Schedule, QUIET_UNTIL_SECS,
};
use reeve_receipts::{Ledger, LifecycleEvent, PiiScanner, Store};
use std::collections::{BTreeMap, BTreeSet};

/// How many failed checks in a row stop an automation.
pub const MAX_FAILURES: u32 = 3;
/// The receipt reason for a reminder day that passed while Reeve was offline.
pub const MISSED_REASON: &str = "missed_window";

/// One reminder day that passed without a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissedWindow {
    pub workflow_id: String,
    /// The day the reminder should have gone out.
    pub reminder: Date,
    /// The due day it was for.
    pub due: Date,
    /// The due day is today or already gone, so a reminder now would be wrong or too late.
    pub stale: bool,
}

/// What recovery found and did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Recovery {
    /// Newly found windows, each with one receipt. Windows found by an earlier call are not here.
    pub missed: Vec<MissedWindow>,
    /// At most one decision message per automation.
    pub cards: Vec<P2Template>,
}

fn choice(label: &str, recommended: bool) -> Choice {
    Choice {
        label: label.to_string(),
        recommended,
    }
}

/// The decision message after downtime. Skipping is the safe default either way.
pub fn catch_up_template(subject: &str, count: usize, stale: bool) -> P2Template {
    let (question, choices, reason, risk) = if stale {
        (
            format!("Skip the missed {subject}?"),
            vec![choice("Skip them", true), choice("Send once now", false)],
            "The due day is here or gone, so a late reminder could confuse people.",
            "If you send now, people get a reminder that is late.",
        )
    } else {
        (
            format!("Send the missed {subject} now?"),
            vec![choice("Send once now", true), choice("Skip them", false)],
            "The due day is still ahead, so one reminder now is still useful.",
            "If you skip, people get no reminder for this due day.",
        )
    };
    P2Template {
        name: "missed_reminders".to_string(),
        question,
        choices,
        reason: reason.to_string(),
        impact: format!("{count} {subject} were not sent while Reeve was offline."),
        risk: risk.to_string(),
        cost: "free".to_string(),
        explain_first: "Reeve never sends old reminders on its own. It asks you once, and a silence means skip."
            .to_string(),
        on_silence: OnSilence::Skip,
        silence_after: "08:00 tomorrow".to_string(),
        undo: Undo::Minutes(60),
    }
}

/// The decision message after three failed checks in a row. Keeping it stopped is safe.
pub fn stopped_template(subject: &str) -> P2Template {
    P2Template {
        name: "stopped_after_failures".to_string(),
        question: format!("Try the {subject} again?"),
        choices: vec![choice("Keep stopped", true), choice("Try again", false)],
        reason: "It failed 3 times in a row, so Reeve stopped it to stay safe.".to_string(),
        impact: format!("No {subject} go out while it is stopped."),
        risk: "Trying again may fail the same way.".to_string(),
        cost: "free".to_string(),
        explain_first: format!(
            "Reeve could not record 3 checks in a row for {subject}, so it stopped on purpose."
        ),
        on_silence: OnSilence::Wait,
        silence_after: "08:00 tomorrow".to_string(),
        undo: Undo::Minutes(60),
    }
}

/// Every reminder day for `schedule` that fell after the last good tick and before today. A day
/// before 08:00 Jakarta time on the day of the last tick counts, because that tick never reached
/// the reminder. Today is left to the normal tick, so nothing is ever backdated.
fn windows(schedule: &Schedule, last_ok: u64, now: u64) -> Vec<MissedWindow> {
    let (last_day, last_secs) = wib_day(last_ok);
    let (today, _) = wib_day(now);
    let mut out = Vec::new();
    let (mut y, mut m) = (last_day.year, last_day.month);
    // A reminder reaches back at most 28 days, so the due month is this one or the next.
    loop {
        let due = due_date(y, m, schedule.due_day);
        let reminder = reminder_date(due, schedule.days_before_due);
        let after = reminder > last_day || (reminder == last_day && last_secs < QUIET_UNTIL_SECS);
        if after && reminder < today {
            out.push(MissedWindow {
                workflow_id: schedule.workflow_id.clone(),
                reminder,
                due,
                stale: due <= today,
            });
        }
        if (y, m) > (today.year, today.month) {
            break;
        }
        if m == 12 {
            (y, m) = (y + 1, 1);
        } else {
            m += 1;
        }
    }
    out.sort_by_key(|w| w.reminder);
    out.dedup_by_key(|w| w.reminder);
    out
}

/// Remembers failures and missed windows. One value per scheduler.
#[derive(Debug, Default)]
pub struct Health {
    failures: BTreeMap<String, u32>,
    stopped: BTreeSet<String>,
    noted: BTreeSet<String>,
    open_cards: BTreeSet<String>,
    outbox: Vec<P2Template>,
}

impl Health {
    pub fn new() -> Health {
        Health::default()
    }

    /// A check finished and started its run: the count of failures in a row starts again.
    pub fn success(&mut self, workflow_id: &str) {
        self.failures.remove(workflow_id);
    }

    /// A check failed. The third failure in a row stops the automation and queues one message.
    /// Failures after that are not counted again, so one problem raises one message.
    pub fn failure(&mut self, workflow_id: &str, subject: &str) {
        if self.stopped.contains(workflow_id) {
            return;
        }
        let n = self.failures.entry(workflow_id.to_string()).or_insert(0);
        *n += 1;
        if *n >= MAX_FAILURES {
            self.failures.remove(workflow_id);
            self.stopped.insert(workflow_id.to_string());
            if self.open_cards.insert(format!("stopped:{workflow_id}")) {
                self.outbox.push(stopped_template(subject));
            }
        }
    }

    pub fn is_stopped(&self, workflow_id: &str) -> bool {
        self.stopped.contains(workflow_id)
    }

    /// Failures in a row so far (0 once stopped).
    pub fn failures(&self, workflow_id: &str) -> u32 {
        self.failures.get(workflow_id).copied().unwrap_or(0)
    }

    /// Decision messages waiting to be shown. Reading them empties the list.
    pub fn take_cards(&mut self) -> Vec<P2Template> {
        std::mem::take(&mut self.outbox)
    }

    /// The owner chose "Try again": the automation may run again and the count starts at 0.
    /// "Keep stopped" changes nothing. Either way the message is closed.
    pub fn answer_stopped(&mut self, workflow_id: &str, try_again: bool) {
        if try_again {
            self.stopped.remove(workflow_id);
            self.failures.remove(workflow_id);
        }
        self.open_cards.remove(&format!("stopped:{workflow_id}"));
    }

    /// The owner answered the catch-up message. A later outage may raise a new one.
    pub fn answer_catch_up(&mut self, workflow_id: &str) {
        self.open_cards.remove(&format!("catchup:{workflow_id}"));
    }

    /// Decision messages that are still open.
    pub fn open_cards(&self) -> Vec<&str> {
        self.open_cards.iter().map(String::as_str).collect()
    }

    /// After downtime: find reminder days that passed since `last_ok` (the last time a tick
    /// finished well). Writes one skipped receipt per new missed day and raises at most one
    /// message per automation. Starts nothing. With no clock, or no earlier tick, nothing happens.
    pub fn recover<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        registry: &Registry,
        last_ok: Option<u64>,
        now: Option<u64>,
    ) -> Result<Recovery, StartError> {
        let now = now.ok_or(StartError::ClockUnavailable)?;
        let Some(last_ok) = last_ok.filter(|l| *l < now) else {
            return Ok(Recovery::default());
        };
        let mut recovery = Recovery::default();
        for schedule in registry.iter() {
            let mut fresh = Vec::new();
            for w in windows(schedule, last_ok, now) {
                let key = format!("{}|{}", w.workflow_id, w.reminder);
                if self.noted.contains(&key) {
                    continue;
                }
                RunStarter::receipt(
                    ledger,
                    scanner,
                    now,
                    format!("missed-{}-{}", w.workflow_id, w.reminder),
                    LifecycleEvent::ScheduleSkipped,
                    Some(MISSED_REASON),
                )?;
                self.noted.insert(key);
                fresh.push(w);
            }
            if fresh.is_empty() {
                continue;
            }
            // One stale day is enough to recommend skipping.
            let stale = fresh.iter().any(|w| w.stale);
            let card_key = format!("catchup:{}", schedule.workflow_id);
            if self.open_cards.insert(card_key) {
                let card = catch_up_template(&schedule.subject, fresh.len(), stale);
                debug_assert!(check(&card).is_empty(), "{:?}", check(&card));
                recovery.cards.push(card);
            }
            recovery.missed.extend(fresh);
        }
        Ok(recovery)
    }
}
