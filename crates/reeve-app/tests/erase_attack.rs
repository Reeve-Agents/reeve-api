//! T-VF-751 style attack on "erase one customer" (T-PL-969). The tests that run hold today. The
//! ignored ones are faults found: each says what is wrong, and runs again once it is fixed. All names,
//! numbers and addresses are invented.

mod common;

use common::{Program, CODE};
use reeve_app::backup_file::TEST_COST;
use reeve_app::backup_restore::restore;
use reeve_app::chat::Channel;
use reeve_app::core::Options;
use reeve_app::erase::end_before_finish;
use reeve_app::tell::Rules;
use reeve_receipts::{verify, Entry};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

const DAY: u64 = 86_400;
/// Monday 1 March 2027, 09:00 in Jakarta.
const FIRST: u64 = 1_803_866_400;
const NAME: &str = "Sari Contoh";
const PHONE: &str = "+62 812-0000-0001";
const EMAIL: &str = "sari@example.test";
const WORDS: &str = "Bisa tolong kirim ulang rincian tagihan kost kamar nomor tiga bulan Februari ke nomor saya yang baru ya terima kasih banyak";

type Files = BTreeMap<String, Vec<u8>>;

fn files(p: &Program) -> Files {
    let all = std::fs::read_dir(&p.folder).unwrap();
    all.map(|e| e.unwrap())
        .filter(|e| e.path().is_file())
        .map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            (name, std::fs::read(e.path()).unwrap())
        })
        .collect()
}

/// Which files hold the name, the number in any form, the email or ten words of the chat.
fn found(p: &Program) -> Vec<(String, String)> {
    let mut needles: Vec<String> = [
        "sari",
        "81200000001",
        "812-0000-0001",
        "812 0000 0001",
        EMAIL,
    ]
    .map(String::from)
    .into();
    let words: Vec<&str> = WORDS.split_whitespace().collect();
    needles.extend(words.windows(10).map(|w| w.join(" ").to_lowercase()));
    let mut hits = Vec::new();
    for (file, bytes) in files(p) {
        let text = String::from_utf8_lossy(&bytes).to_lowercase();
        for needle in &needles {
            if text.contains(needle.as_str()) {
                hits.push((file.clone(), needle.clone()));
            }
        }
    }
    hits
}

fn state(p: &Program) -> String {
    std::fs::read_to_string(p.folder.join("state.json")).unwrap()
}

/// The chain holds from the first receipt to the last, and nothing is said to be broken.
fn adds_up(p: &Program) {
    let text = std::fs::read_to_string(p.folder.join("receipts.jsonl")).unwrap();
    let entries: Vec<Entry> = text
        .lines()
        .map(|l| Entry::from_value(serde_json::from_str(l).unwrap()).unwrap())
        .collect();
    verify(&entries).unwrap();
    let status = p.get("/status");
    assert_eq!(status["mode"], "running", "{status}");
}

fn add(p: &Program, name: &str, phone: Option<&str>, email: Option<&str>) -> String {
    let new = json!({"name": name, "due_day": 1, "amount": 1_500_000, "phone": phone,
        "email": email, "agreed": {"how": "said_so", "words": null}});
    p.post("/people", new)["alias"].as_str().unwrap().into()
}

/// An approved reminder for these two, with a number and an email each.
fn shop(second: &str) -> Program {
    let p = Program::new(true);
    p.set_up();
    add(&p, NAME, Some(PHONE), Some(EMAIL));
    add(
        &p,
        second,
        Some("+62 812-0000-0002"),
        Some("budi@example.test"),
    );
    let words = "remind my tenants three days before the rent is due";
    let told = p.post("/tell", json!({"words": words, "pasted": null}));
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    p.post(&path, json!({"this_is_it": true}));
    let card = p.only("approve_automation");
    p.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
    p
}

fn run_card(p: &Program) -> Value {
    for _ in 0..40 {
        if let Some(c) = p.open().into_iter().find(|c| c["kind"] == "send_messages") {
            return c;
        }
        p.post("/practice/skip", json!({"to": "next_event"}));
    }
    panic!("no run")
}

