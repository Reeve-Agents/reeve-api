//! T-WF-956: every word of a post or a notice has a place. The text of a post is only the phrase
//! right after the word for posting. What is left over is never in the text and never dropped in
//! silence: it is named in a note, or, when a second day or date is left, Reeve asks. The tests
//! take the rule, not a list: each good sentence gets each of about forty tails, and the text must
//! never hold a word of the tail. All names and texts are invented.

mod common;

use common::Program;
use reeve_app::parts::When;
use reeve_app::tell::{read_with, Cannot, Doubt, Note, Reading, Rules};
use reeve_verify::Lang;
use serde_json::{json, Value};

fn read(words: &str, app: Lang) -> Reading {
    read_with(&Rules, words, None, app, &[])
}

/// A good sentence, and whether its words end in the text itself (then a tail with no border of
/// its own cannot be told from more text, and is not tried).
struct Good {
    words: &'static str,
    ends_in_text: bool,
}

const fn g(words: &'static str, ends_in_text: bool) -> Good {
    Good {
        words,
        ends_in_text,
    }
}

const POSTS: &[Good] = &[
    g("post our cake promo on my page every Monday", false),
    g("every Friday at 5pm put weekend special on the page", false),
    g("every Monday post fresh bread", true),
    g("please post new menu every Thursday", false),
    g("posting promo kue tiap senin", false),
    g("tolong posting menu baru tiap jumat jam 9 pagi", false),
    g("tiap senin posting roti hangat", true),
    g("unggah promo kue di halaman tiap rabu", false),
    g("posting stok kue tiap tanggal 25", false),
];

const NOTICES: &[Good] = &[
    g("remind me every Friday to count the cash", true),
    g("ingatkan aku tiap jumat buat cek kas", true),
    g("every Monday at 9am tell me to check the oven", true),
    g("ingatkan aku tiap tanggal 25 buat bayar sewa", true),
];

/// Tails that start with a border of their own: a joiner, a comma, a colon, a full stop, another
/// verb, a word for the owner, a number.
const BORDERED: &[&str] = &[
    " and turn off the rent reminder",
    " and also remind me to pay the power bill",
    ", secret: our cost is 5000",
    ": secret",
    ". blorp zzz",
    " and blorp zzz",
    " but only quickly",
    " plus Dewi Contoh",
    " don't forget the rent",
    " or maybe not",
    " 5000 pieces",
    " for me",
    " remind me to sweep",
    " send flyers",
    " check the drawer",
    " when it rains",
    " dan matikan pengingat sewa",
    " jangan lupa ingetin aku bayar listrik",
    ", rahasia: modal cuma 5000",
    " sama siapin draft gaji tiap tanggal 26",
    " dan gula pasir",
    " dan blorp zzz",
    " tapi cuma sebentar",
    " atau tidak",
    " 5000 biji",
    " buat aku",
    " ingatkan aku bayar sewa",
    " kirim brosur",
    " cek laci",
    " kalau hujan",
    ", tiap sabtu cek kas",
    " dan tiap sabtu juga",
];

/// Tails with no border at all: they can only follow the day, the time or the place.
const PLAIN: &[&str] = &[
    " blorp zzz",
    " Dewi Contoh",
    " fireworks",
    " sugar bowl",
    " 5000",
    " lunch",
    " rahasia dapur",
    " kembang api",
];

const WITH_DAYS: &[&str] = &[
    ", every Saturday sweep the floor",
    " every Saturday",
    ", tiap sabtu sapu lantai",
    " dan tiap sabtu",
];

/// The words of a tail that matter: not the small words and joiners that only link.
fn content(tail: &str) -> Vec<String> {
    const SMALL: &[&str] = &[
        "and", "also", "plus", "or", "but", "dan", "sama", "atau", "tapi", "juga", "untuk", "for",
        "the", "to", "buat", "when", "kalau", "me", "aku", "jangan", "lupa", "don't", "forget",
        "if", "while", "sambil",
    ];
    tail.split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .filter(|w| !SMALL.contains(&w.as_str()))
        .collect()
}

fn lang_of(words: &str) -> Lang {
    // The app speaks English; the words decide the language of the texts.
    let _ = words;
    Lang::English
}

fn text_of(reading: &Reading) -> String {
    match reading {
        Reading::Parts { parts, .. } => parts.what.message().to_lowercase(),
        other => panic!("{other:?}"),
    }
}

fn notes_of(reading: &Reading) -> &[Note] {
    match reading {
        Reading::Parts { notes, .. } => notes,
        other => panic!("{other:?}"),
    }
}

