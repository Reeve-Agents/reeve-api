//! T-PL-970: BP-5.2.1, F-CN-07. The supplier bills the owner typed or pasted, kept in the state
//! with the checks that were made, and the receipts for them. Reeve pays nothing: the owner pays
//! in their own bank app and tells Reeve (the next step of the plan).
//!
//! The words of a supplier stay in the state and the screens. A receipt holds a code (`S01`), the
//! id of the bill and a hash of its figures.
//! Plan: `docs/06-design/delivery/INC-5-plan.md`.

use crate::api::{
    AddBill, ApproveWeek, BillAdded, BillAsk, BillCheck, BillDone, BillLine, BillPayment,
    BillPreview, BillRead, BillRow, BillState, BillWordsIn, Bills, BillsDue, BillsWeek, ChangeBill,
    FieldWords, LineWordsIn, ReadBill, Tongue, UnreadLine, WeekItem, WeekLimit,
};
use crate::core::Core;
use crate::plan::{month_word, Both};
use crate::state::No;
use crate::words::{lang, pick};
use reeve_api::requests::wib_timestamp;
use reeve_control::bill_check::Code;
use reeve_control::bill_check::{
    check_bill, check_words, maybe_same_supplier, same_name, same_supplier, Check, Kept,
};
use reeve_control::bill_free::{read_free_with, FreeReading};
use reeve_control::bill_text::{fault_words, read_text, TextFault};
use reeve_control::cost_card::rupiah;
use reeve_control::schedule::{days_from_civil, wib_day, Date};
use reeve_control::supplier_bill::{
    ask_words, due_question_words, read_bill, refusal_words, Answer, Ask, Bill, BillWords, Field,
    LineKind, LineWords, MAX_AMOUNT,
};
use reeve_receipts::{append_checked, sha256_hex, short_id, Body, DecisionBody};
use serde::{Deserialize, Serialize};

/// Bills with a bill date in one month.
const MAX_PER_MONTH: usize = 300;
const MIN_REASON: usize = 3;
const MAX_REASON: usize = 120;
const MONEY_CLASS: &str = "money_change";

/// What is kept of a bill after the owner added it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeptBill {
    pub id: String,
    pub supplier_code: String,
    pub bill: Bill,
    /// Unix seconds when it was added.
    pub added: u64,
    /// The reason, when the owner kept the total the bill says and not the sum of the lines.
    pub kept_written: Option<String>,
    /// The checks that were shown when it was added.
    pub accepted: Vec<String>,
    pub payments: Vec<Payment>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Payment {
    pub id: u32,
    /// Unix seconds when the owner marked it.
    pub at: u64,
    pub day: Date,
    pub amount: i64,
    pub taken_back: bool,
    /// Marked while a list was approved for this week and this bill was not on it.
    #[serde(default)]
    pub outside_list: bool,
}

impl KeptBill {
    /// The total that counts: the sum of the lines, or the written one the owner kept.
    pub fn total(&self) -> i64 {
        match (&self.kept_written, self.bill.written_total) {
            (Some(_), Some(w)) => w,
            _ => self.bill.total,
        }
    }

    pub fn paid(&self) -> i64 {
        self.payments
            .iter()
            .filter(|p| !p.taken_back)
            .map(|p| p.amount)
            .sum()
    }

