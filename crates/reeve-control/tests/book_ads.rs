//! T-DP-757: what was spent on ads, and when a figure stays "before ads". All places and sums are
//! invented.

use reeve_control::book::ads::{
    periods, spread, AdBook, Ads, Before, Month, No, Period, Says, Told, AGAIN_SECS,
};
use reeve_control::book::count::Import;
use reeve_control::book::line::{Day, Head, Kind, Line, Once, Origin, FORMAT};
use reeve_control::book::once::book;

const NOW: u64 = 1_800_000_000;

fn day(d: &str) -> Day {
    Day::try_from(d.to_string()).unwrap()
}

fn line(kind: Kind, amount: u64, on: &str, place: &str) -> Line {
    Line {
        kind,
        amount,
        day: day(on),
        paid_out: Some(day(on)),
        order: None,
        sum: None,
        thing: (kind == Kind::Sale).then(|| "Kue Lapis".into()),
        name: None,
        pieces: None,
        place: place.into(),
        origin: Origin::Cell("Income!B2".into()),
    }
}

/// Runs with the periods of one payout file.
fn with<T>(lines: &[Line], run: impl FnOnce(&[Period]) -> T) -> T {
    let head = Head {
        format: FORMAT,
        file: "ab".repeat(32),
        source: "invented-payout-file".into(),
        version: 1,
        once: Once::Rows,
        bank: false,
        as_of: day("2026-12-31"),
        lines: lines.len() as u32,
    };
    let all = [Import { head: &head, lines }];
    run(&periods(&book(&all)))
}

fn told(place: &str, from: &str, to: &str, says: Says) -> Told {
    Told { place: place.into(), from: day(from), to: day(to), says, said_at: NOW }
}

fn shop() -> Vec<Line> {
    vec![
        line(Kind::Sale, 900_000, "2026-10-20", "shopee"),
        line(Kind::Sale, 700_000, "2026-11-04", "shopee"),
        line(Kind::Sale, 300_000, "2026-12-10", "shopee"),
        line(Kind::Sale, 100_000, "2026-11-08", "tiktok"),
    ]
}

fn known(ads: Ads) -> Option<u64> {
    match ads {
        Ads::Known(spent) => Some(spent.amount()),
        Ads::Before { .. } => None,
    }
}

#[test]
fn a_month_is_as_long_as_the_files_tell_about_it() {
    with(&shop(), |all| {
        let of = |p: &Period| (p.place.to_string(), p.from.to_string(), p.to.to_string());
        let got: Vec<_> = all.iter().map(of).collect();
        let want = [
            ("shopee", "2026-12-01", "2026-12-10"),
            ("shopee", "2026-11-01", "2026-11-30"),
            ("tiktok", "2026-11-08", "2026-11-08"),
            ("shopee", "2026-10-20", "2026-10-31"),
        ];
        assert_eq!(got, want.map(|(p, a, b)| (p.to_string(), a.to_string(), b.to_string())));
    });
}

#[test]
fn a_payout_that_holds_only_the_automatic_top_up_stays_before_ads() {
    let mut lines = shop();
    lines.push(line(Kind::Ad, 200_000, "2026-11-15", "shopee"));
    with(&lines, |all| {
        let mut ads = AdBook::default();
        let november = &all[1];
        assert_eq!(november.taken, 200_000);
        assert_eq!(ads.ads(november), Ads::Before { why: Before::NotSaid, taken: 200_000 });
        // The payout says that there were ads, so "no ads" and less than that cannot be.
        let say = |says| told("shopee", "2026-11-01", "2026-11-30", says);
        assert_eq!(ads.say(all, say(Says::NoAds)), Err(No::TookMore(200_000)));
        assert_eq!(ads.say(all, say(Says::Rupiah(199_999))), Err(No::TookMore(200_000)));
        assert!(ads.is_empty());
        // The whole amount holds what the payout took: it is not added to it.
        ads.say(all, say(Says::Rupiah(500_000))).unwrap();
        assert_eq!(known(ads.ads(november)), Some(500_000));
        // The other place and the other months are what they were.
        for n in [0, 2, 3] {
            assert_eq!(known(ads.ads(&all[n])), None);
        }
    });
}

