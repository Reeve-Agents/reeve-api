//! Reeve earns trust (KEP-30, BR-001, BR-002; T-WF-958 to T-WF-960).
//!
//! An automation starts by asking before each run. The receipts count its clean runs. At 20 the
//! owner gets one offer: let it send the usual ones by itself. Anything unusual keeps asking, and
//! an undo, a no, a STOP or a complaint brings all of it back to asking, at once.
//!
//! The count and the level are read from the receipts ([`reeve_control::autonomy`]). What is in the
//! state only helps to know what is usual, and which runs are still open: when it is lost, Reeve
//! asks more, never less.

use crate::api::{Decide, Decision, DecisionKind, Fact, Tongue, Trust, TrustLevel};
use crate::core::Core;
use crate::decide::{choices, NOBODY, NO_CODE};
use crate::parts::Place;
use crate::plan::{Both, Item, Plan};
use crate::plan_check::SUITE;
use crate::state::{Automation, Closed, No, OpenRun, Trusted, Unusual};
use crate::words::{both, lang, moment, pick};
use reeve_control::autonomy::{
    clean_runs, keep_asking, level_now, promote, record_run, AutonomyError, Policy, RunOutcome,
};
use reeve_control::contact_stop::{word_in, Word};
use reeve_control::global_pause::PasskeyRecord;
use reeve_control::limits::{ActionClass, Level};
use reeve_control::outbox::{IdempotencyKey, ItemStatus, Origin, OutboxItem};
use reeve_control::reply_routing::{
    route_text, BusinessMemory, OwnerReason, ReplyPolicy, ReplyStanding, Route,
};
use reeve_control::role::Role;
use reeve_receipts::Entry;
use reeve_verify::Lang;
use std::collections::BTreeSet;

/// The only class an automation that sends to customers has.
const CLASS: ActionClass = ActionClass::OutboundMessage;
/// The highest level there is here: the usual ones go, the unusual ones ask.
const BY_ITSELF: Level = Level::AskIfUnusual;
/// An offer waits this long. No answer keeps the asking.
pub(crate) const OFFER_SECS: u64 = 7 * 24 * 3_600;
/// A run that is still open after this time is not counted.
const RUN_OPEN_SECS: u64 = 7 * 24 * 3_600;
/// In what a message is about, when it was on its way by itself and is asked after all.
pub(crate) const ASK: &str = "-ask-";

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

fn offer_id(a: &Automation, at: u64) -> String {
    format!("trust-{}-{at}", a.id)
}

