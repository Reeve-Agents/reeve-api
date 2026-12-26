//! T-WF-953: replace, do not double. On the real program, through its routes. Every name is invented.

mod common;

use common::{Program, CODE, MONDAY};
use serde_json::{json, Value};

const DAY: u64 = 86_400;
const WORDS: &str = "remind my tenants three days before the rent is due";

fn people() -> Vec<(&'static str, u8, u64)> {
    vec![("Sari Contoh", 1, 1_500_000), ("Budi Contoh", 1, 1_250_000)]
}

/// The owner tells the wish, sets the time, and says "this is it". Returns the answer of the last
/// call and the path of the telling.
fn wish(p: &Program, time: &str) -> (Value, String) {
    let told = p.post("/tell", json!({"words": WORDS, "pasted": null}));
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    let told = p.post(&path, json!({"change": {"time": time}}));
    (told, path)
}

fn on(p: &Program) -> Vec<Value> {
    let all = p.get("/home")["automations"].as_array().unwrap().clone();
    all.into_iter().filter(|a| a["state"] == "on").collect()
}

const FRIDAY_8: u64 = MONDAY + 4 * DAY - 3_600;

/// The cards that ask to send, and who is in them.
fn to_send(p: &Program) -> Vec<String> {
    let mut who = Vec::new();
    for card in p.open().iter().filter(|c| c["kind"] == "send_messages") {
        for m in card["messages"].as_array().unwrap() {
            who.push(m["to"]["alias"].as_str().unwrap().to_string());
        }
    }
    who.sort();
    who
}

/// What the business has said to this person.
fn said_to(p: &Program, alias: &str) -> usize {
    p.thread(alias)
        .iter()
        .filter(|(from, _)| from == "business")
        .count()
}

fn approve_the_card(p: &Program) {
    let card = p.only("approve_automation");
    p.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
}

#[test]
fn a_wish_that_doubles_one_that_runs_asks_one_plain_question_first() {
    let p = Program::new(false);
    p.approved(&people());
    let (told, path) = wish(&p, "10:00");
    assert_eq!(told["step"], "question");
    assert!(told["proposal"].is_null(), "{told}");
    let q = &told["question"];
    let text = q["question"].as_str().unwrap();
    assert!(
        text.starts_with(
            "You already have a rent reminder at 08:00. Should this one take its place?"
        ),
        "{text}"
    );
    assert!(text.contains("only the first one sends"), "{text}");
    let options: Vec<_> = q["options"].as_array().unwrap().iter().collect();
    assert_eq!(options[0]["label"], "Yes, replace it");
    assert_eq!(options[0]["recommended"], true);
    assert_eq!(options[1]["label"], "No, keep both");
    assert_eq!(options[1]["recommended"], false);
    // Nothing goes on before the answer, and only the two answers shown are answers.
    let (status, _) = p.refused(&path, json!({"this_is_it": true}));
    assert_eq!(status, 409);
    let (status, _) = p.refused(&path, json!({"answer": "yes please"}));
    assert_eq!(status, 422);
    assert!(p.open().is_empty());
    // The answer shows the proposal, and a change of the time keeps the answer.
    let told = p.post(&path, json!({"answer": "replace"}));
    assert_eq!(told["step"], "proposal");
    let notes = told["proposal"]["notes"].to_string();
    assert!(notes.contains("takes the place of"), "{notes}");
    let told = p.post(&path, json!({"change": {"time": "10:30"}}));
    assert_eq!(told["step"], "proposal", "{told}");
    // A question that is not open cannot be answered.
    let (status, _) = p.refused(&path, json!({"answer": "keep_both"}));
    assert_eq!(status, 409);
}

