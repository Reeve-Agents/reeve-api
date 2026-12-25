//! T-CN-971: BP-5.2.1.2, BP-5.3.1.2, F-CN-07. The checks of a supplier bill, with plain code: does
//! it add up, is it the same bill again, did a price go up, is a number far off.
//!
//! A check never stops the owner for good. A check that holds keeps the bill from being added until
//! the owner has read the sentence and pressed "add anyway"; a check that only says shows its
//! sentence and goes on. The thresholds are starting values chosen by the plan, not law and not
//! measured on real bills [AWAITING DATA: tune on the bills of the first real owners].
//! Plan: `docs/06-design/delivery/INC-5-plan.md`.

use crate::cost_card::rupiah;
use crate::schedule::{days_from_civil, month_word, Date};
use crate::supplier_bill::{Bill, Line, LineKind, MAX_DAYS_TO_DUE};
use reeve_verify::Lang;

/// A price up by this many tenths of a percent or more is mentioned (10%).
pub const PRICE_UP_TENTHS: i128 = 100;
/// A price at least this many times the last one, or at most one over it, is far off.
pub const FAR_OFF_TIMES: i128 = 2;
/// A bill total at least this many times the largest earlier bill of the supplier is far off.
pub const TOTAL_FAR_OFF_TIMES: i128 = 3;
/// A total within this many rupiah of the sum of the lines is not a mismatch.
pub const TOTAL_ALLOWANCE: i64 = 1;

/// A bill that is already kept, with the id the app gave it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    pub id: String,
    pub bill: Bill,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    SumOff,
    Twice,
    LooksSame,
    PriceUp,
    FarOff,
    TotalFarOff,
    UnitChanged,
    DateOff,
    PartMissing,
    NewSupplier,
    NewItem,
}

impl Code {
    /// The name the screens and the examples use.
    pub fn name(self) -> &'static str {
        match self {
            Code::SumOff => "sum_off",
            Code::Twice => "twice",
            Code::LooksSame => "looks_same",
            Code::PriceUp => "price_up",
            Code::FarOff => "far_off",
            Code::TotalFarOff => "total_far_off",
            Code::UnitChanged => "unit_changed",
            Code::DateOff => "date_off",
            Code::PartMissing => "part_missing",
            Code::NewSupplier => "new_supplier",
            Code::NewItem => "new_item",
        }
    }

    /// A check that holds the bill until the owner says "add anyway".
    pub fn holds(self) -> bool {
        !matches!(
            self,
            Code::PriceUp | Code::UnitChanged | Code::NewSupplier | Code::NewItem
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub code: Code,
    /// The line it is about, when it is about one.
    pub line: Option<usize>,
    pub was: Option<i64>,
    pub now: Option<i64>,
    /// The rise in tenths of a percent, rounded down (12,9% is 129).
    pub tenths_of_percent: Option<i64>,
    /// The id of the other bill, and its number, when the check compares with one.
    pub other_id: Option<String>,
    pub other_number: Option<String>,
    /// Its supplier and its day, so that the owner knows which one is meant. The year is said when it
    /// is not this one.
    pub other_supplier: String,
    pub other_day: Option<(Date, bool)>,
    /// For `looks_same`: how many days the two bills are apart.
    pub days_apart: Option<i64>,
    pub what: String,
    pub unit: String,
}

/// Names count as one supplier when they are the same without case, spaces and marks, or when the
/// owner has said so.
pub fn same_name(a: &str, b: &str) -> bool {
    let flat = |s: &str| -> String {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect()
    };
    flat(a) == flat(b)
}

fn flat(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// How many letters have to change, be added or be taken away to turn one word into the other.
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut last = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let keep = row[j + 1];
            row[j + 1] = (row[j + 1] + 1)
                .min(row[j] + 1)
                .min(last + usize::from(ca != cb));
            last = keep;
        }
    }
    row[b.len()]
}

