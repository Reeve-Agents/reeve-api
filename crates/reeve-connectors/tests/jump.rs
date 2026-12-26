//! T-CN-759 (BP-16.6.2): stop when a figure jumps. The version stays and the meaning changes (cents
//! become rupiah): the reading stops, nothing is written before the owner answers. All names and
//! prices are invented.

use reeve_connectors::cards::usual::{Answer, Guard, Reading, Stop, Verdict, USUAL_FACTOR};
use reeve_connectors::cards::Usual;
use std::cell::Cell;
use std::collections::BTreeMap;

fn reading(version: u32, prices: &[(&str, u64)]) -> Reading {
    Reading { version, prices: prices.iter().map(|(n, p)| (n.to_string(), *p)).collect::<BTreeMap<_, _>>() }
}

/// A reading of one price, for the middle one.
fn one(price: u64) -> Reading {
    reading(1, &[("Kaos hitam", price)])
}

fn judge(last: u64, now: u64) -> Verdict {
    Guard::with_factor(5).judge(Some(&one(last)), &one(now))
}

#[test]
fn a_hundred_times_higher_or_lower_stops_although_the_version_is_the_same() {
    for (last, now) in [(15_000, 1_500_000), (1_500_000, 15_000), (150, 15_000), (15_000, 150)] {
        let verdict = judge(last, now);
        assert!(matches!(verdict, Verdict::Stopped(Stop::Jump(_))), "{last} {now}: {verdict:?}");
        assert!(!verdict.goes_on());
    }
    // The question names one thing of the owner, with both figures, in both languages.
    let Verdict::Stopped(Stop::Jump(q)) = judge(15_000, 1_500_000) else {
        panic!("no stop");
    };
    assert_eq!((q.thing.as_str(), q.was, q.now), ("Kaos hitam", 15_000, 1_500_000));
    assert!(q.en.contains("much higher") && q.en.contains("\"Kaos hitam\" was Rp15000 and now says Rp1500000"), "{}", q.en);
    assert!(q.id.contains("jauh lebih tinggi") && q.id.contains("Mana yang benar?"), "{}", q.id);
    let Verdict::Stopped(Stop::Jump(q)) = judge(1_500_000, 15_000) else {
        panic!("no stop");
    };
    assert!(q.en.contains("much lower") && q.id.contains("jauh lebih rendah"));
}

