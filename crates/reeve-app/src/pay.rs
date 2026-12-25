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
    AdvanceRow, ApprovePay, ChangeAdvance, ChangeCorrection, ChangePay, GiveAdvance, MarkPaid,
    NewCorrection, NewPayLine, PayCheck, PayCorrection, PayLine, PayModeIn, PayMonthView, PayRow,
    PayState, PayTotals, SlipLine, SlipView, Tongue,
};
use crate::core::Core;
use crate::parts::ListId;
use crate::pay_second::differ;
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
use reeve_verify::Lang;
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
    /// The correction of an earlier month this line comes from (T-DP-974).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub correction: Option<u32>,
}

/// A mistake in the pay of a month that was said yes to, to be put right in a later month.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Correction {
    pub id: u32,
    pub person: String,
    /// `YYYY-MM`: the month whose pay was wrong. That month does not change.
    pub for_month: String,
    pub adds: bool,
    pub amount: i64,
    pub reason: String,
    /// The month whose draft has it as a line.
    pub used_in: Option<String>,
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
    /// 0 is the first version. A change after the yes makes the next one.
    #[serde(default)]
    pub version: u32,
    /// The yes to this version, with the owner code.
    #[serde(default)]
    pub approved: Option<ApprovedPay>,
    /// The people the owner said she paid: (id, the day, unix seconds of the mark).
    #[serde(default)]
    pub paid: Vec<(String, Date, u64)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApprovedPay {
    pub hash: String,
    pub version: u32,
    pub at: u64,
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
    /// The corrections of earlier months (T-DP-974).
    pub corrections: Vec<Correction>,
    /// How many corrections were written down, so that no id is given twice.
    pub corrections_given: u32,
    /// How many steps with money in the pay had a receipt, as the state knows. `None`: not counted
    /// yet (a workspace from before).
    pub steps: Option<u32>,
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

pub(crate) fn parse_month(month: &str) -> Result<(i64, u32), No> {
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

pub(crate) fn month_key(y: i64, m: u32) -> String {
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

    /// What is open of the advances of a person for this month. The advances given up to the end
    /// of it, less what the earlier months have taken off, and never so much that a later month
    /// that was approved would have taken off more than was given by its end. What a month took
    /// when it was approved stays reserved, also while it is a draft again after a change, until
    /// a new yes replaces it. The month itself is not counted against itself.
    fn advance_open(&self, id: &str, y: i64, m: u32) -> i64 {
        let key = month_key(y, m);
        let given_by = |end_key: &str| -> i64 {
            let Ok((ey, em)) = parse_month(end_key) else {
                return 0;
            };
            let end = Date {
                year: ey,
                month: em,
                day: days_in_month(ey, em),
            };
            self.state
                .pay
                .advances
                .iter()
                .filter(|a| a.person == id && a.day <= end)
                .map(|a| a.amount)
                .sum()
        };
        let taken = |p: &PayMonth| -> i64 {
            p.advance_taken
                .iter()
                .filter(|(who, _)| who == id)
                .map(|(_, n)| *n)
                .sum()
        };
        let months = &self.state.pay.months;
        let before: i64 = months.iter().filter(|p| p.month < key).map(taken).sum();
        let mut open = given_by(&key) - before;
        for later in months.iter().filter(|p| p.month > key && taken(p) > 0) {
            let up_to: i64 = months
                .iter()
                .filter(|q| q.month <= later.month && q.month != key)
                .map(taken)
                .sum();
            open = open.min(given_by(&later.month) - up_to);
        }
        open.max(0)
    }

    /// What each person would have taken off of advances in this month, as the pay is now.
    fn advances_of(&self, y: i64, m: u32) -> Vec<(String, i64)> {
        let dim = days_in_month(y, m);
        let key = month_key(y, m);
        let stored = self.pay_month_at(&key);
        self.rows(ListId::Pay)
            .iter()
            .filter_map(|row| {
                let config = stored.and_then(|p| p.people.iter().find(|c| c.id == row.id));
                let pay = pay_of(&self.input_of(&row.id, row.number, config, y, m), dim).ok()?;
                (pay.advance_taken > 0).then(|| (row.id.clone(), pay.advance_taken))
            })
            .collect()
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
        let paid_marks = stored.map(|p| p.paid.clone()).unwrap_or_default();
        let dim = days_in_month(y, m);
        let mut people = Vec::new();
        let mut hash_parts: Vec<String> = Vec::new();
        let mut totals = Totals::default();
        let mut ready = true;
        let mut check = PayCheck {
            agrees: true,
            second_total: 0,
        };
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
            // The same person once more, from what was typed (T-DP-972).
            let again = self.second_pay(&row.id, row.number, config, &key);
            let differs = result
                .as_ref()
                .ok()
                .and_then(|first| differ(first, &again, t));
            check.agrees &= differs.is_none();
            if result.is_ok() {
                check.second_total += again.map_or(0, |f| f.pay);
            }
            let fault = result.as_ref().err().map(|f| fault_words(*f, lang(t)));
            let fault = fault.or(differs);
            ready &= fault.is_none();
            if result.is_ok() {
                totals.base += pay.base;
                totals.extra += pay.extra;
                totals.taken_off += pay.taken_off;
                totals.pay += pay.pay;
            }
            totals.advance_open += pay.advance_open_after;
            hash_parts.push(format!(
                "{}|{:?}|{}|{}",
                row.id,
                mode,
                pay.pay,
                config
                    .map(|c| {
                        c.lines
                            .iter()
                            .map(|l| format!("{}:{}:{}", l.kind, l.amount, l.reason))
                            .collect::<Vec<_>>()
                            .join(",")
                    })
                    .unwrap_or_default()
            ));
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
                paid_on: paid_marks
                    .iter()
                    .find(|(who, _, _)| *who == row.id)
                    .map(|(_, day, _)| day.to_string()),
                fault,
            });
        }
        // A total that is not the sum of what each person gets is held too.
        check.agrees &= check.second_total == totals.pay;
        ready &= check.agrees;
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
            month: key.clone(),
            month_text: format!("{} {y}", month_word(m, lang(t))),
            state: if stored.is_some_and(|p| p.approved.is_some()) {
                PayState::Approved
            } else {
                PayState::Draft
            },
            version: stored.map_or(1, |p| p.version + 1),
            hash: pay_hash(&key, stored.map_or(0, |p| p.version), &hash_parts),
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
            check,
            says: pick(
                t,
                "Reeve pays nothing. This is not checked against minimum wage, social insurance or tax.",
                "Reeve tidak membayar apa pun. Ini tidak diperiksa terhadap upah minimum, BPJS atau pajak.",
            )
            .into(),
            suggested: self.corrections_for(&key, t),
        })
    }

    /// The corrections of earlier months that wait for a pay and are not in any: suggested here,
    /// never put in by themselves.
    fn corrections_for(&self, key: &str, t: Tongue) -> Vec<PayCorrection> {
        self.state
            .pay
            .corrections
            .iter()
            .filter(|c| c.used_in.is_none() && c.for_month.as_str() < key)
            .filter(|c| self.rows(ListId::Pay).iter().any(|r| r.id == c.person))
            .map(|c| self.correction_row(c, t))
            .collect()
    }

    fn correction_row(&self, c: &Correction, t: Tongue) -> PayCorrection {
        let for_month_text = parse_month(&c.for_month).map_or_else(
            |_| c.for_month.clone(),
            |(y, m)| format!("{} {y}", month_word(m, lang(t))),
        );
        PayCorrection {
            id: c.id,
            person: c.person.clone(),
            name: self.pay_name(&c.person),
            for_month: c.for_month.clone(),
            for_month_text,
            adds: c.adds,
            amount: c.amount as u64,
            amount_text: money(c.amount, t),
            reason: c.reason.clone(),
            used_in: c.used_in.clone(),
        }
    }

    /// The list of every correction written down, in the order they were written.
    pub fn corrections_view(&self, t: Tongue) -> Vec<PayCorrection> {
        self.state
            .pay
            .corrections
            .iter()
            .map(|c| self.correction_row(c, t))
            .collect()
    }

    /// The slip of one person (T-DP-973): the base, each line with its reason, the pay, and the
    /// words that nothing was checked against the law. Reads only; no receipt, no send.
    pub fn pay_slip(&self, month: &str, id: &str, t: Tongue) -> Result<SlipView, No> {
        let view = self.pay_view(month, t)?;
        let row = view
            .people
            .iter()
            .find(|r| r.id == id)
            .ok_or_else(No::not_here)?;
        if let Some(fault) = &row.fault {
            return Err(No::not_accepted([
                &format!("No slip yet: {fault}"),
                &format!("Belum ada slip: {fault}"),
            ]));
        }
        let lines: Vec<SlipLine> = row
            .lines
            .iter()
            .map(|l| {
                let (label, sign) = match l.kind.as_str() {
                    "bonus" => (pick(t, "Bonus", "Bonus"), "+"),
                    "cut" => (pick(t, "Cut", "Potongan"), "-"),
                    "advance" => (pick(t, "Advance taken off", "Kasbon dipotong"), "-"),
                    "correction_adds" => (pick(t, "Correction, adds", "Koreksi, menambah"), "+"),
                    _ => (pick(t, "Correction, takes off", "Koreksi, mengurangi"), "-"),
                };
                SlipLine {
                    label: label.into(),
                    sign: sign.into(),
                    amount_text: l.amount_text.clone(),
                    reason: l.reason.clone(),
                }
            })
            .collect();
        let says = pick(
            t,
            "For your eyes only. Reeve does not send it. Not checked against minimum wage, social insurance or tax.",
            "Hanya untuk Anda. Reeve tidak mengirimnya. Tidak diperiksa terhadap upah minimum, BPJS atau pajak.",
        );
        let mut text = format!("{} - {}\n", row.name, view.month_text);
        let base_label = pick(t, "Base", "Dasar");
        match &row.days_text {
            Some(d) => text.push_str(&format!("{base_label} ({d}): {}\n", row.base_text)),
            None => text.push_str(&format!("{base_label}: {}\n", row.base_text)),
        }
        for l in &lines {
            text.push_str(&format!(
                "{} {}: {} ({})\n",
                l.sign, l.label, l.amount_text, l.reason
            ));
        }
        text.push_str(&format!("{}: {}\n", pick(t, "Pay", "Gaji"), row.pay_text));
        if row.advance_open_after_text != money(0, t) {
            text.push_str(&format!(
                "{}: {}\n",
                pick(t, "Advance still open", "Kasbon masih terbuka"),
                row.advance_open_after_text
            ));
        }
        let state = if row.paid_on.is_some() {
            PayState::Approved
        } else {
            view.state
        };
        match &row.paid_on {
            Some(day) => text.push_str(&format!(
                "{} {day}.\n",
                pick(t, "Marked as paid on", "Ditandai sudah dibayar pada")
            )),
            None if state == PayState::Draft => text.push_str(pick(
                t,
                "Draft: not said yes to yet.\n",
                "Draf: belum disetujui.\n",
            )),
            None => {}
        }
        text.push_str(says);
        Ok(SlipView {
            revision: view.revision,
            month: view.month.clone(),
            month_text: view.month_text.clone(),
            id: row.id.clone(),
            name: row.name.clone(),
            state,
            paid_on: row.paid_on.clone(),
            base_text: row.base_text.clone(),
            days_text: row.days_text.clone(),
            lines,
            pay_text: row.pay_text.clone(),
            advance_open_after_text: row.advance_open_after_text.clone(),
            says: says.into(),
            text,
        })
    }

    /// Writes down a mistake in the pay of a month that was said yes to. That month does not
    /// change: the correction waits for the pay of a later month and is suggested there.
    pub fn correction_add(&mut self, new: &NewCorrection, now: u64) -> Result<Both, No> {
        self.must_be_set_up()?;
        let (y, m) = parse_month(&new.for_month)?;
        let for_month = month_key(y, m);
        if !self.rows(ListId::Pay).iter().any(|r| r.id == new.person) {
            return Err(No::not_here());
        }
        let existed = self
            .pay_month_at(&for_month)
            .is_some_and(|p| p.approved.is_some() || !p.paid.is_empty());
        if !existed {
            return Err(No::not_accepted([
                "There is no pay of that month that you said yes to, so there is nothing to correct.",
                "Tidak ada gaji bulan itu yang sudah Anda setujui, jadi tidak ada yang dikoreksi.",
            ]));
        }
        let amount = i64::try_from(new.amount)
            .ok()
            .filter(|a| (1..=MAX_AMOUNT).contains(a))
            .ok_or_else(|| {
                No::not_accepted([
                    "A correction is at least Rp1, in whole rupiah.",
                    "Koreksi paling sedikit Rp1, dalam rupiah penuh.",
                ])
            })?;
        let reason = reason_of(&new.reason)
            .filter(|r| r.chars().count() <= 100)
            .ok_or_else(|| {
                No::not_accepted([
                    "A correction needs a reason of 3 to 100 characters.",
                    "Koreksi butuh alasan 3 sampai 100 huruf.",
                ])
            })?;
        let same = |c: &Correction| {
            c.person == new.person
                && c.for_month == for_month
                && c.adds == new.adds
                && c.amount == amount
                && c.reason == reason
        };
        if self.state.pay.corrections.iter().any(same) {
            return Err(No::not_accepted([
                "This correction is already written down.",
                "Koreksi ini sudah dicatat.",
            ]));
        }
        let id = self.state.pay.corrections_given + 1;
        let figures = format!("{id}|{}|{for_month}|{}|{amount}", new.person, new.adds);
        self.pay_receipt(
            &format!("correction-{id}"),
            &figures,
            "correction_written",
            now,
        )?;
        self.state.pay.corrections_given = id;
        self.state.pay.corrections.push(Correction {
            id,
            person: new.person.clone(),
            for_month,
            adds: new.adds,
            amount,
            reason,
            used_in: None,
        });
        Ok(Both::new(
            "Written down. The pay of that month does not change; the next pay shows it as a suggestion.",
            "Dicatat. Gaji bulan itu tidak berubah; gaji berikutnya menampilkannya sebagai saran.",
        ))
    }

    /// Takes away a correction that is not in any pay.
    pub fn correction_change(
        &mut self,
        id: u32,
        new: &ChangeCorrection,
        now: u64,
    ) -> Result<Both, No> {
        self.must_be_set_up()?;
        let at = self
            .state
            .pay
            .corrections
            .iter()
            .position(|c| c.id == id)
            .ok_or_else(No::not_here)?;
        if !new.remove {
            return Err(No::not_accepted([
                "Say remove to take it away.",
                "Katakan hapus untuk menghapusnya.",
            ]));
        }
        if self.state.pay.corrections[at].used_in.is_some() {
            return Err(No::not_accepted([
                "This correction is in a pay. Take the line out of that pay first.",
                "Koreksi ini ada di satu gaji. Hapus dulu barisnya dari gaji itu.",
            ]));
        }
        self.pay_receipt(
            &format!("correction-{id}"),
            &format!("{id}|removed"),
            "correction_removed",
            now,
        )?;
        self.state.pay.corrections.remove(at);
        Ok(Both::new(
            "The correction is taken away.",
            "Koreksi dihapus.",
        ))
    }

    pub(crate) fn pay_name(&self, id: &str) -> String {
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
        self.state.pay.steps = self.state.pay.steps.map(|n| n + 1);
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
            new.use_correction.is_some(),
        ];
        if said.into_iter().filter(|s| *s).count() != 1 {
            return Err(No::not_accepted([
                "Say one thing at a time: how this person is paid, a line to add, a correction to put in, or a line to take away.",
                "Katakan satu hal sekali: cara orang ini dibayar, baris yang ditambah, koreksi yang dimasukkan, atau baris yang dihapus.",
            ]));
        }
        let mut used: Option<u32> = None;
        let mut freed: Option<u32> = None;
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
                correction: None,
            });
            Both::new("The line is added.", "Baris ditambahkan.")
        } else if let Some(n) = new.use_correction {
            let c = self
                .state
                .pay
                .corrections
                .iter()
                .find(|c| c.id == n)
                .cloned()
                .ok_or_else(No::not_here)?;
            if c.person != id {
                return Err(No::not_accepted([
                    "This correction is for somebody else.",
                    "Koreksi ini untuk orang lain.",
                ]));
            }
            if let Some(month) = &c.used_in {
                return Err(No::not_accepted([
                    &format!("This correction is already in the pay of {month}."),
                    &format!("Koreksi ini sudah ada di gaji {month}."),
                ]));
            }
            if c.for_month >= key {
                return Err(No::not_accepted([
                    "A correction goes into a month after the one it is for.",
                    "Koreksi masuk ke bulan setelah bulan yang dikoreksi.",
                ]));
            }
            let for_month = parse_month(&c.for_month)
                .map(|(fy, fm)| {
                    (
                        month_word(fm, Lang::English),
                        month_word(fm, Lang::Indonesian),
                        fy,
                    )
                })
                .map_err(|_| No::not_here())?;
            config.lines.push(SavedLine {
                kind: if c.adds {
                    "correction_adds"
                } else {
                    "correction_takes_off"
                }
                .into(),
                amount: c.amount,
                reason: match t {
                    Tongue::En => format!("Fix for {} {}: {}", for_month.0, for_month.2, c.reason),
                    Tongue::Id => format!("Koreksi {} {}: {}", for_month.1, for_month.2, c.reason),
                },
                correction: Some(n),
            });
            used = Some(n);
            Both::new(
                "The correction is in this pay.",
                "Koreksi sudah ada di gaji ini.",
            )
        } else {
            let at = new.remove_line.unwrap_or(usize::MAX);
            if at >= config.lines.len() {
                return Err(No::not_here());
            }
            freed = config.lines.remove(at).correction;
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
        if self
            .pay_month_at(&key)
            .is_some_and(|p| p.paid.iter().any(|(who, _, _)| who == id))
        {
            return Err(No::not_accepted([
                "This person is marked as paid. Fix it with a correction in the next month.",
                "Orang ini sudah ditandai dibayar. Perbaiki dengan koreksi di bulan berikutnya.",
            ]));
        }
        let book = &mut self.state.pay;
        let at = match book.months.iter().position(|p| p.month == key) {
            Some(at) => at,
            None => {
                book.months.push(PayMonth {
                    month: key,
                    people: Vec::new(),
                    advance_taken: Vec::new(),
                    version: 0,
                    approved: None,
                    paid: Vec::new(),
                });
                book.months.len() - 1
            }
        };
        match book.months[at].people.iter_mut().find(|c| c.id == id) {
            Some(slot) => *slot = config,
            None => book.months[at].people.push(config),
        }
        // A change after the yes is a new version and needs a new yes. What the old version took
        // off of the advances stays reserved until the new yes replaces it: no other month can
        // use it in between, and a person who was paid keeps what was taken for them.
        let month = &mut book.months[at];
        if month.approved.take().is_some() {
            month.version += 1;
        }
        // A correction is in one pay only; a line taken away gives it back.
        let month_key = month.month.clone();
        for c in &mut book.corrections {
            if Some(c.id) == used {
                c.used_in = Some(month_key.clone());
            }
            if Some(c.id) == freed {
                c.used_in = None;
            }
        }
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

/// A short hash of what the owner looked at: who is paid how, the lines and the pay. It does not
/// depend on the language.
fn pay_hash(key: &str, version: u32, parts: &[String]) -> String {
    short_id(
        &sha256_hex(format!("{key}|{version}|{}", parts.join(";")).as_bytes()),
        16,
    )
}

impl Core {
    /// The yes to the pay of a month, with the owner code. It pays nothing.
    pub fn pay_approve(
        &mut self,
        month: &str,
        said: &ApprovePay,
        t: Tongue,
        now: u64,
    ) -> Result<Both, No> {
        self.must_be_set_up()?;
        let (y, m) = parse_month(month)?;
        let key = month_key(y, m);
        let view = self.pay_view(&key, t)?;
        if view.people.is_empty() {
            return Err(No::not_accepted([
                "There is nobody on the pay list, so there is nothing to say yes to.",
                "Tidak ada orang di daftar gaji, jadi tidak ada yang perlu disetujui.",
            ]));
        }
        if said.hash != view.hash {
            return Err(No::changed([
                "The pay changed while you looked at it. Please look at it again.",
                "Gaji berubah saat Anda melihatnya. Mohon lihat lagi.",
            ]));
        }
        if !view.ready {
            return Err(No::not_accepted([
                "Reeve cannot make these figures agree. Nothing was changed. Look at the person with the problem first.",
                "Reeve tidak bisa membuat angka-angka ini cocok. Tidak ada yang diubah. Lihat dulu orang yang bermasalah.",
            ]));
        }
        // The code first: a word that it was said is not for whoever has no code.
        self.check_code(said.owner_code.as_deref())?;
        if view.state == PayState::Approved {
            return Ok(Both::new(
                "You already said yes to this pay.",
                "Anda sudah menyetujui gaji ini.",
            ));
        }
        let taken = self.advances_of(y, m);
        // A yes for this month must not make another approved month wrong: with what this month
        // would reserve, every other approved month has to take off what it was approved with.
        let kept = self.state.pay.months.clone();
        match self.state.pay.months.iter_mut().find(|p| p.month == key) {
            Some(p) => p.advance_taken = taken.clone(),
            None => self.state.pay.months.push(PayMonth {
                month: key.clone(),
                people: Vec::new(),
                advance_taken: taken.clone(),
                version: 0,
                approved: None,
                paid: Vec::new(),
            }),
        }
        let wrong = self.state.pay.months.iter().find_map(|p| {
            let (py, pm) = parse_month(&p.month).ok()?;
            if p.month == key || p.approved.is_none() {
                return None;
            }
            let mut now = self.advances_of(py, pm);
            let mut was = p.advance_taken.clone();
            now.sort();
            was.sort();
            let who = was
                .iter()
                .chain(now.iter())
                .map(|(who, _)| who.clone())
                .find(|who| {
                    now.iter().find(|(w, _)| w == who) != was.iter().find(|(w, _)| w == who)
                })?;
            Some((p.month.clone(), who))
        });
        self.state.pay.months = kept;
        if let Some((other, who)) = wrong {
            let (oy, om) = parse_month(&other)?;
            let name = self.pay_name(&who);
            return Err(No::not_accepted([
                &format!(
                    "No: this yes would change {} {oy} for {name}, whose month was already approved. Nothing was changed.",
                    month_word(om, lang(Tongue::En))
                ),
                &format!(
                    "Tidak bisa: persetujuan ini akan mengubah {} {oy} untuk {name}, yang bulannya sudah disetujui. Tidak ada yang diubah.",
                    month_word(om, lang(Tongue::Id))
                ),
            ]));
        }
        let figures = format!(
            "{}|{}|{}|{}",
            view.hash,
            view.people.len(),
            view.totals.pay,
            view.version
        );
        self.pay_receipt(
            &format!("{key}-v{}", view.version),
            &figures,
            "pay_approved",
            now,
        )?;
        let book = &mut self.state.pay;
        let at = match book.months.iter().position(|p| p.month == key) {
            Some(at) => at,
            None => {
                book.months.push(PayMonth {
                    month: key,
                    people: Vec::new(),
                    advance_taken: Vec::new(),
                    version: 0,
                    approved: None,
                    paid: Vec::new(),
                });
                book.months.len() - 1
            }
        };
        let month = &mut book.months[at];
        month.advance_taken = taken;
        month.approved = Some(ApprovedPay {
            hash: view.hash.clone(),
            version: month.version,
            at: now,
        });
        let (en, id) = (
            self.pay_view(&self.pay_key(y, m), Tongue::En)?,
            self.pay_view(&self.pay_key(y, m), Tongue::Id)?,
        );
        Ok(Both {
            en: format!(
                "Yes, written down: {} for {} {}. Reeve pays nothing. You pay, and tell Reeve.",
                en.totals.pay_text,
                en.people.len(),
                if en.people.len() == 1 { "person" } else { "people" }
            ),
            id: format!(
                "Disetujui: {} untuk {} orang. Reeve tidak membayar apa pun. Anda membayar, lalu memberi tahu Reeve.",
                id.totals.pay_text,
                id.people.len()
            ),
        })
    }

    fn pay_key(&self, y: i64, m: u32) -> String {
        month_key(y, m)
    }

    /// The owner says she paid one person (or takes that back within ten minutes). Only after the yes.
    pub fn pay_paid(
        &mut self,
        month: &str,
        id: &str,
        said: &MarkPaid,
        now: u64,
    ) -> Result<Both, No> {
        self.must_be_set_up()?;
        let (y, m) = parse_month(month)?;
        let key = month_key(y, m);
        let at = self
            .state
            .pay
            .months
            .iter()
            .position(|p| p.month == key && p.approved.is_some())
            .ok_or_else(|| {
                No::not_accepted([
                    "Say yes to the pay first. Then you can write down that you paid.",
                    "Setujui gajinya dulu. Setelah itu Anda bisa mencatat bahwa sudah dibayar.",
                ])
            })?;
        if !self.rows(ListId::Pay).iter().any(|r| r.id == id) {
            return Err(No::not_here());
        }
        let marked = self.state.pay.months[at]
            .paid
            .iter()
            .position(|(who, _, _)| who == id);
        let figures = format!("{key}|{id}|{}", self.state.pay.months[at].version);
        if said.paid {
            if marked.is_some() {
                return Err(No::not_accepted([
                    "This person is already marked as paid.",
                    "Orang ini sudah ditandai dibayar.",
                ]));
            }
            self.pay_receipt(&format!("{key}-{id}"), &figures, "pay_paid", now)?;
            self.state.pay.months[at]
                .paid
                .push((id.to_string(), wib_day(now).0, now));
            Ok(Both::new("Written down as paid.", "Dicatat sudah dibayar."))
        } else {
            let Some(n) = marked else {
                return Err(No::not_accepted([
                    "This person is not marked as paid.",
                    "Orang ini belum ditandai dibayar.",
                ]));
            };
            if now >= self.state.pay.months[at].paid[n].2 + 600 {
                return Err(No::not_accepted([
                    "A mark can be taken back only in the ten minutes after you made it.",
                    "Tanda hanya bisa dibatalkan dalam sepuluh menit setelah Anda membuatnya.",
                ]));
            }
            self.pay_receipt(&format!("{key}-{id}"), &figures, "pay_unpaid", now)?;
            self.state.pay.months[at].paid.remove(n);
            Ok(Both::new("The mark is taken back.", "Tanda dibatalkan."))
        }
    }
}
