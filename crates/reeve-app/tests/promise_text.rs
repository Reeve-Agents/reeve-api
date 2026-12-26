//! T-CT-750 (INC-10): one text for one person, sent by the owner's hands. The story is the one of
//! `INC-10-backlog.md`. Synthetic names, numbers and sums only.

mod common;

use common::Program;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

const DAY: u64 = 86_400;
/// Monday 1 March 2027, 09:00 in Jakarta.
const FIRST: u64 = 1_803_866_400;

/// Monday 1 March is day 1.
fn on_day(p: &Program, day: u64) {
    p.clock.store(FIRST + (day - 1) * DAY, Ordering::SeqCst);
}

/// People of the list get a number and a permission.
fn may_write(p: &Program, people: &[&str]) {
    for (n, k) in people.iter().enumerate() {
        p.post(
            &format!("/people/{k}"),
            json!({"phone": format!("0812-0000-01{n:02}")}),
        );
    }
    p.post(
        "/people-agreed",
        json!({"aliases": people, "how": "contract", "words": null}),
    );
}

fn owes(p: &Program, lines: &str) {
    let n = lines.lines().count();
    let done = p.post(
        "/promise-lines",
        json!({"text": lines, "kind": "service", "add": true}),
    );
    assert_eq!(done["added"], n, "{done}");
}

/// The five things of the story.
fn story() -> Program {
    let p = Program::new(false);
    p.set_up();
    on_day(&p, 1);
    owes(&p, "Rina Contoh, foto nikah, 1.500.000, 1\nBudi Contoh, sisa kursi trip, 350rb, 2\nKopi Tiga, video, 500rb, 3\nDewi Contoh, sewa Maret, 900rb, 5\nAndi Contoh, dua kotak kue, 170rb, 6");
    may_write(&p, &["K01", "K02", "K03", "K04", "K05"]);
    p
}

fn came_in(p: &Program, day: u64, came: &[&str]) {
    p.post(
        "/came-in",
        json!({"day": format!("2027-03-{day:02}"), "came": came}),
    );
}

fn text(p: &Program, person: &str) -> String {
    let made = p.post("/promise-text", json!({"person": person}));
    made["id"].as_str().unwrap().into()
}

fn open(p: &Program, id: &str) -> String {
    let opened = p.post(&format!("/hand/{id}/open"), json!({"again": false}));
    opened["link"].as_str().unwrap().into()
}

fn say(p: &Program, id: &str, answer: &str) {
    p.post(&format!("/hand/{id}/answer"), json!({ "answer": answer }));
}

fn send(p: &Program, person: &str) -> String {
    let id = text(p, person);
    open(p, &id);
    say(p, &id, "sent");
    id
}

fn came(p: &Program, promise: &str, amount: u64) {
    p.post(&format!("/promises/{promise}"), json!({ "came": amount }));
}

fn ready_for(p: &Program) -> Value {
    p.get("/promises")["texts"]["people"].clone()
}

#[test]
fn the_story_of_two_weeks_ends_with_its_figures() {
    let mut p = story();
    assert_eq!(p.get("/promises")["open"], 3_420_000);
    on_day(&p, 2);
    came_in(&p, 2, &[]);
    send(&p, "K01");
    on_day(&p, 3);
    p.post("/promises/promise-2", json!({"promised": "2027-03-06"}));
    on_day(&p, 4);
    came_in(&p, 4, &[]);
    assert_eq!(
        ready_for(&p),
        json!(["K03"]),
        "Rina rests, Budi named a day"
    );
    let kopi = text(&p, "K03");
    open(&p, &kopi);
    assert_eq!(p.get("/promises")["rows"][2]["text"]["state"], "opened");
    on_day(&p, 5);
    say(&p, &kopi, "sent");
    came(&p, "promise-1", 500_000);
    on_day(&p, 6);
    p.post(
        "/promises/promise-4",
        json!({"came": 900_000, "came_on": "2027-03-05"}),
    );
    p.refused("/promise-text", json!({"person": "K04"}));
    on_day(&p, 7);
    came_in(&p, 7, &["K02"]);
    send(&p, "K05");
    p.restart();
    on_day(&p, 8);
    p.post("/promises/promise-5", json!({"disputed": true}));
    on_day(&p, 10);
    p.post("/promises/promise-5", json!({"disputed": false}));
    came_in(&p, 10, &[]);
    send(&p, "K01");
    on_day(&p, 11);
    came(&p, "promise-3", 500_000);
    on_day(&p, 12);
    came(&p, "promise-1", 1_000_000);
    on_day(&p, 14);
    p.restart();
    assert_eq!(p.get("/promises")["open"], 170_000);
    // What came in after a text (T-DP-751), with the figures of the backlog.
    let view = p.get("/came-after");
    assert_eq!(
        (&view["came"], &view["after"]),
        (&json!(3_250_000), &json!(2_000_000))
    );
    assert_eq!(
        view["texts"],
        json!({"sent": 4, "ready": 0, "not_sent": 0, "not_known": 0})
    );
    assert_eq!(view["without_receipt"], 0);
    assert_eq!(
        view["after_text"],
        "Rp2,000,000 came in within 14 days after a message you sent."
    );
    let week = &view["weeks"][0];
    assert_eq!(
        (&week["came"], &week["after"], &week["sent"]),
        (&json!(1_750_000), &json!(500_000), &json!(3))
    );
    for t in [reeve_app::api::Tongue::En, reeve_app::api::Tongue::Id] {
        let (_, v) = p.call(reeve_app::web::Method::Get, "/came-after", t, Value::Null);
        let words = v.to_string().to_lowercase();
        assert!(
            !words.contains("karena") && !words.contains("because"),
            "{words}"
        );
    }
    // Budi never got a text.
    let hand = p.get("/hand");
    assert!(hand["messages"]
        .as_array()
        .unwrap()
        .iter()
        .all(|m| m["person"] != "K02"));
    let sent = |m: &&Value| m["state"] == "sent";
    assert_eq!(
        hand["messages"]
            .as_array()
            .unwrap()
            .iter()
            .filter(sent)
            .count(),
        4
    );
}

