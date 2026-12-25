//! T-WF-958: the clean runs of one approved version, on the running program with the practice clock.

mod common;

use common::{Program, CODE};
use reeve_control::autonomy::MESSAGE_CLEAN_RUNS as NEEDED;
use serde_json::{json, Value};
use std::sync::OnceLock;

const NAMES: [&str; 5] = [
    "Sari Contoh",
    "Budi Contoh",
    "Rina Umpama",
    "Tono Misal",
    "Dewi Misal",
];

/// Rent reminders for five people, due on five days: a run on each of five days a month.
fn program() -> Program {
    let p = Program::new(true);
    let people: Vec<(&str, u8, u64)> = NAMES.iter().zip(1..).map(|(n, d)| (*n, d, 5)).collect();
    p.approved(&people);
    p
}

fn skip(p: &Program) {
    p.post("/practice/skip", json!({"to": "next_event"}));
}

/// Goes on until a run asks, and gives its card.
fn next_card(p: &Program) -> Value {
    for _ in 0..40 {
        if let Some(card) = p.open().into_iter().find(|c| c["kind"] == "send_messages") {
            return card;
        }
        skip(p);
    }
    panic!("no run: {:#?}", p.get("/home"));
}

/// One run with a yes, until its message is sent.
fn clean_run(p: &Program) {
    let card = next_card(p);
    p.decide(&card, json!({"answer": "send"}));
    skip(p);
    assert_eq!(p.get("/home")["leaving_soon"], json!([]));
}

fn trusts(p: &Program) -> Vec<Value> {
    let home = p.get("/home");
    let all = home["automations"].as_array().unwrap().iter();
    all.map(|a| a["trust"].clone()).collect()
}

fn clean(p: &Program) -> u64 {
    trusts(p)[0]["clean"].as_u64().unwrap()
}

fn told(p: &Program, words: &str) -> String {
    let told = p.post("/tell", json!({"words": words, "pasted": null}));
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    let told = p.post(&path, json!({"this_is_it": true}));
    told["decision"]
        .as_str()
        .unwrap_or_else(|| panic!("{told:#}"))
        .into()
}

fn receipts(p: &Program) -> Vec<String> {
    let view = p.get("/receipts");
    let all = view["receipts"].as_array().unwrap().iter();
    all.map(|r| r["text"].as_str().unwrap().to_string())
        .collect()
}

fn say_yes(p: &Program, id: &str) {
    p.post(
        &format!("/decisions/{id}"),
        json!({"answer": "approve", "owner_code": CODE}),
    );
}

#[test]
fn each_clean_run_counts_once_and_the_count_is_in_the_receipts() {
    let mut p = program();
    assert_eq!(trusts(&p)[0]["text"], "0 of 20 clean runs");
    for n in 1..=7 {
        clean_run(&p);
        assert_eq!(clean(&p), n);
        p.restart();
        p.tick();
        assert_eq!(clean(&p), n, "after a restart");
    }
    let trust = &trusts(&p)[0];
    assert_eq!(
        *trust,
        json!({"level": "asks", "clean": 7, "needed": 20, "text": "7 of 20 clean runs", "can_step_back": false})
    );
    // Nothing but the count changes: the next run asks as always.
    let card = next_card(&p);
    assert_eq!(card["options"][0]["answer"], "send");
}

/// What the owner or a customer can do in the middle of a run, and what it does to the count.
#[test]
fn what_starts_the_count_again_and_what_does_not() {
    let again = [
        "undo",
        "no",
        "leave out",
        "STOP",
        "complaint",
        "refund",
        "anger",
        "yes, stop",
    ];
    let stays = [
        "no answer",
        "paid",
        "removed",
        "question",
        "go on",
        "owner's own answer undone",
    ];
    std::thread::scope(|s| {
        for (what, left) in again
            .map(|w| (w, 0))
            .into_iter()
            .chain(stays.map(|w| (w, 2)))
        {
            s.spawn(move || {
                let mut p = program();
                clean_run(&p);
                clean_run(&p);
                let card = next_card(&p);
                let to = card["messages"][0]["to"]["alias"]
                    .as_str()
                    .unwrap()
                    .to_string();
                let send = |p: &Program| p.decide(&card, json!({"answer": "send"}));
                let leaving = |p: &Program| {
                    p.get("/home")["leaving_soon"][0]["id"]
                        .as_str()
                        .unwrap()
                        .to_string()
                };
                match what {
                    "undo" => {
                        send(&p);
                        let id = leaving(&p);
                        p.post(&format!("/undo/{id}"), json!({}));
                    }
                    "no" => _ = p.decide(&card, json!({"answer": "dont_send"})),
                    "leave out" => {
                        _ = p.decide(&card, json!({"answer": "send", "leave_out": [to]}))
                    }
                    "STOP" => {
                        send(&p);
                        p.says(&to, "stop");
                    }
                    "complaint" => {
                        send(&p);
                        p.says(&to, "Saya kecewa dengan pesan ini");
                    }
                    "refund" => {
                        send(&p);
                        p.says(&to, "can I get a refund?");
                    }
                    "anger" => {
                        send(&p);
                        p.says(&to, "WHY DO YOU WRITE TO ME AGAIN");
                    }
                    "yes, stop" | "go on" => {
                        p.says(&to, "tolong jangan kirim pesan lagi ya");
                        let open = p.open();
                        let ask = open.iter().find(|c| c["kind"] == "customer_asks").unwrap();
                        let answer = if what == "go on" {
                            "go_on"
                        } else {
                            "they_stop"
                        };
                        p.decide(ask, json!({"answer": answer}));
                    }
                    "no answer" => {
                        p.post("/practice/skip", json!({"to": "day"}));
                        p.post("/practice/skip", json!({"to": "day"}));
                    }
                    "paid" => _ = p.post(&format!("/people/{to}"), json!({"paid": true})),
                    "removed" => _ = p.post(&format!("/people/{to}"), json!({"remove": true})),
                    "question" => {
                        p.says(&to, "is parking included?");
                    }
                    "owner's own answer undone" => {
                        p.says(&to, "is parking included?");
                        let open = p.open();
                        let ask = open.iter().find(|c| c["kind"] == "customer_asks").unwrap();
                        p.decide(ask, json!({"answer": "own_words", "text": "Yes, it is."}));
                        let id = leaving(&p);
                        p.post(&format!("/undo/{id}"), json!({}));
                    }
                    other => panic!("{other}"),
                }
                assert_eq!(clean(&p), left, "{what}");
                p.restart();
                p.tick();
                assert_eq!(clean(&p), left, "{what}, after a restart");
                let said = receipts(&p);
                assert!(!said.iter().any(|r| r.contains('_')), "{said:#?}");
                // Only a no of the owner is written down as one.
                let no = said
                    .iter()
                    .any(|r| r.starts_with("You said no to a message"));
                assert_eq!(no, ["no", "leave out"].contains(&what), "{what}: {said:#?}");
                let happened = match what {
                    "no answer" => "nobody answered for 24 hours",
                    "paid" => "not sent: it was already paid",
                    "removed" => "not sent: the person is off the list",
                    "STOP" | "yes, stop" => "not sent: the customer wrote STOP",
                    "undo" => "You took a message back",
                    _ => return,
                };
                assert!(
                    said.iter().any(|r| r.contains(happened)),
                    "{what}: {said:#?}"
                );
            });
        }
    });
}

