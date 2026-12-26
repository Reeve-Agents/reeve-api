//! T-PL-750 (INC-10, KEP-39): the money that has not come in yet. Who owes what, since when, for
//! services, trips, work for a brand, orders made before, rent. One person can owe several things,
//! each with its own day. Money comes in parts, a person can name a day, and a person can say that
//! it is wrong. Only the owner writes any of it: Reeve collects nothing and holds no money.
//!
//! What it is for and the name of the person stay in the state and on the screens. A receipt holds
//! the code of the person, the id and a hash of the figures.
//! Design: `docs/06-design/engine/book-and-trials.md`, rows: `docs/06-design/delivery/INC-10-backlog.md`.

use crate::api::{
    AddPromise, ChangePromise, ErrorCode, Field, PromiseDone, PromiseKind, PromisePart, PromiseRow,
    PromiseState, Promises, Tongue,
};
use crate::bills::UNDO_SECS;
use crate::core::Core;
use crate::owner::{plain_line, MAX_AMOUNT, MAX_PEOPLE};
use crate::plan::{Both, Person};
use crate::state::No;
use crate::words::{both, day, lang, pick, start_of};
use reeve_api::requests::wib_timestamp;
use reeve_control::cost_card::rupiah;
use reeve_control::schedule::{days_from_civil, wib_day, Date};
use reeve_control::supplier_bill::valid;
use reeve_receipts::{append_checked, sha256_hex, short_id, Body, DecisionBody};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub(crate) const MAX_WHAT: usize = 80;
/// Things that are open at one time. Paid and given up ones do not count.
pub(crate) const MAX_OPEN: usize = 2_000;
/// How many paid and given up things the view shows, the newest first.
const SHOWN_CLOSED: usize = 50;
/// A day may be this far back or ahead, so that a wrong year is seen.
const FAR: i64 = 3 * 366;

/// Something one person owes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Promise {
    /// `promise-1`. Never given twice.
    pub id: String,
    /// The code of the person.
    pub person: String,
    pub what: String,
    pub kind: PromiseKind,
    /// Whole rupiah.
    pub amount: u64,
    pub due: Date,
    /// The day the person named. Nobody is reminded before it is over.
    #[serde(default)]
    pub promised: Option<Date>,
    #[serde(default)]
    pub parts: Vec<Part>,
    #[serde(default)]
    pub mark: Option<Mark>,
    /// When it was disputed: from, and until the owner decided. The days it is open do not run
    /// meanwhile (`came_after.rs`).
    #[serde(default)]
    pub disputes: Vec<(Date, Option<Date>)>,
    /// The monthly amount of somebody on the people list (`month_due.rs`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub month: bool,
    /// Unix seconds when it was written down.
    pub added: u64,
}

/// What the owner said about it, beside the money.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mark {
    /// The person says it is wrong, and the owner has not decided.
    Disputed,
    /// The owner lets it go.
    GivenUp,
}

/// Money that came.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub id: u32,
    pub amount: u64,
    /// The day it came, as the owner says it.
    pub day: Date,
    /// Unix seconds when the owner wrote it down.
    pub at: u64,
    #[serde(default)]
    pub taken_back: bool,
    /// Reeve wrote it down as "the rest", from a mark that says all of it is paid. The owner typed no
    /// amount. It goes when the mark goes; what the owner wrote stays.
    #[serde(default)]
    pub by_mark: bool,
    /// The name of the person when it was written down, so that a month that is over keeps its
    /// words when the name is changed later. `None`: before this was kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub named: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct PromiseBook {
    pub promises: Vec<Promise>,
    /// How many ids were given.
    pub given: u32,
    /// The last day on which the owner answered "has it come in?" (`came_in.rs`).
    pub answered: Option<Date>,
    /// How many receipts of this list the state knows. `None`: from before they were counted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steps: Option<u32>,
    /// People with a receipt here that the list does not know: money may have come in from them. No
    /// text about money goes to them until the owner has looked (T-VF-975).
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub look_first: BTreeSet<String>,
}

