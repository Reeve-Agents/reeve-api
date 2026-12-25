//! Many people in one paste (T-PL-962): lines from a chat or a sheet, each a name, a day of the
//! month and an amount, with a comma, a tab or a semicolon between them.
//!
//! The pasted text is data and never an order: a line is read by its place in it and by nothing it
//! says. Reading changes nothing. Adding reads the same text again and writes every good line in
//! one step, with the same rules as for one person. Names go nowhere but the list.

use crate::address::{self, shown};
use crate::api::{AmountChoice, LineState, PeopleLines, PeopleRead, ReadLine, Tongue};
use crate::contact::consent;
use crate::core::Core;
use crate::owner::{plain_line, MAX_AMOUNT, MAX_NAME, MAX_PEOPLE};
use crate::pasted_line::{parts, read_amount, read_day, Amount, Fault, Line};
use crate::plan::Both;
use crate::state::No;
use crate::words::lang;
use reeve_control::cost_card::rupiah;
use std::collections::BTreeSet;

/// How many lines one paste may hold.
pub const MAX_PASTED: usize = 200;
/// How much of a line is given back.
pub(crate) const SHOWN: usize = 120;

fn say(t: Tongue, en: &str, id: &str) -> String {
    Both::new(en, id).get(lang(t)).to_string()
}

fn why_not(fault: Fault, t: Tongue) -> String {
    let (en, id) = match fault {
        Fault::NotThree => (
            "Write a name, a day and an amount, with commas between them.",
            "Tulis nama, tanggal, dan jumlah, dipisah koma.",
        ),
        Fault::After => (
            "After the amount only a phone number and an email can stand.",
            "Setelah jumlah hanya boleh nomor telepon dan email.",
        ),
        Fault::Twice => (
            "This line has two phone numbers or two emails. Which one is right?",
            "Baris ini punya dua nomor telepon atau dua email. Mana yang benar?",
        ),
        Fault::PhoneForAmount => (
            "A phone number stands where the amount belongs: name, day, amount, then the number.",
            "Nomor telepon ada di tempat jumlah: nama, tanggal, jumlah, baru nomornya.",
        ),
    };
    say(t, en, id)
}

impl Core {
    /// Reads every line and says what would happen to it. Changes nothing.
    pub fn read_people(&self, said: &PeopleLines, t: Tongue) -> Result<PeopleRead, No> {
        self.must_be_set_up()?;
        let written: Vec<(usize, &str)> = said
            .text
            .lines()
            .enumerate()
            .filter(|(_, l)| !l.trim().is_empty())
            .collect();
        if written.len() > MAX_PASTED {
            return Err(No::not_accepted([
                "At most 200 lines at once. Add the rest after these.",
                "Paling banyak 200 baris sekaligus. Tambahkan sisanya setelah ini.",
            ]));
        }
        let name_of = |n: &str| n.to_lowercase();
        let on_list: BTreeSet<String> =
            self.state.people.iter().map(|p| name_of(&p.name)).collect();
        let mut here = BTreeSet::new();
        let mut room = MAX_PEOPLE.saturating_sub(self.state.people.len());
        let lines: Vec<ReadLine> = written
            .into_iter()
            .map(|(at, text)| {
                let number = at as u32 + 1;
                let mut line = self.read_line(number, text, said.chosen.get(&number).copied(), t);
                let Some(name) = line.name.as_deref().map(name_of) else {
                    return line;
                };
                if line.state == LineState::Unreadable {
                    return line;
                }
                let why = if on_list.contains(&name) {
                    Some(say(
                        t,
                        "Already on the list, so not added again.",
                        "Sudah ada di daftar, jadi tidak ditambahkan lagi.",
                    ))
                } else if !here.insert(name) {
                    Some(say(
                        t,
                        "This name is twice here. Only the first is added.",
                        "Nama ini ada dua kali. Hanya yang pertama ditambahkan.",
                    ))
                } else {
                    None
                };
                if let Some(why) = why {
                    (line.state, line.problem, line.choices) =
                        (LineState::OnList, Some(why), Vec::new());
                } else if line.state == LineState::Good {
                    match room.checked_sub(1) {
                        Some(left) => room = left,
                        None => {
                            line.state = LineState::Unreadable;
                            line.problem = Some(say(
                                t,
                                "The list is full: this version holds 500 people.",
                                "Daftar penuh: versi ini memuat 500 orang.",
                            ));
                        }
                    }
                }
                line
            })
            .collect();
        let good = lines.iter().filter(|l| l.state == LineState::Good).count() as u32;
        let other = lines.len() as u32 - good;
        let message = match t {
            Tongue::En => format!("{good} can be added, {other} not. Nothing is added yet."),
            Tongue::Id => {
                format!("{good} bisa ditambahkan, {other} tidak. Belum ada yang ditambahkan.")
            }
        };
        Ok(PeopleRead {
            revision: self.state.revision,
            message,
            lines,
            good,
            added: 0,
        })
    }

