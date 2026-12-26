//! T-PL-751 (INC-10): one list, also for rent. Somebody with a day of the month and an amount owes
//! that amount for each month, so each due date stands on the list of what is not in yet, beside a
//! photo job or a trip of the same person. The owner does nothing for it, and nobody is asked twice
//! or written to twice for the same money.
//!
//! - A due date is on the list from the first day of its month. As long as nothing was done with it
//!   it follows the people list: another amount, another day, off the list, paid.
//! - Once a part came, a day was named, it was disputed, let go or written about, it stays as it is.
//!   Paid here is paid there, and the other way round.
//! - An approved reminder and a text by hand never go to one person about it together: whichever is
//!   first makes the other wait. The approved one asks who has paid by itself (`who_paid.rs`), so
//!   the question of `came_in.rs` leaves out whom it is about today.

use crate::api::{PromiseKind, Tongue};
use crate::core::Core;
use crate::plan::{month_word, Both, Person};
use crate::promise_text::REST_DAYS;
use crate::promises::{Mark, Part, Promise};
use crate::state::No;
use crate::words::{both, lang, pick};
use reeve_control::cost_card::rupiah;
use reeve_control::outbox::ItemStatus;
use reeve_control::schedule::{wib_day, Date};
use std::collections::BTreeSet;

const DAY: u64 = 86_400;

fn month_id(alias: &str, due: Date) -> String {
    format!("month-{alias}-{due}")
}

impl Core {
    /// The due dates of this person that belong on the list now: the last one, for four weeks, and
    /// the one of this month.
    fn due_dates(p: &Person, now: u64) -> Vec<Date> {
        let today = wib_day(now).0;
        let next = Core::next_due(p.due_day, now);
        let this_month = (next.year, next.month) == (today.year, today.month);
        let next = this_month.then_some(next);
        Core::last_due(p, now).into_iter().chain(next).collect()
    }

    /// Something happened with it, so it does not follow the people list any more.
    fn touched(&self, p: &Promise) -> bool {
        !p.parts.is_empty()
            || p.mark.is_some()
            || p.promised.is_some()
            || !p.disputes.is_empty()
            || self
                .state
                .hand
                .messages
                .iter()
                .any(|m| m.about.contains(&p.id))
    }

    /// Brings the months of the people list and the list of what is owed together. Called at each
    /// look at the clock and after each change.
    pub(crate) fn settle_months(&mut self, now: u64) -> Result<(), No> {
        if self.state.setup.is_none() {
            return Ok(());
        }
        let today = wib_day(now).0;
        let mut wanted: Vec<(Person, Date)> = Vec::new();
        for p in self.state.people.iter().filter(|p| p.amount > 0) {
            let unpaid = |due: &Date| !p.paid.contains(&due.to_string());
            let dues = Core::due_dates(p, now).into_iter().filter(unpaid);
            wanted.extend(dues.map(|due| (p.clone(), due)));
        }
        // What nobody touched goes when it is paid, moved or off the list, unless its day is over
        // and it is still owed: that debt stays.
        let gone: Vec<String> = self
            .state
            .promises
            .promises
            .iter()
            .filter(|p| p.month && !self.touched(p))
            .filter(|p| {
                let still = wanted
                    .iter()
                    .any(|(w, due)| month_id(&w.alias, *due) == p.id);
                let person = self.person(&p.person);
                let paid = person.is_none_or(|w| w.paid.contains(&p.due.to_string()));
                !still && (paid || p.due >= today)
            })
            .map(|p| p.id.clone())
            .collect();
        self.state
            .promises
            .promises
            .retain(|p| !gone.contains(&p.id));
        for (w, due) in wanted {
            let id = month_id(&w.alias, due);
            let all = &self.state.promises.promises;
            let same_month = |p: &Promise| {
                p.month && p.person == w.alias && (p.due.year, p.due.month) == (due.year, due.month)
            };
            match all.iter().position(|p| p.id == id) {
                Some(n) if !self.touched(&all[n]) && due >= today => {
                    self.state.promises.promises[n].amount = w.amount;
                }
                Some(_) => {}
                // The day was moved after something happened: the month is there already.
                None if all.iter().any(same_month) => {}
                None => self.state.promises.promises.push(Promise {
                    id,
                    person: w.alias.clone(),
                    what: self.month_words(due),
                    kind: PromiseKind::Rent,
                    amount: w.amount,
                    due,
                    promised: None,
                    parts: Vec::new(),
                    mark: None,
                    disputes: Vec::new(),
                    month: true,
                    added: now,
                }),
            }
        }
        self.same_answer_on_both(now)?;
        self.hold_back(now);
        Ok(())
    }

    /// "Monthly, March".
    fn month_words(&self, due: Date) -> String {
        let t = self.language();
        let word = month_word(due.month, lang(t));
        match t {
            Tongue::En => format!("Monthly, {word}"),
            Tongue::Id => format!("Bulanan {word}"),
        }
    }

    /// Paid on one list is paid on the other.
    fn same_answer_on_both(&mut self, now: u64) -> Result<(), No> {
        let today = wib_day(now).0;
        for n in 0..self.state.promises.promises.len() {
            let p = &self.state.promises.promises[n];
            if !p.month || p.mark == Some(Mark::GivenUp) {
                continue;
            }
            let (alias, due, open) = (p.person.clone(), p.due.to_string(), p.open());
            let marked = self.person(&alias).is_some_and(|w| w.paid.contains(&due));
            if open > 0 && marked {
                let mut p = p.clone();
                self.rest_came(&mut p, today, now)?;
                self.state.promises.promises[n] = p;
            } else if open == 0 && !marked {
                self.mark_paid(&alias, &due, now)?;
            }
        }
        Ok(())
    }