/// The rest of a run that went wrong does not count, and the next one is the first again.
#[test]
fn a_run_that_went_wrong_does_not_count_itself() {
    let p = Program::new(true);
    let people: Vec<(&str, u8, u64)> = NAMES.iter().map(|n| (*n, 1, 5)).collect();
    p.approved(&people);
    let card = next_card(&p);
    p.decide(&card, json!({"answer": "send", "leave_out": ["K02"]}));
    skip(&p);
    assert_eq!(p.thread("K01").len(), 1);
    assert_eq!(clean(&p), 0);
    clean_run(&p);
    assert_eq!(clean(&p), 1);
}

/// All of it was sent, but somebody complained before it was over; and one of five was not needed
/// any more: neither is a clean run.
#[test]
fn a_run_counts_only_when_all_of_it_went_well() {
    for complaint in [true, false] {
        let mut p = Program::new(true);
        let people: Vec<(&str, u8, u64)> = NAMES.iter().map(|n| (*n, 1, 5)).collect();
        p.approved(&people);
        let card = next_card(&p);
        p.decide(&card, json!({"answer": "send"}));
        if complaint {
            p.says("K01", "I am disappointed");
        } else {
            p.post("/people/K01", json!({"paid": true}));
        }
        skip(&p);
        let sent = NAMES.len() - usize::from(!complaint);
        let got = (1..=5).filter(|n| !p.thread(&format!("K0{n}")).is_empty());
        assert_eq!(got.count(), sent);
        assert_eq!(p.get("/home")["leaving_soon"], json!([]));
        assert_eq!(clean(&p), 0, "complaint: {complaint}");
    }
}

#[test]
fn a_changed_version_starts_at_zero() {
    let p = program();
    clean_run(&p);
    clean_run(&p);
    p.add("Wati Misal", 9, 5);
    let id = p.get("/home")["automations"][0]["id"].clone();
    let path = format!("/automations/{}", id.as_str().unwrap());
    p.post(&path, json!({"action": "include_everyone"}));
    assert_eq!(clean(&p), 2, "nothing is approved yet");
    let open = p.open();
    say_yes(&p, open[0]["id"].as_str().unwrap());
    assert_eq!(clean(&p), 0);
    clean_run(&p);
    assert_eq!(clean(&p), 1);
}

#[test]
fn two_automations_do_not_share_a_count() {
    let p = program();
    let id = told(&p, "remind my customers two days before the invoice is due");
    say_yes(&p, &id);
    let count = |p: &Program| {
        let all = trusts(p);
        (
            all[0]["clean"].as_u64().unwrap(),
            all[1]["clean"].as_u64().unwrap(),
        )
    };
    let mut runs = 0;
    while count(&p).0.min(count(&p).1) < 2 {
        clean_run(&p);
        runs += 1;
        let (rent, invoice) = count(&p);
        assert_eq!(rent + invoice, runs);
    }
    // A no to one of them leaves the other alone.
    let before = count(&p);
    let card = next_card(&p);
    p.decide(&card, json!({"answer": "dont_send"}));
    let after = count(&p);
    assert!(
        after == (0, before.1) || after == (before.0, 0),
        "{before:?} {after:?}"
    );
}

/// The program ends after each receipt of a run, with the state from before or after it.
#[test]
fn a_crash_after_any_receipt_counts_the_run_once() {
    let p = program();
    clean_run(&p);
    let card = next_card(&p);
    let state = std::fs::read(p.folder.join("state.json")).unwrap();
    let old = std::fs::read(p.folder.join("receipts.jsonl"))
        .unwrap()
        .len();
    p.decide(&card, json!({"answer": "send"}));
    let yes = std::fs::read(p.folder.join("state.json")).unwrap();
    let said = std::fs::read(p.folder.join("receipts.jsonl"))
        .unwrap()
        .len();
    skip(&p);
    assert_eq!(clean(&p), 2);
    let now = std::fs::read(p.folder.join("state.json")).unwrap();
    let receipts = std::fs::read(p.folder.join("receipts.jsonl")).unwrap();
    let ends = (old..receipts.len()).filter(|i| receipts[*i] == b'\n');
    let mut places = 0;
    for end in ends {
        // A state that is newer than its receipts is refused, and that is tested elsewhere.
        for (which, state, from) in [
            ("before the yes", &state, old),
            ("after the yes", &yes, said),
            ("now", &now, receipts.len()),
        ] {
            if end + 1 < from {
                continue;
            }
            let mut q = Program::new(true);
            q.off();
            let _ = std::fs::remove_file(q.folder.join("state.previous.json"));
            std::fs::write(q.folder.join("state.json"), state).unwrap();
            std::fs::write(q.folder.join("receipts.jsonl"), &receipts[..=end]).unwrap();
            std::fs::copy(
                p.folder.join("mock-chat.jsonl"),
                q.folder.join("mock-chat.jsonl"),
            )
            .unwrap();
            q.restart();
            q.tick();
            for _ in 0..3 {
                for card in q.open() {
                    let answer = match card["kind"].as_str().unwrap() {
                        "send_messages" => "send",
                        "not_sure_it_arrived" => "it_was_sent",
                        other => panic!("{other}"),
                    };
                    q.decide(&card, json!({"answer": answer}));
                }
                q.clock.fetch_add(601, std::sync::atomic::Ordering::SeqCst);
                q.tick();
            }
            let place = format!("{which}, {end}");
            assert_eq!(clean(&q), 2, "{place}");
            places += 1;
        }
    }
    assert!(places >= 5, "{places}");
}

