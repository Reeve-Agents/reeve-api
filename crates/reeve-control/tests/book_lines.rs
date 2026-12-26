//! T-DP-755: the rows of six kinds of business become money lines through one form, and what was paid
//! out judges them to the rupiah. All rows, names and numbers are invented.

use reeve_connectors::forms::sheet::CellKind;
use reeve_control::book::count::{counted, Import};
use reeve_control::book::line::{check, from_bytes, to_bytes, Kind, Line, Origin, Way};
use reeve_control::book::lines::{Fault, Form, Named, Paid, Why};
use reeve_control::book::payout::{against_total, comes_to, made, Made};
use reeve_verify::Lang;
use serde_json::{json, Value};

/// A cell as a sheet has it: a number, or words. `=` is a formula without a result, `!` an error of
/// the sheet, `~` a long number, `@` a real day.
fn cell(column: &str, at: String, text: &str) -> Named {
    // `?` is a number written in a way that nobody knows, `%` a percent.
    let unsure = text.starts_with('?');
    let text = text.trim_start_matches('?');
    let (kind, text) = match text.chars().next() {
        Some('%') => (CellKind::Percent(text[1..].into()), "0.1"),
        Some('=') => (CellKind::Formula, text),
        Some('!') => (CellKind::SheetError, &text[1..]),
        Some('~') => (CellKind::LongNumber, &text[1..]),
        Some('@') => (CellKind::Day(text[1..].into()), "46000"),
        // "350.000" is how a person writes thousands, so it is text there.
        _ if text.parse::<f64>().is_ok() && !text.ends_with(".000") => (CellKind::Number, text),
        _ => (CellKind::Text, text),
    };
    Named {
        column: column.into(),
        at,
        text: text.into(),
        kind,
        unsure,
    }
}

/// A table as it stands in a sheet: the first line has the names, the columns are cut by `|`.
fn table(sheet: &str, text: &str) -> Vec<Vec<Named>> {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let split = |l: &str| l.split('|').map(|c| c.trim().to_string()).collect::<Vec<_>>();
    let heads = split(lines.next().unwrap());
    let row = |(n, l): (usize, &str)| {
        let cells = split(l);
        assert_eq!(cells.len(), heads.len(), "{l}");
        let named = heads.iter().zip(&cells).enumerate();
        named
            .map(|(c, (head, text))| {
                let at = format!("{sheet}!{}{}", char::from(b'A' + c as u8), n + 2);
                cell(head, at, text)
            })
            .collect()
    };
    lines.enumerate().map(row).collect()
}

/// A form and a file of it.
type Source = (Form, Vec<Vec<Named>>);

fn form(value: Value) -> Form {
    serde_json::from_value(value).unwrap()
}

