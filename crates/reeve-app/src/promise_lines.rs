//! T-CN-750 (INC-10): many things that are owed, in one paste from a chat or a sheet. Each line is
//! a name, what it is for, an amount and a day; `promise_reader.rs` reads it, with commas, a dash, a
//! colon, cells of a sheet or only spaces between them.
//!
//! The pasted text is data and never an order. Reading changes nothing. What is not sure is asked
//! and never guessed: where the name ends, which amount, which day, which person with this name,
//! and whether a thing is on the list already. Adding reads the same text again, with the answers,
//! and writes every good line in one step.

use crate::api::{
    AmountChoice, PromiseLine, PromiseLineState as State, PromiseLines, PromisePerson,
    PromisesRead, Tongue,
};
use crate::bulk::{MAX_PASTED, SHOWN};
use crate::core::Core;
use crate::owner::{plain_line, MAX_AMOUNT, MAX_NAME, MAX_PEOPLE};
use crate::promise_reader::{read, split_at, Due, Fault, Whose};
use crate::promises::{date_of, near, same_words, Mark, Promise, MAX_OPEN, MAX_WHAT};
use crate::state::No;
use crate::words::{day, lang, pick, start_of};
use reeve_control::cost_card::rupiah;
use reeve_control::schedule::{wib_day, Date};
use std::collections::BTreeMap;