#[test]
fn two_things_are_one_text_and_only_the_last_one_waits() {
    let p = story();
    owes(
        &p,
        "Rina Contoh, album, 400rb, 2\nRina Contoh, cetak, 75rb, 20",
    );
    on_day(&p, 3);
    came_in(&p, 3, &[]);
    came(&p, "promise-1", 500_000);
    let made = p.post("/promise-text", json!({"person": "K01"}));
    // The print is due on the 20th and is not asked for.
    assert_eq!(
        made["text"],
        "Hello Rina Contoh, this is Kost Contoh. Not paid yet:\n- foto nikah: Rp1,000,000 left of Rp1,500,000, due 1 March 2027\n- album: Rp400,000, due 2 March 2027\nTogether Rp1,400,000. If you have already paid, please let us know. Thank you."
    );
    text(&p, "K01");
    let hand = p.get("/hand");
    assert_eq!(hand["messages"].as_array().unwrap().len(), 1);
    assert_eq!(p.get("/promises")["rows"][0]["text"]["state"], "ready");
}

#[test]
fn an_amount_that_is_not_on_the_list_a_link_and_a_number_are_held() {
    let p = story();
    on_day(&p, 2);
    came_in(&p, 2, &[]);
    for (words, why) in [
        (
            "Halo Rina, sisa foto Rp1.600.000 ya",
            "Rp1,600,000 is in the message",
        ),
        (
            "Halo Rina, sisa foto 1,6jt ya",
            "Rp1,600,000 is in the message",
        ),
        (
            "Halo Rina, sisa foto 15.000.000 ya",
            "Rp15,000,000 is in the message",
        ),
        (
            "Halo Rina, bayar di bayar-cepat.xyz ya",
            "There is a web address",
        ),
        ("Halo Rina, hubungi 081200000099 ya", "There is a number"),
        ("   ", "The message is empty"),
    ] {
        let (_, said) = p.refused("/promise-text", json!({"person": "K01", "text": words}));
        assert!(said.starts_with(why), "{words}: {said}");
    }
    let long = "a ".repeat(600);
    p.refused("/promise-text", json!({"person": "K01", "text": long}));
    let own = "Halo Kak Rina, sisa foto nikah 1,5jt ya. Ke rekening biasa.";
    let made = p.post("/promise-text", json!({"person": "K01", "text": own}));
    assert_eq!(made["text"], own);
    assert_eq!(p.get("/hand")["messages"].as_array().unwrap().len(), 1);
}

