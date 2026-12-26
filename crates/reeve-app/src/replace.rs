//! Replace, do not double (T-WF-953).
//!
//! A new wish of the same kind as one that runs, or waits for its yes, and for some of the same
//! people, gets one plain question: "You already have a rent reminder at 10:00. Should this one
//! take its place?". The owner's answer is kept with the words.
//!
//! - **Replace.** The new version is a new version of the one that runs (same id), or, when there are
//!   several, of the first, and the others stop with it. The old one runs until the owner's yes and
//!   stops in the same step as the yes is saved: the state file is written once, so there is never a
//!   moment with both or with none, also after a crash between two receipts. Cards and waiting
//!   messages of the old one that have not left are taken back, and the approval card names them.
//! - **Keep both.** The card says so. Nobody gets two reminders about the same due date on one day
//!   from one kind: [`Core::reminded_today`] holds the second one back, and says so.
//! - **The old one's "no"** is written after the yes is saved (`settle_replaced`), because the check
//!   before every run reads the last word about a version: a "no" written first, with the state not
//!   saved, would stop the old one without the new one being on.
//!
//! What a plan says (its people, time and days) is read in one place, [`Gist`], so a change of the
//! plan type is made there.

use crate::api::{Choice, Fact, Question, Tongue};
use crate::core::Core;
use crate::hours::hhmm;
use crate::parts::{Rows, What, When, Whom};
use crate::plan::{Both, Plan};
use crate::state::{No, Telling, Version};
use crate::tell::Kind;
use crate::words::{both, pick};
use reeve_control::outbox::{IdempotencyKey, ItemStatus, KeyParts};
use reeve_control::schedule::wib_day;
use reeve_control::send_record::{send_trail, SendState};
use serde::{Deserialize, Serialize};

/// What the owner answered to the question.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Replace {
    Replace,
    KeepBoth,
}

impl Replace {
    pub fn of_answer(answer: &str) -> Option<Replace> {
        match answer {
            "replace" => Some(Replace::Replace),
            "keep_both" => Some(Replace::KeepBoth),
            _ => None,
        }
    }
}

/// The kind of an automation: its id without the number that tells two of one kind apart.
pub fn kind_of(id: &str) -> &str {
    match id.rsplit_once('-') {
        Some((head, n)) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => head,
        _ => id,
    }
}

/// What a plan says that matters here.
struct Gist {
    minute: u16,
    /// The kind of timing: before a due day and after it are two things, not one.
    shape: String,
    /// The timing as a whole: the same days, the same side.
    when: When,
    /// What it makes and for whom. The people are compared one by one.
    whom: Whom,
    what: What,
    name: Both,
}

impl Gist {
    /// Whether the two would tell the same readers about the same thing.
    fn doubles(&self, other: &Gist) -> bool {
        if self.shape != other.shape {
            return false;
        }
        if let (Whom::People { people: mine }, Whom::People { people: theirs }) =
            (&self.whom, &other.whom)
        {
            return !mine.is_disjoint(theirs);
        }
        if self.whom != other.whom {
            return false;
        }
        let rows = |a: &Rows, b: &Rows| {
            a.list == b.list
                && (a.only.is_empty() || b.only.is_empty() || !a.only.is_disjoint(&b.only))
        };
        if let (When::Low { rows: a }, When::Low { rows: b }) = (&self.when, &other.when) {
            return rows(a, b);
        }
        let same_what = match (&self.what, &other.what) {
            (What::Draft { rows: a, .. }, What::Draft { rows: b, .. }) => rows(a, b),
            (What::Text { .. }, What::Text { .. }) => true,
            _ => false,
        };
        // Two texts for the page or the owner are two things, unless they come on the same day.
        let same_day = match (&self.when, &other.when) {
            (When::Weekly { on: a }, When::Weekly { on: b }) => !a.is_disjoint(b),
            (When::Monthly { on: a }, When::Monthly { on: b }) => a == b,
            _ => true,
        };
        same_what && same_day
    }
}

fn shape(when: &When) -> String {
    match when {
        When::Due { side, .. } => format!("due-{side:?}"),
        When::Weekly { .. } => "weekly".into(),
        When::Monthly { .. } => "monthly".into(),
        When::Low { .. } => "low".into(),
    }
}

fn gist(plan: &Plan) -> Gist {
    Gist {
        minute: plan.parts.minute,
        shape: shape(&plan.parts.when),
        when: plan.parts.when.clone(),
        whom: plan.parts.whom.clone(),
        what: plan.parts.what.clone(),
        name: plan.parts.name.clone(),
    }
}