/// Both owe on 1 March and it is 2 March.
fn owing(second: &str) -> Program {
    let p = Program::new(true);
    p.set_up();
    p.clock.store(FIRST, Ordering::SeqCst);
    let lines = format!("{NAME}, foto nikah, 1.500.000, 1\n{second}, sisa trip, 350rb, 1");
    p.post(
        "/promise-lines",
        json!({"text": lines, "kind": "service", "add": true}),
    );
    for (k, number, email) in [
        ("K01", PHONE, EMAIL),
        ("K02", "+62 812-0000-0002", "budi@example.test"),
    ] {
        let body = json!({"phone": number, "email": email, "seen": true});
        p.post(&format!("/people/{k}"), body);
    }
    p.post(
        "/people-agreed",
        json!({"aliases": ["K01", "K02"], "how": "contract", "words": null}),
    );
    p.clock.store(FIRST + DAY, Ordering::SeqCst);
    p.post("/came-in", json!({"day": "2027-03-02", "came": []}));
    p
}

fn came_in_full(p: &Program, who: &str) {
    for row in p.get("/promises")["rows"].as_array().unwrap().clone() {
        if row["person"] == who {
            let path = format!("/promises/{}", row["id"].as_str().unwrap());
            p.post(&path, json!({"came": row["open"]}));
        }
    }
}

fn erase(p: &Program, alias: &str) {
    p.post(&format!("/erase/{alias}"), json!({"owner_code": CODE}));
}

fn row(p: &Program, alias: &str) -> Option<Value> {
    let rows = p.get("/people")["people"].as_array().unwrap().clone();
    rows.into_iter().find(|r| r["alias"] == alias)
}

/// Puts the seam back, also when a test fails.
struct Seam;

impl Drop for Seam {
    fn drop(&mut self) {
        end_before_finish(false);
    }
}

/// The erase ends without a word at each place where it writes. What is on the disk then is put
/// together from the files before, between and after. At the next start Reeve runs, the person is
/// either there whole (and can be erased) or gone, and then no file holds them.
#[test]
fn whatever_write_the_program_ends_at_the_erase_is_finished_or_done_again() {
    let mut p = shop("Budi Contoh");
    p.wait(5 * DAY);
    p.says("K01", WORDS);
    let before = files(&p);
    let seam = Seam;
    end_before_finish(true);
    erase(&p, "K01");
    drop(seam);
    let step = files(&p);
    p.restart();
    let after = files(&p);
    let with = |base: &Files, more: &[(&str, &Files, &str)]| -> Files {
        let mut all = base.clone();
        for (name, from, file) in more {
            all.insert((*name).to_string(), from[*file].clone());
        }
        all
    };
    const STATE: &str = "state.json";
    const CHAT: &str = "mock-chat.jsonl";
    let receipts = with(&before, &[("receipts.jsonl", &step, "receipts.jsonl")]);
    let next = with(&receipts, &[("state.next", &step, STATE)]);
    let mut half_chat = step.clone();
    let chat = &after[CHAT];
    half_chat.insert("mock-chat.jsonl.erasing".into(), chat[..chat.len() / 2].to_vec());
    let cuts: [(&str, Files); 8] = [
        ("receipts written, state not", receipts.clone()),
        ("the new state written beside", next.clone()),
        (
            "the old state copied beside",
            with(&next, &[("state.previous.next", &before, STATE)]),
        ),
        (
            "the old state named previous",
            with(&next, &[("state.previous.json", &before, STATE)]),
        ),
        ("the step saved", step.clone()),
        ("the chat written beside", half_chat),
        ("the chat done", with(&step, &[(CHAT, &after, CHAT)])),
        (
            "the last save half done",
            with(
                &step,
                &[
                    (CHAT, &after, CHAT),
                    ("state.next", &after, STATE),
                    ("state.previous.next", &step, STATE),
                ],
            ),
        ),
    ];
    for (place, disk) in cuts {
        p.off();
        for name in files(&p).keys() {
            std::fs::remove_file(p.folder.join(name)).unwrap();
        }
        for (name, bytes) in &disk {
            std::fs::write(p.folder.join(name), bytes).unwrap();
        }
        p.restart();
        p.tick();
        adds_up(&p);
        if row(&p, "K01").is_some() {
            erase(&p, "K01");
        }
        // One more save, as the next minute would make: nothing left beside stays for ever.
        for amount in [1_600_000, 1_500_000] {
            p.post("/people/K02", json!({"amount": amount, "seen": true}));
        }
        let mut hits = found(&p);
        // A half written file of a save that never ended holds only what the new one would.
        hits.retain(|(f, _)| f != "mock-chat.jsonl.erasing");
        assert_eq!(hits, Vec::new(), "{place}");
        assert!(row(&p, "K02").is_some(), "{place}");
        adds_up(&p);
    }
}

