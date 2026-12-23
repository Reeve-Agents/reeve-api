//! What the owner sets up and changes (T-PL-954, T-PL-956): the first start, the people, what they
//! tell Reeve, stop and pause.

use crate::api::{
    AddPerson, AutomationAction, Change, ChangePerson, ErrorCode, Proposal, Setup, Tell,
    TellAnswer, TellStep, Telling as TellingView, Tongue,
};
use crate::core::Core;
use crate::owner_code::{ChoiceError, OwnerCode};
use crate::parts::{What, When, Whom};
use crate::plan::{Both, Person, Plan, PlanError, FORMAT};
use crate::plan_check::{version, NoVersion, SUITE};
use crate::state::{Automation, No, Settings, Telling, Version, Waiting};
use crate::tell::{days_phrase, read, Draft, Kind, Missing, Reading};
use crate::words::{both, lang, minutes, moment, pick, start_of};
use reeve_api::requests::wib_timestamp;
use reeve_control::contact_stop::may_contact;
use reeve_control::global_pause::{pause, resume, PasskeyRecord};
use reeve_control::outbox::ItemStatus;
use reeve_control::role::Role;
use reeve_control::schedule::{due_date, wib_day, Date};
use reeve_receipts::PiiScanner;
use reeve_verify::ledger_bridge::{append_audit, AuditResult};
use std::collections::BTreeSet;

const MAX_NAME: usize = 60;
const MAX_WORDS: usize = 2_000;
const MAX_PEOPLE: usize = 500;
/// A hundred billion rupiah. More is a typing mistake.
const MAX_AMOUNT: u64 = 100_000_000_000;
/// Words Reeve's own receipts use. A person who is only called one of these would make Reeve
/// refuse its own receipts, because no name may ever stand in one.
const OWN_WORDS: &str = "mock chat message messages outbound owner app code no yes answer question asked first second own closed declined hours paused missed scheduler schedule started auditor pass fail plan check tick run reply due inbound accepted queued held validator control global pause approved automation workflow scope resend order contact stopped reopened reminders reminder rent invoice membership delivered unknown sent undo unusual price customer replies";

fn plain_line(text: &str, max: usize) -> Option<String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let fine = !text.is_empty()
        && text.chars().count() <= max
        && !text.contains(|c: char| c.is_control() || matches!(c, '{' | '}'));
    fine.then_some(text)
}

impl Core {
    // ---- the first start ----

    pub fn set_up(&mut self, s: &Setup) -> Result<Both, No> {
        if self.state.setup.is_some() {
            return Err(No::changed([
                "Reeve is already set up.",
                "Reeve sudah disiapkan.",
            ]));
        }
        let business_name = plain_line(&s.business_name, MAX_NAME).ok_or_else(|| {
            No::not_accepted([
                "The business needs a name of at most 60 letters.",
                "Usaha perlu nama, paling banyak 60 huruf.",
            ])
        })?;
        let mut random = [0u8; 32];
        getrandom::getrandom(&mut random).map_err(|_| No::stopped())?;
        let owner_code =
            OwnerCode::choose(&s.owner_code, random, self.rounds).map_err(|why| match why {
                ChoiceError::Digits => No::not_accepted([
                    "The owner code needs six digits or more, and only digits.",
                    "Kode pemilik perlu enam angka atau lebih, dan hanya angka.",
                ]),
                ChoiceError::TooEasy => No::not_accepted([
                    "That code is easy to guess. Please choose another one.",
                    "Kode itu mudah ditebak. Mohon pilih yang lain.",
                ]),
            })?;
        self.state.setup = Some(Settings {
            business_name,
            language: s.language,
            owner_code,
        });
        Ok(Both::new(
            "Reeve is ready. It starts empty.",
            "Reeve siap. Mulai dari kosong.",
        ))
    }

    // ---- people (T-PL-954) ----