/// What the notes say was left, in words.
fn named(notes: &[Note]) -> String {
    notes
        .iter()
        .filter_map(|n| match n {
            Note::Unused { words, .. } => Some(words.to_lowercase()),
            Note::SecondWish { left } => Some(left.to_lowercase()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn when_of(reading: &Reading) -> When {
    match reading {
        Reading::Parts { parts, .. } => parts.when.clone(),
        other => panic!("{other:?}"),
    }
}

/// The tail is never in the text, the day is the sentence's own, and each word of the tail is
/// named in a note, or Reeve asks and its guess is a sentence that reads clean.
fn check(good: &Good, tail: &str, soft: bool) {
    let words = format!("{}{tail}", good.words);
    let alone = read(good.words, lang_of(&words));
    let got = read(&words, lang_of(&words));
    match &got {
        Reading::Cannot(Cannot::AskText { guess, .. }) => {
            let again = read(guess, lang_of(guess));
            let Reading::Parts { notes, .. } = &again else {
                panic!("{words}: the guess {guess:?} reads as {again:?}");
            };
            assert!(
                named(notes).is_empty(),
                "{words}: the guess {guess:?} leaves words over"
            );
            assert_eq!(when_of(&again), when_of(&alone), "{words}: {guess:?}");
        }
        Reading::Parts { .. } => {
            assert_eq!(when_of(&got), when_of(&alone), "{words}: the day moved");
            let text = text_of(&got);
            let in_text: Vec<&str> = text
                .split(|c: char| !c.is_alphanumeric() && c != '\'')
                .collect();
            let said = named(notes_of(&got));
            // A word for the owner is never in a post, also when it is a small word.
            for w in tail.split_whitespace() {
                let w = w
                    .trim_matches(|c: char| !c.is_alphanumeric())
                    .to_lowercase();
                assert!(
                    !["me", "aku", "saya"].contains(&w.as_str()) || !in_text.contains(&w.as_str()),
                    "{words}: {w:?} is in the text {text:?}"
                );
            }
            for w in content(tail) {
                if soft && in_text.contains(&w.as_str()) {
                    continue;
                }
                assert!(
                    !in_text.contains(&w.as_str()),
                    "{words}: {w:?} is in the text {text:?}"
                );
                assert!(said.contains(&w), "{words}: {w:?} is not named: {said:?}");
            }
        }
        other => panic!("{words}: {other:?}"),
    }
}

#[test]
fn no_word_of_a_tail_is_in_the_text_of_a_post_and_each_tail_is_named_or_asked_about() {
    let mut tried = 0;
    for good in POSTS {
        let all = BORDERED
            .iter()
            .chain(WITH_DAYS)
            .chain(PLAIN.iter().filter(|_| !good.ends_in_text));
        for tail in all {
            check(good, tail, false);
            tried += 1;
        }
    }
    assert!(tried >= 300, "{tried}");
}

#[test]
fn a_notice_to_the_owner_loses_no_word_either() {
    let mut tried = 0;
    for good in NOTICES {
        // Its own words may be kept, and they are all kept: nothing is dropped in silence.
        for tail in BORDERED.iter().chain(WITH_DAYS) {
            let words = format!("{}{tail}", good.words);
            let got = read(&words, Lang::English);
            tried += 1;
            match &got {
                Reading::Cannot(Cannot::AskText { guess, .. }) => {
                    assert!(
                        matches!(read(guess, Lang::English), Reading::Parts { .. }),
                        "{words}: {guess:?}"
                    );
                }
                Reading::Parts { .. } => {
                    let text = text_of(&got);
                    let said = named(notes_of(&got));
                    for w in content(tail) {
                        assert!(
                            text.contains(&w) || said.contains(&w),
                            "{words}: {w:?} is nowhere: {text:?} {said:?}"
                        );
                    }
                }
                other => panic!("{words}: {other:?}"),
            }
        }
    }
    assert!(tried >= 100, "{tried}");
}

/// The sentences of the first trial on the real program.
#[test]
fn the_ten_sentences_of_the_trial() {
    let post = |words: &str| read(words, Lang::Indonesian);
    let asks = |words: &str, why: Doubt| match post(words) {
        Reading::Cannot(Cannot::AskText { why: got, guess }) => {
            assert_eq!(got, why, "{words}");
            guess
        }
        other => panic!("{words}: {other:?}"),
    };
    // A second day with no verb of its own: nothing is set up, and the guess is the first.
    let guess = asks("tiap senin posting promo kue, juga jumat", Doubt::TwoDays);
    assert_eq!(guess, "posting promo kue tiap senin");
    let guess = asks(
        "posting promo kue tiap senin dan tiap jumat",
        Doubt::TwoDays,
    );
    assert_eq!(guess, "posting promo kue tiap senin");

    // A wish of its own, with its own verb: the post is set up, the rest is a wish to say again.
    for (words, text, left) in [
        (
            "posting promo kue tiap senin jangan lupa ingetin aku bayar listrik",
            "Promo kue.",
            "ingetin aku bayar listrik",
        ),
        (
            "tolong posting promo kue tiap senin sama siapin draft gaji tiap tanggal 25",
            "Promo kue.",
            "siapin draft gaji tiap tanggal 25",
        ),
        (
            "posting promo kue tiap senin dan matikan pengingat sewa",
            "Promo kue.",
            "matikan pengingat sewa",
        ),
    ] {
        let got = post(words);
        assert!(text_of(&got).starts_with(&text.to_lowercase()), "{words}");
        assert!(
            notes_of(&got)
                .iter()
                .any(|n| matches!(n, Note::SecondWish { left: l } if l == left)),
            "{words}: {:?}",
            notes_of(&got)
        );
    }

    // A secret and its number: not in the post, and quoted back.
    let got = post("posting menu baru tiap senin, rahasia: modal kue cuma 5000");
    assert!(text_of(&got).starts_with("menu baru."), "{}", text_of(&got));
    assert!(!text_of(&got).contains("rahasia") && !text_of(&got).contains("5000"));
    assert!(notes_of(&got).iter().any(
        |n| matches!(n, Note::Unused { words, .. } if words == "rahasia modal kue cuma 5000")
    ));

    // The first of the table: Monday only, and Friday is a wish to say again.
    let got = post("tiap senin posting promo kue, tiap jumat cek kas");
    assert_eq!(
        text_of(&got),
        "promo kue. mampir dan lihat sendiri! (dibuat dengan bantuan ai)"
    );
    assert!(matches!(when_of(&got), When::Weekly { on } if on.len() == 1));
    assert!(notes_of(&got)
        .iter()
        .any(|n| matches!(n, Note::SecondWish { left } if left == "tiap jumat cek kas")));

    // A joiner and one more word: not in the text, and quoted back.
    let got = post("tiap senin posting promo kue dan roti");
    assert!(text_of(&got).starts_with("promo kue."), "{}", text_of(&got));
    assert!(notes_of(&got)
        .iter()
        .any(|n| matches!(n, Note::Unused { words, .. } if words == "dan roti")));

    // Nothing to post: Reeve asks, with its guess.
    let guess = asks("post every Monday", Doubt::Empty);
    assert_eq!(guess, "post something new at our shop every Monday");
    let guess = asks(
        "put a post on my page every Monday about cakes",
        Doubt::Empty,
    );
    assert_eq!(guess, "put about cakes every Monday");
    // A phrase that sits after the day is a guess too.
    let guess = asks("posting tiap senin promo kue", Doubt::Empty);
    assert_eq!(guess, "posting promo kue tiap senin");

    // A notice keeps its own number.
    let got = post("ingatkan aku tiap jumat modal kue cuma 5000");
    assert!(text_of(&got).contains("5000"), "{}", text_of(&got));
    // Two days for one notice.
    let guess = asks(
        "ingatkan aku tiap senin soal oven tiap jumat soal kas",
        Doubt::TwoDays,
    );
    assert_eq!(guess, "ingatkan aku soal oven tiap senin");
}

#[test]
fn the_words_that_belong_to_the_post_still_make_it() {
    for (words, want) in [
        ("post our cake promo on my page every Monday", "cake promo."),
        (
            "post a promo for my cakes on my page every Monday",
            "promo for my cakes.",
        ),
        (
            "every Friday at 5pm post our weekend special on the page",
            "weekend special.",
        ),
        ("post promo on Fridays", "promo."),
        ("posting promo kue tiap senin dan kamis", "promo kue."),
    ] {
        let got = read(words, Lang::English);
        assert!(
            text_of(&got).starts_with(want),
            "{words}: {}",
            text_of(&got)
        );
        assert!(
            named(notes_of(&got)).is_empty(),
            "{words}: {:?}",
            notes_of(&got)
        );
    }
}

/// The guess is one press away on the real program, and it makes a proposal.
#[test]
fn the_guess_is_one_press_away() {
    let program = Program::new(true);
    program.set_up();
    let tell = |words: &str| program.post("/tell", json!({"words": words, "pasted": null}));
    let told = tell("tiap senin posting promo kue, juga jumat");
    assert_eq!(told["step"], "not_possible", "{told:#}");
    let guess = "posting promo kue tiap senin";
    assert!(
        told["message"].as_str().unwrap().contains(guess),
        "{told:#}"
    );
    assert_eq!(program.get("/tell")["rest"], Value::Null);
    // Dropped, the guess waits as words for the box, also over a restart.
    let id = told["id"].as_str().unwrap().to_string();
    program.post(&format!("/tell/{id}"), json!({"drop": true}));
    assert_eq!(program.get("/tell")["rest"], guess);
    let mut program = program;
    program.restart();
    assert_eq!(program.get("/tell")["rest"], guess);
    let again = program.post("/tell", json!({"words": guess, "pasted": null}));
    assert_eq!(again["step"], "proposal", "{again:#}");
    assert_eq!(program.get("/tell")["rest"], Value::Null);
}
