//! T-PL-969: one customer is erased. After it no file of the workspace holds their name, their
//! number, their email or ten words of what they wrote: not after the step, not after a restart.
//! A STOP stays as a keyed code, so nobody writes to the same number again. All names are invented.

mod common;

use common::{Program, CODE};
use reeve_app::erase::end_before_finish;
use serde_json::{json, Value};
use std::path::Path;

const DAY: u64 = 86_400;
const HOUR: u64 = 3_600;
const NAME: &str = "Sari Contoh";
const PHONE: &str = "+62 812-0000-0001";
const EMAIL: &str = "sari@example.test";
const WORDS: &str = "Bisa tolong kirim ulang rincian tagihan kost kamar nomor tiga bulan Februari ke nomor saya yang baru ya terima kasih banyak";

/// Two customers with a number each, an approved reminder, and some days of it running.
fn program() -> Program {
    let p = Program::new(true);
    p.set_up();
    let agreed = json!({"how": "said_so", "words": null});
    for (name, phone, email) in [
        (NAME, PHONE, EMAIL),
        ("Budi Contoh", "+62 812-0000-0002", "budi@example.test"),
    ] {
        let new = json!({"name": name, "due_day": 1, "amount": 1_500_000, "phone": phone,
            "email": email, "agreed": agreed});
        p.post("/people", new);
    }
    let told = p.post(
        "/tell",
        json!({"words": "remind my tenants three days before the rent is due", "pasted": null}),
    );
    p.post(
        &format!("/tell/{}", told["id"].as_str().unwrap()),
        json!({"this_is_it": true}),
    );
    let card = p.only("approve_automation");
    p.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
    p
}

/// Every file of the workspace, as text.
fn files(folder: &Path) -> Vec<(String, String)> {
    let mut all = Vec::new();
    let mut todo = vec![folder.to_path_buf()];
    while let Some(dir) = todo.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                todo.push(path);
            } else if let Ok(bytes) = std::fs::read(&path) {
                let name = path.strip_prefix(folder).unwrap().display().to_string();
                all.push((name, String::from_utf8_lossy(&bytes).to_lowercase()));
            }
        }
    }
    all
}

/// What the auditor looks for: the name, the number in every form, the email, ten words of the chat.
fn needles() -> Vec<String> {
    let mut all: Vec<String> = ["sari", "6281200000001", "081200000001", "812-0000-0001"]
        .map(String::from)
        .into();
    all.push(EMAIL.into());
    let words: Vec<&str> = WORDS.split_whitespace().collect();
    for window in words.windows(10) {
        all.push(window.join(" ").to_lowercase());
    }
    all
}

/// Which files hold which of the needles.
fn found(p: &Program) -> Vec<(String, String)> {
    let mut hits = Vec::new();
    for (file, text) in files(&p.folder) {
        for needle in needles() {
            if text.contains(&needle) {
                hits.push((file.clone(), needle));
            }
        }
    }
    hits
}

fn erase(p: &Program, alias: &str) -> Value {
    p.post(
        &format!("/erase/{alias}"),
        json!({"owner_code": CODE}),
    )
}

#[test]
fn no_file_holds_them_after_the_erase_or_after_a_restart() {
    let mut p = program();
    p.wait(5 * DAY);
    p.says("K01", WORDS);
    p.says("K02", "Boleh bayar tanggal 5?");
    // Before: the files do hold them, so that the search below means something.
    let before = found(&p);
    assert!(before.iter().any(|(f, _)| f == "state.json"), "{before:?}");
    assert!(before.iter().any(|(f, _)| f == "mock-chat.jsonl"), "{before:?}");
    let done = erase(&p, "K01");
    assert!(done["message"].as_str().unwrap().contains("is erased"), "{done}");
    assert_eq!(found(&p), Vec::new());
    p.restart();
    p.wait(2 * DAY);
    assert_eq!(found(&p), Vec::new());
    p.restart();
    assert_eq!(found(&p), Vec::new());
    only_listed_files(&p);
    // Nobody else lost anything.
    let people = p.get("/people");
    let rows = people["people"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["name"], "Budi Contoh");
    assert!(p.thread("K02").iter().any(|(_, t)| t.contains("tanggal 5")));
    assert_eq!(p.thread("K01"), Vec::new());
}