fn offer_question(name: &Both, needed: u32) -> Both {
    Both {
        en: format!(
            "{} ran cleanly {needed} times. May it send the usual ones without asking?",
            name.en
        ),
        id: format!(
            "{} sudah {needed} kali jalan bersih. Boleh mengirim yang biasa tanpa bertanya?",
            name.id
        ),
    }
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
        }
    }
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

    /// How much it may do now: what the receipts say and what the approved scope covers, whichever
    /// is less.
    pub(crate) fn level(&self, a: &Automation) -> Level {
        let Some((hash, _)) = Core::earning(a) else {
            return Level::Ask;
        };
        let scope = self.book.scope_for(&a.id);
        let Some(scope) = scope.filter(|s| s.version_hash == hash) else {
            return Level::Ask;
        };
        level_now(self.receipts_known(), hash, CLASS)
            .min(scope.limits.max_level)
            .min(BY_ITSELF)
    }

    fn clean(&self, hash: &str) -> u32 {
        clean_runs(self.receipts_known(), hash, CLASS)
    }

    /// Enough clean runs, or a yes whose second half was not written: ask (again).
    fn may_offer(&self, a: &Automation) -> bool {
        let Some((hash, _)) = Core::earning(a) else {
            return false;
        };
        let half = level_now(self.receipts_known(), hash, CLASS) > Level::Ask;
        self.level(a) == Level::Ask && (half || self.clean(hash) >= needed())
    }

    // ---- one run ----

    /// Why this message is not like the ones before it. `None`: it is, and may go by itself.
    pub(crate) fn unusual(&self, plan: &Plan, item: &Item, many: usize) -> Option<Unusual> {
        let trust = self.automation(&plan.id).map(|a| &a.trust);
        let sent = trust.and_then(|t| t.sent.get(&item.to));
        let most = trust.map_or(0, |t| t.most);
        match sent {
            None => Some(Unusual::New),
            Some(amounts) if *amounts != item.amounts => Some(Unusual::Amount),
            _ if self.something_open(&item.to) => Some(Unusual::Open),
            _ if many > most as usize => Some(Unusual::More),
            _ => None,
        }
    }

    /// Something this person wrote, or a message to them, still waits for the owner.
    fn something_open(&self, alias: &str) -> bool {
        self.may_have_stopped(alias)
            || !self.questions_about(&[alias.to_string()]).is_empty()
            || self.open_unsure().iter().any(|k| self.alias_of(k) == alias)
    }

    /// Remembers one message of a run, so that the run can be counted when all of it is over.
    pub(crate) fn note_message(
        &mut self,
        automation: &str,
        run_id: &str,
        (to, amounts): (String, Vec<u64>),
        unusual: Option<Unusual>,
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
            if let Some(why) = unusual {
                run.why.insert(to.clone(), why);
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
                let trust = &mut self.state.automations[n].trust;
                if clean {
                    trust.most = trust.most.max(sent.len() as u32);
                }
                for alias in sent {
                    let amounts = run.to.get(&alias).cloned().unwrap_or_default();
                    trust.sent.insert(alias, amounts);
                }
                trust.runs.retain(|r| r.id != run.id);
            }
            let offer = self.may_offer(&self.state.automations[n]);
            let offered = &mut self.state.automations[n].trust.offered;
            match offer {
                true => _ = offered.get_or_insert(now),
                false => *offered = None,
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
            let Some((hash, plan)) = Core::earning(&a) else {
                continue;
            };
            self.record(&a.id, hash, run, outcome, now)?;
            // The scope of the first yes, which only covers asking. It was approved then.
            self.book.load(plan.scope(hash));
            let trust = &mut self.state.automations[n].trust;
            trust.offered = None;
            for run in &mut trust.runs {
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

    /// What was on its way without a question, from an automation that has to ask again, becomes a
    /// question. Runs before anything leaves.
    pub(crate) fn back_to_asking(&mut self, now: u64) -> Result<(), No> {
        let waiting: Vec<OutboxItem> = self
            .day
            .outbox
            .items()
            .iter()
            .filter(|i| i.status == ItemStatus::Staged && matches!(i.origin, Origin::Auto(_)))
            .filter(|i| {
                let a = self.automation(&i.parts.workflow_id);
                // One that is stopped or changed is ended where every message is looked at.
                a.is_some_and(|a| {
                    a.runs().is_some_and(|v| v.hash == i.parts.version_hash)
                        && self.level(a) == Level::Ask
                })
            })
            .cloned()
            .collect();
        for item in waiting {
            self.ask_again(&item, ASK, "ask_again", now)?;
        }
        Ok(())
    }

    /// The owner's one press. No code: asking more is always allowed.
    pub(crate) fn ask_from_now_on(&mut self, n: usize, now: u64) -> Result<Both, No> {
        let a = &self.state.automations[n];
        if self.level(a) == Level::Ask {
            return Err(No::changed([
                "This automation already asks you each time.",
                "Otomatisasi ini memang selalu bertanya dulu.",
            ]));
        }
        let (id, name) = (a.id.clone(), a.runs().and_then(|v| v.plan()));
        let name = name.map_or_else(|| Both::new(&id, &id), |p| p.parts.name);
        self.setback(
            std::slice::from_ref(&id),
            &format!("ask-again-{now}"),
            RunOutcome::Override,
            now,
        )?;
        self.back_to_asking(now)?;
        self.tell(
            now,
            Both {
                en: format!("{} asks you before each run again", name.en),
                id: format!("{} kembali bertanya sebelum setiap pengiriman", name.id),
            },
        );
        Ok(Both::new(
            "It asks you before each run again. What was on its way waits in your decision inbox.",
            "Sekarang bertanya lagi sebelum setiap pengiriman. Yang sedang menunggu ada di kotak keputusan Anda.",
        ))
    }

    // ---- the offer ----

    /// The automations with an open offer: where they are in the list, and the id of the card.
    pub(crate) fn open_offers(&self) -> Vec<(usize, String)> {
        let all = self.state.automations.iter().enumerate();
        all.filter(|(_, a)| Core::earning(a).is_some())
            .filter_map(|(n, a)| Some((n, offer_id(a, a.trust.offered?))))
            .collect()
    }

    pub(crate) fn offer_deadlines(&self) -> Vec<u64> {
        let open = self.open_offers().into_iter();
        open.filter_map(|(n, _)| self.state.automations[n].trust.offered)
            .map(|at| at + OFFER_SECS)
            .collect()
    }

    pub(crate) fn close_late_offers(&mut self, now: u64) -> Result<(), No> {
        for (n, _) in self.open_offers() {
            let at = self.state.automations[n].trust.offered.unwrap_or(now);
            if now >= at + OFFER_SECS {
                let answer = Both::new("No answer in a week", "Tidak dijawab dalam seminggu");
                self.refuse_offer(n, NOBODY, answer, now)?;
            }
        }
        Ok(())
    }

    fn close_offer(&mut self, n: usize, answer: Both, now: u64) {
        let a = &self.state.automations[n];
        let name = a.runs().and_then(|v| v.plan()).map(|p| p.parts.name);
        let closed = Closed {
            id: offer_id(a, a.trust.offered.unwrap_or(now)),
            kind: DecisionKind::MoreTrust,
            question: offer_question(&name.unwrap_or_else(|| Both::new("It", "Ini")), needed()),
            answer,
            at: now,
            receipt: self.last_receipt(),
        };
        self.close(closed);
        self.state.automations[n].trust.offered = None;
    }

    fn refuse_offer(&mut self, n: usize, by: &str, answer: Both, now: u64) -> Result<(), No> {
        let a = self.state.automations[n].clone();
        let (hash, _) = Core::earning(&a).ok_or_else(No::not_here)?;
        let ledger = self.ledger.as_mut().ok_or_else(No::stopped)?;
        keep_asking(ledger, &self.scanner, Some(now), by, hash, CLASS)
            .map_err(|_| No::stopped())?;
        self.close_offer(n, answer, now);
        Ok(())
    }

    pub(crate) fn answer_offer(&mut self, n: usize, said: &Decide, now: u64) -> Result<Both, No> {
        match said.answer.as_str() {
            "approve" => self.trust_more(n, said.owner_code.as_deref(), now),
            "keep_asking" => {
                let label = Both::new("Keep asking me", "Tetap tanya saya");
                self.refuse_offer(n, NO_CODE, label, now)?;
                Ok(Both::new(
                    "It keeps asking you. The count starts again.",
                    "Tetap bertanya kepada Anda. Hitungannya mulai lagi.",
                ))
            }
            _ => Err(No::not_accepted([
                "That is not one of the answers.",
                "Itu bukan salah satu jawabannya.",
            ])),
        }
    }

    fn trust_more(&mut self, n: usize, code: Option<&str>, now: u64) -> Result<Both, No> {
        let a = self.state.automations[n].clone();
        let (hash, plan) = Core::earning(&a).ok_or_else(No::not_here)?;
        if !self.may_offer(&a) {
            return Err(No::changed([
                "Something changed since this offer, so it is not open any more.",
                "Ada yang berubah sejak tawaran ini, jadi tidak terbuka lagi.",
            ]));
        }
        let owner = self.check_code(code)?;
        let passkey = || {
            Some(PasskeyRecord {
                credential_id: owner.credential_id(),
            })
        };
        let half = level_now(self.receipts_known(), hash, CLASS) > Level::Ask;
        let ledger = self.ledger.as_mut().ok_or_else(No::stopped)?;
        if !half {
            // Counts once more from the receipts, whatever the card said.
            promote(
                ledger,
                &self.scanner,
                Some(now),
                Role::Owner,
                passkey(),
                SUITE,
                hash,
                CLASS,
                Level::Ask,
                &Policy::default(),
            )
            .map_err(|_| No::stopped())?;
        }
        // The scope second: a program that ends in between still asks.
        let mut scope = plan.scope(hash);
        scope.limits.max_level = BY_ITSELF;
        self.book
            .approve(
                ledger,
                &self.scanner,
                Some(now),
                Role::Owner,
                passkey(),
                scope,
            )
            .map_err(|_| No::stopped())?;
        self.close_offer(n, Both::new("Yes, the usual ones", "Ya, yang biasa"), now);
        let name = plan.parts.name.clone();
        self.tell(
            now,
            Both {
                en: format!("{} may send the usual ones by itself", name.en),
                id: format!("{} boleh mengirim yang biasa sendiri", name.id),
            },
        );
        let next = self.next_run(&plan, now);
        Ok(both(|t| {
            let say = pick(
                t,
                "The usual ones go out by themselves from now on, ten minutes after you can see them.",
                "Mulai sekarang yang biasa terkirim sendiri, sepuluh menit setelah terlihat oleh Anda.",
            );
            match next {
                Some(at) => format!(
                    "{say} {} {}.",
                    pick(t, "Next:", "Berikutnya:"),
                    moment(at, t).text
                ),
                None => say.into(),
            }
        }))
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
        if self.level(a) > Level::Ask {
            return line(
                TrustLevel::ByItself,
                clean,
                "Runs by itself, unusual ones still ask".into(),
                "Jalan sendiri, yang tidak biasa tetap bertanya".into(),
            );
        }
        line(
            TrustLevel::Asks,
            clean,
            format!("{clean} of {needed} clean runs"),
            format!("{clean} dari {needed} kali jalan bersih"),
        )
    }

    pub(crate) fn offer_card(&self, n: usize, t: Tongue) -> Option<Decision> {
        let a = self.state.automations.get(n)?;
        let at = a.trust.offered?;
        let name = a.runs()?.plan()?.parts.name;
        let fact = |label: (&str, &str), text: (&str, &str)| Fact {
            label: pick(t, label.0, label.1).into(),
            text: pick(t, text.0, text.1).into(),
        };
        let say = |en: &str, id: &str| pick(t, en, id).to_string();
        // Keep asking is what silence gives, so it never looks like the only safe button; the
        // recommended one is first, as on every card.
        let options = choices(
            t,
            &[
                ("approve", "Yes, the usual ones", "Ya, yang biasa"),
                ("keep_asking", "Keep asking me", "Tetap tanya saya"),
            ],
        );
        Some(Decision {
            id: offer_id(a, at),
            kind: DecisionKind::MoreTrust,
            question: offer_question(&name, needed()).get(lang(t)).into(),
            about: vec![
                fact(
                    ("What changes", "Yang berubah"),
                    (
                        "The usual messages go out by themselves, ten minutes after you can see them on your day.",
                        "Pesan yang biasa terkirim sendiri, sepuluh menit setelah terlihat di hari Anda.",
                    ),
                ),
                fact(
                    ("What stays", "Yang tetap"),
                    (
                        "Only these people, this text and this time. A new person, another amount, or somebody who wrote something still asks you.",
                        "Hanya orang, teks, dan jam ini. Orang baru, jumlah yang berbeda, atau orang yang baru menulis tetap ditanyakan.",
                    ),
                ),
                fact(
                    ("Taking it back", "Membatalkan"),
                    (
                        "One press on your day, no code. Reeve goes back to asking by itself when you take a message back or say no, or when a customer complains or stops.",
                        "Satu tombol di hari Anda, tanpa kode. Reeve kembali bertanya sendiri saat Anda membatalkan atau menolak pesan, atau saat pelanggan mengeluh atau berhenti.",
                    ),
                ),
            ],
            messages: Vec::new(),
            customer: None,
            reason: both(|t| {
                pick(
                    t,
                    "You said yes to every message of the last {n} runs, and nobody complained.",
                    "Anda menyetujui semua pesan dari {n} kali jalan terakhir, dan tidak ada yang mengeluh.",
                )
                .replace("{n}", &needed().to_string())
            })
            .get(lang(t))
            .into(),
            impact: say(
                "You are asked less. Every message is still on your day and has a receipt.",
                "Anda lebih jarang ditanya. Setiap pesan tetap ada di hari Anda dan punya catatan.",
            ),
            risk: say(
                "If a payment is not marked, a reminder goes out that is not needed, unless you take it back in time.",
                "Jika pembayaran belum ditandai, pengingat yang tidak perlu bisa terkirim, kecuali Anda membatalkannya tepat waktu.",
            ),
            cost: "Rp0".into(),
            explain: say(
                "Reeve counts the runs from its receipts. A changed automation, an undo, a no or a stop starts the count again.",
                "Reeve menghitung dari catatannya. Otomatisasi yang diubah, pembatalan, penolakan, atau permintaan berhenti memulai hitungan dari awal.",
            ),
            options,
            needs_code: true,
            can_write: false,
            deadline: moment(at + OFFER_SECS, t),
            if_silent: say("It keeps asking you.", "Reeve tetap bertanya."),
            undo: say(
                "You can take it back at any time.",
                "Anda bisa membatalkannya kapan saja.",
            ),
        })
    }

    /// The name of the automation that sent this without a question.
    pub(crate) fn sent_by_itself(&self, key: &IdempotencyKey) -> Option<Both> {
        let item = self.day.outbox.get(key)?;
        if !matches!(item.origin, Origin::Auto(_)) {
            return None;
        }
        let a = self.automation(&item.parts.workflow_id);
        let plan = a.and_then(|a| a.runs()?.plan());
        Some(plan.map_or_else(|| Both::new("by itself", "sendiri"), |p| p.parts.name))
    }

    /// Why each message of a run is a question, when the usual ones went by themselves.
    pub(crate) fn why_unusual(&self, run_id: &str, alias: &str) -> Option<Unusual> {
        let mut runs = self.state.automations.iter().flat_map(|a| &a.trust.runs);
        let run = runs.find(|r| r.id == run_id)?;
        run.why.get(alias).copied()
    }
}
