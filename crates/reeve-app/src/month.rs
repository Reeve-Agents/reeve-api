//! T-CN-972: the month page (BP-5.4.1.1, F-CN-07). What the owner told Reeve about money, counted
//! in the month in which it came in or went out, not in the month it is for:
//!
//! - **came in**: people marked as paid, on the day they were marked, each part that came for
//!   something a person owed (`promises.rs`), on its own day, and lines the owner typed
//!   ("typed, not checked");
//! - **went out**: a bill on the day it was marked paid (a part on its own day), a pay on the day it
//!   was marked paid, an advance on the day it was given. An advance taken off a pay is not counted
//!   again: the pay that is marked paid is already the smaller number;
//! - **still open** at the end of the month: bills not paid yet, pay approved and not yet paid,
//!   and what staff still owe of advances, a line of its own that is not counted above.
//!
//! It is not books, not a tax figure and not advice, and says so. Reeve moves no money.
//! Plan: `docs/06-design/delivery/INC-5-plan.md`, "The month page of day 31".

use crate::api::{AddTyped, ChangeTyped, Field, MonthPage, MonthPart, MonthRow, Tongue};
use crate::core::Core;
use crate::parts::ListId;
use crate::pay::{month_key, parse_month};
use crate::plan::{month_word, Both};
use crate::state::No;
use crate::words::{lang, pick};
use reeve_api::requests::wib_timestamp;
use reeve_control::cost_card::rupiah;
use reeve_control::pay_sheet::MAX_AMOUNT;
use reeve_control::schedule::{days_from_civil, days_in_month, wib_day, Date};
use reeve_control::supplier_bill::valid;
use reeve_receipts::{append_checked, sha256_hex, short_id, Body, DecisionBody};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The most lines a month can hold that the owner typed.
pub const TYPED_MAX: usize = 300;

/// One line the owner typed: money that came in and Reeve cannot know.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Typed {
    pub id: u32,
    pub day: Date,
    pub note: String,
    pub amount: i64,
    /// Unix seconds when it was typed. 0: before this was kept.
    #[serde(default)]
    pub at: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct MonthBook {
    pub typed: Vec<Typed>,
    /// How many were typed, so that no id is given twice.
    pub given: u32,
    /// How many steps with money here had a receipt, as the state knows. `None`: not counted yet.
    pub steps: Option<u32>,
}

fn money(n: i64, t: Tongue) -> String {
    rupiah(n.max(0) as u64, lang(t))
}

/// Below zero too: "-Rp1.000".
fn signed(n: i64, t: Tongue) -> String {
    if n < 0 {
        format!("-{}", rupiah(n.unsigned_abs(), lang(t)))
    } else {
        rupiah(n as u64, lang(t))
    }
}

fn iso(words: &str) -> Option<Date> {
    let mut parts = words.split('-');
    let (y, m, d) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || y.len() != 4 || m.len() != 2 || d.len() != 2 {
        return None;
    }
    valid(y.parse().ok()?, m.parse().ok()?, d.parse().ok()?)
}

fn part(mut rows: Vec<MonthRow>) -> MonthPart {
    rows.sort_by(|a, b| (&a.day, &a.what).cmp(&(&b.day, &b.what)));
    let total = rows.iter().map(|r| r.amount).sum();
    MonthPart {
        count: u32::try_from(rows.len()).unwrap_or(u32::MAX),
        rows,
        total,
        total_text: String::new(),
    }
}

fn row(what: &str, day: Date, amount: i64, t: Tongue) -> MonthRow {
    MonthRow {
        what: what.to_string(),
        day: day.to_string(),
        amount,
        amount_text: money(amount, t),
        typed_id: None,
        words: None,
    }
}