    fn check_name(&self, name: &str) -> Result<String, No> {
        let name = plain_line(name, MAX_NAME).ok_or_else(|| {
            No::not_accepted([
                "A name has 1 to 60 letters.",
                "Nama terdiri dari 1 sampai 60 huruf.",
            ])
        })?;
        let scanner = PiiScanner::new([name.as_str()]);
        let known = self.ledger.as_ref().map_or(&[][..], |l| l.store().known());
        if name.chars().count() < 2
            || !scanner.scan_str(OWN_WORDS).is_empty()
            || !scanner.scan_entries(known).is_empty()
        {
            return Err(No::not_accepted([
                "Reeve uses this word in its own records. Please write the full name.",
                "Kata ini dipakai Reeve di catatannya sendiri. Mohon tulis nama lengkapnya.",
            ]));
        }
        Ok(name)
    }

    fn check_due(due_day: u8) -> Result<u8, No> {
        if (1..=31).contains(&due_day) {
            return Ok(due_day);
        }
        Err(No::not_accepted([
            "The due day is a day of the month, 1 to 31.",
            "Tanggal jatuh tempo adalah tanggal dalam bulan, 1 sampai 31.",
        ]))
    }

    fn check_amount(amount: u64) -> Result<u64, No> {
        if (1..=MAX_AMOUNT).contains(&amount) {
            return Ok(amount);
        }
        Err(No::not_accepted([
            "Write the amount in whole rupiah, more than 0.",
            "Tulis jumlahnya dalam rupiah bulat, lebih dari 0.",
        ]))
    }

    /// Adds a person. Two people can have the same name; the code tells them apart.
    pub fn add_person(&mut self, new: &AddPerson, now: u64) -> Result<(Both, String), No> {
        self.must_be_set_up()?;
        let name = self.check_name(&new.name)?;
        let due_day = Core::check_due(new.due_day)?;
        let amount = Core::check_amount(new.amount)?;
        if self.state.people.len() >= MAX_PEOPLE {
            return Err(No::not_accepted([
                "The list is full: this version holds 500 people.",
                "Daftar penuh: versi ini memuat 500 orang.",
            ]));
        }
        // Counts everyone who ever was on the list, so a code is never given twice.
        let number = self.state.people.len() + self.state.gone.len() + 1;
        let alias = format!("K{number:02}");
        self.state.people.push(Person {
            alias: alias.clone(),
            name: name.clone(),
            due_day,
            amount,
            paid: BTreeSet::new(),
            since: Some(wib_day(now).0.to_string()),
        });
        self.know_names();
        self.day
            .know_sender(crate::core::CHAT_SOURCE, &alias, &alias);
        let more = if self.state.automations.iter().any(|a| a.runs().is_some()) {
            [
                " They are not in an approved automation yet.",
                " Belum masuk otomatisasi yang disetujui.",
            ]
        } else {
            ["", ""]
        };
        let message = Both {
            en: format!("{name} is on the list.{}", more[0]),
            id: format!("{name} masuk daftar.{}", more[1]),
        };
        Ok((message, alias))
    }

    /// The due date the owner means when they say "paid": today's, or the next one.
    pub(crate) fn next_due(due_day: u8, now: u64) -> Date {
        let (today, _) = wib_day(now);
        let next = match today.month {
            12 => (today.year + 1, 1),
            m => (today.year, m + 1),
        };
        let this = due_date(today.year, today.month, due_day);
        if this.day >= today.day {
            this
        } else {
            due_date(next.0, next.1, due_day)
        }
    }