#[test]
fn another_kind_or_other_people_is_not_asked() {
    let p = Program::new(false);
    p.set_up();
    p.add("Sari Contoh", 1, 1_500_000);
    p.add("Budi Contoh", 1, 1_250_000);
    let told = p.post("/tell", json!({"words": WORDS, "pasted": null}));
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    // Only Sari is in the first one.
    p.post(&path, json!({"change": {"people": ["K01"]}}));
    p.post(&path, json!({"this_is_it": true}));
    approve_the_card(&p);
    // A wish for Budi alone shares nobody with it.
    let told = p.post("/tell", json!({"words": WORDS, "pasted": null}));
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    let told = p.post(&path, json!({"change": {"people": ["K02"]}}));
    assert_eq!(told["step"], "proposal", "{told}");
    p.post(&path, json!({"this_is_it": true}));
    approve_the_card(&p);
    assert_eq!(on(&p).len(), 2);
    // A wish for both now shares people with both: one question that names both.
    let told = p.post("/tell", json!({"words": WORDS, "pasted": null}));
    assert_eq!(told["step"], "question");
    let text = told["question"]["question"].as_str().unwrap();
    assert!(text.starts_with("You already have 2 of these"), "{text}");
}

#[test]
fn a_replacement_needs_the_code_and_the_old_one_runs_until_the_yes() {
    let p = Program::new(false);
    p.approved(&people());
    let (_, path) = wish(&p, "10:00");
    p.post(&path, json!({"answer": "replace"}));
    p.post(&path, json!({"this_is_it": true}));
    let card = p.only("approve_automation");
    assert_eq!(card["needs_code"], true);
    let about = card["about"].to_string();
    assert!(about.contains("Takes the place of"), "{about}");
    assert!(about.contains("Rent reminders 08:00"), "{about}");
    assert!(about.contains("Nothing is waiting"), "{about}");
    let id = format!("/decisions/{}", card["id"].as_str().unwrap());
    // No code, a wrong code: nothing changes; the old one is on, and alone.
    for body in [
        json!({"answer": "approve"}),
        json!({"answer": "approve", "owner_code": "000000"}),
    ] {
        let (status, _) = p.refused(&id, body);
        assert!(status == 403 || status == 422, "{status}");
        let now = on(&p);
        assert_eq!(now.len(), 1);
        assert!(now[0]["does"][0].as_str().unwrap().contains("08:00"));
    }
    p.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
    let now = on(&p);
    assert_eq!(now.len(), 1, "one on, not two and not none");
    assert!(now[0]["does"][0].as_str().unwrap().contains("10:00"));
    assert_eq!(p.get("/home")["automations"].as_array().unwrap().len(), 1);
    assert!(p.get("/receipts")["adds_up"] == true);
}

#[test]
fn the_old_one_asked_today_and_its_card_is_taken_back_with_the_yes() {
    let mut p = Program::new(false);
    p.approved(&people());
    p.wait(FRIDAY_8 - p.now());
    assert_eq!(to_send(&p), ["K01", "K02"]);
    let (_, path) = wish(&p, "10:00");
    p.post(&path, json!({"answer": "replace"}));
    p.post(&path, json!({"this_is_it": true}));
    let card = p
        .open()
        .into_iter()
        .find(|c| c["kind"] == "approve_automation")
        .unwrap();
    let about = card["about"].to_string();
    assert!(about.contains("Sari Contoh: a card to send"), "{about}");
    assert!(about.contains("Budi Contoh: a card to send"), "{about}");
    assert!(
        about.contains("Today's reminder goes out with the new message"),
        "{about}"
    );
    // Until the yes the old card is open, and answering it sends.
    assert_eq!(to_send(&p), ["K01", "K02"]);
    p.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
    assert!(to_send(&p).is_empty(), "the old card went with the yes");
    // The new one takes over this due date: its own card at 10:00, then one message each.
    p.wait(2 * 3_600 + 60);
    assert_eq!(to_send(&p), ["K01", "K02"]);
    for card in p.open().iter().filter(|c| c["kind"] == "send_messages") {
        p.decide(card, json!({"answer": "send"}));
    }
    p.wait(1_200);
    for who in ["K01", "K02"] {
        assert_eq!(said_to(&p, who), 1, "{who}");
    }
    assert_eq!(on(&p).len(), 1);
    let _ = &mut p;
}

