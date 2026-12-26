//! T-DP-758: what is left, its mark, and where it comes from. All names and sums are invented.

use reeve_control::book::ads::{periods, AdBook, Month, Says as AdSays, Told};
use reeve_control::book::costs::{id_of, Cost, Says, Things};
use reeve_control::book::count::{Counted, Import};
use reeve_control::book::earned::{each, earned, sum, Earned, Mark, Missing, Part, Source};
use reeve_control::book::line::{Day, Head, Kind, Line, Once, Origin, Way, FORMAT};
use reeve_control::book::once::{book, Book};
use reeve_control::book::shares::Called;
use reeve_control::schedule::{civil_from_days, days_from_civil};
use std::collections::BTreeMap;

fn day(d: &str) -> Day {
    Day::try_from(d.to_string()).unwrap()
}

/// A payout line: paid out three days later.
fn line(kind: Kind, amount: u64, on: &str, order: &str, thing: &str) -> Line {
    let later = civil_from_days(days_from_civil(day(on).date()) + 3);
    Line {
        kind,
        amount,
        day: day(on),
        paid_out: Day::new(later),
        order: (!order.is_empty()).then(|| order.into()),
        sum: None,
        thing: (!thing.is_empty()).then(|| thing.into()),
        name: None,
        pieces: (kind == Kind::Sale).then_some(1),
        place: "shopee".into(),
        origin: Origin::Cell("Income!B2".into()),
    }
}

type File = (Head, Vec<Line>);

fn file(source: &str, once: Once, mut lines: Vec<Line>) -> File {
    for (n, l) in lines.iter_mut().enumerate() {
        l.origin = Origin::Cell(format!("Income!B{}", n + 2));
    }
    let head = Head {
        format: FORMAT,
        file: "ab".repeat(32),
        source: source.into(),
        version: 1,
        once,
        bank: false,
        as_of: day("2026-12-31"),
        lines: lines.len() as u32,
    };
    (head, lines)
}

fn payout(lines: Vec<Line>) -> File {
    file("invented-payout-file", Once::Rows, lines)
}

fn read(files: &[File]) -> Book<'_> {
    let all: Vec<Import> = files.iter().map(|(head, lines)| Import { head, lines }).collect();
    book(&all)
}

fn at(name: &str) -> Called<'_> {
    Called { place: "shopee", name }
}

fn costs(all: &[(&str, &str, u64)]) -> Things {
    let mut things = Things::default();
    for (name, from, n) in all {
        things.say(at(name), Cost { from: day(from), says: Says::Rupiah(*n) }, 1).unwrap();
    }
    things
}

fn november() -> Month {
    Month { year: 2026, month: 11 }
}

fn ads(book: &Book, all: &[(&str, &str, AdSays)]) -> AdBook {
    let mut out = AdBook::default();
    for (from, to, says) in all {
        let told = Told { place: "shopee".into(), from: day(from), to: day(to), says: *says, said_at: 1 };
        out.say(&periods(book), told).unwrap();
    }
    out
}

fn thing<'e, 'a>(all: &'e BTreeMap<Month, Vec<Earned<'a>>>, month: Month, name: &str) -> &'e Earned<'a> {
    all[&month].iter().find(|e| e.thing == Some(id_of(at(name)))).unwrap()
}

/// Every figure is the sum of its entries, and every entry is a line of a file, not more of it than
/// there is, or a rule whose sum can be done again.
fn leads_to_rows(all: &BTreeMap<Month, Vec<Earned>>, book: &Book) {
    let mut used: BTreeMap<(usize, u32), u64> = BTreeMap::new();
    for e in all.values().flatten() {
        let mut parts: BTreeMap<Part, i64> = BTreeMap::new();
        for x in &e.entries {
            let signed = if x.way == Way::In { x.amount as i64 } else { -(x.amount as i64) };
            *parts.entry(x.part).or_default() += signed;
            match x.source {
                Source::Line(c) => {
                    assert!(book.counts.iter().chain(&book.beside).any(|b| b == &c));
                    assert_eq!(c.line.kind.way(), x.way);
                    *used.entry((c.import, c.row)).or_default() += x.amount;
                }
                Source::Cost { sale, pieces, each, since } => {
                    assert_eq!(x.amount, each * u64::from(pieces));
                    assert_eq!(sale.line.pieces, Some(pieces));
                    assert!(since <= sale.line.day);
                }
                Source::Ads { whole, .. } => assert!(x.amount <= whole),
            }
        }
        assert_eq!(e.sum().parts, parts);
    }
    for c in book.counts.iter() {
        if let Some(n) = used.get(&(c.import, c.row)) {
            assert_eq!(*n, c.line.amount, "a line is in the figures whole, and once: {:?}", c.line);
        }
    }
}