#[test]
fn four_point_nine_times_passes_and_five_point_one_stops_in_both_directions() {
    // 100 -> 490 is 4.9 times, 100 -> 510 is 5.1 times; exactly 5 times passes ("no more than").
    for (last, now, goes) in [
        (100, 490, true),
        (100, 500, true),
        (100, 510, false),
        (490, 100, true),
        (500, 100, true),
        (510, 100, false),
        (100, 100, true),
        (100, 1, false),
        (1, 100, false),
    ] {
        assert_eq!(judge(last, now).goes_on(), goes, "{last} -> {now}");
    }
    // A price of Rp0 against one that is not has moved as far as it can.
    assert!(!judge(100, 0).goes_on());
    assert!(!judge(0, 100).goes_on());
    assert!(judge(0, 0).goes_on());
    // The card sets how far: 2 times lets 1.9 pass and stops 2.1; and nothing above 5 is allowed.
    let two = Guard::with_factor(2);
    assert!(two.judge(Some(&one(100)), &one(190)).goes_on());
    assert!(!two.judge(Some(&one(100)), &one(210)).goes_on());
    assert!(!Guard::with_factor(99).judge(Some(&one(100)), &one(510)).goes_on());
    assert!(!Guard::with_factor(0).judge(Some(&one(100)), &one(150)).goes_on());
    // Without a word in the card it is five.
    let usual: Usual = serde_json::from_str(r#"{"columns":"exact"}"#).unwrap();
    assert_eq!(USUAL_FACTOR, 5);
    assert!(!Guard::of(&usual).judge(Some(&one(100)), &one(510)).goes_on());
    let usual: Usual = serde_json::from_str(r#"{"columns":"exact","middle_price_factor":3}"#).unwrap();
    assert!(!Guard::of(&usual).judge(Some(&one(100)), &one(310)).goes_on());
}

#[test]
fn the_middle_price_decides_and_one_odd_price_does_not() {
    let last = reading(1, &[("A", 10_000), ("B", 20_000), ("C", 30_000)]);
    // One price in cents: the middle stays where it was.
    let now = reading(1, &[("A", 10_000), ("B", 20_000), ("C", 3_000_000)]);
    assert_eq!(now.middle(), Some(20_000));
    assert!(Guard::with_factor(5).judge(Some(&last), &now).goes_on());
    // All of them in cents: it stops, and asks about the thing that moved most.
    let now = reading(1, &[("A", 1_000_000), ("B", 2_000_000), ("C", 3_100_000)]);
    let Verdict::Stopped(Stop::Jump(q)) = Guard::with_factor(5).judge(Some(&last), &now) else {
        panic!("no stop");
    };
    assert_eq!((q.thing.as_str(), q.was, q.now), ("C", 30_000, 3_100_000));
    // The middle of an even number of prices: the mean of the two in the middle, rounded down.
    assert_eq!(reading(1, &[("A", 1), ("B", 2)]).middle(), Some(1));
    assert_eq!(reading(1, &[("A", 10), ("B", 20), ("C", 30), ("D", 41)]).middle(), Some(25));
    assert_eq!(reading(1, &[]).middle(), None);
    // No thing in both: the question is about the first thing of the reading.
    let last = reading(1, &[("Lama", 10_000)]);
    let now = reading(1, &[("Baru", 5_000_000)]);
    let Verdict::Stopped(Stop::Jump(q)) = Guard::with_factor(5).judge(Some(&last), &now) else {
        panic!("no stop");
    };
    assert_eq!((q.thing.as_str(), q.was, q.now), ("Baru", 10_000, 5_000_000));
}

#[test]
fn a_first_reading_has_no_comparison_and_says_so() {
    let verdict = Guard::with_factor(5).judge(None, &one(1_500_000));
    assert_eq!(verdict, Verdict::First);
    assert!(verdict.goes_on());
    let (en, id) = verdict.words().unwrap();
    assert!(en.contains("first reading") && en.contains("nothing to compare"));
    assert!(id.contains("pertama") && id.contains("dibandingkan"));
    // No words for a plain "go on".
    assert_eq!(Verdict::Go.words(), None);
}

#[test]
fn a_new_version_and_a_reading_without_prices_stop_too() {
    let guard = Guard::with_factor(5);
    let v2 = reading(2, &[("Kaos hitam", 15_000)]);
    assert_eq!(guard.judge(Some(&one(15_000)), &v2), Verdict::Stopped(Stop::Version { was: 1, now: 2 }));
    assert_eq!(guard.judge(Some(&one(15_000)), &reading(1, &[])), Verdict::Stopped(Stop::NoPrices));
    // Nothing before and nothing now: nothing to compare.
    assert_eq!(guard.judge(Some(&reading(1, &[])), &reading(1, &[])), Verdict::Go);
    for stopped in [Verdict::Stopped(Stop::NoPrices), Verdict::Stopped(Stop::Version { was: 1, now: 2 })] {
        assert!(stopped.words().is_some());
    }
}

#[test]
fn nothing_is_written_before_the_answer_and_only_the_new_being_right_goes_on() {
    let guard = Guard::with_factor(5);
    let (last, now) = (one(15_000), one(1_500_000));
    let written = Cell::new(0);
    let write = || written.set(written.get() + 1);

    // Stopped: the writing is not called.
    let stopped = guard.keep(Some(&last), &now, write);
    assert!(matches!(stopped, Verdict::Stopped(Stop::Jump(_))));
    assert_eq!(written.get(), 0);
    // The owner says the old figures are right: dropped, still nothing written.
    assert_eq!(guard.answered(&stopped, Answer::OldIsRight, write), Verdict::Dropped);
    assert_eq!(written.get(), 0);
    assert!(!Verdict::Dropped.goes_on());
    assert!(Verdict::Dropped.words().unwrap().0.contains("old figures stay"));
    // The owner says the new figures are right: now it is written, once.
    assert_eq!(guard.answered(&stopped, Answer::NewIsRight, write), Verdict::GoOnAnswer);
    assert_eq!(written.get(), 1);

    // A reading that goes on is written at once, once; the first reading too.
    assert_eq!(guard.keep(Some(&last), &one(16_000), write), Verdict::Go);
    assert_eq!(written.get(), 2);
    assert_eq!(guard.keep(None, &now, write), Verdict::First);
    assert_eq!(written.get(), 3);
    // An answer to a reading that did not stop writes nothing.
    assert_eq!(guard.answered(&Verdict::Go, Answer::NewIsRight, write), Verdict::Go);
    assert_eq!(written.get(), 3);
}
