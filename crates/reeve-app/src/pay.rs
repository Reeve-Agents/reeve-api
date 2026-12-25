//! T-PL-971: BP-6.3.1, F-DP-08, BR-030. The pay of a month, from the pay list of R2: how each person
//! is paid (the amount of the list, or a rate and the days worked in halves), the lines after it
//! (bonus, cut, advance taken off, correction, each with a reason), and the advances that were
//! given. The figures are made by `reeve_control::pay_sheet`. Reeve pays nothing and sends nothing.
//!
//! Names stay in the state and on the screens; a receipt holds the id of a row (`pay-1`), a hash of
//! the figures and no name and no sum. A draft changes without a receipt: it is not money yet. The
//! yes and the marks of "paid" come in the next step of the plan (T-CT-971).
//! Plan: `docs/06-design/delivery/INC-5-plan.md`.

use crate::api::{
    AdvanceRow, ChangeAdvance, ChangePay, GiveAdvance, NewPayLine, PayLine, PayModeIn,
    PayMonthView, PayRow, PayState, PayTotals, Tongue,
};
use crate::core::Core;
use crate::parts::ListId;
use crate::plan::{month_word, Both};
use crate::state::No;
use crate::words::{lang, pick};
use reeve_api::requests::wib_timestamp;
use reeve_control::cost_card::rupiah;
use reeve_control::pay_sheet::{
    fault_words, pay_of, reason_of, Kind, Line, Mode, PersonInput, PersonPay, Totals, MAX_AMOUNT,
};
use reeve_control::schedule::{days_in_month, wib_day, Date};
use reeve_control::supplier_bill::{read_date, Lean};
use reeve_receipts::{append_checked, sha256_hex, short_id, Body, DecisionBody};
use serde::{Deserialize, Serialize};