    pub fn open(&self) -> i64 {
        (self.total() - self.paid()).max(0)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct BillBook {
    pub bills: Vec<KeptBill>,
    /// How many ids were given, so that none is given twice.
    pub given: u32,
    /// (code, first name written) of every supplier. The code is what receipts hold.
    pub suppliers: Vec<(String, String)>,
    /// Pairs of names that the owner said are one supplier.
    pub same: Vec<(String, String)>,
    /// How many steps with money in the bills had a receipt, as the state knows. `None`: not
    /// counted yet (a workspace from before).
    #[serde(default)]
    pub steps: Option<u32>,
    /// The most the owner wants to pay in one week. Only a warning.
    pub week_limit: Option<i64>,
    /// The day the limit was set. It holds for the seven days from then.
    #[serde(default)]
    pub week_limit_from: Option<Date>,
    /// The last list of the week that the owner said yes to.
    pub approved: Option<ApprovedWeek>,
}

/// The list the owner said yes to: what it was, so that a change shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApprovedWeek {
    pub hash: String,
    pub bills: Vec<String>,
    /// What was open on each bill when the owner said yes: (id, rupiah).
    #[serde(default)]
    pub items: Vec<(String, i64)>,
    pub from: Date,
    pub to: Date,
    pub at: u64,
}

fn field_name(f: Field) -> String {
    match f {
        Field::Supplier => "supplier".into(),
        Field::Number => "number".into(),
        Field::Part => "part".into(),
        Field::BillDate => "bill_date".into(),
        Field::Due => "due".into(),
        Field::Total => "total".into(),
        Field::Note => "note".into(),
        Field::Lines => "lines".into(),
        Field::What(i) => format!("what:{i}"),
        Field::Quantity(i) => format!("quantity:{i}"),
        Field::Price(i) => format!("price:{i}"),
        Field::LineTotal(i) => format!("line_total:{i}"),
    }
}

fn field_of(name: &str) -> Option<Field> {
    let (word, n) = match name.split_once(':') {
        Some((w, n)) => (w, Some(n.parse::<usize>().ok()?)),
        None => (name, None),
    };
    Some(match (word, n) {
        ("supplier", None) => Field::Supplier,
        ("number", None) => Field::Number,
        ("part", None) => Field::Part,
        ("bill_date", None) => Field::BillDate,
        ("due", None) => Field::Due,
        ("total", None) => Field::Total,
        ("note", None) => Field::Note,
        ("lines", None) => Field::Lines,
        ("what", Some(i)) => Field::What(i),
        ("quantity", Some(i)) => Field::Quantity(i),
        ("price", Some(i)) => Field::Price(i),
        ("line_total", Some(i)) => Field::LineTotal(i),
        _ => return None,
    })
}

fn words_of(w: &BillWordsIn) -> BillWords {
    BillWords {
        supplier: w.supplier.clone(),
        number: w.number.clone(),
        part: w.part.clone(),
        bill_date: w.bill_date.clone(),
        due: w.due.clone(),
        total: w.total.clone(),
        note: w.note.clone(),
        lines: w
            .lines
            .iter()
            .map(|l| LineWords {
                kind: LineKind::from_name(&l.kind),
                what: l.what.clone(),
                quantity: l.quantity.clone(),
                price: l.price.clone(),
                total: l.total.clone(),
            })
            .collect(),
    }
}

pub(crate) fn quantity_text(milli: i64, unit: &str, t: Tongue) -> String {
    let (whole, frac) = (milli / 1000, milli % 1000);
    let sep = pick(t, ".", ",");
    let number = if frac == 0 {
        whole.to_string()
    } else {
        format!("{whole}{sep}{}", format!("{frac:03}").trim_end_matches('0'))
    };
    if unit.is_empty() {
        number
    } else {
        format!("{number} {unit}")
    }
}

fn money(n: i64, t: Tongue) -> String {
    rupiah(n.max(0) as u64, lang(t))
}

/// "in 3 days", "today", "overdue since 22 March".
fn due_words(due: Date, today: Date, t: Tongue) -> String {
    let n = days_from_civil(due) - days_from_civil(today);
    match n {
        n if n < 0 => format!(
            "{} {} {}",
            pick(t, "overdue since", "lewat sejak"),
            due.day,
            month_word(due.month, lang(t))
        ),
        0 => pick(t, "today", "hari ini").into(),
        1 => pick(t, "tomorrow", "besok").into(),
        n => match t {
            Tongue::En => format!("in {n} days"),
            Tongue::Id => format!("{n} hari lagi"),
        },
    }
}

fn line_rows(lines: &[reeve_control::supplier_bill::Line], t: Tongue) -> Vec<BillLine> {
    lines
        .iter()
        .map(|l| BillLine {
            kind: match l.kind {
                LineKind::Goods => String::new(),
                other => other.name().to_string(),
            },
            sign_words: match l.kind {
                LineKind::Goods => String::new(),
                LineKind::Takes => format!(
                    "{} {}",
                    pick(t, "Taken off", "Potongan"),
                    money(l.line_total, t)
                ),
                LineKind::Adds => format!(
                    "{} {}",
                    pick(t, "Added", "Tambahan"),
                    money(l.line_total, t)
                ),
            },
            what: l.what.clone(),
            quantity_text: quantity_text(l.qty_milli, &l.unit, t),
            unit_price_text: money(l.unit_price, t),
            line_total_text: money(l.line_total, t),
        })
        .collect()
}

fn check_rows(checks: &[Check], t: Tongue) -> Vec<BillCheck> {
    checks
        .iter()
        .map(|c| BillCheck {
            code: c.code.name().into(),
            holds: c.code.holds(),
            line: c.line,
            words: check_words(c, lang(t)),
        })
        .collect()
}

fn part_text(b: &Bill) -> String {
    if b.part_of > 1 {
        format!("{}/{}", b.part_n, b.part_of)
    } else {
        String::new()
    }
}

struct Looked {
    /// Lines of the pasted text that could not be read: the bill is not added without a yes.
    unread: bool,
    read: BillRead,
    bill: Option<Bill>,
    checks: Vec<Check>,
    said: Vec<(String, String)>,
}

impl Core {
    pub(crate) fn bill_kept(&self) -> Vec<Kept> {
        self.state
            .bills
            .bills
            .iter()
            .map(|k| Kept {
                id: k.id.clone(),
                bill: k.bill.clone(),
            })
            .collect()
    }

    pub fn bills_view(&self, t: Tongue) -> Bills {
        let today = self.now().map(|n| wib_day(n).0);
        let now = self.now().unwrap_or(0);
        let open: i64 = self.state.bills.bills.iter().map(KeptBill::open).sum();
        Bills {
            revision: self.state.revision,
            bills: self
                .state
                .bills
                .bills
                .iter()
                .map(|k| {
                    let open = k.open();
                    BillRow {
                        id: k.id.clone(),
                        supplier: k.bill.supplier.clone(),
                        number: k.bill.number.clone(),
                        part: part_text(&k.bill),
                        bill_date: k.bill.bill_date.to_string(),
                        due_date: k.bill.due_date.to_string(),
                        due_words: match (today, open > 0) {
                            (Some(today), true) => due_words(k.bill.due_date, today, t),
                            _ => String::new(),
                        },
                        total: k.total(),
                        total_text: money(k.total(), t),
                        open,
                        open_text: money(open, t),
                        state: match (open, k.paid()) {
                            (0, _) => BillState::Paid,
                            (_, 0) => BillState::Open,
                            _ => BillState::PartPaid,
                        },
                        lines: line_rows(&k.bill.lines, t),
                        checks: self.checks_kept(k, t),
                        payments: k
                            .payments
                            .iter()
                            .map(|p| BillPayment {
                                id: p.id,
                                date: p.day.to_string(),
                                amount_text: money(p.amount, t),
                                taken_back: p.taken_back,
                                can_take_back: !p.taken_back && now < p.at + UNDO_SECS,
                                outside_list: p.outside_list,
                            })
                            .collect(),
                        note: k.bill.note.clone(),
                        kept_written: k.kept_written.clone(),
                    }
                })
                .collect(),
            open_text: money(open, t),
            says: pick(
                t,
                "Reeve pays nothing. You pay in your own bank app, and tell Reeve.",
                "Reeve tidak membayar apa pun. Anda membayar lewat aplikasi bank sendiri, lalu memberi tahu Reeve.",
            )
            .into(),
        }
    }

    /// The checks of a kept bill, made again against the bills that were kept before it.
    fn checks_kept(&self, k: &KeptBill, t: Tongue) -> Vec<BillCheck> {
        let day = wib_day(k.added).0;
        let before: Vec<Kept> = self
            .state
            .bills
            .bills
            .iter()
            .take_while(|o| o.id != k.id)
            .map(|o| Kept {
                id: o.id.clone(),
                bill: o.bill.clone(),
            })
            .collect();
        check_rows(
            &check_bill(&k.bill, &before, &self.state.bills.same, day),
            t,
        )
    }