#[test]
fn the_old_one_already_sent_today_so_the_new_one_sends_nothing_more_today() {
    let p = Program::new(false);
    p.approved(&people());
    p.wait(FRIDAY_8 - p.now());
    let card = p
        .open()
        .into_iter()
        .find(|c| c["kind"] == "send_messages")
        .unwrap();
    p.decide(&card, json!({"answer": "send"}));
    p.wait(1_200);
    for who in ["K01", "K02"] {
        assert_eq!(said_to(&p, who), 1, "{who}");
    }
    let (_, path) = wish(&p, "10:00");
    p.post(&path, json!({"answer": "replace"}));
    p.post(&path, json!({"this_is_it": true}));
    approve_the_card(&p);
    p.wait(4 * 3_600);
    assert!(to_send(&p).is_empty(), "no second card today");
    for who in ["K01", "K02"] {
        assert_eq!(said_to(&p, who), 1, "{who} got it twice");
    }
    assert_eq!(on(&p).len(), 1);
}

#[test]
fn keeping_both_says_so_before_the_yes_and_nobody_gets_two_on_one_day() {
    let p = Program::new(false);
    p.approved(&people());
    let (_, path) = wish(&p, "10:00");
    p.post(&path, json!({"answer": "keep_both"}));
    p.post(&path, json!({"this_is_it": true}));
    let card = p.only("approve_automation");
    let about = card["about"].to_string();
    assert!(about.contains("Next to"), "{about}");
    assert!(about.contains("only the first one sends"), "{about}");
    assert!(!about.contains("Takes the place of"), "{about}");
    p.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
    assert_eq!(on(&p).len(), 2);
    // 08:00 the first asks; 10:00 the second would ask the same people the same day.
    p.wait(FRIDAY_8 - p.now() + 3 * 3_600);
    assert_eq!(to_send(&p), ["K01", "K02"], "one card, not two");
    let card = p
        .open()
        .into_iter()
        .find(|c| c["kind"] == "send_messages")
        .unwrap();
    p.decide(&card, json!({"answer": "send"}));
    p.wait(DAY - 3 * 3_600 - 3_600 - 1_200);
    for who in ["K01", "K02"] {
        assert_eq!(said_to(&p, who), 1, "{who}");
    }
    assert!(to_send(&p).is_empty());
}

#[test]
fn keeping_both_when_the_first_was_already_sent_stops_the_second_the_same_day() {
    let p = Program::new(false);
    p.approved(&people());
    let (_, path) = wish(&p, "10:00");
    p.post(&path, json!({"answer": "keep_both"}));
    p.post(&path, json!({"this_is_it": true}));
    approve_the_card(&p);
    p.wait(FRIDAY_8 - p.now());
    let card = p
        .open()
        .into_iter()
        .find(|c| c["kind"] == "send_messages")
        .unwrap();
    p.decide(&card, json!({"answer": "send"}));
    p.wait(1_200);
    p.wait(3 * 3_600);
    assert!(to_send(&p).is_empty());
    for who in ["K01", "K02"] {
        assert_eq!(said_to(&p, who), 1, "{who}");
    }
}

#[test]
fn a_message_in_its_ten_minutes_is_named_and_taken_back_with_the_yes() {
    let p = Program::new(false);
    p.approved(&people());
    p.wait(FRIDAY_8 - p.now());
    let card = p
        .open()
        .into_iter()
        .find(|c| c["kind"] == "send_messages")
        .unwrap();
    p.decide(&card, json!({"answer": "send"}));
    p.wait(180);
    let (_, path) = wish(&p, "10:00");
    p.post(&path, json!({"answer": "replace"}));
    p.post(&path, json!({"this_is_it": true}));
    let card = p.only("approve_automation");
    let about = card["about"].to_string();
    assert!(
        about.contains("Sari Contoh: a message in its ten minutes"),
        "{about}"
    );
    p.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
    p.wait(3_600);
    for who in ["K01", "K02"] {
        assert_eq!(said_to(&p, who), 0, "{who}: it left after the yes");
    }
}

