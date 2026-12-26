//! T-DP-756: what a thing costs, since when, and what is asked. All names and sums are invented.

use reeve_control::book::costs::{sold, to_ask, Cost, No, Says, Things, AGAIN_SECS, QUESTIONS};
use reeve_control::book::count::Import;
use reeve_control::book::line::{Day, Head, Kind, Line, Once, Origin, FORMAT};
use reeve_control::book::once::{book, Book};
use reeve_control::book::shares::{sales, shares, split, Called};
use reeve_control::schedule::{civil_from_days, days_from_civil, Date};
use std::collections::BTreeMap;

const NOW: u64 = 1_800_000_000;

/// The n-th day from 1 December 2026.
fn day(n: i64) -> Day {
    let first = Date {
        year: 2026,
        month: 12,
        day: 1,
    };
    Day::new(civil_from_days(days_from_civil(first) + n - 1)).unwrap()
}

fn line(kind: Kind, amount: u64, on: i64, order: &str, thing: &str) -> Line {
    Line {
        kind,
        amount,
        day: day(on),
        paid_out: None,
        order: (!order.is_empty()).then(|| order.into()),
        sum: None,
        thing: (!thing.is_empty()).then(|| thing.into()),
        name: None,
        pieces: None,
        place: "shopee".into(),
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
        bank: false,
        as_of: day(28),
        lines: lines.len() as u32,
    };
    (head, lines)
}

fn read(files: &[File]) -> Book<'_> {
    let all: Vec<Import> = files.iter().map(|(head, lines)| Import { head, lines }).collect();
    book(&all)
}

fn at(name: &str) -> Called<'_> {
    Called {
        place: "shopee",
        name,
    }
}

fn rupiah(from: i64, n: u64) -> Cost {
    Cost {
        from: day(from),
        says: Says::Rupiah(n),
    }
}

#[test]
fn a_new_cost_on_the_tenth_leaves_the_sales_of_the_ninth() {
    let mut things = Things::default();
    things.say(at("Mug"), rupiah(1, 9_000), NOW).unwrap();
    things.say(at("Mug"), rupiah(10, 11_000), NOW).unwrap();
    let mug = things.named(at("Mug")).unwrap();
    for (on, cost) in [(1, 9_000), (9, 9_000), (10, 11_000), (400, 11_000)] {
        assert_eq!(mug.cost_on(day(on)), Some(Says::Rupiah(cost)), "day {on}");
    }
    // One that is said later for an earlier day goes in between, and one said again is corrected.
    things.say(at("Mug"), rupiah(5, 9_500), NOW).unwrap();
    things.say(at("Mug"), rupiah(10, 12_000), NOW).unwrap();
    let mug = things.named(at("Mug")).unwrap();
    let costs: Vec<_> = [4, 5, 9, 10].map(|on| mug.cost_on(day(on)).unwrap()).into();
    assert_eq!(costs, [9_000, 9_500, 9_500, 12_000].map(Says::Rupiah));
    let id = mug.id.clone();
    things.take_back(&id, day(5)).unwrap();
    assert_eq!(things.take_back(&id, day(5)), Err(No::NotHere));
    assert_eq!(things.named(at("Mug")).unwrap().cost_on(day(9)), Some(Says::Rupiah(9_000)));
}

#[test]
fn unknown_is_never_nothing() {
    let mut things = Things::default();
    assert!(things.named(at("Mug")).is_none());
    things.say(at("Mug"), rupiah(10, 0), NOW).unwrap();
    let mug = things.named(at("Mug")).unwrap();
    // Before the first day nobody said anything. Rp0 is something the owner said.
    assert_eq!(mug.cost_on(day(9)), None);
    assert_eq!(mug.cost_on(day(10)), Some(Says::Rupiah(0)));
    things.say_unknown(at("Totebag"), NOW);
    assert_eq!(things.named(at("Totebag")).unwrap().cost_on(day(10)), None);
    // A service has none of its own, which is another word than Rp0 and than not known.
    let none = Cost { from: day(1), says: Says::NoCostOfItsOwn };
    things.say(at("Foto nikah"), none, NOW).unwrap();
    assert_eq!(things.named(at("Foto nikah")).unwrap().cost_on(day(3)), Some(Says::NoCostOfItsOwn));
    // "I do not know" does not wipe out what was said.
    things.say_unknown(at("Mug"), NOW);
    assert_eq!(things.named(at("Mug")).unwrap().cost_on(day(10)), Some(Says::Rupiah(0)));
    assert_eq!(things.say(at("Mug"), rupiah(1, 100_000_000_001), NOW), Err(No::TooLarge));
}