    fn looked(&self, req: &ReadBill, t: Tongue, today: Date) -> Looked {
        let l = lang(t);
        let none = |text_fault: Option<String>| Looked {
            read: BillRead {
                revision: self.state.revision,
                ok: false,
                text_fault,
                bill: None,
                refusals: Vec::new(),
                asks: Vec::new(),
                checks: Vec::new(),
                maybe_same: None,
                held: false,
                due_question: None,
                parsed: None,
                sources: Vec::new(),
                unread: Vec::new(),
                notes: Vec::new(),
            },
            unread: false,
            bill: None,
            checks: Vec::new(),
            said: self.state.bills.same.clone(),
        };
        // The answers to "is this the price or the total of the line": `row:N`, larger is the total.
        let rows: Vec<(usize, bool)> = req
            .answers
            .iter()
            .filter_map(|a| Some((a.field.strip_prefix("row:")?.parse().ok()?, a.larger)))
            .collect();
        // "Is Bu Sri the supplier?": `supplier_guess`, larger is yes.
        let guess = req
            .answers
            .iter()
            .find(|a| a.field == "supplier_guess")
            .map(|a| a.larger);
        // "Is this the total of the bill, or an item?": `balance`, larger is the total.
        let balance = req
            .answers
            .iter()
            .find(|a| a.field == "balance")
            .map(|a| a.larger);
        let mut free: Option<FreeReading> = None;
        let words = match (&req.text, &req.words) {
            (Some(text), _) => match read_text(text) {
                Ok(w) => w,
                // Not one thing to a line with semicolons: read it as people write it.
                // A line with a name and a colon that is no label ("Toko Plastik: kresek ...") is
                // read the same way: one line never turns down a whole paste.
                Err(TextFault::ItemParts(_)) => {
                    let f = read_free_with(text, today, &rows, guess, balance);
                    let w = f.words.clone();
                    free = Some(f);
                    w
                }
                Err(TextFault::UnknownLabel(n)) if goods_follow_the_colon(text, n) => {
                    let f = read_free_with(text, today, &rows, guess, balance);
                    let w = f.words.clone();
                    free = Some(f);
                    w
                }
                Err(f) => return none(Some(fault_words(&f, l))),
            },
            (None, Some(w)) => words_of(w),
            (None, None) => {
                return none(Some(
                    pick(
                        t,
                        "Write or paste the bill first.",
                        "Tulis atau tempel tagihannya dulu.",
                    )
                    .into(),
                ))
            }
        };
        let answers: Vec<Answer> = req
            .answers
            .iter()
            .filter_map(|a| {
                Some(Answer {
                    field: field_of(&a.field)?,
                    larger: a.larger,
                })
            })
            .collect();
        let reading = read_bill(&words, &answers, today);
        let kept = self.bill_kept();
        let mut said = self.state.bills.same.clone();
        if let (Some(same), Some(b)) = (&req.same_as, &reading.bill) {
            said.push((b.supplier.clone(), same.clone()));
        }
        let checks = reading
            .bill
            .as_ref()
            .map(|b| check_bill(b, &kept, &said, today))
            .unwrap_or_default();
        let maybe_same = reading.bill.as_ref().and_then(|b| {
            let known = kept
                .iter()
                .any(|k| same_supplier(&k.bill.supplier, &b.supplier, &said));
            let alike = maybe_same_supplier(&b.supplier, &kept)?;
            (!known && !same_name(alike, &b.supplier)).then(|| alike.to_string())
        });
        let preview = reading.bill.as_ref().map(|b| BillPreview {
            supplier: b.supplier.clone(),
            number: b.number.clone(),
            part: part_text(b),
            bill_date: b.bill_date.to_string(),
            due_date: b.due_date.to_string(),
            due_words: due_words(b.due_date, today, t),
            lines: line_rows(&b.lines, t),
            total_text: money(b.total, t),
            written_total_text: b.written_total.map(|w| money(w, t)),
        });
        // A line that is asked about has no price yet: that is not a second complaint.
        let asked: Vec<usize> = free
            .as_ref()
            .map_or(Vec::new(), |f| f.asks.iter().map(|a| a.row).collect());
        let guessed = free.as_ref().is_some_and(|f| f.supplier_guess.is_some());
        let refusals = reading
            .refusals
            .iter()
            .filter(|(_, f)| {
                !matches!(f, Field::Price(i) | Field::LineTotal(i) | Field::Quantity(i) if asked.contains(i))
                    && !(guessed && *f == Field::Supplier)
            })
            .map(|(r, f)| FieldWords {
                field: field_name(*f),
                words: refusal_words(*r, l),
            })
            .collect();
        let mut asks: Vec<BillAsk> = reading.asks.iter().map(|a| ask_row(a, l, t)).collect();
        let mut unread = Vec::new();
        let (mut parsed, mut sources, mut notes) = (None, Vec::new(), Vec::new());
        if let Some(f) = &free {
            asks.extend(f.asks.iter().map(|a| row_ask(a, t)));
            if let Some(name) = &f.supplier_guess {
                asks.push(guess_ask(name, t));
            }
            if let Some(b) = &f.balance_ask {
                asks.push(balance_ask(b, t));
            }
            unread = f
                .unread
                .iter()
                .map(|u| UnreadLine {
                    line: u.line,
                    text: u.text.clone(),
                    words: unread_words(u.line, &u.text, t),
                })
                .collect();
            parsed = Some(words_in(&f.words));
            sources = f.rows.iter().map(|r| r.source.clone()).collect();
            notes = f
                .settled
                .iter()
                .map(|s| settled_words(s.row, s.as_total, &f.words, t))
                .collect();
            notes.extend(f.balance.iter().map(|b| balance_words(b, t)));
        }
        let unread_hold = !unread.is_empty();
        let mut check_list = check_rows(&checks, t);
        if unread_hold {
            check_list.push(BillCheck {
                code: "unread".into(),
                holds: true,
                line: None,
                words: pick(
                    t,
                    "Some lines were not read and are shown beside the bill. Add them as lines, or go on without them.",
                    "Beberapa baris belum terbaca dan ditampilkan di samping tagihan. Tambahkan sebagai baris, atau lanjut tanpanya.",
                )
                .into(),
            });
        }
        Looked {
            read: BillRead {
                revision: self.state.revision,
                ok: reading.bill.is_some() && asks.is_empty(),
                text_fault: None,
                bill: preview,
                refusals,
                held: unread_hold || checks.iter().any(|c| c.code.holds()),
                asks,
                checks: check_list,
                maybe_same,
                due_question: reading.due_question.then(|| due_question_words(l)),
                parsed,
                sources,
                unread,
                notes,
            },
            unread: unread_hold,
            bill: reading.bill,
            checks,
            said,
        }
    }