#[test]
fn it_needs_the_owner_code_and_a_wrong_one_erases_nothing() {
    let p = program();
    let (status, _) = p.call_post("/erase/K01", json!({}));
    assert_eq!(status, 403);
    let (status, _) = p.call_post("/erase/K01", json!({"owner_code": "000000"}));
    assert_eq!(status, 403);
    assert!(!found(&p).is_empty());
    assert_eq!(p.get("/people")["people"].as_array().unwrap().len(), 2);
}

/// Puts the seam back, also when a test fails.
struct Seam;

impl Drop for Seam {
    fn drop(&mut self) {
        end_before_finish(false);
    }
}

#[test]
fn a_program_that_ends_after_the_saved_step_is_finished_at_its_next_start() {
    let mut p = program();
    p.wait(5 * DAY);
    p.says("K01", WORDS);
    let _seam = Seam;
    end_before_finish(true);
    erase(&p, "K01");
    end_before_finish(false);
    // The saved step is whole: the state does not hold them. The chat file does, and the copy of
    // the state before the step, until the next start finishes it.
    let hits = found(&p);
    let old = |f: &str| f == "mock-chat.jsonl" || f == "state.previous.json";
    assert!(hits.iter().all(|(f, _)| old(f)), "{hits:?}");
    assert!(hits.iter().any(|(f, _)| f == "mock-chat.jsonl"));
    p.restart();
    p.tick();
    assert_eq!(found(&p), Vec::new());
    // And once more: nothing changes, nothing breaks.
    p.restart();
    p.tick();
    assert_eq!(found(&p), Vec::new());
    assert_eq!(p.get("/people")["people"].as_array().unwrap().len(), 1);
}

#[test]
fn they_are_erased_once_and_what_waits_for_them_is_closed() {
    let mut p = program();
    p.says("K01", WORDS);
    assert!(p
        .open()
        .iter()
        .any(|c| c["kind"] == "customer_asks" && c["customer"]["person"]["alias"] == "K01"));
    erase(&p, "K01");
    // Nothing of theirs waits for the owner, and the number on the screens is the number of cards.
    assert!(p
        .open()
        .iter()
        .all(|c| c["customer"]["person"]["alias"] != "K01"));
    let (status, said) = p.refused("/erase/K01", json!({"owner_code": CODE}));
    assert_eq!(status, 409);
    assert!(said.contains("erased already"), "{said}");
    // The receipts stay: that they were asked and what was done, with their code only.
    let receipts = std::fs::read_to_string(p.folder.join("receipts.jsonl")).unwrap();
    assert!(receipts.contains("person_erased"));
}

#[test]
fn money_that_has_not_come_in_stops_it_and_costs_no_try() {
    let p = program();
    p.post(
        "/promises",
        json!({"person": "K01", "what": "deposit", "kind": "service", "amount": 300_000, "due": "2027-03-10"}),
    );
    for _ in 0..8 {
        let (status, said) = p.refused("/erase/K01", json!({"owner_code": "000000"}));
        assert_eq!(status, 409, "{said}");
    }
    assert!(!found(&p).is_empty());
}

