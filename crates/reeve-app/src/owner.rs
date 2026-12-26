//! What the owner sets up and changes (T-PL-954, T-PL-956): the first start, the people, what they
//! tell Reeve, stop and pause.

use crate::api::{
    AddPerson, AutomationAction, Change, ChangePerson, Choice, ErrorCode, Field, Proposal,
    Question, ScheduleKind, Setup, Tell, TellAnswer, TellStep, Telling as TellingView, Tongue,
};
use crate::contact::{consent, email_of, phone_of};
use crate::core::Core;
use crate::leaving::Back;
use crate::names::is_own_word;
use crate::offer::ASKS_AGAIN;
use crate::owner_code::{ChoiceError, OwnerCode};
use crate::parts::{ListId, Parts, Place, Side, What, When, Whom, PAGE};
use crate::plan::{Agreement, Both, Person, Plan, PlanError, FORMAT};
use crate::plan_check::{version, NoVersion, SUITE};
use crate::reopen::Reply;
use crate::say;
use crate::state::{Automation, No, Settings, Telling, Version, Waiting};
use crate::tell::{days_phrase, read_with, Cannot, Draft, Hm, Kind, Missing, Note, Reading, KINDS};
use crate::words::{both, lang, minutes, moment, pick, start_of};
use reeve_api::requests::wib_timestamp;
use reeve_control::autonomy::RunOutcome;
use reeve_control::contact_stop::may_contact;
use reeve_control::global_pause::{pause, resume, PasskeyRecord};
use reeve_control::limits::Level;
use reeve_control::outbox::ItemStatus;
use reeve_control::role::Role;
use reeve_control::schedule::{due_date, wib_day, Date};
use reeve_receipts::short_id;
use reeve_receipts::PiiScanner;
use reeve_verify::figures::{figures_in, Kind as Figure};
use reeve_verify::ledger_bridge::{append_audit, AuditResult};
use std::collections::BTreeSet;