pub(crate) const LOOK_FIRST: [&str; 2] = [
    "Money may have come in from them that is not written down. Look at this first.",
    "Ada uang yang mungkin sudah masuk dan belum tercatat, lihat dulu.",
];

impl Promise {
    pub fn came(&self) -> u64 {
        let parts = self.parts.iter().filter(|p| !p.taken_back);
        parts.map(|p| p.amount).sum()
    }

    /// What has not come in yet. Nothing for what the owner let go.
    pub fn open(&self) -> u64 {
        match self.mark {
            Some(Mark::GivenUp) => 0,
            _ => self.amount.saturating_sub(self.came()),
        }
    }

    /// The dispute that runs, if one does, is over.
    fn decided(&mut self, today: Date) {
        if let Some((_, until @ None)) = self.disputes.last_mut() {
            *until = Some(today);
        }
    }

    pub fn state(&self) -> PromiseState {
        match self.mark {
            Some(Mark::GivenUp) => PromiseState::GivenUp,
            _ if self.open() == 0 => PromiseState::Paid,
            Some(Mark::Disputed) => PromiseState::Disputed,
            None => PromiseState::Open,
        }
    }
}

pub(crate) fn same_words(a: &str, b: &str) -> bool {
    let words = |s: &str| {
        s.split_whitespace()
            .map(str::to_lowercase)
            .collect::<Vec<_>>()
    };
    words(a) == words(b)
}

/// "2027-03-05".
pub(crate) fn date_of(text: &str) -> Option<Date> {
    let mut parts = text.splitn(3, '-').map(str::parse::<u32>);
    let mut next = || parts.next()?.ok();
    let (year, month, day) = (next()?, next()?, next()?);
    valid(i64::from(year), month, day)
}

pub(crate) fn near(date: Date, today: Date) -> bool {
    (days_from_civil(date) - days_from_civil(today)).abs() <= FAR
}

fn no_such_day() -> No {
    No::not_accepted([
        "Write the day with its month and year, at most three years from now.",
        "Tulis tanggal dengan bulan dan tahunnya, paling jauh tiga tahun dari sekarang.",
    ])
    .at(Field::Day)
}

fn a_day(text: &str, today: Date) -> Result<Date, No> {
    date_of(text)
        .filter(|d| near(*d, today))
        .ok_or_else(no_such_day)
}

fn an_amount(amount: u64) -> Result<u64, No> {
    if (1..=MAX_AMOUNT).contains(&amount) {
        return Ok(amount);
    }
    Err(No::not_accepted([
        "Write the amount in whole rupiah, more than 0.",
        "Tulis jumlahnya dalam rupiah bulat, lebih dari 0.",
    ])
    .at(Field::Amount))
}

fn a_thing(what: &str) -> Result<String, No> {
    plain_line(what, MAX_WHAT).ok_or_else(|| {
        No::not_accepted([
            "Write what it is for, in at most 80 letters.",
            "Tulis untuk apa, paling banyak 80 huruf.",
        ])
        .at(Field::What)
    })
}

pub(crate) fn kind_words(kind: PromiseKind, t: Tongue) -> &'static str {
    match kind {
        PromiseKind::Service => pick(t, "Service", "Jasa"),
        PromiseKind::Trip => pick(t, "Trip", "Trip"),
        PromiseKind::Brand => pick(t, "Work for a brand", "Kerja sama merek"),
        PromiseKind::Preorder => pick(t, "Ordered before", "Pesanan PO"),
        PromiseKind::Rent => pick(t, "Rent", "Sewa"),
        PromiseKind::Other => pick(t, "Other", "Lainnya"),
    }
}

/// "12 days late", "today", "in 3 days".
fn due_words(due: Date, today: Date, t: Tongue) -> String {
    match days_from_civil(due) - days_from_civil(today) {
        0 => pick(t, "today", "hari ini").into(),
        1 => pick(t, "tomorrow", "besok").into(),
        -1 => pick(t, "1 day late", "telat 1 hari").into(),
        n if n < 0 => match t {
            Tongue::En => format!("{} days late", -n),
            Tongue::Id => format!("telat {} hari", -n),
        },
        n => match t {
            Tongue::En => format!("in {n} days"),
            Tongue::Id => format!("{n} hari lagi"),
        },
    }
}