#[test]
fn two_names_are_one_thing_only_when_the_owner_says_so() {
    let other = Called {
        place: "tokopedia",
        name: "Mug",
    };
    let mut sales = vec![line(Kind::Sale, 50_000, 2, "A1", "Mug"), line(Kind::Sale, 30_000, 2, "B1", "Mug")];
    sales[1].place = "tokopedia".into();
    let files = [file("orders", Once::Orders, sales)];
    let book = read(&files);
    let mut things = Things::default();
    // The same word in two places is two things.
    assert_eq!(sold(&book, &things).len(), 2);
    things.say(at("Mug"), rupiah(1, 9_000), NOW).unwrap();
    things.say(other, rupiah(1, 8_000), NOW).unwrap();
    let before = things.clone();
    things.join(other, at("Mug"), NOW).unwrap();
    let all = sold(&book, &things);
    assert_eq!((all.len(), all[0].lately, all[0].names.len()), (1, 80_000, 2));
    // The cost of the one it was joined to holds for both.
    assert_eq!(things.named(other).unwrap().cost_on(day(2)), Some(Says::Rupiah(9_000)));
    assert_eq!(things.join(other, at("Mug"), NOW), Err(No::Same));
    // Apart again, each has what it had.
    let id = things.named(other).unwrap().id.clone();
    things.apart(&id, other, NOW).unwrap();
    assert_eq!(things, before);
    assert_eq!(things.apart(&id, at("Mug"), NOW), Err(No::OnlyName));
    // The first name can go too: the thing is called by the next one, with its costs.
    things.join(other, at("Mug"), NOW).unwrap();
    let id = things.named(other).unwrap().id.clone();
    things.apart(&id, at("Mug"), NOW).unwrap();
    assert_eq!(things.named(other).unwrap().cost_on(day(2)), Some(Says::Rupiah(9_000)));
    // Joined to one without a cost, the cost comes along.
    let mut things = Things::default();
    things.say(other, rupiah(1, 8_000), NOW).unwrap();
    things.join(other, at("Mug"), NOW).unwrap();
    assert_eq!(things.named(at("Mug")).unwrap().cost_on(day(2)), Some(Says::Rupiah(8_000)));
    let id = things.named(other).unwrap().id.clone();
    things.apart(&id, other, NOW).unwrap();
    assert_eq!(things.named(other).unwrap().cost_on(day(2)), Some(Says::Rupiah(8_000)));
}

#[test]
fn what_sells_most_is_asked_first_and_at_most_ten_for_a_file() {
    // Twelve things; the 12th sold most long ago; the 11th sold most and nearly all came back.
    let mut lines: Vec<Line> = (1..=10)
        .map(|n| line(Kind::Sale, 10_000 * n, 40, &format!("O{n}"), &format!("Thing {n:02}")))
        .collect();
    lines.push(line(Kind::Sale, 900_000, 40, "O11", "Thing 11"));
    lines.push(line(Kind::Refund, 895_000, 41, "O11", "Thing 11"));
    lines.push(line(Kind::Sale, 5_000_000, 10, "O12", "Thing 12"));
    lines.push(line(Kind::Sale, 1, 11, "O13", "Thing 13"));
    let files = [file("orders", Once::Orders, lines)];
    let book = read(&files);
    let mut things = Things::default();
    let names = |things: &Things, now: u64| -> Vec<String> {
        let all = sold(&book, things);
        let asked = to_ask(&all, things, NOW, now);
        asked.iter().map(|s| s.names[0].name.to_string()).collect()
    };
    let first = names(&things, NOW);
    assert_eq!(first.len(), QUESTIONS);
    // 30 days up to the last sale, on day 40: day 11 is in, day 10 is not.
    assert_eq!((first[0].as_str(), first[9].as_str()), ("Thing 10", "Thing 01"));
    // An answer takes one of the ten, also "I do not know": the eleventh does not move up.
    things.say(at("Thing 10"), rupiah(1, 500), NOW + 60).unwrap();
    things.say_unknown(at("Thing 09"), NOW + 90);
    assert_eq!(names(&things, NOW + 100), first[2..]);
    // The next file has ten of its own. What is not known rests for 30 days.
    let later = |now| {
        let all = sold(&book, &things);
        let asked = to_ask(&all, &things, now, now);
        asked.iter().map(|s| s.names[0].name.to_string()).collect::<Vec<_>>()
    };
    assert!(!later(NOW + 89 + AGAIN_SECS).contains(&"Thing 09".to_string()));
    assert_eq!(later(NOW + 90 + AGAIN_SECS)[0], "Thing 09");
    assert_eq!(later(NOW + 90 + AGAIN_SECS).len(), 10);
}