/// The answer in `who` for somebody who is not on the list yet.
const NEW: &str = "new";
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
            names: Vec::new(),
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
        let parts = read(text, today).map_err(|f| fault_words(f, t).to_string())?;
        // What is read is shown also while something else is asked, so that the owner sees it.
        if let Due::Is(due) = parts.due {
            line.is_due(due, today, t);
        }
        if let ([amount], true) = (&parts.amounts[..], parts.sure) {
            line.is_worth(*amount, t);
        }
        // What is paid is never written down as owed. The other questions come after a "not yet".
        if parts.paid && !said.owed.contains(&line.number) {
            line.state = State::Paid;
            return Err(pick(
                t,
                "Is this already paid? Then leave it out.",
                "Ini sudah dibayar? Kalau sudah, tidak perlu dicatat.",
            )
            .into());
        }
        let (name, what) = match parts.whose {
            Whose::Sure { name, what } => (name, what),
            Whose::Ask { words, names } => {
                let said = said.names.get(&line.number);
                match said.and_then(|name| split_at(&words, name)) {
                    Some(both) => both,
                    None => {
                        line.state = State::Name;
                        line.names = self.names_first(&words, names);
                        return Err(pick(
                            t,
                            "Where does the name end? The rest is what it is for.",
                            "Namanya sampai mana? Sisanya untuk apa.",
                        )
                        .into());
                    }
                }
            }
        };
        // Shown as written also when it is refused, so the owner sees which line it is.
        line.name = plain_line(&name, MAX_NAME);
        let name = self
            .check_name(&name)
            .map_err(|no| no.message.get(lang(t)).to_string())?;
        line.name = Some(name.clone());
        let what = plain_line(&what, MAX_WHAT).ok_or_else(|| {
            pick(
                t,
                "What it is for has at most 80 letters.",
                "Untuk apanya paling banyak 80 huruf.",
            )
            .to_string()
        })?;
        line.what = Some(what);
        if parts.amounts.iter().any(|n| *n > MAX_AMOUNT) {
            return Err(fault_words(Fault::NoAmount, t).into());
        }
        if line.amount.is_none() {
            let chosen = said.amounts.get(&line.number);
            let Some(amount) = chosen.filter(|n| parts.amounts.contains(n)) else {
                line.state = State::Amount;
                let choice = |n: &u64| AmountChoice {
                    amount: *n,
                    text: rupiah(*n, lang(t)),
                };
                line.choices = parts.amounts.iter().map(choice).collect();
                if !parts.sure {
                    return Err(pick(
                        t,
                        "Something else stands beside the amount. How much is still to come in in all? If it is not here, write the whole amount in the line.",
                        "Ada tulisan lain di samping jumlahnya. Berapa semuanya yang belum masuk? Kalau tidak ada di sini, tulis jumlah lengkapnya di baris itu.",
                    )
                    .into());
                }
                return Err(pick(
                    t,
                    "Which amount is still to come in?",
                    "Jumlah mana yang belum masuk?",
                )
                .into());
            };
            line.is_worth(*amount, t);
        }
        if line.due.is_none() {
            let said = said.dues.get(&line.number);
            let said = said.and_then(|d| date_of(d)).filter(|d| near(*d, today));
            let Some(due) = said else {
                line.state = State::Due;
                return Err(due_question(&parts.due, t));
            };
            line.is_due(due, today, t);
        }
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

    /// The places where a name may end, first the ones that are a name on the list.
    fn names_first(&self, words: &str, names: Vec<String>) -> Vec<String> {
        let low = words.to_lowercase();
        let people = self.state.people.iter().map(|p| p.name.to_lowercase());
        let known = people.filter_map(|name| {
            let rest = low.strip_prefix(&name)?;
            // As written in the line, so that the answer fits it.
            let written = words.get(..name.len()).filter(|_| rest.starts_with(' '))?;
            split_at(words, written).map(|_| written.to_string())
        });
        let mut out: Vec<String> = known.collect();
        out.sort_by_key(|n| std::cmp::Reverse(n.len()));
        for name in names {
            if !out.contains(&name) && split_at(words, &name).is_some() {
                out.push(name);
            }
        }
        out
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
        let Some(due) = line.due.as_deref().and_then(date_of) else {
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
                line.due.as_deref().and_then(date_of),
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

impl PromiseLine {
    fn is_due(&mut self, due: Date, today: Date, t: Tongue) {
        self.due = Some(due.to_string());
        // The year is said when it is another one, so that a day read wrongly is seen.
        let mut text = day(start_of(due), t).text;
        if due.year != today.year {
            text = format!("{text} {}", due.year);
        }
        self.due_text = Some(text);
    }

    fn is_worth(&mut self, amount: u64, t: Tongue) {
        self.amount = Some(amount);
        self.amount_text = Some(rupiah(amount, lang(t)));
    }
}

fn fault_words(fault: Fault, t: Tongue) -> &'static str {
    match fault {
        Fault::NoAmount => pick(
            t,
            "Reeve cannot find the amount. Write it like 1.500.000 or 1,5jt.",
            "Reeve tidak menemukan jumlahnya. Tulis seperti 1.500.000 atau 1,5jt.",
        ),
        Fault::NoThing => pick(
            t,
            "Write a name, what it is for, an amount and a day, with commas between them.",
            "Tulis nama, untuk apa, jumlah, dan tanggal, dipisah koma.",
        ),
        Fault::WhichIsWhich => pick(
            t,
            "Either number can be the day. Write them like 10rb and 25/3.",
            "Kedua angka ini bisa jadi tanggal. Tulis seperti 10rb dan 25/3.",
        ),
        Fault::Tight => pick(
            t,
            "Put a space after each comma, so that the amount is not read wrongly.",
            "Beri spasi setelah tiap koma, supaya jumlahnya tidak salah baca.",
        ),
        Fault::Phone => pick(
            t,
            "There is a phone number in this line. Leave it out here and write it on the people list.",
            "Ada nomor telepon di baris ini. Hapus di sini, lalu tulis di daftar orang.",
        ),
    }
}

fn due_question(due: &Due, t: Tongue) -> String {
    match (due, t) {
        (Due::Bad(said), Tongue::En) => {
            format!("\"{said}\" is not a day Reeve can use. When is it due?")
        }
        (Due::Bad(said), Tongue::Id) => {
            format!("\"{said}\" bukan tanggal yang bisa dipakai. Jatuh temponya kapan?")
        }
        (Due::Many(said), Tongue::En) => {
            format!("\"{said}\" can be more than one day. When is it due?")
        }
        (Due::Many(said), Tongue::Id) => {
            format!("\"{said}\" bisa lebih dari satu tanggal. Jatuh temponya kapan?")
        }
        (_, Tongue::En) => "When is it due?".into(),
        (_, Tongue::Id) => "Jatuh temponya kapan?".into(),
    }
}
