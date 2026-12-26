//! BR-034 (T-DP-755): the same money in an order file, a payout file, a bank statement and in what the
//! owner wrote down is in a sum once.

use reeve_control::book::count::Import;
use reeve_control::book::line::{Day, Head, Kind, Line, Once, Origin, Way, FORMAT};
use reeve_control::book::once::{book, payouts, seen_in_the_bank, Book, Known, Seen, DAYS};
use reeve_control::book::payout::comes_to;
use reeve_control::schedule::Date;

fn day(n: u32) -> Day {
    let date = Date {
        year: 2026,
        month: 12,
        day: n,
    };
    Day::new(date).unwrap()
}

fn line(kind: Kind, amount: u64, on: u32, paid_out: Option<u32>, order: &str) -> Line {
    Line {
        kind,
        amount,
        day: day(on),
        paid_out: paid_out.map(day),
        order: (!order.is_empty()).then(|| order.into()),
        sum: None,
        thing: None,
        name: None,
        pieces: None,
        place: "shopee".into(),
        origin: Origin::Cell("A!B2".into()),
    }
}

fn head(source: &str, once: Once, bank: bool, lines: &[Line]) -> Head {
    Head {
        format: FORMAT,
        file: "ab".repeat(32),
        source: source.into(),
        version: 1,
        once,
        bank,
        as_of: day(28),
        lines: lines.len() as u32,
    }
}

fn orders() -> (Head, Vec<Line>) {
    let mut lines = vec![
        line(Kind::Sale, 200_000, 1, None, "A1"),
        line(Kind::Sale, 80_000, 2, None, "B2"),
        line(Kind::Voucher, 5_000, 2, None, "B2"),
        line(Kind::Sale, 50_000, 9, None, "C3"),
        line(Kind::Sale, 0, 10, None, "D4"),
    ];
    lines[0].thing = Some("Totebag".into());
    // The same number in another place is another order.
    let mut other = line(Kind::Sale, 70_000, 3, None, "A1");
    other.place = "tokopedia".into();
    lines.push(other);
    (head("order-file", Once::Orders, false, &lines), lines)
}

fn payout() -> (Head, Vec<Line>) {
    let lines = vec![
        line(Kind::Sale, 200_000, 1, Some(5), "A1"),
        line(Kind::PlatformFee, 13_000, 1, Some(5), "A1"),
        line(Kind::Sale, 80_000, 2, Some(5), "B2"),
        line(Kind::Voucher, 5_000, 2, Some(5), "B2"),
        // Only a fee so far: its sale is still in the order file.
        line(Kind::Shipping, 1_000, 9, Some(6), "C3"),
    ];
    (head("payout-file", Once::Rows, false, &lines), lines)
}

fn bank() -> (Head, Vec<Line>) {
    let lines = vec![
        line(Kind::OtherIn, 262_000, 6, None, "ref-1"),
        line(Kind::OtherIn, 250_000, 7, None, "ref-2"),
        line(Kind::OtherOut, 1_000, 8, None, "ref-3"),
    ];
    (head("bank-statement", Once::Rows, true, &lines), lines)
}

fn of<'a>(all: &'a [(Head, Vec<Line>)]) -> Book<'a> {
    let all: Vec<Import> = all.iter().map(|(head, lines)| Import { head, lines }).collect();
    book(&all)
}

fn sum(book: &Book) -> i64 {
    comes_to(book.counts.iter().map(|c| c.line))
}

#[test]
fn br_034_an_order_that_was_paid_out_counts_as_the_payout_file_has_it() {
    let (o, p, b) = (orders(), payout(), bank());
    // Alone each file says all it knows.
    assert_eq!(sum(&of(std::slice::from_ref(&o))), 200_000 + 80_000 - 5_000 + 50_000 + 70_000);
    assert_eq!(sum(&of(std::slice::from_ref(&p))), 262_000 - 1_000);
    // Together: A1 and B2 from the payout, C3 and the order of the other place from the order file.
    let right = 262_000 - 1_000 + 50_000 + 70_000;
    for files in [
        vec![o.clone(), p.clone()],
        vec![p.clone(), o.clone()],
        vec![b.clone(), o.clone(), p.clone()],
        vec![o.clone(), p.clone(), b.clone(), o.clone(), p.clone(), b.clone()],
    ] {
        let book = of(&files);
        assert_eq!(sum(&book), right);
        let beside: Vec<&str> = book.beside.iter().filter_map(|c| c.line.order.as_deref()).collect();
        assert_eq!(beside, ["A1", "B2", "B2"]);
        assert!(book.beside.iter().any(|c| c.line.thing.as_deref() == Some("Totebag")));
        // Nothing is thrown away: every line that counts is in one of the three places.
        let bank = if files.len() == 2 { 0 } else { 3 };
        assert_eq!((book.bank.len(), book.counts.len()), (bank, 5 + 3));
    }
}

#[test]
fn br_034_the_bank_confirms_the_payout_and_what_it_does_not_know_is_a_question() {
    let files = [orders(), payout(), bank()];
    let book = of(&files);
    let known = payouts(&book);
    let short: Vec<(&str, Way, u64)> = known.iter().map(|k| (&*k.id, k.way, k.amount)).collect();
    assert_eq!(
        short,
        [
            ("payout-shopee-2026-12-05", Way::In, 262_000),
            ("payout-shopee-2026-12-06", Way::Out, 1_000)
        ]
    );
    let lines: Vec<&Line> = book.bank.iter().map(|c| c.line).collect();
    assert_eq!(seen_in_the_bank(&lines, &known), [Seen::Is(0), Seen::Unknown, Seen::Is(1)]);
}