/// The STOP of an erased person holds for every way the same number or email comes back.
#[test]
fn a_stop_holds_however_the_same_person_is_written_down_again() {
    let mut p = shop("Budi Contoh");
    p.says("K01", "STOP");
    // A new number after the STOP: both are theirs.
    let body = json!({"phone": "+62 812-0000-0009", "seen": true});
    p.post("/people/K01", body);
    assert_eq!(row(&p, "K01").unwrap()["phone"], "0812-0000-0009");
    erase(&p, "K01");
    let stopped = |p: &Program, alias: &str| row(p, alias).unwrap()["stopped"] == true;
    let by_new = add(&p, "Dewi Contoh", Some("0812 0000 0009"), None);
    let by_old = add(&p, "Rina Contoh", Some("62-812-0000-0001"), None);
    let by_email = add(&p, "Tono Contoh", None, Some("SARI@Example.TEST"));
    for alias in [&by_new, &by_old, &by_email] {
        assert!(stopped(&p, alias), "{alias}: {}", p.get("/people"));
    }
    assert!(!stopped(&p, "K02"));
    // A number that is added to somebody later is the same number.
    let late = add(&p, "Wati Contoh", None, None);
    assert!(!stopped(&p, &late));
    let body = json!({"phone": PHONE, "seen": true});
    p.post(&format!("/people/{late}"), body);
    p.restart();
    assert!(stopped(&p, &late), "{}", p.get("/people"));
    // And nothing reaches any of them.
    p.wait(10 * DAY);
    for alias in [&by_new, &by_old, &by_email, &late] {
        assert_eq!(p.thread(alias), Vec::new(), "{alias}");
    }
    adds_up(&p);
}

#[test]
fn somebody_who_comes_back_gets_nothing_of_the_old_one() {
    let mut p = owing("Budi Contoh");
    p.says("K01", WORDS);
    let text = p.post("/promise-text", json!({"person": "K01"}));
    let id = text["id"].as_str().unwrap().to_string();
    p.post(&format!("/hand/{id}/open"), json!({"again": true}));
    p.post(&format!("/hand/{id}/answer"), json!({"answer": "sent"}));
    // While something of theirs is still to come in, they are not erased.
    let (status, said) = p.call_post("/erase/K01", json!({"owner_code": CODE}));
    assert_eq!(status, 409, "{said}");
    came_in_full(&p, "K01");
    for body in [json!({}), json!({"owner_code": "000000"})] {
        let (status, said) = p.call_post("/erase/K01", body);
        assert_eq!(status, 403, "{said}");
    }
    erase(&p, "K01");
    // What was said to be sent stays as a fact, without its words.
    for m in p.get("/hand")["messages"].as_array().unwrap() {
        let greets = m["text"].as_str().unwrap().contains("Hello");
        assert!(m["person"] != "K01" || !greets, "{m}");
    }
    let new = add(&p, NAME, Some(PHONE), Some(EMAIL));
    assert_ne!(new, "K01");
    assert_eq!(row(&p, &new).unwrap()["stopped"], false);
    assert_eq!(p.thread(&new), Vec::new());
    let hand = p.get("/hand");
    let theirs = |v: &Value| v["messages"].as_array().unwrap().clone();
    assert!(theirs(&hand).iter().all(|m| m["person"] != new), "{hand}");
    let rows = p.get("/promises");
    let all = rows["rows"].as_array().unwrap().iter();
    let closed = rows["closed"].as_array().unwrap().iter();
    for one in all.chain(closed) {
        assert_ne!(one["person"], new.as_str(), "{one}");
        if one["person"] == "K01" {
            assert!(!one["name"].as_str().unwrap().contains("Sari"), "{one}");
        }
    }
}

