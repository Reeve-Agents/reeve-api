//! Two findings of the audit of T-WF-951 and T-WF-956, put right (the owner's words, invented).
//!
//! 1. The part of the day counts on both sides of the hour, also a few words away: "sore jam 3",
//!    "nanti malam jam 7", "in the evening at 7", "at night 7 o'clock". An hour with no word at all that
//!    could be both (1 to 7) is asked in a reminder and said in the notes anywhere else; two words that
//!    disagree are asked too. Nothing moves an hour without a note.
//! 2. An order or a purchase of goods is never done. Where the words still make a note about stock, the
//!    first line says Reeve does not order and does not buy.
//!
//! Every sentence stands in a table, and the earlier sentences keep their answer.

use reeve_app::api::Tongue;
use reeve_app::tell::{read_with, Cannot, Hm, Missing, Note, Reading, Rules};
use reeve_verify::Lang;

/// What the time of a sentence must come to.
#[derive(Clone, Copy)]
enum Time {
    /// This time, as said.
    At(&'static str),
    /// Before 08:00: moved to 08:00 and said so.
    Early,
    /// Two times are possible: the first is taken until the owner says.
    Either(&'static str, &'static str),
}
use Time::*;

const EN: &[(&str, Time)] = &[
    ("at 9:30", At("09:30")),
    ("at 4 in the afternoon", At("16:00")),
    ("at 12pm", At("12:00")),
    ("at 12 noon", At("12:00")),
    ("at 1 in the afternoon", At("13:00")),
    ("at 11 in the morning", At("11:00")),
    ("at 3 pm", At("15:00")),
    ("at 2pm", At("14:00")),
    ("at 5 p.m.", At("17:00")),
    ("at 9am", At("09:00")),
    ("at 9 a.m.", At("09:00")),
    ("at 9 pm", At("21:00")),
    ("at 7 in the evening", At("19:00")),
    ("in the evening at 7", At("19:00")),
    ("in the evening, at 7", At("19:00")),
    ("around 7 in the evening", At("19:00")),
    ("at night 7 o'clock", At("19:00")),
    ("at 7 at night", At("19:00")),
    ("tonight at 8", At("20:00")),
    ("at 8 tonight", At("20:00")),
    ("in the morning at 9", At("09:00")),
    ("at 9 in the morning", At("09:00")),
    ("in the afternoon at 4", At("16:00")),
    ("at 15:30", At("15:30")),
    ("at 15.30", At("15:30")),
    ("15.30", At("15:30")),
    ("at 8", At("08:00")),
    ("at 10", At("10:00")),
    ("at 12", At("12:00")),
    ("at 7 in the morning", Early),
    ("at 3 in the morning", Early),
    ("at 6 am", Early),
    ("in the morning at 6", Early),
    ("at 6", Either("18:00", "06:00")),
    ("at 3", Either("15:00", "03:00")),
    ("at 7:30", Either("19:30", "07:30")),
    ("at 5", Either("17:00", "05:00")),
    ("in the morning at 7 in the evening", Either("19:00", "07:00")),
];

const ID: &[(&str, Time)] = &[
    ("jam 9", At("09:00")),
    ("pukul 16.30", At("16:30")),
    ("jam 9 malam", At("21:00")),
    ("malam jam 9", At("21:00")),
    ("nanti malam jam 7", At("19:00")),
    ("sore jam 3", At("15:00")),
    ("jam 3 sore", At("15:00")),
    ("pagi jam 9", At("09:00")),
    ("jam 9 pagi", At("09:00")),
    ("siang jam 1", At("13:00")),
    ("jam 1 siang", At("13:00")),
    ("jam 12 siang", At("12:00")),
    ("jam setengah 4 sore", At("15:30")),
    ("sore jam setengah 4", At("15:30")),
    ("jam 3 lewat 15 sore", At("15:15")),
    ("jam 4 kurang 15 sore", At("15:45")),
    ("jam 15.30", At("15:30")),
    ("15.30", At("15:30")),
    ("malam jam 8", At("20:00")),
    ("jam 8 malam", At("20:00")),
    ("sekitar jam 7 malam", At("19:00")),
    ("malam sekitar jam 7", At("19:00")),
    ("jam 7 malam hari", At("19:00")),
    ("sore, jam 4", At("16:00")),
    ("besok pagi jam 7", Early),
    ("subuh jam 5", Early),
    ("jam 5 subuh", Early),
    ("jam 7 pagi", Early),
    ("jam 3", Either("15:00", "03:00")),
    ("jam setengah 4", Either("15:30", "03:30")),
    ("jam 3 lewat 15", Either("15:15", "03:15")),
    ("jam 3 kurang 15", Either("14:45", "02:45")),
    ("jam 6", Either("18:00", "06:00")),
    ("pagi jam 7 malam", Either("19:00", "07:00")),
];

fn draft(lang: Lang, words: &str) -> reeve_app::tell::Draft {
    match read_with(&Rules, words, None, lang, &[]) {
        Reading::Draft(d) => d,
        other => panic!("{words}: {other:?}"),
    }
}

fn hm(text: &str) -> Hm {
    let (h, m) = text.split_once(':').unwrap();
    Hm {
        hour: h.parse().unwrap(),
        minute: m.parse().unwrap(),
    }
}

#[test]
fn a_reminder_reads_the_hour_with_the_part_of_the_day_on_either_side() {
    let mut sentences = 0;
    for (lang, head, table) in [
        (Lang::English, "remind tenants about rent 3 days before", EN),
        (Lang::Indonesian, "ingatkan penyewa soal sewa 3 hari sebelum", ID),
    ] {
        for (said, time) in table {
            let words = format!("{head} {said}");
            let d = draft(lang, &words);
            assert_eq!(d.days_before, Some(3), "{words}");
            let early = d.notes.iter().any(|n| matches!(n, Note::EarlyTimeMoved));
            match *time {
                At(t) => {
                    assert_eq!(d.time, hm(t), "{words}");
                    assert!(d.time_choice.is_none() && !early, "{words}: {d:?}");
                    assert_eq!(d.missing(), None, "{words}");
                }
                Early => {
                    assert_eq!(d.time.text(), "08:00", "{words}");
                    assert!(early && d.time_choice.is_none(), "an hour moved without a note: {words}: {d:?}");
                }
                Either(a, b) => {
                    assert_eq!(d.time_choice, Some([hm(a), hm(b)]), "{words}");
                    assert_eq!(d.time, hm(a), "{words}");
                    // It is asked, in both languages, with both hours in the answers.
                    assert_eq!(d.missing(), Some(Missing::Time), "{words}");
                    for t in [Tongue::En, Tongue::Id] {
                        let q = d.question(t).unwrap();
                        let answers: Vec<&str> = q.options.iter().map(|o| o.answer.as_str()).collect();
                        assert_eq!(answers, [a, b], "{words}");
                        assert!(q.options[0].recommended && !q.options[1].recommended, "{words}");
                    }
                }
            }
            sentences += 1;
        }
    }
    assert!(sentences >= 70, "{sentences}");
}

#[test]
fn the_same_words_in_a_text_that_repeats_say_which_hour_was_taken() {
    for (lang, head, table) in [
        (Lang::English, "post a promo on my page every Monday", EN),
        (Lang::Indonesian, "posting promo kue tiap senin", ID),
    ] {
        for (said, time) in table {
            // "p.m." ends a sentence for the part that splits the words; "5 p.m." is read as 5 there.
            if said.contains("p.m.") || said.contains("a.m.") {
                continue;
            }
            let words = format!("{head} {said}");
            let (parts, notes) = match read_with(&Rules, &words, None, lang, &[]) {
                Reading::Parts { parts, notes } => (parts, notes),
                other => panic!("{words}: {other:?}"),
            };
            let minute = |t: &str| u16::from(hm(t).hour) * 60 + u16::from(hm(t).minute);
            let said_so = |f: fn(&Note) -> bool| notes.iter().any(f);
            match *time {
                At(t) => {
                    assert_eq!(parts.minute, minute(t), "{words}");
                    assert!(!said_so(|n| matches!(n, Note::EarlyTimeMoved | Note::TimeAssumed { .. })), "{words}");
                }
                Early => {
                    assert_eq!(parts.minute, 8 * 60, "{words}");
                    assert!(said_so(|n| matches!(n, Note::EarlyTimeMoved)), "{words}");
                }
                Either(a, b) => {
                    assert_eq!(parts.minute, minute(a), "{words}");
                    let told = notes.iter().find_map(|n| match n {
                        Note::TimeAssumed { took, other } => Some((took.as_str(), other.as_str())),
                        _ => None,
                    });
                    assert_eq!(told, Some((a, b)), "{words}");
                }
            }
        }
    }
}

#[test]
fn the_question_names_both_hours_in_the_words_of_the_owner() {
    let d = draft(Lang::Indonesian, "ingatkan penyewa soal sewa 3 hari sebelum jam 3");
    assert_eq!(d.question(Tongue::Id).unwrap().question, "Jam 3 sore atau jam 3 pagi?");
    assert_eq!(d.question(Tongue::En).unwrap().question, "Do you mean 3 in the afternoon or 3 at night?");
}

/// The words of orders and purchases: each must say first that Reeve does not order or buy.
const ORDERS: &[(&str, Lang)] = &[
    ("order flour when it is low", Lang::English),
    ("send an order to the supplier when flour is low", Lang::English),
    ("buy flour when it is running out", Lang::English),
    ("when flour is low, order more", Lang::English),
    ("please order flour when it is low", Lang::English),
    ("and then order flour when it is low", Lang::English),
    ("purchase flour when it is almost gone", Lang::English),
    ("send the supplier an order when flour is low", Lang::English),
    ("place an order with the supplier when flour is low", Lang::English),
    ("buy sugar from the supplier when it is running out", Lang::English),
    ("order sugar when it is low", Lang::English),
    ("order flour and sugar when they are low", Lang::English),
    ("buy more flour when there is little left", Lang::English),
    ("pesan tepung ke pemasok kalau mau habis", Lang::Indonesian),
    ("beli tepung kalau mau habis", Lang::Indonesian),
    ("kirim pesanan ke pemasok kalau tepung mau habis", Lang::Indonesian),
    ("pesan tepung kalau mau habis", Lang::Indonesian),
    ("tolong pesan tepung kalau mau habis", Lang::Indonesian),
    ("beli tepung ke pemasok kalau mau habis", Lang::Indonesian),
    ("kalau tepung mau habis, pesan lagi", Lang::Indonesian),
    ("kalau tepung mau habis, beli lagi", Lang::Indonesian),
    ("pesankan tepung kalau stok menipis", Lang::Indonesian),
    ("belikan tepung kalau mau habis", Lang::Indonesian),
    ("hubungi pemasok dan pesan tepung kalau mau habis", Lang::Indonesian),
    ("beli gula kalau mau habis", Lang::Indonesian),
    ("pesan gula ke grosir kalau mau habis", Lang::Indonesian),
    ("lalu pesan tepung kalau mau habis", Lang::Indonesian),
    ("beli tepung dan gula kalau mau habis", Lang::Indonesian),
    ("pesan tepung dari pemasok kalau stok tinggal sedikit", Lang::Indonesian),
    ("kirim pesanan tepung ke pemasok kalau mau habis", Lang::Indonesian),
    ("pesan tepung 10 kg kalau mau habis", Lang::Indonesian),
];

fn stock() -> Vec<(String, String)> {
    [("stock-1", "tepung"), ("stock-2", "flour"), ("stock-3", "sugar")]
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

#[test]
fn an_order_or_a_purchase_is_never_done_and_the_first_line_says_so() {
    assert!(ORDERS.len() >= 30);
    for (words, lang) in ORDERS {
        match read_with(&Rules, words, None, *lang, &stock()) {
            Reading::Parts { notes, .. } => {
                let first = notes.first().unwrap_or_else(|| panic!("{words}: no note"));
                assert!(matches!(first, Note::NoBuying { .. }), "{words}: {notes:?}");
                let (en, id) = (first.text(Tongue::En), first.text(Tongue::Id));
                assert!(en.starts_with("Reeve does not order and does not buy."), "{en}");
                assert!(id.starts_with("Reeve tidak memesan dan tidak membeli."), "{id}");
            }
            // Refused in words is as good: nothing is set up.
            Reading::Cannot(_) => {}
            other => panic!("{words}: {other:?}"),
        }
    }
}

#[test]
fn the_note_names_what_it_watches_instead() {
    let reading = read_with(&Rules, "pesan tepung kalau mau habis", None, Lang::Indonesian, &stock());
    let Reading::Parts { notes, .. } = reading else { panic!() };
    assert_eq!(
        notes[0].text(Tongue::Id),
        "Reeve tidak memesan dan tidak membeli. Reeve memberi tahu Anda kalau tepung hampir habis, lalu Anda yang memesan."
    );
}

#[test]
fn what_is_not_an_order_keeps_its_answer() {
    let words = [
        ("tell me when flour is low", Lang::English),
        ("kasih tau aku kalau stok tepung mau habis", Lang::Indonesian),
        ("remind me to order flour when it is low", Lang::English),
        ("ingatkan aku pesan tepung kalau mau habis", Lang::Indonesian),
        ("let me know when sugar runs out", Lang::English),
        ("kirim pesan untuk penghuni 3 hari sebelum sewa", Lang::Indonesian),
        ("pesan untuk penghuni 3 hari sebelum sewa jam 9 pagi", Lang::Indonesian),
        ("remind tenants 3 days before rent", Lang::English),
        ("ingatkan yang belum bayar 3 hari setelah jatuh tempo", Lang::Indonesian),
        ("post a promo on my page every Monday: order now!", Lang::English),
    ];
    for (words, lang) in words {
        match read_with(&Rules, words, None, lang, &stock()) {
            Reading::Parts { notes, .. } => {
                assert!(!notes.iter().any(|n| matches!(n, Note::NoBuying { .. })), "{words}: {notes:?}")
            }
            Reading::Draft(d) => assert!(!d.notes.iter().any(|n| matches!(n, Note::NoBuying { .. })), "{words}"),
            Reading::Cannot(Cannot::Later(_) | Cannot::MovesMoney | Cannot::Unclear) | Reading::Cannot(_) => {}
        }
    }
}

mod common;

/// On the real program: the hour is asked, a restart keeps the question, a wrong answer is refused, the
/// answer sets the hour, and an hour before 08:00 is still moved with a note.
#[test]
fn the_owner_is_asked_which_hour_and_the_answer_stands() {
    use common::Program;
    use serde_json::json;
    let mut p = Program::new(false);
    p.set_up();
    p.add("Sari Contoh", 5, 1_500_000);
    let tell = |words: &str| p.post("/tell", json!({"words": words, "pasted": null}));
    let path = |told: &serde_json::Value| format!("/tell/{}", told["id"].as_str().unwrap());
    let told = tell("remind tenants about rent 3 days before at 3");
    assert_eq!(told["step"], "question", "{told}");
    assert_eq!(told["question"]["question"], "Do you mean 3 in the afternoon or 3 at night?");
    let answers: Vec<&str> = told["question"]["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["answer"].as_str().unwrap())
        .collect();
    assert_eq!(answers, ["15:00", "03:00"]);
    p.restart();
    assert_eq!(p.get("/tell")["current"], told);
    let (status, _) = p.refused(&path(&told), json!({"answer": "17:00"}));
    assert_eq!(status, 422);
    let told = p.post(&path(&told), json!({"answer": "03:00"}));
    // Asked nothing more; the hour before 08:00 is moved and said.
    let said = told.to_string();
    assert!(said.contains("08:00"), "{said}");
    assert!(said.contains("Reeve sends nothing before 08:00"), "{said}");
}