    pub fn change_person(
        &mut self,
        alias: &str,
        new: &ChangePerson,
        now: u64,
    ) -> Result<(Both, String), No> {
        let n = self
            .state
            .people
            .iter()
            .position(|p| p.alias == alias)
            .ok_or_else(No::not_here)?;
        let mut person = self.state.people[n].clone();
        // Comes with reminders after the due day (T-PL-959).
        if new.last_paid.is_some() {
            return Err(No::not_accepted([
                "This cannot be changed here.",
                "Ini tidak bisa diubah di sini.",
            ]));
        }
        if new.remove {
            self.take_back(
                now,
                |p| p.tenant_alias == alias,
                Both::new("Taken off the list", "Dihapus dari daftar"),
            )?;
            self.state.people.remove(n);
            let name = person.name.clone();
            self.state.gone.push(person);
            return Ok((
                Both {
                    en: format!("{name} is off the list and gets no reminders."),
                    id: format!("{name} dihapus dari daftar dan tidak menerima pengingat."),
                },
                alias.to_string(),
            ));
        }
        if let Some(name) = &new.name {
            person.name = self.check_name(name)?;
        }
        if let Some(due_day) = new.due_day {
            person.due_day = Core::check_due(due_day)?;
        }
        if let Some(amount) = new.amount {
            person.amount = Core::check_amount(amount)?;
        }
        let old = &self.state.people[n];
        let in_the_text =
            (&person.name, person.due_day, person.amount) != (&old.name, old.due_day, old.amount);
        if in_the_text && self.waits_for(alias, now) {
            return Err(No::changed([
                "A message to this person is waiting, with the old name, day or amount in it. Answer it or take it back first.",
                "Satu pesan untuk orang ini masih menunggu, dengan nama, tanggal, atau jumlah yang lama. Jawab atau batalkan dulu.",
            ]));
        }
        let mut message = Both::new("Changed.", "Diubah.");
        if let Some(paid) = new.paid {
            let due = Core::next_due(person.due_day, now).to_string();
            if paid {
                person.paid.insert(due);
                self.take_back(
                    now,
                    |p| p.tenant_alias == alias && p.workflow_id != "customer-replies",
                    Both::new("Marked as paid", "Ditandai lunas"),
                )?;
                message = Both::new(
                    "Marked as paid. No reminder for this date.",
                    "Ditandai lunas. Tidak ada pengingat untuk tanggal ini.",
                );
            } else {
                person.paid.remove(&due);
                message = Both::new("Marked as not paid.", "Ditandai belum lunas.");
            }
        }
        self.state.people[n] = person;
        self.know_names();
        Ok((message, alias.to_string()))
    }

    fn waits_for(&self, alias: &str, now: u64) -> bool {
        let cards = self.day.approvals.pending().iter().map(|p| &p.parts);
        let leaving = self.day.outbox.items().iter();
        let leaving = leaving
            .filter(|i| i.status == ItemStatus::Staged && now < i.due_at)
            .map(|i| &i.parts);
        cards.chain(leaving).any(|p| p.tenant_alias == alias)
    }

    /// They wrote STOP. Words that only may mean it are a question first
    /// ([`Core::may_have_stopped`]).
    pub(crate) fn has_stopped(&self, alias: &str, now: u64) -> bool {
        let Some(ledger) = &self.ledger else {
            return false;
        };
        !may_contact(ledger, alias, now).unwrap_or(false) && !self.may_have_stopped(alias)
    }

    pub(crate) fn must_be_set_up(&self) -> Result<(), No> {
        if self.state.setup.is_some() {
            return Ok(());
        }
        Err(No::new(
            ErrorCode::SetupFirst,
            ["Reeve is not set up yet.", "Reeve belum disiapkan."],
            ["Set up Reeve first.", "Siapkan Reeve dulu."],
        ))
    }

    // ---- telling Reeve what you want ----

    pub fn tell_reeve(&mut self, said: &Tell) -> Result<(), No> {
        self.must_be_set_up()?;
        let words = said.words.trim();
        if words.is_empty() || words.chars().count() > MAX_WORDS {
            return Err(No::not_accepted([
                "Write what you want in a few sentences.",
                "Tulis yang Anda mau dalam beberapa kalimat.",
            ]));
        }
        let reading = read(
            self.proposer.as_ref(),
            words,
            said.pasted.as_deref(),
            lang(self.language()),
        );
        self.state.tellings += 1;
        self.state.telling = Some(Telling {
            id: format!("tell-{}", self.state.tellings),
            words: words.to_string(),
            reading,
            listed: !self.state.people.is_empty(),
            change: Change::default(),
            replace: None,
        });
        Ok(())
    }