#[test]
fn what_was_saved_from_their_question_goes_and_the_rest_stays() {
    let mut p = program();
    let card = |p: &mut Program, alias: &str, text: &str| {
        p.says(alias, text);
        let open = p.open();
        let mine = open
            .iter()
            .rfind(|c| c["kind"] == "customer_asks" && c["customer"]["person"]["alias"] == alias);
        mine.unwrap_or_else(|| panic!("{open:#?}")).clone()
    };
    let hers = "Apakah kamar yang di lantai dua masih kosong bulan depan kak?";
    let his = "Buka jam berapa ya kak?";
    let first = card(&mut p, "K01", hers);
    p.decide(&first, json!({"answer": "own_words", "text": "Kamar lantai dua sudah terisi."}));
    let second = card(&mut p, "K02", his);
    p.decide(&second, json!({"answer": "own_words", "text": "Kami buka dari 08:00 sampai 17:00."}));
    let saved = |p: &Program| -> Vec<String> {
        let view = p.get("/answers");
        let classes = view["classes"].as_array().unwrap().iter();
        let all = classes.flat_map(|c| c["answers"].as_array().unwrap().clone());
        all.map(|a| a["question"].as_str().unwrap().to_string()).collect()
    };
    assert_eq!(saved(&p).len(), 2, "{:?}", saved(&p));
    erase(&p, "K01");
    let left = saved(&p);
    assert_eq!(left.len(), 1, "{left:?}");
    assert!(left[0].contains("Buka jam"));
    let all: String = files(&p.folder).into_iter().map(|(_, t)| t).collect();
    // The owner's own answer is the owner's; their question is not kept anywhere.
    assert!(!all.contains("apakah kamar yang di lantai dua masih kosong"));
    assert!(!all.contains("masih kosong bulan depan"));
}

#[test]
fn a_stop_stays_so_that_nobody_writes_to_the_same_number_again() {
    let mut p = program();
    p.says("K01", "STOP");
    erase(&p, "K01");
    let hits = found(&p);
    let shown: Vec<String> = hits
        .iter()
        .map(|(f, n)| {
            let text = files(&p.folder).into_iter().find(|(name, _)| name == f).unwrap().1;
            let at = text.find(n.as_str()).unwrap();
            format!("{f}: ...{}...", &text[at.saturating_sub(200)..(at + 100).min(text.len())])
        })
        .collect();
    assert_eq!(hits, Vec::new(), "{shown:#?}");
    p.restart();
    assert_eq!(found(&p), Vec::new());
    // The number is in no file, and yet a new person with the same number is a stopped one.
    p.post(
        "/people",
        json!({"name": "Dewi Contoh", "due_day": 1, "amount": 900_000, "phone": PHONE,
            "email": null, "agreed": {"how": "said_so", "words": null}}),
    );
    let rows = p.get("/people");
    let dewi = rows["people"].as_array().unwrap().iter().find(|r| r["name"] == "Dewi Contoh");
    assert_eq!(dewi.unwrap()["stopped"], true, "{rows}");
    let budi = rows["people"].as_array().unwrap().iter().find(|r| r["name"] == "Budi Contoh");
    assert_eq!(budi.unwrap()["stopped"], false);
    // It is the same after a restart, and the number is still in no file.
    p.restart();
    let rows = p.get("/people");
    let dewi = rows["people"].as_array().unwrap().iter().find(|r| r["name"] == "Dewi Contoh");
    assert_eq!(dewi.unwrap()["stopped"], true);
}

#[test]
fn somebody_who_never_stopped_leaves_nothing_behind() {
    let p = program();
    erase(&p, "K01");
    p.post(
        "/people",
        json!({"name": "Dewi Contoh", "due_day": 1, "amount": 900_000, "phone": PHONE,
            "email": null, "agreed": {"how": "said_so", "words": null}}),
    );
    let rows = p.get("/people");
    let dewi = rows["people"].as_array().unwrap().iter().find(|r| r["name"] == "Dewi Contoh");
    assert_eq!(dewi.unwrap()["stopped"], false, "{rows}");
    let state = std::fs::read_to_string(p.folder.join("state.json")).unwrap();
    assert!(!state.contains("\"erased\":true,\"keys\""));
}