impl Core {
    fn month_receipt(&mut self, id: &str, figures: &str, action: &str, now: u64) -> Result<(), No> {
        let run = format!("month-{}", short_id(&sha256_hex(id.as_bytes()), 16));
        let ledger = self.ledger.as_mut().ok_or_else(No::stopped)?;
        self.state.month.steps = self.state.month.steps.map(|n| n + 1);
        let body = Body::Decision(DecisionBody {
            at: wib_timestamp(now as i64),
            workspace: "owner-month".into(),
            run_id: run.clone(),
            agent: "owner-month".into(),
            conversation_id: run,
            trace_hash: sha256_hex(figures.as_bytes()),
            action: Some(action.into()),
            action_class: Some("money_change".into()),
            subject: None,
        });
        append_checked(ledger, &self.scanner, &body)
            .map(|_| ())
            .map_err(|e| No::stopped_by(&e))
    }

    /// The month page. It changes nothing.
    pub fn month_page(&self, month: &str, t: Tongue) -> Result<MonthPage, No> {
        let (y, m) = parse_month(month)?;
        let key = month_key(y, m);
        let end = Date {
            year: y,
            month: m,
            day: days_in_month(y, m),
        };
        let inside = |d: Date| d.year == y && d.month == m;
        let typed_words = pick(t, "typed, not checked", "diketik, tidak diperiksa");

        // Came in: each part of something a person owed, on its own day (T-PL-750).
        let mut came = Vec::new();
        let mut parts_of = BTreeSet::new();
        for p in &self.state.promises.promises {
            let parts = p.parts.iter().filter(|x| !x.taken_back && inside(x.day));
            for part in parts {
                // The name of the day it was written down, so that a rename later moves nothing.
                let name = part
                    .named
                    .clone()
                    .unwrap_or_else(|| self.name_of(&p.person));
                let name = self.no_code(name, t);
                let what = format!("{name}, {}", p.what);
                let mut r = row(&what, part.day, i64::try_from(part.amount).unwrap_or(0), t);
                r.words = Some(pick(t, "from what they owed", "dari catatan belum masuk").into());
                came.push(r);
                parts_of.insert(p.person.as_str());
            }
        }
        for p in self.state.people.iter().chain(&self.state.gone) {
            // A month with parts of its own on that list is already counted, part by part (T-PL-751).
            let counted = |due: &String| {
                let mut all = self.state.promises.promises.iter();
                all.any(|x| {
                    x.month && x.person == p.alias && x.due.to_string() == *due && x.came() > 0
                })
            };
            for due in p.paid.iter().filter(|due| !counted(due)) {
                // A mark from before the day was kept counts in the month of its due date.
                let day = p.paid_days.get(due).unwrap_or(due);
                if let Some(d) = iso(day).filter(|d| inside(*d)) {
                    // What was kept at the press: the amount and the name of that day. A mark
                    // from before it was kept is made once at the start; here it is the person's.
                    let (amount, name) = p
                        .paid_kept
                        .get(due)
                        .map_or((p.amount, p.name.as_str()), |k| (k.amount, k.name.as_str()));
                    let name = self.no_code(name.to_string(), t);
                    let mut r = row(&name, d, i64::try_from(amount).unwrap_or(0), t);
                    // Both were written down for this person: each says which one it is, so that
                    // the same money twice is seen.
                    if parts_of.contains(p.alias.as_str()) {
                        let mark =
                            pick(t, "marked as paid under People", "ditandai lunas di Orang");
                        r.words = Some(mark.into());
                    }
                    came.push(r);
                }
            }
        }
        for k in self.state.month.typed.iter().filter(|k| inside(k.day)) {
            let mut r = row(&k.note, k.day, k.amount, t);
            r.typed_id = Some(k.id);
            r.words = Some(typed_words.into());
            came.push(r);
        }

        // Went out: bills.
        let mut bills = Vec::new();
        for kb in &self.state.bills.bills {
            for pay in kb
                .payments
                .iter()
                .filter(|p| !p.taken_back && inside(p.day))
            {
                bills.push(row(&kb.bill.supplier, pay.day, pay.amount, t));
            }
        }

        // Went out: pay on the day it was marked paid, from the pay as it was approved.
        let (mut pay_out, mut pay_open) = (Vec::new(), Vec::new());
        for pm in &self.state.pay.months {
            let approved_by = pm
                .approved
                .as_ref()
                .map(|a| wib_day(a.at).0)
                .filter(|d| *d <= end);
            if pm.paid.iter().all(|(_, d, _)| !inside(*d)) && approved_by.is_none() {
                continue;
            }
            let Ok(view) = self.pay_view(&pm.month, Tongue::En) else {
                continue;
            };
            for person in &view.people {
                let marked = pm.paid.iter().find(|(id, _, _)| *id == person.id);
                if let Some((_, day, _)) = marked.filter(|(_, d, _)| inside(*d)) {
                    pay_out.push(row(&person.name, *day, person.pay, t));
                }
                let paid_by_end = marked.is_some_and(|(_, d, _)| *d <= end);
                if let (Some(day), false, true) = (approved_by, paid_by_end, person.pay > 0) {
                    pay_open.push(row(&person.name, day, person.pay, t));
                }
            }
        }

        // Went out: advances on the day they were given.
        let advances: Vec<MonthRow> = self
            .state
            .pay
            .advances
            .iter()
            .filter(|a| inside(a.day))
            .map(|a| row(&self.pay_name_in(&a.person, &key), a.day, a.amount, t))
            .collect();

        // Still open at the end of the month: bills not paid yet.
        let mut open_bills = Vec::new();
        for kb in &self.state.bills.bills {
            if kb.bill.bill_date > end {
                continue;
            }
            let paid: i64 = kb
                .payments
                .iter()
                .filter(|p| !p.taken_back && p.day <= end)
                .map(|p| p.amount)
                .sum();
            let open = kb.total() - paid;
            if open > 0 {
                open_bills.push(row(&kb.bill.supplier, kb.bill.due_date, open, t));
            }
        }

        // What staff still owe: given by the end of the month, less what the pay took off.
        let mut owe = Vec::new();
        // Everybody who was given an advance, also somebody who is off the pay list now.
        let mut who: Vec<String> = self
            .rows(ListId::Pay)
            .iter()
            .map(|r| r.id.clone())
            .collect();
        for a in &self.state.pay.advances {
            if !who.contains(&a.person) {
                who.push(a.person.clone());
            }
        }
        for id in who {
            let r = &id;
            let given: i64 = self
                .state
                .pay
                .advances
                .iter()
                .filter(|a| a.person == *r && a.day <= end)
                .map(|a| a.amount)
                .sum();
            let taken: i64 = self
                .state
                .pay
                .months
                .iter()
                .filter(|pm| pm.month <= key)
                .flat_map(|pm| pm.advance_taken.iter())
                .filter(|(who, _)| who == r)
                .map(|(_, n)| *n)
                .sum();
            let last = self
                .state
                .pay
                .advances
                .iter()
                .filter(|a| a.person == *r && a.day <= end)
                .map(|a| a.day)
                .max();
            if let (true, Some(day)) = (given - taken > 0, last) {
                owe.push(row(&self.pay_name_in(r, &key), day, given - taken, t));
            }
        }

        let finish = |rows: Vec<MonthRow>| {
            let mut p = part(rows);
            p.total_text = money(p.total, t);
            p
        };
        let (came_in, went_out_bills, went_out_pay) =
            (finish(came), finish(bills), finish(pay_out));
        let (went_out_advances, open_bills, open_pay) =
            (finish(advances), finish(open_bills), finish(pay_open));
        let staff_owe = finish(owe);
        let went_out = went_out_bills.total + went_out_pay.total + went_out_advances.total;
        let left = came_in.total - went_out;
        let left_if_paid = left - open_bills.total - open_pay.total;
        let empty = [
            &came_in,
            &went_out_bills,
            &went_out_pay,
            &went_out_advances,
            &open_bills,
            &open_pay,
            &staff_owe,
        ]
        .iter()
        .all(|p| p.rows.is_empty());
        let month_text = format!("{} {y}", month_word(m, lang(t)));
        let says = pick(
            t,
            "This is a list of what you told Reeve. It is not your books, not a tax figure and not advice. Sales you did not type are not here.",
            "Ini daftar apa yang Anda sampaikan kepada Reeve. Ini bukan pembukuan, bukan angka pajak dan bukan saran. Penjualan yang tidak Anda ketik tidak ada di sini.",
        )
        .to_string();
        let mut page = MonthPage {
            revision: self.state.revision,
            month: key,
            month_text,
            went_out_pay_and_advances_text: money(went_out_pay.total + went_out_advances.total, t),
            went_out,
            went_out_text: money(went_out, t),
            left,
            left_text: signed(left, t),
            left_if_paid,
            left_if_paid_text: signed(left_if_paid, t),
            came_in,
            went_out_bills,
            went_out_pay,
            went_out_advances,
            open_bills,
            open_pay,
            staff_owe,
            empty,
            says,
            text: String::new(),
        };
        page.text = month_text_of(&page, t);
        Ok(page)
    }