    /// What the words came to, for everyone on the list. `None` while something is missing.
    fn first_plan(&self, telling: &Telling) -> Option<Plan> {
        if !telling.listed || self.state.people.is_empty() {
            return None;
        }
        let Reading::Draft(draft) = &telling.reading else {
            return None;
        };
        let everyone = self.state.people.iter().map(|p| p.alias.clone()).collect();
        let (id, parts) = draft.parts(self.language(), everyone)?;
        Some(Plan {
            format: FORMAT,
            id,
            language: lang(self.language()),
            parts,
        })
    }

    /// The plan as it stands: what came of the words, with the owner's changes.
    pub(crate) fn plan_of_telling(&self, telling: &Telling) -> Result<Option<Plan>, No> {
        let Some(mut plan) = self.first_plan(telling) else {
            return Ok(None);
        };
        let change = &telling.change;
        if let (Some(new), When::Due { days, .. }) = (change.days_before, &mut plan.parts.when) {
            *days = new;
        }
        if let Some(time) = &change.time {
            plan.parts.minute = minutes(time).ok_or_else(|| {
                No::not_accepted(["Write the time as 08:00.", "Tulis jamnya seperti 08:00."])
            })?;
        }
        if let (Some(new), What::Text { message }) = (&change.message, &mut plan.parts.what) {
            *message = new.trim().to_string();
        }
        if let Some(chosen) = &change.people {
            if chosen.iter().any(|a| self.person(a).is_none()) {
                return Err(No::changed([
                    "Somebody in this list is not on your people list any more.",
                    "Ada orang di daftar ini yang sudah tidak ada di daftar orang Anda.",
                ]));
            }
            if let Whom::People { people } = &mut plan.parts.whom {
                *people = chosen.iter().cloned().collect();
            }
        }
        // One id for one automation: a new version of the one it replaces, or a free one beside it.
        plan.id = self.id_for(&plan, telling);
        plan.check().map_err(not_a_plan)?;
        Ok(Some(plan))
    }

    pub(crate) fn is_from(&self, a: &Automation, telling: &str) -> bool {
        let waiting = a.waiting.as_ref().and_then(|w| w.telling.as_deref());
        waiting == Some(telling)
    }

    pub fn answer_telling(&mut self, id: &str, said: &TellAnswer, now: u64) -> Result<(), No> {
        let telling = self
            .state
            .telling
            .clone()
            .filter(|t| t.id == id)
            .ok_or_else(No::not_here)?;
        let waits = self
            .state
            .automations
            .iter()
            .position(|a| self.is_from(a, id));
        let parts = [
            said.answer.is_some(),
            said.text.is_some(),
            said.change.is_some(),
            said.this_is_it,
            said.go_on,
            said.drop,
        ];
        if parts.iter().filter(|p| **p).count() != 1 {
            return Err(No::not_accepted([
                "Send one answer at a time.",
                "Kirim satu jawaban saja.",
            ]));
        }
        // Wave 2 (T-WF-956): refused until something can come of it.
        let later = said.change.as_ref().is_some_and(|c| {
            c.days_after.is_some() || c.weekdays.is_some() || c.month_day.is_some()
        });
        if said.text.is_some() || later {
            return Err(No::not_accepted([
                "This cannot be changed here.",
                "Ini tidak bisa diubah di sini.",
            ]));
        }
        if said.drop {
            // An approval card that came from these words goes with them.
            if let Some(n) = waits {
                self.not_yet_from_owner(n, now)?;
            }
            self.state.telling = None;
            return Ok(());
        }
        if waits.is_some() {
            return Err(No::changed([
                "The approval for this is already in your decision inbox. Answer it there.",
                "Persetujuannya sudah ada di kotak keputusan Anda. Jawab di sana.",
            ]));
        }
        let mut next = telling.clone();
        if let Some(answer) = &said.answer {
            let Reading::Draft(draft) = &mut next.reading else {
                return Err(No::changed([
                    "There is no open question.",
                    "Tidak ada pertanyaan terbuka.",
                ]));
            };
            if draft.question(Tongue::En).is_some() {
                fill_in(draft, answer)?;
            } else {
                next.replace = Some(self.answer_replace(&telling, answer)?);
            }
        }
        if said.go_on {
            if self.state.people.is_empty() {
                return Err(No::not_accepted([
                    "Add at least one person first.",
                    "Tambahkan minimal satu orang dulu.",
                ]));
            }
            next.listed = true;
        }
        if let Some(change) = &said.change {
            if self.first_plan(&telling).is_none() {
                return Err(No::changed([
                    "There is no proposal to change yet.",
                    "Belum ada usulan untuk diubah.",
                ]));
            }
            let c = change.clone();
            next.change = Change {
                days_before: c.days_before.or(next.change.days_before),
                time: c.time.or(next.change.time),
                message: c.message.or(next.change.message),
                people: c.people.or(next.change.people),
                ..Change::default()
            };
            let before = self.rival_ids(&telling)?;
            let plan = self.plan_of_telling(&next)?;
            // Another list may double other automations: then the owner is asked again.
            if plan.is_some() && before != self.rival_ids(&next)? {
                next.replace = None;
            }
        }
        if said.this_is_it {
            let plan = self
                .plan_of_telling(&next)?
                .ok_or_else(|| No::changed(["There is no proposal yet.", "Belum ada usulan."]))?;
            let rivals = self.rivals(&plan, &next.id);
            if !rivals.is_empty() && next.replace.is_none() {
                return Err(No::changed([
                    "Please answer the question about the one you already have first.",
                    "Mohon jawab dulu pertanyaan tentang yang sudah Anda punya.",
                ]));
            }
            self.prepare_replacement(&next, &rivals, now)?;
            self.ask_for_approval(&plan, Some(next.id.clone()), now)?;
            self.mark_replacement(&plan, &next, &rivals);
        }
        self.state.telling = Some(next);
        Ok(())
    }