const MONEY_CLASS: &str = "money_change";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SavedMode {
    Fixed { amount: i64 },
    Daily { rate: i64, halves: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedLine {
    pub kind: String,
    pub amount: i64,
    pub reason: String,
}

/// What the owner set for one person in one month.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PayConfig {
    /// The id of the row on the pay list.
    pub id: String,
    /// `None`: the amount of the pay list, as it is now.
    pub mode: Option<SavedMode>,
    pub lines: Vec<SavedLine>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PayMonth {
    /// `YYYY-MM`.
    pub month: String,
    pub people: Vec<PayConfig>,
    /// What each person had taken off of advances when the month was approved: (id, rupiah).
    #[serde(default)]
    pub advance_taken: Vec<(String, i64)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Advance {
    pub id: u32,
    pub person: String,
    pub day: Date,
    pub amount: i64,
    pub reason: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct PayBook {
    pub months: Vec<PayMonth>,
    pub advances: Vec<Advance>,
    /// How many advances were written down, so that no id is given twice.
    pub given: u32,
}

fn kind_of(word: &str) -> Option<Kind> {
    Some(match word {
        "bonus" => Kind::Bonus,
        "cut" => Kind::Cut,
        "advance" => Kind::Advance,
        "correction_adds" => Kind::CorrectionAdds,
        "correction_takes_off" => Kind::CorrectionTakesOff,
        _ => return None,
    })
}

fn parse_month(month: &str) -> Result<(i64, u32), No> {
    let bad = || {
        No::not_accepted([
            "A month is written like 2027-03.",
            "Bulan ditulis seperti 2027-03.",
        ])
    };
    let (y, m) = month.split_once('-').ok_or_else(bad)?;
    let (y, m): (i64, u32) = (y.parse().map_err(|_| bad())?, m.parse().map_err(|_| bad())?);
    ((2000..=2100).contains(&y) && (1..=12).contains(&m) && month.len() == 7)
        .then_some((y, m))
        .ok_or_else(bad)
}

fn month_key(y: i64, m: u32) -> String {
    format!("{y:04}-{m:02}")
}

fn money(n: i64, t: Tongue) -> String {
    rupiah(n.max(0) as u64, lang(t))
}

fn days_text(halves: u32, t: Tongue) -> String {
    let sep = pick(t, ".", ",");
    let n = halves / 2;
    let days = if halves % 2 == 1 {
        format!("{n}{sep}5")
    } else {
        n.to_string()
    };
    format!("{days} {}", pick(t, "days", "hari"))
}

fn mode_of(m: Option<SavedMode>, list_amount: u64) -> Mode {
    match m {
        Some(SavedMode::Fixed { amount }) => Mode::Fixed { amount },
        Some(SavedMode::Daily { rate, halves }) => Mode::Daily { rate, halves },
        None => Mode::Fixed {
            amount: i64::try_from(list_amount).unwrap_or(i64::MAX),
        },
    }
}

fn line_of(l: &SavedLine) -> Option<Line> {
    Some(Line {
        kind: kind_of(&l.kind)?,
        amount: l.amount,
        reason: l.reason.clone(),
    })
}

impl Core {
    fn pay_month_at(&self, key: &str) -> Option<&PayMonth> {
        self.state.pay.months.iter().find(|m| m.month == key)
    }

    /// What is open of the advances of a person for this month: what was given up to the end of it,
    /// less what the months approved before it have taken off.
    fn advance_open(&self, id: &str, y: i64, m: u32) -> i64 {
        let end = Date {
            year: y,
            month: m,
            day: days_in_month(y, m),
        };
        let key = month_key(y, m);
        let given: i64 = self
            .state
            .pay
            .advances
            .iter()
            .filter(|a| a.person == id && a.day <= end)
            .map(|a| a.amount)
            .sum();
        let taken: i64 = self
            .state
            .pay
            .months
            .iter()
            .filter(|p| p.month < key)
            .flat_map(|p| p.advance_taken.iter())
            .filter(|(who, _)| who == id)
            .map(|(_, n)| *n)
            .sum();
        (given - taken).max(0)
    }

    fn input_of(
        &self,
        id: &str,
        list_amount: u64,
        config: Option<&PayConfig>,
        y: i64,
        m: u32,
    ) -> PersonInput {
        PersonInput {
            alias: id.to_string(),
            mode: mode_of(config.and_then(|c| c.mode), list_amount),
            lines: config
                .map(|c| c.lines.iter().filter_map(line_of).collect())
                .unwrap_or_default(),
            advance_open: self.advance_open(id, y, m),
        }
    }

    pub fn pay_view(&self, month: &str, t: Tongue) -> Result<PayMonthView, No> {
        let (y, m) = parse_month(month)?;
        let key = month_key(y, m);
        let stored = self.pay_month_at(&key);
        let dim = days_in_month(y, m);
        let mut people = Vec::new();
        let mut totals = Totals::default();
        let mut ready = true;
        for row in self.rows(ListId::Pay) {
            let config = stored.and_then(|p| p.people.iter().find(|c| c.id == row.id));
            let input = self.input_of(&row.id, row.number, config, y, m);
            let result = pay_of(&input, dim);
            let saved = config.and_then(|c| c.mode);
            let mode = match mode_of(saved, row.number) {
                Mode::Fixed { amount } => PayModeIn::Fixed {
                    amount: amount.max(0) as u64,
                },
                Mode::Daily { rate, halves } => PayModeIn::Daily {
                    rate: rate.max(0) as u64,
                    halves,
                },
            };
            let lines = config
                .map(|c| {
                    c.lines
                        .iter()
                        .enumerate()
                        .map(|(i, l)| PayLine {
                            index: i,
                            kind: l.kind.clone(),
                            amount_text: money(l.amount, t),
                            reason: l.reason.clone(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            let pay = result.as_ref().ok().cloned().unwrap_or_else(|| PersonPay {
                alias: row.id.clone(),
                base: 0,
                extra: 0,
                taken_off: 0,
                advance_taken: 0,
                pay: 0,
                advance_open_after: input.advance_open,
                advance_clipped: false,
            });
            let fault = result.as_ref().err().map(|f| fault_words(*f, lang(t)));
            ready &= fault.is_none();
            if fault.is_none() {
                totals.base += pay.base;
                totals.extra += pay.extra;
                totals.taken_off += pay.taken_off;
                totals.pay += pay.pay;
            }
            totals.advance_open += pay.advance_open_after;
            people.push(PayRow {
                id: row.id.clone(),
                name: row.name.clone(),
                days_text: match mode {
                    PayModeIn::Daily { halves, .. } => Some(days_text(halves, t)),
                    PayModeIn::Fixed { .. } => None,
                },
                mode,
                base_text: money(pay.base, t),
                lines,
                extra_text: money(pay.extra, t),
                taken_off_text: money(pay.taken_off, t),
                pay: pay.pay,
                pay_text: money(pay.pay, t),
                advance_open_text: money(input.advance_open, t),
                advance_open_after_text: money(pay.advance_open_after, t),
                advance_clipped: pay.advance_clipped,
                paid_on: None,
                fault,
            });
        }
        let end = Date {
            year: y,
            month: m,
            day: dim,
        };
        let advances = self
            .state
            .pay
            .advances
            .iter()
            .filter(|a| a.day <= end)
            .map(|a| AdvanceRow {
                id: a.id,
                person: a.person.clone(),
                name: self.pay_name(&a.person),
                date: a.day.to_string(),
                amount_text: money(a.amount, t),
                reason: a.reason.clone(),
                can_remove: self.advance_free(a),
            })
            .collect();
        Ok(PayMonthView {
            revision: self.state.revision,
            month: key,
            month_text: format!("{} {y}", month_word(m, lang(t))),
            state: PayState::Draft,
            version: 1,
            people,
            totals: PayTotals {
                base_text: money(totals.base, t),
                extra_text: money(totals.extra, t),
                taken_off_text: money(totals.taken_off, t),
                pay: totals.pay,
                pay_text: money(totals.pay, t),
                advance_open_text: money(totals.advance_open, t),
            },
            advances,
            ready,
            says: pick(
                t,
                "Reeve pays nothing. This is not checked against minimum wage, social insurance or tax.",
                "Reeve tidak membayar apa pun. Ini tidak diperiksa terhadap upah minimum, BPJS atau pajak.",
            )
            .into(),
        })
    }

    fn pay_name(&self, id: &str) -> String {
        self.rows(ListId::Pay)
            .iter()
            .find(|r| r.id == id)
            .map_or_else(String::new, |r| r.name.clone())
    }

    /// An advance can be taken off the list while no approved month has taken any of that
    /// person's advances.
    fn advance_free(&self, a: &Advance) -> bool {
        !self
            .state
            .pay
            .months
            .iter()
            .flat_map(|p| p.advance_taken.iter())
            .any(|(who, n)| *who == a.person && *n > 0)
    }

    fn pay_receipt(&mut self, id: &str, figures: &str, action: &str, now: u64) -> Result<(), No> {
        let run = format!("pay-{}", short_id(&sha256_hex(id.as_bytes()), 16));
        let ledger = self.ledger.as_mut().ok_or_else(No::stopped)?;
        let body = Body::Decision(DecisionBody {
            at: wib_timestamp(now as i64),
            workspace: "owner-pay".into(),
            run_id: run.clone(),
            agent: "owner-pay".into(),
            conversation_id: run,
            trace_hash: sha256_hex(figures.as_bytes()),
            action: Some(action.into()),
            action_class: Some(MONEY_CLASS.into()),
            subject: None,
        });
        append_checked(ledger, &self.scanner, &body)
            .map(|_| ())
            .map_err(|e| No::stopped_by(&e))
    }

    /// One change for a person in a month: how they are paid, a line to add, or a line to take away.
    /// Nothing is saved that would leave a pay that cannot be made.
    pub fn pay_change(
        &mut self,
        month: &str,
        id: &str,
        new: &ChangePay,
        t: Tongue,
    ) -> Result<Both, No> {
        self.must_be_set_up()?;
        let (y, m) = parse_month(month)?;
        let key = month_key(y, m);
        let row = self
            .rows(ListId::Pay)
            .iter()
            .find(|r| r.id == id)
            .cloned()
            .ok_or_else(No::not_here)?;
        let said = [
            new.mode.is_some(),
            new.add_line.is_some(),
            new.remove_line.is_some(),
        ];
        if said.into_iter().filter(|s| *s).count() != 1 {
            return Err(No::not_accepted([
                "Say one thing at a time: how this person is paid, a line to add, or a line to take away.",
                "Katakan satu hal sekali: cara orang ini dibayar, baris yang ditambah, atau baris yang dihapus.",
            ]));
        }
        let mut config = self
            .pay_month_at(&key)
            .and_then(|p| p.people.iter().find(|c| c.id == id))
            .cloned()
            .unwrap_or(PayConfig {
                id: id.to_string(),
                mode: None,
                lines: Vec::new(),
            });
        let message = if let Some(mode) = new.mode {
            config.mode = Some(match mode {
                PayModeIn::Fixed { amount } => SavedMode::Fixed {
                    amount: i64::try_from(amount).unwrap_or(i64::MAX),
                },
                PayModeIn::Daily { rate, halves } => SavedMode::Daily {
                    rate: i64::try_from(rate).unwrap_or(i64::MAX),
                    halves,
                },
            });
            Both::new(
                "How this person is paid is changed.",
                "Cara membayar orang ini diubah.",
            )
        } else if let Some(NewPayLine {
            kind,
            amount,
            reason,
        }) = &new.add_line
        {
            let r = reason_of(reason).ok_or_else(|| {
                No::not_accepted([
                    "Every line needs a reason of 3 to 120 characters.",
                    "Setiap baris butuh alasan 3 sampai 120 huruf.",
                ])
            })?;
            kind_of(kind).ok_or_else(|| {
                No::not_accepted([
                    "A line is a bonus, a cut, an advance, or a correction.",
                    "Baris adalah bonus, potongan, uang muka, atau koreksi.",
                ])
            })?;
            config.lines.push(SavedLine {
                kind: kind.clone(),
                amount: i64::try_from(*amount).unwrap_or(i64::MAX),
                reason: r,
            });
            Both::new("The line is added.", "Baris ditambahkan.")
        } else {
            let at = new.remove_line.unwrap_or(usize::MAX);
            if at >= config.lines.len() {
                return Err(No::not_here());
            }
            config.lines.remove(at);
            Both::new("The line is taken away.", "Baris dihapus.")
        };
        // The pay has to be possible before anything is kept.
        let input = self.input_of(id, row.number, Some(&config), y, m);
        if let Err(f) = pay_of(&input, days_in_month(y, m)) {
            let words = [
                fault_words(f, lang(Tongue::En)),
                fault_words(f, lang(Tongue::Id)),
            ];
            return Err(No::not_accepted([&words[0], &words[1]]));
        }
        let book = &mut self.state.pay;
        let at = match book.months.iter().position(|p| p.month == key) {
            Some(at) => at,
            None => {
                book.months.push(PayMonth {
                    month: key,
                    people: Vec::new(),
                    advance_taken: Vec::new(),
                });
                book.months.len() - 1
            }
        };
        match book.months[at].people.iter_mut().find(|c| c.id == id) {
            Some(slot) => *slot = config,
            None => book.months[at].people.push(config),
        }
        let _ = t;
        Ok(message)
    }

    /// Writes down money given to a person before their pay. It leaves a receipt: it is money out.
    pub fn advance_give(&mut self, new: &GiveAdvance, now: u64) -> Result<Both, No> {
        self.must_be_set_up()?;
        let row = self
            .rows(ListId::Pay)
            .iter()
            .find(|r| r.id == new.person)
            .cloned()
            .ok_or_else(No::not_here)?;
        let amount = i64::try_from(new.amount)
            .ok()
            .filter(|a| (1..=MAX_AMOUNT).contains(a))
            .ok_or_else(|| {
                No::not_accepted([
                    "An advance is at least Rp1, in whole rupiah.",
                    "Uang muka paling sedikit Rp1, dalam rupiah penuh.",
                ])
            })?;
        let reason = reason_of(&new.reason).ok_or_else(|| {
            No::not_accepted([
                "Write why, in 3 to 120 characters.",
                "Tulis alasannya, 3 sampai 120 huruf.",
            ])
        })?;
        let today = wib_day(now).0;
        let day = match new.date.as_deref().map(str::trim).filter(|d| !d.is_empty()) {
            None => today,
            Some(d) => read_date(d, today, Lean::Back)
                .filter(|d| {
                    *d <= today
                        && (reeve_control::schedule::days_from_civil(today)
                            - reeve_control::schedule::days_from_civil(*d))
                            <= 400
                })
                .ok_or_else(|| {
                    No::not_accepted([
                        "The day is today or before, written like 2027-03-08.",
                        "Harinya hari ini atau sebelumnya, ditulis seperti 2027-03-08.",
                    ])
                })?,
        };
        let id = self.state.pay.given + 1;
        let figures = format!("advance|{id}|{}|{amount}|{day}", row.id);
        self.pay_receipt(&format!("advance-{id}"), &figures, "advance_given", now)?;
        self.state.pay.given = id;
        self.state.pay.advances.push(Advance {
            id,
            person: row.id,
            day,
            amount,
            reason,
        });
        Ok(Both::new(
            "Written down as money given. It counts on the day you gave it.",
            "Dicatat sebagai uang yang diberikan. Dihitung pada hari Anda memberikannya.",
        ))
    }

    pub fn advance_change(&mut self, id: u32, new: &ChangeAdvance, now: u64) -> Result<Both, No> {
        self.must_be_set_up()?;
        let at = self
            .state
            .pay
            .advances
            .iter()
            .position(|a| a.id == id)
            .ok_or_else(No::not_here)?;
        if !new.remove {
            return Err(No::not_accepted([
                "There is nothing to change: you can only take it off the list.",
                "Tidak ada yang diubah: Anda hanya bisa menghapusnya dari daftar.",
            ]));
        }
        let a = self.state.pay.advances[at].clone();
        if !self.advance_free(&a) {
            return Err(No::not_accepted([
                "A pay already took off some of the advances of this person, so this one stays.",
                "Gaji sudah memotong sebagian uang muka orang ini, jadi yang ini tetap.",
            ]));
        }
        let figures = format!("advance|{id}|{}|{}", a.person, a.amount);
        self.pay_receipt(&format!("advance-{id}"), &figures, "advance_removed", now)?;
        self.state.pay.advances.remove(at);
        Ok(Both::new("It is off the list.", "Dihapus dari daftar."))
    }
}