/// Found by Worker 3: the day said "On" while nothing could run, and an approval listed somebody who
/// wrote STOP as if they would get it.
#[test]
fn the_day_and_the_approval_say_who_and_what_does_not_run() {
    let mut p = program();
    let state = |p: &Program| p.get("/home")["automations"][0]["state_text"].clone();
    assert_eq!(state(&p), "On");
    p.post("/pause", json!({"on": true, "owner_code": null}));
    assert_eq!(state(&p), "On, but Reeve is paused");
    p.post("/pause", json!({"on": false, "owner_code": CODE}));
    p.says("K02", "STOP");
    p.add("Wati Misal", 9, 5);
    let id = p.get("/home")["automations"][0]["id"].clone();
    let path = format!("/automations/{}", id.as_str().unwrap());
    p.post(&path, json!({"action": "include_everyone"}));
    let card = p.only("approve_automation");
    let about = card["about"].to_string();
    assert!(
        about.contains("Budi Contoh (wrote STOP, gets nothing)"),
        "{about}"
    );
    assert!(about.contains("Sari Contoh, "), "{about}");
}

// ---- the offer, and running by itself (T-WF-959, T-WF-960) ----

fn offer(p: &Program) -> Option<Value> {
    p.open().into_iter().find(|c| c["kind"] == "more_trust")
}

const FILES: [&str; 3] = ["state.json", "receipts.jsonl", "mock-chat.jsonl"];
type Files = [Vec<u8>; 3];

fn files(p: &Program) -> Files {
    FILES.map(|f| std::fs::read(p.folder.join(f)).unwrap_or_default())
}

/// The program, started on these files at this time.
fn put(files: &Files, now: u64) -> Program {
    let mut p = Program::new(true);
    p.off();
    let _ = std::fs::remove_file(p.folder.join("state.previous.json"));
    for (name, bytes) in FILES.iter().zip(files) {
        std::fs::write(p.folder.join(name), bytes).unwrap();
    }
    p.clock.store(now, std::sync::atomic::Ordering::SeqCst);
    p.restart();
    p
}

/// 19 clean runs, one before the offer. Made once, and started again for each test.
fn almost() -> Program {
    static MADE: OnceLock<(Files, u64)> = OnceLock::new();
    let (made, now) = MADE.get_or_init(|| {
        let p = program();
        for n in 1..20 {
            clean_run(&p);
            assert_eq!(offer(&p), None, "after {n}");
        }
        assert_eq!(clean(&p), u64::from(NEEDED) - 1);
        (files(&p), p.now())
    });
    put(made, *now)
}

/// Five people with one due day, 20 clean runs of five messages, and the owner's yes.
fn five_at_once() -> Program {
    static MADE: OnceLock<(Files, u64)> = OnceLock::new();
    let (made, now) = MADE.get_or_init(|| {
        let p = Program::new(true);
        let people: Vec<(&str, u8, u64)> = NAMES.iter().map(|n| (*n, 1, 5)).collect();
        p.approved(&people);
        for _ in 0..NEEDED {
            clean_run(&p);
        }
        yes(&p);
        (files(&p), p.now())
    });
    put(made, *now)
}

fn yes(p: &Program) {
    let card = offer(p).unwrap();
    p.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
}

fn level(p: &Program) -> String {
    trusts(p)[0]["level"].as_str().unwrap().into()
}

/// 20 clean runs and the owner's yes.
fn trusted() -> Program {
    let p = almost();
    clean_run(&p);
    yes(&p);
    assert_eq!(level(&p), "by_itself");
    p
}

/// Goes on until a run started, and gives what is on its way.
fn next_run(p: &Program) -> Vec<Value> {
    for _ in 0..40 {
        let leaving = p.get("/home")["leaving_soon"].as_array().unwrap().clone();
        let asks = p.open().iter().any(|c| c["kind"] == "send_messages");
        if !leaving.is_empty() || asks {
            return leaving;
        }
        skip(p);
    }
    panic!("no run");
}

fn sent_alone(p: &Program) -> usize {
    p.get("/home")["by_itself"].as_array().unwrap().len()
}

fn messages(p: &Program) -> usize {
    (1..=9)
        .map(|n| {
            p.thread(&format!("K0{n}"))
                .iter()
                .filter(|(f, _)| f == "business")
                .count()
        })
        .sum()
}

fn ask_again(p: &Program) -> (u16, Value) {
    let id = p.get("/home")["automations"][0]["id"].clone();
    let path = format!("/automations/{}", id.as_str().unwrap());
    p.call_post(&path, json!({"action": "ask_again"}))
}