#[test]
fn their_number_in_somebody_elses_line_goes_in_the_usual_ways_of_typing_it() {
    for what in [
        "wa 0812-0000-0001",
        "+62 812 0000 0001",
        "(0812) 0000.0001",
        "nomor 081200000001 ya",
    ] {
        let p = owing("Budi Contoh");
        p.post(
            "/promises",
            json!({"person": "K02", "what": what, "kind": "service", "amount": 1_000,
                "due": "2027-03-10"}),
        );
        came_in_full(&p, "K01");
        erase(&p, "K01");
        assert!(!state(&p).contains(what), "{what}");
        assert_eq!(found(&p), Vec::new(), "{what}");
    }
}

#[test]
fn somebody_with_nearly_the_same_number_is_not_touched() {
    let mut p = shop("Budi Contoh");
    p.says("K02", "Nomor saya 0812-0000-0002, bukan yang lain ya");
    let was = row(&p, "K02").unwrap();
    let said = p.thread("K02");
    erase(&p, "K01");
    assert_eq!(row(&p, "K02").unwrap(), was);
    assert_eq!(p.thread("K02"), said);
    assert!(state(&p).contains("0812-0000-0002"));
}

#[test]
fn the_receipts_add_up_and_the_figures_stay() {
    let p = owing("Budi Contoh");
    came_in_full(&p, "K01");
    let month = |p: &Program| p.get("/month/2027-03").to_string();
    let sums = |p: &Program| {
        let v = p.get("/promises");
        (v["open"].clone(), v["late"].clone(), v["people"].clone())
    };
    let receipts = |p: &Program| {
        std::fs::read_to_string(p.folder.join("receipts.jsonl")).unwrap()
    };
    let (was_month, was_sums, was_receipts) = (month(&p), sums(&p), receipts(&p));
    erase(&p, "K01");
    assert_eq!(sums(&p), was_sums);
    let now = month(&p).replace("K01", NAME);
    let figures = |t: &str| -> Vec<String> {
        let parts = t.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','));
        let all = parts.filter(|w| w.len() > 4).map(String::from);
        all.collect()
    };
    assert_eq!(figures(&now), figures(&was_month));
    // What was written before is as it was: receipts are only added.
    assert!(receipts(&p).starts_with(&was_receipts));
    assert!(receipts(&p).contains("person_erased"));
    adds_up(&p);
}

#[test]
fn erasing_while_a_message_waits_its_ten_minutes_takes_it_back() {
    let p = shop("Budi Contoh");
    let card = run_card(&p);
    p.decide(&card, json!({"answer": "send"}));
    erase(&p, "K01");
    p.wait(3_600);
    assert_eq!(p.thread("K01"), Vec::new());
    assert_eq!(p.thread("K02").len(), 1, "{:?}", p.thread("K02"));
    assert_eq!(found(&p), Vec::new());
    adds_up(&p);
}

#[test]
fn erasing_while_a_run_asks_leaves_the_others_on_the_card() {
    let p = shop("Budi Contoh");
    run_card(&p);
    erase(&p, "K01");
    let card = run_card(&p);
    assert!(!card.to_string().contains("K01"), "{card:#}");
    p.decide(&card, json!({"answer": "send"}));
    p.wait(3_600);
    assert_eq!(p.thread("K01"), Vec::new());
    assert_eq!(p.thread("K02").len(), 1, "{:?}", p.thread("K02"));
    assert_eq!(found(&p), Vec::new());
}