#[test]
fn br_033_no_answer_no_permission_and_no_night() {
    let p = Program::new(false);
    p.set_up();
    on_day(&p, 1);
    owes(&p, "Rina Contoh, foto, 1jt, 1");
    on_day(&p, 2);
    let (_, why) = p.refused("/promise-text", json!({"person": "K01"}));
    assert!(why.starts_with("First say what has come in"), "{why}");
    came_in(&p, 2, &[]);
    let (_, why) = p.refused("/promise-text", json!({"person": "K01"}));
    assert!(
        why.contains("permission") || why.contains("number"),
        "{why}"
    );
    may_write(&p, &["K01"]);
    let id = text(&p, "K01");
    p.clock.fetch_add(13 * 3_600, Ordering::SeqCst);
    p.refused(&format!("/hand/{id}/open"), json!({"again": false}));
    // The next morning the answer of yesterday is worth nothing, also for a text that is ready: it was for its day.
    on_day(&p, 3);
    let (_, why) = p.refused(&format!("/hand/{id}/open"), json!({"again": false}));
    assert!(why.contains("First say what has come in today"), "{why}");
    came_in(&p, 3, &[]);
    p.refused(&format!("/hand/{id}/open"), json!({"again": false}));
    let id = text(&p, "K01");
    assert!(open(&p, &id).starts_with("https://wa.me/6281200000100?text="));
}

#[test]
fn br_033_a_text_that_became_untrue_cannot_be_opened() {
    let changes = [
        json!({"came": 500_000}),
        json!({"came": 1_500_000}),
        json!({"given_up": true}),
        json!({"promised": "2027-03-09"}),
        json!({"amount": 1_400_000}),
        json!({"what": "album"}),
        json!({"due": "2027-02-28"}),
        json!({"person": "K02"}),
    ];
    for change in changes {
        let mut p = story();
        on_day(&p, 2);
        came_in(&p, 2, &[]);
        let id = text(&p, "K01");
        p.post("/promises/promise-1", change.clone());
        p.restart();
        let (_, why) = p.refused(&format!("/hand/{id}/open"), json!({"again": false}));
        let says = if change == json!({"came": 1_500_000}) {
            "Rina Contoh has paid."
        } else {
            "The list has changed"
        };
        assert!(why.starts_with(says), "{change}: {why}");
        let row = p.get("/hand")["messages"][0].clone();
        assert_eq!(
            (&row["can_open"], &row["why_not"]),
            (&json!(false), &json!(why))
        );
    }
}

#[test]
fn br_032_three_days_of_rest_after_opened_sent_and_not_known() {
    for answer in [None, Some("sent"), Some("not_sent"), Some("later")] {
        let mut p = story();
        on_day(&p, 2);
        came_in(&p, 2, &[]);
        let id = text(&p, "K01");
        open(&p, &id);
        if let Some(answer) = answer {
            say(&p, &id, answer);
        }
        let rests = matches!(answer, None | Some("sent"));
        p.restart();
        for day in [2, 4, 5] {
            on_day(&p, day);
            if day > 2 {
                came_in(&p, day, &[]);
            }
            let free = !rests || day == 5;
            assert_eq!(
                ready_for(&p).as_array().unwrap().contains(&json!("K01")),
                free,
                "{answer:?}, day {day}"
            );
            if !free {
                let (_, why) = p.refused("/promise-text", json!({"person": "K01"}));
                assert!(why.contains("less than three days ago"), "{why}");
            }
        }
        // What was opened once is never lost, only what never went out is replaced.
        text(&p, "K01");
        let hand = p.get("/hand");
        assert_eq!(hand["messages"].as_array().unwrap().len(), 2, "{answer:?}");
    }
}

#[test]
fn no_name_no_number_and_no_word_of_the_text_is_in_a_receipt() {
    let p = story();
    on_day(&p, 2);
    came_in(&p, 2, &[]);
    send(&p, "K01");
    let receipts = std::fs::read_to_string(p.folder.join("receipts.jsonl")).unwrap();
    for word in ["Rina", "81200000", "foto nikah", "wa.me"] {
        assert!(!receipts.contains(word), "{word}");
    }
}

#[test]
fn br_032_br_033_paused_there_is_no_question_no_text_and_no_link() {
    let mut p = story();
    on_day(&p, 2);
    came_in(&p, 2, &[]);
    let id = text(&p, "K01");
    on_day(&p, 3);
    assert!(p.get("/promises")["ask"].is_object());
    p.post("/pause", json!({"on": true}));
    p.restart();
    let all = p.get("/promises");
    assert_eq!(
        (&all["ask"], &all["texts"]["people"]),
        (&Value::Null, &json!([]))
    );
    let paused = "Everything is paused, so Reeve prepares no message.";
    assert_eq!(all["texts"]["why_not"], paused);
    // The old link, and a new text.
    let (_, why) = p.refused(&format!("/hand/{id}/open"), json!({"again": false}));
    assert!(why.starts_with("Everything is paused"), "{why}");
    assert_eq!(
        p.refused("/promise-text", json!({"person": "K01"})).1,
        paused
    );
    // Money can still be written down. After the pause the old text is not for this day.
    came(&p, "promise-2", 350_000);
    p.post("/pause", json!({"on": false, "owner_code": common::CODE}));
    came_in(&p, 3, &[]);
    let (_, why) = p.refused(&format!("/hand/{id}/open"), json!({"again": false}));
    assert!(why.starts_with("This message was for another day."), "{why}");
    let id = text(&p, "K01");
    open(&p, &id);
}

