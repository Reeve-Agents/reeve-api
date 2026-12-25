//! T-CN-750 (INC-10): many things that are owed, in one paste from a chat or a sheet. Each line is
//! a name, what it is for, an amount and a day, with a tab, a semicolon or a comma between them.
//!
//! The pasted text is data and never an order: a line is read by its place in it and by nothing it
//! says. Reading changes nothing. What can mean two things is asked and never guessed: an amount
//! with two readings, a name that two people have, and a thing that may be on the list already.
//! Adding reads the same text again and writes every good line in one step.

use crate::api::{
    AmountChoice, PromiseLine, PromiseLineState as State, PromiseLines, PromisePerson,
    PromisesRead, Tongue,
};
use crate::bulk::{MAX_PASTED, SHOWN};
use crate::core::Core;
use crate::owner::{plain_line, MAX_AMOUNT, MAX_NAME, MAX_PEOPLE};
use crate::pasted_line::{read_amount, read_day, without_mark, Amount};
use crate::promises::{near, same_words, Mark, Promise, MAX_OPEN, MAX_WHAT};
use crate::state::No;
use crate::words::{day, lang, pick, start_of};
use reeve_control::cost_card::rupiah;
use reeve_control::schedule::{days_from_civil, wib_day, Date};
use reeve_control::supplier_bill::{read_date, valid, Lean};
use std::collections::BTreeMap;

/// The answer in `who` for somebody who is not on the list yet.
const NEW: &str = "new";
/// Below this an amount without a unit may be thousands: "150" for Rp150.000.
const SHORT: u64 = 1_000;

/// The four things of a line, each as written.
#[derive(Debug, PartialEq, Eq)]
struct Four {
    name: String,
    what: String,
    amount: String,
    due: String,
}

/// Takes a line apart. The day may stand before the amount. An amount may hold commas itself.
fn four(line: &str, today: Date) -> Option<Four> {
    let line = without_mark(line);
    let mark = ['\t', ';'].into_iter().find(|m| line.contains(*m));
    let all: Vec<&str> = line.split(mark.unwrap_or(',')).map(str::trim).collect();
    // A sheet puts an empty cell at the end of some lines.
    let end = all.iter().rposition(|p| !p.is_empty())? + 1;
    let all = &all[..end];
    if all.len() < 4 || (mark.is_some() && all.len() > 4) {
        return None;
    }
    let (name, what, rest) = (all[0], all[1], &all[2..]);
    // "Rina, 1,500,000, 5": a piece of the amount is not what it is for.
    if !what.contains(char::is_alphabetic) {
        return None;
    }
    let last = rest.len() - 1;
    let ways = [
        (rest[..last].join(","), rest[last]),
        (rest[1..].join(","), rest[0]),
    ];
    let reads = |(amount, due): &(String, &str)| {
        read_amount(amount) != Amount::Unreadable && a_date(due, today).is_some()
    };
    let (amount, due) = match ways.iter().find(|w| reads(w)) {
        Some((amount, due)) => (amount.clone(), *due),
        // Nothing reads: the first way, so that the owner is told what is wrong with which part.
        None => (ways[0].0.clone(), ways[0].1),
    };
    Some(Four {
        name: name.into(),
        what: what.into(),
        amount,
        due: due.into(),
    })
}

/// A day alone is a day of this month. A day and a month is the nearest one, before or after.
fn a_date(words: &str, today: Date) -> Option<Date> {
    let words = words.trim().to_lowercase();
    match words.as_str() {
        "kemarin" | "yesterday" => return Some(moved(today, -1)),
        "besok" | "tomorrow" => return Some(moved(today, 1)),
        _ => {}
    }
    if let Some(day) = read_day(&words) {
        return valid(today.year, today.month, u32::from(day));
    }
    let bare = ["tanggal", "tgl.", "tgl"];
    let words = bare
        .into_iter()
        .find_map(|b| words.strip_prefix(b))
        .unwrap_or(&words);
    let both = [Lean::Back, Lean::Forward].map(|lean| read_date(words, today, lean));
    let far = |d: &Date| (days_from_civil(*d) - days_from_civil(today)).abs();
    both.into_iter()
        .flatten()
        .min_by_key(far)
        .filter(|d| near(*d, today))
}