fn state_words(p: &Promise, t: Tongue) -> &'static str {
    match p.state() {
        PromiseState::Open if p.came() > 0 => pick(t, "A part came in", "Baru masuk sebagian"),
        PromiseState::Open => pick(t, "Not in yet", "Belum masuk"),
        PromiseState::Disputed => pick(
            t,
            "They say it is wrong. No message names it until you decide.",
            "Katanya tidak benar. Tidak ada pesan yang menyebut ini sampai Anda memutuskan.",
        ),
        PromiseState::Paid => pick(t, "All of it came in", "Sudah masuk semua"),
        PromiseState::GivenUp => pick(t, "You let it go", "Anda melepasnya"),
    }
}

impl Core {
    /// Everything on the list, what is open first and the oldest day on top.
    pub fn promises_view(&self, t: Tongue) -> Promises {
        let now = self.now().unwrap_or_default();
        let today = wib_day(now).0;
        let all = &self.state.promises.promises;
        let (mut open, mut closed): (Vec<&Promise>, Vec<&Promise>) =
            all.iter().partition(|p| p.open() > 0);
        open.sort_by_key(|p| (p.due, p.added));
        closed.sort_by_key(|p| std::cmp::Reverse(p.parts.last().map_or(p.added, |l| l.at)));
        let people: BTreeSet<&str> = open.iter().map(|p| p.person.as_str()).collect();
        let sum: u64 = open.iter().map(|p| p.open()).sum();
        let late: u64 = open
            .iter()
            .filter(|p| p.due < today)
            .map(|p| p.open())
            .sum();
        let resting = self.resting(None, now);
        let row = |p: &&Promise| {
            let mut row = self.promise_row(p, today, now, t);
            // Somebody with the same number got a text: the owner reads why this one waits.
            let rest = resting
                .get(&p.person)
                .filter(|_| p.open() > 0 && p.due <= today);
            let other = rest.filter(|r| self.rest_of_other(&p.person, **r));
            let words = other.map(|r| self.rest_words(&p.person, *r));
            row.waits = row.waits.or(words.map(|w| w.get(lang(t)).into()));
            row
        };
        Promises {
            revision: self.state.revision,
            people: people.len() as u32,
            open: sum,
            open_text: match people.len() {
                0 => pick(
                    t,
                    "Nothing on this list is still to come in.",
                    "Tidak ada yang belum masuk di daftar ini.",
                )
                .into(),
                1 => format!(
                    "{} {}",
                    rupiah(sum, lang(t)),
                    pick(
                        t,
                        "is not in yet, from 1 person.",
                        "belum masuk, dari 1 orang."
                    )
                ),
                n => match t {
                    Tongue::En => {
                        format!("{} is not in yet, from {n} people.", rupiah(sum, lang(t)))
                    }
                    Tongue::Id => format!("{} belum masuk, dari {n} orang.", rupiah(sum, lang(t))),
                },
            },
            late,
            late_text: rupiah(late, lang(t)),
            rows: open.iter().map(row).collect(),
            closed: closed.iter().take(SHOWN_CLOSED).map(row).collect(),
            ask: self.came_in_question(now, t),
            texts: self.promise_texts(now, t),
            says: pick(
                t,
                "Reeve collects nothing and holds no money. People pay you, and you tell Reeve.",
                "Reeve tidak menagih sendiri dan tidak memegang uang. Orang membayar ke Anda, lalu Anda memberi tahu Reeve.",
            )
            .into(),
        }
    }