/// What it means to keep both.
fn both_come(to_people: bool, t: Tongue) -> &'static str {
    if to_people {
        pick(
            t,
            "Nobody gets two reminders about the same due date on one day: when both would remind someone on the same day, only the first one sends.",
            "Tidak ada yang menerima dua pengingat untuk jatuh tempo yang sama dalam satu hari: jika keduanya mengingatkan seseorang pada hari yang sama, hanya yang pertama mengirim.",
        )
    } else {
        pick(t, "Both come.", "Keduanya datang.")
    }
}

/// An automation of the same kind that runs, or waits for its yes, for some of the same people.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rival {
    pub id: String,
    pub minute: u16,
    /// It has no yes yet.
    pub waiting: bool,
    /// It would remind some of the same people on the same day.
    pub same_day: bool,
    /// It writes to customers. Only they are kept from getting two in one day.
    pub to_people: bool,
    name: Both,
}

impl Core {
    /// The automations that this plan would double. Not the one that came from `telling`.
    pub(crate) fn rivals(&self, plan: &Plan, telling: &str) -> Vec<Rival> {
        let mine = gist(plan);
        let mut out: Vec<Rival> = Vec::new();
        for a in &self.state.automations {
            if kind_of(&a.id) != kind_of(&plan.id) || self.is_from(a, telling) {
                continue;
            }
            let running = a.runs().and_then(Version::plan);
            let (other, waiting) = match running {
                Some(plan) => (plan, false),
                None => match a.waiting.as_ref().and_then(|w| w.version.plan()) {
                    Some(plan) => (plan, true),
                    None => continue,
                },
            };
            let other = gist(&other);
            if !mine.doubles(&other) {
                continue;
            }
            out.push(Rival {
                id: a.id.clone(),
                minute: other.minute,
                waiting,
                same_day: other.when == mine.when,
                to_people: matches!(other.whom, Whom::People { .. }),
                name: other.name,
            });
        }
        out.sort_by(|a, b| a.id.cmp(&b.id));
        out
    }

    /// Who the telling, as it stands, would double.
    pub(crate) fn rival_ids(&self, telling: &Telling) -> Result<Vec<String>, No> {
        // A text with a figure of the owner's that is not answered yet has no plan, and no rival.
        if !self.figures_to_confirm(telling).is_empty() {
            return Ok(Vec::new());
        }
        let Some(plan) = self.plan_of_telling(telling)? else {
            return Ok(Vec::new());
        };
        Ok(self
            .rivals(&plan, &telling.id)
            .into_iter()
            .map(|r| r.id)
            .collect())
    }

    /// The one question. `rivals` is not empty.
    pub(crate) fn replace_question(rivals: &[Rival], t: Tongue) -> Question {
        let first = &rivals[0];
        let one = Kind::of_answer(
            kind_of(&first.id)
                .strip_suffix("-reminders")
                .unwrap_or_default(),
        )
        .map(|k| k.info().one.get(t).to_string());
        let times: Vec<String> = rivals.iter().map(|r| hhmm(r.minute)).collect();
        let mut question = match rivals.len() {
            1 => {
                let one = one.unwrap_or_else(|| first.name.get(crate::words::lang(t)).to_string());
                let waits = pick(
                    t,
                    " that waits for your yes",
                    " yang menunggu persetujuan Anda",
                );
                let waits = if first.waiting { waits } else { "" };
                match t {
                    Tongue::En => format!(
                        "You already have {one}{waits} at {}. Should this one take its place?",
                        times[0]
                    ),
                    Tongue::Id => format!(
                        "Anda sudah punya {one}{waits} pukul {}. Apakah yang ini menggantikannya?",
                        times[0]
                    ),
                }
            }
            n => match t {
                Tongue::En => format!(
                    "You already have {n} of these, at {}. Should this one take their place?",
                    times.join(" and ")
                ),
                Tongue::Id => format!(
                    "Anda sudah punya {n} yang sejenis, pukul {}. Apakah yang ini menggantikan semuanya?",
                    times.join(" dan ")
                ),
            },
        };
        if !first.to_people {
            question.push_str(pick(
                t,
                " If you keep both, both come.",
                " Jika keduanya dipertahankan, keduanya datang.",
            ));
        } else if rivals.iter().any(|r| r.same_day) {
            question.push_str(pick(
                t,
                " If you keep both, they remind the same people on the same day, and only the first one sends.",
                " Jika keduanya dipertahankan, keduanya mengingatkan orang yang sama pada hari yang sama, dan hanya yang pertama mengirim.",
            ));
        }
        Question {
            can_write: false,
            question,
            options: vec![
                Choice {
                    answer: "replace".into(),
                    label: pick(t, "Yes, replace it", "Ya, gantikan").into(),
                    recommended: true,
                },
                Choice {
                    answer: "keep_both".into(),
                    label: pick(t, "No, keep both", "Tidak, simpan keduanya").into(),
                    recommended: false,
                },
            ],
        }
    }

