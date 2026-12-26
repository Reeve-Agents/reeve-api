//! BR-034, the sum of orders: a statement that names no order, beside the order file of the same place.
//! The first case is the one that Worker 6 found: Rp500.000 was sold and the book said it twice. All
//! numbers are invented.

use reeve_connectors::cards::Card;
use reeve_connectors::forms::sheet::open;
use reeve_control::book::ads::{AdBook, Month};
use reeve_control::book::costs::Things;
use reeve_control::book::count::Import;
use reeve_control::book::earned::{earned, sum, Earned, Mark, Missing, Open, Part};
use reeve_control::book::line::{check, Day, Head, Kind, Line, Once, Origin, Way, FORMAT};
use reeve_control::book::once::{
    book, book_with, payouts, seen_in_the_bank, Answers, Ask, Book, NoOrders, Same, Seen, Taken,
};
use reeve_control::book::payout::comes_to;
use reeve_control::book::shop_file::Reader;
use reeve_control::schedule::{civil_from_days, days_from_civil};
use std::collections::BTreeMap;

const SHOP: &str = "tiktok-shop";

fn day(d: &str) -> Day {
    Day::try_from(d.to_string()).unwrap()
}

fn later(d: &str, n: i64) -> String {
    civil_from_days(days_from_civil(day(d).date()) + n).to_string()
}

fn line(kind: Kind, amount: u64, on: &str) -> Line {
    Line {
        kind,
        amount,
        day: day(on),
        paid_out: None,
        order: None,
        sum: None,
        thing: None,
        name: None,
        pieces: None,
        place: SHOP.into(),
        origin: Origin::Cell("A!B2".into()),
    }
}

type File = (Head, Vec<Line>);

fn file(source: &str, once: Once, lines: Vec<Line>) -> File {
    let head = Head {
        format: FORMAT,
        file: "ab".repeat(32),
        source: source.into(),
        version: 1,
        once,
        bank: source == "bank",
        as_of: lines.iter().map(|l| l.day).max().unwrap(),
        lines: lines.len() as u32,
    };
    (head, lines)
}

/// An order file: (number, day, rupiah).
fn orders(all: &[(&str, &str, u64)]) -> File {
    let one = |(id, on, n): &(&str, &str, u64)| Line {
        order: Some(id.to_string()),
        thing: Some("Totebag".into()),
        pieces: Some(1),
        ..line(Kind::Sale, *n, on)
    };
    file("tiktok-order-file", Once::Orders, all.iter().map(one).collect())
}

/// One order of Rp10.000 on each of these days.
fn each_day(from: &str, days: i64) -> Vec<(String, String, u64)> {
    (0..days).map(|n| (format!("d{from}{n}"), later(from, n), 10_000)).collect()
}

fn days_file(all: &[(String, String, u64)]) -> File {
    let all: Vec<(&str, &str, u64)> = all.iter().map(|(a, b, n)| (&**a, &**b, *n)).collect();
    orders(&all)
}

/// A statement: its number, its day, and the money in it.
fn statement(all: &[(&str, &str, &[(Kind, u64)])]) -> File {
    let mut lines = Vec::new();
    for (id, on, money) in all {
        for (kind, n) in *money {
            let mut l = line(*kind, *n, on);
            (l.sum, l.paid_out) = (Some(id.to_string()), Some(day(on)));
            l.name = matches!(kind, Kind::OtherIn | Kind::OtherOut).then(|| "Adjustment".into());
            lines.push(l);
        }
    }
    file("tiktok-payout-file", Once::Rows, lines)
}

fn sheet(all: &[(&str, u64)]) -> File {
    let one = |(on, n): &(&str, u64)| Line {
        thing: Some("Totebag".into()),
        ..line(Kind::Sale, *n, on)
    };
    file("plain-sheet", Once::Rows, all.iter().map(one).collect())
}

fn read<'a>(files: &'a [&File], answers: &Answers) -> Book<'a> {
    let all: Vec<Import> = files.iter().map(|(head, lines)| Import { head, lines }).collect();
    book_with(&all, answers)
}