#[test]
fn one_that_waits_for_its_yes_is_closed_when_the_new_one_takes_its_place() {
    let p = Program::new(false);
    p.set_up();
    for (name, day, amount) in people() {
        p.add(name, day, amount);
    }
    let (_, path) = wish(&p, "09:00");
    p.post(&path, json!({"this_is_it": true}));
    assert_eq!(p.open().len(), 1);
    // A second wish while the first waits for its yes: the question says so.
    let (told, path) = wish(&p, "10:00");
    let text = told["question"]["question"].as_str().unwrap();
    assert!(text.contains("that waits for your yes at 09:00"), "{text}");
    p.post(&path, json!({"answer": "replace"}));
    p.post(&path, json!({"this_is_it": true}));
    let card = p.only("approve_automation");
    assert!(card["impact"].as_str().unwrap().contains("10:00"));
    p.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
    assert_eq!(running(&p).len(), 1);
    assert!(running(&p)[0].contains("10:00"));
}

#[test]
fn two_that_wait_for_their_yes_are_both_closed_by_one_that_replaces_them() {
    let p = Program::new(false);
    p.set_up();
    for (name, day, amount) in people() {
        p.add(name, day, amount);
    }
    let (_, path) = wish(&p, "09:00");
    p.post(&path, json!({"this_is_it": true}));
    let (_, path) = wish(&p, "09:30");
    p.post(&path, json!({"answer": "keep_both"}));
    p.post(&path, json!({"this_is_it": true}));
    assert_eq!(p.open().len(), 2);
    let (told, path) = wish(&p, "10:00");
    assert!(told["question"]["question"]
        .as_str()
        .unwrap()
        .starts_with("You already have 2 of these"));
    p.post(&path, json!({"answer": "replace"}));
    p.post(&path, json!({"this_is_it": true}));
    let card = p.only("approve_automation");
    p.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
    assert_eq!(running(&p).len(), 1);
    assert_eq!(p.get("/home")["automations"].as_array().unwrap().len(), 1);
    assert!(p.open().is_empty());
}

#[test]
fn the_question_is_asked_in_bahasa_indonesia_too() {
    let p = Program::new(false);
    p.approved(&people());
    let told = p.post("/tell", json!({"words": WORDS, "pasted": null}));
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    let (status, body) = p.call(
        reeve_app::web::Method::Get,
        "/tell",
        reeve_app::api::Tongue::Id,
        Value::Null,
    );
    assert_eq!(status, 200, "{body}");
    let text = body.to_string();
    assert!(
        text.contains("Anda sudah punya pengingat sewa pukul 08:00"),
        "{text}"
    );
    assert!(text.contains("Ya, gantikan"), "{text}");
    let _ = path;
}

// ---- the program ends between any two writes of the yes ----

const FILES: [&str; 3] = ["state.json", "receipts.jsonl", "mock-chat.jsonl"];
type Files = [Vec<u8>; 3];

fn files(folder: &std::path::Path) -> Files {
    FILES.map(|f| std::fs::read(folder.join(f)).unwrap_or_default())
}

fn put(folder: &std::path::Path, files: &Files) {
    let _ = std::fs::remove_file(folder.join("state.previous.json"));
    for (name, bytes) in FILES.iter().zip(files) {
        if bytes.is_empty() {
            let _ = std::fs::remove_file(folder.join(name));
        } else {
            std::fs::write(folder.join(name), bytes).unwrap();
        }
    }
}

/// How many are on, and what they are on at (their first line).
fn running(p: &Program) -> Vec<String> {
    on(p)
        .iter()
        .map(|a| a["does"][0].as_str().unwrap().to_string())
        .collect()
}