    pub(crate) fn promise_row(&self, p: &Promise, today: Date, now: u64, t: Tongue) -> PromiseRow {
        let look = p.open() > 0 && self.state.promises.look_first.contains(&p.person);
        PromiseRow {
            id: p.id.clone(),
            person: p.person.clone(),
            name: self.no_code(self.name_of(&p.person), t),
            what: p.what.clone(),
            kind: p.kind,
            kind_words: kind_words(p.kind, t).into(),
            amount: p.amount,
            amount_text: rupiah(p.amount, lang(t)),
            open: p.open(),
            open_text: rupiah(p.open(), lang(t)),
            due: p.due.to_string(),
            due_words: (p.open() > 0).then(|| due_words(p.due, today, t)),
            late: p.open() > 0 && p.due < today,
            promised: p.promised.map(|d| d.to_string()),
            promised_words: p.promised.filter(|_| p.open() > 0).map(|d| {
                format!(
                    "{} {}",
                    pick(t, "Says they pay on", "Janji bayar"),
                    day(start_of(d), t).text
                )
            }),
            state: p.state(),
            state_words: state_words(p, t).into(),
            text: self.last_text(p, t),
            monthly: p.month,
            waits: if look {
                Some(pick(t, LOOK_FIRST[0], LOOK_FIRST[1]).into())
            } else {
                self.why_it_waits(p, now).map(|w| w.get(lang(t)).into())
            },
            look,
            parts: p
                .parts
                .iter()
                .map(|x| PromisePart {
                    id: x.id,
                    date: x.day.to_string(),
                    amount: x.amount,
                    amount_text: rupiah(x.amount, lang(t)),
                    taken_back: x.taken_back,
                    can_take_back: !x.taken_back && now < x.at + UNDO_SECS,
                })
                .collect(),
        }
    }

    /// What this person still owes. Whoever owes something stays on the list.
    pub(crate) fn owes_promises(&self, alias: &str) -> u64 {
        let all = self.state.promises.promises.iter();
        all.filter(|p| p.person == alias && self.counts_for_leaving(p))
            .map(Promise::open)
            .sum()
    }

    /// Writes down that somebody owes something. A new name comes on the people list, without a
    /// monthly amount.
    pub fn promise_add(
        &mut self,
        new: &AddPromise,
        t: Tongue,
        now: u64,
    ) -> Result<PromiseDone, No> {
        self.must_be_set_up()?;
        let today = wib_day(now).0;
        let what = a_thing(&new.what)?;
        let amount = an_amount(new.amount)?;
        let due = a_day(&new.due, today)?;
        let open = self.state.promises.promises.iter();
        if open.filter(|p| p.open() > 0).count() >= MAX_OPEN {
            return Err(No::not_accepted([
                "The list is full: this version holds 2,000 things that are open.",
                "Daftar penuh: versi ini memuat 2.000 hal yang belum selesai.",
            ]));
        }
        let person = self.whose_promise(new)?;
        if let Whose::Known(alias) = &person {
            let mut all = self.state.promises.promises.iter();
            let same = |p: &Promise| {
                (&p.person, p.amount, p.due) == (alias, amount, due)
                    && same_words(&p.what, &what)
                    && p.mark != Some(Mark::GivenUp)
            };
            if !new.again && all.any(same) {
                return Err(No::new(
                    ErrorCode::Changed,
                    [
                        "The same thing is already on the list: this person, this amount and this day.",
                        "Hal yang sama sudah ada di daftar: orang, jumlah, dan tanggalnya sama.",
                    ],
                    [
                        "Say that it is a second one, or leave it.",
                        "Katakan bahwa ini yang kedua, atau biarkan saja.",
                    ],
                ));
            }
        }
        let alias = match person {
            Whose::Known(alias) => alias,
            Whose::New(name) => self.put_on_list(name, 1, 0, now),
        };
        let id = self.write_promise(&alias, what, new.kind, amount, due, now)?;
        let name = self.name_of(&alias);
        let message = both(|t| {
            let amount = rupiah(amount, lang(t));
            match t {
                Tongue::En => format!("Written down: {name}, {amount}."),
                Tongue::Id => format!("Tercatat: {name}, {amount}."),
            }
        });
        Ok(self.promise_done(&id, &alias, &message, t))
    }