#[test]
fn erasing_while_a_text_by_hand_is_open_takes_it_away() {
    let mut p = owing("Budi Contoh");
    p.restart_by(Channel::by_hand());
    let text = p.post("/promise-text", json!({"person": "K01"}));
    let id = text["id"].as_str().unwrap().to_string();
    p.post(&format!("/hand/{id}/open"), json!({"again": true}));
    came_in_full(&p, "K01");
    erase(&p, "K01");
    for (path, body) in [
        ("open", json!({"again": true})),
        ("answer", json!({"answer": "sent"})),
        ("email", json!({})),
    ] {
        let (status, said) = p.call_post(&format!("/hand/{id}/{path}"), body);
        assert_ne!(status, 200, "{path}: {said}");
    }
    let hand = p.get("/hand").to_string();
    assert!(!hand.contains("812-0000-0001") && !hand.contains("Sari"), "{hand}");
    p.restart();
    assert_eq!(found(&p), Vec::new());
    adds_up(&p);
}

// ---- faults found ----

#[test]
#[ignore = "fault: practice-mail.jsonl is not cleaned, it keeps the name, the address and the text"]
fn no_practice_mail_to_them_is_left() {
    let p = owing("Budi Contoh");
    p.post("/people/K01", json!({"way": "email"}));
    let text = p.post("/promise-text", json!({"person": "K01"}));
    let id = text["id"].as_str().unwrap().to_string();
    p.post(&format!("/hand/{id}/email"), json!({}));
    p.wait(1_800);
    came_in_full(&p, "K01");
    erase(&p, "K01");
    assert_eq!(found(&p), Vec::new());
}

#[test]
#[ignore = "fault: what somebody else's question quotes stays, the live desks are not cleaned"]
fn somebody_elses_waiting_question_keeps_no_name_or_number() {
    let mut p = shop("Budi Contoh");
    p.says("K02", "Nomor Sari Contoh itu 0812 0000 0001 ya?");
    erase(&p, "K01");
    let s = state(&p).to_lowercase();
    assert!(!s.contains("sari contoh") && !s.contains("0812 0000 0001"));
}

#[test]
#[ignore = "fault: a name that is also a field or a value in the saved state cannot be erased"]
fn every_name_can_be_erased() {
    for name in [
        "Paid Contoh",
        "Pay Contoh",
        "Sent Contoh",
        "Open Contoh",
        "Kind Contoh",
        "Text Contoh",
        "Stock Contoh",
        "Fact Contoh",
    ] {
        let p = Program::new(true);
        p.approved(&[(name, 1, 1_500_000), ("Budi Contoh", 1, 800_000)]);
        let (status, said) = p.call_post("/erase/K01", json!({"owner_code": CODE}));
        assert_eq!(status, 200, "{name}: {said}");
    }
}

#[test]
#[ignore = "fault: another person's waiting email is rewritten and leaves changed"]
fn somebody_elses_waiting_text_leaves_as_it_was_shown() {
    for (second, wrote) in [
        ("Sari Contoh Dua", "halo"),
        ("Budi Contoh", "this is Kost Contoh."),
        ("Budi Contoh", "Not paid yet"),
    ] {
        let mut p = owing(second);
        p.says("K01", wrote);
        p.post("/people/K02", json!({"way": "email"}));
        let text = p.post("/promise-text", json!({"person": "K02"}));
        let id = text["id"].as_str().unwrap().to_string();
        let shown = |p: &Program| {
            let all = p.get("/hand")["messages"].as_array().unwrap().clone();
            let mine = all.into_iter().find(|m| m["id"] == id.as_str());
            mine.unwrap()["text"].as_str().unwrap().to_string()
        };
        let was = shown(&p);
        p.post(&format!("/hand/{id}/email"), json!({}));
        came_in_full(&p, "K01");
        erase(&p, "K01");
        assert_eq!(shown(&p), was, "{second}, {wrote:?}");
    }
}

#[test]
#[ignore = "fault: a number with more digits beside it or other marks in it stays"]
fn their_number_goes_however_it_was_typed() {
    for what in [
        "call 0812-0000-0001 2x",
        "wa 0812-0000-0001 - 2",
        "62-812/0000/0001",
        "0812_0000_0001",
        "0812 0000 0001 (2027)",
        "08120000 0001 1",
        "0812\u{2013}0000\u{2013}0001",
    ] {
        let p = owing("Budi Contoh");
        p.post(
            "/promises",
            json!({"person": "K02", "what": what, "kind": "service", "amount": 1_000,
                "due": "2027-03-10"}),
        );
        came_in_full(&p, "K01");
        erase(&p, "K01");
        assert!(!state(&p).contains(what), "{what}");
    }
}

