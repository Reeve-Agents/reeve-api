//! A changed reminder keeps its due date (T-WF-953). The owner notices a wrong text or time on the
//! very day it goes out, so this is the case that has to work best.
//!
//! When a version takes the place of another with the owner's yes, what the old one had not
//! finished is not lost and not repeated:
//!
//! - A card that was open, or a message in its ten minutes, is taken back with its own receipt
//!   ("replaced"), which is not the owner's "no". The new version owes those people that due date
//!   ([`Owed`]) and asks for it with its own card and the new text, at its time of day today or at
//!   once when that time is past, also when its own day for that due date is already behind us
//!   (five days before instead of three).
//! - A message that was taken back inside its ten minutes has a spent key, so the new card is
//!   asked under another ([`Core::about_for`]). A card has not: it is asked again under its own.
//! - Whoever already got the message, or was left out or refused by hand, is not asked again: their
//!   key is still taken. That is the one rule ("one text about one thing, for good"), and nothing
//!   here changes it.
//! - Nothing is promised that will not happen: the approval names only a run that has something
//!   to ask ([`Core::next_run`]), and says what happens today in one line ([`Core::today_lines`]).

use crate::api::{Fact, Tongue};
use crate::core::Core;
use crate::plan::{Item, Plan, World};
use crate::state::{No, Owed, Version, Waiting};
use crate::words::{pick, start_of};
use reeve_control::outbox::{IdempotencyKey, ItemStatus, KeyParts};
use reeve_control::schedule::wib_day;
use std::collections::{BTreeMap, BTreeSet};

const DAY: u64 = 86_400;

/// What a message is about, without any ending: `due-2027-02-01`, `day-2027-01-29`. Whatever else
/// it is about keeps its own words, without the ending of a replaced message.
pub(crate) fn base_of(about: &str) -> String {
    if (about.starts_with("due-") || about.starts_with("day-")) && about.len() >= 14 {
        if let Some(base) = about.get(..14) {
            return base.to_string();
        }
    }
    match about.rfind("-v") {
        Some(i)
            if about[i + 2..].len() >= 8
                && about[i + 2..i + 10].chars().all(|c| c.is_ascii_hexdigit()) =>
        {
            about[..i].to_string()
        }
        _ => about.to_string(),
    }
}

impl Core {
    /// What the version being replaced had not finished: the cards that are open and the messages
    /// that are not sent, for these automations, other than the version that takes over. The
    /// second list is the messages whose key is spent.
    pub(crate) fn unfinished(&self, ids: &[String], not_version: &str) -> (Vec<Owed>, Vec<Owed>) {
        let ours = |p: &KeyParts| ids.contains(&p.workflow_id) && p.version_hash != not_version;
        let owed = |p: &KeyParts, about: &Option<String>| -> Option<Owed> {
            let about = about.as_deref()?;
            Some(Owed {
                alias: p.tenant_alias.clone(),
                about: base_of(about),
            })
        };
        let mut cards: Vec<Owed> = Vec::new();
        for p in self.day.approvals.pending() {
            if ours(&p.parts) {
                cards.extend(owed(&p.parts, &p.order_ref));
            }
        }
        let mut spent: Vec<Owed> = Vec::new();
        for i in self.day.outbox.items() {
            if i.status == ItemStatus::Staged && ours(&i.parts) {
                spent.extend(owed(&i.parts, &i.order_ref));
            }
        }
        (cards, spent)
    }

    /// With the yes: what the replaced versions had not finished becomes the new one's to do.
    pub(crate) fn owe(&mut self, own: &str, ids: &[String], not_version: &str) {
        let (cards, spent) = self.unfinished(ids, not_version);
        let Some(a) = self.state.automations.iter_mut().find(|a| a.id == own) else {
            return;
        };
        for o in cards.iter().chain(&spent) {
            if !a.owed.contains(o) {
                a.owed.push(o.clone());
            }
        }
        for o in spent {
            if !a.fresh.contains(&o) {
                a.fresh.push(o);
            }
        }
    }