    /// Reads what the owner typed and says what it found. Changes nothing.
    pub fn bill_read(&self, req: &ReadBill, t: Tongue) -> Result<BillRead, No> {
        let now = self.now().ok_or_else(No::stopped)?;
        Ok(self.looked(req, t, wib_day(now).0).read)
    }

    fn bill_receipt(
        &mut self,
        id: &str,
        code: Option<&str>,
        figures: &str,
        action: &str,
        now: u64,
    ) -> Result<(), No> {
        let run = format!("bill-{}", short_id(&sha256_hex(id.as_bytes()), 16));
        let ledger = self.ledger.as_mut().ok_or_else(No::stopped)?;
        self.state.bills.steps = self.state.bills.steps.map(|n| n + 1);
        let body = Body::Decision(DecisionBody {
            at: wib_timestamp(now as i64),
            workspace: "owner-bills".into(),
            run_id: run.clone(),
            agent: "owner-bills".into(),
            conversation_id: run,
            trace_hash: sha256_hex(figures.as_bytes()),
            action: Some(action.into()),
            action_class: Some(MONEY_CLASS.into()),
            subject: code.map(Into::into),
        });
        append_checked(ledger, &self.scanner, &body)
            .map(|_| ())
            .map_err(|e| No::stopped_by(&e))
    }

    /// The code of a supplier, a new one when this name was never written.
    fn supplier_code(&mut self, name: &str, said: &[(String, String)]) -> String {
        let book = &mut self.state.bills;
        if let Some((code, _)) = book
            .suppliers
            .iter()
            .find(|(_, n)| same_supplier(n, name, said))
        {
            return code.clone();
        }
        let code = format!("S{:02}", book.suppliers.len() + 1);
        book.suppliers.push((code.clone(), name.to_string()));
        code
    }

    /// Adds the bill when it is read whole and every check that holds was answered.
    pub fn bill_add(&mut self, req: &AddBill, t: Tongue, now: u64) -> Result<BillAdded, No> {
        self.must_be_set_up()?;
        let today = wib_day(now).0;
        let one = ReadBill {
            text: req.text.clone(),
            words: req.words.clone(),
            answers: req.answers.clone(),
            same_as: req.same_as.clone(),
        };
        let looked = self.looked(&one, t, today);
        let not = |looked: Looked, en: &str, id: &str| BillAdded {
            revision: self.state.revision,
            message: pick(t, en, id).into(),
            id: None,
            read: looked.read,
        };
        let Some(bill) = looked.bill.clone().filter(|_| looked.read.ok) else {
            return Ok(not(
                looked,
                "Not added. Reeve could not read all of it.",
                "Belum ditambahkan. Reeve belum bisa membaca semuanya.",
            ));
        };
        let reason = match &req.keep_written {
            Some(r) => {
                let r = r.split_whitespace().collect::<Vec<_>>().join(" ");
                let n = r.chars().count();
                if bill.written_total.is_none() || !(MIN_REASON..=MAX_REASON).contains(&n) {
                    return Err(No::not_accepted([
                        "To keep the total the bill says, write why in 3 to 120 characters.",
                        "Untuk tetap memakai total di tagihan, tulis alasannya dalam 3 sampai 120 huruf.",
                    ]));
                }
                Some(r)
            }
            None => None,
        };
        let go_on = |c: &Check| {
            !c.code.holds()
                || req.accept.iter().any(|a| a == c.code.name())
                || (reason.is_some() && c.code == Code::SumOff && c.line.is_none())
        };
        if looked.checks.iter().any(|c| !go_on(c))
            || (looked.unread && !req.accept.iter().any(|a| a == "unread"))
        {
            return Ok(not(
                looked,
                "Not added. Read what Reeve found, then say to go on.",
                "Belum ditambahkan. Baca temuan Reeve, lalu katakan untuk lanjut.",
            ));
        }
        let month = (bill.bill_date.year, bill.bill_date.month);
        let this_month = self
            .state
            .bills
            .bills
            .iter()
            .filter(|k| (k.bill.bill_date.year, k.bill.bill_date.month) == month)
            .count();
        if this_month >= MAX_PER_MONTH {
            return Err(No::not_accepted([
                "That month already has 300 bills. This is the most Reeve keeps.",
                "Bulan itu sudah punya 300 tagihan. Itu batas yang disimpan Reeve.",
            ]));
        }
        let total = reason
            .as_ref()
            .and(bill.written_total)
            .unwrap_or(bill.total);
        if !(0..=MAX_AMOUNT).contains(&total) {
            return Err(No::not_accepted([
                "This is more than Reeve can keep.",
                "Ini lebih dari yang bisa disimpan Reeve.",
            ]));
        }
        let code = self.supplier_code(&bill.supplier, &looked.said);
        if let Some(same) = &req.same_as {
            let pair = (bill.supplier.clone(), same.clone());
            if !self.state.bills.same.contains(&pair) {
                self.state.bills.same.push(pair);
            }
        }
        self.state.bills.given += 1;
        let id = format!("B{:03}", self.state.bills.given);
        let figures = format!(
            "{id}|{code}|{total}|{}|{}|{}",
            bill.due_date,
            bill.lines.len(),
            looked.checks.len()
        );
        self.bill_receipt(&id, Some(&code), &figures, "bill_added", now)?;
        let accepted = looked
            .checks
            .iter()
            .map(|c| c.code.name().to_string())
            .collect();
        let (paid_now, paid_day) = (bill.paid_now, bill.bill_date);
        let n_new = self.state.bills.bills.len();
        let paid_code = code.clone();
        self.state.bills.bills.push(KeptBill {
            id: id.clone(),
            supplier_code: code,
            bill,
            added: now,
            kept_written: reason,
            accepted,
            payments: Vec::new(),
        });
        let mut message = pick(t, "The bill is on the list.", "Tagihan masuk daftar.").to_string();
        if paid_now {
            // A cash purchase: it belongs to the month, so it is written down as paid in one step.
            let amount = total;
            let figures = format!("{id}|{paid_code}|1|{amount}|0");
            self.bill_receipt(&id, Some(&paid_code), &figures, "bill_paid", now)?;
            self.state.bills.bills[n_new].payments.push(Payment {
                id: 1,
                at: now,
                day: paid_day,
                amount,
                taken_back: false,
                outside_list: false,
            });
            message = pick(
                t,
                "The bill is on the list, and written down as paid.",
                "Tagihan masuk daftar, dan dicatat sudah dibayar.",
            )
            .to_string();
        }
        let mut read = looked.read;
        read.revision = self.state.revision;
        Ok(BillAdded {
            revision: self.state.revision,
            message,
            id: Some(id),
            read,
        })
    }
}

/// Ten minutes to take back what was marked paid (next step of the plan).
pub(crate) const UNDO_SECS: u64 = 600;

fn words_in(w: &BillWords) -> BillWordsIn {
    BillWordsIn {
        supplier: w.supplier.clone(),
        number: w.number.clone(),
        part: w.part.clone(),
        bill_date: w.bill_date.clone(),
        due: w.due.clone(),
        total: w.total.clone(),
        note: w.note.clone(),
        lines: w
            .lines
            .iter()
            .map(|l| LineWordsIn {
                kind: match l.kind {
                    LineKind::Goods => String::new(),
                    other => other.name().to_string(),
                },
                what: l.what.clone(),
                quantity: l.quantity.clone(),
                price: l.price.clone(),
                total: l.total.clone(),
            })
            .collect(),
    }
}

fn ask_row(a: &Ask, l: reeve_verify::Lang, t: Tongue) -> BillAsk {
    let show = |n: i64| {
        if a.is_quantity {
            quantity_text(n, "", t)
        } else {
            money(n, t)
        }
    };
    BillAsk {
        field: field_name(a.field),
        smaller_text: show(a.smaller),
        larger_text: show(a.larger),
        words: ask_words(a, l),
    }
}

// ---- marking paid, the week (T-DP-970) ----

impl Core {
    fn bill_at(&self, id: &str) -> Result<usize, No> {
        self.state
            .bills
            .bills
            .iter()
            .position(|k| k.id == id)
            .ok_or_else(No::not_here)
    }