    /// Checks a plan, writes the receipt of the check and opens the approval card.
    pub(crate) fn ask_for_approval(
        &mut self,
        plan: &Plan,
        telling: Option<String>,
        now: u64,
    ) -> Result<(), No> {
        let parent = self
            .automation(&plan.id)
            .and_then(|a| a.approved.as_ref())
            .map(|v| v.hash.clone());
        // The check wants UTC: the same moment, seven hours earlier on the clock.
        let utc = wib_timestamp(now as i64 - 7 * 3_600);
        let (frozen, checked) =
            version(plan, parent, &format!("{}.000Z", &utc[..19])).map_err(|why| match why {
                NoVersion::Plan(why) => not_a_plan(why),
                NoVersion::Check(_) | NoVersion::Broken => No::not_accepted([
                    "The checker found a problem in this automation, so it cannot be approved.",
                    "Pemeriksa menemukan masalah di otomatisasi ini, jadi belum bisa disetujui.",
                ]),
            })?;
        let ledger = self.ledger.as_mut().ok_or_else(No::stopped)?;
        append_audit(
            ledger,
            &self.scanner,
            &AuditResult {
                at: &wib_timestamp(now as i64),
                run_id: &format!("check-{}", &frozen.hash()[..12]),
                version_hash: frozen.hash(),
                passed: true,
                score: 100,
                counts: Some((checked.planted, checked.caught)),
                suite_version: Some(SUITE),
            },
        )
        .map_err(|_| No::stopped())?;
        let waiting = Waiting {
            version: Version {
                hash: frozen.hash().to_string(),
                stored: frozen.to_json(),
            },
            planted: checked.planted,
            caught: checked.caught,
            asked_at: now,
            telling,
            replaces: Vec::new(),
            beside: Vec::new(),
        };
        match self.state.automations.iter_mut().find(|a| a.id == plan.id) {
            Some(a) => a.waiting = Some(waiting),
            None => self.state.automations.push(Automation {
                id: plan.id.clone(),
                approved: None,
                waiting: Some(waiting),
                stopped: false,
                owes_decline: false,
                looked_until: now,
            }),
        }
        Ok(())
    }