/// Orders of TikTok Shop, where Tokopedia arrives too.
fn shop_orders() -> Source {
    let form = form(json!({
        "source": "tiktok-order-file", "version": 1, "once": "orders", "days": "day_first",
        "place": {"column": {"name": "Channel", "words": {"TikTok Shop": "tiktok-shop", "Tokopedia": "tokopedia"}}},
        "columns": {
            "Order ID": "order", "Channel": "place", "Created": "day", "Product": "thing", "Note": "nothing",
            "Status": {"status": {"Completed": "counts", "Canceled": "called_off"}},
            "Subtotal": {"money": {"kind": "sale", "sign": "plus"}},
            "Seller voucher": {"money": {"kind": "voucher", "sign": "minus"}}
        }
    }));
    let rows = table("Orders", "
        Order ID | Channel | Created | Product | Note | Status | Subtotal | Seller voucher
        5800-1 | Tokopedia | 03/12/2026 10:20 | Totebag | x | Completed | 90000 | -5000
        5800-2 | TikTok Shop | 04/12/2026 | Mug | | Completed | 45000 | 0
        5800-3 | Tokopedia | 04/12/2026 | Mug | | Canceled | 45000 | 0
    ");
    (form, rows)
}

/// A payout of a shop: a column for each kind, and what was paid out for each order.
fn shop_payout() -> Source {
    let form = form(json!({
        "source": "shopee-payout-file", "version": 1, "once": "rows", "place": {"fixed": "shopee"},
        "columns": {
            "Order": "order", "Ordered": "day", "Paid out": "paid_out",
            "Price": {"money": {"kind": "sale", "sign": "plus"}},
            "Refund": {"money": {"kind": "refund", "sign": "minus"}},
            "Commission": {"money": {"kind": "platform_fee", "sign": "minus"}},
            "Tax": {"money": {"kind": "tax_withheld", "sign": "minus"}},
            "Campaign fee": {"money": {"kind": "other_out", "sign": "minus"}},
            "Released": "paid"
        }
    }));
    let rows = table("Income", "
        Order | Ordered | Paid out | Price | Refund | Commission | Tax | Campaign fee | Released
        2412-A1 | 2026-12-01 | 2026-12-05 | 200000 | 0 | -13000 | -1000 | -2500 | 183500
        2412-B2 | 2026-12-02 | 2026-12-05 | 80000 | -80000 | 0 | 0 | - | 0
        2412-C3 | 2026-12-02 | 2026-12-06 | 50000 | 0 | -3250 | -250 | 0 | 46499
    ");
    (form, rows)
}

/// The export of an own web shop: one amount in each row, and a word that says what it is.
fn web_shop() -> Source {
    let form = form(json!({
        "source": "web-shop-file", "version": 2, "once": "rows", "place": {"fixed": "web-shop"},
        "columns": {
            "Ref": "order", "Date": "day", "Amount": {"amount": {"signed": true}},
            "Type": {"what": {"charge": "sale", "refund": "refund", "fee": "platform_fee"}}
        }
    }));
    let rows = table("Export", "
        Ref | Date | Type | Amount
        W-100 | @2026-12-03 | charge | 150000
        W-100 | @2026-12-03 | fee | -4350
        W-101 | @2026-12-04 | refund | -150000
        W-102 | @2026-12-05 | reserve hold 7 | -20000
        W-103 | @2026-12-09 | fee | 4350
    ");
    (form, rows)
}

/// A sheet of the owner: amounts as people write them, days with the day first.
fn plain(source: &str, place: &str, words: Value) -> Form {
    form(json!({
        "source": source, "version": 1, "once": "rows", "place": {"fixed": place},
        "days": "day_first", "thousands": ".",
        "columns": {
            "No": "order", "Tanggal": "day", "Untuk": "thing", "Jumlah": {"amount": {"signed": false}},
            "Jenis": {"what": words}
        }
    }))
}

fn service() -> Source {
    let words = json!({"DP": "deposit", "Pelunasan": "sale", "Bahan": "cost"});
    let rows = table("Jasa", "
        No | Tanggal | Untuk | Jenis | Jumlah
        J1 | 3/12/26 | Foto nikah | DP | Rp1.500.000
        J1 | 20-12-2026 | Foto nikah | Pelunasan | 3.500.000,00
        J1 | 19.12.2026 | Cetak album | Bahan | Rp 450.000
    ");
    (plain("plain-sheet", "studio", words), rows)
}

fn trip() -> Source {
    let words = json!({"DP kursi": "deposit", "Sewa bus": "cost", "DP kembali": "refund"});
    let rows = table("Bromo", "
        No | Tanggal | Untuk | Jenis | Jumlah
        T1 | 1/12/2026 | Kursi 4 | DP kursi | 350.000
        T2 | 2/12/2026 | Kursi 5 | DP kursi | 350.000
        T2 | 8/12/2026 | Kursi 5 | DP kembali | 350.000
        T9 | 9/12/2026 | Bus 12 kursi | Sewa bus | 2.400.000
    ");
    (plain("plain-sheet", "trip-bromo", words), rows)
}

/// Work for a brand: paid less the tax that was held back.
fn content() -> Source {
    let form = form(json!({
        "source": "brand-sheet", "version": 1, "once": "rows", "place": {"fixed": "brands"},
        "columns": {
            "Invoice": "order", "Paid on": "paid_out", "Work": "thing",
            "Fee": {"money": {"kind": "sale", "sign": "plus"}},
            "PPh 23": {"money": {"kind": "tax_withheld", "sign": "plus"}},
            "Received": "paid"
        }
    }));
    let rows = table("2026", "
        Invoice | Paid on | Work | Fee | PPh 23 | Received
        INV-7 | @2026-12-10 | Video 60 detik | 5000000 | 100000 | 4900000
    ");
    (form, rows)
}

fn rent() -> Source {
    let words = json!({"Sewa": "sale", "Deposit": "deposit", "Listrik": "cost"});
    let rows = table("Kos", "
        No | Tanggal | Untuk | Jenis | Jumlah
        K-1 | 1/12/2026 | Kamar 3 | Sewa | 1.500.000
        K-1 | 1/12/2026 | Kamar 3 | Deposit | 500.000
        K-2 | 5/12/2026 | Gedung | Listrik | Rp812.345
    ");
    (plain("plain-sheet", "kos-melati", words), rows)
}

fn read(of: Source) -> (Form, Made) {
    let (form, rows) = of;
    let made = made(&form, &rows).unwrap_or_else(|f| panic!("{}: {f:?}", form.source));
    (form, made)
}

/// Kind, amount, place and name, as somebody with a pencil writes them down.
fn short(lines: &[Line]) -> Vec<String> {
    let one = |l: &Line| {
        let sign = if l.kind.way() == Way::In { '+' } else { '-' };
        let name = l.name.as_ref().map_or(String::new(), |n| format!(" \"{n}\""));
        format!("{:?} {sign}{} {} {}{name}", l.kind, l.amount, l.place, l.day)
    };
    lines.iter().map(one).collect()
}

#[test]
fn six_kinds_of_business_use_one_form_and_every_line_can_be_kept() {
    let all: [(Source, &[&str]); 7] = [
        (
            shop_orders(),
            &[
                "Sale +90000 tokopedia 2026-12-03",
                "Voucher -5000 tokopedia 2026-12-03",
                "Sale +45000 tiktok-shop 2026-12-04",
                "Sale +0 tokopedia 2026-12-04",
            ],
        ),
        (
            shop_payout(),
            &[
                "Sale +200000 shopee 2026-12-01",
                "PlatformFee -13000 shopee 2026-12-01",
                "TaxWithheld -1000 shopee 2026-12-01",
                "OtherOut -2500 shopee 2026-12-01 \"Campaign fee\"",
                "Sale +80000 shopee 2026-12-02",
                "Refund -80000 shopee 2026-12-02",
                "Sale +50000 shopee 2026-12-02",
                "PlatformFee -3250 shopee 2026-12-02",
                "TaxWithheld -250 shopee 2026-12-02",
                "Difference -1 shopee 2026-12-06",
            ],
        ),
        (
            web_shop(),
            &[
                "Sale +150000 web-shop 2026-12-03",
                "PlatformFee -4350 web-shop 2026-12-03",
                "Refund -150000 web-shop 2026-12-04",
                "OtherOut -20000 web-shop 2026-12-05 \"reserve hold 7\"",
                "OtherIn +4350 web-shop 2026-12-09 \"fee\"",
            ],
        ),
        (
            service(),
            &[
                "Deposit +1500000 studio 2026-12-03",
                "Sale +3500000 studio 2026-12-20",
                "Cost -450000 studio 2026-12-19",
            ],
        ),
        (
            trip(),
            &[
                "Deposit +350000 trip-bromo 2026-12-01",
                "Deposit +350000 trip-bromo 2026-12-02",
                "Refund -350000 trip-bromo 2026-12-08",
                "Cost -2400000 trip-bromo 2026-12-09",
            ],
        ),
        (
            content(),
            &[
                "Sale +5000000 brands 2026-12-10",
                "TaxWithheld -100000 brands 2026-12-10",
            ],
        ),
        (
            rent(),
            &[
                "Sale +1500000 kos-melati 2026-12-01",
                "Deposit +500000 kos-melati 2026-12-01",
                "Cost -812345 kos-melati 2026-12-05",
            ],
        ),
    ];
    for (of, expected) in all {
        let (form, made) = read(of);
        assert_eq!(short(&made.lines), expected, "{}", form.source);
        // The form is data: it survives a file, and what it gives fits the book.
        let copy: Form = serde_json::from_str(&serde_json::to_string(&form).unwrap()).unwrap();
        assert_eq!(copy, form);
        let last = made.lines.iter().map(|l| l.day).max().unwrap();
        let head = form.head(&"ab".repeat(32), last, made.lines.len());
        check(&head, &made.lines).unwrap_or_else(|f| panic!("{}: {f:?}", form.source));
        let back = from_bytes(&to_bytes(&head, &made.lines).unwrap()).unwrap();
        assert_eq!(back, (head.clone(), made.lines.clone()));
        // The same file twice counts once, also with two fees of one amount and other names.
        let twice = [Import { head: &head, lines: &made.lines }; 2];
        assert_eq!(counted(&twice).len(), made.lines.len(), "{}", form.source);
    }
}

/// Tokopedia arrives in a file of TikTok Shop: the place is where it was sold, the source the file.
#[test]
fn the_place_is_not_the_source() {
    let (form, made) = read(shop_orders());
    assert_eq!(form.source, "tiktok-order-file");
    let places: Vec<&str> = made.lines.iter().map(|l| l.place.as_str()).collect();
    assert_eq!(places, ["tokopedia", "tokopedia", "tiktok-shop", "tokopedia"]);
    // Every line leads to its cell.
    assert_eq!(made.lines[1].origin, Origin::Cell("Orders!H2".into()));
    assert_eq!(made.lines[0].order.as_deref(), Some("5800-1"));
    assert_eq!(made.lines[0].thing.as_deref(), Some("Totebag"));
}

/// A deposit is money that came for work that is not done. It is never in the sales.
#[test]
fn a_deposit_is_no_sale() {
    for (of, sales) in [(service(), 3_500_000), (trip(), 0), (rent(), 1_500_000)] {
        let (_, made) = read(of);
        let sum = |kind| {
            let of = made.lines.iter().filter(|l| l.kind == kind);
            of.map(|l| l.amount).sum::<u64>()
        };
        assert!(sum(Kind::Deposit) > 0);
        assert_eq!(sum(Kind::Sale), sales);
    }
}

/// A deduction with a new name: the sum stays right and the owner sees what it is called.
#[test]
fn a_deduction_nobody_knows_is_counted_and_shown_by_its_name() {
    let (_, made) = read(web_shop());
    let new = made.lines.iter().find(|l| l.kind == Kind::OtherOut).unwrap();
    assert_eq!((new.amount, new.name.as_deref()), (20_000, Some("reserve hold 7")));
    assert_eq!(comes_to(&made.lines), 150_000 - 4_350 - 150_000 - 20_000 + 4_350);
    // Without a sign in the file nobody knows its way: it is refused by the cell, not guessed.
    let (form, _) = service();
    let rows = table("Jasa", "No | Tanggal | Untuk | Jenis | Jumlah\n J1 | 3/12/26 | Foto | Lembur | 50.000");
    let fault = made_fault(&form, &rows);
    assert_eq!((fault.why, fault.at.as_str()), (Why::NewWord, "Jasa!D2"));
}

fn made_fault(form: &Form, rows: &[Vec<Named>]) -> Fault {
    made(form, rows).unwrap_err()
}

/// Two deductions of one amount with two names, in two files of one period, are two.
#[test]
fn the_name_of_a_deduction_tells_two_rows_apart() {
    let (form, _) = web_shop();
    let of = |name: &str| {
        let rows = table("Export", &format!("Ref | Date | Type | Amount\n W-1 | @2026-12-03 | {name} | -5000"));
        made(&form, &rows).unwrap().lines
    };
    let (a, b) = (of("reserve hold 7"), of("late fee 7"));
    let head = form.head(&"ab".repeat(32), a[0].day, 1);
    let count = |all: &[&[Line]]| {
        let all: Vec<Import> = all.iter().map(|lines| Import { head: &head, lines }).collect();
        counted(&all).len()
    };
    assert_eq!((count(&[&a, &b]), count(&[&a, &a])), (2, 1));
}

/// One rupiah less was paid out than the lines say. It is found, with the cells it comes from, and
/// the book comes to the money that came.
#[test]
fn one_missing_rupiah_is_found_in_the_row_and_in_the_total() {
    let (_, made) = read(shop_payout());
    assert_eq!(made.differences, 1);
    let off = made.lines.last().unwrap();
    assert_eq!((off.kind, off.amount, off.order.as_deref()), (Kind::Difference, 1, Some("2412-C3")));
    let Origin::Rule { name, cells } = &off.origin else { panic!("{off:?}") };
    assert_eq!(name, "payout_check");
    assert_eq!(cells, &["Income!D4", "Income!F4", "Income!G4", "Income!I4"]);
    assert_eq!(comes_to(&made.lines), 183_500 + 46_499);
    // The total of a payout, which stands once in the file: equal, one more, one less.
    let day = made.lines[0].paid_out.unwrap();
    for (total, kind) in [(183_500, None), (183_501, Some(Kind::DifferenceMore)), (183_499, Some(Kind::Difference))] {
        let mut all = made.clone();
        let paid = Paid { amount: total, at: "Summary!B3".into(), day, order: None, sum: None, place: "shopee".into() };
        against_total(&mut all, &paid, false);
        let more = all.lines.get(made.lines.len());
        assert_eq!(more.map(|l| (l.kind, l.amount)), kind.map(|k| (k, 1)), "{total}");
        let on_the_day = |l: &&Line| l.paid_out == Some(day);
        assert_eq!(comes_to(all.lines.iter().filter(on_the_day)), total);
        if let Some(l) = more {
            let Origin::Rule { cells, .. } = &l.origin else { panic!("{l:?}") };
            assert_eq!(cells, &["Summary!B3", "Income!D2", "Income!E3"]);
        }
    }
}

/// Each fault names the column and the cell, in both languages, and nothing of what is in the cell.
#[test]
fn what_cannot_be_read_is_refused_by_its_cell_and_nothing_is_guessed() {
    let (form, _) = shop_payout();
    let row = |price: &str, day: &str| {
        table("Income", &format!("Order | Paid out | Price\n 2412-A1 | {day} | {price}"))
    };
    for (price, day, why, at) in [
        ("=SUM(A1:A9)", "2026-12-05", Why::NoResult, "Income!C2"),
        ("!#REF!", "2026-12-05", Why::NoResult, "Income!C2"),
        ("~1234567890123456", "2026-12-05", Why::LongNumber, "Income!C2"),
        ("200000.5", "2026-12-05", Why::Parts, "Income!C2"),
        ("Rp200.000", "2026-12-05", Why::Thousands, "Income!C2"),
        ("two hundred", "2026-12-05", Why::Amount, "Income!C2"),
        ("200000", "05/12/2026", Why::Day, "Income!B2"),
        ("200000", "2026-02-30", Why::Day, "Income!B2"),
        ("200000", "", Why::Day, "Income!A2"),
    ] {
        let fault = made_fault(&form, &row(price, day));
        assert_eq!((fault.why, fault.at.as_str()), (why, at), "{price} {day}");
        for (lang, end) in [(Lang::English, "Nothing was read."), (Lang::Indonesian, "Tidak ada yang dibaca.")] {
            let words = fault.words(lang);
            assert!(words.ends_with(end) && words.contains(&fault.column), "{words}");
            assert!(!words.contains("two hundred") && !words.contains("200000"), "{words}");
        }
    }
    let new = table("Income", "Order | Paid out | Price | Biaya baru\n 2412-A1 | 2026-12-05 | 200000 | 1");
    let fault = made_fault(&form, &new);
    assert_eq!((fault.why, fault.column.as_str()), (Why::NewColumn, "Biaya baru"));
    let (orders, _) = shop_orders();
    for (channel, status, column) in [("Lazada", "Completed", "Channel"), ("Tokopedia", "On hold", "Status")] {
        let rows = table("Orders", &format!("Order ID | Channel | Created | Status | Subtotal\n 5800-1 | {channel} | 2026-12-01 | {status} | 1000"));
        let fault = made_fault(&orders, &rows);
        assert_eq!((fault.why, fault.column.as_str()), (Why::NewWord, column));
    }
}

/// The ways in which people and programs write one amount.
#[test]
fn an_amount_is_read_in_every_way_of_writing_it_and_never_half() {
    let (mut form, _) = service();
    let amount = |form: &Form, text: &str, kind: CellKind| {
        let mut rows = table("Jasa", "No | Tanggal | Untuk | Jenis | Jumlah\n J1 | 3/12/26 | Foto | Pelunasan | 1");
        let last = rows[0].last_mut().unwrap();
        (last.text, last.kind) = (text.into(), kind);
        let made = made(form, &rows).map_err(|f| f.why)?;
        Ok::<i64, Why>(comes_to(&made.lines))
    };
    for text in ["Rp1.250.000", "Rp 1.250.000,00", "1250000", "Rp. 1.250.000", "IDR 1.250.000"] {
        assert_eq!(amount(&form, text, CellKind::Text), Ok(1_250_000), "{text}");
    }
    for text in ["-Rp1.250.000", "Rp-1.250.000", "(1.250.000)", "- 1.250.000"] {
        assert_eq!(amount(&form, text, CellKind::Text), Ok(-1_250_000), "{text}");
    }
    for text in ["1.25.000", "1.2500", "1,250.000", "--5", "1.250.000,5", "Rp", "12 ribu", "1 250 000", "1.250,000"] {
        assert!(amount(&form, text, CellKind::Text).is_err(), "{text}");
    }
    form.thousands = Some(',');
    assert_eq!(amount(&form, "1,250,000.00", CellKind::Text), Ok(1_250_000));
    for (text, n) in [("1250000", 1_250_000), ("1250000.0", 1_250_000), ("1.25E6", 1_250_000), ("-3.0E1", -30), ("0", 0), ("1250000.00", 1_250_000)] {
        assert_eq!(amount(&form, text, CellKind::Number), Ok(n), "{text}");
    }
    for text in ["1.5", "1.25E1", "1e99", "NaN", "0.1"] {
        assert!(amount(&form, text, CellKind::Number).is_err(), "{text}");
    }
}

/// A cell that nobody can tell apart is never money, a day or an order number. It is asked about, and
/// the owner's answer for the column is all that is needed.
#[test]
fn a_cell_nobody_can_tell_apart_is_asked_about_and_never_taken() {
    let (form, _) = shop_payout();
    let row = |order: &str, day: &str, price: &str| {
        table("Income", &format!("Order | Paid out | Price\n {order} | {day} | {price}"))
    };
    for (order, day, price, why, at) in [
        ("2412-A1", "2026-12-05", "?200000", Why::Unsure, "Income!C2"),
        ("?241205", "2026-12-05", "200000", Why::Unsure, "Income!A2"),
        ("2412-A1", "?46000", "200000", Why::Unsure, "Income!B2"),
        // "3-4" that a sheet turned into a day, a formula without its result, digits that are lost.
        ("@2026-04-03", "2026-12-05", "200000", Why::Name, "Income!A2"),
        ("%10%", "2026-12-05", "200000", Why::Name, "Income!A2"),
        ("=A1", "2026-12-05", "200000", Why::NoResult, "Income!A2"),
        ("~2412051234567890", "2026-12-05", "200000", Why::LongNumber, "Income!A2"),
        ("2412-A1", "2026-12-05", "%10%", Why::Amount, "Income!C2"),
        ("2412-A1", "2026-12-05", "@2026-12-05", Why::Amount, "Income!C2"),
        ("2412-A1", "46000", "200000", Why::Day, "Income!B2"),
    ] {
        let fault = made_fault(&form, &row(order, day, price));
        assert_eq!((fault.why, fault.at.as_str()), (why, at), "{order} {day} {price}");
    }
    let mut answered = row("2412-A1", "2026-12-05", "?200000");
    answered[0][2].unsure = false;
    assert_eq!(comes_to(&made(&form, &answered).unwrap().lines), 200_000);
    // In a column that is not needed it does not matter.
    let (orders, _) = shop_orders();
    let note = table("Orders", "Order ID | Channel | Created | Note | Status | Subtotal\n 5800-1 | Tokopedia | 2026-12-01 | ?12 | Completed | 1000");
    assert_eq!(made(&orders, &note).unwrap().lines.len(), 1);
}

/// Thousands of rupiah are a word of the card, for each column of its own.
#[test]
fn thousands_of_rupiah_are_said_by_the_card_and_by_nothing_else() {
    let (mut form, _) = shop_payout();
    let row = |price: &str, fee: &str| {
        let rows = format!("Order | Paid out | Price | Commission\n A1 | 2026-12-05 | {price} | {fee}");
        table("Income", &rows)
    };
    let amounts = |form: &Form, price: &str, fee: &str| -> Result<Vec<u64>, Why> {
        let made = made(form, &row(price, fee)).map_err(|f| f.why)?;
        Ok(made.lines.iter().map(|l| l.amount).collect())
    };
    assert_eq!(amounts(&form, "200", "-13"), Ok(vec![200, 13]));
    form.in_thousands.insert("Price".into());
    assert_eq!(amounts(&form, "200", "-13"), Ok(vec![200_000, 13]));
    assert_eq!(amounts(&form, "12.5", "-13"), Ok(vec![12_500, 13]));
    assert_eq!(amounts(&form, "0.001", "-13"), Ok(vec![1, 13]));
    assert_eq!(amounts(&form, "0.0001", "-13"), Err(Why::Parts));
    form.thousands = Some('.');
    for (text, n) in [("Rp1.250", 1_250_000), ("12,5", 12_500), ("Rp 12,75", 12_750), ("007", 7_000)] {
        assert_eq!(amounts(&form, text, "-13"), Ok(vec![n, 13]), "{text}");
    }
    assert_eq!(amounts(&form, "12,125", "-13"), Err(Why::Amount), "three digits may be thousands too");
    assert!(amounts(&form, "9999999999999999.000", "-13").is_err());
}

/// The check of a card asks the form what is wrong with it.
#[test]
fn a_form_says_what_is_wrong_with_itself() {
    for (form, _) in [shop_orders(), shop_payout(), web_shop(), service(), trip(), content(), rent()] {
        assert_eq!(form.faults(), Vec::<String>::new(), "{}", form.source);
    }
    let says = |of: Source, change: fn(&mut Value), words: &str| {
        let mut value = serde_json::to_value(of.0).unwrap();
        change(&mut value);
        let faults = form(value).faults();
        assert!(faults.iter().any(|f| f.contains(words)), "{words}: {faults:?}");
    };
    says(shop_payout(), |v| v["columns"]["Ordered"] = json!("order"), "two columns say the order: Order, Ordered");
    says(content(), |v| v["columns"]["Paid on"] = json!("nothing"), "no column says the day");
    says(web_shop(), |v| v["columns"]["Type"] = json!("nothing"), "belong together");
    says(shop_payout(), |v| v["in_thousands"] = json!(["Order"]), "in_thousands names \"Order\"");
    says(shop_payout(), |v| v["in_thousands"] = json!(["Prize"]), "in_thousands names \"Prize\"");
    says(shop_orders(), |v| v["columns"]["Order ID"] = json!("nothing"), "needs the column of the order");
    says(shop_orders(), |v| v["columns"]["Channel"] = json!("nothing"), "the column of the place is \"Channel\"");
    says(shop_payout(), |v| v["columns"]["Ordered"] = json!("place"), "a column says it too");
    says(service(), |v| v["thousands"] = json!("'"), "the sign between thousands");
    says(content(), |v| {
        v["columns"]["Fee"] = json!("nothing");
        v["columns"]["PPh 23"] = json!("nothing");
    }, "no column is money");
}

/// How many pieces were sold is in the file or not known, and a variant is a thing of its own.
#[test]
fn pieces_and_variants_come_from_their_columns_and_are_never_one_by_itself() {
    let (form, _) = shop_orders();
    let mut value = serde_json::to_value(&form).unwrap();
    value["columns"]["Variation"] = json!("variant");
    value["columns"]["Quantity"] = json!("pieces");
    let with = self::form(value);
    assert_eq!(with.faults(), Vec::<String>::new());
    let rows = |variant: &str, quantity: &str| {
        let row = format!("5800-1 | Tokopedia | 2026-12-01 | Totebag | {variant} | {quantity} | Completed | 90000 | -5000");
        table("Orders", &format!("Order ID | Channel | Created | Product | Variation | Quantity | Status | Subtotal | Seller voucher\n {row}"))
    };
    let sale = |variant: &str, quantity: &str| {
        let made = made(&with, &rows(variant, quantity)).unwrap();
        // The voucher is not sold by the piece.
        assert_eq!(made.lines[1].pieces, None);
        (made.lines[0].thing.clone().unwrap(), made.lines[0].pieces)
    };
    assert_eq!(sale("Merah", "3"), ("Totebag, Merah".into(), Some(3)));
    assert_eq!(sale("-", "2.0"), ("Totebag".into(), Some(2)));
    assert_eq!(sale("", ""), ("Totebag".into(), None));
    for (quantity, why) in [("1.5", Why::Pieces), ("-1", Why::Pieces), ("two", Why::Pieces), ("?2", Why::Unsure), ("=A1", Why::NoResult)] {
        assert_eq!(made_fault(&with, &rows("", quantity)).why, why, "{quantity}");
    }
    // Without the column nobody knows, unless the card says that every row is one job or one seat.
    let (mut jobs, rows) = service();
    let pieces = |form: &Form| made(form, &rows).unwrap().lines.iter().map(|l| l.pieces).collect::<Vec<_>>();
    assert_eq!(pieces(&jobs), [None, None, None]);
    jobs.one_each = true;
    assert_eq!(pieces(&jobs), [None, Some(1), None], "a deposit and a cost are no pieces");
}