    /// What this version asks under, for this person and this message. A message that was taken
    /// back in its ten minutes is asked under an ending of its own version. Whatever is asked
    /// here is no longer owed.
    pub(crate) fn about_for(
        &mut self,
        plan: &Plan,
        version: &Version,
        alias: &str,
        about: &str,
    ) -> String {
        let base = base_of(about);
        let Some(a) = self.state.automations.iter_mut().find(|a| a.id == plan.id) else {
            return about.to_string();
        };
        let same = |o: &Owed| o.alias == alias && o.about == base;
        a.owed.retain(|o| !same(o));
        match a.fresh.iter().position(same) {
            Some(i) => {
                a.fresh.remove(i);
                let first = format!("{about}-v{}", &version.hash[..8.min(version.hash.len())]);
                // The same version can come back on the same day, for example by the channel it had
                // before. Then this ending is spent too.
                let endings = (2..100).map(|n| format!("{first}-{n}"));
                let mut all = std::iter::once(first.clone()).chain(endings);
                all.find(|about| !self.ended_by_business(plan, version, alias, about))
                    .unwrap_or(first)
            }
            None => about.to_string(),
        }
    }

    /// This message was asked before, and ended because something in the business changed.
    fn ended_by_business(&self, plan: &Plan, version: &Version, alias: &str, about: &str) -> bool {
        let parts = KeyParts {
            workflow_id: plan.id.clone(),
            version_hash: version.hash.clone(),
            tenant_alias: alias.into(),
            action_class: plan.class(),
            // No part of this key, but it has to look like a day.
            due_slot: wib_day(self.now().unwrap_or_default()).0.to_string(),
        };
        let Ok(key) = IdempotencyKey::derive_for_order(&parts, about) else {
            return false;
        };
        let taken_back = |e: &reeve_receipts::Entry| {
            let text = |k: &str| e.fields().get(k).and_then(|v| v.as_str());
            text("event") == Some("outbox_undone") && text("operation_id") == Some(key.as_str())
        };
        self.business_closed(&key) || self.receipts_known().iter().any(taken_back)
    }

    /// The run of the day for this plan, as the lists say it today.
    pub(crate) fn run_of_day(&self, plan: &Plan, day: reeve_control::schedule::Date) -> Vec<Item> {
        let nothing = BTreeSet::new();
        let world = World {
            people: &self.state.people,
            stock: &self.state.lists.stock,
            pay: &self.state.lists.pay,
            told: self.automation(&plan.id).map_or(&nothing, |a| &a.told),
        };
        plan.run_on(day, &world)
    }

    /// Where this plan would make this message: the day of its run, which may be behind us, and
    /// the message itself.
    fn find_owed(&self, plan: &Plan, o: &Owed, now: u64) -> Option<(u64, Item)> {
        let today = start_of(wib_day(now).0);
        (0..=28).find_map(|back| {
            let day = today - back * DAY;
            let items = self.run_of_day(plan, wib_day(day).0);
            let found = items
                .into_iter()
                .find(|i| i.to == o.alias && i.about.len() == 1 && base_of(&i.about[0]) == o.about);
            found.map(|i| (day, i))
        })
    }

    /// At its time of day, today or the first look after it, the new version asks for what the old
    /// one had not finished. Once: what is not found is not coming.
    pub(crate) fn catch_up(
        &mut self,
        n: usize,
        plan: &Plan,
        version: &Version,
        now: u64,
    ) -> Result<(), No> {
        if self.state.automations[n].owed.is_empty() {
            return Ok(());
        }
        let time = start_of(wib_day(now).0) + u64::from(plan.parts.minute) * 60;
        if now < time {
            return Ok(());
        }
        let owed = std::mem::take(&mut self.state.automations[n].owed);
        let mut days: BTreeMap<u64, Vec<Item>> = BTreeMap::new();
        for o in &owed {
            if let Some((day, item)) = self.find_owed(plan, o, now) {
                days.entry(day).or_default().push(item);
            }
        }
        for (day, items) in days {
            let at = day + u64::from(plan.parts.minute) * 60;
            self.start(plan, version, at, now, items)?;
        }
        Ok(())
    }