#[test]
fn a_business_in_indonesian_writes_in_indonesian() {
    let p = Program::new(false);
    p.post(
        "/setup",
        json!({"business_name": "Sari Foto", "language": "id", "owner_code": common::CODE}),
    );
    on_day(&p, 1);
    owes(&p, "Rina Contoh, foto nikah, 1.500.000, 1");
    may_write(&p, &["K01"]);
    on_day(&p, 2);
    came_in(&p, 2, &[]);
    let words = |p: &Program| p.post("/promise-text", json!({"person": "K01"}))["text"].clone();
    assert_eq!(words(&p), "Halo Rina Contoh, ini Sari Foto. Yang belum masuk: foto nikah, Rp1.500.000, jatuh tempo 1 Maret 2027. Kalau sudah ditransfer, mohon kabari ya. Terima kasih.");
    came(&p, "promise-1", 500_000);
    owes(&p, "Rina Contoh, album, 400rb, 1 Maret");
    assert_eq!(words(&p), "Halo Rina Contoh, ini Sari Foto. Yang belum masuk:\n- foto nikah: sisa Rp1.000.000 dari Rp1.500.000, jatuh tempo 1 Maret 2027\n- album: Rp400.000, jatuh tempo 1 Maret 2027\nTotalnya Rp1.400.000. Kalau sudah ditransfer, mohon kabari ya. Terima kasih.");
}

#[test]
fn a_disputed_thing_is_held_and_not_the_person() {
    let mut p = story();
    owes(&p, "Rina Contoh, album, 400rb, 1 Maret");
    on_day(&p, 2);
    came_in(&p, 2, &[]);
    let id = text(&p, "K01");
    let done = p.post("/promises/promise-1", json!({"disputed": true}));
    assert_eq!(
        done["message"],
        "No message names this until you decide. The message that was ready does not name it any more. Read it again."
    );
    p.restart();
    let hand = p.get("/hand")["messages"][0].clone();
    assert_eq!((&hand["id"], &hand["can_open"]), (&json!(id), &json!(true)));
    assert_eq!(
        hand["text"],
        "Hello Rina Contoh, this is Kost Contoh. Not paid yet: album, Rp400,000, due 1 March 2027. If you have already paid, please let us know. Thank you.\nThis is Kost Contoh. Reply STOP if you do not want more messages."
    );
    // The owner reads what is left out before the button, also when the text is made again.
    let left_out = "Rina Contoh says this is wrong: foto nikah. The message leaves it out.";
    let texts = p.get("/promises")["texts"].clone();
    assert_eq!(
        texts["left_out"],
        json!([{"person": "K01", "words": left_out}])
    );
    let made = p.post("/promise-text", json!({"person": "K01"}));
    assert_eq!(made["left_out"], left_out);
    // Also not in the owner's own words: its amount is not one of this text.
    p.refused(
        "/promise-text",
        json!({"person": "K01", "text": "Foto nikah Rp1.500.000 ya"}),
    );
    // Opened, and then the album is wrong too: it may be out, and that is said.
    let id = made["id"].as_str().unwrap();
    open(&p, id);
    let done = p.post("/promises/promise-6", json!({"disputed": true}));
    let said = done["message"].as_str().unwrap();
    assert!(said.ends_with("It may be out already."), "{said}");
    assert_eq!(p.get("/hand")["messages"][0]["state"], "opened");
    // No text that is still there names the photos.
    assert_eq!(p.get("/promises")["rows"][0]["text"], Value::Null);
}

#[test]
fn a_ready_text_about_nothing_else_goes_away_with_the_dispute() {
    let p = story();
    on_day(&p, 2);
    came_in(&p, 2, &[]);
    text(&p, "K01");
    p.post("/promises/promise-1", json!({"disputed": true}));
    assert_eq!(p.get("/hand")["messages"], json!([]));
    p.refused("/promise-text", json!({"person": "K01"}));
    p.post("/promises/promise-1", json!({"disputed": false}));
    text(&p, "K01");
}