fn money(files: &[&File]) -> i64 {
    comes_to(read(files, &Answers::default()).counts.iter().map(|c| c.line))
}

fn months<'a>(book: &Book<'a>) -> BTreeMap<Month, Vec<Earned<'a>>> {
    earned(book, &Things::default(), &AdBook::default())
}

fn month(of: &[Earned]) -> (i64, Mark, Vec<Missing>, Vec<Open>) {
    let mut missing: Vec<Missing> = of.iter().flat_map(|e| e.missing.iter().copied()).collect();
    let mut open: Vec<Open> = of.iter().flat_map(|e| e.open.iter().copied()).collect();
    (missing.sort_unstable(), missing.dedup(), open.sort_unstable(), open.dedup());
    // The cost is not what these cases are about.
    missing.retain(|m| *m != Missing::Cost);
    let parts: i64 = sum(of).parts.values().sum();
    let mark = match (missing.is_empty(), open.is_empty()) {
        (false, _) => Mark::Unknown,
        (_, false) => Mark::Provisional,
        _ => Mark::Sure,
    };
    (parts, mark, missing, open)
}

const DEC: Month = Month { year: 2026, month: 12 };
const NOV: Month = Month { year: 2026, month: 11 };

fn st1() -> File {
    statement(&[("ST1", "2026-12-03", &[(Kind::Sale, 500_000), (Kind::PlatformFee, 25_000)])])
}

#[test]
fn br_034_a_sale_in_the_order_file_and_in_a_statement_counts_once() {
    let (o, s) = (orders(&[("580000001", "2026-12-01", 500_000)]), st1());
    for files in [vec![&o, &s], vec![&s, &o], vec![&s, &o, &s, &o]] {
        assert_eq!(money(&files), 475_000);
        let book = read(&files, &Answers::default());
        // The order says what was sold; the revenue of the sum stands beside, and is not lost.
        assert_eq!(book.beside.iter().map(|c| c.line.amount).collect::<Vec<_>>(), [500_000]);
        assert!(book.beside[0].line.sum.is_some());
    }
    // One taken out again: the book as if it had never been read.
    assert_eq!((money(&[&s]), money(&[&o])), (475_000, 500_000));
}

/// The same case from the two real cards on, as a file is read.
#[test]
fn br_034_the_cards_of_tiktok_shop_give_the_same() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../reeve-connectors/cards");
    let reader = |id: &str| {
        let text = std::fs::read_to_string(format!("{folder}/{id}.json")).unwrap();
        let card: Card = serde_json::from_str(&text).unwrap();
        let thing = card.read[0].thing.clone();
        Reader::from_card(&card, &thing).unwrap()
    };
    let take = |id: &str, text: String| {
        let book = open(text.as_bytes(), "file.csv").unwrap();
        let r = reader(id);
        let lines = r.read(&book, Some(true)).unwrap_or_else(|why| panic!("{why:?}")).lines;
        let head = r.form.head(&"ab".repeat(32), day("2026-12-03"), lines.len());
        check(&head, &lines).unwrap();
        (head, lines)
    };
    let s = take("tiktok-payout-file", "Statement Date,Statement ID,Settlement Amount,Revenue,Fees,Adjustment,Status,Payout ID\n2026-12-03,ST1,475000,500000,-25000,0,Paid,PAY-1\n".into());
    assert!(s.1.iter().all(|l| l.order.is_none() && l.sum.as_deref() == Some("ST1")));
    let columns = &reader("tiktok-order-file").form.columns;
    let heads: Vec<&str> = columns.keys().map(String::as_str).collect();
    let cells = heads.iter().map(|h| match *h {
        "Order ID" => "580000001",
        "Order Status" => "Completed",
        "Product Name" => "Totebag",
        "Created Time" => "2026-12-01",
        "SKU Subtotal Before Discount" => "500000",
        _ => "",
    });
    let text = format!("{}\n{}\n", heads.join(","), cells.collect::<Vec<_>>().join(","));
    let o = take("tiktok-order-file", text);
    assert_eq!((money(&[&o, &s]), money(&[&s, &o])), (475_000, 475_000));
    // A statement without its number could be counted twice: the file is refused.
    let none = open(b"Statement Date,Statement ID,Settlement Amount,Revenue,Fees,Adjustment,Status,Payout ID\n2026-12-03,,475000,500000,-25000,0,Paid,PAY-1\n", "file.csv").unwrap();
    assert!(reader("tiktok-payout-file").read(&none, None).is_err());
}

