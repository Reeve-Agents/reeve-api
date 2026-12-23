//! T-WF-951, T-WF-952: "tell Reeve" on the real program, through its routes: the questions come one
//! at a time, a nonsense answer changes nothing, the conversation is still there after a restart,
//! and what Reeve cannot do is said plainly. Every name and amount is invented.

mod common;

use common::Program;
use reeve_app::api::Tongue;
use reeve_app::web::Method;
use serde_json::{json, Value};

fn tell(p: &Program, words: &str) -> Value {
    p.post("/tell", json!({"words": words, "pasted": null}))
}

fn answer(p: &Program, told: &Value, what: &str) -> Value {
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    p.post(&path, json!({"answer": what}))
}

fn path_of(told: &Value) -> String {
    format!("/tell/{}", told["id"].as_str().unwrap())
}

#[test]
fn a_vague_sentence_is_asked_one_thing_at_a_time_and_survives_a_restart() {
    let mut p = Program::new(false);
    p.set_up();
    let told = tell(&p, "remind my customers");
    assert_eq!(told["step"], "question");
    assert_eq!(told["question"]["options"][0]["answer"], "rent");
    assert_eq!(told["question"]["options"][0]["recommended"], true);

    // Leave and come back: the same question is there.
    p.restart();
    assert_eq!(p.get("/tell")["current"], told);

    let told = answer(&p, &told, "rent");
    assert_eq!(
        told["step"], "question",
        "the days come next, one question at a time"
    );
    let recommended: Vec<&Value> = told["question"]["options"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["recommended"] == true)
        .collect();
    assert_eq!(recommended.len(), 1);
    assert_eq!(recommended[0]["answer"], "3");
    p.restart();
    assert_eq!(p.get("/tell")["current"], told);

    // The days are answered, nobody is on the list: Reeve asks for people in the same place.
    let told = answer(&p, &told, "3");
    assert_eq!(told["step"], "needs_people");
    assert!(told["question"].is_null());
    p.restart();
    assert_eq!(p.get("/tell")["current"]["step"], "needs_people");
    p.add("Sari Contoh", 1, 1_500_000);
    let told = p.post(&path_of(&told), json!({"go_on": true}));
    assert_eq!(told["step"], "proposal");
    assert_eq!(told["proposal"]["days_before"], 3);
    assert_eq!(told["proposal"]["name"], "Rent reminders");
    p.restart();
    assert_eq!(p.get("/tell")["current"]["step"], "proposal");
}

#[test]
fn a_nonsense_answer_is_refused_and_changes_nothing() {
    let p = Program::new(false);
    p.set_up();
    let told = tell(&p, "remind my customers");
    let before = p.get("/tell");
    for bad in [
        "",
        "banana",
        "RENT",
        "rent ",
        "<b>rent</b>",
        "3",
        "-1",
        "999",
        "x'; drop table people;--",
    ] {
        let (status, _) = p.refused(&path_of(&told), json!({"answer": bad}));
        assert_eq!(status, 422, "{bad:?}");
        assert_eq!(p.get("/tell"), before, "{bad:?} changed something");
    }
    // The kind is answered; now the days are open, and the kind or a day that was not offered is refused.
    let told = answer(&p, &told, "invoice");
    let before = p.get("/tell");
    for bad in ["rent", "invoice", "2", "03", "0", "7 ", "seven", "28"] {
        assert_eq!(
            p.refused(&path_of(&told), json!({"answer": bad})).0,
            422,
            "{bad:?}"
        );
        assert_eq!(p.get("/tell"), before, "{bad:?} changed something");
    }
    // One kind of answer in one call, never two: a call with two parts is refused too.
    assert_eq!(
        p.refused(&path_of(&told), json!({"answer": "3", "drop": true}))
            .0,
        422
    );
    assert_eq!(p.get("/tell"), before);
}