    /// True when nothing is to be asked about this message any more: it was sent, or is being
    /// sent, or the owner said no to it. Only what really left or was refused counts: a message
    /// that is held, or was taken back, is still to be asked.
    pub(crate) fn handled(&self, plan: &Plan, item: &Item, now: u64) -> bool {
        if !plan.people().contains(&item.to) || item.about.len() != 1 {
            return false;
        }
        let base = base_of(&item.about[0]);
        let left = self.day.outbox.items().iter().any(|i| {
            i.parts.workflow_id == plan.id
                && i.parts.tenant_alias == item.to
                && i.order_ref.as_deref().map(base_of).as_deref() == Some(base.as_str())
                && matches!(
                    i.status,
                    ItemStatus::Sent | ItemStatus::Sending | ItemStatus::Unknown
                )
        });
        // Also what the owner said left, or did not answer, on the card of a restored Reeve.
        left || self.restore_skips(&plan.id, item)
            || self.refused_by_hand(plan, &item.to, &item.about[0], now)
    }

    /// True when the owner said no to this message, by hand or by letting its card run out.
    fn refused_by_hand(&self, plan: &Plan, alias: &str, about: &str, now: u64) -> bool {
        let Some(ledger) = self.ledger.as_ref() else {
            return false;
        };
        let Some(version) = self.automation(&plan.id).and_then(|a| {
            a.approved
                .as_ref()
                .or(a.waiting.as_ref().map(|w| &w.version))
        }) else {
            return false;
        };
        let parts = KeyParts {
            workflow_id: plan.id.clone(),
            version_hash: version.hash.clone(),
            tenant_alias: alias.to_string(),
            action_class: plan.class(),
            due_slot: wib_day(now).0.to_string(),
        };
        IdempotencyKey::derive_for_order(&parts, about)
            .ok()
            .and_then(|key| reeve_control::outbox::owner_said_no(ledger, &key).ok())
            .unwrap_or(false)
    }

    /// The line of the approval about today: what goes out with the new message, when, and what no
    /// longer can. Nothing when the version takes the place of nothing that is unfinished.
    pub(crate) fn today_lines(&self, w: &Waiting, t: Tongue) -> Vec<Fact> {
        let Some(plan) = w.version.plan() else {
            return Vec::new();
        };
        let now = self.now().unwrap_or_default();
        let (cards, spent) = self.unfinished(&w.replaces, &w.version.hash);
        let mut all: Vec<Owed> = cards;
        for o in spent {
            if !all.contains(&o) {
                all.push(o);
            }
        }
        if all.is_empty() {
            return Vec::new();
        }
        let time = start_of(wib_day(now).0) + u64::from(plan.parts.minute) * 60;
        let hhmm = format!(
            "{:02}:{:02}",
            plan.parts.minute / 60,
            plan.parts.minute % 60
        );
        let (mut will, mut will_not): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
        for o in &all {
            let name = self.name_of(&o.alias);
            match self.find_owed(&plan, o, now) {
                Some((_, item)) if !self.handled(&plan, &item, now) => will.push(name),
                _ => will_not.push(name),
            }
        }
        let fact = |en: &str, id: &str, text: String| Fact {
            label: pick(t, en, id).into(),
            text,
        };
        let mut out = Vec::new();
        if !will.is_empty() {
            let when = if now >= time {
                pick(t, "You are asked at once.", "Anda ditanya segera.").to_string()
            } else {
                format!(
                    "{} {hhmm}.",
                    pick(t, "You are asked today at", "Anda ditanya hari ini pukul")
                )
            };
            out.push(fact(
                "Today",
                "Hari ini",
                format!(
                    "{}: {}. {when}",
                    pick(
                        t,
                        "Today's reminder goes out with the new message",
                        "Pengingat hari ini keluar dengan pesan yang baru"
                    ),
                    will.join(", ")
                ),
            ));
        }
        if !will_not.is_empty() {
            out.push(fact(
                "Not today",
                "Bukan hari ini",
                format!(
                    "{}: {}.",
                    pick(
                        t,
                        "Nothing goes out today with the new days or time, so their old one stays taken back",
                        "Hari ini tidak ada yang keluar dengan hari atau jam yang baru, jadi yang lama tetap ditarik"
                    ),
                    will_not.join(", ")
                ),
            ));
        }
        out
    }
}