#[test]
fn br_034_the_bank_confirms_the_whole_payout_also_what_stands_beside() {
    let (o, s) = (orders(&[("580000001", "2026-12-01", 500_000)]), st1());
    let bank = |n| file("bank", Once::Rows, vec![line(Kind::OtherIn, n, "2026-12-04")]);
    let b = bank(475_000);
    let files = [&o, &s, &b];
    let book = read(&files, &Answers::default());
    let known = payouts(&book);
    assert_eq!((known.len(), known[0].amount, known[0].way), (1, 475_000, Way::In));
    let lines: Vec<&Line> = book.bank.iter().map(|c| c.line).collect();
    assert_eq!(seen_in_the_bank(&lines, &known), [Seen::Is(0)]);
    // Two sums on one day are two payouts, and each is counted once.
    let two = statement(&[
        ("ST1", "2026-12-03", &[(Kind::Sale, 500_000), (Kind::PlatformFee, 25_000)]),
        ("ST2", "2026-12-03", &[(Kind::Sale, 500_000), (Kind::PlatformFee, 25_000)]),
    ]);
    let o = orders(&[("a1", "2026-12-01", 500_000), ("a2", "2026-12-02", 500_000)]);
    let files = [&two, &o, &two];
    assert_eq!(money(&files), 950_000);
    let book = read(&files, &Answers::default());
    let amounts: Vec<u64> = payouts(&book).iter().map(|k| k.amount).collect();
    assert_eq!(amounts, [475_000, 475_000]);
}

#[test]
fn br_034_only_the_file_of_december_gives_a_provisional_december() {
    // The example of the rule: orders of 1 to 31 December, sums on the 3rd and the 20th.
    let o = days_file(&each_day("2026-12-01", 31));
    let s = statement(&[
        ("ST1", "2026-12-03", &[(Kind::Sale, 90_000), (Kind::PlatformFee, 5_000)]),
        ("ST2", "2026-12-20", &[(Kind::Sale, 170_000), (Kind::PlatformFee, 8_000)]),
    ]);
    let files = [&o, &s];
    let book = read(&files, &Answers::default());
    let all = months(&book);
    let (left, mark, missing, open) = month(&all[&DEC]);
    assert_eq!((left, mark, missing), (310_000 - 13_000, Mark::Provisional, vec![]));
    assert_eq!(open, [Open::NotPaid, Open::Before]);
    assert!(!all.contains_key(&NOV), "nothing is made up for November");
    // One question for all the days that are missing before it.
    assert_eq!(book.asks, [Ask::Orders { place: SHOP, days: vec![(day("2026-10-04"), day("2026-11-30"))] }]);
    // "There were no orders then": nothing is open any more but the payout of each order.
    let no_orders = vec![NoOrders { place: SHOP.into(), from: day("2026-10-04"), to: day("2026-11-30") }];
    let book = read(&files, &Answers { no_orders, ..Answers::default() });
    assert_eq!((book.asks.len(), month(&months(&book)[&DEC]).3), (0, vec![Open::NotPaid]));
}