#[test]
fn what_waited_for_the_owners_hands_for_them_is_taken_back() {
    let mut p = Program::new(true);
    p.restart_by(reeve_app::chat::Channel::by_hand());
    p.approved(&[(NAME, 5, 1_500_000), ("Budi Contoh", 5, 1_100_000)]);
    p.post("/people/K01", json!({"phone": PHONE}));
    p.post("/people/K02", json!({"phone": "+62 812-0000-0002"}));
    let mut card = None;
    for _ in 0..40 {
        card = p.open().into_iter().find(|c| c["kind"] == "send_messages");
        if card.is_some() {
            break;
        }
        p.post("/practice/skip", json!({"to": "next_event"}));
    }
    p.decide(&card.expect("a run"), json!({"answer": "send"}));
    p.clock.fetch_add(11 * 60, std::sync::atomic::Ordering::SeqCst);
    p.tick();
    let rows = |p: &Program| -> Vec<String> {
        let hand = p.get("/hand");
        let all = hand["messages"].as_array().unwrap().iter();
        all.map(|m| m["person"].as_str().unwrap().to_string()).collect()
    };
    assert_eq!(rows(&p), ["K01", "K02"]);
    // Erased with the message still waiting: it is taken back.
    erase(&p, "K01");
    assert_eq!(rows(&p), ["K02"]);
    assert_eq!(p.get("/hand")["open"], 1);
    assert_eq!(found(&p), Vec::new());
    p.restart();
    assert_eq!(rows(&p), ["K02"]);
}

#[test]
fn what_the_owner_said_she_sent_stays_as_a_fact_without_its_text() {
    let mut p = Program::new(true);
    p.restart_by(reeve_app::chat::Channel::by_hand());
    p.approved(&[(NAME, 5, 1_500_000), ("Budi Contoh", 5, 1_100_000)]);
    p.post("/people/K01", json!({"phone": PHONE}));
    let mut card = None;
    for _ in 0..40 {
        card = p.open().into_iter().find(|c| c["kind"] == "send_messages");
        if card.is_some() {
            break;
        }
        p.post("/practice/skip", json!({"to": "next_event"}));
    }
    p.decide(&card.expect("a run"), json!({"answer": "send"}));
    p.clock.fetch_add(11 * 60, std::sync::atomic::Ordering::SeqCst);
    p.tick();
    let hand = p.get("/hand");
    let row = hand["messages"].as_array().unwrap().iter().find(|m| m["person"] == "K01");
    let id = row.unwrap()["id"].as_str().unwrap().to_string();
    assert!(row.unwrap()["text"].as_str().unwrap().len() > 10);
    p.post(&format!("/hand/{id}/open"), json!({"again": false}));
    p.post(&format!("/hand/{id}/answer"), json!({"answer": "sent"}));
    erase(&p, "K01");
    let hand = p.get("/hand");
    let row = hand["messages"].as_array().unwrap().iter().find(|m| m["person"] == "K01");
    assert_eq!(row.unwrap()["text"], "");
    assert_eq!(found(&p), Vec::new());
}

fn person(p: &Program, name: &str, phone: &str) -> String {
    let agreed = json!({"how": "said_so", "words": null});
    let new = json!({"name": name, "due_day": 1, "amount": 700_000, "phone": phone,
        "email": null, "agreed": agreed});
    p.post("/people", new)["alias"].as_str().unwrap().into()
}

fn lines_of(p: &Program, alias: &str) -> Vec<String> {
    p.thread(alias).into_iter().map(|(_, t)| t).collect()
}

