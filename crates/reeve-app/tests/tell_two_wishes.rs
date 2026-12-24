//! T-WF-956: two wishes in one sentence. Each part with its own verb is a wish of its own. The
//! first is set up from its own words only, and the note says what was left, in the owner's own
//! words. A part with no verb of its own ("and Thursday") stays with the wish before it. A private
//! note never ends up on the public page. Every name and text is invented.

use reeve_app::api::Tongue;
use reeve_app::parts::{Weekday, When, Whom};
use reeve_app::tell::{read_with, Cannot, Note, Reading, Rules};
use reeve_verify::Lang;

/// The six kinds of wish, in each language, each with its own day or date or days.
const EN: [(&str, &str); 6] = [
    ("post", "post our cake promo on my page every Monday"),
    ("notice", "remind me every Friday to count the cash"),
    (
        "draft",
        "prepare the salary draft on the 25th of every month",
    ),
    ("stock", "tell me when flour is running low"),
    (
        "before",
        "remind my tenants three days before the rent is due",
    ),
    ("after", "remind my tenants a week after the rent was due"),
];
const ID: [(&str, &str); 6] = [
    ("post", "posting promo kue tiap senin"),
    ("notice", "ingatkan aku tiap jumat buat cek kas"),
    ("draft", "siapin draft gaji tiap tanggal 25"),
    ("stock", "kasih tau aku kalau stok tepung mau habis"),
    ("before", "ingatkan penyewa 3 hari sebelum sewa jatuh tempo"),
    ("after", "ingatkan penyewa 3 hari setelah sewa jatuh tempo"),
];

fn stock() -> Vec<(String, String)> {
    vec![
        ("stock-1".into(), "tepung".into()),
        ("stock-2".into(), "flour".into()),
    ]
}

fn read(words: &str, app: Lang) -> Reading {
    read_with(&Rules, words, None, app, &stock())
}

fn left(reading: &Reading) -> Option<String> {
    let notes = match reading {
        Reading::Draft(d) => &d.notes,
        Reading::Parts { notes, .. } => notes,
        Reading::Cannot(_) => return None,
    };
    notes.iter().find_map(|n| match n {
        Note::SecondWish { left } => Some(left.clone()),
        _ => None,
    })
}

/// The same reading without the note about what was left.
fn without_note(mut reading: Reading) -> Reading {
    match &mut reading {
        Reading::Draft(d) => d.notes.retain(|n| !matches!(n, Note::SecondWish { .. })),
        Reading::Parts { notes, .. } => notes.retain(|n| !matches!(n, Note::SecondWish { .. })),
        Reading::Cannot(_) => {}
    }
    reading
}

#[test]
fn two_wishes_of_any_two_kinds_in_both_orders_set_up_the_first_and_name_the_second() {
    // Eighteen ordered pairs of kinds, each in each language, each with its own joiner.
    let pairs = [
        (0, 1),
        (1, 0),
        (0, 2),
        (2, 0),
        (0, 3),
        (3, 0),
        (1, 2),
        (2, 1),
        (1, 3),
        (3, 1),
        (4, 0),
        (0, 4),
        (5, 1),
        (1, 5),
        (2, 3),
        (3, 2),
        (4, 3),
        (5, 0),
    ];
    let joiners = [
        ([" and ", " then ", " also ", ", "], &EN),
        ([" dan ", ", terus ", " lalu ", " sekalian "], &ID),
    ];
    let mut tried = 0;
    for (joined, list) in joiners {
        for (n, (a, b)) in pairs.iter().enumerate() {
            let (first, second) = (list[*a].1, list[*b].1);
            let words = format!("{first}{}{second}", joined[n % joined.len()]);
            let got = read(&words, Lang::English);
            // What the first says alone, and a note with the second in the owner's own words.
            assert_eq!(
                without_note(got.clone()),
                read(first, Lang::English),
                "{words}"
            );
            assert_eq!(left(&got).as_deref(), Some(second), "{words}");
            tried += 1;
        }
    }
    assert_eq!(tried, 36);
}