#[test]
fn br_034_fees_without_their_orders_are_no_loss() {
    // Orders of November only, and a sum on 20 December.
    let o = days_file(&each_day("2026-11-01", 30));
    let s = statement(&[("ST2", "2026-12-20", &[(Kind::Sale, 170_000), (Kind::PlatformFee, 8_000)])]);
    let files = [&o, &s];
    let book = read(&files, &Answers::default());
    let all = months(&book);
    assert_eq!(all[&DEC].iter().map(|e| e.sum().left).collect::<Vec<_>>(), [None]);
    assert_eq!(month(&all[&DEC]).2, [Missing::Orders]);
    assert_eq!(month(&all[&NOV]).0, 300_000);
    assert_eq!(money(&files), 300_000 - 8_000);
    // The month at the edge: sold on 28 November, paid on 3 December.
    let o = orders(&[("580000001", "2026-11-28", 500_000)]);
    let s = st1();
    let files = [&o, &s];
    let book = read(&files, &Answers::default());
    let all = months(&book);
    let (nov, dec) = (month(&all[&NOV]), month(&all[&DEC]));
    assert_eq!((nov.0, dec.0, nov.0 + dec.0), (500_000, -25_000, 475_000));
    assert!(all[&DEC].iter().all(|e| e.sum().left.is_none()), "fees alone are no figure");
}

#[test]
fn br_034_a_week_without_an_order_is_a_note_and_more_is_a_question() {
    let s = statement(&[("ST2", "2026-12-28", &[(Kind::Sale, 170_000), (Kind::PlatformFee, 8_000)])]);
    let no_orders = vec![NoOrders { place: SHOP.into(), from: day("2026-10-01"), to: day("2026-11-30") }];
    let known = Answers { no_orders, ..Answers::default() };
    for (gap, asks, mark) in [(0, 0, Mark::Provisional), (7, 0, Mark::Provisional), (8, 1, Mark::Unknown)] {
        let first = days_file(&each_day("2026-12-01", 10));
        let next = later("2026-12-11", gap);
        let second = days_file(&each_day(&next, 18 - gap));
        let files = [&first, &second, &s];
        let book = read(&files, &known);
        let (_, is, missing, open) = month(&months(&book)[&DEC]);
        assert_eq!((book.asks.len(), is), (asks, mark), "{gap}");
        assert_eq!(open.contains(&Open::Gap), gap > 0, "{gap}: a note names it");
        assert_eq!(missing.contains(&Missing::Orders), gap > 7, "{gap}");
        if gap > 0 {
            let of = &book.cover[book.cover.len() - 1];
            let days = if gap > 7 { &of.missing } else { &of.gaps };
            assert_eq!(days, &[(day("2026-12-11"), day(&later("2026-12-10", gap)))]);
        }
    }
}

#[test]
fn br_034_a_statement_alone_counts_as_sales_without_details_until_the_orders_come() {
    let s = st1();
    let files = [&s];
    let book = read(&files, &Answers::default());
    let all = months(&book);
    let (left, mark, missing, open) = month(&all[&DEC]);
    assert_eq!((left, mark, missing, open), (475_000, Mark::Provisional, vec![], vec![Open::NoDetails]));
    assert!(book.asks.is_empty());
    // Orders that are older than sixty days are not in it.
    let old = orders(&[("a1", &later("2026-12-03", -61), 70_000)]);
    assert_eq!(money(&[&old, &s]), 545_000);
    let edge = orders(&[("a1", &later("2026-12-03", -60), 70_000)]);
    assert_eq!(money(&[&edge, &s]), 70_000 - 25_000);
    // One after the sum cannot be in it either.
    let next = orders(&[("a1", "2026-12-04", 70_000)]);
    assert_eq!(money(&[&next, &s]), 545_000);
}