#[test]
fn a_period_half_covered_is_before_ads_and_only_the_rest_is_asked() {
    with(&shop(), |all| {
        let mut ads = AdBook::default();
        let november = &all[1];
        ads.say(all, told("shopee", "2026-11-01", "2026-11-15", Says::Rupiah(80_000))).unwrap();
        assert_eq!(ads.ads(november), Ads::Before { why: Before::Part, taken: 0 });
        let asked = ads.to_ask(all, NOW);
        let (_, from, to) = asked.iter().find(|(p, ..)| p == &november).unwrap();
        assert_eq!((from.to_string(), to.to_string()), ("2026-11-16".into(), "2026-11-30".into()));
        // One day missing is still not known.
        ads.say(all, told("shopee", "2026-11-17", "2026-11-30", Says::NoAds)).unwrap();
        assert_eq!(ads.ads(november), Ads::Before { why: Before::Part, taken: 0 });
        ads.say(all, told("shopee", "2026-11-16", "2026-11-16", Says::Rupiah(5_000))).unwrap();
        assert_eq!(known(ads.ads(november)), Some(85_000));
        assert!(ads.to_ask(all, NOW).iter().all(|(p, ..)| p != &november));
    });
}

#[test]
fn no_ads_can_be_said_for_long_and_one_month_of_it_corrected() {
    with(&shop(), |all| {
        let mut ads = AdBook::default();
        ads.say(all, told("shopee", "2026-10-20", "2026-12-10", Says::NoAds)).unwrap();
        for n in [0, 1, 3] {
            let Ads::Known(spent) = ads.ads(&all[n]) else { panic!("{n}") };
            assert_eq!((spent.amount(), spent.by_owner()), (0, false));
        }
        assert_eq!(ads.to_ask(all, NOW).len(), 1, "the other place is still a question");
        ads.say(all, told("shopee", "2026-11-01", "2026-11-30", Says::Rupiah(60_000))).unwrap();
        assert_eq!([0, 1, 3].map(|n| known(ads.ads(&all[n]))), [Some(0), Some(60_000), Some(0)]);
        // An amount goes only for the same days, or for all of them and more: not by "no ads" for long.
        let before = ads.clone();
        let old = told("shopee", "2026-11-01", "2026-11-30", Says::Rupiah(60_000));
        for new in [
            told("shopee", "2026-10-20", "2026-12-10", Says::NoAds),
            told("shopee", "2026-11-10", "2026-11-20", Says::Rupiah(9_000)),
            told("shopee", "2026-11-10", "2026-11-20", Says::Unknown),
        ] {
            assert_eq!(ads.say(all, new), Err(No::Overlaps(old.clone())));
        }
        assert_eq!(ads, before);
        ads.say(all, told("shopee", "2026-11-01", "2026-11-30", Says::Rupiah(70_000))).unwrap();
        assert_eq!(known(ads.ads(&all[1])), Some(70_000));
        ads.take_back("shopee", day("2026-11-01"), day("2026-11-30")).unwrap();
        assert_eq!(ads.ads(&all[1]), Ads::Before { why: Before::NotSaid, taken: 0 });
        assert_eq!(ads.take_back("shopee", day("2026-11-01"), day("2026-11-30")), Err(No::NotHere));
    });
}