#[test]
fn what_others_wrote_about_them_changes_in_the_name_the_number_and_the_email_only() {
    let mut p = program();
    // A person whose name holds theirs.
    let dua = person(&p, "Sari Contoh Dua", "+62 812-0000-0003");
    p.says(
        "K02",
        "Tolong cek Sari Contoh di 0812-0000-0001, atau sari@example.test ya, terima kasih",
    );
    p.says(&dua, "Halo Sari Contoh Dua dan Sari Contoh, terima kasih");
    p.says("K01", "Terima kasih");
    erase(&p, "K01");
    assert_eq!(
        lines_of(&p, "K02"),
        ["Tolong cek [dihapus] di [dihapus], atau [dihapus] ya, terima kasih"]
    );
    assert_eq!(
        lines_of(&p, &dua),
        ["Halo Sari Contoh Dua dan [dihapus], terima kasih"]
    );
    // The name of the other person is the one it was, also on the list and after a start.
    let mut p = p;
    p.restart();
    assert!(names(&p).contains(&"Sari Contoh Dua".to_string()));
    // Nothing of them is left: the search finds only the longer name of the other person.
    for (file, needle) in found(&p) {
        assert_eq!(needle, "sari", "{file}");
    }
}

fn names(p: &Program) -> Vec<String> {
    let all = p.get("/people");
    let rows = all["people"].as_array().unwrap().iter();
    rows.map(|r| r["name"].as_str().unwrap().to_string()).collect()
}

#[test]
fn a_name_that_is_also_a_word_of_the_program_is_erased_like_any_other() {
    for name in ["Pay Contoh", "Sent Contoh", "Rent Contoh", "Chat Contoh", "Rina"] {
        let mut p = Program::new(true);
        p.set_up();
        let agreed = json!({"how": "said_so", "words": null});
        for (who, phone) in [(name, "+62 812-0000-0005"), ("Budi Contoh", "+62 812-0000-0002")] {
            let new = json!({"name": who, "due_day": 1, "amount": 700_000, "phone": phone,
                "email": null, "agreed": agreed});
            p.post("/people", new);
        }
        p.says("K02", &format!("Boleh bayar tanggal 5? Sama seperti {name}, ya"));
        let before = p.get("/people")["people"][1].clone();
        let done = p.post("/erase/K01", json!({"owner_code": CODE}));
        assert!(done["message"].as_str().unwrap().contains("is erased"), "{name}: {done}");
        // The program still reads its own records, and the other person is as they were.
        p.restart();
        assert_eq!(p.get("/people")["people"][0], before, "{name}");
        assert_eq!(
            lines_of(&p, "K02"),
            ["Boleh bayar tanggal 5? Sama seperti [dihapus], ya"],
            "{name}"
        );
    }
}

#[test]
fn a_text_that_waits_to_leave_for_somebody_else_is_never_edited() {
    let mut p = program();
    p.wait(DAY);
    // Budi asks something, and the owner answers in words that name Sari. The answer waits ten
    // minutes before it leaves.
    p.says("K02", "Buka jam berapa ya kak?");
    let card = p
        .open()
        .into_iter()
        .rfind(|c| c["kind"] == "customer_asks" && c["customer"]["person"]["alias"] == "K02")
        .unwrap();
    p.decide(
        &card,
        json!({"answer": "own_words", "text": "Kami buka jam 8. Sari Contoh juga tanya hal yang sama."}),
    );
    // What waits to leave is in the saved work of the desks.
    let waiting = |p: &Program| -> usize {
        let text = std::fs::read_to_string(p.folder.join("state.json")).unwrap();
        let state: Value = serde_json::from_str(text.lines().nth(1).unwrap()).unwrap();
        state["work"].to_string().matches("Sari Contoh juga tanya").count()
    };
    assert!(waiting(&p) >= 1);
    erase(&p, "K01");

    // It is not edited and not sent: it is closed, and Budi's question is asked again.
    assert_eq!(waiting(&p), 0);
    p.wait(HOUR);
    let said: Vec<String> = lines_of(&p, "K02");
    assert!(
        said.iter().all(|t| !t.contains("Sari") && !t.contains("dihapus")),
        "{said:?}"
    );
    assert_eq!(said, ["Buka jam berapa ya kak?"]);
    assert!(p
        .open()
        .iter()
        .any(|c| c["kind"] == "customer_asks" && c["customer"]["person"]["alias"] == "K02"));
    assert_eq!(found(&p), Vec::new());
}