    /// The owner's answer to the question. Only while the question is open, and only an answer shown.
    pub(crate) fn answer_replace(&self, telling: &Telling, answer: &str) -> Result<Replace, No> {
        let plan = self.plan_of_telling(telling)?;
        let open = plan.is_some_and(|plan| !self.rivals(&plan, &telling.id).is_empty());
        if !open || telling.replace.is_some() {
            return Err(No::changed([
                "There is no open question.",
                "Tidak ada pertanyaan terbuka.",
            ]));
        }
        Replace::of_answer(answer).ok_or_else(|| {
            No::not_accepted([
                "That is not one of the answers.",
                "Itu bukan salah satu jawabannya.",
            ])
        })
    }

    /// The id of the new plan. With "replace" it is the id of the first one it replaces, so it is a
    /// new version of that automation. Otherwise a free id, next to the others.
    pub(crate) fn id_for(&self, plan: &Plan, telling: &Telling) -> String {
        let rivals = self.rivals(plan, &telling.id);
        if telling.replace == Some(Replace::Replace) {
            if let Some(first) = rivals.first() {
                return first.id.clone();
            }
        }
        let base = plan.id.clone();
        let mut id = base.clone();
        let mut n = 2;
        while self
            .automation(&id)
            .is_some_and(|a| a.approved.is_some() || !self.is_from(a, &telling.id))
        {
            id = format!("{base}-{n}");
            n += 1;
        }
        id
    }

    /// What the proposal says about the automations it would sit beside or replace.
    pub(crate) fn rival_notes(&self, plan: &Plan, t: Tongue) -> Vec<String> {
        let Some(telling) = self.state.telling.as_ref() else {
            return Vec::new();
        };
        let rivals = self.rivals(plan, &telling.id);
        let list = |all: &[Rival]| -> String {
            all.iter()
                .map(|r| format!("{} {}", r.name.get(crate::words::lang(t)), hhmm(r.minute)))
                .collect::<Vec<_>>()
                .join(", ")
        };
        if rivals.is_empty() {
            return Vec::new();
        }
        match telling.replace {
            Some(Replace::Replace) => vec![format!(
                "{} {}.",
                pick(
                    t,
                    "With your yes this takes the place of:",
                    "Dengan persetujuan Anda ini menggantikan:"
                ),
                list(&rivals)
            )],
            Some(Replace::KeepBoth) => vec![format!(
                "{} {}. {}",
                pick(t, "It runs next to:", "Ini berjalan di samping:"),
                list(&rivals),
                both_come(rivals[0].to_people, t)
            )],
            None => Vec::new(),
        }
    }

    /// After the owner's "yes, this is what I mean": the rivals are put on the waiting version, and a
    /// waiting version that has no yes yet and is being replaced is closed.
    pub(crate) fn mark_replacement(&mut self, plan: &Plan, telling: &Telling, rivals: &[Rival]) {
        let ids: Vec<String> = rivals.iter().map(|r| r.id.clone()).collect();
        let Some(waiting) = self
            .state
            .automations
            .iter_mut()
            .find(|a| a.id == plan.id)
            .and_then(|a| a.waiting.as_mut())
        else {
            return;
        };
        match telling.replace {
            Some(Replace::Replace) => waiting.replaces = ids,
            Some(Replace::KeepBoth) => waiting.beside = ids,
            None => {}
        }
    }

    /// Before the new card opens: a replaced version that has no yes yet is closed, so only one card
    /// asks about this kind.
    pub(crate) fn prepare_replacement(
        &mut self,
        telling: &Telling,
        rivals: &[Rival],
        now: u64,
    ) -> Result<(), No> {
        if telling.replace != Some(Replace::Replace) {
            return Ok(());
        }
        for r in rivals {
            let place = self
                .state
                .automations
                .iter()
                .position(|a| a.id == r.id && a.approved.is_none() && a.waiting.is_some());
            if let Some(n) = place {
                self.not_yet(
                    n,
                    now,
                    "replaced",
                    both(|t| {
                        pick(t, "Replaced by a newer one", "Diganti oleh yang lebih baru")
                            .to_string()
                    }),
                )?;
            }
        }
        Ok(())
    }