    /// Everything was checked before. The receipt first, then the list.
    pub(crate) fn write_promise(
        &mut self,
        alias: &str,
        what: String,
        kind: PromiseKind,
        amount: u64,
        due: Date,
        now: u64,
    ) -> Result<String, No> {
        let given = self.state.promises.given + 1;
        let id = format!("promise-{given}");
        let figures = format!("{id}|{alias}|{amount}|{due}");
        self.promise_receipt(&id, alias, &figures, "promise_added", now)?;
        self.state.promises.given = given;
        self.state.promises.promises.push(Promise {
            id: id.clone(),
            person: alias.into(),
            what,
            kind,
            amount,
            due,
            promised: None,
            parts: Vec::new(),
            mark: None,
            disputes: Vec::new(),
            month: false,
            added: now,
        });
        Ok(id)
    }

    fn whose_promise(&self, new: &AddPromise) -> Result<Whose, No> {
        match (&new.person, &new.name) {
            (Some(alias), None) => {
                let known = self.person(alias).ok_or_else(No::not_here)?;
                Ok(Whose::Known(known.alias.clone()))
            }
            (None, Some(name)) => {
                let name = self.check_name(name)?;
                let mut all = self.state.people.iter();
                let same = |p: &Person| same_words(&p.name, &name);
                if !new.somebody_else && all.any(same) {
                    return Err(No::new(
                        ErrorCode::Changed,
                        [
                            "Somebody with this name is on your list.",
                            "Nama ini sudah ada di daftar Anda.",
                        ],
                        [
                            "Choose them, or say that this is somebody else.",
                            "Pilih orangnya, atau katakan bahwa ini orang lain.",
                        ],
                    ));
                }
                if self.state.people.len() >= MAX_PEOPLE {
                    return Err(No::not_accepted([
                        "The list is full: this version holds 500 people.",
                        "Daftar penuh: versi ini memuat 500 orang.",
                    ]));
                }
                Ok(Whose::New(name))
            }
            _ => Err(No::not_accepted([
                "Choose somebody from your list, or write a new name.",
                "Pilih orang dari daftar Anda, atau tulis nama baru.",
            ])
            .at(Field::Name)),
        }
    }

    /// One thing the owner says about a promise.
    pub fn promise_change(
        &mut self,
        id: &str,
        new: &ChangePromise,
        t: Tongue,
        now: u64,
    ) -> Result<PromiseDone, No> {
        self.must_be_set_up()?;
        let all = &self.state.promises.promises;
        let n = all
            .iter()
            .position(|p| p.id == id)
            .ok_or_else(No::not_here)?;
        let correction = new.what.is_some()
            || new.kind.is_some()
            || new.amount.is_some()
            || new.due.is_some()
            || new.person.is_some();
        if new.looked == Some(true)
            && *new
                == (ChangePromise {
                    looked: Some(true),
                    ..Default::default()
                })
        {
            let p = all[n].clone();
            return self.looked_at(&p, t, now);
        }
        let said = [
            new.came.is_some(),
            new.take_back.is_some(),
            new.promised.is_some(),
            new.disputed.is_some(),
            new.given_up.is_some(),
            correction,
        ];
        if said.into_iter().filter(|s| *s).count() != 1 || (new.came_on.is_some() && !said[0]) {
            return Err(No::not_accepted([
                "Say one thing at a time: money that came, a day they named, that it is wrong, that you let it go, or a correction.",
                "Katakan satu hal sekali: uang yang masuk, janji tanggal, tidak benar, dilepas, atau perbaikan.",
            ]));
        }
        let mut p = all[n].clone();
        if p.month && correction {
            return Err(No::changed([
                "This is a monthly amount. Change it on the people list.",
                "Ini tagihan bulanan. Ubah di daftar orang.",
            ]));
        }
        let today = wib_day(now).0;
        let message = if let Some(amount) = new.came {
            let same = p
                .parts
                .iter()
                .filter(|x| x.amount == amount && !x.taken_back);
            self.other_money(amount, same.map(|x| x.at), new.again, now)?;
            self.money_came(&mut p, amount, new.came_on.as_deref(), today, now)?
        } else if let Some(part) = new.take_back {
            self.take_part_back(&mut p, part, now)?
        } else if let Some(day_named) = &new.promised {
            self.day_named(&mut p, day_named, today, now)?
        } else if let Some(disputed) = new.disputed {
            self.dispute(&mut p, disputed, now)?
        } else if let Some(given_up) = new.given_up {
            self.let_go(&mut p, given_up, now)?
        } else {
            self.correct(&mut p, new, today, now)?
        };
        let person = p.person.clone();
        self.state.promises.promises[n] = p.clone();
        if p.month && new.take_back.is_some() {
            self.still_owes_month(&p);
        }
        let mut message = message;
        if new.disputed == Some(true) {
            if let Some(more) = self.text_without(&p, now) {
                message = Both::new(
                    &format!("{} {}", message.en, more.en),
                    &format!("{} {}", message.id, more.id),
                );
            }
        }
        Ok(self.promise_done(id, &person, &message, t))
    }