#[test]
fn an_answer_ends_where_the_files_ended_and_a_newer_file_asks_again() {
    let mut lines = shop();
    let mut ads = AdBook::default();
    with(&lines, |all| {
        ads.say(all, told("shopee", "2026-12-01", "2026-12-10", Says::Rupiah(40_000))).unwrap();
        assert_eq!(known(ads.ads(&all[0])), Some(40_000));
    });
    // The next file goes on to the 20th, and holds a top-up.
    lines.push(line(Kind::Sale, 50_000, "2026-12-20", "shopee"));
    with(&lines, |all| {
        assert_eq!(ads.ads(&all[0]), Ads::Before { why: Before::Part, taken: 0 });
        ads.say(all, told("shopee", "2026-12-11", "2026-12-20", Says::NoAds)).unwrap();
        assert_eq!(known(ads.ads(&all[0])), Some(40_000));
    });
    // A top-up that the amount holds already changes nothing, also when "no ads" was said later.
    lines.push(line(Kind::Ad, 30_000, "2026-12-05", "shopee"));
    with(&lines, |all| {
        assert_eq!(known(ads.ads(&all[0])), Some(40_000));
        let again = ads.say(all, told("shopee", "2026-12-11", "2026-12-20", Says::NoAds));
        assert_eq!(again, Ok(()));
    });
    lines.push(line(Kind::Ad, 60_000, "2026-12-15", "shopee"));
    with(&lines, |all| {
        assert_eq!(ads.ads(&all[0]), Ads::Before { why: Before::TookMore, taken: 90_000 });
        let (_, from, to) = ads.to_ask(all, NOW)[0];
        assert_eq!((from, to), (day("2026-12-01"), day("2026-12-20")));
    });
}

#[test]
fn i_do_not_know_stays_before_ads_and_is_asked_again_after_thirty_days() {
    with(&shop(), |all| {
        let mut ads = AdBook::default();
        ads.say(all, told("tiktok", "2026-11-08", "2026-11-08", Says::Unknown)).unwrap();
        assert_eq!(ads.ads(&all[2]), Ads::Before { why: Before::Unknown, taken: 0 });
        let asked = |now| ads.to_ask(all, now).iter().any(|(p, ..)| p.place == "tiktok");
        assert!(!asked(NOW + AGAIN_SECS - 1));
        assert!(asked(NOW + AGAIN_SECS));
    });
}

#[test]
fn what_cannot_be_right_is_refused() {
    with(&shop(), |all| {
        let mut ads = AdBook::default();
        let mut no = |from, to, says| ads.say(all, told("shopee", from, to, says)).unwrap_err();
        assert_eq!(no("2026-11-30", "2026-11-01", Says::NoAds), No::Days);
        assert_eq!(no("2026-11-01", "2026-11-30", Says::Rupiah(0)), No::Zero);
        assert_eq!(no("2026-11-01", "2026-11-30", Says::Rupiah(100_000_000_001)), No::TooLarge);
        // Rp500,000 for two months: how much of it is for November?
        assert_eq!(no("2026-10-20", "2026-11-30", Says::Rupiah(500_000)), No::Months);
        assert!(ads.is_empty());
    });
}

#[test]
fn spread_parts_come_to_the_whole_and_the_rest_goes_to_the_largest() {
    assert_eq!(spread(100, &[1, 1, 1]), Some(vec![34, 33, 33]));
    assert_eq!(spread(1_000_001, &[300, 700]), Some(vec![300_000, 700_001]));
    assert_eq!(spread(5_000, &[]), None);
    for (n, seed) in (1..200_u64).zip(7..) {
        let sales: Vec<u64> = (0..n % 9 + 1).map(|k| (seed * 7_919 * (k + 3)) % 900_001).collect();
        let spent = seed * 104_729 % 3_000_000;
        let parts = spread(spent, &sales).unwrap();
        assert_eq!(parts.iter().sum::<u64>(), spent);
        // No part is more than one rupiah for each thing away from its share.
        let all: u64 = sales.iter().sum();
        for (part, sold) in parts.iter().zip(&sales) {
            assert!((part * all).abs_diff(spent * sold) <= all * sales.len() as u64);
        }
    }
}

#[test]
fn the_months_of_a_place_are_the_ones_of_its_answers() {
    let ads = AdBook(vec![
        told("shopee", "2026-10-20", "2026-11-02", Says::NoAds),
        told("tiktok", "2026-11-08", "2026-11-08", Says::NoAds),
    ]);
    let of = |place, month| ads.of(place, Month { year: 2026, month }).count();
    assert_eq!([of("shopee", 10), of("shopee", 11), of("shopee", 12), of("tiktok", 11)], [1, 1, 0, 1]);
}
