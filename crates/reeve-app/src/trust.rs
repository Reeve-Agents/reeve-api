//! Reeve earns trust (KEP-30, BR-001, BR-002; T-WF-958).
//!
//! An automation asks before each run. The receipts count its clean runs. An undo, a no, a STOP or a
//! complaint starts the count again.
//!
//! The count is read from the receipts ([`reeve_control::autonomy`]). The state only knows which
//! runs are still open: when it is lost, a run is missing in the count, never too many.

use crate::api::{Tongue, Trust, TrustLevel};
use crate::core::Core;
use crate::parts::Place;
use crate::plan::Plan;
use crate::plan_check::SUITE;
use crate::state::{Automation, No, OpenRun, Trusted};
use crate::words::pick;
use reeve_control::autonomy::{clean_runs, record_run, AutonomyError, Policy, RunOutcome};
use reeve_control::contact_stop::{word_in, Word};
use reeve_control::limits::ActionClass;
use reeve_control::outbox::ItemStatus;
use reeve_control::reply_routing::{
    route_text, BusinessMemory, OwnerReason, ReplyPolicy, ReplyStanding, Route,
};
use reeve_receipts::Entry;
use reeve_verify::Lang;
use std::collections::BTreeSet;

/// The only class an automation that sends to customers has.
const CLASS: ActionClass = ActionClass::OutboundMessage;
/// A run that is still open after this time is not counted.
const RUN_OPEN_SECS: u64 = 7 * 24 * 3_600;
/// Only what goes to customers can earn trust. A post is public, and what is for the owner has
/// nothing to ask.
fn earns(plan: &Plan) -> bool {
    plan.parts.place == Place::Chat && plan.class() == CLASS
}

fn needed() -> u32 {
    Policy::default()
        .thresholds
        .needed(CLASS)
        .unwrap_or(u32::MAX)
}

/// Words after which nothing goes out by itself any more: STOP, a complaint, money back, anger.
pub(crate) fn objects(text: &str) -> bool {
    if word_in(text) == Some(Word::Stop) {
        return true;
    }
    let route = route_text(
        &BusinessMemory::new(Vec::new()),
        ReplyPolicy::DEFAULT,
        &ReplyStanding::none(),
        text,
        false,
        Lang::English,
    );
    matches!(
        route,
        Route::ToOwner {
            reason: OwnerReason::Complaint | OwnerReason::Refund | OwnerReason::AngryTone,
            ..
        }
    )
}

impl Core {
    fn receipts_known(&self) -> &[Entry] {
        self.ledger.as_ref().map_or(&[][..], |l| l.store().known())
    }

    /// The running version of an automation that can earn trust.
    fn earning(a: &Automation) -> Option<(&str, Plan)> {
        let version = a.runs()?;
        let plan = version.plan()?;
        earns(&plan).then_some((version.hash.as_str(), plan))
    }

    fn clean(&self, hash: &str) -> u32 {
        clean_runs(self.receipts_known(), hash, CLASS)
    }

    // ---- one run ----

    /// Remembers one message of a run, so that the run can be counted when all of it is over.
    pub(crate) fn note_message(
        &mut self,
        automation: &str,
        run_id: &str,
        (to, amounts): (String, Vec<u64>),
        now: u64,
    ) {
        let all = &mut self.state.automations;
        let Some(a) = all.iter_mut().find(|a| a.id == automation) else {
            return;
        };
        if !a.trust.runs.iter().any(|r| r.id == run_id) {
            a.trust.runs.push(OpenRun {
                id: run_id.into(),
                at: now,
                ..OpenRun::default()
            });
        }
        if let Some(run) = a.trust.runs.iter_mut().find(|r| r.id == run_id) {
            run.to.insert(to, amounts);
        }
    }

    /// Counts the runs that are over. Looks only when there is
    /// a new receipt.
    pub(crate) fn settle_runs(&mut self, now: u64) -> Result<(), No> {
        if self.settled_at == self.receipts_known().len() {
            return Ok(());
        }
        for n in 0..self.state.automations.len() {
            let a = self.state.automations[n].clone();
            let Some((hash, plan)) = Core::earning(&a) else {
                self.state.automations[n].trust = Trusted::default();
                continue;
            };
            for run in &a.trust.runs {
                let Some(sent) = self.over_and_sent(run, now) else {
                    continue;
                };
                let clean = !run.spoiled && sent.len() == run.to.len() && !sent.is_empty();
                if clean {
                    self.record(&plan.id, hash, &run.id, RunOutcome::Clean, now)?;
                }
                let runs = &mut self.state.automations[n].trust.runs;
                runs.retain(|r| r.id != run.id);
            }
        }
        self.settled_at = self.receipts_known().len();
        Ok(())
    }