#[test]
fn what_is_left_is_said_in_plain_words_and_kept_on_the_desk() {
    let p = program();
    // The owner wrote the name in a bill, which the erase does not touch.
    p.post(
        "/bills",
        json!({"text": "Supplier: Sari Contoh\nNumber: M-0391\nDate: 2027-01-05\nDue: 2027-01-19\nFlour; 4 sack; 310.000"}),
    );
    let said = erase(&p, "K01");
    let message = said["message"].as_str().unwrap();
    assert!(
        message.contains("mostly erased") && message.contains("still in: your records"),
        "{message}"
    );
    // The desk keeps it, until the owner has looked.
    let notes = p.open();
    assert!(
        notes.iter().any(|c| c["kind"] == "for_you" && c.to_string().contains("still in")),
        "{notes:#?}"
    );
    // The files say the same: the name is in the bill, and nowhere else.
    let hits = found(&p);
    assert!(hits.iter().all(|(f, _)| f.starts_with("state")), "{hits:?}");
}

#[test]
fn a_text_by_hand_for_somebody_else_that_names_them_is_closed_and_not_edited() {
    use std::sync::atomic::Ordering;
    // Monday 1 March 2027, 09:00 in Jakarta.
    const FIRST: u64 = 1_803_866_400;
    let p = Program::new(false);
    p.set_up();
    p.clock.store(FIRST, Ordering::SeqCst);
    let lines = "Rina Contoh, foto nikah, 1.500.000, 1\nBudi Contoh, sisa kursi trip, 350rb, 1";
    p.post("/promise-lines", json!({"text": lines, "kind": "service", "add": true}));
    for (k, n) in [("K01", 0), ("K02", 1)] {
        let phone = format!("0812-0000-01{n:02}");
        p.post(&format!("/people/{k}"), json!({"phone": phone, "seen": true}));
        p.post("/people-agreed", json!({"aliases": [k], "how": "contract", "words": null}));
    }
    p.clock.store(FIRST + 3 * DAY, Ordering::SeqCst);
    p.tick();
    p.post("/came-in", json!({"day": "2027-03-04", "came": []}));
    let words = "Halo Budi, soal sisa kursi trip. Rina Contoh sudah bayar ya, tinggal kamu.";
    let (status, made) = p.call_post("/promise-text", json!({"person": "K02", "text": words}));
    assert_eq!(status, 200, "{made}");
    let id = made["id"].as_str().unwrap().to_string();
    let row = |p: &Program| -> Value {
        let all = p.get("/hand")["messages"].as_array().unwrap().clone();
        all.into_iter().find(|m| m["id"] == id).unwrap()
    };
    assert_eq!(row(&p)["state"], "ready");
    // Rina's money came, so that she can be erased.
    p.post("/promises/promise-1", json!({"came": 1_500_000}));
    erase(&p, "K01");
    let after = row(&p);
    assert_eq!(after["state"], "closed", "{after}");
    // The text itself was not changed.
    assert!(after["text"].as_str().unwrap().contains("Rina Contoh"), "{after}");
    assert!(!after["text"].as_str().unwrap().contains("dihapus"));
    // It cannot be opened, so nothing that names her goes out.
    assert_eq!(after["can_open"], false);
}

