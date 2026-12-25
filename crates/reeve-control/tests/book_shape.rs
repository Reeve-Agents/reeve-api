//! T-PL-755, the shape of the book: the frozen files of three kinds of business, what is refused
//! before anything is written, and what counts when several imports tell about the same rows.

use reeve_control::book::count::{counted, Import};
use reeve_control::book::line::{
    check, from_bytes, sums, to_bytes, Day, Fault, Head, Kind, Line, Once, Origin, Way, Why, FORMAT,
};
use reeve_control::schedule::{civil_from_days, days_from_civil, Date};
use reeve_verify::Lang;
use std::collections::BTreeMap;

const FROZEN: [(&str, &str); 3] = [
    ("orders", include_str!("../src/book/examples/orders.jsonl")),
    ("payout", include_str!("../src/book/examples/payout.jsonl")),
    ("trip", include_str!("../src/book/examples/trip.jsonl")),
];

fn day(n: i64) -> Day {
    let first = days_from_civil(Date {
        year: 2026,
        month: 12,
        day: 1,
    });
    Day::new(civil_from_days(first + n - 1)).unwrap()
}

fn line(kind: Kind, amount: u64, on: i64, order: &str) -> Line {
    Line {
        kind,
        amount,
        day: day(on),
        paid_out: None,
        order: (!order.is_empty()).then(|| order.into()),
        thing: None,
        place: "shopee".into(),
        origin: Origin::Cell("Income!H7".into()),
    }
}

fn head(once: Once, as_of: i64, lines: &[Line]) -> Head {
    Head {
        format: FORMAT,
        file: "ab".repeat(32),
        source: "shopee-file".into(),
        version: 1,
        once,
        as_of: day(as_of),
        lines: lines.len() as u32,
    }
}

/// The lines that count, as somebody who only sees figures knows them.
fn book(imports: &[(Head, Vec<Line>)]) -> BTreeMap<String, usize> {
    let all: Vec<Import> = imports
        .iter()
        .map(|(head, lines)| Import { head, lines })
        .collect();
    let mut out = BTreeMap::new();
    for c in counted(&all) {
        let l = c.line;
        assert_eq!(&imports[c.import].1[c.row as usize - 1], l);
        let words = format!("{:?} {:?} {} {}", l.kind, l.order, l.day, l.amount);
        *out.entry(words).or_default() += 1;
    }
    out
}

fn total(imports: &[(Head, Vec<Line>)]) -> i64 {
    let all: Vec<Import> = imports
        .iter()
        .map(|(head, lines)| Import { head, lines })
        .collect();
    let of = counted(&all);
    sums(of.iter().map(|c| c.line)).map_or(0, |s| s.money_in as i64 - s.money_out as i64)
}

#[test]
fn the_frozen_files_are_read_and_written_byte_for_byte() {
    for (name, text) in FROZEN {
        let (head, lines) = from_bytes(text.as_bytes()).unwrap_or_else(|| panic!("{name}"));
        assert_eq!(to_bytes(&head, &lines).unwrap(), text.as_bytes(), "{name}");
    }
    let of = |n: usize| sums(&from_bytes(FROZEN[n].1.as_bytes()).unwrap().1).unwrap();
    let days = |n: usize| (of(n).first.to_string(), of(n).last.to_string());
    assert_eq!((of(0).money_in, of(0).money_out), (245_000, 10_000));
    assert_eq!((of(1).money_in, of(1).money_out), (200_000, 40_251));
    assert_eq!((of(2).money_in, of(2).money_out), (1_000_000, 1_700_000));
    assert_eq!(days(2), ("2026-12-03".into(), "2026-12-20".into()));
}

#[test]
fn a_file_that_is_cut_changed_or_newer_is_not_read_in_part() {
    let whole = FROZEN[1].1.as_bytes();
    for end in 0..whole.len() {
        assert!(from_bytes(&whole[..end]).is_none(), "cut at {end}");
    }
    let text = FROZEN[1].1;
    for (from, to) in [
        ("\"format\":1", "\"format\":2"),
        ("\"lines\":6", "\"lines\":7"),
        ("\"kind\":\"ad\"", "\"kind\":\"gift\""),
        ("\"amount\":25000", "\"amount\":-25000"),
        ("\"amount\":25000", "\"amount\":25000.5"),
        ("\"day\":\"2026-12-01\"", "\"day\":\"2026-02-30\""),
        ("\"day\":\"2026-12-01\"", "\"day\":\"2026-12-1\""),
        ("\"place\":\"shopee\"", "\"place\":\"shopee\",\"buyer\":\"Sari\""),
        ("Income!H7", "Income"),
    ] {
        let other = text.replacen(from, to, 1);
        assert_ne!(other, text, "{from}");
        assert!(from_bytes(other.as_bytes()).is_none(), "{to}");
    }
}