/// A payout says what came for an order, and the order file what was in it.
#[test]
fn the_money_of_an_order_is_shared_out_to_the_rupiah() {
    let mut orders = vec![
        line(Kind::Sale, 90_000, 1, "A1", "Totebag"),
        line(Kind::Sale, 45_000, 1, "A1", "Mug"),
        line(Kind::Sale, 45_000, 1, "A1", "Mug"),
        line(Kind::Sale, 70_000, 2, "B2", "Mug"),
    ];
    for (l, n) in orders.iter_mut().zip([1, 1, 2, 3]) {
        l.pieces = Some(n);
    }
    let payout = vec![
        line(Kind::Sale, 180_000, 1, "A1", ""),
        line(Kind::PlatformFee, 10_001, 1, "A1", ""),
        line(Kind::Shipping, 500, 2, "B2", ""),
        line(Kind::OtherOut, 7_000, 3, "", ""),
    ];
    let files = [file("orders", Once::Orders, orders), file("payout", Once::Rows, payout)];
    let book = read(&files);
    let mut sums: BTreeMap<(String, Kind), u64> = BTreeMap::new();
    for s in shares(&book) {
        let name = s.thing.map_or("-", |t| t.name).to_string();
        *sums.entry((name, s.of.line.kind)).or_default() += s.amount;
    }
    let right = [
        (("-", Kind::OtherOut), 7_000),
        (("Mug", Kind::Sale), 90_000 + 70_000),
        (("Mug", Kind::PlatformFee), 5_000),
        (("Mug", Kind::Shipping), 500),
        // Both weigh the same, so the rupiah that is left goes to the first.
        (("Totebag", Kind::Sale), 90_000),
        (("Totebag", Kind::PlatformFee), 5_001),
    ];
    let right: BTreeMap<_, _> = right.map(|((n, k), sum)| ((n.to_string(), k), sum)).into();
    assert_eq!(sums, right);
    // Every rupiah of every line that counts is in one share.
    let all: u64 = book.counts.iter().map(|c| c.line.amount).sum();
    assert_eq!(shares(&book).iter().map(|s| s.amount).sum::<u64>(), all);
    // The pieces come from the order file, once.
    let pieces: u32 = sales(&book).iter().filter_map(|c| c.line.pieces).sum();
    assert_eq!((sales(&book).len(), pieces), (4, 7));
}

/// A payout that names the things itself is asked first, so an order in both files is sold once.
#[test]
fn an_order_that_both_files_name_the_things_of_is_sold_once() {
    let sold_in = |source: &str, once: Once, pieces: Option<u32>| {
        let mut l = line(Kind::Sale, 70_000, 2, "B2", "Mug");
        l.pieces = pieces;
        file(source, once, vec![l])
    };
    let files = [sold_in("orders", Once::Orders, Some(3)), sold_in("payout", Once::Rows, Some(2))];
    let book = read(&files);
    let pieces: Vec<_> = sales(&book).iter().map(|c| c.line.pieces).collect();
    assert_eq!(pieces, [Some(2)]);
}

#[test]
fn nothing_is_lost_when_an_amount_is_split() {
    assert_eq!(split(10, &[1, 1, 1]), [4, 3, 3]);
    assert_eq!(split(100, &[1, 2, 1]), [25, 50, 25]);
    assert_eq!(split(7, &[0, 0]), [7, 0]);
    assert_eq!(split(0, &[3, 4]), [0, 0]);
    assert_eq!(split(5, &[]), Vec::<u64>::new());
    let big = split(100_000_000_000, &[100_000_000_000, 99_999_999_999, 1]);
    assert_eq!(big.iter().sum::<u64>(), 100_000_000_000);
    for n in 0..500u64 {
        let weights = [n * 7 % 13, n * 5 % 11, n % 3];
        assert_eq!(split(n * 997, &weights).iter().sum::<u64>(), n * 997, "{weights:?}");
    }
}