    /// A line the owner types: money that came in, which Reeve cannot know.
    pub fn typed_add(&mut self, month: &str, new: &AddTyped, now: u64) -> Result<Both, No> {
        self.must_be_set_up()?;
        let (y, m) = parse_month(month)?;
        let end = Date {
            year: y,
            month: m,
            day: days_in_month(y, m),
        };
        let note = note_of(&new.note)?;
        let amount = amount_of(new.amount)?;
        let today = wib_day(now).0;
        let start = Date { day: 1, ..end };
        let day = match &new.day {
            Some(words) => iso(words)
                .filter(|d| d.year == y && d.month == m)
                .ok_or_else(|| {
                    No::not_accepted([
                        "The day has to be in this month, written like 2027-03-17.",
                        "Harinya harus di bulan ini, ditulis seperti 2027-03-17.",
                    ])
                    .at(Field::Day)
                })?,
            None if today.year == y && today.month == m => today,
            None if days_from_civil(today) > days_from_civil(end) => end,
            None => start,
        };
        if self.state.month.typed.len() >= TYPED_MAX {
            return Err(No::not_accepted([
                "That is as many typed lines as Reeve keeps. Remove one first.",
                "Hanya sebanyak itu baris ketikan yang disimpan Reeve. Hapus satu dulu.",
            ]));
        }
        let flat = |s: &str| s.to_lowercase();
        let same = self.state.month.typed.iter().filter(|k| {
            k.amount == amount
                && (k.day.year, k.day.month) == (y, m)
                && flat(&k.note) == flat(&note)
        });
        self.other_money(new.amount, same.map(|k| k.at), new.again, now)?;
        let id = self.state.month.given + 1;
        self.month_receipt(
            &format!("typed-{id}"),
            &format!("{id}|{amount}|{day}"),
            "typed_added",
            now,
        )?;
        self.state.month.given = id;
        self.state.month.typed.push(Typed {
            id,
            day,
            note,
            amount,
            at: now,
        });
        Ok(Both::new(
            "Written down as typed, not checked.",
            "Dicatat sebagai diketik, tidak diperiksa.",
        ))
    }