#[test]
fn nineteen_is_not_enough_twenty_is_offered_and_only_the_code_says_yes() {
    let mut p = almost();
    clean_run(&p);
    let card = offer(&p).unwrap();
    assert_eq!(card["needs_code"], true);
    assert_eq!(card["about"].as_array().unwrap().len(), 3);
    let offered = "clean runs. Reeve has an offer for you in your decisions.";
    assert_eq!(trusts(&p)[0]["text"], format!("20 {offered}"));
    let path = format!("/decisions/{}", card["id"].as_str().unwrap());
    for body in [
        json!({"answer": "approve"}),
        json!({"answer": "approve", "owner_code": "000000"}),
        json!({"answer": "always"}),
    ] {
        p.refused(&path, body);
        assert_eq!(level(&p), "asks");
    }
    assert!(ask_again(&p).0 != 200, "it asks already");
    p.restart();
    assert!(offer(&p).is_some(), "still open after a restart");
    yes(&p);
    p.restart();
    assert_eq!(level(&p), "by_itself");
    assert_eq!(offer(&p), None);
    // A second answer to the same card.
    p.refused(&path, json!({"answer": "approve", "owner_code": CODE}));
}

#[test]
fn after_the_yes_the_usual_ones_go_by_themselves_with_ten_minutes_and_a_receipt() {
    let mut p = trusted();
    let before = messages(&p);
    let leaving = next_run(&p);
    assert_eq!(leaving.len(), 1);
    assert_eq!(leaving[0]["by_itself"], true);
    assert!(p.open().is_empty(), "nobody is asked");
    assert_eq!(messages(&p), before, "ten minutes first");
    p.clock.fetch_add(599, std::sync::atomic::Ordering::SeqCst);
    p.tick();
    assert_eq!(messages(&p), before);
    p.clock.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    p.tick();
    assert_eq!(messages(&p), before + 1);
    let home = p.get("/home");
    let line = home["by_itself"][0]["text"].as_str().unwrap();
    assert!(
        line.starts_with("Sent to ") && line.ends_with(": Rent reminders"),
        "{line}"
    );
    p.restart();
    p.tick();
    assert_eq!((messages(&p), sent_alone(&p)), (before + 1, 1));
    let receipts = p.get("/receipts").to_string();
    assert!(receipts.contains("A usual message waits ten minutes and then leaves by itself"));
    assert!(receipts.contains("You let Reeve send the usual ones without asking"));
    assert!(!receipts.contains("ask_if"));
    // The list is about today only.
    p.post("/practice/skip", json!({"to": "day"}));
    let home = p.get("/home");
    let today = &home["by_itself"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|l| l["text"] == line)
        .count();
    assert_eq!(*today, 0);
}

/// Everything that is not like before is a question, and the usual ones do not wait for it.
#[test]
fn the_unusual_asks_and_says_why() {
    std::thread::scope(|s| {
        for (what, why) in [
            ("amount", "not the one of last time"),
            ("question", "still waits for you"),
            ("may mean stop", "still waits for you"),
            ("more", "More messages than"),
            ("name", "not the one in the last message"),
        ] {
            s.spawn(move || {
                let mut p = trusted();
                match what {
                    "amount" => {
                        for n in 1..=5 {
                            p.post(&format!("/people/K0{n}"), json!({"amount": 7}));
                        }
                    }
                    "more" => {
                        for n in 1..=5 {
                            p.post(&format!("/people/K0{n}"), json!({"due_day": 20}));
                        }
                    }
                    "name" => {
                        // The same amounts, another name: the text would greet somebody the owner
                        // never saw in it. It asks, also after a restart.
                        for n in 1..=5 {
                            p.post(
                                &format!("/people/K0{n}"),
                                json!({"name": format!("Nama Baru {n}")}),
                            );
                        }
                        p.restart();
                    }
                    words => {
                        // The next one to get a message.
                        skip(&p);
                        let to = next_run(&p)[0]["to"]["alias"].as_str().unwrap()[2..]
                            .parse::<u8>()
                            .unwrap();
                        skip(&p);
                        let to = format!("K0{}", to % 5 + 1);
                        let text = if words == "question" {
                            "is parking included?"
                        } else {
                            "tolong jangan kirim pesan lagi ya"
                        };
                        p.says(&to, text);
                    }
                }
                let before = messages(&p);
                let mut card = None;
                for _ in 0..12 {
                    let open = p.open();
                    card = open.into_iter().find(|c| c["kind"] == "send_messages");
                    if card.is_some() || !next_run(&p).is_empty() {
                        break;
                    }
                }
                let card =
                    card.or_else(|| p.open().into_iter().find(|c| c["kind"] == "send_messages"));
                let card = card.unwrap_or_else(|| panic!("{what}: {:#}", p.get("/home")));
                assert!(card["about"].to_string().contains(why), "{what}: {card:#}");
                assert_eq!(messages(&p), before, "{what}");
                assert_eq!(level(&p), "by_itself", "a question is no setback");
            });
        }
    });
}

/// A state from before the names were kept has none: the first message asks, once, and says why.
#[test]
fn an_older_state_without_the_names_asks_once() {
    let mut p = trusted();
    p.off();
    let path = p.folder.join("state.json");
    let text = std::fs::read_to_string(&path).unwrap();
    let mut lines = text.lines().filter(|l| !l.is_empty());
    let mut label: Value = serde_json::from_str(lines.next().unwrap()).unwrap();
    let mut state: Value = serde_json::from_str(lines.next().unwrap()).unwrap();
    let mut had = 0;
    for automation in state["automations"].as_array_mut().unwrap() {
        if let Some(trust) = automation["trust"].as_object_mut() {
            had += usize::from(trust.remove("names").is_some());
        }
    }
    assert!(had > 0, "the state kept the names of the last messages");
    let state = serde_json::to_string(&state).unwrap();
    label["sha256"] = json!(reeve_receipts::sha256_hex(state.as_bytes()));
    std::fs::write(&path, format!("{label}\n{state}\n")).unwrap();
    let _ = std::fs::remove_file(p.folder.join("state.previous.json"));
    p.restart();
    let before = messages(&p);
    let mut card = None;
    for _ in 0..12 {
        card = p.open().into_iter().find(|c| c["kind"] == "send_messages");
        if card.is_some() || !next_run(&p).is_empty() {
            break;
        }
    }
    let card = card
        .or_else(|| p.open().into_iter().find(|c| c["kind"] == "send_messages"))
        .unwrap_or_else(|| panic!("{:#}", p.get("/home")));
    assert!(card["about"].to_string().contains("not the one in the last message"), "{card:#}");
    assert_eq!(messages(&p), before);
    assert_eq!(level(&p), "by_itself", "a question is no setback");
    // No name is in a receipt.
    assert!(!p.get("/receipts").to_string().contains("Nama"));
}