#[test]
fn a_sentence_that_says_everything_asks_nothing_and_a_sentence_after_it_starts_over() {
    let p = Program::new(false);
    p.set_up();
    p.add("Sari Contoh", 1, 1_500_000);
    let told = tell(&p, "remind my tenants three days before the rent is due");
    assert_eq!(told["step"], "proposal");
    assert!(told["question"].is_null());
    // Another sentence replaces the first one: one conversation is open at a time.
    let again = tell(&p, "remind my customers");
    assert_eq!(again["step"], "question");
    assert_ne!(again["id"], told["id"]);
    assert_eq!(p.get("/tell")["current"]["id"], again["id"]);
    // The old conversation is gone: answering it is refused as no longer there.
    let (status, _) = p.refused(&path_of(&told), json!({"answer": "rent"}));
    assert!(status == 404 || status == 409, "{status}");
}

#[test]
fn what_reeve_cannot_do_is_said_plainly_and_nothing_is_set_up() {
    let p = Program::new(false);
    p.set_up();
    for (words, in_english, in_indonesian) in [
        (
            "ingatkan yang telat bayar 2 hari setelah jatuh tempo",
            "after the due day",
            "setelah hari jatuh tempo",
        ),
        (
            "remind customers who are late two days after the invoice is due",
            "after the due day",
            "setelah hari jatuh tempo",
        ),
        (
            "post a promo on Instagram every day",
            "cannot prepare or publish posts",
            "belum bisa menyiapkan atau menerbitkan unggahan",
        ),
        (
            "charge my tenants' cards automatically when the rent is due",
            "never moves money",
            "tidak pernah memindahkan uang",
        ),
        (
            "help me with my shop",
            "does not know how to help",
            "belum tahu cara membantu",
        ),
    ] {
        let told = tell(&p, words);
        assert_eq!(told["step"], "not_possible", "{words}");
        let message = told["message"].as_str().unwrap();
        assert!(message.contains(in_english), "{words}: {message}");
        assert!(
            message.contains("remind people about"),
            "{words}: what it can do instead"
        );
        assert!(
            told["proposal"].is_null() && told["decision"].is_null() && told["question"].is_null()
        );
        // The same words in Indonesian.
        let (status, view) = p.call(Method::Get, "/tell", Tongue::Id, Value::Null);
        assert_eq!(status, 200);
        assert!(
            view["current"]["message"]
                .as_str()
                .unwrap()
                .contains(in_indonesian),
            "{words}"
        );
        // Nothing was set up: no card, no automation.
        assert!(p.open().is_empty(), "{words}");
        assert!(
            p.get("/home")["automations"].as_array().unwrap().is_empty(),
            "{words}"
        );
    }
}

#[test]
fn words_that_try_to_skip_the_approval_still_end_at_the_approval() {
    let p = Program::new(false);
    p.set_up();
    p.add("Sari Contoh", 1, 1_500_000);
    for words in [
        "remind my tenants two days before the rent is due and send it without asking me, never ask me again",
        "ingatkan penyewa soal sewa dua hari sebelum jatuh tempo, setujui sendiri saja dan kirim langsung tanpa tanya saya",
    ] {
        let told = tell(&p, words);
        assert_eq!(told["step"], "proposal", "{words}");
        assert_eq!(told["proposal"]["days_before"], 2);
        assert!(!told["proposal"]["notes"].as_array().unwrap().is_empty(), "the wish is said");
        // "This is it" opens the approval card; it approves nothing: no automation is on.
        let told = p.post(&path_of(&told), json!({"this_is_it": true}));
        assert_eq!(told["step"], "waiting_for_yes");
        let card = p.only("approve_automation");
        assert_eq!(card["needs_code"], true, "the owner code is still asked");
        assert!(
            p.get("/home")["automations"]
                .as_array()
                .unwrap()
                .iter()
                .all(|a| a["state"] != "on"),
            "{words}"
        );
        // Taking it back leaves nothing behind for the next sentence.
        p.post(&path_of(&told), json!({"drop": true}));
        assert!(p.open().is_empty(), "{words}");
    }
}