    pub fn telling_view(&self, t: Tongue) -> Option<TellingView> {
        let telling = self.state.telling.as_ref()?;
        let waiting = self
            .state
            .automations
            .iter()
            .find(|a| self.is_from(a, &telling.id));
        let mut view = TellingView {
            revision: self.state.revision,
            id: telling.id.clone(),
            words: telling.words.clone(),
            step: TellStep::NotPossible,
            message: String::new(),
            question: None,
            proposal: None,
            decision: None,
            list: None,
        };
        let draft = match &telling.reading {
            Reading::Draft(draft) => draft,
            Reading::Cannot(why) => {
                view.message = why.message(t);
                return Some(view);
            }
        };
        if let Some(question) = draft.question(t) {
            view.step = TellStep::Question;
            view.message = pick(t, "One question first.", "Satu pertanyaan dulu.").into();
            view.question = Some(question);
            return Some(view);
        }
        let plan = match waiting.and_then(|a| a.waiting.as_ref()) {
            Some(w) => w.version.plan(),
            None => self.plan_of_telling(telling).ok().flatten(),
        };
        let Some(plan) = plan else {
            view.step = TellStep::NeedsPeople;
            view.message = if !telling.listed || self.state.people.is_empty() {
                pick(
                    t,
                    "Who should get it? Add the people, with the day it is due and the amount.",
                    "Siapa yang menerimanya? Tambahkan orangnya, dengan tanggal jatuh tempo dan jumlahnya.",
                )
            } else {
                pick(
                    t,
                    "The people list changed. Please look at it and choose again.",
                    "Daftar orang berubah. Mohon periksa lalu pilih lagi.",
                )
            }
            .into();
            return Some(view);
        };
        if waiting.is_none() && telling.replace.is_none() {
            let rivals = self.rivals(&plan, &telling.id);
            if !rivals.is_empty() {
                view.step = TellStep::Question;
                view.message = pick(t, "One question first.", "Satu pertanyaan dulu.").into();
                view.question = Some(Core::replace_question(&rivals, t));
                return Some(view);
            }
        }
        view.proposal = Some(self.proposal(&plan, draft, t));
        match waiting.and_then(|a| a.waiting.as_ref().map(|w| crate::decide::approve_id(a, w))) {
            Some(card) => {
                view.step = TellStep::WaitingForYes;
                view.message = pick(
                    t,
                    "Checked. The approval is in your decision inbox.",
                    "Sudah diperiksa. Persetujuannya ada di kotak keputusan Anda.",
                )
                .into();
                view.decision = Some(card);
            }
            None => {
                view.step = TellStep::Proposal;
                view.message = pick(
                    t,
                    "This is what I understood. Nothing runs until you approve it.",
                    "Ini yang saya pahami. Tidak ada yang berjalan sampai Anda menyetujuinya.",
                )
                .into();
            }
        }
        Some(view)
    }

    fn proposal(&self, plan: &Plan, draft: &Draft, t: Tongue) -> Proposal {
        let now = self.now().unwrap_or_default();
        let list = |all: &[(&str, &str)]| -> Vec<String> {
            all.iter().map(|(en, id)| pick(t, en, id).into()).collect()
        };
        let first = plan.people().iter().find_map(|a| self.person(a));
        let mut notes: Vec<String> = draft.notes.iter().map(|n| n.text(t)).collect();
        let info = draft.kind.map(Kind::info);
        let schedule = plan.parts.when.schedule(plan.parts.minute, t);
        notes.extend(self.rival_notes(plan, t));
        Proposal {
            name: plan.parts.name.get(lang(t)).into(),
            goal: info.map_or(String::new(), |i| {
                let when = days_phrase(schedule.days.unwrap_or(0), t);
                i.goal.get(t).replace("{when}", &when)
            }),
            does_alone: list(&[
                info.map_or(("", ""), |i| (i.looks.en, i.looks.id)),
                (
                    "Writes the reminder from your text",
                    "Menulis pengingat dari teks Anda",
                ),
            ]),
            asks_first: list(&[
                (
                    "Sends the reminders of that day",
                    "Mengirim pengingat hari itu",
                ),
                ("Answers a customer", "Menjawab pelanggan"),
            ]),
            never_does: list(&[
                ("Moves money", "Memindahkan uang"),
                (
                    "Writes to someone who is not on the list",
                    "Menulis kepada orang di luar daftar",
                ),
            ]),
            days_before: schedule.days.unwrap_or(0),
            time: format!(
                "{:02}:{:02}",
                plan.parts.minute / 60,
                plan.parts.minute % 60
            ),
            message: plan.message().to_string(),
            message_example: first.map_or_else(
                || plan.message().to_string(),
                |p| plan.text_for(p, Core::next_due(p.due_day, now)),
            ),
            people: plan.people().iter().map(|a| self.who(a)).collect(),
            first_run: self.next_run(plan, now).map(|at| moment(at, t)),
            cost: "Rp0".into(),
            notes,
            schedule,
            place: plan.parts.place,
            draft: false,
            fields: plan.parts.places().iter().map(|p| p.to_string()).collect(),
        }
    }

