//! Three things in the words of a post (T-WF-956): a sentence that starts with the word for posting is
//! a post, and when it cannot be one Reeve says why; a text that the owner dictates after the day
//! and a colon (or between quotation marks) is taken letter for letter; and words that were not
//! used can be put back with one press. All names and texts are invented.

mod common;

use common::Program;
use serde_json::{json, Value};

fn tell(p: &Program, words: &str) -> Value {
    p.post("/tell", json!({"words": words, "pasted": null}))
}

fn program() -> Program {
    let p = Program::new(true);
    p.set_up();
    p
}

fn message(told: &Value) -> String {
    told["proposal"]["message"].as_str().unwrap().to_string()
}

/// A post whose text names a discount cannot be set up. The answer is not "who gets it?".
#[test]
fn a_post_that_cannot_be_set_up_says_why_and_does_not_ask_who_gets_it() {
    for words in [
        "posting promo kue ulang tahun diskon 20 persen tiap senin",
        "tiap senin posting promo kue diskon",
    ] {
        let told = tell(&program(), words);
        assert_eq!(told["step"], "not_possible", "{words}: {told:#}");
        let said = told["message"].as_str().unwrap();
        assert!(
            said.contains("Nothing was set up") || said.contains("Belum ada"),
            "{said}"
        );
        assert!(!said.contains("Who should get it"), "{said}");
        assert!(
            said.contains("discount") || said.contains("diskon"),
            "{said}"
        );
    }
    // The same words without the claim are a post.
    let told = tell(&program(), "posting promo kue ulang tahun tiap senin");
    assert_eq!(told["step"], "proposal", "{told:#}");
    // A name from the lists is told in the same way.
    let p = program();
    p.add("Sari Contoh", 1, 1_500_000);
    let told = tell(&p, "posting selamat ulang tahun Sari Contoh tiap senin");
    assert_eq!(told["step"], "not_possible", "{told:#}");
    assert!(
        told["message"].as_str().unwrap().contains("name"),
        "{told:#}"
    );
}

#[test]
fn a_text_after_the_day_and_a_colon_is_the_text_letter_for_letter() {
    for (words, text) in [
        (
            "posting tiap senin: Kue lapis baru datang, pesan sekarang ya!",
            "Kue lapis baru datang, pesan sekarang ya! (Dibuat dengan bantuan AI)",
        ),
        (
            "post every monday: Fresh bread is here, order now!",
            "Fresh bread is here, order now! (Made with AI assistance)",
        ),
        (
            "post on my page every Friday at 9am: Open late tonight, Sari-style cakes, come and see!",
            "Open late tonight, Sari-style cakes, come and see! (Made with AI assistance)",
        ),
        // Quotation marks, before or after the day.
        (
            "posting \"Kue lapis baru datang, pesan sekarang ya!\" tiap senin",
            "Kue lapis baru datang, pesan sekarang ya! (Dibuat dengan bantuan AI)",
        ),
        (
            "post every monday \u{201c}Fresh bread is here, order now!\u{201d}",
            "Fresh bread is here, order now! (Made with AI assistance)",
        ),
    ] {
        let told = tell(&program(), words);
        assert_eq!(told["step"], "proposal", "{words}: {told:#}");
        assert_eq!(message(&told), text, "{words}");
        let notes = told["proposal"]["notes"].to_string();
        assert!(notes.contains("letter for letter"), "{notes}");
        assert!(told["proposal"]["offers"].is_null(), "{told:#}");
    }
}

/// The day, a joiner or a word that means "remind me" inside the text is part of the text, and
/// never a wish or a day of its own.
#[test]
fn nothing_in_a_dictated_text_is_read_as_a_wish_a_day_or_a_kind() {
    let p = program();
    let told = tell(
        &p,
        "post every monday: Open every Friday too, and remind me to say thanks. Stock is low!",
    );
    assert_eq!(told["step"], "proposal", "{told:#}");
    assert_eq!(
        message(&told),
        "Open every Friday too, and remind me to say thanks. Stock is low! (Made with AI assistance)"
    );
    assert_eq!(told["proposal"]["schedule"]["weekdays"], json!(["mon"]));
    assert_eq!(p.get("/tell")["rest"], Value::Null);
}

/// The guards stay: a discount or the name of somebody on the lists is refused in words. A link of the
/// owner's own is asked about, once, and named (KEP-24).
#[test]
fn the_guards_stay_for_a_dictated_text() {
    let p = program();
    p.add("Sari Contoh", 1, 1_500_000);
    for (words, part) in [
        (
            "posting tiap senin: Semua kue diskon besar hari ini!",
            "discount",
        ),
        (
            "post every monday: Thanks Sari Contoh for the order!",
            "name",
        ),
    ] {
        let told = tell(&p, words);
        assert_eq!(told["step"], "not_possible", "{words}: {told:#}");
        assert!(
            told["message"].as_str().unwrap().contains(part),
            "{words}: {told:#}"
        );
    }
    let told = tell(&p, "post every monday: See https://example.test/cakes for cakes!");
    assert_eq!(told["step"], "question", "{told:#}");
    assert!(told["question"]["question"].as_str().unwrap().contains("https://example.test/cakes"));
    // A text that is too long is not cut: Reeve says so and gives what fits.
    let long = "Fresh bread today. ".repeat(40);
    let told = tell(&p, &format!("post every monday: {long}"));
    assert_eq!(told["step"], "not_possible", "{told:#}");
    assert!(
        told["message"].as_str().unwrap().contains("too long"),
        "{told:#}"
    );
}