    /// The owner looked at what the list says of this person and wrote down what was missing.
    fn looked_at(&mut self, p: &Promise, t: Tongue, now: u64) -> Result<PromiseDone, No> {
        if !self.state.promises.look_first.contains(&p.person) {
            return Err(No::changed(["It is already so.", "Sudah begitu."]));
        }
        let figures = format!("{}|{}", p.id, p.person);
        self.promise_receipt(&p.id, &p.person, &figures, "list_looked_at", now)?;
        self.state.promises.look_first.remove(&p.person);
        let message = Both::new(
            "Good. Messages about money can be prepared for them again.",
            "Baik. Pesan soal uang bisa disiapkan lagi untuk orang ini.",
        );
        Ok(self.promise_done(&p.id, &p.person, &message, t))
    }

    pub(crate) fn money_came(
        &mut self,
        p: &mut Promise,
        amount: u64,
        on: Option<&str>,
        today: Date,
        now: u64,
    ) -> Result<Both, No> {
        if p.mark == Some(Mark::GivenUp) {
            return Err(No::changed([
                "You let this one go. Open it again first.",
                "Yang ini sudah Anda lepas. Buka lagi dulu.",
            ]));
        }
        let amount = an_amount(amount)?;
        let open = p.open();
        if amount > open {
            let words = both(|t| {
                let open = rupiah(open, lang(t));
                match t {
                    Tongue::En => format!("Only {open} is still to come in."),
                    Tongue::Id => format!("Hanya {open} yang belum masuk."),
                }
            });
            return Err(No::not_accepted([&words.en, &words.id]));
        }
        let day_it_came = on.map_or(Ok(today), |d| a_day(d, today))?;
        if day_it_came > today {
            return Err(No::not_accepted([
                "That day is still to come. Write it down when the money is there.",
                "Tanggal itu belum tiba. Catat kalau uangnya sudah ada.",
            ])
            .at(Field::Day));
        }
        let part = p.parts.iter().map(|x| x.id).max().unwrap_or(0) + 1;
        let left = open - amount;
        let part = Part {
            id: part,
            amount,
            day: day_it_came,
            at: now,
            taken_back: false,
            by_mark: false,
            named: Some(self.name_of(&p.person)),
        };
        let figures = part_figures(p, &part);
        self.promise_receipt(&p.id, &p.person, &figures, "money_came", now)?;
        p.parts.push(part);
        // A dispute stays noted: when this part is taken back within ten minutes, no text goes.
        Ok(both(|t| {
            let (amount, left_text) = (rupiah(amount, lang(t)), rupiah(left, lang(t)));
            match (t, left) {
                (Tongue::En, 0) => format!("{amount} came in. That is all of it."),
                (Tongue::Id, 0) => format!("{amount} masuk. Sudah lunas."),
                (Tongue::En, _) => format!("{amount} came in. {left_text} is still open."),
                (Tongue::Id, _) => format!("{amount} masuk. Sisa {left_text}."),
            }
        }))
    }