#[test]
fn a_part_that_was_changed_in_the_file_is_not_counted_and_is_said() {
    let mut p = story();
    on_day(&p, 2);
    came_in(&p, 2, &[]);
    send(&p, "K01");
    came(&p, "promise-1", 500_000);
    came(&p, "promise-2", 350_000);
    p.off();
    let file = p.folder.join("state.json");
    // Somebody who also writes the right hash on the file gets past the start, not into the sum.
    let text = std::fs::read_to_string(&file).unwrap();
    let (label, state) = text.split_once('\n').unwrap();
    let mut label: Value = serde_json::from_str(label).unwrap();
    let old = r#""amount":500000,"day""#;
    assert_eq!(state.matches(old).count(), 1);
    let state = state.trim_end().replace(old, r#""amount":700000,"day""#);
    label["sha256"] = json!(reeve_receipts::sha256_hex(state.as_bytes()));
    std::fs::write(&file, format!("{label}\n{state}\n")).unwrap();
    p.restart();
    let view = p.get("/came-after");
    assert_eq!(
        (&view["came"], &view["after"]),
        (&json!(350_000), &json!(0))
    );
    assert_eq!(view["without_receipt"], 1);
}

#[test]
fn the_days_a_thing_is_disputed_do_not_count_as_open() {
    let mut p = story();
    on_day(&p, 3);
    p.post("/promises/promise-1", json!({"disputed": true}));
    p.restart();
    on_day(&p, 8);
    p.post("/promises/promise-1", json!({"disputed": false}));
    on_day(&p, 10);
    came(&p, "promise-1", 1_500_000);
    // Due on day 1 and paid on day 10, and five of these nine days were disputed.
    let days = p.get("/came-after")["before_first_text"].clone();
    assert_eq!(days, json!({"middle": 4, "things": 1}));
    // Paid while it is disputed: the money counts, the days do not.
    let p = story();
    on_day(&p, 4);
    p.post("/promises/promise-3", json!({"disputed": true}));
    on_day(&p, 12);
    came(&p, "promise-3", 500_000);
    let view = p.get("/came-after");
    assert_eq!(view["before_first_text"], json!({"middle": 1, "things": 1}));
    assert_eq!(view["came"], 500_000);
}

/// Too long for a link: the words say where to shorten it, and it is not at the button.
#[test]
fn a_text_too_long_for_a_link_says_to_make_it_again_with_fewer_words() {
    let p = story();
    on_day(&p, 2);
    came_in(&p, 2, &[]);
    let own = "\u{e9}".repeat(300);
    let (status, said) = p.call_post("/promise-text", json!({"person": "K01", "text": own}));
    assert_eq!(status, 422, "{said}");
    let words = said["error"]["message"].as_str().unwrap();
    assert!(words.contains("too long for a WhatsApp link") && words.contains("fewer words"), "{words}");
}

/// K01 owes Rp1.500.000 for a wedding photo, and Rp400.000 for an album.
fn two_things() -> Program {
    let p = story();
    owes(&p, "Rina Contoh, album, 400rb, 1");
    on_day(&p, 2);
    came_in(&p, 2, &[]);
    p
}

/// The owner's own words, as one sentence with `{}` in it.
fn own(p: &Program, words: &str, numbers: Value) -> (u16, Value) {
    let text = format!("Halo Kak Rina, mohon {words} ya. Terima kasih");
    let body = json!({"person": "K01", "text": text, "numbers": numbers});
    p.call_post("/promise-text", body)
}

#[test]
fn br_033_an_amount_in_any_way_of_writing_has_to_be_on_the_list() {
    let p = two_things();
    for words in [
        "bayar 900rb",
        "bayar 150 ribu",
        "bayar 150k",
        "bayar 150",
        "bayar 150000",
        "transfer 9999999",
        "transfer IDR 150000",
        "IDR 150000",
        "dua juta",
        "transfer dua juta",
        "seratus lima puluh ribu",
        "sejuta",
        "goceng",
        "Rp150 rb",
        "2 juta",
        "15jt",
        "1 juta 600",
        "1 juta 600 ribu",
        "2 juta lima ratus ribu",
        "1,5jt lebih 250",
        "2 x 750rb",
        "3 x 500rb",
        "1,5jt x 2",
        "1,5jt potong 10%",
        "DP 50% dari 1,5jt",
        "1.500.000 dan 400rb dan 50rb",
        "900 000",
        "total: 1600000",
        "９００rb",
        "9\u{200b}00rb",
        "9 ratus ribu",
        "one million",
    ] {
        let (status, said) = own(&p, words, json!({}));
        assert_eq!((status, &said["error"]["code"]), (422, &json!("not_accepted")), "{words}: {said}");
        let why = said["error"]["message"].as_str().unwrap();
        assert!(why.ends_with("is in the message and not on your list for this person."), "{words}: {why}");
    }
    for words in [
        "1500rb",
        "1500000",
        "bayar 1500000",
        "1,5jt",
        "1.500.000",
        "satu setengah juta",
        "1 juta 500",
        "1 juta 500 ribu",
        "sejuta setengah",
        "sisa 1,5jt",
        "transfer 400",
        "empat ratus ribu",
        "1900000",
        "1,9 juta, foto 1,5jt dan album 400k",
        "1,5jt paling lambat 5 Maret 2027 jam 10.30",
        "2 hari lagi, untuk 3 foto dan 12 cetak",
        "foto nikah dan album",
    ] {
        let (status, said) = own(&p, words, json!({}));
        assert_eq!(status, 200, "{words}: {said}");
    }
}

#[test]
fn br_033_a_bare_number_is_asked_about_once_and_is_kept_nowhere() {
    let p = two_things();
    let words = "1,5jt ke rekening BCA 1234567890, pesanan 4455";
    let ask = |numbers: Value| own(&p, words, numbers);
    let (status, said) = ask(json!({}));
    let question = json!({"code": "asked", "message": "Is 1234567890 an amount of money?", "next_step": "", "ask": "1234567890"});
    assert_eq!((status, &said["error"]), (422, &question));
    let (_, said) = ask(json!({"1234567890": false}));
    assert_eq!(said["error"]["ask"], "4455");
    // Money after all: held with the same words as any other amount.
    let (_, said) = ask(json!({"1234567890": true}));
    assert_eq!(said["error"]["code"], "not_accepted");
    assert_eq!(p.get("/hand")["messages"], json!([]));
    // A "no" for a number is no "no" for an amount.
    let (status, _) = own(&p, "bayar 150000", json!({"150000": false}));
    assert_eq!(status, 422);
    let (status, said) = ask(json!({"1234567890": false, "4455": false}));
    assert_eq!(status, 200, "{said}");
    // Not asked again at the button.
    open(&p, said["id"].as_str().unwrap());
    let receipts = std::fs::read_to_string(p.folder.join("receipts.jsonl")).unwrap();
    let receipts = common::without_hashes(&receipts);
    assert!(!receipts.contains("1234567890") && !receipts.contains("4455"));
}

#[test]
fn br_033_the_owners_own_name_for_a_thing_and_reeves_own_text_are_never_asked_about() {
    let p = story();
    owes(&p, "Rina Contoh, pesanan 4455 DP 50%, 400rb, 1");
    on_day(&p, 2);
    came_in(&p, 2, &[]);
    text(&p, "K01");
    let odd = [
        "kirim 150", "les 3 x", "2 x 500rb", "foto 1234567", "sisa 12", "total 45", "kue 100%",
        "DP 50%", "iPhone 13 pro 256", "nota 0012/III", "trip 5-7 maret", "sejuta bunga",
    ];
    for (n, what) in odd.iter().enumerate() {
        p.post("/promises", json!({"person": "K02", "what": what, "kind": "service", "amount": 10_000 + n, "due": "2027-03-01"}));
        text(&p, "K02");
    }
    let (status, said) = own(&p, "1,9jt untuk foto dan pesanan 4455 DP 50%", json!({}));
    assert_eq!(status, 200, "{said}");
}

#[test]
fn br_033_own_words_that_were_right_are_looked_at_again_at_the_button() {
    let p = two_things();
    let (status, made) = own(&p, "1,9jt", json!({}));
    assert_eq!(status, 200, "{made}");
    came(&p, "promise-1", 500_000);
    let id = made["id"].as_str().unwrap();
    let (_, why) = p.refused(&format!("/hand/{id}/open"), json!({"again": false}));
    assert!(why.starts_with("The list has changed"), "{why}");
    let (status, _) = own(&p, "1,9jt", json!({}));
    assert_eq!(status, 422);
}

/// Rina (K01) and Rina's office (K02) have one number, and both owe something since the day before.
fn one_number() -> Program {
    let p = Program::new(false);
    p.set_up();
    on_day(&p, 1);
    owes(
        &p,
        "Rina Umpama, foto, 1jt, 1\nKantor Umpama, album, 400rb, 1\nBudi Contoh, kue, 90rb, 1",
    );
    may_write(&p, &["K01", "K02", "K03"]);
    moves(&p, "K02", json!({"phone": "0812-0000-0100", "seen": true}));
    on_day(&p, 2);
    came_in(&p, 2, &[]);
    p
}

/// Changes a number or an email that is there already, after the owner saw the old and the new one.
fn moves(p: &Program, person: &str, to: Value) {
    let done = p.post(&format!("/people/{person}"), to);
    assert_eq!(done["check"], json!([]), "{done}");
    let agreed = json!({"aliases": [person], "how": "contract", "words": null});
    p.call_post("/people-agreed", agreed);
}

const RESTS: &str = "This number just got a message for Rina Umpama. The next one can go from Friday 5 March.";

/// Neither the list, nor a new text, nor the button lets a text go to this person.
fn rests(p: &Program, person: &str, why: &str) {
    assert!(!ready_for(p).as_array().unwrap().contains(&json!(person)));
    assert_eq!(p.refused("/promise-text", json!({"person": person})).1, why);
    let rows = p.get("/promises")["rows"].clone();
    let row = rows.as_array().unwrap().iter().find(|r| r["person"] == person);
    assert_eq!(row.unwrap()["waits"], why);
}

#[test]
fn br_032_the_rest_is_of_the_number_when_a_text_is_made() {
    let mut p = one_number();
    let id = text(&p, "K01");
    assert_eq!(ready_for(&p), json!(["K01", "K02", "K03"]), "nothing was opened yet");
    open(&p, &id);
    rests(&p, "K02", RESTS);
    say(&p, &id, "sent");
    p.restart();
    rests(&p, "K02", RESTS);
    let said = p.call(
        reeve_app::web::Method::Post,
        "/promise-text",
        reeve_app::api::Tongue::Id,
        json!({"person": "K02"}),
    );
    assert_eq!(
        said.1["error"]["message"],
        "Nomor ini baru dapat pesan untuk Rina Umpama. Berikutnya bisa mulai Jumat 5 Maret."
    );
    // Budi has another number. The person itself reads the words about itself, and no "waits".
    open(&p, &text(&p, "K03"));
    let (_, why) = p.refused("/promise-text", json!({"person": "K01"}));
    assert!(why.starts_with("A message to this person was opened"), "{why}");
    assert_eq!(p.get("/promises")["rows"][0]["waits"], Value::Null);
    for (day, free) in [(4, false), (5, true)] {
        on_day(&p, day);
        came_in(&p, day, &[]);
        assert_eq!(ready_for(&p).as_array().unwrap().contains(&json!("K02")), free);
    }
    // Two entries, two texts, never joined.
    let made = p.post("/promise-text", json!({"person": "K02"}));
    assert!(!made["text"].as_str().unwrap().contains("foto"));
}

#[test]
fn br_032_two_prepared_texts_to_one_number_cannot_both_go() {
    let mut p = one_number();
    let (one, two) = (text(&p, "K01"), text(&p, "K02"));
    open(&p, &one);
    for _ in 0..2 {
        for again in [false, true] {
            let press = p.refused(&format!("/hand/{two}/open"), json!({ "again": again }));
            assert_eq!(press.1, RESTS);
        }
        p.restart();
    }
    let row = p.get("/hand")["messages"][1].clone();
    assert_eq!((&row["can_open"], &row["why_not"]), (&json!(false), &json!(RESTS)));
    // The one that was opened can be opened again after its own question, as before.
    p.post(&format!("/hand/{one}/open"), json!({"again": true}));
    // It stayed here: the number has got nothing.
    say(&p, &one, "not_sent");
    open(&p, &two);
    let (_, why) = p.refused(&format!("/hand/{one}/open"), json!({"again": false}));
    assert!(why.starts_with("This number just got a message for Kantor Umpama."), "{why}");
}

#[test]
fn br_032_two_texts_to_one_person_cannot_both_go() {
    let p = one_number();
    let one = text(&p, "K01");
    open(&p, &one);
    say(&p, &one, "later");
    let two = text(&p, "K01");
    open(&p, &one);
    let (_, why) = p.refused(&format!("/hand/{two}/open"), json!({"again": false}));
    assert!(why.starts_with("A message to this person was opened"), "{why}");
}

#[test]
fn br_032_a_number_that_moves_to_another_entry_takes_its_rest_along() {
    let mut p = one_number();
    moves(&p, "K02", json!({"phone": "0812-0000-0200", "seen": true}));
    let ready = text(&p, "K02");
    open(&p, &text(&p, "K01"));
    // Another number: free, until it becomes one that rests.
    assert!(ready_for(&p).as_array().unwrap().contains(&json!("K02")));
    moves(&p, "K02", json!({"phone": "+62 812 0000 0100", "seen": true}));
    p.restart();
    rests(&p, "K02", RESTS);
    let press = p.refused(&format!("/hand/{ready}/open"), json!({"again": false}));
    assert_eq!(press.1, RESTS);
    // Rina gets a new number: she still rests, and so does the number she had.
    moves(&p, "K01", json!({"phone": "0812-0000-0300", "seen": true}));
    p.restart();
    rests(&p, "K02", RESTS);
    p.refused("/promise-text", json!({"person": "K01"}));
    let state = std::fs::read_to_string(p.folder.join("state.json")).unwrap();
    let kept = &state[state.find("\"messages\"").unwrap()..];
    let kept = &kept[..kept.find(']').unwrap()];
    assert!(!kept.contains("81200000100"), "the number is kept only as a code");
}

#[test]
fn br_032_the_same_email_is_the_same_person() {
    let p = one_number();
    moves(&p, "K02", json!({"phone": "0812-0000-0200", "email": "rina@example.test", "seen": true}));
    moves(&p, "K01", json!({"email": "rina@example.test", "seen": true}));
    open(&p, &text(&p, "K01"));
    let why = "Rina Umpama has the same number or email and just got a message. The next one can go from Friday 5 March.";
    rests(&p, "K02", why);
}

const STOP_LINE: &str = "This is Kost Contoh. Reply STOP if you do not want more messages.";

fn message(p: &Program, id: &str) -> Value {
    let all = p.get("/hand")["messages"].as_array().unwrap().clone();
    all.into_iter().find(|m| m["id"] == id).unwrap()
}

/// The first text to a new number names the business and says how to stop, before the press; the
/// number is greeted only when the owner says she sent it.
#[test]
fn the_first_text_to_a_new_number_has_the_words_about_how_to_stop_and_the_number_is_greeted_when_sent() {
    let p = story();
    on_day(&p, 2);
    came_in(&p, 2, &[]);
    let id = text(&p, "K01");
    let shown = message(&p, &id)["text"].as_str().unwrap().to_string();
    assert!(shown.ends_with(&format!("\n{STOP_LINE}")), "{shown}");
    // The link carries exactly the text the owner read.
    let link = open(&p, &id);
    assert!(link.contains(&reeve_url_text(&shown)), "{link}");
    // Opened is not sent: it is still a new number, and the text is the same.
    assert_eq!(message(&p, &id)["text"].as_str().unwrap(), shown);
    // Not sent: nothing changes either.
    say(&p, &id, "not_sent");
    on_day(&p, 3);
    came_in(&p, 3, &[]);
    let again = text(&p, "K01");
    assert!(message(&p, &again)["text"].as_str().unwrap().ends_with(STOP_LINE));
    open(&p, &again);
    say(&p, &again, "sent");
    // Sent: the number is not new any more. Days of rest, then a text without the words.
    on_day(&p, 7);
    came_in(&p, 7, &[]);
    let last = text(&p, "K01");
    let seen = message(&p, &last)["text"].as_str().unwrap().to_string();
    assert!(!seen.contains("STOP"), "{seen}");
    // The text that went stays as it went.
    assert!(message(&p, &again)["text"].as_str().unwrap().ends_with(STOP_LINE));
}

fn reeve_url_text(text: &str) -> String {
    text.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

/// The owner's own words get the line under them, and it is counted in the length.
#[test]
fn own_words_have_the_line_put_under_them_once_and_it_counts_in_the_length() {
    let p = story();
    on_day(&p, 2);
    came_in(&p, 2, &[]);
    let (status, said) = p.call_post(
        "/promise-text",
        json!({"person": "K01", "text": "Rina, mohon dibayar ya."}),
    );
    assert_eq!(status, 200, "{said}");
    let id = said["id"].as_str().unwrap().to_string();
    let shown = message(&p, &id)["text"].as_str().unwrap().to_string();
    assert_eq!(shown, format!("Rina, mohon dibayar ya.\n{STOP_LINE}"));
    // Given back as it is shown, the line is not put twice and not checked as the owner's.
    let (status, said) = p.call_post("/promise-text", json!({"person": "K01", "text": shown}));
    assert_eq!(status, 200, "{said}");
    let again = said["id"].as_str().unwrap().to_string();
    assert_eq!(message(&p, &again)["text"].as_str().unwrap(), format!("Rina, mohon dibayar ya.\n{STOP_LINE}"));
    // Words that fit a link alone and not with the line are refused where they are written.
    let long = format!("{}a", "a ".repeat(369));
    assert!(reeve_url_text(&long).len() <= 1_500);
    let (status, said) = p.call_post("/promise-text", json!({"person": "K01", "text": long}));
    assert_eq!(status, 422, "{said}");
    assert!(said["error"]["message"].as_str().unwrap().contains("too long for a WhatsApp link"), "{said}");
}