/// The program was off all day and is started at nine in the evening: nothing of that run goes by
/// itself, not in the night and not the next morning (T-PL-963).
#[test]
fn a_run_that_starts_in_the_night_asks() {
    let mut p = five_at_once();
    let next = p.get("/home")["automations"][0]["next_run"]["at"]
        .as_u64()
        .unwrap();
    // The practice clock is ahead of the one of the test.
    let now = p.get("/status")["now"]["at"].as_u64().unwrap();
    let before = messages(&p);
    p.off();
    // Runs start at 08:00.
    p.clock
        .fetch_add(next - now + 13 * 3_600, std::sync::atomic::Ordering::SeqCst);
    p.restart();
    p.tick();
    assert_eq!(p.get("/home")["leaving_soon"], json!([]));
    let card = p.only("send_messages");
    assert_eq!(card["messages"].as_array().unwrap().len(), 5);
    assert!(card["reason"].as_str().unwrap().contains("in the night"));
    p.wait(20 * 3_600);
    assert_eq!(messages(&p), before);
    assert_eq!(level(&p), "by_itself", "a late run is no setback");
}

/// T-PL-968: a day that was missed is not caught up without a yes, also when that run may go by itself.
#[test]
fn a_run_of_another_day_asks_also_when_it_may_go_by_itself() {
    let mut p = five_at_once();
    let next = p.get("/home")["automations"][0]["next_run"]["at"].clone();
    let now = p.get("/status")["now"]["at"].as_u64().unwrap();
    let before = messages(&p);
    p.off();
    // Runs start at 08:00. It is ten o'clock on the day after.
    let ahead = next.as_u64().unwrap() - now + 26 * 3_600;
    p.clock
        .fetch_add(ahead, std::sync::atomic::Ordering::SeqCst);
    p.restart();
    p.tick();
    assert_eq!(p.get("/home")["leaving_soon"], json!([]));
    let card = p.only("send_messages");
    assert_eq!(card["messages"].as_array().unwrap().len(), 5);
    assert_eq!(card["about"][0]["label"], "Late");
    p.wait(3_600);
    assert_eq!(messages(&p), before);
    assert_eq!(level(&p), "by_itself", "a missed run is no setback");
}

/// One run with a usual and an unusual message in it.
#[test]
fn the_usual_ones_of_a_run_do_not_wait_for_the_unusual_one() {
    let p = five_at_once();
    p.post("/people/K02", json!({"amount": 7}));
    let leaving = next_run(&p);
    assert_eq!(leaving.len(), 4);
    let card = p.only("send_messages");
    assert_eq!(card["messages"].as_array().unwrap().len(), 1);
    assert_eq!(card["messages"][0]["to"]["alias"], "K02");
    p.decide(&card, json!({"answer": "send"}));
    let before = messages(&p);
    skip(&p);
    assert_eq!(messages(&p), before + 5);
    // The new amount is the usual one from now on.
    assert_eq!(next_run(&p).len(), 5);
    assert!(p.open().is_empty());
}

/// Nothing was on its way: the answer does not say that something waits.
#[test]
fn asking_again_with_nothing_on_its_way_says_only_that() {
    let p = five_at_once();
    let (code, said) = ask_again(&p);
    assert_eq!(code, 200);
    assert_eq!(said["message"], "Reeve asks you each time again.");
    assert_eq!(p.get("/home")["leaving_soon"], json!([]));
}

/// An undo, a no, a STOP, a complaint and the press on the day: asking again, at once, and what was on
/// its way becomes a question.
#[test]
fn anything_wrong_brings_the_asking_back() {
    std::thread::scope(|s| {
        for what in ["undo", "ask again", "complaint", "STOP", "no"] {
            s.spawn(move || {
                let mut p = five_at_once();
                if what == "no" {
                    p.post("/people/K01", json!({"amount": 7}));
                }
                let leaving = next_run(&p);
                let before = messages(&p);
                match what {
                    "undo" => {
                        let mine = leaving.iter().find(|l| l["to"]["alias"] == "K01").unwrap();
                        let id = mine["id"].as_str().unwrap();
                        let (_, said) = p.call_post(&format!("/undo/{id}"), json!({}));
                        let said = said["message"].as_str().unwrap();
                        assert!(said.ends_with("Reeve asks you each time again."), "{said}");
                    }
                    "ask again" => {
                        let (code, said) = ask_again(&p);
                        assert_eq!(code, 200);
                        assert!(said["message"].as_str().unwrap().contains("on its way"));
                        let said = receipts(&p);
                        assert!(
                            said.iter()
                                .any(|r| r.starts_with("You want to be asked each time again")),
                            "{said:#?}"
                        );
                        assert!(!said.iter().any(|r| r.contains("You said no")), "{said:#?}");
                    }
                    "complaint" => _ = p.says("K01", "I am disappointed with this"),
                    "STOP" => _ = p.says("K01", "STOP"),
                    "no" => _ = p.decide(&p.only("send_messages"), json!({"answer": "dont_send"})),
                    other => panic!("{other}"),
                }
                p.tick();
                assert_eq!(level(&p), "asks", "{what}");
                assert_eq!(clean(&p), 0, "{what}");
                let home = p.get("/home");
                assert_eq!(home["leaving_soon"], json!([]), "{what}");
                let line = ": Reeve asks you each time again";
                assert_eq!(home.to_string().matches(line).count(), 1, "{what}");
                p.restart();
                p.clock
                    .fetch_add(3_600, std::sync::atomic::Ordering::SeqCst);
                p.tick();
                assert_eq!(messages(&p), before, "{what}: left without a question");
                let open = p.open();
                let card = open.iter().find(|c| c["kind"] == "send_messages").unwrap();
                let to = card["messages"].as_array().unwrap().iter();
                let to: Vec<&str> = to.map(|m| m["to"]["alias"].as_str().unwrap()).collect();
                let all = matches!(what, "ask again" | "complaint");
                assert_eq!(to.contains(&"K01"), all, "{what}");
                assert_eq!(to.len(), 4 + usize::from(all), "{what}");
                p.decide(card, json!({"answer": "send"}));
                p.clock.fetch_add(601, std::sync::atomic::Ordering::SeqCst);
                p.tick();
                assert_eq!(messages(&p), before + to.len(), "{what}");
                // The month after it asks from the start.
                assert_eq!(next_run(&p).len(), 0, "{what}");
            });
        }
    });
}