    /// One thing the owner did with a bill: marked a payment, took it back, wrote a note or took the
    /// bill off the list.
    pub fn bill_change(
        &mut self,
        id: &str,
        new: &ChangeBill,
        t: Tongue,
        now: u64,
    ) -> Result<BillDone, No> {
        self.must_be_set_up()?;
        let n = self.bill_at(id)?;
        let said = [
            new.pay.is_some(),
            new.take_back.is_some(),
            new.note.is_some(),
            new.remove,
        ];
        if said.into_iter().filter(|s| *s).count() != 1 {
            return Err(No::not_accepted([
                "Say one thing at a time: a payment, a payment to take back, a note, or remove.",
                "Katakan satu hal sekali: pembayaran, pembayaran yang dibatalkan, catatan, atau hapus.",
            ]));
        }
        let kept = self.state.bills.bills[n].clone();
        let code = kept.supplier_code.clone();
        let message = if let Some(amount) = new.pay {
            let open = kept.open();
            let amount = i64::try_from(amount).unwrap_or(i64::MAX);
            if !(1..=MAX_AMOUNT).contains(&amount) {
                return Err(No::not_accepted([
                    "A payment is at least Rp1.",
                    "Pembayaran paling sedikit Rp1.",
                ]));
            }
            if amount > open {
                let words = [
                    format!("Only {} is open.", money(open, Tongue::En)),
                    format!("Hanya {} yang masih terbuka.", money(open, Tongue::Id)),
                ];
                return Err(No::not_accepted([&words[0], &words[1]]));
            }
            let same = kept.payments.iter();
            let same = same.filter(|p| p.amount == amount && !p.taken_back);
            self.other_money(amount as u64, same.map(|p| p.at), new.again, now)?;
            let pay_id = kept.payments.iter().map(|p| p.id).max().unwrap_or(0) + 1;
            let left = open - amount;
            let figures = format!("{id}|{code}|{pay_id}|{amount}|{left}");
            self.bill_receipt(id, Some(&code), &figures, "bill_paid", now)?;
            let day = wib_day(now).0;
            let outside_list =
                self.state.bills.approved.as_ref().is_some_and(|a| {
                    a.from <= day && day <= a.to && !a.bills.iter().any(|b| b == id)
                });
            self.state.bills.bills[n].payments.push(Payment {
                id: pay_id,
                at: now,
                day,
                amount,
                taken_back: false,
                outside_list,
            });
            both_money(
                |t| match left {
                    0 => format!("Marked as paid: {}. The bill is paid.", money(amount, t)),
                    _ => format!(
                        "Marked as paid: {}. {} is still open.",
                        money(amount, t),
                        money(left, t)
                    ),
                },
                |t| match left {
                    0 => format!("Ditandai lunas: {}. Tagihan lunas.", money(amount, t)),
                    _ => format!(
                        "Ditandai dibayar: {}. {} masih terbuka.",
                        money(amount, t),
                        money(left, t)
                    ),
                },
            )
        } else if let Some(pay_id) = new.take_back {
            let p = kept
                .payments
                .iter()
                .find(|p| p.id == pay_id)
                .ok_or_else(No::not_here)?;
            if p.taken_back {
                return Err(No::not_accepted([
                    "This payment was already taken back.",
                    "Pembayaran ini sudah dibatalkan.",
                ]));
            }
            if now >= p.at + UNDO_SECS {
                return Err(No::not_accepted([
                    "A payment can be taken back only in the ten minutes after you marked it.",
                    "Pembayaran hanya bisa dibatalkan dalam sepuluh menit setelah Anda menandainya.",
                ]));
            }
            let figures = format!("{id}|{code}|{pay_id}|{}", p.amount);
            self.bill_receipt(id, Some(&code), &figures, "bill_unpaid", now)?;
            if let Some(p) = self.state.bills.bills[n]
                .payments
                .iter_mut()
                .find(|p| p.id == pay_id)
            {
                p.taken_back = true;
            }
            Both::new("The mark is taken back.", "Tanda dibatalkan.")
        } else if let Some(note) = &new.note {
            let note = note.split_whitespace().collect::<Vec<_>>().join(" ");
            if note.chars().count() > 200 || reeve_control::supplier_bill::other_currency(&note) {
                return Err(No::not_accepted([
                    "A note has at most 200 characters and is in rupiah.",
                    "Catatan paling banyak 200 huruf dan dalam rupiah.",
                ]));
            }
            self.state.bills.bills[n].bill.note = note;
            Both::new("Note changed.", "Catatan diubah.")
        } else {
            if kept.paid() > 0 {
                return Err(No::not_accepted([
                    "A bill with a payment cannot be taken off the list. Take the payment back first, if it was a mistake.",
                    "Tagihan yang sudah ada pembayarannya tidak bisa dihapus. Batalkan pembayarannya dulu jika itu salah.",
                ]));
            }
            let figures = format!("{id}|{code}|{}", kept.total());
            self.bill_receipt(id, Some(&code), &figures, "bill_removed", now)?;
            self.state.bills.bills.remove(n);
            Both::new("The bill is off the list.", "Tagihan dihapus dari daftar.")
        };
        Ok(BillDone {
            revision: self.state.revision,
            message: message.get(lang(t)).into(),
            id: id.to_string(),
        })
    }

