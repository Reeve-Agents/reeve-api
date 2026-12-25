//! Reeve earns trust (KEP-30, BR-001, BR-002; T-WF-958 to T-WF-960, T-CN-955).
//!
//! An automation starts by asking before each run, and so does each kind of question. The receipts
//! count the clean ones. At 20 the owner gets one offer ([`crate::offer`]): let it do the usual ones
//! by itself. Anything unusual keeps asking, and an undo, a no, a STOP or a complaint brings all of it
//! back to asking, at once.
//!
//! The count and the level are read from the receipts ([`reeve_control::autonomy`]). What is in the
//! state only helps to know what is usual, and which runs are still open: when it is lost, Reeve
//! asks more, never less.

use crate::answers::Class;
use crate::core::Core;
use crate::parts::Place;
use crate::plan::{Both, Item, Plan};
use crate::plan_check::SUITE;
use crate::state::{Automation, No, OpenRun, Trusted, Unusual};
use reeve_control::autonomy::{
    clean_answers, clean_runs, level_now, record_answer, record_run, AutonomyError, Policy,
    RunOutcome,
};
use reeve_control::contact_stop::{word_in, Word};
use reeve_control::limits::{ActionClass, Level};
use reeve_control::outbox::{IdempotencyKey, ItemStatus, Origin, OutboxItem};
use reeve_control::reply_routing::{
    route_text, BusinessMemory, OwnerReason, ReplyPolicy, ReplyStanding, Route,
};
use reeve_control::workflow_scope::ApprovedScope;
use reeve_receipts::{sha256_hex, short_id, Entry};
use reeve_verify::Lang;
use std::collections::BTreeSet;

/// The only class of what is sent to customers.
pub(crate) const CLASS: ActionClass = ActionClass::OutboundMessage;
/// The highest level there is here: the usual ones go, the unusual ones ask.
pub(crate) const BY_ITSELF: Level = Level::AskIfUnusual;
/// A run that is still open after this time is not counted.
const RUN_OPEN_SECS: u64 = 7 * 24 * 3_600;
/// In what a message is about, when it was on its way by itself and is asked after all.
pub(crate) const ASK: &str = "-ask-";

/// Only what goes to customers can earn trust. A post is public, and what is for the owner has
/// nothing to ask.
pub(crate) fn earns(plan: &Plan) -> bool {
    // What goes by hand never goes by itself, however many runs were clean, and counts nowhere
    // else (T-CN-980).
    plan.parts.place == Place::Chat
        && plan.class() == CLASS
        && plan.channel() != crate::hand::BY_HAND
}

pub(crate) fn needed() -> u32 {
    let rule = Policy::default().thresholds.needed(CLASS);
    rule.unwrap_or(u32::MAX)
}

/// Who earns trust, each on its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Who {
    /// One automation, by its id.
    Automation(String),
    /// The answers to one kind of question.
    Answers(Class),
}

/// The version of it that runs now.
pub(crate) struct Earner {
    /// The name in the receipts and in the scope.
    pub id: String,
    pub hash: String,
    pub name: Both,
    /// What a yes to it covers, when it asks each time.
    pub scope: ApprovedScope,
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

impl Unusual {
    pub(crate) fn words(self) -> (&'static str, &'static str) {
        match self {
            Unusual::New => (
                "This version has not written to them before.",
                "Versi ini belum pernah menulis kepada mereka.",
            ),
            Unusual::Amount => (
                "The amount is not the one of last time.",
                "Jumlahnya tidak sama dengan yang terakhir.",
            ),
            Unusual::Open => (
                "Something about them still waits for you.",
                "Masih ada yang menunggu Anda tentang mereka.",
            ),
            Unusual::More => (
                "More messages than in any clean run before.",
                "Lebih banyak pesan daripada pengiriman bersih sebelumnya.",
            ),
            Unusual::NoPermission => (
                "No permission is written down for them yet.",
                "Belum ada persetujuan tercatat untuk mereka.",
            ),
            Unusual::Name => (
                "The name is not the one in the last message to them.",
                "Namanya tidak sama dengan yang ada di pesan terakhir kepada mereka.",
            ),
            Unusual::NewAddress => (
                "The first message to this number or email says who writes and how to stop.",
                "Pesan pertama ke nomor atau email ini menyebut siapa pengirim dan cara berhenti.",
            ),
        }
    }
}

impl Core {
    pub(crate) fn receipts_known(&self) -> &[Entry] {
        self.ledger.as_ref().map_or(&[][..], |l| l.store().known())
    }

    // ---- who earns it ----

    pub(crate) fn everyone_who_earns(&self) -> Vec<Who> {
        let automations = self.state.automations.iter();
        let automations = automations.map(|a| Who::Automation(a.id.clone()));
        automations
            .chain(Class::rising().map(Who::Answers))
            .collect()
    }