fn thing(way: Way, amount: u64, on: u32) -> Known {
    Known {
        id: format!("{amount}-{on}"),
        way,
        amount,
        day: day(on),
    }
}

fn seen(bank: &[(Kind, u64, u32)], known: &[Known]) -> Vec<Seen> {
    let lines: Vec<Line> = bank.iter().map(|(k, n, d)| line(*k, *n, *d, None, "")).collect();
    seen_in_the_bank(&lines.iter().collect::<Vec<_>>(), known)
}

#[test]
fn br_034_a_line_of_the_bank_is_joined_with_one_thing_or_asked_about() {
    use Kind::{OtherIn as In, OtherOut as Out};
    let part = |on| thing(Way::In, 400_000, on);
    // The same day up to three days after. Not before, not later, not another way or sum.
    for (n, there) in [(9, false), (10, true), (13, true), (14, false)] {
        let is = if there { Seen::Is(0) } else { Seen::Unknown };
        assert_eq!(seen(&[(In, 400_000, n)], &[part(10)]), [is], "day {n}");
    }
    assert_eq!(seen(&[(Out, 400_000, 10), (In, 400_001, 10)], &[part(10)]), [Seen::Unknown, Seen::Unknown]);
    // Two equal parts and two lines: both are seen, whichever is whose.
    assert_eq!(seen(&[(In, 400_000, 11), (In, 400_000, 11)], &[part(10), part(10)]), [Seen::Is(0), Seen::Is(1)]);
    // One line for two parts: the owner knows which. One part for two lines: one is other money.
    assert_eq!(seen(&[(In, 400_000, 11)], &[part(10), part(11)]), [Seen::OneOf(vec![0, 1])]);
    assert_eq!(seen(&[(In, 400_000, 11), (In, 400_000, 12)], &[part(10)]), [Seen::OneOf(vec![0]), Seen::OneOf(vec![0])]);
    assert_eq!(seen(&[(In, 400_000, 11)], &[]), [Seen::Unknown]);
}

/// Every way of joining, tried one by one. A line is seen exactly when the lines and things that hang
/// together can be joined with nobody left over.
#[test]
fn br_034_joining_agrees_with_trying_every_way() {
    fn all_joined(lines: &[u32], things: &[u32], used: &mut Vec<bool>) -> bool {
        let Some((first, rest)) = lines.split_first() else {
            return true;
        };
        (0..things.len()).any(|k| {
            let fits = !used[k] && (0..=DAYS).contains(&(i64::from(*first) - i64::from(things[k])));
            fits && {
                used[k] = true;
                let done = all_joined(rest, things, used);
                used[k] = false;
                done
            }
        })
    }
    // A small generator of its own, so that the cases are the same on every run.
    let mut seed = 7u64;
    let mut next = |below: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % below
    };
    let mut counted = [0; 3];
    for _ in 0..20_000 {
        let lines: Vec<u32> = (0..next(6)).map(|_| 1 + next(14) as u32).collect();
        let things: Vec<u32> = (0..next(6)).map(|_| 1 + next(14) as u32).collect();
        let known: Vec<Known> = things.iter().map(|d| thing(Way::In, 5_000, *d)).collect();
        let bank: Vec<_> = lines.iter().map(|d| (Kind::OtherIn, 5_000, *d)).collect();
        let got = seen(&bank, &known);
        let fits = |l: usize, k: usize| (0..=DAYS).contains(&(i64::from(lines[l]) - i64::from(things[k])));
        for l in 0..lines.len() {
            // All that hangs together with this line.
            let (mut ls, mut ks) = (vec![l], Vec::new());
            loop {
                let before = (ls.len(), ks.len());
                for k in 0..things.len() {
                    if !ks.contains(&k) && ls.iter().any(|l| fits(*l, k)) {
                        ks.push(k);
                    }
                }
                for m in 0..lines.len() {
                    if !ls.contains(&m) && ks.iter().any(|k| fits(m, *k)) {
                        ls.push(m);
                    }
                }
                if before == (ls.len(), ks.len()) {
                    break;
                }
            }
            let (ld, kd): (Vec<u32>, Vec<u32>) = (ls.iter().map(|l| lines[*l]).collect(), ks.iter().map(|k| things[*k]).collect());
            let whole = ld.len() == kd.len() && all_joined(&ld, &kd, &mut vec![false; kd.len()]);
            match &got[l] {
                Seen::Is(k) => {
                    assert!(whole && fits(l, *k), "{lines:?} {things:?} {got:?}");
                    counted[0] += 1;
                }
                Seen::OneOf(of) => {
                    let mut right: Vec<usize> = (0..things.len()).filter(|k| fits(l, *k)).collect();
                    let mut of = of.clone();
                    right.sort_unstable();
                    of.sort_unstable();
                    assert!(!whole && of == right && !of.is_empty(), "{lines:?} {things:?} {got:?}");
                    counted[1] += 1;
                }
                Seen::Unknown => {
                    assert!(ks.is_empty(), "{lines:?} {things:?} {got:?}");
                    counted[2] += 1;
                }
            }
        }
        // A thing is confirmed once.
        let mut is: Vec<usize> = got.iter().filter_map(|s| if let Seen::Is(k) = s { Some(*k) } else { None }).collect();
        let many = is.len();
        is.sort_unstable();
        is.dedup();
        assert_eq!(is.len(), many);
    }
    assert!(counted.iter().all(|n| *n > 1_000), "{counted:?}");
}