#[test]
#[ignore = "fault: names are taken out before emails, so the rest of an address stays"]
fn an_address_with_their_name_in_it_goes_whole() {
    let p = owing("Budi Contoh");
    p.post(
        "/promises",
        json!({"person": "K02", "what": format!("kirim ke {EMAIL}"), "kind": "service",
            "amount": 1_000, "due": "2027-03-10"}),
    );
    came_in_full(&p, "K01");
    erase(&p, "K01");
    assert!(!state(&p).contains("@example.test\"}") && !state(&p).contains("K01@"));
}

#[test]
#[ignore = "fault: a stock item, a pay line or another list with a word of their name is renamed"]
fn what_only_shares_a_word_with_their_name_is_not_renamed() {
    let p = shop("Budi Contoh");
    p.post("/lists/stock", json!({"name": "Sari Apel", "number": 3}));
    p.post("/lists/pay", json!({"name": "Dewi Sari", "number": 900_000}));
    erase(&p, "K01");
    let s = state(&p);
    assert!(s.contains("Sari Apel") && s.contains("Dewi Sari"));
}

#[test]
#[ignore = "fault: an answer saved from somebody else's question goes when they wrote the same words"]
fn an_answer_saved_from_somebody_elses_question_stays() {
    const ASKED: &str = "Buka jam berapa ya kak?";
    let mut p = shop("Budi Contoh");
    p.says("K02", ASKED);
    let card = p.only("customer_asks");
    p.decide(&card, json!({"answer": "own_words", "text": "Kami buka dari pagi sampai sore."}));
    p.says("K01", ASKED);
    erase(&p, "K01");
    let kept = p.get("/answers").to_string();
    assert!(kept.contains("Kami buka dari pagi"), "{kept}");
}

/// The folder of the copies is often a stick that is not always in.
#[test]
#[ignore = "fault: a folder of the copies that was away at the erase is told once and never written"]
fn a_stick_that_was_away_at_the_erase_still_learns_of_it() {
    let p = shop("Budi Contoh");
    let spot = std::env::temp_dir().join(format!("reeve-erasestick-{}", std::process::id()));
    let away = spot.with_extension("away");
    for dir in [&spot, &away] {
        let _ = std::fs::remove_dir_all(dir);
    }
    std::fs::create_dir_all(&spot).unwrap();
    p.post("/backup", json!({"folder": spot.to_string_lossy()}));
    let made = p.post("/backup", json!({"make_code": true}));
    let code = made["code"].as_str().unwrap().to_string();
    p.post("/backup", json!({"typed_back": code}));
    p.wait(3_600);
    let copies = std::fs::read_dir(&spot).unwrap().map(|e| e.unwrap().path());
    let mut copies: Vec<_> = copies
        .filter(|f| f.extension().is_some_and(|e| e == "age"))
        .collect();
    copies.sort();
    let oldest = copies[0].file_name().unwrap().to_owned();

    // Kept here: later copies push the oldest ones out.
    let kept = std::fs::read(spot.join(&oldest)).unwrap();

    std::fs::rename(&spot, &away).unwrap();
    erase(&p, "K01");
    std::fs::rename(&away, &spot).unwrap();
    p.wait(2 * DAY);

    let into = Program::new_folder();
    let at = p.now();
    let clock = Arc::new(AtomicU64::new(at));
    let options = Options {
        practice: false,
        clock: Box::new(move || Some(clock.load(Ordering::SeqCst))),
        proposer: Box::new(Rules),
        rounds: 2,
        channel: Channel::practice(),
    };
    std::fs::write(spot.join(&oldest), kept).unwrap();
    restore(&spot.join(oldest), &code, TEST_COST, &into, options).unwrap();
    let back = Program::existing(into, at);
    let _ = std::fs::remove_dir_all(&spot);
    let people = back.get("/people").to_string();
    assert!(!people.contains(NAME), "{people}");
}