pub(crate) const MAX_NAME: usize = 60;
const MAX_WORDS: usize = 2_000;
pub(crate) const MAX_PEOPLE: usize = 500;
const NO_QUESTION: [&str; 2] = [
    "There is no open question.",
    "Tidak ada pertanyaan terbuka.",
];
/// A hundred billion rupiah. More is a typing mistake.
pub(crate) const MAX_AMOUNT: u64 = 100_000_000_000;
pub(crate) fn plain_line(text: &str, max: usize) -> Option<String> {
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
            .at(Field::Name)
        })?;
        let owner_code = self.choose_owner_code(&s.owner_code)?;
        self.state.setup = Some(Settings {
            business_name,
            language: s.language,
            owner_code,
        });
        Ok(Both::new(
            "Reeve is ready. It starts empty. From now on your owner code opens it.",
            "Reeve siap. Mulai dari kosong. Mulai sekarang kode pemilik Anda yang membukanya.",
        ))
    }

    /// A new owner code: slow salted hash, and words when it is too short or too easy.
    pub(crate) fn choose_owner_code(&self, code: &str) -> Result<OwnerCode, No> {
        let mut random = [0u8; 32];
        getrandom::getrandom(&mut random).map_err(|e| No::stopped_by(&e))?;
        OwnerCode::choose(code, random, self.rounds).map_err(|why| match why {
            ChoiceError::Digits => No::not_accepted([
                "The owner code needs six digits or more, and only digits.",
                "Kode pemilik perlu enam angka atau lebih, dan hanya angka.",
            ])
            .at(Field::Code),
            ChoiceError::TooEasy => No::not_accepted([
                "That code is easy to guess. Please choose another one.",
                "Kode itu mudah ditebak. Mohon pilih yang lain.",
            ])
            .at(Field::Code),
        })
    }

    /// The language the owner pressed on a screen. A setting of the screens only: what goes to
    /// customers keeps the business's language.
    pub(crate) fn keep_screen_language(&mut self, t: Tongue) {
        self.state.screen_language = Some(t);
    }

    // ---- people (T-PL-954) ----

    pub(crate) fn check_name(&self, name: &str) -> Result<String, No> {
        let name = plain_line(name, MAX_NAME).ok_or_else(|| {
            No::not_accepted([
                "A name has 1 to 60 letters.",
                "Nama terdiri dari 1 sampai 60 huruf.",
            ])
            .at(Field::Name)
        })?;
        // A name goes into texts that people read: not an account, a number to call, a sum or a web
        // address. A number of a few digits is no figure ("Kamar 1204").
        if figures_in(&name).iter().any(|f| f.kind != Figure::Number) {
            return Err(No::not_accepted([
                "A name is a name: it cannot have an account number, a long number or a web address in it.",
                "Nama adalah nama: tidak boleh memuat nomor rekening, angka panjang, atau alamat web.",
            ]));
        }
        let scanner = PiiScanner::new([name.as_str()]);
        let known = self.ledger.as_ref().map_or(&[][..], |l| l.store().known());
        if name.chars().count() < 2 || is_own_word(&name) || !scanner.scan_entries(known).is_empty()
        {
            return Err(No::not_accepted([
                "Reeve uses this word or code in its own records. Please write the full name, or put a word before it.",
                "Kata atau kode ini dipakai Reeve di catatannya sendiri. Mohon tulis nama lengkapnya, atau tambahkan satu kata di depannya.",
            ])
            .at(Field::Name));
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
        ])
        .at(Field::DueDay))
    }

    fn check_amount(amount: u64) -> Result<u64, No> {
        if (1..=MAX_AMOUNT).contains(&amount) {
            return Ok(amount);
        }
        Err(No::not_accepted([
            "Write the amount in whole rupiah, more than 0.",
            "Tulis jumlahnya dalam rupiah bulat, lebih dari 0.",
        ])
        .at(Field::Amount))
    }

    /// Adds a person. Two people can have the same name; the code tells them apart.
    pub fn add_person(&mut self, new: &AddPerson, now: u64) -> Result<(Both, String), No> {
        self.must_be_set_up()?;
        let name = self.check_name(&new.name)?;
        let due_day = Core::check_due(new.due_day)?;
        let amount = Core::check_amount(new.amount)?;
        let phone = phone_of(new.phone.as_deref().unwrap_or_default())?;
        let email = email_of(new.email.as_deref().unwrap_or_default())?;
        let agreed = consent(new.agreed.as_ref(), now)?;
        if self.state.people.len() >= MAX_PEOPLE {
            return Err(No::not_accepted([
                "The list is full: this version holds 500 people.",
                "Daftar penuh: versi ini memuat 500 orang.",
            ]));
        }
        let alias = self.put_on_list(name.clone(), due_day, amount, now);
        self.write_contact(&alias, phone, email, agreed, now)?;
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

    /// What is known about reaching somebody who was just put on the list.
    pub(crate) fn write_contact(
        &mut self,
        alias: &str,
        phone: Option<String>,
        email: Option<String>,
        agreed: Option<Agreement>,
        now: u64,
    ) -> Result<(), No> {
        let given = agreed.is_some();
        if let Some(person) = self.state.people.iter_mut().find(|p| p.alias == alias) {
            (person.phone, person.email, person.agreed) = (phone, email, agreed);
        }
        self.know_names();
        if given {
            self.permission_receipt(alias, true, now)?;
        }
        Ok(())
    }

    /// Writes a person who passed every check onto the list and gives them their code.
    pub(crate) fn put_on_list(
        &mut self,
        name: String,
        due_day: u8,
        amount: u64,
        now: u64,
    ) -> String {
        // Counts everyone who ever was on the list, so a code is never given twice.
        let number = self.state.people.len() + self.state.gone.len() + 1;
        let alias = format!("K{number:02}");
        self.state.people.push(Person {
            phone: None,
            email: None,
            agreed: None,
            was: BTreeSet::new(),
            erased: false,
            keys: BTreeSet::new(),
            alias: alias.clone(),
            name,
            due_day,
            amount,
            paid: BTreeSet::new(),
            held: BTreeSet::new(),
            paid_days: Default::default(),
            paid_kept: Default::default(),
            since: Some(wib_day(now).0.to_string()),
        });
        self.know_names();
        self.day
            .know_sender(crate::core::CHAT_SOURCE, &alias, &alias);
        alias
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

    /// The due date before that, when it is at most 28 days ago and they were on the list then.
    pub(crate) fn last_due(person: &Person, now: u64) -> Option<Date> {
        let next = Core::next_due(person.due_day, now);
        let (year, month) = match next.month {
            1 => (next.year - 1, 12),
            m => (next.year, m - 1),
        };
        let last = due_date(year, month, person.due_day);
        let recent = start_of(wib_day(now).0) <= start_of(last) + 28 * 86_400;
        let there = person.since.as_ref().is_none_or(|s| *s <= last.to_string());
        (recent && there).then_some(last)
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
        if new.remove {
            if self.owes_promises(alias) > 0 {
                return Err(No::new(
                    ErrorCode::Changed,
                    [
                        "Something from this person has not come in yet.",
                        "Masih ada uang yang belum masuk dari orang ini.",
                    ],
                    [
                        "Write down that it came, or let it go. Then take them off the list.",
                        "Catat uangnya masuk, atau lepas dulu. Setelah itu hapus dari daftar.",
                    ],
                ));
            }
            self.take_back(
                now,
                |p, _| p.tenant_alias == alias,
                Both::new("Taken off the list", "Dihapus dari daftar"),
                Back::LeftList,
            )?;
            self.state.people.remove(n);
            self.state.hand.ways.remove(alias);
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
        // An address that was there changes only after the owner saw old and new.
        let check = self.address_check(alias, new, Tongue::En)?;
        if !check.is_empty() && !new.seen {
            return Err(No::changed([
                "Look at the old and the new address first, then save.",
                "Lihat alamat lama dan baru dulu, lalu simpan.",
            ]));
        }
        let permission = Core::change_contact(&mut person, new, now)?;
        if let Some(way) = new.way {
            Core::check_way(person.email.as_deref(), way)?;
        }
        // A STOP stays with them, and with the number it came from. So it does while nobody has
        // said yet whether their words meant stop.
        let stop = self.has_stopped(alias, now)
            || self.may_have_stopped(alias)
            || self.may_have_stopped_elsewhere(alias);
        if !check.is_empty() && stop {
            let old = &self.state.people[n];
            let gone = old.phone.iter().chain(&old.email).cloned();
            person.was.extend(gone);
        }
        let old = &self.state.people[n];
        let in_the_text =
            (&person.name, person.due_day, person.amount) != (&old.name, old.due_day, old.amount);
        // Also a first number: the words that wait were written without the line that says how to
        // stop.
        let moved = (&person.phone, &person.email) != (&old.phone, &old.email);
        if (in_the_text || moved) && self.waits_for(alias, moved, now) {
            return Err(No::changed([
                "A message to this person is waiting, with the old name, day, amount or address. Answer it or take it back first.",
                "Satu pesan untuk orang ini masih menunggu, dengan nama, tanggal, jumlah, atau alamat yang lama. Jawab atau batalkan dulu.",
            ]));
        }
        let mut message = Both::new("Changed.", "Diubah.");
        let next = Core::next_due(person.due_day, now);
        let last = Core::last_due(&person, now);
        if new.last_paid.is_some() && last.is_none() {
            return Err(No::changed([
                "There is no due date in the last 28 days to mark.",
                "Tidak ada jatuh tempo dalam 28 hari terakhir untuk ditandai.",
            ]));
        }
        let marks = [(new.last_paid, last), (new.paid, Some(next))];
        // Before anything is written: all of the change counts, or none of it.
        let unmarked = marks.iter().filter(|(paid, _)| *paid == Some(false));
        let mut unmarked = unmarked.filter_map(|(_, due)| due.map(|d| d.to_string()));
        if let Some(no) = unmarked.find_map(|due| self.paid_stays(alias, &due)) {
            return Err(no);
        }
        for (paid, due) in marks {
            let (Some(paid), Some(due)) = (paid, due) else {
                continue;
            };
            let due = due.to_string();
            if !paid {
                self.month_not_paid(alias, &due, now)?;
                person.paid.remove(&due);
                person.paid_days.remove(&due);
                person.paid_kept.remove(&due);
                message = Both::new("Marked as not paid.", "Ditandai belum lunas.");
                continue;
            }
            self.mark_paid(alias, &due, now)?;
            // A date that is paid already keeps the day, the amount and the name of its first
            // press. What it is worth now is taken with the amount and the name of this request.
            if !person.paid.contains(&due) {
                let worth = self.worth_of(&person, &due);
                person.paid_kept.insert(due.clone(), worth);
                person
                    .paid_days
                    .insert(due.clone(), wib_day(now).0.to_string());
            }
            person.paid.insert(due);
            message = Both::new(
                "Marked as paid. No reminder for this date.",
                "Ditandai lunas. Tidak ada pengingat untuk tanggal ini.",
            );
        }
        self.state.people[n] = person;
        if let Some(way) = new.way {
            self.keep_way(alias, way);
        }
        self.know_names();
        if let Some(given) = permission {
            self.permission_receipt(alias, given, now)?;
            if !given {
                // Taken back while a message is on its way: it does not stay on the day.
                self.end_what_cannot_go(alias, now)?;
            }
        }
        Ok((message, alias.to_string()))
    }

    /// Whether a change has to wait for something that is for them. A card, and a message in its
    /// ten minutes. A new number or email (`moved`) also waits for one that is held after them,
    /// tried again or may be sent again: its words are looked at once more before it leaves, and
    /// where it goes is not.
    fn waits_for(&self, alias: &str, moved: bool, now: u64) -> bool {
        let cards = self.day.approvals.pending().iter().map(|p| &p.parts);
        let unsure = self.open_unsure();
        let leaving = self.day.outbox.items().iter();
        let leaving = leaving
            .filter(|i| match i.status {
                ItemStatus::Staged => moved || now < i.due_at,
                ItemStatus::Failed => moved,
                _ => moved && unsure.contains(&i.key),
            })
            .map(|i| &i.parts);
        // A text of theirs that waits to go by email goes to the address of today.
        cards.chain(leaving).any(|p| p.tenant_alias == alias)
            || (moved && self.mail_waits_for(alias))
    }

    /// They wrote STOP. Words that only may mean it are a question first
    /// ([`Core::may_have_stopped`]).
    pub(crate) fn has_stopped(&self, alias: &str, now: u64) -> bool {
        let Some(ledger) = &self.ledger else {
            return false;
        };
        // One number or email is one person, however many entries have it (T-CN-956).
        self.same_person(alias).iter().any(|one| {
            !may_contact(ledger, one, now).unwrap_or(false) && !self.may_have_stopped(one)
        })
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
            ])
            .at(Field::Words));
        }
        let stock: Vec<(String, String)> = self
            .state
            .lists
            .stock
            .iter()
            .map(|r| (r.id.clone(), r.name.clone()))
            .collect();
        let reading = read_with(
            self.proposer.as_ref(),
            words,
            said.pasted.as_deref(),
            lang(self.language()),
            &stock,
        );
        self.state.tellings += 1;
        self.state.rest = None;
        self.state.telling = Some(Telling {
            id: format!("tell-{}", self.state.tellings),
            words: words.to_string(),
            // What it needs was there already. A list that was empty is filled until "go on".
            listed: match &reading {
                Reading::Parts { parts, .. } => self.lacks(parts, true).is_none(),
                _ => !self.state.people.is_empty(),
            },
            reading,
            change: Change::default(),
            replace: None,
            figures_ok: Vec::new(),
            figures_text: String::new(),
            message_before: None,
        });
        Ok(())
    }

    /// Puts the sentence in hand away. A second wish in it stays, to be sent with one press.
    pub(crate) fn settle_telling(&mut self) {
        let Some(telling) = self.state.telling.take() else {
            return;
        };
        let notes = match telling.reading {
            Reading::Draft(draft) => draft.notes,
            Reading::Parts { notes, .. } => notes,
            // The best guess of what to say is one press away.
            Reading::Cannot(Cannot::AskText { guess, .. }) => {
                self.state.rest = Some(guess);
                return;
            }
            Reading::Cannot(_) => return,
        };
        self.state.rest = notes.into_iter().find_map(|note| match note {
            Note::SecondWish { left } => Some(left),
            _ => None,
        });
    }

    /// What the words came to, for everyone on the list. `None` while something is missing.
    /// What the words came to, as it is now. Words that named an item while the stock list was empty
    /// are read again once the list has rows, so that the item they named is the one that is
    /// watched, and not every row.
    fn reading_now<'a>(&self, telling: &'a Telling) -> std::borrow::Cow<'a, Reading> {
        use std::borrow::Cow;
        let unresolved = matches!(
            &telling.reading,
            Reading::Parts { parts, notes }
                if matches!(&parts.when, When::Low { rows } if rows.only.is_empty())
                    && notes.contains(&Note::AllRowsWatched { named: true })
        );
        if !unresolved || self.state.lists.stock.is_empty() {
            return Cow::Borrowed(&telling.reading);
        }
        let stock: Vec<(String, String)> = (self.state.lists.stock.iter())
            .map(|r| (r.id.clone(), r.name.clone()))
            .collect();
        let again = read_with(
            self.proposer.as_ref(),
            &telling.words,
            None,
            lang(self.language()),
            &stock,
        );
        match &again {
            Reading::Parts { parts, .. } if matches!(parts.when, When::Low { .. }) => {
                Cow::Owned(again)
            }
            _ => Cow::Borrowed(&telling.reading),
        }
    }

    /// The people a reminder about a due day can be about: whoever has a monthly amount.
    fn everyone_monthly(&self) -> BTreeSet<String> {
        let all = self.state.people.iter().filter(|p| p.amount > 0);
        all.map(|p| p.alias.clone()).collect()
    }

    /// Everybody on the list whom an automation with this start can be about.
    pub(crate) fn everyone_for(&self, when: &When) -> BTreeSet<String> {
        match when {
            When::Due { .. } => self.everyone_monthly(),
            _ => self.state.people.iter().map(|p| p.alias.clone()).collect(),
        }
    }

    fn first_plan(&self, telling: &Telling) -> Option<Plan> {
        let reading = self.reading_now(telling);
        let everyone = |when: &When| self.everyone_for(when);
        let (id, parts) = match &*reading {
            Reading::Draft(draft) => draft.parts(self.language(), self.everyone_monthly())?,
            Reading::Parts { parts, .. } => {
                let mut parts = parts.clone();
                if let Whom::People { people } = &mut parts.whom {
                    *people = everyone(&parts.when);
                }
                (parts.slug().to_string(), parts)
            }
            Reading::Cannot(_) => return None,
        };
        if self.lacks(&parts, telling.listed).is_some() {
            return None;
        }
        Some(Plan {
            format: FORMAT,
            id,
            language: lang(self.language()),
            parts,
            by: None,
            figures: Vec::new(),
        })
    }

    /// The list that has to be filled in before these parts can do anything. `Some(None)` is the
    /// people list.
    fn lacks(&self, parts: &Parts, listed: bool) -> Option<Option<ListId>> {
        let nobody = self.everyone_monthly().is_empty() || !listed;
        if let When::Due { .. } = parts.when {
            return nobody.then_some(None);
        }
        let rows = match (&parts.when, &parts.what) {
            (When::Low { rows }, _) | (_, What::Draft { rows, .. }) => rows,
            _ => return None,
        };
        // A row without a limit can never be low.
        let low = matches!(parts.when, When::Low { .. });
        let mut of = self.rows(rows.list).iter();
        let there = of.any(|r| rows.has(&r.id) && (!low || r.limit.is_some()));
        (!there || !listed).then_some(Some(rows.list))
    }

    /// The owner's changes, each only where the plan has such a thing.
    fn apply(&self, plan: &mut Plan, change: &Change) -> Result<(), No> {
        let not_here = || {
            No::not_accepted([
                "This automation has no such thing to change.",
                "Otomatisasi ini tidak punya bagian itu untuk diubah.",
            ])
        };
        for (new, wanted) in [
            (change.days_before, Side::Before),
            (change.days_after, Side::After),
        ] {
            let Some(new) = new else { continue };
            match &mut plan.parts.when {
                When::Due { days, side, .. } if *side == wanted => *days = new,
                _ => return Err(not_here()),
            }
        }
        if let Some(new) = &change.weekdays {
            let When::Weekly { on } = &mut plan.parts.when else {
                return Err(not_here());
            };
            *on = new.iter().copied().collect();
        }
        if let Some(new) = change.month_day {
            let When::Monthly { on } = &mut plan.parts.when else {
                return Err(not_here());
            };
            *on = new;
        }
        if let Some(time) = &change.time {
            plan.parts.minute = minutes(time).ok_or_else(|| {
                No::not_accepted(["Write the time as 08:00.", "Tulis jamnya seperti 08:00."])
                    .at(Field::Time)
            })?;
        }
        if let Some(new) = &change.message {
            match &mut plan.parts.what {
                What::Text { message } | What::Draft { message, .. } => {
                    *message = new.trim().to_string();
                }
            }
        }
        if let Some(chosen) = &change.people {
            if chosen.iter().any(|a| self.person(a).is_none()) {
                return Err(No::changed([
                    "Somebody in this list is not on your people list any more.",
                    "Ada orang di daftar ini yang sudah tidak ada di daftar orang Anda.",
                ]));
            }
            let Whom::People { people } = &mut plan.parts.whom else {
                return Err(not_here());
            };
            *people = chosen.iter().cloned().collect();
        }
        Ok(())
    }

    /// The plan as it stands: what came of the words, with the owner's changes.
    pub(crate) fn plan_of_telling(&self, telling: &Telling) -> Result<Option<Plan>, No> {
        let Some(mut plan) = self.first_plan(telling) else {
            return Ok(None);
        };
        self.apply(&mut plan, &telling.change)?;
        // The figures that the owner wrote and said yes to stand for this text, and only for this one.
        let said = self.figures_of(&plan);
        if !said.is_empty() && said == telling.figures_ok && plan.message() == telling.figures_text
        {
            plan.figures = said;
        }
        // One id for one automation: a new version of the one it replaces, or a free one beside it.
        plan.id = self.id_for(&plan, telling);
        plan.check().map_err(not_a_plan)?;
        if self.names_somebody(&plan, plan.message()) {
            return Err(No::not_accepted([
                "The post has the name of somebody on your lists in it. Everyone can read the page, so please write it without the name.",
                "Unggahannya memuat nama orang dari daftar Anda. Semua orang bisa membaca halaman itu, jadi mohon tulis tanpa nama.",
            ])
            .at(Field::Message));
        }
        Ok(Some(plan))
    }

    /// What the plan states that Reeve cannot check: the figures of its text, and the figures that
    /// stand in the names of the people it reaches when the text has their name in it.
    fn figures_of(&self, plan: &Plan) -> Vec<String> {
        let mut said = plan.unchecked_figures();
        if plan.message().contains("{name}") {
            for person in self
                .state
                .people
                .iter()
                .filter(|p| plan.people().contains(&p.alias))
            {
                for figure in figures_in(&person.name)
                    .into_iter()
                    .filter(|f| f.kind != Figure::Number)
                {
                    if !said.contains(&figure.said) {
                        said.push(figure.said);
                    }
                }
            }
        }
        said
    }

    /// The figures and links that the owner wrote and has not said yes to yet, when they are all that
    /// stops the plan: then the owner is asked, once, and names them (KEP-24). Empty when there are
    /// none, when they were answered for this very text, or when something else is wrong with the
    /// text (a claim that BR-012 refuses): that is refused as before.
    pub(crate) fn figures_to_confirm(&self, telling: &Telling) -> Vec<String> {
        let Some(mut plan) = self.first_plan(telling) else {
            return Vec::new();
        };
        if self.apply(&mut plan, &telling.change).is_err() {
            return Vec::new();
        }
        let said = self.figures_of(&plan);
        if said.is_empty() || (said == telling.figures_ok && plan.message() == telling.figures_text)
        {
            return Vec::new();
        }
        // Only the owner's own figures are asked about. A text that came from elsewhere (a model,
        // later) keeps the figures it brought as they are: BR-012 refuses them (W6-4R-12).
        if telling.change.message.is_none() {
            let own: Vec<String> = figures_in(&telling.words)
                .into_iter()
                .map(|f| f.said)
                .collect();
            if plan.unchecked_figures().iter().any(|f| !own.contains(f)) {
                return Vec::new();
            }
        }
        plan.id = self.id_for(&plan, telling);
        plan.figures = said.clone();
        match plan.check() {
            Ok(()) | Err(PlanError::NoPeople) => said,
            Err(_) => Vec::new(),
        }
    }

    /// "Rp50.000 and www.pay.example are yours. Reeve cannot check them. Is that right?"
    pub(crate) fn figure_question(&self, telling: &Telling, t: Tongue) -> Option<Question> {
        let said = self.figures_to_confirm(telling);
        if said.is_empty() {
            return None;
        }
        let list = match said.as_slice() {
            [one] => one.clone(),
            [first @ .., last] => format!("{} {} {last}", first.join(", "), pick(t, "and", "dan")),
            [] => return None,
        };
        // A post has no places for a figure that is not the same for everybody.
        let for_all = self.first_plan(telling).is_some_and(|mut plan| {
            self.apply(&mut plan, &telling.change).is_ok() && plan.parts.whom != Whom::Page
        });
        let question = match t {
            Tongue::En => format!(
                "{list}: you wrote this. Reeve cannot check it. Is that right?{}",
                if for_all {
                    " For a figure that is not the same for everybody, use {amount} or {due_date}."
                } else {
                    ""
                }
            ),
            Tongue::Id => format!(
                "{list} ini Anda yang menulis. Reeve tidak bisa memeriksanya. Benar begitu?{}",
                if for_all {
                    " Untuk angka yang tidak sama untuk semua orang, pakai {amount} atau {due_date}."
                } else {
                    ""
                }
            ),
        };
        Some(Question {
            question,
            options: vec![
                Choice {
                    answer: "yes".into(),
                    label: pick(t, "Yes, that is right", "Ya, benar begitu").into(),
                    recommended: false,
                },
                Choice {
                    answer: "no".into(),
                    label: if telling.message_before.is_some() {
                        pick(
                            t,
                            "No, use the text from before",
                            "Tidak, pakai teks sebelumnya",
                        )
                    } else {
                        pick(t, "No, leave it", "Tidak, tinggalkan")
                    }
                    .into(),
                    recommended: false,
                },
            ],
            can_write: false,
        })
    }

    /// What the card says of the figures the owner wrote: they stand unchecked.
    pub(crate) fn figures_line(plan: &Plan, t: Tongue) -> Option<String> {
        (!plan.figures.is_empty()).then(|| {
            let list = plan.figures.join(", ");
            pick(
                t,
                &format!("You wrote this, Reeve did not check it: {list}"),
                &format!("Anda yang menulis, tidak diperiksa Reeve: {list}"),
            )
            .to_string()
        })
    }

    /// Why words that are not for people cannot be made into a plan, in plain words, or `None`.
    fn why_not(&self, telling: &Telling, t: Tongue) -> Option<String> {
        let nothing = pick(t, "Nothing was set up.", "Belum ada yang disiapkan.");
        let Err(no) = self.plan_of_telling(telling) else {
            return None;
        };
        let mut why = no.message.get(lang(t)).to_string();
        // The words of a claim are for a reminder; a post on the page has its own.
        if let Some(mut plan) = self.first_plan(telling) {
            let claim = self.apply(&mut plan, &telling.change).is_ok()
                && plan.parts.whom == Whom::Page
                && plan.check().err() == Some(PlanError::Claim);
            if claim {
                why = pick(
                    t,
                    "A post on your page may not name an amount, a discount, a percentage, something free with a purchase, a link, or say that it is the best or number one: Reeve cannot check that. Write it again without it.",
                    "Unggahan di halaman Anda tidak boleh menyebut jumlah, diskon, persentase, sesuatu yang gratis dengan pembelian, tautan, atau bilang yang terbaik atau nomor satu: Reeve tidak bisa memeriksanya. Tulis lagi tanpa itu.",
                )
                .to_string();
            }
        }
        Some(format!("{why} {nothing}"))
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
        // Own words for a question come with T-WF-957.
        if said.text.is_some() {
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
            self.settle_telling();
            return Ok(());
        }
        if waits.is_some() {
            return Err(No::changed([
                "The approval for this is already in your decision inbox. Answer it there.",
                "Persetujuannya sudah ada di kotak keputusan Anda. Jawab di sana.",
            ]));
        }
        let mut next = telling.clone();
        let figures = self.figure_question(&telling, Tongue::En);
        let time = self.plan_of_telling(&telling).ok().flatten();
        let time = time.and_then(|plan| self.time_question(&plan, Tongue::En));
        if let (Some(answer), Some(question)) = (&said.answer, &figures) {
            if !question.options.iter().any(|o| o.answer == *answer) {
                return Err(No::not_accepted([
                    "That is not one of the answers.",
                    "Itu bukan salah satu jawabannya.",
                ]));
            }
            if answer == "no" {
                // After a change of the text, back to the proposal with the text from before it.
                // Only words told for the first time are put away.
                let Some(before) = &telling.message_before else {
                    self.settle_telling();
                    return Ok(());
                };
                next.change.message = before.first().cloned();
                next.message_before = None;
            } else {
                next.message_before = None;
                next.figures_ok = self.figures_to_confirm(&telling);
                next.figures_text = self
                    .first_plan(&telling)
                    .and_then(|mut plan| {
                        self.apply(&mut plan, &telling.change).ok()?;
                        Some(plan.message().to_string())
                    })
                    .unwrap_or_default();
            }
        } else if let (Some(answer), Some(question)) = (&said.answer, &time) {
            if !question.options.iter().any(|o| o.answer == *answer) {
                return Err(No::not_accepted([
                    "That is not one of the answers.",
                    "Itu bukan salah satu jawabannya.",
                ]));
            }
            next.change.time = Some(answer.clone());
        } else if let Some(answer) = &said.answer {
            match &mut next.reading {
                Reading::Draft(draft) if draft.question(Tongue::En).is_some() => {
                    fill_in(draft, answer)?;
                }
                // Not a question about a missing part: the one about the automation it doubles.
                Reading::Draft(_) | Reading::Parts { .. } => {
                    next.replace = Some(self.answer_replace(&telling, answer)?);
                }
                Reading::Cannot(_) => return Err(No::changed(NO_QUESTION)),
            }
        }
        if said.go_on {
            next.listed = true;
            let parts = match &next.reading {
                Reading::Draft(_) => None,
                Reading::Parts { parts, .. } => Some(parts),
                Reading::Cannot(_) => return Err(No::changed(NO_QUESTION)),
            };
            let lacks = match parts {
                Some(parts) => self.lacks(parts, true),
                None => self.state.people.is_empty().then_some(None),
            };
            match lacks {
                None => {}
                Some(None) => {
                    return Err(No::not_accepted([
                        "Add at least one person first.",
                        "Tambahkan minimal satu orang dulu.",
                    ]))
                }
                Some(Some(ListId::Stock)) => {
                    return Err(No::not_accepted([
                        "Add it to your stock list first, with the number at which there is too little.",
                        "Tambahkan dulu ke daftar stok, dengan angka saat jumlahnya sudah terlalu sedikit.",
                    ]))
                }
                Some(Some(ListId::Pay)) => {
                    return Err(No::not_accepted([
                        "Add at least one person to your pay list first.",
                        "Tambahkan minimal satu orang ke daftar gaji dulu.",
                    ]))
                }
            }
        }
        if let Some(change) = &said.change {
            if self.first_plan(&telling).is_none() {
                return Err(No::changed([
                    "There is no proposal to change yet.",
                    "Belum ada usulan untuk diubah.",
                ]));
            }
            let c = change.clone();
            if c.message.is_some() {
                next.message_before = Some(telling.change.message.iter().cloned().collect());
            }
            next.change = Change {
                days_before: c.days_before.or(next.change.days_before),
                days_after: c.days_after.or(next.change.days_after),
                weekdays: c.weekdays.or(next.change.weekdays),
                month_day: c.month_day.or(next.change.month_day),
                time: c.time.or(next.change.time),
                message: c.message.or(next.change.message),
                people: c.people.or(next.change.people),
            };
            let before = self.rival_ids(&telling)?;
            // A text with a figure of the owner's is asked about, not refused.
            let plan = if self.figures_to_confirm(&next).is_empty() {
                self.plan_of_telling(&next)?
            } else {
                None
            };
            if let (Some(_), Some(plan)) = (&change.time, &plan) {
                self.fits_the_hours(plan)?;
                self.fits_the_link(plan)?;
            }
            // Another list may double other automations: then the owner is asked again.
            if plan.is_some() && before != self.rival_ids(&next)? {
                next.replace = None;
            }
        }
        if said.this_is_it {
            let plan = self
                .plan_of_telling(&next)?
                .ok_or_else(|| No::changed(["There is no proposal yet.", "Belum ada usulan."]))?;
            self.fits_the_hours(&plan)?;
            self.fits_the_link(&plan)?;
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
        let plan = &plan.sent_by(self.channel.id);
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
        let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
        append_audit(
            ledger,
            &self.scanner,
            &AuditResult {
                at: &wib_timestamp(now as i64),
                run_id: &format!("check-{}", short_id(frozen.hash(), 12)),
                version_hash: frozen.hash(),
                passed: true,
                score: 100,
                counts: Some((checked.planted, checked.caught)),
                suite_version: Some(SUITE),
            },
        )
        .map_err(|e| No::stopped_by(&e))?;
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
                owed: Vec::new(),
                fresh: Vec::new(),
                taking: Vec::new(),
                looked_until: now,
                told: BTreeSet::new(),
                trust: Default::default(),
                time_asked: false,
                who_paid: None,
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
            guess: None,
        };
        let reading = self.reading_now(telling);
        let (question, notes) = match &*reading {
            Reading::Draft(draft) => (draft.question(t), &draft.notes),
            Reading::Parts { notes, .. } => (None, notes),
            Reading::Cannot(why) => {
                view.message = why.message(t);
                if let Cannot::AskText { guess, .. } = why {
                    view.guess = Some(guess.clone());
                }
                return Some(view);
            }
        };
        if let Some(question) = question {
            view.step = TellStep::Question;
            view.message = pick(t, "One question first.", "Satu pertanyaan dulu.").into();
            view.question = Some(question);
            return Some(view);
        }
        if waiting.is_none() {
            if let Some(question) = self.figure_question(telling, t) {
                view.step = TellStep::Question;
                view.message = pick(t, "One question first.", "Satu pertanyaan dulu.").into();
                view.question = Some(question);
                return Some(view);
            }
        }
        let plan = match waiting.and_then(|a| a.waiting.as_ref()) {
            Some(w) => w.version.plan(),
            None => self.plan_of_telling(telling).ok().flatten(),
        };
        let Some(plan) = plan else {
            if let Reading::Parts { parts, .. } = &*reading {
                if let Some(Some(list)) = self.lacks(parts, telling.listed) {
                    view.step = TellStep::NeedsList;
                    view.list = Some(list);
                    view.message = match list {
                        ListId::Stock => pick(
                            t,
                            "How many are there now, and at which number is it too little? Add it to your stock list.",
                            "Berapa jumlahnya sekarang, dan di angka berapa dianggap terlalu sedikit? Tambahkan ke daftar stok Anda.",
                        ),
                        ListId::Pay => pick(
                            t,
                            "Who works for you, and what do they get each month? Add them to your pay list.",
                            "Siapa yang bekerja untuk Anda, dan berapa gajinya sebulan? Tambahkan ke daftar gaji Anda.",
                        ),
                    }
                    .into();
                    return Some(view);
                }
            }
            // A post or a notice has nobody to add. If it cannot be set up, the reason is the answer.
            if let Reading::Parts { parts, .. } = &*reading {
                if !matches!(parts.whom, Whom::People { .. }) {
                    if let Some(why) = self.why_not(telling, t) {
                        view.message = why;
                        return Some(view);
                    }
                }
            }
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
        if let (None, Some(question)) = (waiting, self.time_question(&plan, t)) {
            view.step = TellStep::Question;
            view.message = pick(t, "One question first.", "Satu pertanyaan dulu.").into();
            view.question = Some(question);
            return Some(view);
        }
        if waiting.is_none() && telling.replace.is_none() {
            let rivals = self.rivals(&plan, &telling.id);
            if !rivals.is_empty() {
                view.step = TellStep::Question;
                view.message = pick(t, "One question first.", "Satu pertanyaan dulu.").into();
                view.question = Some(Core::replace_question(&rivals, t));
                return Some(view);
            }
        }
        let texted = telling.change.message.is_some();
        view.proposal = Some(self.proposal(&plan, notes, texted, t));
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

    /// The goal in one line. A kind from the table has words of its own.
    fn goal(&self, plan: &Plan, t: Tongue) -> String {
        let kind = KINDS.iter().find(|i| match &plan.parts.when {
            When::Due { thing, side, .. } => {
                *side == Side::Before && plan.parts.place == Place::Chat && *thing == i.kind.thing()
            }
            _ => false,
        });
        match (kind, &plan.parts.when) {
            (Some(info), When::Due { days, .. }) => {
                info.goal.get(t).replace("{when}", &days_phrase(*days, t))
            }
            _ => format!("{}.", say::what_it_does(plan, t)),
        }
    }

    fn proposal(&self, plan: &Plan, notes: &[Note], texted: bool, t: Tongue) -> Proposal {
        let now = self.now().unwrap_or_default();
        let first = plan.people().iter().find_map(|a| self.person(a));
        // Once the owner has changed the text, what was said about the old one is not true any more.
        let notes: Vec<&Note> = notes
            .iter()
            .filter(|n| !(texted && matches!(n, Note::Unused { .. } | Note::TextAsSaid)))
            .collect();
        let offers: Vec<crate::api::TextOffer> = notes
            .iter()
            .filter_map(|n| match n {
                Note::Unused {
                    words,
                    with: Some(with),
                } if with.as_str() != plan.message() => Some(crate::api::TextOffer {
                    label: format!(
                        "{} {words}",
                        pick(t, "Use these words too:", "Pakai kata-kata ini juga:")
                    ),
                    message: with.clone(),
                }),
                _ => None,
            })
            .collect();
        let mut notes: Vec<String> = notes.iter().map(|n| n.text(t)).collect();
        let schedule = plan.parts.when.schedule(plan.parts.minute, t);
        notes.extend(Core::figures_line(plan, t));
        notes.extend(self.rival_notes(plan, t));
        notes.extend(self.may_mean_somebody(plan, t));
        for a in plan.people() {
            let Some(p) = self.person(a) else { continue };
            if let Some(due) = plan.before_they_came(p, now) {
                notes.push(match t {
                    Tongue::En => format!(
                        "{} was before you added {}, so Reeve starts with the next due date.",
                        crate::plan::day_words(due, reeve_verify::Lang::English),
                        p.name
                    ),
                    Tongue::Id => format!(
                        "{} sebelum Anda menambahkan {}, jadi Reeve mulai dari jatuh tempo berikutnya.",
                        crate::plan::day_words(due, reeve_verify::Lang::Indonesian),
                        p.name
                    ),
                });
            }
        }
        Proposal {
            name: plan.parts.name.get(lang(t)).into(),
            goal: self.goal(plan, t),
            does_alone: say::does_alone(plan, t),
            asks_first: say::asks_first(plan, t),
            never_does: say::never_does(plan, t),
            days_before: match schedule.kind {
                ScheduleKind::BeforeDue => schedule.days.unwrap_or(0),
                _ => 0,
            },
            time: format!(
                "{:02}:{:02}",
                plan.parts.minute / 60,
                plan.parts.minute % 60
            ),
            message: plan.message().to_string(),
            // The first text it would really make, so that it is the one of the first time shown;
            // else the words as they are for the first person.
            message_example: {
                let until = now + 62 * 86_400;
                let run = self.moments(plan, now, until).into_iter().next();
                let text = run
                    .and_then(|(_, items)| items.into_iter().next())
                    .map(|i| i.text);
                match (text, first) {
                    (Some(text), _) => text,
                    (None, Some(p)) => {
                        let due = match &plan.parts.when {
                            When::Due { side, .. } if *side == Side::After => {
                                Core::last_due(p, now)
                            }
                            _ => None,
                        };
                        plan.text_for(p, due.unwrap_or(Core::next_due(p.due_day, now)))
                    }
                    (None, None) => plan.message().to_string(),
                }
            },
            people: plan.people().iter().map(|a| self.who(a, t)).collect(),
            first_run: self.next_shown(plan, now).map(|at| moment(at, t)),
            cost: "Rp0".into(),
            notes,
            schedule,
            place: plan.parts.place,
            draft: matches!(plan.parts.what, What::Draft { .. }),
            fields: plan.parts.places().iter().map(|p| p.to_string()).collect(),
            offers,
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
                let why = Both::new("The automation was stopped", "Otomatisasi dihentikan");
                let back =
                    self.take_back(now, |p, _| p.workflow_id == id, why.clone(), Back::Off)?
                        + self.drop_notes(id, &why, now)?;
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
                        en: format!(
                            "Stopped. Nothing more is sent; {n} waiting {} taken back.",
                            if n == 1 { "message was" } else { "messages were" }
                        ),
                        id: format!("Dihentikan. Tidak ada lagi yang dikirim; {n} pesan yang menunggu dibatalkan."),
                    },
                })
            }
            AutomationAction::AskAgain => {
                self.ask_from_now_on(&crate::trust::Who::Automation(id.into()), now)
            }
            AutomationAction::IncludeEveryone => {
                let mut plan = version.plan().ok_or_else(No::not_here)?;
                let everyone = self.everyone_for(&plan.parts.when);
                if plan.people().is_empty() || everyone == *plan.people() {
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
            let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
            pause(ledger, &self.scanner, Some(now), Role::Owner).map_err(|e| No::stopped_by(&e))?;
            return Ok(if self.by_hand() {
                Both::new(
                    "Everything is paused. Nothing new starts and no message is prepared.",
                    "Semua dijeda. Tidak ada yang mulai dan tidak ada pesan yang disiapkan.",
                )
            } else {
                Both::new(
                    "Everything is paused. Nothing new starts or leaves.",
                    "Semua dijeda. Tidak ada yang mulai atau terkirim.",
                )
            });
        }
        let owner = self.check_code(code)?;
        let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
        let passkey = PasskeyRecord {
            credential_id: owner.credential_id(),
        };
        resume(ledger, &self.scanner, Some(now), Role::Owner, Some(passkey))
            .map_err(|e| No::stopped_by(&e))?;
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
        // Also after the ten minutes, when a pause holds it: it has not left.
        if !matches!(item.status, ItemStatus::Staged | ItemStatus::Failed) {
            return Err(No::changed([
                "Too late: this message has left or was already taken back.",
                "Terlambat: pesan ini sudah terkirim atau sudah dibatalkan.",
            ]));
        }
        let item = item.clone();
        // First, so that a program that ends here asks more and not less.
        let run = self.run_of_message(&item).unwrap_or_default();
        let whose = self.who_ran(&run);
        let alone = whose.iter().any(|w| self.level_of(w) > Level::Ask);
        self.setback(&whose, &run, RunOutcome::Undo, now)?;
        // They take these words back, not the question.
        let reply = self.reply_in(&item).map(Reply::without_words);
        self.end_message(&item, "undo", now)?;
        self.back_to_asking(now)?;
        let name = self.names(&alias);
        self.tell(
            now,
            Both {
                en: format!("You took back the message to {}", name.en),
                id: format!("Anda membatalkan pesan ke {}", name.id),
            },
        );
        let reopened = match reply {
            Some(reply) => self.open_again(reply, now)?,
            None => false,
        };
        if alias == PAGE {
            return Ok(Both::new(
                "Taken back. Nothing is posted.",
                "Dibatalkan. Tidak ada yang dipasang.",
            ));
        }
        let name = name.en;
        let (en, id) = if alone { ASKS_AGAIN } else { ("", "") };
        let (gets, dapat) = if reopened {
            (
                format!("The question of {name} is open again."),
                format!("Pertanyaan {name} terbuka lagi."),
            )
        } else {
            (
                format!("{name} gets nothing."),
                format!("{name} tidak menerima apa pun."),
            )
        };
        Ok(Both {
            en: format!("Taken back. {gets} {en}").trim().into(),
            id: format!("Dibatalkan. {dapat} {id}").trim().into(),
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
            .map_err(|e| No::stopped_by(&e))?;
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
        Some(Missing::Time) => {
            let hm = answer.split_once(':').and_then(|(h, m)| {
                Some(Hm {
                    hour: h.parse().ok()?,
                    minute: m.parse().ok()?,
                })
            });
            if let Some(hm) = hm {
                draft.time_choice = None;
                draft.time = if hm.secs() < Hm::EARLIEST.secs() {
                    draft.notes.push(Note::EarlyTimeMoved);
                    Hm::EARLIEST
                } else {
                    hm
                };
            }
        }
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
