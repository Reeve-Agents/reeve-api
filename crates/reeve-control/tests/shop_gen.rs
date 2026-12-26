#![allow(dead_code)]
//! Invented files of the places (T-CN-757), made from the form of a card: the same machinery makes
//! the 50 files of each form. A file is a table with a model beside it: what lines it has to give,
//! which cells are buyers. Nothing of a real person is in here: every name, phone and address is
//! planted on purpose, so that a test can look for it.

use reeve_connectors::cards::Card;
use reeve_connectors::forms::sheet::{self, Book};
use reeve_control::book::line::Kind;
use reeve_control::book::shop_file::Reader;
use serde_json::Value;
use std::collections::BTreeMap;

/// A small generator, so that a file is the same on every machine.
pub struct Dice(pub u64);

impl Dice {
    pub fn next(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % n
    }

    pub fn yes(&mut self, one_in: u64) -> bool {
        self.next(one_in) == 0
    }
}

pub fn card_text(id: &str) -> String {
    let path = format!(
        "{}/../reeve-connectors/cards/{id}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

pub fn card(id: &str) -> Card {
    serde_json::from_str(&card_text(id)).unwrap_or_else(|e| panic!("{id}: {e}"))
}

/// What a column is, for making rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Role {
    Order,
    /// The number of a sum of orders.
    Sum,
    Day,
    Thing,
    /// Colour or size of the thing.
    Variant,
    /// How many pieces, and the price of one.
    Pieces,
    Unit,
    Status,
    Money(Kind),
    /// Known and not needed.
    Nothing,
    /// Cut before it is read.
    Buyer,
    /// The amount of a payout, and the day it was paid out; they have a model of their own.
    PaidOut,
    Paid,
}

#[derive(Debug, Clone)]
pub struct Col {
    pub head: String,
    /// The same column in the other language of the file, when the card has one.
    pub other: Option<String>,
    pub role: Role,
    /// +1: the file writes the amount as it goes, -1: with a minus when it goes its usual way.
    pub sign: i64,
}

/// A form with the roles of its columns: what the generator needs, from the card itself.
pub struct Template {
    pub reader: Reader,
    pub cols: Vec<Col>,
    pub status_done: Vec<String>,
    pub status_off: Vec<String>,
}

fn sign_of(v: &Value) -> i64 {
    match v
        .get("money")
        .and_then(|m| m.get("sign"))
        .and_then(Value::as_str)
    {
        Some("minus") => -1,
        _ => 1,
    }
}

fn role_of(v: &Value) -> Role {
    match v {
        Value::String(s) => match s.as_str() {
            "order" => Role::Order,
            "sum" => Role::Sum,
            "day" => Role::Day,
            "thing" => Role::Thing,
            "variant" => Role::Variant,
            "pieces" => Role::Pieces,
            "unit" => Role::Unit,
            "paid_out" => Role::PaidOut,
            "paid" => Role::Paid,
            "nothing" | "place" => Role::Nothing,
            other => panic!("role {other}"),
        },
        Value::Object(o) if o.contains_key("status") => Role::Status,
        Value::Object(o) if o.contains_key("money") => {
            let kind = &o["money"]["kind"];
            Role::Money(serde_json::from_value(kind.clone()).unwrap())
        }
        other => panic!("role {other}"),
    }
}

impl Template {
    /// The pairs are the aliases of the card: the same heading in the other language of the file.
    pub fn of(card: &Card, _pairs: &[(&str, &str)]) -> Template {
        let read = &card.read[0];
        let file = read.file.as_ref().unwrap();
        let columns = file.form["columns"].as_object().unwrap();
        let reader = Reader::from_card(card, &read.thing).unwrap();
        let other = |h: &str| {
            let found = file.aliases.iter().find(|(_, target)| target.as_str() == h);
            found.map(|(alias, _)| alias.clone())
        };
        let mut cols = Vec::new();
        for (head, role) in columns {
            cols.push(Col {
                head: head.clone(),
                other: other(head),
                role: role_of(role),
                sign: sign_of(role),
            });
        }
        let words = |what: &str| -> Vec<String> {
            let mut out = Vec::new();
            for role in columns.values() {
                if let Some(map) = role.get("status").and_then(Value::as_object) {
                    out.extend(
                        map.iter()
                            .filter(|(_, v)| *v == what)
                            .map(|(k, _)| k.clone()),
                    );
                }
            }
            out
        };
        for h in &read.drop {
            cols.push(Col {
                head: h.clone(),
                other: other(h),
                role: Role::Buyer,
                sign: 1,
            });
        }
        Template {
            reader,
            cols,
            status_done: words("counts"),
            status_off: words("called_off"),
        }
    }
}

/// What a person who bought might have written, planted so that a test can look for it.
pub const PLANTED: [&str; 8] = [
    "Pembeli Contoh Satu",
    "081200004477",
    "Jalan Rahasia 99",
    "titip ke satpam",
    "pembeliunik77",
    "0812-0000-4488",
    "Gang Mawar 12",
    "bu Wati Contoh",
];

/// One cell of a table, as text. A line of a CSV file.
pub fn csv_line(cells: &[String]) -> String {
    let one = |c: &String| {
        if c.contains([',', '"', '\n']) {
            format!("\"{}\"", c.replace('"', "\"\""))
        } else {
            c.clone()
        }
    };
    cells.iter().map(one).collect::<Vec<_>>().join(",")
}

pub fn open_csv(text: &str) -> Book {
    sheet::open(text.as_bytes(), "orders.csv").expect("the invented file opens")
}

/// The rows of an invented file, and what they must give.
#[derive(Debug, Clone, Default)]
pub struct Made {
    pub text: String,
    /// (kind, amount, order, day)
    pub lines: Vec<(Kind, u64, String, String)>,
    pub rows: usize,
    /// Cells of buyers that are not empty.
    pub buyer_cells: usize,
    pub headings: Vec<String>,
}

/// How a figure is written.
#[derive(Debug, Clone, Copy)]
pub enum Money {
    Plain,
    Dots,
    Rp,
    RpTight,
}

pub fn write(n: u64, how: Money) -> String {
    let dots = {
        let s = n.to_string();
        let mut out = String::new();
        for (i, c) in s.chars().enumerate() {
            if i > 0 && (s.len() - i).is_multiple_of(3) {
                out.push('.');
            }
            out.push(c);
        }
        out
    };
    match how {
        Money::Plain => n.to_string(),
        Money::Dots => dots,
        Money::Rp => format!("Rp {dots}"),
        Money::RpTight => format!("Rp{dots}"),
    }
}

/// How a day is written (day first): `03/12/2026 10:20`, `03/12/2026`, `2026-12-03`.
pub fn day_written(d: u64, how: u64) -> (String, String) {
    let (day, month) = (1 + d % 27, 1 + d / 27 % 12);
    let iso = format!("2026-{month:02}-{day:02}");
    let text = match how % 3 {
        0 => format!("{day:02}/{month:02}/2026 10:20"),
        1 => format!("{day:02}/{month:02}/2026"),
        _ => iso.clone(),
    };
    (text, iso)
}

/// For a form of orders with the roles of the invented card: one file, with its model.
pub struct Plan {
    /// Headings in the other language, for each column, or the main one.
    pub other_language: Vec<bool>,
    pub shuffle: bool,
    pub repeat_heading: bool,
    pub parcels: bool,
    pub money: Money,
    pub day_how: u64,
    pub orders: u64,
    pub with_buyers: bool,
    /// Days only as `2026-12-03`: a card that does not say how a day is written knows no other.
    pub iso_days: bool,
}

impl Plan {
    pub fn of(i: u64, template: &Template, dice: &mut Dice) -> Plan {
        let n = template.cols.len();
        Plan {
            // Every third file in the other language, every seventh in two.
            other_language: (0..n)
                .map(|_| (i % 3 == 1 && dice.yes(1)) || (i % 7 == 2 && dice.yes(2)))
                .collect(),
            shuffle: i % 2 == 1,
            repeat_heading: i % 5 == 3,
            parcels: i % 4 == 2,
            money: [Money::Plain, Money::Dots, Money::Rp, Money::RpTight][(i % 4) as usize],
            day_how: i,
            orders: 2 + dice.next(6),
            with_buyers: true,
            iso_days: false,
        }
    }
}

/// Makes the file of an invented form of orders: the model of its lines follows the roles of the
/// columns. Statuses: done, called off, or done with a refund.
pub fn orders(template: &Template, plan: &Plan, dice: &mut Dice) -> Made {
    let mut cols: Vec<(usize, String)> = template
        .cols
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let other = plan.other_language[i] && c.other.is_some();
            (
                i,
                if other {
                    c.other.clone().unwrap()
                } else {
                    c.head.clone()
                },
            )
        })
        .collect();
    if plan.shuffle {
        for i in (1..cols.len()).rev() {
            cols.swap(i, dice.next(i as u64 + 1) as usize);
        }
    }
    let heading: Vec<String> = cols.iter().map(|(_, h)| h.clone()).collect();
    let mut made = Made {
        headings: heading.clone(),
        ..Made::default()
    };
    let mut text = csv_line(&heading) + "\n";
    let mut rows_written = 0;
    for o in 0..plan.orders {
        let id = format!("INV-{}-{o}", 1000 + dice.next(8999));
        let how = if plan.iso_days { 2 } else { plan.day_how + o };
        let (day_text, day_iso) = day_written(dice.next(300), how);
        let status_pick = dice.next(4);
        let off = status_pick == 0;
        let refund = status_pick == 1;
        let parcels = if plan.parcels { 1 + dice.next(3) } else { 1 };
        for p in 0..parcels {
            let has_role = |role: Role| template.cols.iter().any(|c| c.role == role);
            // With the price of one piece, the sale is that price times the pieces.
            let (pieces, unit) = if has_role(Role::Pieces) {
                (1 + dice.next(4), 1_000 * (10 + dice.next(300)))
            } else {
                (1, 0)
            };
            let (sub, voucher, ship, back) = (
                if has_role(Role::Unit) {
                    unit * pieces
                } else {
                    1_000 * (10 + dice.next(300))
                },
                if dice.yes(3) {
                    1_000 * (1 + dice.next(9))
                } else {
                    0
                },
                if dice.yes(2) {
                    1_000 * (5 + dice.next(20))
                } else {
                    0
                },
                if refund && p == 0 {
                    1_000 * (1 + dice.next(10))
                } else {
                    0
                },
            );
            let words = if off {
                &template.status_off
            } else {
                &template.status_done
            };
            let status = words[dice.next(words.len() as u64) as usize].clone();
            let mut row: Vec<String> = Vec::new();
            for (i, _) in &cols {
                let c = &template.cols[*i];
                row.push(match &c.role {
                    Role::Order | Role::Sum => id.clone(),
                    Role::Day => day_text.clone(),
                    Role::Thing => format!("Barang {}-{p}", dice.next(50)),
                    Role::Variant => ["Merah", "", "Biru"][dice.next(3) as usize].to_string(),
                    Role::Pieces => pieces.to_string(),
                    Role::Unit => write(unit, plan.money),
                    Role::Status => status.clone(),
                    Role::Money(Kind::Sale) => write(sub, plan.money),
                    Role::Money(Kind::Voucher) => write(voucher, plan.money),
                    Role::Money(Kind::Shipping) => write(ship, plan.money),
                    Role::Money(Kind::Refund) => write(back, plan.money),
                    Role::Money(_) | Role::Paid | Role::PaidOut => "0".into(),
                    Role::Nothing => "Transfer".into(),
                    Role::Buyer if plan.with_buyers => {
                        made.buyer_cells += 1;
                        PLANTED[dice.next(PLANTED.len() as u64) as usize].to_string()
                    }
                    Role::Buyer => String::new(),
                });
            }
            text += &(csv_line(&row) + "\n");
            rows_written += 1;
            if off {
                made.lines
                    .push((Kind::Sale, 0, id.clone(), day_iso.clone()));
            } else {
                for (kind, n) in [
                    (Kind::Sale, sub),
                    (Kind::Voucher, voucher),
                    (Kind::Shipping, ship),
                    (Kind::Refund, back),
                ] {
                    // Only a sale of Rp0 is a line: nothing else is made out of nothing. And only
                    // a column that the form has gives one.
                    let has = template.cols.iter().any(|c| c.role == Role::Money(kind));
                    if n > 0 && has {
                        made.lines.push((kind, n, id.clone(), day_iso.clone()));
                    }
                }
            }
        }
        if plan.repeat_heading && o == plan.orders / 2 {
            text += &(csv_line(&heading) + "\n");
        }
    }
    made.rows = rows_written;
    made.text = text;
    made
}