fn shop() -> Vec<File> {
    vec![payout(vec![
        line(Kind::Sale, 100_000, "2026-11-03", "a1", "Lapis"),
        line(Kind::PlatformFee, 7_000, "2026-11-03", "a1", ""),
        line(Kind::Sale, 60_000, "2026-11-20", "a2", "Lapis"),
        line(Kind::TaxWithheld, 300, "2026-11-20", "a2", ""),
        line(Kind::Sale, 40_000, "2026-11-21", "a3", "Nastar"),
    ])]
}

#[test]
fn what_is_left_is_what_the_owner_would_count_by_hand() {
    let files = shop();
    let book = read(&files);
    let costs = costs(&[("Lapis", "2026-11-01", 41_000), ("Lapis", "2026-11-10", 45_000), ("Nastar", "2026-11-01", 41_200)]);
    let ads = ads(&book, &[("2026-11-01", "2026-11-30", AdSays::Rupiah(20_000))]);
    let all = earned(&book, &costs, &ads);
    leads_to_rows(&all, &book);
    let lapis = thing(&all, november(), "Lapis");
    // 160,000 - 7,000 - 300 - 41,000 on the 3rd - 45,000 on the 20th - 16,000 of the ads (160 of 200).
    assert_eq!((lapis.sum().left, lapis.mark(), lapis.before_ads), (Some(50_700), Mark::Sure, false));
    assert_eq!((lapis.pieces, lapis.left_of_one()), (Some(2), Some(25_350)));
    let nastar = thing(&all, november(), "Nastar");
    // A loss is a loss: 40,000 - 41,200 - 4,000.
    assert_eq!(nastar.sum().left, Some(-5_200));
    let month = sum(&all[&november()]);
    assert_eq!((month.left, month.mark), (Some(45_500), Mark::Sure));
    assert_eq!(all[&november()][0].thing, Some(id_of(at("Lapis"))), "what sold most comes first");
    assert_eq!(lapis.settled().map(|s| (s.left(), s.mark())), Some((50_700, Mark::Sure)));
}

#[test]
fn the_worst_mark_wins_and_unknown_is_no_figure() {
    let mut lines = shop().remove(0).1;
    // Sold and not paid out yet.
    let mut open = line(Kind::Sale, 30_000, "2026-11-28", "a4", "Nastar");
    open.paid_out = None;
    lines.push(open);
    let files = vec![payout(lines)];
    let book = read(&files);
    let no_ads = ads(&book, &[("2026-11-01", "2026-11-30", AdSays::NoAds)]);
    let both = costs(&[("Lapis", "2026-11-01", 41_000), ("Nastar", "2026-11-01", 10_000)]);
    let all = earned(&book, &both, &no_ads);
    assert_eq!(thing(&all, november(), "Nastar").mark(), Mark::Provisional);
    assert_eq!(sum(&all[&november()]).mark, Mark::Provisional);
    assert!(sum(&all[&november()]).left.is_some());
    // The cost begins on the 10th, and one was sold on the 3rd.
    let late = costs(&[("Lapis", "2026-11-10", 41_000), ("Nastar", "2026-11-01", 10_000)]);
    let all = earned(&book, &late, &no_ads);
    let lapis = thing(&all, november(), "Lapis");
    assert_eq!((lapis.mark(), lapis.sum().left, lapis.left_of_one()), (Mark::Unknown, None, None));
    assert_eq!(lapis.missing.iter().collect::<Vec<_>>(), [&Missing::Cost]);
    assert!(lapis.settled().is_none());
    // Unknown is worse than provisional, and the sum of the month has no figure either.
    let month = sum(&all[&november()]);
    assert_eq!((month.mark, month.left), (Mark::Unknown, None));
    // What the files say is there all the same.
    assert_eq!(month.parts[&Part::Sales], 230_000);
    assert!(Mark::Sure < Mark::Provisional && Mark::Provisional < Mark::Unknown);
}