/// From wherever it is, as an owner who wants the new one: say yes when asked, let the day come,
/// send what is asked. Nothing else.
fn finish(p: &mut Program, place: &str) {
    for _ in 0..12 {
        let open = p.open();
        if let Some(card) = open.iter().find(|c| c["kind"] == "approve_automation") {
            p.decide(card, json!({"answer": "approve", "owner_code": CODE}));
            continue;
        }
        if let Some(card) = open.iter().find(|c| c["kind"] == "send_messages") {
            p.decide(card, json!({"answer": "send"}));
            p.wait(1_200);
            continue;
        }
        if p.now() < FRIDAY_8 + 3 * 3_600 {
            p.wait(FRIDAY_8 + 3 * 3_600 - p.now());
            continue;
        }
        break;
    }
    p.wait(DAY);
    assert_eq!(running(p).len(), 1, "{place}: {:?}", running(p));
    assert!(running(p)[0].contains("10:00"), "{place}: {:?}", running(p));
    for who in ["K01", "K02"] {
        assert_eq!(said_to(p, who), 1, "{place}: {who}");
    }
    assert_eq!(p.get("/receipts")["adds_up"], true, "{place}");
}

fn ends(bytes: &[u8], from: usize) -> Vec<usize> {
    let lines = bytes[from..].iter().enumerate();
    let ends = lines
        .filter(|(_, b)| **b == b'\n')
        .map(|(i, _)| from + i + 1);
    std::iter::once(from).chain(ends).collect()
}

/// `others`: how many automations of this kind run beside the first, which the new one replaces.
fn crash_everywhere(others: usize) {
    let p = Program::new(false);
    p.approved(&people());
    for n in 0..others {
        let (_, path) = wish(&p, &format!("09:{:02}", 10 + n));
        p.post(&path, json!({"answer": "keep_both"}));
        p.post(&path, json!({"this_is_it": true}));
        approve_the_card(&p);
    }
    assert_eq!(on(&p).len(), 1 + others);
    let (_, path) = wish(&p, "10:00");
    p.post(&path, json!({"answer": "replace"}));
    p.post(&path, json!({"this_is_it": true}));
    let card = p.only("approve_automation");
    let before = files(&p.folder);
    p.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
    let yes = files(&p.folder);
    // The next look of the program after the yes: it writes what is left to write.
    p.wait(900);
    let after = files(&p.folder);
    assert_eq!(running(&p).len(), 1);
    let now = p.now() - 900;
    let mut places = Vec::new();
    // Before the state was saved: the old state, with the receipts as far as they got. The "no" for
    // the old versions is written after that state is saved, so it is never beside the old one.
    let no = |end: &usize| {
        let new = String::from_utf8_lossy(&yes[1][before[1].len()..*end]);
        new.contains("\"outcome\":\"declined\"")
    };
    let old = ends(&yes[1], before[1].len());
    for end in old.into_iter().filter(|end| !no(end)) {
        let cut = [before[0].clone(), yes[1][..end].to_vec(), before[2].clone()];
        places.push((
            format!("{others} others, old state, receipts {end}"),
            cut,
            now,
            false,
        ));
    }
    // After: the new state, and the receipts that came after it as far as they got.
    for end in ends(&after[1], yes[1].len()) {
        let cut = [yes[0].clone(), after[1][..end].to_vec(), after[2].clone()];
        places.push((
            format!("{others} others, new state, receipts {end}"),
            cut,
            now,
            true,
        ));
    }
    assert!(places.len() > 3, "{}", places.len());
    for (place, cut, at, saved) in places {
        let mut q = Program::new(false);
        q.off();
        put(&q.folder, &cut);
        q.clock.store(at, std::sync::atomic::Ordering::SeqCst);
        q.restart();
        assert_ne!(q.get("/status")["mode"], "stopped", "{place}");
        // At no moment after the restart is it none; before the yes was saved, all the old ones
        // still run, after it only the new one.
        let want = if saved { 1 } else { 1 + others };
        let seen = running(&q);
        assert_eq!(seen.len(), want, "{place}: {seen:?}");
        q.tick();
        let seen = running(&q);
        assert_eq!(seen.len(), want, "{place}: {seen:?}");
        finish(&mut q, &place);
    }
}

#[test]
fn a_program_that_ends_between_any_two_writes_of_the_yes_is_never_both_and_never_none() {
    crash_everywhere(0);
}

#[test]
fn the_same_when_the_new_one_replaces_two() {
    crash_everywhere(1);
}