/// The lines an import gave, as the model has them.
pub fn seen(
    lines: &[reeve_control::book::line::Line],
) -> BTreeMap<(String, u64, String, String), usize> {
    let mut all = BTreeMap::new();
    for l in lines {
        let key = (
            format!("{:?}", l.kind),
            l.amount,
            l.order.clone().or(l.sum.clone()).unwrap_or_default(),
            l.day.to_string(),
        );
        *all.entry(key).or_insert(0) += 1;
    }
    all
}

pub fn wanted(made: &Made) -> BTreeMap<(String, u64, String, String), usize> {
    let mut all = BTreeMap::new();
    for (kind, n, order, day) in &made.lines {
        let key = (format!("{kind:?}"), *n, order.clone(), day.clone());
        *all.entry(key).or_insert(0) += 1;
    }
    all
}

/// The file of a payout: one row for each payout, the amounts as the form says they are written, and
/// what was paid out as the lines come to it. `off` is added to what the first row says was paid out:
/// the file is the judge, so one line `difference` is expected for it.
pub fn payouts(template: &Template, plan: &Plan, dice: &mut Dice, off: i64) -> Made {
    let heading: Vec<String> = template
        .cols
        .iter()
        .enumerate()
        .map(|(i, c)| match &c.other {
            Some(o) if plan.other_language[i] => o.clone(),
            _ => c.head.clone(),
        })
        .collect();
    let mut order: Vec<usize> = (0..heading.len()).collect();
    if plan.shuffle {
        for i in (1..order.len()).rev() {
            order.swap(i, dice.next(i as u64 + 1) as usize);
        }
    }
    let shown: Vec<String> = order.iter().map(|i| heading[*i].clone()).collect();
    let mut made = Made {
        headings: shown.clone(),
        ..Made::default()
    };
    let mut text = csv_line(&shown) + "\n";
    for r in 0..plan.orders {
        let (_, day) = day_written(dice.next(300), 2);
        let id = format!("PO-{}-{r}", 100 + dice.next(899));
        let numbered = |c: &Col| matches!(c.role, Role::Order | Role::Sum);
        let expect_order = if template.cols.iter().any(numbered) {
            id.clone()
        } else {
            String::new()
        };
        let mut values: BTreeMap<usize, String> = BTreeMap::new();
        let mut net: i64 = 0;
        for (i, c) in template.cols.iter().enumerate() {
            match &c.role {
                Role::Money(kind) => {
                    let n = if *kind == Kind::Sale {
                        1_000 * (100 + dice.next(300))
                    } else if dice.yes(3) {
                        0
                    } else {
                        1_000 * (1 + dice.next(19))
                    };
                    let written = write(n, plan.money);
                    values.insert(
                        i,
                        if c.sign < 0 && n > 0 {
                            format!("-{written}")
                        } else {
                            written
                        },
                    );
                    if n > 0 {
                        made.lines
                            .push((*kind, n, expect_order.clone(), day.clone()));
                        net += if kind.way() == reeve_control::book::line::Way::In {
                            n as i64
                        } else {
                            -(n as i64)
                        };
                    }
                }
                Role::Day | Role::PaidOut => {
                    values.insert(i, day.clone());
                }
                Role::Order | Role::Sum => {
                    values.insert(i, id.clone());
                }
                Role::Nothing => {
                    values.insert(i, "x".into());
                }
                Role::Buyer if plan.with_buyers => {
                    made.buyer_cells += 1;
                    values.insert(i, PLANTED[dice.next(PLANTED.len() as u64) as usize].into());
                }
                _ => {}
            }
        }
        let paid = net + if r == 0 { off } else { 0 };
        for (i, c) in template.cols.iter().enumerate() {
            if c.role == Role::Paid {
                values.insert(i, write(paid.unsigned_abs(), plan.money));
            }
        }
        let row: Vec<String> = order
            .iter()
            .map(|i| values.get(i).cloned().unwrap_or_default())
            .collect();
        text += &(csv_line(&row) + "\n");
        made.rows += 1;
        if r == 0 && off != 0 {
            let kind = if off < 0 {
                Kind::Difference
            } else {
                Kind::DifferenceMore
            };
            made.lines
                .push((kind, off.unsigned_abs(), expect_order.clone(), day.clone()));
        }
    }
    made.text = text;
    made
}