#[test]
fn a_private_note_never_ends_up_on_the_public_page() {
    for (words, from) in [
        (
            "posting promo kue tiap senin dan ingatkan aku tiap jumat buat cek kas",
            "Promo kue.",
        ),
        (
            "ingatkan aku tiap jumat buat cek kas, terus posting promo kue tiap senin",
            "Pengingat: cek kas.",
        ),
        (
            "post our cake promo every monday and remind me every friday to count the cash",
            "Cake promo.",
        ),
    ] {
        let Reading::Parts { parts, notes } = read(words, Lang::English) else {
            panic!("{words}")
        };
        assert!(
            parts.what.message().starts_with(from),
            "{words}: {}",
            parts.what.message()
        );
        for private in ["cek kas", "count", "cash"] {
            if parts.whom == Whom::Page {
                assert!(!parts.what.message().contains(private), "{words}");
            }
        }
        // One day only: its own.
        match parts.when {
            When::Weekly { on } => assert_eq!(on.len(), 1, "{words}"),
            other => panic!("{words}: {other:?}"),
        }
        assert!(
            notes.iter().any(|n| matches!(n, Note::SecondWish { .. })),
            "{words}"
        );
    }
}

#[test]
fn the_note_names_what_was_left_in_the_owners_words_in_both_languages() {
    let got = read(
        "post our cake promo every monday and remind me every friday to count the cash",
        Lang::English,
    );
    let Reading::Parts { notes, .. } = got else {
        panic!()
    };
    let note = notes
        .iter()
        .find(|n| matches!(n, Note::SecondWish { .. }))
        .unwrap();
    assert_eq!(
        note.text(Tongue::En),
        "Your words hold more than one wish. I set up only the first. Tell me again: remind me every friday to count the cash"
    );
    assert!(note
        .text(Tongue::Id)
        .contains("Sampaikan lagi: remind me every friday"));
}

#[test]
fn a_first_wish_without_a_day_of_its_own_beside_one_with_a_day_asks_and_sets_up_nothing() {
    for words in [
        "post our cake promo and remind me every Friday to count the cash",
        "posting promo kue dan ingatkan aku tiap jumat buat cek kas",
        "siapin draft gaji, terus kasih tau aku tiap senin buat cek kas",
    ] {
        assert_eq!(
            read(words, Lang::English),
            Reading::Cannot(Cannot::TwoWishes),
            "{words}"
        );
    }
    let why = Cannot::TwoWishes;
    assert!(why.message(Tongue::En).contains("Nothing was set up"));
    assert!(why.message(Tongue::Id).contains("Belum ada yang disiapkan"));
}

fn one(words: &str) -> (When, String) {
    match read(words, Lang::English) {
        Reading::Parts { parts, notes } => {
            assert!(
                !notes.iter().any(|n| matches!(n, Note::SecondWish { .. })),
                "{words}: {notes:?}"
            );
            let message = parts.what.message().to_string();
            (parts.when, message)
        }
        other => panic!("{words}: {other:?}"),
    }
}

#[test]
fn a_part_with_no_verb_of_its_own_stays_with_the_wish_before_it() {
    let days = |when: When| match when {
        When::Weekly { on } => on,
        other => panic!("{other:?}"),
    };
    let (when, text) = one("posting promo kue tiap senin dan kamis");
    assert_eq!(days(when), [Weekday::Mon, Weekday::Thu].into());
    assert!(text.starts_with("Promo kue."), "{text}");
    let (_, text) = one("ingatkan aku tiap jumat buat cek kas dan stok");
    assert!(text.starts_with("Pengingat: cek kas dan stok."), "{text}");
    // The text of a post stops at a joiner: what follows is never in it, and is named.
    let (_, text) = one("tiap senin posting promo kue dan roti");
    assert!(text.starts_with("Promo kue."), "{text}");
    assert!(!text.contains("roti"), "{text}");
    let (when, _) = one("post our cake promo on my page every Monday and Thursday");
    assert_eq!(days(when), [Weekday::Mon, Weekday::Thu].into());
    let (_, text) = one("remind me every Friday to count the cash and the stock");
    assert!(
        text.starts_with("Reminder: count the cash and the stock."),
        "{text}"
    );
    let (_, text) = one("every Monday post cakes and bread on my page");
    assert!(text.starts_with("Cakes."), "{text}");
    assert!(!text.contains("bread"), "{text}");
    let (when, _) = one("post a promo on my page every Monday, Thursday and Friday");
    assert_eq!(days(when).len(), 3);
    // Two things that run low are one wish.
    let (when, _) = one("tell me when flour and sugar are running low");
    assert!(matches!(when, When::Low { .. }));
    let (when, _) = one("kasih tau aku kalau tepung dan gula mau habis");
    assert!(matches!(when, When::Low { .. }));
}