fn moved(today: Date, days: i64) -> Date {
    reeve_control::schedule::civil_from_days(days_from_civil(today) + days)
}

/// What a line stands for once it is read: enough to find the same thing again.
struct Seen {
    number: u32,
    /// The code, or the new name in small letters.
    who: String,
    what: String,
    amount: u64,
    due: Date,
}

impl Core {
    /// Reads every line and says what would happen to it. Changes nothing.
    pub fn read_promises(&self, said: &PromiseLines, t: Tongue) -> Result<PromisesRead, No> {
        self.must_be_set_up()?;
        let now = self.now().ok_or_else(No::stopped)?;
        let written: Vec<(u32, &str)> = (1..)
            .zip(said.text.lines())
            .filter(|(_, l)| !l.trim().is_empty())
            .collect();
        if written.len() > MAX_PASTED {
            return Err(No::not_accepted([
                "At most 200 lines at once. Add the rest after these.",
                "Paling banyak 200 baris sekaligus. Tambahkan sisanya setelah ini.",
            ]));
        }
        let today = wib_day(now).0;
        let open = self.state.promises.promises.iter();
        let mut room = MAX_OPEN.saturating_sub(open.filter(|p| p.open() > 0).count());
        let mut seats = MAX_PEOPLE.saturating_sub(self.state.people.len());
        let mut names: Vec<String> = Vec::new();
        let mut seen: Vec<Seen> = Vec::new();
        let mut lines = Vec::new();
        for (number, text) in written {
            let mut line = self.promise_line(number, text, said, today, t);
            if line.state == State::Good {
                self.maybe_the_same(&mut line, &mut seen, said, today, t);
            }
            if line.state == State::Good {
                let new = line.person.is_none().then(|| low(&line.name));
                let new = new.filter(|n| !names.contains(n));
                if room == 0 || (new.is_some() && seats == 0) {
                    line.state = State::Unreadable;
                    line.problem = Some(
                        pick(
                            t,
                            "The list is full. This line is not added.",
                            "Daftar penuh. Baris ini tidak ditambahkan.",
                        )
                        .into(),
                    );
                } else {
                    room -= 1;
                    seats -= usize::from(new.is_some());
                    names.extend(new);
                }
            }
            lines.push(line);
        }
        let good = lines.iter().filter(|l| l.state == State::Good).count() as u32;
        let asked = |l: &&PromiseLine| !matches!(l.state, State::Good | State::Unreadable);
        let ask = lines.iter().filter(asked).count() as u32;
        let not = lines.len() as u32 - good - ask;
        let message = match t {
            Tongue::En => format!(
                "{good} can be added, {ask} with a question, {not} could not be read. Nothing is added yet."
            ),
            Tongue::Id => format!(
                "{good} bisa ditambahkan, {ask} perlu dijawab, {not} tidak terbaca. Belum ada yang ditambahkan."
            ),
        };
        Ok(PromisesRead {
            revision: self.state.revision,
            message,
            says: pick(
                t,
                "A day without a month is read as this month. Look at the dates before you add.",
                "Tanggal tanpa bulan dibaca sebagai bulan ini. Lihat tanggalnya sebelum menambahkan.",
            )
            .into(),
            lines,
            good,
            added: 0,
        })
    }

    fn promise_line(
        &self,
        number: u32,
        text: &str,
        said: &PromiseLines,
        today: Date,
        t: Tongue,
    ) -> PromiseLine {
        let mut line = PromiseLine {
            number,
            text: text.trim().chars().take(SHOWN).collect(),
            state: State::Unreadable,
            name: None,
            person: None,
            what: None,
            amount: None,
            amount_text: None,
            due: None,
            due_text: None,
            problem: None,
            choices: Vec::new(),
            people: Vec::new(),
        };
        let problem = self.fill(&mut line, text, said, today, t).err();
        line.problem = problem;
        line
    }