    /// Changes or takes away a typed line.
    pub fn typed_change(
        &mut self,
        month: &str,
        id: u32,
        new: &ChangeTyped,
        now: u64,
    ) -> Result<Both, No> {
        self.must_be_set_up()?;
        let (y, m) = parse_month(month)?;
        let at = self
            .state
            .month
            .typed
            .iter()
            .position(|k| k.id == id && k.day.year == y && k.day.month == m)
            .ok_or_else(No::not_here)?;
        if new.remove {
            let k = self.state.month.typed[at].clone();
            self.month_receipt(
                &format!("typed-{id}"),
                &format!("{id}|{}|removed", k.amount),
                "typed_removed",
                now,
            )?;
            self.state.month.typed.remove(at);
            return Ok(Both::new(
                "The typed line is taken away.",
                "Baris ketikan dihapus.",
            ));
        }
        if new.note.is_none() && new.amount.is_none() {
            return Err(No::not_accepted([
                "Say what to change: the note or the amount.",
                "Katakan apa yang diubah: catatan atau jumlahnya.",
            ]));
        }
        let note = new.note.as_deref().map(note_of).transpose()?;
        let amount = new.amount.map(amount_of).transpose()?;
        let mut k = self.state.month.typed[at].clone();
        k.note = note.unwrap_or(k.note);
        k.amount = amount.unwrap_or(k.amount);
        self.month_receipt(
            &format!("typed-{id}"),
            &format!("{id}|{}|changed", k.amount),
            "typed_changed",
            now,
        )?;
        self.state.month.typed[at] = k;
        Ok(Both::new("Changed.", "Diubah."))
    }
}

