//! T-WF-750 (INC-10): "Has it come in?" before anybody is written to again. "Paid" is only known
//! when the owner says so, so a text about money may be prepared only on a day on which the owner
//! has answered. Without an answer nothing is prepared, on that day and on the next one: this is
//! stricter than `who_paid.rs`, where an approved automation goes as approved.
//!
//! Rule: `docs/06-design/engine/book-and-trials.md`, "Who gets a message".

use crate::api::{CameIn, Done, PromiseAsk, PromiseAsked, PromiseState, PromiseTexts, Tongue};
use crate::core::Core;
use crate::parts::OWNER;
use crate::promises::Promise;
use crate::state::No;
use crate::words::{both, lang, pick};
use reeve_control::cost_card::rupiah;
use reeve_control::schedule::{wib_day, Date};

/// Something of it is open, its day is over, and so is the day the person named.
pub(crate) fn may_ask(p: &Promise, today: Date) -> bool {
    p.state() == PromiseState::Open && today > p.due && p.promised.is_none_or(|d| today > d)
}

impl Core {
    /// What is due from each person now, the oldest day first.
    pub(crate) fn due_now(&self, now: u64) -> Vec<(String, Vec<&Promise>)> {
        let today = wib_day(now).0;
        let all = self.state.promises.promises.iter();
        let mine = |p: &&Promise| may_ask(p, today) && !self.automation_has(p, now);
        let mut due: Vec<&Promise> = all.filter(mine).collect();
        due.sort_by_key(|p| (p.due, p.added));
        let mut out: Vec<(String, Vec<&Promise>)> = Vec::new();
        for p in due {
            match out.iter_mut().find(|(person, _)| *person == p.person) {
                Some((_, of)) => of.push(p),
                None => out.push((p.person.clone(), vec![p])),
            }
        }
        out
    }

    /// The question of today. `None`: nobody to ask about, or it was answered today.
    pub(crate) fn came_in_question(&self, now: u64, t: Tongue) -> Option<PromiseAsk> {
        let today = wib_day(now).0;
        let due = self.due_now(now);
        if self.paused() || due.is_empty() || self.state.promises.answered == Some(today) {
            return None;
        }
        let people = due.iter().map(|(person, of)| {
            let open = of.iter().map(|p| p.open()).sum();
            PromiseAsked {
                person: person.clone(),
                name: self.name_of(person),
                about: of
                    .iter()
                    .map(|p| p.what.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
                open,
                open_text: rupiah(open, lang(t)),
            }
        });
        Some(PromiseAsk {
            day: today.to_string(),
            question: pick(t, "Has any of this come in?", "Ada yang sudah masuk?").into(),
            people: people.collect(),
            none: pick(t, "Not yet", "Belum ada").into(),
        })
    }

    /// For whom a text about money may be prepared now, or why for nobody.
    pub(crate) fn promise_texts(&self, now: u64, t: Tongue) -> PromiseTexts {
        let today = wib_day(now).0;
        let due = self.due_now(now);
        let no = if due.is_empty() {
            None
        } else if self.paused() {
            Some(pick(
                t,
                "Everything is paused, so Reeve prepares no message.",
                "Semua sedang dijeda, jadi Reeve tidak menyiapkan pesan.",
            ))
        } else if self.state.promises.answered != Some(today) {
            Some(pick(
                t,
                "Reeve has prepared no message, because it does not know yet who has paid.",
                "Reeve belum menyiapkan pesan, karena belum tahu siapa yang sudah bayar.",
            ))
        } else if !self.hours().open(now) {
            Some(pick(
                t,
                "It is outside your hours for messages. Reeve prepares messages again when they begin.",
                "Sekarang di luar jam pesan Anda. Reeve menyiapkan pesan lagi saat jamnya mulai.",
            ))
        } else {
            None
        };
        let resting = self.resting(None, now);
        PromiseTexts {
            people: match no {
                None => due
                    .into_iter()
                    .map(|(person, _)| person)
                    .filter(|p| !resting.contains_key(p))
                    .filter(|p| !self.state.promises.look_first.contains(p))
                    .collect(),
                Some(_) => Vec::new(),
            },
            why_not: no.map(Into::into),
            left_out: self.left_out(t),
        }
    }

    /// The owner's answer: from these people everything that is due came in, from the others not.
    pub fn came_in(&mut self, said: &CameIn, t: Tongue, now: u64) -> Result<Done, No> {
        self.must_be_set_up()?;
        let today = wib_day(now).0;
        if said.day != today.to_string() {
            return Err(No::changed([
                "This question is of another day. Look at the list of today.",
                "Pertanyaan ini dari hari lain. Lihat daftar hari ini.",
            ]));
        }
        let due = self.due_now(now);
        if due.is_empty() || self.state.promises.answered == Some(today) {
            return Err(No::changed([
                "This was already answered today.",
                "Ini sudah dijawab hari ini.",
            ]));
        }
        // Everything is checked before the first receipt: all of the answer counts, or none of it.
        if said.came.iter().any(|p| !due.iter().any(|(d, _)| d == p)) {
            return Err(No::changed([
                "Nothing is due from one of these people any more. Look at the list again.",
                "Dari salah satu orang ini tidak ada lagi yang jatuh tempo. Lihat daftarnya lagi.",
            ]));
        }
        let came: Vec<Promise> = due
            .into_iter()
            .filter(|(person, _)| said.came.contains(person))
            .flat_map(|(_, of)| of.into_iter().cloned())
            .collect();
        let sum: u64 = came.iter().map(Promise::open).sum();
        for mut p in came {
            self.rest_came(&mut p, today, now)?;
            self.put_promise(p);
        }
        self.promise_receipt(
            "all",
            OWNER,
            &format!("{today}|{sum}"),
            "came_in_answered",
            now,
        )?;
        self.state.promises.answered = Some(today);
        let message = both(|t| {
            let sum_text = rupiah(sum, lang(t));
            match (t, sum) {
                (Tongue::En, 0) => "Written down: nothing of it came in yet.".into(),
                (Tongue::Id, 0) => "Tercatat: belum ada yang masuk.".into(),
                (Tongue::En, _) => {
                    format!("{sum_text} came in. You can take it back for ten minutes.")
                }
                (Tongue::Id, _) => {
                    format!("{sum_text} masuk. Bisa dibatalkan dalam sepuluh menit.")
                }
            }
        });
        Ok(Done {
            revision: self.state.revision,
            message: message.get(lang(t)).into(),
        })
    }

    fn put_promise(&mut self, p: Promise) {
        let all = &mut self.state.promises.promises;
        if let Some(place) = all.iter_mut().find(|x| x.id == p.id) {
            *place = p;
        }
    }
}