#[test]
fn the_practice_mail_to_them_is_emptied_and_the_mail_to_others_loses_only_their_name() {
    use std::sync::atomic::Ordering;
    const FIRST: u64 = 1_803_866_400;
    let p = Program::new(true);
    p.set_up();
    p.clock.store(FIRST, Ordering::SeqCst);
    let lines = "Rina Contoh, foto nikah, 1.500.000, 1\nBudi Contoh, sisa kursi trip, 350rb, 1";
    p.post("/promise-lines", json!({"text": lines, "kind": "service", "add": true}));
    for (k, n, mail) in [("K01", 0, "rina.contoh@example.org"), ("K02", 1, "budi.contoh@example.org")] {
        let phone = format!("0812-0000-01{n:02}");
        p.post(&format!("/people/{k}"), json!({"phone": phone, "email": mail, "seen": true}));
        p.post("/people-agreed", json!({"aliases": [k], "how": "contract", "words": null}));
        p.post(&format!("/people/{k}"), json!({"way": "email"}));
    }
    p.clock.store(FIRST + DAY, Ordering::SeqCst);
    p.tick();
    p.post("/came-in", json!({"day": "2027-03-02", "came": []}));
    let first = p.post("/promise-text", json!({"person": "K01"}))["id"].as_str().unwrap().to_string();
    let words = "Halo Budi, soal sisa kursi trip. Rina Contoh sudah bayar ya.";
    let second = p.post("/promise-text", json!({"person": "K02", "text": words}))["id"]
        .as_str()
        .unwrap()
        .to_string();
    for id in [&first, &second] {
        p.post(&format!("/hand/{id}/email"), json!({}));
    }
    p.clock.fetch_add(11 * 60, Ordering::SeqCst);
    p.tick();
    let mail = |p: &Program| std::fs::read_to_string(p.folder.join("practice-mail.jsonl")).unwrap();
    assert!(mail(&p).contains("rina.contoh@example.org"));
    assert!(mail(&p).contains("Rina Contoh sudah bayar"));
    p.post("/promises/promise-1", json!({"came": 1_500_000}));
    erase(&p, "K01");
    let after = mail(&p);
    assert!(!after.to_lowercase().contains("rina"), "{after}");
    assert!(after.contains("[dihapus] sudah bayar ya"), "{after}");
    // Budi's own mail is as it was.
    assert!(after.contains("budi.contoh@example.org") && after.contains("Halo Budi, soal sisa kursi trip"));
    let first_line: Value = serde_json::from_str(after.lines().next().unwrap()).unwrap();
    assert_eq!(first_line["to"], "K01");
    assert_eq!(first_line["text"], "");
    // The row of the text that went to them keeps no words, also not the line about STOP.
    let hand = p.get("/hand");
    let rows = hand["messages"].as_array().unwrap();
    let hers = rows.iter().find(|m| m["person"] == "K01").unwrap();
    assert_eq!(hers["text"], "", "{hers}");
    only_listed_files(&p);
}

/// The program writes no file that is not on the list of files that may hold words of a customer:
/// a new file has to be put there, and so looked at by the erase, before this passes.
fn only_listed_files(p: &Program) {
    let listed: Vec<&str> = reeve_app::erase_files::FILES.iter().map(|f| f.name).collect();
    for entry in std::fs::read_dir(&p.folder).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().to_string();
        assert!(listed.contains(&name.as_str()), "{name} is not on the list of files");
    }
}

fn tombstone_keys(p: &Program) -> Vec<String> {
    let text = std::fs::read_to_string(p.folder.join("state.json")).unwrap();
    let state: Value = serde_json::from_str(text.lines().nth(1).unwrap()).unwrap();
    let gone = state["gone"].as_array().unwrap();
    let keys = gone.iter().flat_map(|g| g["keys"].as_array().cloned().unwrap_or_default());
    keys.map(|k| k.as_str().unwrap().to_string()).collect()
}