    /// `None`: it is not on, or it can earn nothing.
    pub(crate) fn earner(&self, who: &Who) -> Option<Earner> {
        match who {
            Who::Automation(id) => {
                let version = self.automation(id)?.runs()?;
                let plan = version.plan()?;
                earns(&plan).then(|| Earner {
                    id: id.clone(),
                    hash: version.hash.clone(),
                    scope: plan.scope(&version.hash),
                    name: plan.parts.name,
                })
            }
            Who::Answers(class) => self.answers_earner(*class),
        }
    }

    pub(crate) fn trust_of(&self, who: &Who) -> Option<&Trusted> {
        match who {
            Who::Automation(id) => self.automation(id).map(|a| &a.trust),
            Who::Answers(class) => self.state.answers.trust.get(class),
        }
    }

    pub(crate) fn trust_mut(&mut self, who: &Who) -> Option<&mut Trusted> {
        match who {
            Who::Automation(id) => {
                let mut all = self.state.automations.iter_mut();
                all.find(|a| a.id == *id).map(|a| &mut a.trust)
            }
            Who::Answers(class) => Some(self.state.answers.trust.entry(*class).or_default()),
        }
    }

    // ---- how much it may do ----

    /// What the receipts say and what the approved scope covers, whichever is less.
    pub(crate) fn level_of(&self, who: &Who) -> Level {
        let Some(earner) = self.earner(who) else {
            return Level::Ask;
        };
        let scope = self.book.scope_for(&earner.id);
        let Some(scope) = scope.filter(|s| s.version_hash == earner.hash) else {
            return Level::Ask;
        };
        level_now(self.receipts_known(), &earner.hash, CLASS)
            .min(scope.limits.max_level)
            .min(BY_ITSELF)
    }

    pub(crate) fn level(&self, a: &Automation) -> Level {
        self.level_of(&Who::Automation(a.id.clone()))
    }

    pub(crate) fn clean(&self, who: &Who, hash: &str) -> u32 {
        let known = self.receipts_known();
        match who {
            Who::Automation(_) => clean_runs(known, hash, CLASS),
            Who::Answers(_) => clean_answers(known, hash, CLASS),
        }
    }

    /// The owner said yes, and the program ended before the scope was written.
    pub(crate) fn half_a_yes(&self, hash: &str) -> bool {
        level_now(self.receipts_known(), hash, CLASS) > Level::Ask
    }

    /// Enough clean runs, or half a yes: ask (again).
    pub(crate) fn may_offer(&self, who: &Who) -> bool {
        self.earner(who).is_some_and(|e| {
            self.level_of(who) == Level::Ask
                && (self.half_a_yes(&e.hash) || self.clean(who, &e.hash) >= needed())
                // Nothing to offer when no answer of this kind could go.
                && !matches!(who, Who::Answers(class) if self.none_may_go(*class).is_some())
        })
    }

    // ---- one run ----

    /// Why this message is not like the ones before it. `None`: it is, and may go by itself.
    pub(crate) fn unusual(&self, plan: &Plan, item: &Item, many: usize) -> Option<Unusual> {
        let trust = self.automation(&plan.id).map(|a| &a.trust);
        let sent = trust.and_then(|t| t.sent.get(&item.to));
        let most = trust.map_or(0, |t| t.most);
        if self.person(&item.to).is_some_and(|p| p.agreed.is_none()) {
            return Some(Unusual::NoPermission);
        }
        if self.new_address(&item.to) {
            return Some(Unusual::NewAddress);
        }
        match sent {
            None => Some(Unusual::New),
            Some(amounts) if *amounts != item.amounts => Some(Unusual::Amount),
            // A name that is not the one that went out last time, or none kept (an older state).
            _ if self
                .name_hash(&item.to)
                .is_some_and(|now| trust.and_then(|t| t.names.get(&item.to)) != Some(&now)) =>
            {
                Some(Unusual::Name)
            }
            _ if self.something_open(&item.to) => Some(Unusual::Open),
            _ if many > most as usize => Some(Unusual::More),
            _ => None,
        }
    }

    /// A short hash of the name of a person, to compare names without keeping a second copy.
    pub(crate) fn name_hash(&self, alias: &str) -> Option<String> {
        let person = self.person(alias)?;
        Some(short_id(&sha256_hex(person.name.as_bytes()), 16))
    }

    /// Something this person wrote, or a message to them, still waits for the owner.
    pub(crate) fn something_open(&self, alias: &str) -> bool {
        self.may_have_stopped(alias)
            || !self.questions_about(&[alias.to_string()]).is_empty()
            || self.open_unsure().iter().any(|k| self.alias_of(k) == alias)
    }