/// 3 to 80 characters, with no line break or other control character.
fn note_of(words: &str) -> Result<String, No> {
    let note = words.trim();
    let n = note.chars().count();
    if !(3..=80).contains(&n) || note.chars().any(char::is_control) {
        return Err(No::not_accepted([
            "A note is 3 to 80 characters, on one line.",
            "Catatan 3 sampai 80 karakter, dalam satu baris.",
        ])
        .at(Field::Note));
    }
    Ok(note.to_string())
}

fn amount_of(amount: u64) -> Result<i64, No> {
    i64::try_from(amount)
        .ok()
        .filter(|a| (1..=MAX_AMOUNT).contains(a))
        .ok_or_else(|| {
            No::not_accepted([
                "An amount is at least Rp1, in whole rupiah.",
                "Jumlah paling sedikit Rp1, dalam rupiah penuh.",
            ])
            .at(Field::Amount)
        })
}

/// One block of the plain text: its title and total, then one line for each row.
fn block(out: &mut String, title: &str, part: &MonthPart, always: bool, t: Tongue) {
    if part.rows.is_empty() && !always {
        return;
    }
    out.push_str(&format!("{title}: {}\n", part.total_text));
    for r in &part.rows {
        let tag = r
            .words
            .as_deref()
            .map(|w| format!(" ({w})"))
            .unwrap_or_default();
        // The day in words, as on the screen: the month and the year head the text.
        let on = iso(&r.day).map_or_else(
            || r.day.clone(),
            |d| format!("{} {}", d.day, month_word(d.month, lang(t))),
        );
        out.push_str(&format!("  {on} {}: {}{tag}\n", r.what, r.amount_text));
    }
}

/// The page in plain words, to copy.
fn month_text_of(p: &MonthPage, t: Tongue) -> String {
    let mut out = format!("{}\n", p.month_text);
    block(&mut out, pick(t, "Came in", "Masuk"), &p.came_in, true, t);
    block(
        &mut out,
        pick(t, "Went out, bills", "Keluar, tagihan"),
        &p.went_out_bills,
        true,
        t,
    );
    block(
        &mut out,
        pick(t, "Went out, pay", "Keluar, gaji"),
        &p.went_out_pay,
        true,
        t,
    );
    block(
        &mut out,
        pick(t, "Went out, advances", "Keluar, kasbon"),
        &p.went_out_advances,
        true,
        t,
    );
    out.push_str(&format!(
        "{}: {}\n{}: {}\n",
        pick(t, "Went out together", "Keluar seluruhnya"),
        p.went_out_text,
        pick(t, "Came in minus went out", "Masuk dikurangi keluar"),
        p.left_text
    ));
    block(
        &mut out,
        pick(t, "Still open, bills", "Masih terbuka, tagihan"),
        &p.open_bills,
        false,
        t,
    );
    block(
        &mut out,
        pick(
            t,
            "Pay approved, not yet paid",
            "Gaji disetujui, belum dibayar",
        ),
        &p.open_pay,
        false,
        t,
    );
    out.push_str(&format!(
        "{}: {}\n",
        pick(
            t,
            "Came in minus went out, if everything still open is paid",
            "Masuk dikurangi keluar, kalau semua yang masih terbuka dibayar"
        ),
        p.left_if_paid_text
    ));
    block(
        &mut out,
        pick(
            t,
            "Staff owe you (not counted above)",
            "Karyawan berutang pada Anda (tidak dihitung di atas)",
        ),
        &p.staff_owe,
        false,
        t,
    );
    out.push_str(&p.says);
    out
}