    /// What is due today and in the six days after it, and what is overdue.
    pub fn bills_week(&self, t: Tongue) -> Result<BillsWeek, No> {
        let now = self.now().ok_or_else(No::stopped)?;
        let today = wib_day(now).0;
        let to = reeve_control::schedule::civil_from_days(days_from_civil(today) + 6);
        let mut items: Vec<WeekItem> = self
            .state
            .bills
            .bills
            .iter()
            .filter(|k| k.open() > 0 && k.bill.due_date <= to)
            .map(|k| WeekItem {
                bill: k.id.clone(),
                supplier: k.bill.supplier.clone(),
                number: k.bill.number.clone(),
                open: k.open(),
                open_text: money(k.open(), t),
                due_date: k.bill.due_date.to_string(),
                due_words: due_words(k.bill.due_date, today, t),
                overdue: k.bill.due_date < today,
            })
            .collect();
        items.sort_by(|a, b| (&a.due_date, &a.bill).cmp(&(&b.due_date, &b.bill)));
        let total: i64 = items.iter().map(|i| i.open).sum();
        let limit = self.state.bills.week_limit.filter(|_| {
            self.state.bills.week_limit_from.is_some_and(|from| {
                let (today, then) = (days_from_civil(wib_day(now).0), days_from_civil(from));
                (then..then + 7).contains(&today)
            })
        });
        let over = limit.filter(|l| total > *l).map(|l| {
            let by = money(total - l, t);
            match t {
                Tongue::En => format!("{by} over the limit you set."),
                Tongue::Id => format!("{by} di atas batas yang Anda tentukan."),
            }
        });
        let list_hash = week_hash(&items, today, to);
        // The yes stays while the list only gets smaller: every bill on it was on the list she
        // approved, with an open amount that is not higher.
        let approved = self.state.bills.approved.as_ref().is_some_and(|a| {
            !items.is_empty()
                && a.from <= today
                && today <= a.to
                && items.iter().all(|i| {
                    a.items
                        .iter()
                        .any(|(bill, open)| *bill == i.bill && i.open <= *open)
                })
        });
        Ok(BillsWeek {
            revision: self.state.revision,
            list_hash,
            week_from: today.to_string(),
            week_to: to.to_string(),
            items,
            total,
            total_text: money(total, t),
            limit,
            limit_text: limit.map(|l| money(l, t)),
            over_limit_text: over,
            approved,
            says: pick(
                t,
                "Reeve pays nothing. You pay, and tell Reeve.",
                "Reeve tidak membayar apa pun. Anda membayar, lalu memberi tahu Reeve.",
            )
            .into(),
        })
    }