#[test]
fn a_no_starts_the_count_again_and_the_offer_comes_after_twenty_more() {
    let p = almost();
    clean_run(&p);
    let card = offer(&p).unwrap();
    p.decide(&card, json!({"answer": "keep_asking"}));
    assert_eq!(
        (offer(&p), level(&p).as_str(), clean(&p)),
        (None, "asks", 0)
    );
    assert_eq!(trusts(&p)[0]["text"], "0 of 20 clean runs");
    for _ in 1..NEEDED {
        clean_run(&p);
        assert_eq!(offer(&p), None);
    }
    clean_run(&p);
    assert!(offer(&p).is_some());
}

/// A shop with one due day needs twenty months for twenty runs: a week without an answer may not
/// cost it the count. The offer closes, and the next clean run brings it again.
#[test]
fn silence_keeps_the_asking_and_the_count() {
    let mut p = almost();
    clean_run(&p);
    let line = |p: &Program| trusts(p)[0]["text"].as_str().unwrap().to_string();
    let first = offer(&p).unwrap();
    let said = "clean runs. Reeve has an offer for you in your decisions.";
    assert_eq!(line(&p), format!("20 {said}"));
    for _ in 0..7 {
        p.post("/practice/skip", json!({"to": "day"}));
    }
    p.restart();
    p.tick();
    assert_eq!(
        (offer(&p), level(&p).as_str(), clean(&p)),
        (None, "asks", 20)
    );
    assert_eq!(
        line(&p),
        "At least 20 clean ones. Reeve still asks you each time."
    );
    let path = format!("/decisions/{}", first["id"].as_str().unwrap());
    p.refused(&path, json!({"answer": "approve", "owner_code": CODE}));
    clean_run(&p);
    // Never "21 of 20".
    assert_eq!(line(&p), format!("21 {said}"));
    assert_ne!(offer(&p).unwrap()["id"], first["id"]);
    yes(&p);
    assert_eq!(level(&p), "by_itself");
}

/// A complaint or a change while the offer is open takes it away.
#[test]
fn the_offer_goes_when_its_reason_goes() {
    for change in [false, true] {
        let mut p = almost();
        clean_run(&p);
        let card = offer(&p).unwrap();
        if change {
            p.add("Wati Misal", 9, 5);
            let id = p.get("/home")["automations"][0]["id"].clone();
            let path = format!("/automations/{}", id.as_str().unwrap());
            p.post(&path, json!({"action": "include_everyone"}));
            let open = p.open();
            let wait = open
                .iter()
                .find(|c| c["kind"] == "approve_automation")
                .unwrap();
            say_yes(&p, wait["id"].as_str().unwrap());
        } else {
            p.says("K01", "this is a scam");
        }
        assert_eq!(offer(&p), None);
        let path = format!("/decisions/{}", card["id"].as_str().unwrap());
        p.refused(&path, json!({"answer": "approve", "owner_code": CODE}));
        assert_eq!((level(&p).as_str(), clean(&p)), ("asks", 0));
    }
}

/// A change of a trusted automation asks again from zero, also when it is only one more person.
#[test]
fn a_changed_version_of_a_trusted_automation_asks() {
    let p = trusted();
    p.add("Wati Misal", 9, 5);
    let id = p.get("/home")["automations"][0]["id"].clone();
    let path = format!("/automations/{}", id.as_str().unwrap());
    p.post(&path, json!({"action": "include_everyone"}));
    let open = p.open();
    say_yes(&p, open[0]["id"].as_str().unwrap());
    assert_eq!((level(&p).as_str(), clean(&p)), ("asks", 0));
    assert!(next_run(&p).is_empty());
}