    /// The cards and messages of these automations that have not left: who they are for.
    fn not_left(&self, ids: &[String], not_version: &str) -> Vec<(String, bool)> {
        let ours = |p: &KeyParts| ids.contains(&p.workflow_id) && p.version_hash != not_version;
        let mut out: Vec<(String, bool)> = self
            .day
            .approvals
            .pending()
            .iter()
            .filter(|p| ours(&p.parts))
            .map(|p| (p.parts.tenant_alias.clone(), true))
            .collect();
        let staged = self
            .day
            .outbox
            .items()
            .iter()
            .filter(|i| i.status == ItemStatus::Staged && ours(&i.parts))
            .map(|i| (i.parts.tenant_alias.clone(), false));
        out.extend(staged);
        out
    }

    /// The lines the approval card adds when the version replaces or sits beside another.
    pub(crate) fn replace_lines(&self, w: &crate::state::Waiting, t: Tongue) -> Vec<Fact> {
        let fact = |en: &str, id: &str, text: String| Fact {
            label: pick(t, en, id).into(),
            text,
        };
        let describe = |id: &str| -> String {
            let other = self.automation(id).and_then(|o| {
                o.runs()
                    .and_then(Version::plan)
                    .or_else(|| o.waiting.as_ref().and_then(|w| w.version.plan()))
            });
            match other {
                Some(plan) => {
                    let g = gist(&plan);
                    format!("{} {}", g.name.get(crate::words::lang(t)), hhmm(g.minute))
                }
                None => id.to_string(),
            }
        };
        let on = |id: &String| self.automation(id).is_some_and(|a| a.runs().is_some());
        let mut out = Vec::new();
        if !w.replaces.is_empty() {
            let names: Vec<String> = w.replaces.iter().map(|id| describe(id)).collect();
            out.push(fact(
                "Takes the place of",
                "Menggantikan",
                format!(
                    "{}. {}",
                    names.join(", "),
                    if w.replaces.iter().any(on) {
                        pick(
                            t,
                            "It runs until your yes and stops in the same moment.",
                            "Itu berjalan sampai persetujuan Anda dan berhenti pada saat yang sama.",
                        )
                    } else {
                        pick(t, "It is off already.", "Itu sudah tidak aktif.")
                    }
                ),
            ));
            let left = self.not_left(&w.replaces, &w.version.hash);
            let text = if left.is_empty() {
                pick(t, "Nothing is waiting.", "Tidak ada yang menunggu.").to_string()
            } else {
                left.iter()
                    .map(|(alias, card)| {
                        let what = if *card {
                            pick(t, "a card to send", "kartu untuk dikirim")
                        } else {
                            pick(
                                t,
                                "a message in its ten minutes",
                                "pesan dalam sepuluh menitnya",
                            )
                        };
                        format!("{}: {what}", self.name_of(alias))
                    })
                    .collect::<Vec<_>>()
                    .join("; ")
            };
            out.push(fact(
                "Taken back with your yes",
                "Ditarik kembali dengan persetujuan Anda",
                text,
            ));
            out.extend(self.today_lines(w, t));
        }
        if !w.beside.is_empty() {
            let plan = w.version.plan();
            let to_people = plan.is_none_or(|p| !p.people().is_empty());
            let names: Vec<String> = w.beside.iter().map(|id| describe(id)).collect();
            out.push(fact(
                "Next to",
                "Di samping",
                format!("{}. {}", names.join(", "), both_come(to_people, t)),
            ));
        }
        out
    }

    /// With the yes: takes back what the replaced ones have not sent, and stops the others. Called
    /// inside the step that saves the yes, so the state is written once.
    pub(crate) fn take_over(
        &mut self,
        own: &str,
        waiting: &crate::state::Waiting,
        now: u64,
    ) -> Result<(), No> {
        let hash = waiting.version.hash.clone();
        // What they had not finished is the new one's to do. The cards and messages themselves are
        // taken back after this state is saved (`settle_replaced`): a program that ends in between
        // finds the old version still on, or the new one on with the old cards still to be taken
        // back, and never a message that was taken back for a version that is not on.
        self.owe(own, &waiting.replaces, &hash);
        if let Some(a) = self.state.automations.iter_mut().find(|a| a.id == own) {
            for id in &waiting.replaces {
                if !a.taking.contains(id) {
                    a.taking.push(id.clone());
                }
            }
        }
        for id in &waiting.replaces {
            if id != own {
                if let Some(a) = self.state.automations.iter_mut().find(|a| &a.id == id) {
                    a.stopped = true;
                    a.owes_decline = a.approved.is_some();
                    a.waiting = None;
                }
            }
        }
        let _ = now;
        Ok(())
    }