    /// All that is open came in: the owner ticked it or marked it as paid, and typed no amount.
    pub(crate) fn rest_came(&mut self, p: &mut Promise, today: Date, now: u64) -> Result<(), No> {
        self.money_came(p, p.open(), None, today, now)?;
        if let Some(part) = p.parts.last_mut() {
            part.by_mark = true;
        }
        Ok(())
    }

    fn take_part_back(&mut self, p: &mut Promise, part: u32, now: u64) -> Result<Both, No> {
        let (id, person) = (p.id.clone(), p.person.clone());
        let of = p.parts.iter_mut().find(|x| x.id == part);
        let of = of.ok_or_else(No::not_here)?;
        if of.taken_back {
            return Err(No::changed([
                "This was already taken back.",
                "Ini sudah dibatalkan.",
            ]));
        }
        if now >= of.at + UNDO_SECS {
            return Err(No::changed([
                "This can be taken back only in the ten minutes after you wrote it down.",
                "Ini hanya bisa dibatalkan dalam sepuluh menit setelah Anda mencatatnya.",
            ]));
        }
        let figures = format!("{id}|{person}|{part}|{}", of.amount);
        self.promise_receipt(&id, &person, &figures, "money_taken_back", now)?;
        of.taken_back = true;
        Ok(Both::new(
            "Taken back. It counts as not in yet.",
            "Dibatalkan. Dihitung belum masuk.",
        ))
    }

    fn day_named(
        &mut self,
        p: &mut Promise,
        text: &str,
        today: Date,
        now: u64,
    ) -> Result<Both, No> {
        still_open(p)?;
        let named = match text.trim() {
            "" => None,
            text => {
                let d = a_day(text, today)?;
                if d < today {
                    return Err(No::not_accepted([
                        "The day they named is today or later.",
                        "Tanggal yang dijanjikan adalah hari ini atau sesudahnya.",
                    ])
                    .at(Field::Day));
                }
                Some(d)
            }
        };
        let text = named.map_or_else(|| "none".into(), |d| d.to_string());
        let figures = format!("{}|{}|{text}", p.id, p.person);
        self.promise_receipt(&p.id, &p.person, &figures, "day_named", now)?;
        p.promised = named;
        Ok(match named {
            None => Both::new("The day is taken off.", "Tanggal janji dihapus."),
            Some(d) => both(|t| {
                let on = day(start_of(d), t).text;
                match t {
                    Tongue::En => {
                        format!("Written down. No message about this until {on} is over.")
                    }
                    Tongue::Id => format!("Tercatat. Tidak ada pesan soal ini sampai {on} lewat."),
                }
            }),
        })
    }

    fn dispute(&mut self, p: &mut Promise, disputed: bool, now: u64) -> Result<Both, No> {
        still_open(p)?;
        let (action, mark) = if disputed {
            ("promise_disputed", Some(Mark::Disputed))
        } else {
            ("promise_right", None)
        };
        if p.mark == mark {
            return Err(No::changed(["It is already so.", "Sudah begitu."]));
        }
        let figures = format!("{}|{}|{}", p.id, p.person, p.open());
        self.promise_receipt(&p.id, &p.person, &figures, action, now)?;
        p.mark = mark;
        let today = wib_day(now).0;
        if disputed {
            p.disputes.push((today, None));
        } else {
            p.decided(today);
        }
        Ok(if disputed {
            Both::new(
                "No message names this until you decide.",
                "Tidak ada pesan yang menyebut ini sampai Anda memutuskan.",
            )
        } else {
            Both::new("It counts as open again.", "Dihitung belum masuk lagi.")
        })
    }

    fn let_go(&mut self, p: &mut Promise, given_up: bool, now: u64) -> Result<Both, No> {
        let gone = p.mark == Some(Mark::GivenUp);
        if gone == given_up {
            return Err(No::changed(["It is already so.", "Sudah begitu."]));
        }
        if given_up {
            still_open(p)?;
        }
        let action = if given_up {
            "promise_given_up"
        } else {
            "promise_opened_again"
        };
        let left = p.amount.saturating_sub(p.came());
        let figures = format!("{}|{}|{left}", p.id, p.person);
        self.promise_receipt(&p.id, &p.person, &figures, action, now)?;
        p.mark = given_up.then_some(Mark::GivenUp);
        p.decided(wib_day(now).0);
        Ok(if given_up {
            Both::new(
                "You let it go. It stays in the list of what is done.",
                "Dilepas. Tetap ada di daftar yang sudah selesai.",
            )
        } else {
            Both::new("It counts as open again.", "Dihitung belum masuk lagi.")
        })
    }