#[test]
fn br_034_what_a_sum_took_away_may_be_a_refund_that_is_there_already() {
    let mut o = orders(&[("a1", "2026-12-01", 500_000), ("a2", "2026-12-02", 100_000)]);
    let mut back = line(Kind::Refund, 100_000, "2026-12-02");
    back.order = Some("a2".into());
    o.1.push(back);
    let s = statement(&[(
        "ST1",
        "2026-12-03",
        &[(Kind::Sale, 600_000), (Kind::Refund, 1_000), (Kind::PlatformFee, 25_000), (Kind::OtherOut, 100_000), (Kind::OtherIn, 2_000)],
    )]);
    let files = [&o, &s];
    let taken = |in_orders| Answers {
        refunds: vec![Taken { place: SHOP.into(), sum: "ST1".into(), amount: 100_000, in_orders }],
        ..Answers::default()
    };
    for (answers, left, asks) in [
        (Answers::default(), 377_000, 1),
        (taken(true), 477_000, 0),
        (taken(false), 377_000, 0),
    ] {
        let book = read(&files, &answers);
        let refund = book.asks.iter().filter(|a| matches!(a, Ask::Refund { sum: "ST1", .. })).count();
        assert_eq!(refund, asks);
        let all = months(&book);
        let (is, _, _, open) = month(&all[&DEC]);
        assert_eq!((is, open.contains(&Open::Adjustment)), (left, asks == 1));
        // What the sum gave under its own name counts, and nobody is asked.
        assert_eq!(sum(&all[&DEC]).parts[&Part::Other], if left == 477_000 { 2_000 } else { -98_000 });
        // The payout as the bank shows it does not change with an answer.
        assert_eq!(payouts(&book)[0].amount, 476_000);
    }
}

#[test]
fn br_034_a_source_without_order_numbers_is_never_added_by_itself() {
    let (s, own) = (st1(), sheet(&[("2026-12-01", 300_000), ("2026-12-02", 200_000)]));
    let same = |same| Answers {
        same: vec![Same { place: SHOP.into(), sources: ["tiktok-payout-file".into(), "plain-sheet".into()], same }],
        ..Answers::default()
    };
    let left = |files: &[&File], a: &Answers| comes_to(read(files, a).counts.iter().map(|c| c.line));
    let nothing = Answers::default();
    // The one that was read later is held, and the owner is asked once.
    for (files, held) in [([&s, &own], 475_000), ([&own, &s], 500_000)] {
        let book = read(&files, &nothing);
        assert_eq!(left(&files, &nothing), held);
        assert_eq!(book.asks.len(), 1);
        assert!(matches!(&book.asks[0], Ask::SameMoney { place: SHOP, later, .. } if *later == files[1].0.source));
        let (_, mark, _, open) = month(&months(&book)[&DEC]);
        assert_eq!((mark, open.contains(&Open::SameMoney)), (Mark::Provisional, true));
        // The same money: what knows the fees counts. Other money: both do.
        assert_eq!((left(&files, &same(true)), left(&files, &same(false))), (475_000, 975_000));
        assert!(read(&files, &same(true)).asks.is_empty());
        // The bank confirms the payout, also while it is held.
        assert!(payouts(&book).iter().any(|k| k.amount == 475_000));
    }
    // Beside an order file too, and far away in time it is other money.
    let o = orders(&[("a1", "2026-12-01", 500_000)]);
    assert_eq!(money(&[&o, &own]), 500_000);
    let spring = sheet(&[("2026-05-01", 300_000)]);
    assert_eq!(money(&[&o, &spring]), 800_000);
    // A sheet of what was paid for things sells nothing: it is no second source of the sales.
    let costs = file("plain-sheet", Once::Rows, vec![line(Kind::Cost, 40_000, "2026-12-01")]);
    assert_eq!(money(&[&o, &costs]), 460_000);
    // A month that only the held file tells about has no figure.
    let long = sheet(&[("2026-12-01", 300_000), ("2026-11-02", 200_000)]);
    let files = [&o, &long];
    let book = read(&files, &nothing);
    assert_eq!(month(&months(&book)[&NOV]).2, [Missing::SameMoney]);
}