#[test]
fn each_reason_not_to_know_is_named() {
    let nothing = |l: Vec<Line>, things: &Things| {
        let files = vec![payout(l)];
        let book = read(&files);
        let all = earned(&book, things, &AdBook::default());
        leads_to_rows(&all, &book);
        let of = all[&november()].iter().flat_map(|e| e.missing.iter().copied());
        let mut of: Vec<Missing> = of.collect();
        of.sort_unstable();
        of
    };
    let known = costs(&[("Lapis", "2026-11-01", 41_000)]);
    let mut sale = line(Kind::Sale, 100_000, "2026-11-03", "a1", "Lapis");
    assert_eq!(nothing(vec![sale.clone()], &known), []);
    let mut off = line(Kind::Difference, 1, "2026-11-03", "a1", "");
    assert_eq!(nothing(vec![sale.clone(), off.clone()], &known), [Missing::Payout], "one rupiah");
    off.order = None;
    assert_eq!(nothing(vec![sale.clone(), off], &known), [Missing::Payout]);
    sale.pieces = None;
    assert_eq!(nothing(vec![sale.clone()], &known), [Missing::Pieces]);
    // Without a cost of its own, or for nothing, the pieces do not matter.
    for says in [Says::NoCostOfItsOwn, Says::Rupiah(0)] {
        let mut things = Things::default();
        things.say(at("Lapis"), Cost { from: day("2026-11-01"), says }, 1).unwrap();
        assert_eq!(nothing(vec![sale.clone()], &things), []);
    }
    sale.thing = None;
    assert_eq!(nothing(vec![sale], &known), [Missing::Name]);
}

#[test]
fn a_figure_before_ads_is_never_settled_and_a_top_up_counts_once() {
    let mut lines = shop().remove(0).1;
    lines.push(line(Kind::Ad, 10_000, "2026-11-15", "", ""));
    let files = vec![payout(lines)];
    let book = read(&files);
    let costs = costs(&[("Lapis", "2026-11-01", 41_000), ("Nastar", "2026-11-01", 10_000)]);
    let before = earned(&book, &costs, &AdBook::default());
    leads_to_rows(&before, &book);
    let month = sum(&before[&november()]);
    assert!(month.before_ads && before[&november()].iter().all(|e| e.settled().is_none()));
    // What the payout took is in the figure, shared by sales, and the mark is beside it.
    assert_eq!((month.parts[&Part::Ads], month.mark), (-10_000, Mark::Sure));
    // Half a month is not enough.
    let half = ads(&book, &[("2026-11-01", "2026-11-15", AdSays::Rupiah(25_000))]);
    assert!(sum(&earned(&book, &costs, &half)[&november()]).before_ads);
    // The whole amount takes the place of the top-up.
    let told = ads(&book, &[("2026-11-01", "2026-11-30", AdSays::Rupiah(25_000))]);
    let after = earned(&book, &costs, &told);
    let month = sum(&after[&november()]);
    assert_eq!((month.parts[&Part::Ads], month.before_ads), (-25_000, false));
    assert!(after[&november()].iter().all(|e| e.settled().is_some()));
}