    /// Fills the line in, up to the first thing that needs the owner.
    fn fill(
        &self,
        line: &mut PromiseLine,
        text: &str,
        said: &PromiseLines,
        today: Date,
        t: Tongue,
    ) -> Result<(), String> {
        let parts = four(text, today).ok_or_else(|| {
            pick(
                t,
                "Write a name, what it is for, an amount and a day, with commas between them.",
                "Tulis nama, untuk apa, jumlah, dan tanggal, dipisah koma.",
            )
            .to_string()
        })?;
        // Shown as written also when it is refused, so the owner sees which line it is.
        line.name = plain_line(&parts.name, MAX_NAME);
        let name = self
            .check_name(&parts.name)
            .map_err(|no| no.message.get(lang(t)).to_string())?;
        line.name = Some(name.clone());
        let what = plain_line(&parts.what, MAX_WHAT).ok_or_else(|| {
            pick(
                t,
                "What it is for has at most 80 letters.",
                "Untuk apanya paling banyak 80 huruf.",
            )
            .to_string()
        })?;
        line.what = Some(what);
        let due = a_date(&parts.due, today).ok_or_else(|| {
            pick(
                t,
                "Reeve cannot read this day. Write it like 5 March or 5/3.",
                "Reeve tidak bisa membaca tanggal ini. Tulis seperti 5 Maret atau 5/3.",
            )
            .to_string()
        })?;
        line.due = Some(due.to_string());
        // The year is said when it is another one, so that a day read wrongly is seen.
        let mut due_text = day(start_of(due), t).text;
        if due.year != today.year {
            due_text = format!("{due_text} {}", due.year);
        }
        line.due_text = Some(due_text);
        let chosen = said.amounts.get(&line.number).copied();
        let amount = one_amount(&parts.amount, chosen).map_err(|two| {
            let Some(two) = two else {
                return pick(
                    t,
                    "Reeve cannot read this amount. Write it like 1.500.000 or 1,5jt.",
                    "Reeve tidak bisa membaca jumlah ini. Tulis seperti 1.500.000 atau 1,5jt.",
                )
                .to_string();
            };
            line.state = State::Amount;
            line.choices = two
                .map(|amount| AmountChoice {
                    amount,
                    text: rupiah(amount, lang(t)),
                })
                .to_vec();
            pick(
                t,
                "This amount can be read two ways. Which one?",
                "Jumlah ini bisa dibaca dua cara. Yang mana?",
            )
            .to_string()
        })?;
        line.amount = Some(amount);
        line.amount_text = Some(rupiah(amount, lang(t)));
        let known: Vec<_> = self
            .state
            .people
            .iter()
            .filter(|p| same_words(&p.name, &name))
            .collect();
        let answer = said.who.get(&line.number).map(String::as_str);
        line.person = match (known.as_slice(), answer) {
            ([], _) | (_, Some(NEW)) => None,
            ([one], _) => Some(one.alias.clone()),
            (many, Some(a)) if many.iter().any(|p| p.alias == a) => Some(a.into()),
            (many, _) => {
                line.state = State::Who;
                line.people = many
                    .iter()
                    .map(|p| PromisePerson {
                        person: p.alias.clone(),
                        name: p.name.clone(),
                        about: self.about(&p.alias, t),
                    })
                    .collect();
                return Err(pick(
                    t,
                    "More than one person on your list has this name. Who is it?",
                    "Lebih dari satu orang di daftar Anda bernama ini. Yang mana?",
                )
                .into());
            }
        };
        line.state = State::Good;
        Ok(())
    }

    /// Something that tells two people with one name apart.
    fn about(&self, alias: &str, t: Tongue) -> String {
        let mut all = self.state.promises.promises.iter();
        match all.rfind(|p| p.person == alias && p.open() > 0) {
            Some(p) => format!(
                "{}: {}, {}",
                pick(t, "Not in yet", "Belum masuk"),
                p.what,
                rupiah(p.open(), lang(t))
            ),
            None => pick(
                t,
                "Nothing open on this list",
                "Tidak ada yang belum masuk di daftar ini",
            )
            .into(),
        }
    }