#[test]
fn what_is_not_a_money_line_or_looks_like_a_buyer_refuses_the_whole_import() {
    let good = || line(Kind::Sale, 1_000, 1, "A1");
    let with = |change: fn(&mut Line)| {
        let mut l = good();
        change(&mut l);
        l
    };
    let cases: [(Line, Why); 14] = [
        (with(|l| l.amount = 100_000_000_001), Why::Amount),
        (with(|l| l.order = Some(String::new())), Why::Text),
        (with(|l| l.order = Some("Sari Contoh".into())), Why::Text),
        (with(|l| l.order = Some("sari@contoh.id".into())), Why::Text),
        (with(|l| l.order = Some("081234567890".into())), Why::Person),
        (with(|l| l.thing = Some(" kaos".into())), Why::Text),
        (with(|l| l.thing = Some("kaos\nmerah".into())), Why::Text),
        (with(|l| l.thing = Some("x".repeat(201))), Why::Text),
        (with(|l| l.thing = Some("Pulsa 50rb 0812-3456-7890".into())), Why::Person),
        (with(|l| l.thing = Some("kirim ke sari@contoh.id".into())), Why::Person),
        (with(|l| l.place = "Toko Sari".into()), Why::Text),
        (with(|l| l.origin = Origin::Cell("Income!H0".into())), Why::Origin),
        (
            with(|l| {
                l.origin = Origin::Rule {
                    name: "payout_check".into(),
                    cells: vec![],
                }
            }),
            Why::Origin,
        ),
        (with(|l| l.origin = Origin::Cell("0812 3456 7890!B2".into())), Why::Person),
    ];
    for (bad, why) in cases {
        let lines = vec![good(), bad.clone(), good()];
        let got = check(&head(Once::Rows, 1, &lines), &lines);
        let want = Fault {
            why,
            line: Some(2),
        };
        assert_eq!(got, Err(want), "{bad:?}");
        let (en, id) = (want.words(Lang::English), want.words(Lang::Indonesian));
        assert!(en != id && en.contains("othing was kept"), "{en}");
        assert!(!format!("{got:?}{en}{id}").contains("Sari"), "{got:?}");
    }
    // A bar code and a long order number are no person.
    let fine = vec![
        with(|l| l.thing = Some("Sabun cair 8991234567890".into())),
        with(|l| l.order = Some("580112233445566778".into())),
        with(|l| l.order = Some("INV/20261203/MPL/4300112233".into())),
        with(|l| l.origin = Origin::Cell("Nov!Des!XFD1048576".into())),
        with(|l| l.origin = Origin::Cell("B7".into())),
        with(|l| l.amount = 0),
    ];
    assert_eq!(check(&head(Once::Rows, 1, &fine), &fine), Ok(()));
    let none = check(&head(Once::Rows, 1, &[]), &[]);
    assert_eq!(none.unwrap_err().why, Why::Nothing);
}

#[test]
fn every_kind_has_one_direction() {
    let ins: Vec<Kind> = Kind::ALL
        .into_iter()
        .filter(|k| k.way() == Way::In)
        .collect();
    let want = [Kind::Sale, Kind::Deposit, Kind::OtherIn, Kind::DifferenceMore];
    assert_eq!(ins, want);
}