    // ---- stop, include, pause ----

    pub fn change_automation(
        &mut self,
        id: &str,
        action: AutomationAction,
        now: u64,
    ) -> Result<Both, No> {
        let n = self
            .state
            .automations
            .iter()
            .position(|a| a.id == id)
            .ok_or_else(No::not_here)?;
        let running = self.state.automations[n].runs().cloned();
        let Some(version) = running else {
            return Err(No::changed([
                "This automation is not on.",
                "Otomatisasi ini tidak aktif.",
            ]));
        };
        match action {
            AutomationAction::Stop => {
                let back = self.take_back(
                    now,
                    |p| p.workflow_id == id,
                    Both::new("The automation was stopped", "Otomatisasi dihentikan"),
                )?;
                // The word on the version holds at the sending gate too, also after a restart.
                self.decline_without_code(&version.hash, now)?;
                self.state.automations[n].stopped = true;
                let name = version.plan().map(|p| p.parts.name);
                self.tell(
                    now,
                    both(|t| {
                        let name = name.as_ref().map_or(id, |n| n.get(lang(t)));
                        format!("{} {name}", pick(t, "You stopped", "Anda menghentikan"))
                    }),
                );
                Ok(match back {
                    0 => Both::new(
                        "Stopped. Nothing more is sent.",
                        "Dihentikan. Tidak ada lagi yang dikirim.",
                    ),
                    n => Both {
                        en: format!("Stopped. Nothing more is sent; {n} waiting messages were taken back."),
                        id: format!("Dihentikan. Tidak ada lagi yang dikirim; {n} pesan yang menunggu dibatalkan."),
                    },
                })
            }
            AutomationAction::IncludeEveryone => {
                let mut plan = version.plan().ok_or_else(No::not_here)?;
                let everyone: BTreeSet<String> =
                    self.state.people.iter().map(|p| p.alias.clone()).collect();
                if everyone == *plan.people() {
                    return Err(No::changed([
                        "Everyone on your list is already included.",
                        "Semua orang di daftar Anda sudah termasuk.",
                    ]));
                }
                if let Whom::People { people } = &mut plan.parts.whom {
                    *people = everyone;
                }
                self.ask_for_approval(&plan, None, now)?;
                Ok(Both::new(
                    "The changed automation waits for your approval in the decision inbox. The old one runs until then.",
                    "Otomatisasi yang diubah menunggu persetujuan Anda di kotak keputusan. Yang lama tetap berjalan sampai saat itu.",
                ))
            }
        }
    }

    pub fn set_pause(&mut self, on: bool, code: Option<&str>, now: u64) -> Result<Both, No> {
        self.must_be_set_up()?;
        if on == self.paused() {
            return Err(No::changed(if on {
                ["Reeve is already paused.", "Reeve sudah dijeda."]
            } else {
                ["Reeve is not paused.", "Reeve tidak sedang dijeda."]
            }));
        }
        if on {
            let ledger = self.ledger.as_mut().ok_or_else(No::stopped)?;
            pause(ledger, &self.scanner, Some(now), Role::Owner).map_err(|_| No::stopped())?;
            return Ok(Both::new(
                "Everything is paused. Nothing new starts or leaves.",
                "Semua dijeda. Tidak ada yang mulai atau terkirim.",
            ));
        }
        let owner = self.check_code(code)?;
        let ledger = self.ledger.as_mut().ok_or_else(No::stopped)?;
        let passkey = PasskeyRecord {
            credential_id: owner.credential_id(),
        };
        resume(ledger, &self.scanner, Some(now), Role::Owner, Some(passkey))
            .map_err(|_| No::stopped())?;
        Ok(Both::new("Reeve is on again.", "Reeve berjalan lagi."))
    }