    /// The same person, amount and day is asked about and never joined, whatever it is for.
    fn maybe_the_same(
        &self,
        line: &mut PromiseLine,
        seen: &mut Vec<Seen>,
        said: &PromiseLines,
        today: Date,
        t: Tongue,
    ) {
        let (Some(what), Some(amount)) = (line.what.clone(), line.amount) else {
            return;
        };
        let Some(due) = line.due.as_deref().and_then(crate::promises::date_of) else {
            return;
        };
        let who = line.person.clone().unwrap_or_else(|| low(&line.name));
        let same = |p: &&Promise| {
            Some(&p.person) == line.person.as_ref()
                && (p.amount, p.due) == (amount, due)
                && p.mark != Some(Mark::GivenUp)
        };
        let older = self.state.promises.promises.iter().find(same).map(|p| {
            let state = self.promise_row(p, today, 0, t).state_words;
            match t {
                Tongue::En => format!("On your list already? \"{}\", {state}", p.what),
                Tongue::Id => format!("Sudah ada di daftar? \"{}\", {state}", p.what),
            }
        });
        let older = older.or_else(|| {
            let s = seen
                .iter()
                .find(|s| (&s.who, s.amount, s.due) == (&who, amount, due))?;
            Some(match t {
                Tongue::En => format!("The same as line {}? \"{}\"", s.number, s.what),
                Tongue::Id => format!("Sama dengan baris {}? \"{}\"", s.number, s.what),
            })
        });
        if let Some(older) = older {
            if !said.again.contains(&line.number) {
                line.state = State::Same;
                line.problem = Some(older);
                return;
            }
        }
        seen.push(Seen {
            number: line.number,
            who,
            what,
            amount,
            due,
        });
    }

    /// Adds every good line, in one step: the list is saved once, with all of them or, when the
    /// program ends first, with none.
    pub fn add_promises(
        &mut self,
        said: &PromiseLines,
        now: u64,
        t: Tongue,
    ) -> Result<PromisesRead, No> {
        let mut read = self.read_promises(said, t)?;
        let mut new: BTreeMap<String, String> = BTreeMap::new();
        for line in read.lines.iter().filter(|l| l.state == State::Good) {
            let (Some(name), Some(what), Some(amount), Some(due)) = (
                &line.name,
                &line.what,
                line.amount,
                line.due.as_deref().and_then(crate::promises::date_of),
            ) else {
                continue;
            };
            let alias = match &line.person {
                Some(alias) => alias.clone(),
                // One new name in two lines is one person with two things.
                None => new
                    .entry(low(&line.name))
                    .or_insert_with(|| self.put_on_list(name.clone(), 1, 0, now))
                    .clone(),
            };
            self.write_promise(&alias, what.clone(), said.kind, amount, due, now)?;
            read.added += 1;
        }
        let added = read.added;
        read.message = match t {
            Tongue::En => format!("{added} written down."),
            Tongue::Id => format!("{added} tercatat."),
        };
        Ok(read)
    }
}

fn low(name: &Option<String>) -> String {
    name.as_deref().unwrap_or_default().to_lowercase()
}

/// `Err(Some(two))`: the owner says which. `Err(None)`: it cannot be read.
fn one_amount(words: &str, chosen: Option<u64>) -> Result<u64, Option<[u64; 2]>> {
    let fine = |n: &u64| (1..=MAX_AMOUNT).contains(n);
    let two = match read_amount(words) {
        Amount::One(n) if (1..SHORT).contains(&n) => [n, n * 1_000],
        Amount::One(n) if fine(&n) => return Ok(n),
        Amount::Two(a, b) if fine(&a) && fine(&b) => [a, b],
        _ => return Err(None),
    };
    chosen.filter(|c| two.contains(c)).ok_or(Some(two))
}