#[test]
fn a_refund_after_the_payout_changes_the_old_month_and_says_so() {
    let mut lines = shop().remove(0).1;
    let things = costs(&[("Lapis", "2026-11-01", 41_000), ("Nastar", "2026-11-01", 10_000)]);
    let left = |lines: &[Line]| {
        let files = vec![payout(lines.to_vec())];
        let book = read(&files);
        let all = earned(&book, &things, &AdBook::default());
        leads_to_rows(&all, &book);
        let e = thing(&all, november(), "Nastar");
        (e.sum().left, e.late.clone(), all.len())
    };
    assert_eq!(left(&lines), (Some(30_000), vec![], 1));
    // Paid out on the 24th. On 5 December the buyer got the money back.
    lines.push(line(Kind::Refund, 40_000, "2026-12-05", "a3", ""));
    assert_eq!(left(&lines), (Some(-10_000), vec![(day("2026-12-05"), 40_000)], 1));
    // One before the payout is no news.
    lines.pop();
    lines.push(line(Kind::Refund, 40_000, "2026-11-23", "a3", ""));
    assert_eq!(left(&lines), (Some(-10_000), vec![], 1));
}

#[test]
fn an_order_file_beside_the_payout_says_what_was_sold_and_what_it_cost() {
    let mut paid = vec![
        line(Kind::Sale, 150_000, "2026-11-03", "a1", ""),
        line(Kind::PlatformFee, 10_001, "2026-11-03", "a1", ""),
    ];
    paid[0].pieces = None;
    let mut lapis = line(Kind::Sale, 100_000, "2026-11-01", "a1", "Lapis");
    let mut nastar = line(Kind::Sale, 50_000, "2026-11-01", "a1", "Nastar");
    (lapis.pieces, nastar.pieces) = (Some(2), Some(1));
    let mut cost = line(Kind::Cost, 60_000, "2026-11-01", "a1", "Lapis");
    cost.paid_out = None;
    let mut orders = file("invented-order-file", Once::Orders, vec![lapis, cost, nastar]);
    // The cost stands in the row of its sale.
    orders.1[1].origin = Origin::Cell("Income!H2".into());
    let files = vec![payout(paid), orders];
    let book = read(&files);
    // The owner said a cost too: the one in the file is of this very sale, and only it counts.
    let things = costs(&[("Lapis", "2026-10-01", 41_000), ("Nastar", "2026-10-01", 20_000)]);
    let no_ads = ads(&book, &[("2026-11-03", "2026-11-03", AdSays::NoAds)]);
    let all = earned(&book, &things, &no_ads);
    leads_to_rows(&all, &book);
    let of = |name| {
        let e = thing(&all, november(), name);
        (e.sum().left, e.pieces, e.mark())
    };
    assert_eq!(of("Lapis"), (Some(100_000 - 6_668 - 60_000), Some(2), Mark::Sure));
    assert_eq!(of("Nastar"), (Some(50_000 - 3_333 - 20_000), Some(1), Mark::Sure));
}

#[test]
fn names_that_the_owner_joined_are_one_figure() {
    let mut there = line(Kind::Sale, 70_000, "2026-11-08", "t1", "LAPIS");
    there.place = "tiktok".into();
    let mut lines = shop().remove(0).1;
    lines.push(there);
    let files = vec![payout(lines)];
    let book = read(&files);
    let mut things = costs(&[("Lapis", "2026-11-01", 41_000)]);
    things.join(Called { place: "tiktok", name: "LAPIS" }, at("Lapis"), 2).unwrap();
    let all = earned(&book, &things, &ads(&book, &[("2026-11-03", "2026-11-30", AdSays::NoAds)]));
    leads_to_rows(&all, &book);
    let lapis = thing(&all, november(), "Lapis");
    assert_eq!((lapis.pieces, lapis.names.len()), (Some(3), 2));
    // The ads of the other place are not known, so all of it is before ads.
    assert!(lapis.before_ads && !thing(&all, november(), "Nastar").before_ads);
    // Ads of one place are paid by what was sold there: 160 of 200, and not 230 of 270.
    let told = ads(&book, &[("2026-11-03", "2026-11-30", AdSays::Rupiah(20_000))]);
    let all = earned(&book, &things, &told);
    assert_eq!(thing(&all, november(), "Lapis").sum().parts[&Part::Ads], -16_000);
}