    /// Remembers one message of a run, so that the run can be counted when all of it is over.
    pub(crate) fn note_message(
        &mut self,
        who: &Who,
        run_id: &str,
        (to, amounts): (String, Vec<u64>),
        unusual: Option<Unusual>,
        now: u64,
    ) {
        let name = self.name_hash(&to);
        let Some(trust) = self.trust_mut(who) else {
            return;
        };
        if !trust.runs.iter().any(|r| r.id == run_id) {
            trust.runs.push(OpenRun {
                id: run_id.into(),
                at: now,
                ..OpenRun::default()
            });
        }
        if let Some(run) = trust.runs.iter_mut().find(|r| r.id == run_id) {
            if let Some(why) = unusual {
                run.why.insert(to.clone(), why);
            }
            if let Some(name) = name {
                run.names.insert(to.clone(), name);
            }
            run.to.insert(to, amounts);
        }
    }

    /// Counts the runs that are over, and opens or takes away the offer. Looks only when there is
    /// a new receipt.
    pub(crate) fn settle_runs(&mut self, now: u64) -> Result<(), No> {
        if self.settled_at == self.receipts_known().len() {
            return Ok(());
        }
        for who in self.everyone_who_earns() {
            let Some(earner) = self.earner(&who) else {
                // Stopped, or never on. A kind of question with nobody to answer keeps what it has.
                if let (Who::Automation(_), Some(trust)) = (&who, self.trust_mut(&who)) {
                    *trust = Trusted::default();
                }
                continue;
            };
            let runs = self.trust_of(&who).map(|t| t.runs.clone());
            for run in runs.unwrap_or_default() {
                let Some(sent) = self.over_and_sent(&run, now) else {
                    continue;
                };
                let clean = !run.spoiled && sent.len() == run.to.len() && !sent.is_empty();
                if clean {
                    let (id, hash) = (&earner.id, &earner.hash);
                    self.record(&who, id, hash, &run.id, RunOutcome::Clean, now)?;
                }
                let Some(trust) = self.trust_mut(&who) else {
                    continue;
                };
                if clean {
                    trust.silent = false;
                    trust.most = trust.most.max(sent.len() as u32);
                }
                for alias in sent {
                    let amounts = run.to.get(&alias).cloned().unwrap_or_default();
                    if let Some(name) = run.names.get(&alias) {
                        trust.names.insert(alias.clone(), name.clone());
                    }
                    trust.sent.insert(alias, amounts);
                }
                trust.runs.retain(|r| r.id != run.id);
            }
            let silent = self.trust_of(&who).is_some_and(|t| t.silent);
            let offer = self.may_offer(&who) && !silent;
            if !offer && self.trust_of(&who).is_none() {
                continue;
            }
            if let Some(trust) = self.trust_mut(&who) {
                match offer {
                    true => _ = trust.offered.get_or_insert(now),
                    false => trust.offered = None,
                }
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
        who: &Who,
        id: &str,
        hash: &str,
        run: &str,
        outcome: RunOutcome,
        now: u64,
    ) -> Result<(), No> {
        if let Who::Answers(class) = who {
            if !self.answers_checked(*class, hash, now)? {
                return Ok(());
            }
        }
        let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
        let (scanner, at) = (&self.scanner, Some(now));
        let done = match who {
            Who::Automation(_) => {
                record_run(ledger, scanner, at, SUITE, id, hash, run, CLASS, outcome)
            }
            Who::Answers(_) => record_answer(ledger, scanner, at, SUITE, id, hash, run, outcome),
        };
        match done {
            // A version that is not cleared any more earns nothing.
            Ok(_) | Err(AutonomyError::NotChecked | AutonomyError::NotApproved) => Ok(()),
            Err(e) => Err(No::stopped_by(&e)),
        }
    }

    // ---- back to asking ----

    /// Something went wrong for these: the count starts again and they ask. Called before the step
    /// it is about, so a program that ends in between asks more, not less.
    pub(crate) fn setback(
        &mut self,
        whose: &[Who],
        run: &str,
        outcome: RunOutcome,
        now: u64,
    ) -> Result<(), No> {
        for who in whose {
            let alone = self.level_of(who) > Level::Ask;
            let (id, hash, name, scope) = match who {
                Who::Automation(_) => {
                    let Some(e) = self.earner(who) else {
                        continue;
                    };
                    (e.id, e.hash, e.name, Some(e.scope))
                }
                // Also while no automation is on, so that there is nobody to answer: a complaint
                // is not forgotten by the time there is again.
                Who::Answers(class) => {
                    let hash = class.version(self.language(), self.channel_now());
                    (class.workflow(), hash, class.name(), None)
                }
            };
            self.record(who, &id, &hash, run, outcome, now)?;
            if alone {
                self.tell(
                    now,
                    Both {
                        en: format!("{}: Reeve asks you each time again", name.en),
                        id: format!("{}: Reeve kembali bertanya setiap kali", name.id),
                    },
                );
            }
            // The scope of the first yes, which only covers asking. It was approved then.
            if let Some(scope) = scope {
                self.book.load(scope);
            }
            if let Some(trust) = self.trust_mut(who) {
                trust.offered = None;
                for run in &mut trust.runs {
                    run.spoiled = true;
                }
            }
        }
        Ok(())
    }

    /// Everything that earned trust, or was on the way to it, starts at zero and asks each time: when
    /// a copy of the business was put back, and when messages travel by another way. What was on its
    /// way without a question becomes one.
    pub(crate) fn everything_asks_again(&mut self, now: u64) -> Result<(), No> {
        let mut all = self.everyone_who_earns();
        all.retain(|who| {
            let open = self.trust_of(who).is_some_and(|t| !t.runs.is_empty());
            let hash = match who {
                Who::Automation(_) => self.earner(who).map(|e| e.hash),
                // Also while no automation is on, and so nobody to answer.
                Who::Answers(class) => Some(class.version(self.language(), self.channel_now())),
            };
            hash.is_some_and(|h| open || self.half_a_yes(&h) || self.clean(who, &h) > 0)
        });
        let run = format!("ask-again-{now}");
        self.setback(&all, &run, RunOutcome::AskAgain, now)?;
        self.back_to_asking(now).map(|_| ())
    }

    /// Whatever writes to this person: the automations they are in, and the kinds of question they
    /// got an answer to.
    pub(crate) fn who_writes_to(&self, alias: &str) -> Vec<Who> {
        let to = |t: &Trusted| {
            t.sent.contains_key(alias) || t.runs.iter().any(|r| r.to.contains_key(alias))
        };
        let mut all = self.everyone_who_earns();
        all.retain(|who| match who {
            Who::Automation(id) => {
                let plan = self.automation(id).and_then(|a| a.runs()?.plan());
                plan.is_some_and(|p| earns(&p) && p.people().contains(alias))
            }
            Who::Answers(_) => self.trust_of(who).is_some_and(to),
        });
        all
    }

    /// Whose run this is. The owner's own words to a customer are nobody's.
    pub(crate) fn who_ran(&self, run_id: &str) -> Vec<Who> {
        let mut all = self.everyone_who_earns();
        all.retain(|who| match who {
            Who::Automation(id) => {
                let rest = run_id.strip_prefix(&format!("tick-{id}-"));
                rest.is_some_and(|at| at.bytes().all(|b| b.is_ascii_digit()))
            }
            Who::Answers(_) => {
                let mine = |t: &Trusted| t.runs.iter().any(|r| r.id == run_id);
                self.trust_of(who).is_some_and(mine)
            }
        });
        all
    }

    /// What was on its way without a question, from something that has to ask again, becomes a
    /// question. Runs before anything leaves. Returns how many.
    pub(crate) fn back_to_asking(&mut self, now: u64) -> Result<usize, No> {
        let waiting: Vec<OutboxItem> = self
            .day
            .outbox
            .items()
            .iter()
            // Also what could not be written to the chat and waits for another try.
            .filter(|i| matches!(i.status, ItemStatus::Staged | ItemStatus::Failed))
            .filter(|i| matches!(i.origin, Origin::Auto(_)))
            .filter(|i| {
                let who = Who::of_workflow(&i.parts.workflow_id);
                // One that is stopped or changed is ended where every message is looked at.
                let same = self.earner(&who).map(|e| e.hash) == Some(i.parts.version_hash.clone());
                same && self.level_of(&who) == Level::Ask
            })
            .cloned()
            .collect();
        for item in &waiting {
            self.ask_again(item, ASK, "ask_again", now)?;
        }
        Ok(waiting.len())
    }

    /// The name of what sent this without a question.
    pub(crate) fn sent_by_itself(&self, key: &IdempotencyKey) -> Option<Both> {
        let item = self.day.outbox.get(key)?;
        if !matches!(item.origin, Origin::Auto(_)) {
            return None;
        }
        let who = Who::of_workflow(&item.parts.workflow_id);
        let name = self.earner(&who).map(|e| e.name);
        Some(name.unwrap_or_else(|| Both::new("by itself", "sendiri")))
    }

    /// Why each message of a run is a question, when the usual ones went by themselves.
    pub(crate) fn why_unusual(&self, run_id: &str, alias: &str) -> Option<Unusual> {
        let mut runs = self.state.automations.iter().flat_map(|a| &a.trust.runs);
        let run = runs.find(|r| r.id == run_id)?;
        run.why.get(alias).copied()
    }
}

impl Who {
    pub(crate) fn of_workflow(id: &str) -> Who {
        match Class::of_workflow(id) {
            Some(class) => Who::Answers(class),
            None => Who::Automation(id.into()),
        }
    }
}