    /// The most the owner wants to pay in one week. Only a warning; nothing is held by it.
    pub fn set_week_limit(&mut self, new: &WeekLimit, now: u64) -> Result<Both, No> {
        self.must_be_set_up()?;
        let limit = match new.limit {
            None => None,
            Some(l) => Some(
                i64::try_from(l)
                    .ok()
                    .filter(|l| (1..=MAX_AMOUNT).contains(l))
                    .ok_or_else(|| {
                        No::not_accepted(["A limit is at least Rp1.", "Batas paling sedikit Rp1."])
                    })?,
            ),
        };
        self.state.bills.week_limit = limit;
        // For the week it was set in: after it the limit is gone, as the plan says.
        self.state.bills.week_limit_from = limit.map(|_| wib_day(now).0);
        Ok(match limit {
            Some(_) => Both::new("The limit is set.", "Batas disimpan."),
            None => Both::new("The limit is gone.", "Batas dihapus."),
        })
    }
}

fn both_money(en: impl Fn(Tongue) -> String, id: impl Fn(Tongue) -> String) -> Both {
    Both {
        en: en(Tongue::En),
        id: id(Tongue::Id),
    }
}

/// A short hash of what a list holds, so that a change of any of it is a different list.
fn week_hash(items: &[WeekItem], from: Date, to: Date) -> String {
    let text: Vec<String> = items
        .iter()
        .map(|i| format!("{}:{}:{}", i.bill, i.open, i.due_date))
        .collect();
    short_id(
        &sha256_hex(format!("{from}|{to}|{}", text.join(",")).as_bytes()),
        16,
    )
}

impl Core {
    /// The yes to the list of the week, with the owner code. It pays nothing.
    pub fn bills_week_approve(
        &mut self,
        said: &ApproveWeek,
        t: Tongue,
        now: u64,
    ) -> Result<Both, No> {
        self.must_be_set_up()?;
        let week = self.bills_week(t)?;
        if week.items.is_empty() {
            return Err(No::not_accepted([
                "Nothing is due this week, so there is nothing to say yes to.",
                "Tidak ada yang jatuh tempo minggu ini, jadi tidak ada yang perlu disetujui.",
            ]));
        }
        if said.list_hash != week.list_hash {
            return Err(No::changed([
                "The list changed while you looked at it. Please look at it again.",
                "Daftarnya berubah saat Anda melihatnya. Mohon lihat lagi.",
            ]));
        }
        // The code first: a yes, or a word that it was said, is not for whoever has no code.
        self.check_code(said.owner_code.as_deref())?;
        if week.approved {
            return Ok(Both::new(
                "You already said yes to this list.",
                "Anda sudah menyetujui daftar ini.",
            ));
        }
        let today = wib_day(now).0;
        let to = reeve_control::schedule::civil_from_days(days_from_civil(today) + 6);
        let figures = format!("{}|{}|{}", week.list_hash, week.items.len(), week.total);
        self.bill_receipt(&week.list_hash, None, &figures, "week_approved", now)?;
        self.state.bills.approved = Some(ApprovedWeek {
            hash: week.list_hash.clone(),
            bills: week.items.iter().map(|i| i.bill.clone()).collect(),
            items: week
                .items
                .iter()
                .map(|i| (i.bill.clone(), i.open))
                .collect(),
            from: today,
            to,
            at: now,
        });
        let (en, id) = (self.bills_week(Tongue::En)?, self.bills_week(Tongue::Id)?);
        Ok(Both {
            en: format!(
                "Yes, written down: {} for {} {}. Reeve pays nothing. You pay, and tell Reeve.",
                en.total_text,
                en.items.len(),
                if en.items.len() == 1 { "bill" } else { "bills" }
            ),
            id: format!(
                "Disetujui: {} untuk {} tagihan. Reeve tidak membayar apa pun. Anda membayar, lalu memberi tahu Reeve.",
                id.total_text,
                id.items.len()
            ),
        })
    }