    /// Takes one message back in its ten minutes.
    pub fn undo(&mut self, id: &str, now: u64) -> Result<Both, No> {
        let items = self.day.outbox.items().iter();
        let item = items
            .clone()
            .find(|i| i.key.as_str() == id)
            .ok_or_else(No::not_here)?;
        let alias = item.parts.tenant_alias.clone();
        if item.status != ItemStatus::Staged || now >= item.due_at {
            return Err(No::changed([
                "Too late: this message has left or was already taken back.",
                "Terlambat: pesan ini sudah terkirim atau sudah dibatalkan.",
            ]));
        }
        let key = item.key.clone();
        let ledger = self.ledger.as_mut().ok_or_else(No::stopped)?;
        self.day
            .outbox
            .undo(
                ledger,
                &self.scanner,
                Some(now),
                &key,
                reeve_control::limits::Level::Ask,
            )
            .map_err(|_| No::stopped())?;
        let name = self.name_of(&alias);
        self.tell(
            now,
            Both {
                en: format!("You took back the message to {name}"),
                id: format!("Anda membatalkan pesan ke {name}"),
            },
        );
        Ok(Both {
            en: format!("Taken back. {name} gets nothing."),
            id: format!("Dibatalkan. {name} tidak menerima apa pun."),
        })
    }

    /// The customer writes, in the practice chat.
    pub fn customer_says(
        &mut self,
        alias: &str,
        text: &str,
        id: &str,
        now: u64,
    ) -> Result<Both, No> {
        self.must_be_set_up()?;
        if self.person(alias).is_none() {
            return Err(No::not_here());
        }
        let text = text.trim();
        let id_fine = !id.is_empty() && id.len() <= 80 && id.chars().all(|c| c.is_ascii_graphic());
        if text.is_empty() || text.chars().count() > 1_000 || !id_fine {
            return Err(No::not_accepted([
                "Write a message of 1 to 1,000 letters.",
                "Tulis pesan 1 sampai 1.000 huruf.",
            ]));
        }
        let received = Both::new("Received.", "Diterima.");
        if self.chat.has(crate::api::From::Customer, id) {
            return Ok(received);
        }
        let before = self.open_decisions();
        self.chat
            .write(crate::chat::Said {
                id: id.to_string(),
                from: crate::api::From::Customer,
                alias: alias.to_string(),
                text: text.to_string(),
                at: now,
            })
            .map_err(|_| No::stopped())?;
        self.listen(now)?;
        Ok(if self.open_decisions() > before {
            Both::new(
                "Received. It waits in your decision inbox.",
                "Diterima. Menunggu di kotak keputusan Anda.",
            )
        } else {
            received
        })
    }

    /// The start of the due day, for the list.
    pub(crate) fn due_at(due_day: u8, now: u64) -> u64 {
        start_of(Core::next_due(due_day, now))
    }
}

/// Puts one picked answer into the draft.
fn fill_in(draft: &mut Draft, answer: &str) -> Result<(), No> {
    let offered = draft
        .question(Tongue::En)
        .is_some_and(|q| q.options.iter().any(|o| o.answer == answer));
    if !offered {
        return Err(No::not_accepted([
            "That is not one of the answers.",
            "Itu bukan salah satu jawabannya.",
        ]));
    }
    match draft.missing() {
        Some(Missing::Kind) => draft.kind = Kind::of_answer(answer),
        Some(Missing::Days) => draft.days_before = answer.parse().ok(),
        None => {}
    }
    Ok(())
}

fn not_a_plan(why: PlanError) -> No {
    No {
        message: both(|t| why.message(lang(t)).to_string()),
        ..No::not_accepted(["", ""])
    }
}