    /// A typing mistake. Not on something that is paid or let go, and never below what came.
    fn correct(
        &mut self,
        p: &mut Promise,
        new: &ChangePromise,
        today: Date,
        now: u64,
    ) -> Result<Both, No> {
        still_open(p)?;
        if let Some(what) = &new.what {
            p.what = a_thing(what)?;
        }
        if let Some(kind) = new.kind {
            p.kind = kind;
        }
        if let Some(amount) = new.amount {
            let amount = an_amount(amount)?;
            if amount < p.came() || (amount == p.came() && amount > 0) {
                return Err(No::not_accepted([
                    "More than that has already come in, or exactly that. Let the rest go instead.",
                    "Yang masuk sudah sebanyak itu atau lebih. Lepas sisanya saja.",
                ]));
            }
            p.amount = amount;
        }
        if let Some(due) = &new.due {
            p.due = a_day(due, today)?;
        }
        if let Some(alias) = &new.person {
            if p.came() > 0 {
                return Err(No::changed([
                    "Money of this person came in for it. Write a new one for the other person.",
                    "Sudah ada uang masuk dari orang ini. Buat catatan baru untuk orang lain.",
                ]));
            }
            let known = self.person(alias).ok_or_else(No::not_here)?;
            if p.person != known.alias {
                // The day was named by somebody else.
                p.promised = None;
            }
            p.person = known.alias.clone();
        }
        let figures = format!("{}|{}|{}|{}", p.id, p.person, p.amount, p.due);
        self.promise_receipt(&p.id, &p.person, &figures, "promise_changed", now)?;
        Ok(Both::new("Changed.", "Diubah."))
    }

    fn promise_done(&self, id: &str, person: &str, message: &Both, t: Tongue) -> PromiseDone {
        PromiseDone {
            revision: self.state.revision,
            message: message.get(lang(t)).into(),
            id: id.into(),
            person: person.into(),
        }
    }

    /// Written before the state changes, so that nothing is counted that has no receipt.
    pub(crate) fn promise_receipt(
        &mut self,
        id: &str,
        person: &str,
        figures: &str,
        action: &str,
        now: u64,
    ) -> Result<(), No> {
        let run = format!("promise-{}", short_id(&sha256_hex(id.as_bytes()), 16));
        let ledger = self.ledger.as_mut().ok_or_else(No::stopped)?;
        let body = Body::Decision(DecisionBody {
            at: wib_timestamp(now as i64),
            workspace: "owner-promises".into(),
            run_id: run.clone(),
            agent: "owner-promises".into(),
            conversation_id: run,
            trace_hash: sha256_hex(figures.as_bytes()),
            action: Some(action.into()),
            action_class: Some("money_change".into()),
            subject: Some(person.into()),
        });
        append_checked(ledger, &self.scanner, &body).map_err(|e| No::stopped_by(&e))?;
        self.state.promises.steps = self.state.promises.steps.map(|n| n + 1);
        Ok(())
    }
}

enum Whose {
    Known(String),
    New(String),
}

/// What the receipt of a part is a hash of. Everything in it can be read from the list later, so
/// that a sum over the parts can be checked against the receipts.
pub(crate) fn part_figures(p: &Promise, part: &Part) -> String {
    format!(
        "{}|{}|{}|{}|{}",
        p.id, p.person, part.id, part.amount, part.day
    )
}

fn still_open(p: &Promise) -> Result<(), No> {
    if p.open() > 0 {
        return Ok(());
    }
    Err(No::changed([
        "Nothing of this is open any more.",
        "Tidak ada lagi yang belum masuk dari ini.",
    ]))
}