    /// The card of the home screen: on Mondays, and when a bill is due in three days or is late.
    pub fn bills_due_card(&self, t: Tongue) -> Option<BillsDue> {
        let now = self.now()?;
        let week = self.bills_week(t).ok()?;
        let today = wib_day(now).0;
        let soon = reeve_control::schedule::civil_from_days(days_from_civil(today) + 3);
        let monday = (now + 7 * 3_600) / 86_400 % 7 == 4;
        let near = self
            .state
            .bills
            .bills
            .iter()
            .any(|k| k.open() > 0 && k.bill.due_date <= soon);
        if week.items.is_empty() || !(monday || near) {
            return None;
        }
        let n = week.items.len();
        let to = reeve_control::schedule::civil_from_days(days_from_civil(today) + 6);
        let by = format!("{} {}", to.day, month_word(to.month, lang(t)));
        let text = match t {
            Tongue::En => format!(
                "{n} {} due by {by}, {} together. Reeve pays nothing: you pay, and tell it.",
                if n == 1 { "bill is" } else { "bills are" },
                week.total_text
            ),
            Tongue::Id => format!(
                "{n} tagihan jatuh tempo sampai {by}, total {}. Reeve tidak membayar apa pun: Anda membayar, lalu memberi tahu Reeve.",
                week.total_text
            ),
        };
        Some(BillsDue {
            text,
            count: n,
            total_text: week.total_text,
            overdue: week.items.iter().filter(|i| i.overdue).count(),
            approved: week.approved,
        })
    }
}

/// Line `n` (of the lines with words) is "a name: goods ...": a number comes after the colon.
fn goods_follow_the_colon(text: &str, n: usize) -> bool {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .nth(n.saturating_sub(1))
        .and_then(|l| l.split_once(':'))
        .is_some_and(|(_, tail)| tail.chars().any(|c| c.is_ascii_digit()))
}

/// "Is Rp72.100 the total of the bill, or an item?" The larger answer is the total.
fn balance_ask(b: &reeve_control::bill_free::Balance, t: Tongue) -> BillAsk {
    let amount = money(b.amount, t);
    let n = b.row + 1;
    BillAsk {
        field: "balance".into(),
        smaller_text: match t {
            Tongue::En => format!("An item of the bill: {amount}"),
            Tongue::Id => format!("Satu barang di tagihan: {amount}"),
        },
        larger_text: match t {
            Tongue::En => format!("The total of the bill, not an item: {amount}"),
            Tongue::Id => format!("Total tagihan, bukan barang: {amount}"),
        },
        words: match t {
            Tongue::En => format!(
                "Line {n} ({}): {amount} is what the lines before it come to, but you wrote another total. Is it the total, or an item?",
                b.what
            ),
            Tongue::Id => format!(
                "Baris {n} ({}): {amount} sama dengan jumlah baris sebelumnya, tetapi Anda menulis total yang lain. Apakah ini total, atau satu barang?",
                b.what
            ),
        },
    }
}

/// Says that a last line was read as the total of the bill and not as an item.
fn balance_words(b: &reeve_control::bill_free::Balance, t: Tongue) -> String {
    let (n, amount) = (b.row + 1, money(b.amount, t));
    match t {
        Tongue::En => format!("Line {n} ({}): read as the total of the bill ({amount}), not as an item, because it is what the lines before it come to.", b.what),
        Tongue::Id => format!("Baris {n} ({}): dibaca sebagai total tagihan ({amount}), bukan barang, karena sama dengan jumlah baris sebelumnya.", b.what),
    }
}

/// "Is Bu Sri the supplier?" The larger answer is yes.
fn guess_ask(name: &str, t: Tongue) -> BillAsk {
    BillAsk {
        field: "supplier_guess".into(),
        smaller_text: pick(
            t,
            "No, that is not the supplier",
            "Bukan, itu bukan pemasoknya",
        )
        .into(),
        larger_text: match t {
            Tongue::En => format!("Yes, {name} is the supplier"),
            Tongue::Id => format!("Ya, {name} pemasoknya"),
        },
        words: match t {
            Tongue::En => format!("Is {name} the supplier?"),
            Tongue::Id => format!("Apakah {name} pemasoknya?"),
        },
    }
}

/// "Is 1.400.000 the price of one, or the total of the line?" The larger answer is the total.
fn row_ask(a: &reeve_control::bill_free::FreeAsk, t: Tongue) -> BillAsk {
    let (amount, as_price) = (money(a.amount, t), money(a.as_price, t));
    BillAsk {
        field: format!("row:{}", a.row),
        smaller_text: match t {
            Tongue::En => format!("The price of one: {amount} (the line comes to {as_price})"),
            Tongue::Id => format!("Harga satuan: {amount} (barisnya jadi {as_price})"),
        },
        larger_text: match t {
            Tongue::En => format!("The total of the line: {amount}"),
            Tongue::Id => format!("Total baris: {amount}"),
        },
        words: match t {
            Tongue::En => format!(
                "Line {}: is {amount} the price of one, or the total of the line?",
                a.row + 1
            ),
            Tongue::Id => format!(
                "Baris {}: apakah {amount} harga satuan, atau total barisnya?",
                a.row + 1
            ),
        },
    }
}

fn unread_words(line: usize, text: &str, t: Tongue) -> String {
    match t {
        Tongue::En => format!("Line {line} was not read: \"{text}\". Write it as an item with a quantity and an amount, or leave it out."),
        Tongue::Id => format!("Baris {line} belum terbaca: \"{text}\". Tulis sebagai barang dengan jumlah dan harga, atau abaikan."),
    }
}

/// Says which reading the written total of the bill settled.
fn settled_words(row: usize, as_total: bool, words: &BillWords, t: Tongue) -> String {
    let what = words.lines.get(row).map_or("", |l| l.what.as_str());
    let n = row + 1;
    match (t, as_total) {
        (Tongue::En, false) => format!("Line {n} ({what}): its one amount was read as the price of one, because only then the lines add up to the total you wrote."),
        (Tongue::En, true) => format!("Line {n} ({what}): its one amount was read as the total of the line, because only then the lines add up to the total you wrote."),
        (Tongue::Id, false) => format!("Baris {n} ({what}): satu angkanya dibaca sebagai harga satuan, karena hanya dengan begitu baris-baris cocok dengan total yang Anda tulis."),
        (Tongue::Id, true) => format!("Baris {n} ({what}): satu angkanya dibaca sebagai total baris, karena hanya dengan begitu baris-baris cocok dengan total yang Anda tulis."),
    }
}

impl Core {
    /// A receipt is written before the state is. A program that stops in between leaves a receipt
    /// of a step the state does not have: a bill marked paid that is open again, and a pay that was
    /// said yes to and is a draft. The receipts hold no amount, so it cannot be put back; the owner
    /// is told, once, so that nothing is paid twice (T-VF-971).
    pub(crate) fn look_for_lost_money_steps(&mut self, now: u64) {
        let known = self.receipts_known();
        if known.len() == self.money_len {
            return;
        }
        let of = |workspace: &str| {
            let n = known
                .iter()
                .filter(|e| e.fields().get("workspace").and_then(|v| v.as_str()) == Some(workspace))
                .count();
            u32::try_from(n).unwrap_or(u32::MAX)
        };
        let (bills, pay, month) = (of("owner-bills"), of("owner-pay"), of("owner-month"));
        let promises = of("owner-promises");
        let had = self.state.promises.steps;
        let lost_promises = had.map_or(0, |had| promises.saturating_sub(had));
        // Whom they are about: a text about money to them waits until the owner has looked.
        let about: Vec<String> = known
            .iter()
            .rev()
            .filter(|e| {
                e.fields().get("workspace").and_then(|v| v.as_str()) == Some("owner-promises")
            })
            .take(lost_promises as usize)
            .filter_map(|e| e.fields().get("subject")?.as_str().map(String::from))
            .filter(|p| p != crate::parts::OWNER)
            .collect();
        self.money_len = known.len();
        self.state.promises.steps = Some(promises);
        let lost = |had: Option<u32>, now: u32| match had {
            Some(had) if had < now => now - had,
            _ => 0,
        };
        let lost_bills = lost(self.state.bills.steps, bills);
        let lost_pay = lost(self.state.pay.steps, pay);
        let lost_month = lost(self.state.month.steps, month);
        self.state.bills.steps = Some(bills);
        self.state.pay.steps = Some(pay);
        self.state.month.steps = Some(month);
        if !about.is_empty() {
            let names: std::collections::BTreeSet<String> =
                about.iter().map(|p| self.name_of(p)).collect();
            let names = names.into_iter().collect::<Vec<_>>().join(", ");
            self.state.promises.look_first.extend(about);
            self.tell_once(
                now,
                format!("lost-steps-promises-{promises}"),
                Both {
                    en: format!("Reeve stopped in the middle of a step about money from {names}. It may have come in and is not written down. Look at \"Not in yet\" first. Until then no text about money goes to them."),
                    id: format!("Reeve berhenti di tengah langkah soal uang dari {names}. Mungkin sudah masuk dan belum tercatat. Lihat \"Belum masuk\" dulu. Sampai itu tidak ada teks soal uang untuk mereka."),
                },
            );
        }
        for (lost, key, en, id) in [
            (lost_bills, "bills", "bills", "tagihan"),
            (lost_pay, "pay", "the pay", "gaji"),
            (lost_month, "month", "the month page", "halaman bulan"),
        ] {
            if lost == 0 {
                continue;
            }
            self.tell_once(
                now,
                format!("lost-steps-{key}-{bills}-{pay}-{month}"),
                Both {
                    en: format!("Reeve stopped in the middle of {lost} last step(s) with {en}. They may not be kept. Look at them and write down again what is missing, so that nothing is paid twice."),
                    id: format!("Reeve berhenti di tengah {lost} langkah terakhir dengan {id}. Mungkin belum tersimpan. Lihat dan catat ulang yang hilang, supaya tidak ada yang dibayar dua kali."),
                },
            );
        }
    }
}