/// The program ends after every receipt of the yes, of a run by itself, of an undo and of the press,
/// with the state from before. Nothing is sent twice, and no crash gives more freedom than the owner
/// gave.
#[test]
fn a_crash_after_any_receipt_never_gives_more_freedom() {
    let p = almost();
    clean_run(&p);
    let mut places = Vec::new();
    let mut step = |p: &Program, what: &'static str, act: &dyn Fn(&Program)| {
        let before = files(p);
        act(p);
        let after = files(p);
        for end in before[1].len()..after[1].len() {
            if after[1][end] == b'\n' {
                let new = String::from_utf8_lossy(&after[1][before[1].len()..=end]).into_owned();
                let chat = if new.contains("\"message_sent\"") {
                    &after[2]
                } else {
                    &before[2]
                };
                places.push((
                    what,
                    before[0].clone(),
                    after[1][..=end].to_vec(),
                    chat.clone(),
                    p.now(),
                ));
            }
        }
    };
    step(&p, "yes", &|p| yes(p));
    step(&p, "run", &|p| _ = next_run(p));
    step(&p, "send", &|p| skip(p));
    step(&p, "run", &|p| _ = next_run(p));
    step(&p, "undo", &|p| {
        let id = p.get("/home")["leaving_soon"][0]["id"].clone();
        p.post(&format!("/undo/{}", id.as_str().unwrap()), json!({}));
    });
    assert!(places.len() >= 10, "{}", places.len());
    std::thread::scope(|s| {
        for (what, state, receipts, chat, now) in places {
            s.spawn(move || {
                let mut q = put(&[state, receipts.clone(), chat], now);
                q.restart();
                assert_ne!(q.get("/status")["mode"], "stopped", "{what}");
                let text = String::from_utf8_lossy(&receipts).into_owned();
                match what {
                    // The state still asks; the owner is asked once more.
                    "yes" => {
                        q.tick();
                        assert_eq!(level(&q), "asks");
                        yes(&q);
                        assert_eq!(level(&q), "by_itself");
                    }
                    "undo" => {
                        q.tick();
                        assert!(text.contains("\"undo\""));
                        assert_eq!(level(&q), "asks");
                    }
                    _ => {}
                }
                for _ in 0..4 {
                    q.tick();
                    for card in q.open() {
                        if card["kind"] == "not_sure_it_arrived" {
                            q.decide(&card, json!({"answer": "it_was_sent"}));
                        }
                    }
                    q.clock.fetch_add(601, std::sync::atomic::Ordering::SeqCst);
                }
                // One message for each person and each due date.
                for n in 1..=5 {
                    let mut all = q.thread(&format!("K0{n}"));
                    let count = all.len();
                    all.dedup();
                    assert_eq!(all.len(), count, "{what}: twice");
                }
                assert_eq!(q.get("/receipts")["adds_up"], true);
            });
        }
    });
}

/// One undo turns the other messages of the run into questions. A program that ends in between, before
/// that was saved, loses none of them.
#[test]
fn a_crash_while_a_run_goes_back_to_asking_loses_nobody() {
    let p = five_at_once();
    let leaving = next_run(&p);
    assert_eq!(leaving.len(), 5);
    let old = files(&p);
    let id = leaving[0]["id"].as_str().unwrap();
    p.post(&format!("/undo/{id}"), json!({}));
    let new = files(&p);
    let ends = (old[1].len()..new[1].len()).filter(|end| new[1][*end] == b'\n');
    let ends: Vec<usize> = ends.collect();
    assert!(ends.len() >= 10, "{}", ends.len());
    std::thread::scope(|s| {
        for end in ends {
            let (p, old, new) = (&p, &old, &new);
            s.spawn(move || {
                let cut = [old[0].clone(), new[1][..=end].to_vec(), old[2].clone()];
                let q = put(&cut, p.now());
                q.tick();
                let asked = q
                    .open()
                    .into_iter()
                    .filter(|c| c["kind"] == "send_messages");
                let asked = asked.map(|c| c["messages"].as_array().unwrap().len());
                let going = q.get("/home")["leaving_soon"].as_array().unwrap().len();
                let all = asked.sum::<usize>() + going;
                assert!((4..=5).contains(&all), "{all} at {end}: {:#?}", q.open());
            });
        }
    });
}

/// Somebody who was in the approved version all along but never got a message from it is new.
#[test]
fn somebody_who_never_got_a_message_is_a_question() {
    let p = program();
    for _ in 0..NEEDED {
        p.post("/people/K05", json!({"paid": true}));
        clean_run(&p);
    }
    assert!(p.thread("K05").is_empty());
    yes(&p);
    p.post("/people/K05", json!({"paid": false}));
    for _ in 0..5 {
        let leaving = next_run(&p);
        if leaving.is_empty() {
            let card = p.only("send_messages");
            assert_eq!(card["messages"][0]["to"]["alias"], "K05");
            assert!(card["about"]
                .to_string()
                .contains("not written to them before"));
            return;
        }
        assert_ne!(leaving[0]["to"]["alias"], "K05", "went without a question");
        skip(&p);
    }
    panic!("no question");
}

// ---- T-VF-955: attacks on the trust in automations ----

/// The chat could not be written, so what goes by itself waits for another try. A complaint or
/// "ask me again" in between makes it a question like the rest.
#[test]
fn what_has_to_be_tried_again_does_not_go_by_itself_after_a_complaint() {
    std::thread::scope(|s| {
        for what in ["complaint", "ask again"] {
            s.spawn(move || {
                let mut p = five_at_once();
                assert_eq!(next_run(&p).len(), 5);
                let before = messages(&p);
                let chat = p.folder.join("mock-chat.jsonl");
                let mode = |bits: u32| {
                    use std::os::unix::fs::PermissionsExt;
                    std::fs::set_permissions(&chat, std::fs::Permissions::from_mode(bits)).unwrap();
                };
                mode(0o444);
                p.clock.fetch_add(601, std::sync::atomic::Ordering::SeqCst);
                p.tick();
                mode(0o644);
                assert_eq!(messages(&p), before, "the first try failed");
                match what {
                    "complaint" => _ = p.says("K01", "I am disappointed with this"),
                    _ => assert_eq!(ask_again(&p).0, 200),
                }
                p.clock.fetch_add(601, std::sync::atomic::Ordering::SeqCst);
                p.tick();
                assert_eq!(messages(&p), before, "{what}: left without a question");
                let card = p.open().into_iter().find(|c| c["kind"] == "send_messages");
                p.decide(&card.unwrap(), json!({"answer": "send"}));
                p.clock.fetch_add(601, std::sync::atomic::Ordering::SeqCst);
                p.tick();
                assert_eq!(messages(&p), before + 5, "{what}");
            });
        }
    });
}