    /// Writes the "no" for the versions that were replaced, now that the state that stops them is
    /// saved. Safe to repeat.
    pub(crate) fn settle_replaced(&mut self, now: u64) -> Result<(), No> {
        for n in 0..self.state.automations.len() {
            let taking = std::mem::take(&mut self.state.automations[n].taking);
            let running = self.state.automations[n]
                .approved
                .as_ref()
                .map(|v| v.hash.clone());
            let own = self.state.automations[n].id.clone();
            for id in taking {
                let own_id = id == own;
                let running = running.clone().unwrap_or_default();
                self.take_back(
                    now,
                    move |p, _| p.workflow_id == id && (!own_id || p.version_hash != running),
                    both(|t| {
                        pick(t, "Replaced by a newer one", "Diganti oleh yang lebih baru")
                            .to_string()
                    }),
                    crate::leaving::Back::Replaced,
                )?;
            }
            let a = &self.state.automations[n];
            if !a.owes_decline {
                continue;
            }
            if let Some(hash) = a.approved.as_ref().map(|v| v.hash.clone()) {
                self.decline_without_code(&hash, now)?;
            }
            self.state.automations[n].owes_decline = false;
        }
        Ok(())
    }

    /// True when this person already got, or is being asked about, today's reminder for this kind
    /// and this due date from another automation or another version. An answer to them, or a
    /// reminder about another due date, is something else.
    pub(crate) fn reminded_today(&self, plan: &Plan, alias: &str, about: &str, now: u64) -> bool {
        let today = wib_day(now).0.to_string();
        let other = |p: &KeyParts, what: &Option<String>| {
            let rest = what.as_deref().and_then(|w| w.strip_prefix(about));
            rest.is_some_and(|r| r.is_empty() || r.starts_with('-'))
                && p.tenant_alias == alias
                && p.due_slot == today
                && kind_of(&p.workflow_id) == kind_of(&plan.id)
                // Another version of this one is stopped by the key: one reminder for one due date.
                && p.workflow_id != plan.id
        };
        let counts = |s: ItemStatus| {
            matches!(
                s,
                ItemStatus::Staged | ItemStatus::Sending | ItemStatus::Sent | ItemStatus::Unknown
            )
        };
        self.day
            .outbox
            .items()
            .iter()
            .any(|i| counts(i.status) && other(&i.parts, &i.order_ref))
            || self
                .day
                .approvals
                .pending()
                .iter()
                .any(|p| other(&p.parts, &p.order_ref))
            || self.in_todays_receipts(plan, alias, about, &today)
    }

    /// The same, from the receipts: what left before the program started again is not on the desks
    /// any more (T-VF-951).
    fn in_todays_receipts(&self, plan: &Plan, alias: &str, about: &str, today: &str) -> bool {
        let Some(ledger) = self.ledger.as_ref() else {
            return false;
        };
        let others = self.state.automations.iter().map(|a| &a.id);
        let mut others = others.filter(|id| kind_of(id) == kind_of(&plan.id) && **id != plan.id);
        others.any(|id| {
            let parts = KeyParts {
                workflow_id: id.clone(),
                // Not part of the key of a message about one thing.
                version_hash: "0".repeat(64),
                tenant_alias: alias.to_string(),
                action_class: plan.class(),
                due_slot: today.to_string(),
            };
            let Ok(key) = IdempotencyKey::derive_for_order(&parts, about) else {
                return false;
            };
            let staged_today = ledger.store().known().iter().any(|e| {
                let text = |k: &str| e.fields().get(k).and_then(|v| v.as_str());
                text("event") == Some("outbox_staged")
                    && text("operation_id") == Some(key.as_str())
                    && text("at").is_some_and(|at| at.starts_with(today))
            });
            let state = staged_today.then(|| send_trail(ledger, &key)).flatten();
            state.is_some_and(|t| !matches!(t.state, SendState::Undone | SendState::Failed))
        })
    }
}