    fn month_of(&self, alias: &str, due: &str) -> Option<usize> {
        let of = |p: &Promise| p.month && p.person == alias && p.due.to_string() == due;
        self.state.promises.promises.iter().position(of)
    }

    /// Why "paid" cannot be taken back: the amounts that the owner wrote are all of it, and what the
    /// owner wrote is never lost by a mark.
    pub(crate) fn paid_stays(&self, alias: &str, due: &str) -> Option<No> {
        let p = &self.state.promises.promises[self.month_of(alias, due)?];
        let written = p.parts.iter().filter(|x| !x.taken_back && !x.by_mark);
        let written: u64 = written.map(|x| x.amount).sum();
        if written < p.amount {
            return None;
        }
        let words = both(|t| {
            let sum = rupiah(written, lang(t));
            match t {
                Tongue::En => format!("You wrote down that {sum} came in for this date, under Not in yet. That stays, so it is paid."),
                Tongue::Id => format!("Anda mencatat {sum} masuk untuk tanggal ini, di Belum masuk. Catatan itu tetap ada, jadi ini lunas."),
            }
        });
        Some(No::changed([&words.en, &words.id]))
    }

    /// The owner takes back "paid" on the people list: the part that the mark added is taken back here
    /// too. An amount that the owner wrote came in, whatever its age, and stays.
    pub(crate) fn month_not_paid(&mut self, alias: &str, due: &str, now: u64) -> Result<(), No> {
        let Some(n) = self.month_of(alias, due) else {
            return Ok(());
        };
        let p = self.state.promises.promises[n].clone();
        let mark = |x: &Part| x.by_mark && !x.taken_back;
        for part in p.parts.iter().filter(|x| mark(x)) {
            let figures = format!("{}|{}|{}|{}", p.id, p.person, part.id, part.amount);
            self.promise_receipt(&p.id, &p.person, &figures, "money_taken_back", now)?;
        }
        let parts = &mut self.state.promises.promises[n].parts;
        let of_mark = parts.iter_mut().filter(|x| mark(x));
        of_mark.for_each(|x| x.taken_back = true);
        Ok(())
    }

    /// A part was taken back here, so the month is not paid on the people list either.
    pub(crate) fn still_owes_month(&mut self, p: &Promise) {
        let all = &mut self.state.people;
        if let Some(w) = all.iter_mut().find(|w| w.alias == p.person) {
            w.paid.remove(&p.due.to_string());
            w.paid_days.remove(&p.due.to_string());
            w.paid_kept.remove(&p.due.to_string());
        }
    }

    /// The due dates about which no approved reminder may go to this person now: a part came, so
    /// its amount is wrong; a day was named; it is disputed or let go; or a text by hand was opened
    /// in the last days, for this person or for somebody with the same number or email.
    fn hold_back(&mut self, now: u64) {
        let today = wib_day(now).0;
        let resting = self.resting(None, now);
        let mut held: Vec<BTreeSet<String>> = vec![BTreeSet::new(); self.state.people.len()];
        for (n, w) in self.state.people.iter().enumerate() {
            let rests =
                resting.contains_key(&w.alias) || self.state.promises.look_first.contains(&w.alias);
            let months = self.state.promises.promises.iter();
            for p in months.filter(|p| p.month && p.person == w.alias) {
                let part = p.came() > 0 && p.open() > 0;
                let named = p.promised.is_some_and(|d| today <= d);
                if part || named || p.mark.is_some() || (rests && p.open() > 0) {
                    held[n].insert(p.due.to_string());
                }
            }
        }
        for (w, held) in self.state.people.iter_mut().zip(held) {
            w.held = held;
        }
    }

    /// An approved reminder has this due date today: it asks, waits or went.
    pub(crate) fn automation_has(&self, p: &Promise, now: u64) -> bool {
        if !p.month {
            return false;
        }
        let about = format!("due-{}", p.due);
        let same = |what: Option<&str>| {
            let rest = what.and_then(|w| w.strip_prefix(about.as_str()));
            rest.is_some_and(|r| r.is_empty() || r.starts_with('-'))
        };
        let cards = self.day.approvals.pending();
        let asked = cards
            .iter()
            .any(|c| c.parts.tenant_alias == p.person && same(c.order_ref.as_deref()));
        let left = self.day.outbox.items().iter().any(|i| {
            i.parts.tenant_alias == p.person
                && same(i.order_ref.as_deref())
                && match i.status {
                    ItemStatus::Undone => false,
                    ItemStatus::Staged | ItemStatus::Failed => true,
                    _ => now < i.due_at + REST_DAYS * DAY,
                }
        });
        let by_hand = self.state.hand.messages.iter().any(|m| {
            let recent = match m.sent_at.max(m.opened_at) {
                Some(at) => now < at + REST_DAYS * DAY,
                // Never opened: it waits, until it is closed.
                None => m.closed.is_none(),
            };
            m.person == p.person && m.about.is_empty() && m.due == p.due.to_string() && recent
        });
        asked || left || by_hand || self.asks_who_paid_today(&p.person, p.due, now)
    }

    /// For the row on the list: why nothing is prepared about it by hand.
    pub(crate) fn why_it_waits(&self, p: &Promise, now: u64) -> Option<Both> {
        self.automation_has(p, now).then(|| {
            both(|t| {
                pick(
                    t,
                    "An approved reminder is about this now, so no message by hand goes with it.",
                    "Pengingat yang disetujui sedang mengurus ini, jadi tidak ada pesan manual bersamanya.",
                )
                .into()
            })
        })
    }

    /// What the owner owes an answer for before somebody can go off the list. A month nobody
    /// touched goes with them.
    pub(crate) fn counts_for_leaving(&self, p: &Promise) -> bool {
        !p.month || self.touched(p)
    }
}