    fn read_line(&self, number: u32, text: &str, chosen: Option<u64>, t: Tongue) -> ReadLine {
        let mut line = ReadLine {
            number,
            text: text.chars().take(SHOWN).collect(),
            state: LineState::Unreadable,
            name: None,
            due_day: None,
            phone: None,
            email: None,
            amount: None,
            amount_text: None,
            problem: None,
            choices: Vec::new(),
        };
        let fail = |mut line: ReadLine, why: String| {
            line.problem = Some(why);
            line
        };
        let (name, day, amount, phone, email) = match parts(text) {
            Ok(Line {
                name,
                day,
                amount,
                phone,
                email,
            }) => (name, day, amount, phone, email),
            Err(fault) => return fail(line, why_not(fault, t)),
        };
        match self.check_name(&name) {
            Ok(name) => line.name = Some(name),
            Err(no) => {
                // Shown as written, so the owner sees which line it is.
                line.name = plain_line(&name, MAX_NAME);
                return fail(line, no.message.get(lang(t)).to_string());
            }
        }
        // Found by their form while the line was taken apart.
        line.phone = phone.and_then(|p| address::phone(&p)).map(|p| shown(&p));
        line.email = email.and_then(|e| address::email(&e));
        line.due_day = read_day(&day);
        if line.due_day.is_none() {
            let why = say(
                t,
                "The day is a number from 1 to 31.",
                "Tanggal adalah angka dari 1 sampai 31.",
            );
            return fail(line, why);
        }
        let fine = |n: &u64| (1..=MAX_AMOUNT).contains(n);
        let amount = match read_amount(&amount) {
            Amount::One(n) if fine(&n) => Some(n),
            Amount::Two(a, b) if fine(&a) && fine(&b) => {
                // Only one of the two readings is taken as the owner's answer.
                match chosen.filter(|c| *c == a || *c == b) {
                    Some(c) => Some(c),
                    None => {
                        line.state = LineState::Ask;
                        line.choices = [a, b]
                            .map(|n| AmountChoice {
                                amount: n,
                                text: rupiah(n, lang(t)),
                            })
                            .to_vec();
                        let why = say(
                            t,
                            "This amount can be read two ways. Which one?",
                            "Jumlah ini bisa dibaca dua cara. Yang mana?",
                        );
                        return fail(line, why);
                    }
                }
            }
            _ => None,
        };
        let Some(amount) = amount else {
            let why = say(
                t,
                "Reeve cannot read this amount. Write it like 1.500.000 or 1,5jt.",
                "Reeve tidak bisa membaca jumlah ini. Tulis seperti 1.500.000 atau 1,5jt.",
            );
            return fail(line, why);
        };
        line.amount = Some(amount);
        line.amount_text = Some(rupiah(amount, lang(t)));
        line.state = LineState::Good;
        line
    }

    /// Adds every good line of the text, in one step: the list is saved once, with all of them or,
    /// when it cannot be written, with none.
    pub fn add_people(
        &mut self,
        said: &PeopleLines,
        now: u64,
        t: Tongue,
    ) -> Result<PeopleRead, No> {
        let mut read = self.read_people(said, t)?;
        // The one answer for the whole paste, checked before anybody is written down.
        let agreed = consent(said.agreed.as_ref(), now)?;
        for line in read.lines.iter().filter(|l| l.state == LineState::Good) {
            // Everything was checked while reading; nothing below can refuse.
            if let (Some(name), Some(day), Some(amount)) = (&line.name, line.due_day, line.amount) {
                let alias = self.put_on_list(name.clone(), day, amount, now);
                let phone = line.phone.as_deref().and_then(address::phone);
                self.write_contact(&alias, phone, line.email.clone(), agreed.clone(), now)?;
                read.added += 1;
            }
        }
        let added = read.added;
        read.message = match t {
            Tongue::En => format!("{added} added to the list."),
            Tongue::Id => format!("{added} ditambahkan ke daftar."),
        };
        if added > 0 && self.state.automations.iter().any(|a| a.runs().is_some()) {
            read.message.push(' ');
            read.message.push_str(&say(
                t,
                "They are not in an approved automation yet.",
                "Belum masuk otomatisasi yang disetujui.",
            ));
        }
        Ok(read)
    }
}