    /// The people who got their message, once nothing of this run waits any more.
    fn over_and_sent(&self, run: &OpenRun, now: u64) -> Option<BTreeSet<String>> {
        let too_long = now > run.at + RUN_OPEN_SECS;
        let asked = self.day.approvals.pending();
        if !too_long && asked.iter().any(|p| p.run_id == run.id) {
            return None;
        }
        let mut keys = BTreeSet::new();
        let mut sent = BTreeSet::new();
        for e in self.receipts_known() {
            let text = |k: &str| e.fields().get(k).and_then(|v| v.as_str());
            let Some(key) = text("operation_id") else {
                continue;
            };
            match text("event") {
                Some("outbox_staged") if text("run_id") == Some(run.id.as_str()) => {
                    keys.insert(key);
                }
                Some("message_sent" | "message_sent_by_owner") if keys.contains(key) => {
                    sent.extend(text("tenant").map(String::from));
                }
                _ => {}
            }
        }
        // One that is in the receipts but not in the outbox was lost before it left, and queued
        // again under another key.
        let unsure = self.open_unsure();
        let mine = self.day.outbox.items().iter();
        let waits = mine
            .filter(|i| keys.contains(i.key.as_str()))
            .any(|i| match i.status {
                ItemStatus::Staged | ItemStatus::Sending | ItemStatus::Failed => true,
                ItemStatus::Unknown => unsure.contains(&i.key),
                ItemStatus::Sent | ItemStatus::Undone => false,
            });
        (too_long || !waits).then_some(sent)
    }

    fn record(
        &mut self,
        automation: &str,
        hash: &str,
        run: &str,
        outcome: RunOutcome,
        now: u64,
    ) -> Result<(), No> {
        let ledger = self.ledger.as_mut().ok_or_else(No::stopped)?;
        let done = record_run(
            ledger,
            &self.scanner,
            Some(now),
            SUITE,
            automation,
            hash,
            run,
            CLASS,
            outcome,
        );
        match done {
            // A version that is not cleared any more earns nothing.
            Ok(_) | Err(AutonomyError::NotChecked | AutonomyError::NotApproved) => Ok(()),
            Err(_) => Err(No::stopped()),
        }
    }

    // ---- back to asking ----

    /// Something went wrong for these automations: the count starts again and they ask. Called
    /// before the step it is about, so a program that ends in between asks more, not less.
    pub(crate) fn setback(
        &mut self,
        automations: &[String],
        run: &str,
        outcome: RunOutcome,
        now: u64,
    ) -> Result<(), No> {
        for n in 0..self.state.automations.len() {
            let a = self.state.automations[n].clone();
            if !automations.contains(&a.id) {
                continue;
            }
            let Some((hash, _)) = Core::earning(&a) else {
                continue;
            };
            self.record(&a.id, hash, run, outcome, now)?;
            for run in &mut self.state.automations[n].trust.runs {
                run.spoiled = true;
            }
        }
        Ok(())
    }

    /// The automations that write to this person.
    pub(crate) fn automations_of(&self, alias: &str) -> Vec<String> {
        let all = self.state.automations.iter();
        all.filter(|a| Core::earning(a).is_some_and(|(_, p)| p.people().contains(alias)))
            .map(|a| a.id.clone())
            .collect()
    }

    /// The automation of a planned run, from its id. An answer to a customer is not one.
    pub(crate) fn automation_of_run(&self, run_id: &str) -> Vec<String> {
        let all = self.state.automations.iter();
        all.filter(|a| {
            let rest = run_id.strip_prefix(&format!("tick-{}-", a.id));
            rest.is_some_and(|at| at.bytes().all(|b| b.is_ascii_digit()))
        })
        .map(|a| a.id.clone())
        .collect()
    }

    // ---- showing it ----

    /// How much an automation asks, for the day. `None`: there is nothing to ask.
    pub(crate) fn trust_view(&self, a: &Automation, t: Tongue) -> Option<Trust> {
        let version = a.runs()?;
        let plan = version.plan()?;
        let needed = needed();
        let line = |level, clean, en: String, id: String| {
            Some(Trust {
                level,
                clean,
                needed,
                text: pick(t, &en, &id).to_string(),
                can_step_back: level == TrustLevel::ByItself,
            })
        };
        if plan.parts.place == Place::Inbox {
            return None;
        }
        if !earns(&plan) {
            let (en, id) = ("Always asks".into(), "Selalu bertanya".into());
            return line(TrustLevel::AlwaysAsks, 0, en, id);
        }
        let clean = self.clean(&version.hash);
        line(
            TrustLevel::Asks,
            clean,
            format!("{clean} of {needed} clean runs"),
            format!("{clean} dari {needed} kali jalan bersih"),
        )
    }
}