#[test]
fn the_text_keeps_the_owners_words_between_the_first_and_the_last_that_matter() {
    for (words, want) in [
        (
            "tell me every Sunday to count the cash",
            "Reminder: count the cash.",
        ),
        (
            "ingatkan aku tiap jumat buat cek kas dan stok",
            "Pengingat: cek kas dan stok.",
        ),
        (
            "remind me every Monday to call the baker about flour",
            "Reminder: call the baker about flour.",
        ),
        (
            "remind me every Monday at 9am to check the oven",
            "Reminder: check the oven.",
        ),
    ] {
        let Reading::Parts { parts, .. } = read(words, Lang::English) else {
            panic!("{words}")
        };
        assert!(
            parts.what.message().starts_with(want),
            "{words}: {}",
            parts.what.message()
        );
    }
}

#[test]
fn the_words_of_a_text_follow_the_language_of_the_owner_not_the_business() {
    // Indonesian words, English business: all in Indonesian, the AI line too.
    let Reading::Parts { parts, .. } = read("posting promo kue tiap senin", Lang::English) else {
        panic!()
    };
    assert_eq!(
        parts.what.message(),
        "Promo kue. Mampir dan lihat sendiri! (Dibuat dengan bantuan AI)"
    );
    let Reading::Parts { parts, .. } = read("ingatkan aku tiap jumat buat cek kas", Lang::English)
    else {
        panic!()
    };
    assert_eq!(
        parts.what.message(),
        "Pengingat: cek kas. (Dibuat dengan bantuan AI)"
    );
    // English words, Indonesian business: all in English.
    let Reading::Parts { parts, .. } = read(
        "post our cake promo on my page every Monday",
        Lang::Indonesian,
    ) else {
        panic!()
    };
    assert_eq!(
        parts.what.message(),
        "Cake promo. Come and see us! (Made with AI assistance)"
    );
    // Words that show no language: the language of the business.
    let Reading::Parts { parts, .. } = read("post promo every Monday", Lang::Indonesian) else {
        panic!()
    };
    assert!(
        parts.what.message().contains("(Dibuat dengan bantuan AI)")
            || parts.what.message().contains("(Made with AI")
    );
}

#[test]
fn what_belongs_to_the_first_wish_goes_with_it_when_there_is_a_second() {
    // "and Thursday" is the first wish's own, also when a second wish follows.
    for words in [
        "posting promo kue tiap senin dan kamis, terus ingatkan aku tiap jumat buat cek kas",
        "post our cake promo on my page every Monday and Thursday, then remind me every Friday to count the cash",
    ] {
        let Reading::Parts { parts, notes } = read(words, Lang::English) else {
            panic!("{words}")
        };
        let When::Weekly { on } = parts.when else { panic!("{words}") };
        assert_eq!(on, [Weekday::Mon, Weekday::Thu].into(), "{words}");
        assert_eq!(parts.whom, Whom::Page, "{words}");
        assert!(notes.iter().any(|n| matches!(n, Note::SecondWish { .. })), "{words}");
    }
    // Two things that run low are one wish, also when each has its own words.
    for words in [
        "tell me when flour is running low and sugar is running low",
        "kasih tau aku kalau tepung mau habis dan gula mau habis",
    ] {
        let Reading::Parts { parts, notes } = read(words, Lang::English) else {
            panic!("{words}")
        };
        assert!(matches!(parts.when, When::Low { .. }), "{words}");
        assert!(
            !notes.iter().any(|n| matches!(n, Note::SecondWish { .. })),
            "{words}: {notes:?}"
        );
    }
    // The day and the time inside the words are not part of the text.
    let Reading::Parts { parts, .. } = read(
        "post a promo for our new cakes every Monday at 9am on my page for lunch",
        Lang::English,
    ) else {
        panic!()
    };
    let text = parts.what.message().to_lowercase();
    assert!(
        !text.contains("monday") && !text.contains("every") && !text.contains("9"),
        "{text}"
    );
    assert!(text.starts_with("promo for our new cakes"), "{text}");
}