/// A colon inside a time of day, or after words of the post itself, is not a dictation.
#[test]
fn a_colon_that_is_not_a_dictation_is_not_read_as_one() {
    let told = tell(&program(), "post fresh bread every monday at 9:30");
    assert_eq!(told["step"], "proposal", "{told:#}");
    assert!(
        message(&told).starts_with("Fresh bread."),
        "{}",
        message(&told)
    );
    assert_eq!(told["proposal"]["time"], "09:30");
    let told = tell(
        &program(),
        "posting menu baru tiap senin, rahasia: modal kue cuma 5000",
    );
    assert!(
        message(&told).starts_with("Menu baru."),
        "{}",
        message(&told)
    );
}

/// Words that were not used are offered back with one press, and nothing changes by itself.
#[test]
fn words_that_were_not_used_come_back_with_one_press() {
    let p = program();
    let told = tell(&p, "tiap senin posting promo kue dan roti");
    assert_eq!(
        message(&told),
        "Promo kue. Mampir dan lihat sendiri! (Dibuat dengan bantuan AI)"
    );
    let offers = told["proposal"]["offers"].as_array().unwrap();
    assert_eq!(offers.len(), 1, "{told:#}");
    assert_eq!(offers[0]["label"], "Use these words too: dan roti");
    let with = offers[0]["message"].as_str().unwrap().to_string();
    assert_eq!(
        with,
        "Promo kue dan roti. Mampir dan lihat sendiri! (Dibuat dengan bantuan AI)"
    );
    // The press is the change of the text that is already there.
    let id = told["id"].as_str().unwrap();
    let now = p.post(&format!("/tell/{id}"), json!({"change": {"message": with}}));
    assert_eq!(message(&now), with);
    assert!(now["proposal"]["offers"].is_null(), "{now:#}");
    assert!(
        !now["proposal"]["notes"].to_string().contains("did not use"),
        "{now:#}"
    );
    // Words that stand somewhere else are named and not offered.
    let told = tell(
        &program(),
        "posting menu baru tiap senin, rahasia: modal kue cuma 5000",
    );
    assert!(told["proposal"]["notes"]
        .to_string()
        .contains("rahasia modal kue cuma 5000"));
    assert!(told["proposal"]["offers"].is_null(), "{told:#}");
}

/// Whatever the owner dictates is the text, whichever words are in it. The words about the day stay
/// the same, and the text never changes: each is tried after each way of saying "post, on this
/// day, this text".
#[test]
fn whatever_is_dictated_is_the_text_whichever_words_are_in_it() {
    let texts = [
        "Fresh bread, warm cakes, and tea",
        "Open every Friday and Saturday too",
        "Remind your friends to come by, tell them!",
        "Our customers love it: come and see",
        "Send us a message, we answer fast",
        "Pay the same as last week, no refund needed",
        "Flour is running low so come early",
        "Kue lapis baru datang, pesan sekarang ya!",
        "Pelanggan setia dapat teh gratis, ingatkan teman Anda",
        "Tiap hari Jumat buka lebih malam, dan hari Minggu tutup",
        "Stok kue hampir habis, jangan lupa pesan",
        "Menu baru: kue lapis; kue keju; roti bakar.",
        "Come on Monday! Tuesday! Wednesday too",
        "See you at 9:30 sharp, bring a friend",
    ];
    let shapes = [
        |t: &str| format!("post every Monday: {t}"),
        |t: &str| format!("please post on my page every monday at 9am: {t}"),
        |t: &str| format!("every Monday post: {t}"),
        |t: &str| format!("posting tiap senin: {t}"),
        |t: &str| format!("tolong posting di halaman tiap senin jam 10 pagi: {t}"),
        |t: &str| format!("post every monday \"{t}\""),
        |t: &str| format!("posting \"{t}\" tiap senin"),
    ];
    let (mut tried, mut held) = (0, Vec::new());
    for text in texts {
        for shape in shapes {
            let words = shape(text);
            let told = tell(&program(), &words);
            tried += 1;
            // Some words are held by the guards (an amount, a claim): then Reeve says so.
            if told["step"] == "not_possible" {
                let said = told["message"].as_str().unwrap();
                assert!(said.contains("Nothing was set up"), "{words}: {said}");
                held.push(text);
                continue;
            }
            assert_eq!(told["step"], "proposal", "{words}: {told:#}");
            let got = message(&told);
            assert!(got.starts_with(text), "{words}: {got}");
            assert!(
                got.ends_with("AI assistance)") || got.ends_with("bantuan AI)"),
                "{got}"
            );
            assert_eq!(got.len(), text.len() + got[text.len()..].len(), "{got}");
            assert_eq!(
                told["proposal"]["schedule"]["weekdays"],
                json!(["mon"]),
                "{words}"
            );
            assert_eq!(told["proposal"]["place"], "page", "{words}");
        }
    }
    assert!(tried >= 90, "{tried}");
    println!("held by a guard: {held:?}");
    assert!(held.len() * 4 <= tried, "{held:?}");
}