#[test]
fn the_code_of_a_stop_is_the_slow_one_and_the_number_is_not_in_it() {
    let mut p = program();
    p.says("K01", "STOP");
    erase(&p, "K01");
    let keys = tombstone_keys(&p);
    // One for the number and one for the email, both slow: "s1:" and 64 hex.
    assert_eq!(keys.len(), 2, "{keys:?}");
    assert!(keys.iter().all(|k| k.starts_with("s1:") && k.len() == 67), "{keys:?}");
    p.restart();
    assert_eq!(tombstone_keys(&p), keys);
    // The same number, written in another way, is still the same person who stopped.
    p.post(
        "/people",
        json!({"name": "Dewi Contoh", "due_day": 1, "amount": 900_000, "phone": "0812-0000-0001",
            "email": null, "agreed": {"how": "said_so", "words": null}}),
    );
    let rows = p.get("/people");
    let dewi = rows["people"].as_array().unwrap().iter().find(|r| r["name"] == "Dewi Contoh");
    assert_eq!(dewi.unwrap()["stopped"], true, "{rows}");
    // Another number is another person.
    p.post(
        "/people",
        json!({"name": "Eka Contoh", "due_day": 1, "amount": 900_000, "phone": "0812-0000-0099",
            "email": null, "agreed": {"how": "said_so", "words": null}}),
    );
    let rows = p.get("/people");
    let eka = rows["people"].as_array().unwrap().iter().find(|r| r["name"] == "Eka Contoh");
    assert_eq!(eka.unwrap()["stopped"], false, "{rows}");
}

/// Puts the seam back, also when a test fails.
struct Fast;

impl Drop for Fast {
    fn drop(&mut self) {
        reeve_app::erase::keep_fast_codes(false);
    }
}

#[test]
fn an_older_fast_code_is_made_slow_at_the_next_start_without_the_number() {
    let mut p = program();
    p.says("K01", "STOP");
    let _fast = Fast;
    reeve_app::erase::keep_fast_codes(true);
    erase(&p, "K01");
    reeve_app::erase::keep_fast_codes(false);
    let old = tombstone_keys(&p);
    assert_eq!(old.len(), 2);
    assert!(old.iter().all(|k| k.len() == 64 && !k.starts_with("s1:")), "{old:?}");
    // The older code already stops the same number.
    let dewi = |p: &Program| {
        p.post(
            "/people",
            json!({"name": "Dewi Contoh", "due_day": 1, "amount": 900_000, "phone": PHONE,
                "email": null, "agreed": {"how": "said_so", "words": null}}),
        );
        let rows = p.get("/people");
        let row = rows["people"].as_array().unwrap().iter().find(|r| r["name"] == "Dewi Contoh");
        row.unwrap()["stopped"].clone()
    };
    assert_eq!(dewi(&p), true);
    // At the next start and a few ticks later the codes are slow, and nothing else changed.
    p.restart();
    p.wait(HOUR);
    let new = tombstone_keys(&p);
    assert_eq!(new.len(), 2, "{new:?}");
    assert!(new.iter().all(|k| k.starts_with("s1:")), "{new:?}");
    p.restart();
    let rows = p.get("/people");
    let row = rows["people"].as_array().unwrap().iter().find(|r| r["name"] == "Dewi Contoh");
    assert_eq!(row.unwrap()["stopped"], true);
}

/// Where a name is gone the owner reads "Erased person", not the code (T-UX-602).
#[test]
fn no_screen_shows_the_code_where_the_name_was() {
    use std::sync::atomic::Ordering;
    const FIRST: u64 = 1_803_866_400;
    let p = Program::new(false);
    p.set_up();
    p.clock.store(FIRST, Ordering::SeqCst);
    let lines = "Rina Contoh, foto nikah, 1.500.000, 1";
    p.post("/promise-lines", json!({"text": lines, "kind": "service", "add": true}));
    p.post("/promises/promise-1", json!({"came": 1_500_000}));
    erase(&p, "K01");
    let month = p.get("/month/2027-03").to_string();
    assert!(month.contains("Erased person, foto nikah"), "{month}");
    for route in ["/month/2027-03", "/promises", "/people", "/hand", "/came-after", "/home", "/desk", "/receipts", "/chat"] {
        let seen = p.get(route).to_string();
        for code in ["\"name\":\"K01\"", "K01,", "(K01)"] {
            assert!(!seen.contains(code), "{route} shows {code}: {seen}");
        }
    }
}