#[test]
fn a_deposit_is_not_earned_and_a_deduction_with_a_strange_name_is_counted() {
    let mut odd = line(Kind::OtherOut, 5_000, "2026-11-03", "a1", "");
    odd.name = Some("Biaya program baru".into());
    let deposit = line(Kind::Deposit, 500_000, "2026-11-04", "", "Trip Bromo");
    let files = vec![payout(vec![line(Kind::Sale, 100_000, "2026-11-03", "a1", "Lapis"), odd, deposit])];
    let book = read(&files);
    let all = earned(&book, &costs(&[("Lapis", "2026-11-01", 41_000)]), &AdBook::default());
    leads_to_rows(&all, &book);
    let month = sum(&all[&november()]);
    assert_eq!((month.left, month.parts[&Part::Other]), (Some(54_000), -5_000));
    assert_eq!(all[&november()].len(), 1);
}

#[test]
fn one_piece_is_divided_last_in_whole_rupiah_half_up() {
    assert_eq!([each(10, 3), each(11, 3), each(5, 2), each(-5, 2), each(-11, 3)], [3, 4, 3, -2, -4].map(Some));
    assert_eq!(each(10, 0), None);
    assert_eq!(each(i64::MAX, 1), Some(i64::MAX));
}

/// Invented shops: whatever is in the file, all figures together come to what the file says, to the
/// rupiah, and every one of them leads to its rows.
#[test]
fn all_figures_together_come_to_the_payout() {
    let mut seed = 2_026_u64;
    let mut next = |most: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % most
    };
    for _ in 0..150 {
        let mut lines = Vec::new();
        for n in 0..next(40) + 1 {
            let on = civil_from_days(days_from_civil(day("2026-10-15").date()) + next(70) as i64);
            let on = Day::new(on).unwrap().to_string();
            let order = format!("o{}", next(25));
            let thing = ["Lapis", "Nastar", "Kastengel", ""][next(4) as usize];
            let kind = Kind::ALL[next(Kind::ALL.len() as u64) as usize];
            let order = if n % 5 == 0 { "" } else { &order };
            let mut l = line(if n % 2 == 0 { Kind::Sale } else { kind }, next(900_000) + 1, &on, order, thing);
            l.paid_out = l.paid_out.filter(|_| next(9) > 0);
            lines.push(l);
        }
        let files = vec![payout(lines)];
        let book = read(&files);
        let mut told = AdBook::default();
        for p in periods(&book) {
            let says = match next(3) {
                0 => continue,
                1 if p.taken == 0 => AdSays::NoAds,
                _ => AdSays::Rupiah(p.taken + next(500_000) + 1),
            };
            let told_ = Told { place: "shopee".into(), from: p.from, to: p.to, says, said_at: 1 };
            told.say(&periods(&book), told_).unwrap();
        }
        let all = earned(&book, &costs(&[("Lapis", "2026-11-01", 41_000), ("Nastar", "2026-10-01", 9_999)]), &told);
        leads_to_rows(&all, &book);
        let from_files = all.values().flatten().flat_map(|e| &e.entries);
        let from_files: i64 = from_files
            .filter(|x| matches!(x.source, Source::Line(_)))
            .map(|x| if x.way == Way::In { x.amount as i64 } else { -(x.amount as i64) })
            .sum();
        // What the figures leave out has a name: deposits, and top-ups that the owner's amount holds.
        let ads_known: Vec<Month> = periods(&book).iter().filter(|p| matches!(told.ads(p), reeve_control::book::ads::Ads::Known(_))).map(|p| p.month).collect();
        let left_out = |c: &&Counted| match c.line.kind {
            Kind::Deposit => true,
            Kind::Ad => ads_known.contains(&Month::of(c.line.day)),
            _ => false,
        };
        let whole = book.counts.iter().filter(|c| !left_out(c));
        let whole: i64 = whole.map(|c| if c.line.kind.way() == Way::In { c.line.amount as i64 } else { -(c.line.amount as i64) }).sum();
        assert_eq!(from_files, whole);
        // The ads that the owner said are spread to the rupiah.
        let mut spread: BTreeMap<Month, u64> = BTreeMap::new();
        for e in all.values().flatten().flat_map(|e| &e.entries) {
            if let Source::Ads { month, whole, .. } = e.source {
                *spread.entry(month).or_insert(whole) -= e.amount;
            }
        }
        assert!(spread.values().all(|rest| *rest == 0));
    }
}