/// A kept supplier whose name holds the new one, or the other way round ("Makmur" and "Toko
/// Makmur"), or is one or two letters away from it ("Telur Bu Sri" and "Telur Bu Sry"), but is not
/// the same name. The owner is asked once.
pub fn maybe_same_supplier<'a>(name: &str, kept: &'a [Kept]) -> Option<&'a str> {
    let n = flat(name);
    kept.iter().map(|k| k.bill.supplier.as_str()).find(|s| {
        let f = flat(s);
        let short = f.chars().count().min(n.chars().count());
        f != n
            && ((short >= 4 && (f.contains(&n) || n.contains(&f)))
                || (short >= 5 && distance(&f, &n) <= 2))
    })
}

fn norm(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// What the owner has said about two names: the pairs that are one supplier.
pub type Same<'a> = &'a [(String, String)];

/// Same name, or the owner said so.
pub fn same_supplier(a: &str, b: &str, said: Same) -> bool {
    same_name(a, b)
        || said.iter().any(|(x, y)| {
            (same_name(x, a) && same_name(y, b)) || (same_name(x, b) && same_name(y, a))
        })
}

/// A number by its letters and digits only: `M-0391`, `m 0391` and `M0391` are one number.
fn number_key(s: &str) -> String {
    flat(s)
}

fn same_number(new: &Bill, old: &Bill) -> bool {
    let key = number_key(&new.number);
    !key.is_empty() && key == number_key(&old.number)
}

fn is_twice(new: &Bill, old: &Bill) -> bool {
    same_number(new, old) && (new.part_n, new.part_of) == (old.part_n, old.part_of)
}

/// Days under which two bills of one supplier with one total look like one bill. A weekly delivery
/// of the same sum, exactly seven days apart, is not held.
pub const LOOKS_SAME_DAYS: i64 = 7;

fn days_between(a: &Bill, b: &Bill) -> i64 {
    (days_from_civil(a.bill_date) - days_from_civil(b.bill_date)).abs()
}

/// The same supplier and the same total, a few days apart, whatever the lines or the number say.
fn looks_same(new: &Bill, old: &Bill) -> bool {
    let other_part =
        same_number(new, old) && (new.part_n, new.part_of) != (old.part_n, old.part_of);
    !other_part && new.total == old.total && days_between(new, old) < LOOKS_SAME_DAYS
}

/// A bill with the number of a bill that is in parts, written without its part (or the other way
/// round): it may be the same bill again.
fn is_part_left_out(new: &Bill, old: &Bill) -> bool {
    same_number(new, old) && (new.part_of == 1) != (old.part_of == 1)
}

fn plain(code: Code, what: &str, unit: &str) -> Check {
    Check {
        code,
        line: None,
        was: None,
        now: None,
        tenths_of_percent: None,
        other_id: None,
        other_number: None,
        other_supplier: String::new(),
        other_day: None,
        days_apart: None,
        what: what.to_string(),
        unit: unit.to_string(),
    }
}

/// The last price of the same item and unit from the same supplier, newest bill first.
fn last_price<'a>(
    line: &Line,
    new: &Bill,
    earlier: &'a [Kept],
    said: Same,
) -> (Option<(&'a Kept, i64)>, bool) {
    let mut best: Option<(&Kept, i64)> = None;
    let mut other_unit = false;
    for k in earlier
        .iter()
        .filter(|k| same_supplier(&k.bill.supplier, &new.supplier, said))
    {
        for l in k
            .bill
            .lines
            .iter()
            .filter(|l| l.kind == LineKind::Goods && norm(&l.what) == norm(&line.what))
        {
            if norm(&l.unit) != norm(&line.unit) {
                other_unit = true;
            } else if best.is_none_or(|(b, _)| k.bill.bill_date >= b.bill.bill_date) {
                best = Some((k, l.unit_price));
            }
        }
    }
    (best, other_unit)
}

/// All the checks of a new bill against the bills kept before it. The order is the order the owner
/// reads them in: the bill as a whole first, then line by line.
pub fn check_bill(new: &Bill, earlier: &[Kept], said: Same, today: Date) -> Vec<Check> {
    let mut out = Vec::new();
    let names = |c: &mut Check, old: &Kept| {
        c.other_id = Some(old.id.clone());
        c.other_number = Some(old.bill.number.clone());
        c.other_supplier = old.bill.supplier.clone();
        let on = old.bill.bill_date;
        c.other_day = Some((on, on.year != today.year));
    };
    let of_supplier: Vec<&Kept> = earlier
        .iter()
        .filter(|k| same_supplier(&k.bill.supplier, &new.supplier, said))
        .collect();
    if let Some(old) = of_supplier.iter().find(|k| is_twice(new, &k.bill)) {
        let mut c = plain(Code::Twice, "", "");
        names(&mut c, old);
        out.push(c);
    } else if let Some(old) = of_supplier
        .iter()
        .find(|k| looks_same(new, &k.bill) || is_part_left_out(new, &k.bill))
    {
        let mut c = plain(Code::LooksSame, "", "");
        names(&mut c, old);
        c.days_apart = Some(days_between(new, &old.bill));
        out.push(c);
    }
    if new.part_n > 1
        && !of_supplier.iter().any(|k| {
            same_number(new, &k.bill) && k.bill.part_n == 1 && k.bill.part_of == new.part_of
        })
    {
        out.push(plain(Code::PartMissing, "", ""));
    }
    if of_supplier.is_empty() {
        out.push(plain(Code::NewSupplier, "", ""));
    }
    for (i, l) in new.lines.iter().enumerate() {
        if l.written_total
            .is_some_and(|w| (w - l.computed_total).abs() > 1)
        {
            let mut c = plain(Code::SumOff, &l.what, &l.unit);
            c.line = Some(i);
            c.was = Some(l.computed_total);
            c.now = l.written_total;
            out.push(c);
        }
    }
    if let Some(w) = new.written_total {
        if (w - new.total).abs() > TOTAL_ALLOWANCE {
            let mut c = plain(Code::SumOff, "", "");
            c.was = Some(new.total);
            c.now = Some(w);
            out.push(c);
        }
    }
    let biggest = of_supplier.iter().map(|k| k.bill.total).max();
    if let Some(big) = biggest {
        if i128::from(new.total) >= TOTAL_FAR_OFF_TIMES * i128::from(big) && big > 0 {
            let mut c = plain(Code::TotalFarOff, "", "");
            c.was = Some(big);
            c.now = Some(new.total);
            out.push(c);
        }
    }
    let age = days_from_civil(today) - days_from_civil(new.bill_date);
    if !(0..=MAX_DAYS_TO_DUE).contains(&age) {
        out.push(plain(Code::DateOff, "", ""));
    }
    for (i, l) in new.lines.iter().enumerate() {
        // A discount, a delivery or a tax is not a price of goods: it is never compared.
        if l.kind != LineKind::Goods {
            continue;
        }
        let (last, other_unit) = last_price(l, new, earlier, said);
        let mut c = plain(Code::PriceUp, &l.what, &l.unit);
        c.line = Some(i);
        let Some((k, was)) = last else {
            c.code = if other_unit {
                Code::UnitChanged
            } else {
                Code::NewItem
            };
            if of_supplier.is_empty() && !other_unit {
                continue;
            }
            out.push(c);
            continue;
        };
        let (was_w, now_w) = (i128::from(was), i128::from(l.unit_price));
        c.was = Some(was);
        c.now = Some(l.unit_price);
        c.other_id = Some(k.id.clone());
        c.other_number = Some(k.bill.number.clone());
        if now_w >= FAR_OFF_TIMES * was_w || FAR_OFF_TIMES * now_w <= was_w {
            c.code = Code::FarOff;
        } else if now_w > was_w && (now_w - was_w) * 1000 >= PRICE_UP_TENTHS * was_w {
            c.tenths_of_percent = i64::try_from((now_w - was_w) * 1000 / was_w).ok();
        } else {
            continue;
        }
        out.push(c);
    }
    out
}

fn pick(lang: Lang, en: String, id: String) -> String {
    match lang {
        Lang::English => en,
        Lang::Indonesian => id,
    }
}

fn money(n: i64, lang: Lang) -> String {
    rupiah(n.unsigned_abs(), lang)
}

fn percent(tenths: i64, lang: Lang) -> String {
    let sep = if lang == Lang::English { '.' } else { ',' };
    format!("{}{sep}{}%", tenths / 10, tenths % 10)
}

/// The sentence the owner reads, in their language.
pub fn check_words(c: &Check, lang: Lang) -> String {
    let (was, now) = (c.was.unwrap_or(0), c.now.unwrap_or(0));
    let other = match c.other_number.as_deref() {
        Some(n) if !n.is_empty() => n.to_string(),
        _ => pick(lang, "an earlier bill".into(), "tagihan sebelumnya".into()),
    };
    let on = match c.other_day {
        Some((d, year)) => {
            let year = if year {
                format!(" {}", d.year)
            } else {
                String::new()
            };
            let word = month_word(d.month, lang);
            pick(
                lang,
                format!(" of {} {word}{year}", d.day),
                format!(" dari {} {word}{year}", d.day),
            )
        }
        None => String::new(),
    };
    let (mut en, mut id) = (String::from("bill "), String::from("tagihan "));
    match c.other_number.as_deref() {
        Some(n) if !n.is_empty() => {
            en.push_str(n);
            id.push_str(n);
        }
        // Without a number: whose bill, and of which day.
        _ => {
            en = format!("the bill from {}", c.other_supplier);
            id.push_str(&c.other_supplier);
        }
    }
    let that = pick(lang, format!("{en}{on}"), format!("{id}{on}"));
    let what = &c.what;
    let unit = &c.unit;
    match c.code {
        Code::Twice => pick(
            lang,
            format!("This is the same as {that}. It was not added again. Add it only if it is a second bill."),
            format!("Ini sama dengan {that}. Tidak ditambahkan lagi. Tambahkan hanya jika ini tagihan kedua."),
        ),
        Code::LooksSame => {
            let n = c.days_apart.unwrap_or(0);
            let days = match (n, lang) {
                (0, Lang::English) => "the same day".to_string(),
                (0, Lang::Indonesian) => "pada hari yang sama".to_string(),
                (1, Lang::English) => "a day apart".to_string(),
                (n, Lang::English) => format!("{n} days apart"),
                (n, Lang::Indonesian) => format!("selisih {n} hari"),
            };
            pick(
                lang,
                format!("This looks like {that}: the same supplier, the same total, {days}. Add it only if it is a second bill."),
                format!("Ini mirip {that}: pemasok dan total sama, {days}. Tambahkan hanya jika ini tagihan kedua."),
            )
        }
        Code::SumOff if c.line.is_some() => pick(
            lang,
            format!("The line {what} adds up to {}, the bill says {}.", money(was, lang), money(now, lang)),
            format!("Baris {what} jumlahnya {}, di tagihan tertulis {}.", money(was, lang), money(now, lang)),
        ),
        Code::SumOff => pick(
            lang,
            format!("The lines add up to {}, the bill says {}. Use {}, or keep {} and write why.", money(was, lang), money(now, lang), money(was, lang), money(now, lang)),
            format!("Baris-barisnya berjumlah {}, di tagihan tertulis {}. Pakai {}, atau tetap {} dan tulis alasannya.", money(was, lang), money(now, lang), money(was, lang), money(now, lang)),
        ),
        Code::PriceUp => {
            let diff = money(now - was, lang);
            let pct = percent(c.tenths_of_percent.unwrap_or(0), lang);
            pick(
                lang,
                format!("{what} is {diff} more per {unit} than on bill {other} ({}), up {pct}.", money(was, lang)),
                format!("{what} naik {diff} per {unit} dari tagihan {other} ({}), naik {pct}.", money(was, lang)),
            )
        }
        Code::FarOff => pick(
            lang,
            format!("{what}: the last price was {} per {unit}, this one is {}. Is there a mistake in a number?", money(was, lang), money(now, lang)),
            format!("{what}: harga terakhir {} per {unit}, sekarang {}. Apakah ada angka yang salah?", money(was, lang), money(now, lang)),
        ),
        Code::TotalFarOff => pick(
            lang,
            format!("This bill is {}. The largest earlier bill of this supplier was {}. Is there a mistake in a number?", money(now, lang), money(was, lang)),
            format!("Tagihan ini {}. Tagihan terbesar sebelumnya dari pemasok ini {}. Apakah ada angka yang salah?", money(now, lang), money(was, lang)),
        ),
        Code::UnitChanged => pick(
            lang,
            format!("{what} was bought in another unit before, so the price cannot be compared."),
            format!("{what} sebelumnya dibeli dengan satuan lain, jadi harganya tidak bisa dibandingkan."),
        ),
        Code::DateOff => pick(
            lang,
            "The bill date is in the future or more than 400 days ago. Please look at it.".to_string(),
            "Tanggal tagihan di masa depan atau lebih dari 400 hari lalu. Mohon dilihat lagi.".to_string(),
        ),
        Code::PartMissing => pick(
            lang,
            "This is a later part, and the first part was not added. Add the first part first.".to_string(),
            "Ini bagian berikutnya, dan bagian pertama belum ditambahkan. Tambahkan bagian pertama dulu.".to_string(),
        ),
        Code::NewSupplier => pick(
            lang,
            "A new supplier. There is nothing to compare with yet.".to_string(),
            "Pemasok baru. Belum ada yang bisa dibandingkan.".to_string(),
        ),
        Code::NewItem => pick(
            lang,
            format!("{what} is new for this supplier, so the price is not compared."),
            format!("{what} baru untuk pemasok ini, jadi harganya tidak dibandingkan."),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::supplier_bill::{read_bill, BillWords, LineKind, LineWords};

    fn today() -> Date {
        Date {
            year: 2027,
            month: 3,
            day: 16,
        }
    }

    fn make(supplier: &str, number: &str, date: &str, lines: &[(&str, &str, &str)]) -> Bill {
        let w = BillWords {
            supplier: supplier.into(),
            number: number.into(),
            bill_date: date.into(),
            due: date.into(),
            lines: lines
                .iter()
                .map(|(what, q, p)| LineWords {
                    kind: Default::default(),
                    what: what.to_string(),
                    quantity: q.to_string(),
                    price: p.to_string(),
                    total: String::new(),
                })
                .collect(),
            ..Default::default()
        };
        read_bill(&w, &[], today()).bill.expect("a good bill")
    }

    fn kept(id: &str, bill: Bill) -> Kept {
        Kept {
            id: id.into(),
            bill,
        }
    }

    fn codes(cs: &[Check]) -> Vec<&'static str> {
        cs.iter().map(|c| c.code.name()).collect()
    }

    fn old_flour() -> Vec<Kept> {
        vec![kept(
            "B001",
            make(
                "Toko Makmur",
                "M-0391",
                "2027-02-03",
                &[("Flour", "4 sack", "310.000")],
            ),
        )]
    }

    #[test]
    fn a_price_up_is_said_with_the_old_bill_and_one_decimal() {
        let new = make(
            "toko makmur",
            "M-0412",
            "2027-03-03",
            &[("Flour", "4 sack", "350.000"), ("Sugar", "10 kg", "17.500")],
        );
        let cs = check_bill(&new, &old_flour(), &[], today());
        assert_eq!(codes(&cs), ["price_up", "new_item"]);
        assert_eq!(cs[0].tenths_of_percent, Some(129));
        assert!(!cs[0].code.holds());
        assert_eq!(
            check_words(&cs[0], Lang::English),
            "Flour is Rp40,000 more per sack than on bill M-0391 (Rp310,000), up 12.9%."
        );
        assert_eq!(
            check_words(&cs[0], Lang::Indonesian),
            "Flour naik Rp40.000 per sack dari tagihan M-0391 (Rp310.000), naik 12,9%."
        );
    }

    #[test]
    fn the_edges_of_a_price_up_are_whole_numbers() {
        let at = |p: &str| {
            let new = make(
                "Toko Makmur",
                "M-1",
                "2027-03-03",
                &[("Flour", "1 sack", p)],
            );
            codes(&check_bill(&new, &old_flour(), &[], today()))
        };
        assert!(at("340.999").is_empty());
        assert_eq!(at("341.000"), ["price_up"]);
        assert_eq!(at("620.000"), ["far_off"]);
        assert_eq!(at("619.999"), ["price_up"]);
        assert_eq!(at("155.000"), ["far_off"]);
        assert!(at("155.001").is_empty());
        assert!(at("300.000").is_empty());
    }

    #[test]
    fn the_same_bill_twice_is_held_and_a_second_part_is_not_the_same_bill() {
        let first = make(
            "Toko Makmur",
            "M-0412",
            "2027-03-03",
            &[("Flour", "4 sack", "350.000")],
        );
        let kept1 = vec![kept("B004", first.clone())];
        let again = check_bill(&first, &kept1, &[], today());
        assert_eq!(codes(&again), ["twice"]);
        assert!(again[0].code.holds());
        assert_eq!(again[0].other_id.as_deref(), Some("B004"));
        // It says which one is meant: the number and the day, the year when it is another one.
        let says = |cs: &[Check], lang| check_words(&cs[0], lang);
        assert!(
            says(&again, Lang::English).starts_with("This is the same as bill M-0412 of 3 March. ")
        );
        assert!(says(&again, Lang::Indonesian)
            .starts_with("Ini sama dengan tagihan M-0412 dari 3 Maret. "));
        let later = Date {
            year: 2028,
            ..today()
        };
        let again = check_bill(&first, &kept1, &[], later);
        assert!(says(&again, Lang::Indonesian).contains("M-0412 dari 3 Maret 2027. "));
        // Same number written differently, other case and spaces.
        let mut loud = first.clone();
        loud.supplier = "TOKO  MAKMUR".into();
        loud.number = "m-0412 ".into();
        assert_eq!(codes(&check_bill(&loud, &kept1, &[], today())), ["twice"]);
        // No number match, but the same supplier, total and date: it looks like the same bill.
        let mut other = first.clone();
        other.number = "X-9".into();
        let cs = check_bill(&other, &kept1, &[], today());
        assert_eq!(codes(&cs), ["looks_same"]);
        assert!(check_words(&cs[0], Lang::English).contains("the same day"));
        assert!(says(&cs, Lang::Indonesian).starts_with("Ini mirip tagihan M-0412 dari 3 Maret: "));
        // Without a number: whose bill it is, and its day.
        let mut none = first.clone();
        none.number = String::new();
        let cs = check_bill(&other, &[kept("B004", none)], &[], today());
        assert!(says(&cs, Lang::English)
            .starts_with("This looks like the bill from Toko Makmur of 3 March: "));
        assert!(
            says(&cs, Lang::Indonesian).starts_with("Ini mirip tagihan Toko Makmur dari 3 Maret: ")
        );
        // Another part of the same number is its own bill.
        let mut part = make(
            "Toko Makmur",
            "M-0412",
            "2027-03-03",
            &[("Flour", "5 sack", "350.000")],
        );
        part.part_n = 2;
        part.part_of = 2;
        let mut one_of_two = first.clone();
        one_of_two.part_of = 2;
        let k = vec![kept("B004", one_of_two)];
        assert!(check_bill(&part, &k, &[], today())
            .iter()
            .all(|c| c.code != Code::Twice));
        // A part two with no part one asks for part one.
        assert_eq!(
            codes(&check_bill(&part, &[], &[], today())),
            ["part_missing", "new_supplier"]
        );
    }

    #[test]
    fn a_sum_that_does_not_add_up_is_held() {
        let w = BillWords {
            supplier: "Pak Joko".into(),
            number: "J-2".into(),
            bill_date: "2027-03-14".into(),
            due: "2027-03-30".into(),
            total: "320.000".into(),
            lines: vec![
                LineWords {
                    kind: Default::default(),
                    what: "Eggs".into(),
                    quantity: "10 kg".into(),
                    price: "28.000".into(),
                    total: "280.000".into(),
                },
                LineWords {
                    kind: Default::default(),
                    what: "Boxes".into(),
                    quantity: "20".into(),
                    price: "1.500".into(),
                    total: "30.000".into(),
                },
            ],
            ..Default::default()
        };
        let b = read_bill(&w, &[], today()).bill.unwrap();
        let cs = check_bill(&b, &[], &[], today());
        assert_eq!(codes(&cs), ["new_supplier", "sum_off"]);
        assert_eq!((cs[1].was, cs[1].now), (Some(310_000), Some(320_000)));
        assert!(check_words(&cs[1], Lang::English).contains("Use Rp310,000, or keep Rp320,000"));
        // One rupiah off on the total is not a mismatch; a line off by more is.
        let mut b2 = b.clone();
        b2.written_total = Some(310_001);
        assert!(check_bill(&b2, &[], &[], today())
            .iter()
            .all(|c| c.code != Code::SumOff));
        b2.lines[0].written_total = Some(281_000);
        let cs = check_bill(&b2, &[], &[], today());
        assert!(cs
            .iter()
            .any(|c| c.code == Code::SumOff && c.line == Some(0)));
    }

    #[test]
    fn a_number_far_off_is_held_and_takes_the_place_of_a_price_up() {
        let old = vec![kept(
            "B003",
            make(
                "Agen Gas Barokah",
                "G-1",
                "2027-02-12",
                &[("Gas", "3 tube", "22.000")],
            ),
        )];
        let new = make(
            "Agen Gas Barokah",
            "G-2",
            "2027-03-12",
            &[("Gas", "3 tube", "220.000")],
        );
        let cs = check_bill(&new, &old, &[], today());
        assert_eq!(codes(&cs), ["total_far_off", "far_off"]);
        assert!(cs.iter().all(|c| c.code.holds()));
        assert!(check_words(&cs[1], Lang::English).contains("last price was Rp22,000 per tube"));
        // The total at three times the largest earlier bill, and not below.
        let at = |q: &str| {
            let b = make(
                "Agen Gas Barokah",
                "G-3",
                "2027-03-12",
                &[("Gas", q, "22.000")],
            );
            codes(&check_bill(&b, &old, &[], today()))
        };
        assert_eq!(at("9 tube"), ["total_far_off"]);
        assert!(at("8 tube").is_empty());
    }

    #[test]
    fn another_unit_is_not_compared_and_two_names_are_asked_about_once() {
        let new = make(
            "Toko Makmur",
            "M-5",
            "2027-03-03",
            &[("Flour", "100 kg", "15.000")],
        );
        assert_eq!(
            codes(&check_bill(&new, &old_flour(), &[], today())),
            ["unit_changed"]
        );
        let kept1 = old_flour();
        assert_eq!(maybe_same_supplier("Makmur", &kept1), Some("Toko Makmur"));
        assert_eq!(maybe_same_supplier("Toko  makmur", &kept1), None);
        assert_eq!(maybe_same_supplier("Mak", &kept1), None);
        // Once the owner has said they are one, the old price is the one that counts.
        let makmur = make(
            "Makmur",
            "M-6",
            "2027-03-03",
            &[("Flour", "4 sack", "350.000")],
        );
        assert_eq!(
            codes(&check_bill(&makmur, &kept1, &[], today())),
            ["new_supplier"]
        );
        let said = vec![("Makmur".to_string(), "Toko Makmur".to_string())];
        assert_eq!(
            codes(&check_bill(&makmur, &kept1, &said, today())),
            ["price_up"]
        );
    }

    #[test]
    fn a_date_in_the_future_or_long_ago_is_held() {
        let future = make(
            "Toko Makmur",
            "M-7",
            "2027-03-20",
            &[("Flour", "1 sack", "310.000")],
        );
        assert_eq!(
            codes(&check_bill(&future, &old_flour(), &[], today())),
            ["date_off"]
        );
        let old = make(
            "Toko Makmur",
            "M-8",
            "2026-01-01",
            &[("Flour", "1 sack", "310.000")],
        );
        assert_eq!(
            codes(&check_bill(&old, &old_flour(), &[], today())),
            ["date_off"]
        );
    }

    #[test]
    fn a_number_is_compared_by_its_letters_and_digits_and_a_look_alike_is_held() {
        let old = vec![kept(
            "B001",
            make(
                "Toko Makmur",
                "M-0391",
                "2027-02-03",
                &[("Flour", "4 sack", "310.000")],
            ),
        )];
        let at = |supplier: &str, number: &str, date: &str, price: &str| {
            let b = make(supplier, number, date, &[("Flour", "4 sack", price)]);
            codes(&check_bill(&b, &old, &[], today()))
        };
        // The same number written another way is the same bill, also with other words and lines.
        assert_eq!(
            at("toko  makmur", "M0391", "2027-02-03", "310.000"),
            ["twice"]
        );
        assert_eq!(
            at("TOKO MAKMUR", " m 0391 ", "2027-01-20", "320.000"),
            ["twice"]
        );
        // Same supplier, same total, up to six days apart, other number or none: held.
        assert_eq!(
            at("Toko Makmur", "X-1", "2027-02-09", "310.000"),
            ["looks_same"]
        );
        assert_eq!(
            at("Toko Makmur", "", "2027-01-28", "310.000"),
            ["looks_same"]
        );
        // A weekly delivery of the same sum, exactly seven days apart, is not held.
        assert!(at("Toko Makmur", "X-2", "2027-02-10", "310.000")
            .iter()
            .all(|c| *c != "looks_same"));
        assert!(at("Toko Makmur", "X-2", "2027-01-27", "310.000")
            .iter()
            .all(|c| *c != "looks_same"));
        // Another total, another supplier: nothing.
        assert!(at("Toko Makmur", "X-3", "2027-02-04", "311.000")
            .iter()
            .all(|c| *c != "looks_same"));
        assert!(!at("Toko Lain", "X-3", "2027-02-04", "310.000").contains(&"looks_same"));
    }

    #[test]
    fn a_name_one_or_two_letters_away_is_asked_about() {
        let eggs = vec![kept(
            "B001",
            make(
                "Telur Bu Sri",
                "1",
                "2027-02-03",
                &[("Telur", "1 kg", "28.000")],
            ),
        )];
        assert_eq!(
            maybe_same_supplier("Telur Bu Sry", &eggs),
            Some("Telur Bu Sri")
        );
        assert_eq!(
            maybe_same_supplier("Telor Bu Sry", &eggs),
            Some("Telur Bu Sri")
        );
        assert_eq!(
            maybe_same_supplier("Telur Bu Sri", &eggs),
            None,
            "the same name is not asked"
        );
        assert_eq!(maybe_same_supplier("Telur Pak Joko", &eggs), None);
        let short = vec![kept(
            "B001",
            make("Ani", "1", "2027-02-03", &[("Telur", "1 kg", "28.000")]),
        )];
        assert_eq!(maybe_same_supplier("Ana", &short), None, "too short to say");
    }

    #[test]
    fn a_discount_or_a_delivery_is_never_compared_as_a_price() {
        let with = |supplier: &str, number: &str, date: &str, off: &str, send: &str| {
            let w = BillWords {
                supplier: supplier.into(),
                number: number.into(),
                bill_date: date.into(),
                due: date.into(),
                lines: vec![
                    LineWords {
                        kind: LineKind::Goods,
                        what: "Flour".into(),
                        quantity: "4 sack".into(),
                        price: "310.000".into(),
                        total: String::new(),
                    },
                    LineWords {
                        kind: LineKind::Takes,
                        what: "Diskon".into(),
                        quantity: String::new(),
                        price: off.into(),
                        total: String::new(),
                    },
                    LineWords {
                        kind: LineKind::Adds,
                        what: "Ongkir".into(),
                        quantity: String::new(),
                        price: send.into(),
                        total: String::new(),
                    },
                ],
                ..Default::default()
            };
            read_bill(&w, &[], today()).bill.expect("a good bill")
        };
        let old = vec![kept(
            "B001",
            with("Toko Makmur", "M-1", "2027-02-03", "10.000", "10.000"),
        )];
        let new = with("Toko Makmur", "M-2", "2027-03-03", "50.000", "100.000");
        assert_eq!(new.total, 4 * 310_000 - 50_000 + 100_000);
        let cs = check_bill(&new, &old, &[], today());
        assert!(cs.is_empty(), "{:?}", codes(&cs));
    }
}