#[test]
fn the_same_rows_again_and_an_overlapping_period_add_nothing() {
    let fee = |on| line(Kind::PlatformFee, 1_250, on, "A1");
    // Two equal fees on one day are two rows.
    let first = vec![line(Kind::Sale, 200_000, 1, "A1"), fee(1), fee(1)];
    let longer = [first.clone(), vec![line(Kind::Sale, 90_000, 4, "A2"), fee(4)]].concat();
    let import = |lines: &Vec<Line>, as_of| (head(Once::Rows, as_of, lines), lines.clone());
    let alone = book(&[import(&longer, 5)]);
    let both = [import(&first, 2), import(&longer, 5)];
    assert_eq!(book(&both), alone);
    assert_eq!(total(&both), 200_000 - 2_500 + 90_000 - 1_250);
    // Also when the longer one was read first, and when each is read twice.
    assert_eq!(book(&[import(&longer, 5), import(&first, 2)]), alone);
    let twice = [&first, &longer, &first, &longer].map(|l| import(l, 5));
    assert_eq!(book(&twice), alone);
    // The first of two equal rows is the one that is shown, unless a later file knows the payout.
    let one = vec![line(Kind::Sale, 200_000, 1, "A1")];
    let mut paid = one.clone();
    paid[0].paid_out = Some(day(6));
    let seen = |all: &[(Head, Vec<Line>)]| {
        let all: Vec<Import> = all.iter().map(|(head, lines)| Import { head, lines }).collect();
        let c = counted(&all);
        assert_eq!(c.len(), 1);
        (c[0].import, c[0].line.paid_out)
    };
    assert_eq!(seen(&[import(&one, 2), import(&one, 9)]), (0, None));
    assert_eq!(seen(&[import(&one, 2), import(&paid, 9)]), (1, Some(day(6))));
    // Another source or another place is another row.
    let mut other = import(&one, 2);
    other.0.source = "bank-statement".into();
    assert_eq!(total(&[import(&one, 2), other]), 400_000);
}

#[test]
fn of_an_order_the_newest_file_is_right_whatever_was_read_last() {
    let sale = |n, order| line(Kind::Sale, n, 1, order);
    let old = vec![sale(100_000, "A1"), sale(50_000, "A2"), sale(70_000, "A3")];
    // Later A1 got cheaper and a voucher, and A2 was called off. A3 is outside the new period.
    let new = vec![
        sale(95_000, "A1"),
        line(Kind::Voucher, 5_000, 1, "A1"),
        sale(0, "A2"),
    ];
    let import = |lines: &Vec<Line>, as_of| (head(Once::Orders, as_of, lines), lines.clone());
    let right = 95_000 - 5_000 + 70_000;
    assert_eq!(total(&[import(&old, 2), import(&new, 5)]), right);
    assert_eq!(total(&[import(&new, 5), import(&old, 2)]), right);
    // Of two files of one day the one that was read later is right.
    assert_eq!(total(&[import(&new, 2), import(&old, 2)]), 220_000);
    // Taken out again, the older one says what it said.
    assert_eq!(total(&[import(&old, 2)]), 220_000);
}

/// Random files over the same few days and orders, in every order and with any of them taken out.
#[test]
fn an_import_taken_out_leaves_the_book_as_if_it_had_never_been_read() {
    let mut x = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = |n: u64| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x % n
    };
    let mut overlaps = 0;
    for _ in 0..300 {
        // What really happened: some rows are equal.
        let truth: Vec<Line> = (0..30)
            .map(|_| {
                let kind = Kind::ALL[next(13) as usize];
                line(kind, 1_000 * next(3), 1 + next(6) as i64, ["A1", "A2", ""][next(3) as usize])
            })
            .collect();
        // Files of whole days, as a place gives them.
        let files: Vec<(Head, Vec<Line>)> = (0..4)
            .map(|_| {
                let from = 1 + next(5) as i64;
                let to = from + next(4) as i64;
                let inside = |l: &&Line| (day(from)..=day(to)).contains(&l.day);
                let lines: Vec<Line> = truth.iter().filter(inside).cloned().collect();
                (head(Once::Rows, to, &lines), lines)
            })
            .collect();
        // The book is every row of a day that some file covers, once.
        let covered = |l: &&Line| files.iter().any(|(_, f)| f.contains(l));
        let rows: Vec<Line> = truth.iter().filter(covered).cloned().collect();
        let once = book(&[(head(Once::Rows, 9, &rows), rows.clone())]);
        assert_eq!(book(&files), once);
        overlaps += usize::from(files.iter().map(|f| f.1.len()).sum::<usize>() > rows.len());
        // Read one more, take it out: the book before, whichever it was.
        for n in 0..files.len() {
            let mut without = files.clone();
            let taken = without.remove(n);
            let before = book(&without);
            let mut with = without.clone();
            with.push(taken);
            assert_eq!(book(&with), once);
            with.pop();
            assert_eq!(book(&with), before);
        }
    }
    assert!(overlaps > 200, "{overlaps}");
}