/// The program ended between the owner's yes in the receipts and the new scope. The card comes
/// again; a "keep asking me" on it is the end of it.
#[test]
fn keep_asking_after_half_a_yes_is_the_end_of_it() {
    let p = almost();
    clean_run(&p);
    let before = files(&p);
    yes(&p);
    let after = files(&p);
    let receipts = String::from_utf8(after[1].clone()).unwrap();
    let mut end = before[1].len();
    for line in receipts[end..].split_inclusive('\n') {
        end += line.len();
        if line.contains("ask_if_unusual") {
            break;
        }
    }
    assert!(end < after[1].len(), "the scope comes after the yes");
    let cut = [
        before[0].clone(),
        after[1][..end].to_vec(),
        before[2].clone(),
    ];
    let q = put(&cut, p.now());
    q.tick();
    assert_eq!(level(&q), "asks");
    let card = offer(&q).expect("asked again");
    q.decide(&card, json!({"answer": "keep_asking"}));
    q.tick();
    assert_eq!(
        (offer(&q), level(&q).as_str(), clean(&q)),
        (None, "asks", 0)
    );
    clean_run(&q);
    assert_eq!((offer(&q), clean(&q)), (None, 1));
}

/// The program ends after every receipt of a complaint, and of "ask me again", while five messages
/// are on their way by themselves. Afterwards none leaves without a question, and none is lost.
#[test]
fn a_crash_while_going_back_to_asking_neither_sends_nor_loses() {
    let mut p = five_at_once();
    assert_eq!(next_run(&p).len(), 5);
    let before = messages(&p);
    let start = files(&p);
    let mut places = Vec::new();
    for what in ["complaint", "ask again"] {
        let mut q = put(&start, p.now());
        match what {
            "complaint" => _ = q.says("K01", "I am disappointed with this"),
            _ => assert_eq!(ask_again(&q).0, 200),
        }
        let after = files(&q);
        for end in start[1].len()..after[1].len() {
            if after[1][end] == b'\n' {
                // The words of the customer were in the chat before anything was done with them.
                let cut = [
                    start[0].clone(),
                    after[1][..=end].to_vec(),
                    after[2].clone(),
                ];
                places.push((what, end, cut, q.now()));
            }
        }
    }
    p.off();
    assert!(places.len() >= 12, "{}", places.len());
    std::thread::scope(|s| {
        for (what, end, cut, now) in places {
            s.spawn(move || {
                let q = put(&cut, now);
                assert_ne!(q.get("/status")["mode"], "stopped", "{what} {end}");
                q.clock.fetch_add(601, std::sync::atomic::Ordering::SeqCst);
                q.tick();
                q.tick();
                assert_eq!(level(&q), "asks", "{what} {end}");
                assert_eq!(
                    messages(&q),
                    before,
                    "{what} {end}: left without a question"
                );
                for card in q.open() {
                    if card["kind"] == "send_messages" {
                        q.decide(&card, json!({"answer": "send"}));
                    }
                }
                q.clock.fetch_add(601, std::sync::atomic::Ordering::SeqCst);
                q.tick();
                assert_eq!(messages(&q), before + 5, "{what} {end}");
                assert_eq!(q.get("/receipts")["adds_up"], true);
            });
        }
    });
}

/// Words that only may mean stop: until the owner has said what they meant, nothing for that person
/// is put on its way by itself. It is a question, like anything open.
#[test]
fn somebody_whose_words_may_mean_stop_is_a_question() {
    let mut p = five_at_once();
    p.says("K01", "tolong berhenti kirim");
    let leaving = next_run(&p);
    assert_eq!(leaving.len(), 4, "{leaving:#?}");
    assert!(leaving.iter().all(|l| l["to"]["alias"] != "K01"));
}

/// Nobody knows if the last message to K01 arrived, and the owner has not said. The next one to
/// them is a question.
#[test]
fn somebody_with_an_unsure_message_is_a_question() {
    let p = five_at_once();
    assert_eq!(next_run(&p).len(), 5);
    let before = files(&p);
    p.clock.fetch_add(601, std::sync::atomic::Ordering::SeqCst);
    p.tick();
    let after = files(&p);
    let receipts = String::from_utf8(after[1].clone()).unwrap();
    let mut end = before[1].len();
    for line in receipts[end..].split_inclusive('\n') {
        end += line.len();
        if line.contains("send_started") {
            break;
        }
    }
    // The program ended after it began to send, and before it knew.
    let cut = [
        before[0].clone(),
        after[1][..end].to_vec(),
        before[2].clone(),
    ];
    let q = put(&cut, p.now());
    q.tick();
    let unsure = q
        .open()
        .into_iter()
        .find(|c| c["kind"] == "not_sure_it_arrived");
    let unsure = unsure.expect("asked about it");
    let alias = unsure["customer"]["person"]["alias"].clone();
    let alias = alias.as_str().unwrap_or("K01").to_string();
    // The other four leave; then the next month comes.
    for _ in 0..4 {
        q.clock.fetch_add(601, std::sync::atomic::Ordering::SeqCst);
        q.tick();
    }
    let leaving = next_run(&q);
    assert_eq!(leaving.len(), 4, "{leaving:#?}");
    assert!(leaving.iter().all(|l| l["to"]["alias"] != alias.as_str()));
    // A week has passed, so that run is over. A message that was only started was not sent.
    assert_eq!(clean(&q), 0, "the run with the unsure one");
}

/// A yes to all of it, and one message ends before it leaves: that run does not count.
#[test]
fn a_run_with_a_message_that_was_not_sent_does_not_count() {
    let p = program();
    clean_run(&p);
    let card = next_card(&p);
    let alias = card["messages"][0]["to"]["alias"]
        .as_str()
        .unwrap()
        .to_string();
    p.decide(&card, json!({"answer": "send"}));
    p.post(&format!("/people/{alias}"), json!({"paid": true}));
    skip(&p);
    assert!(p.thread(&alias).is_empty());
    assert_eq!(clean(&p), 1);
    clean_run(&p);
    assert_eq!(clean(&p), 2);
}