#[test]
fn br_034_a_held_payout_does_not_push_its_orders_out_of_the_sums() {
    // The sheet was read first, so the payout with order numbers is held; its order is in no other sum.
    let mut p = line(Kind::Sale, 500_000, "2026-12-01");
    (p.order, p.paid_out) = (Some("a1".into()), Some(day("2026-12-03")));
    let paid = file("numbered-payout", Once::Rows, vec![p]);
    let (own, o) = (sheet(&[("2026-05-01", 1)]), orders(&[("a1", "2026-12-01", 500_000)]));
    let near = sheet(&[("2026-12-01", 7)]);
    assert_eq!(money(&[&own, &paid, &o]), 500_001);
    let files = [&near, &paid, &o];
    let book = read(&files, &Answers::default());
    assert_eq!(comes_to(book.counts.iter().map(|c| c.line)), 7);
    assert_eq!((book.beside.len(), book.aside.len()), (0, 2));
}

#[test]
fn br_034_two_payout_files_of_one_place_are_never_added_by_themselves() {
    // The same payout as a statement and as a file with a row for each order, and the order file.
    let (o, s) = (orders(&[("a1", "2026-12-01", 500_000)]), st1());
    let mut rows = vec![line(Kind::Sale, 500_000, "2026-12-01"), line(Kind::PlatformFee, 25_000, "2026-12-01")];
    for l in &mut rows {
        (l.order, l.paid_out) = (Some("a1".into()), Some(day("2026-12-03")));
    }
    let p = file("numbered-payout", Once::Rows, rows);
    for files in [[&o, &s, &p], [&o, &p, &s], [&s, &p, &o], [&p, &o, &s]] {
        let book = read(&files, &Answers::default());
        // The fee counts once, and the order of a payout that is held is in the sums all the same.
        assert_eq!(comes_to(book.counts.iter().map(|c| c.line)), 475_000);
        assert_eq!(book.asks.iter().filter(|a| matches!(a, Ask::SameMoney { .. })).count(), 1);
        assert_eq!(payouts(&book).iter().filter(|k| k.amount == 475_000).count(), 1 + usize::from(payouts(&book).len() > 1));
    }
    // Another statement of another card is the same case.
    let mut again = st1();
    again.0.source = "statement-in-another-language".into();
    assert_eq!(money(&[&s, &again]), 475_000);
}

/// Invented shops: whatever is read, in whatever order, nothing is lost, and no sale of an order file
/// is in a sum together with the revenue of a statement that can hold it.
#[test]
fn br_034_no_shop_is_ever_counted_twice() {
    let mut seed = 34_u64;
    let mut next = |most: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % most
    };
    for _ in 0..200 {
        // The truth: orders, each paid out some days later in the sum of that day.
        let mut all: Vec<(String, String, u64)> = Vec::new();
        let mut sums: BTreeMap<String, u64> = BTreeMap::new();
        for n in 0..next(30) + 1 {
            let on = later("2026-10-01", next(80) as i64);
            let amount = 1_000 * (1 + next(400));
            *sums.entry(later(&on, 2 + next(20) as i64)).or_default() += amount;
            all.push((format!("o{n}"), on, amount));
        }
        let truth: u64 = all.iter().map(|o| o.2).sum();
        let fees: u64 = 100 * sums.len() as u64;
        let mut lines = Vec::new();
        for (on, n) in &sums {
            let s = statement(&[(&format!("ST{on}"), on, &[(Kind::Sale, *n), (Kind::PlatformFee, 100)])]);
            lines.extend(s.1);
        }
        let s = file("tiktok-payout-file", Once::Rows, lines);
        // Every order is in a file: the truth. Some are missing: less, never more.
        let half: Vec<_> = all.iter().filter(|_| next(2) == 0).cloned().collect();
        let whole = days_file(&all);
        for files in [[&whole, &s], [&s, &whole]] {
            assert_eq!(money(&files), (truth - fees) as i64);
        }
        if !half.is_empty() {
            let part = days_file(&half);
            assert!(money(&[&part, &s]) <= (truth - fees) as i64);
            let files = [&part, &s, &whole];
            let book = read(&files, &Answers::default());
            let placed = book.counts.len() + book.beside.len() + book.aside.len();
            assert_eq!(placed, all.len() + s.1.len(), "every line is somewhere");
            assert_eq!(comes_to(book.counts.iter().map(|c| c.line)), (truth - fees) as i64);
        }
    }
    let _ = book(&[]);
}
