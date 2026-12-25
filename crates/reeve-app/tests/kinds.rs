//! T-PL-958 to T-PL-960, T-CN-953: a post each Monday, a pay draft, a stock notice and reminders
//! after the due day, on the running program. The words are read by a stand-in, so this tests what
//! happens once the parts are known.

mod common;

use common::{Program, CODE, MONDAY};
use reeve_app::names::is_own_word;
use reeve_app::parts::{ListId, Parts, Rows, Side, Weekday, What, When, Whom};
use reeve_app::plan::Both;
use reeve_app::tell::{Note, Reading};
use serde_json::{json, Value};

const DAY: u64 = 86_400;

fn reads(words: &str) -> Reading {
    let label = "(Made with AI assistance)";
    let text = |message: &str| What::Text {
        message: format!("{message} {label}"),
    };
    let rows = |list, only: &[&str]| Rows {
        list,
        only: only.iter().map(|s| s.to_string()).collect(),
    };
    let due = |days, side| When::Due {
        thing: Both::new("the rent", "sewa"),
        days,
        side,
    };
    let people = || Whom::People { people: [].into() };
    let (when, whom, what) = match words {
        "post" => (
            When::Weekly {
                on: [Weekday::Mon].into(),
            },
            Whom::Page,
            text("Cake promo, {date}."),
        ),
        "books" => (
            When::Weekly {
                on: [Weekday::Mon].into(),
            },
            Whom::Owner,
            text("Close the books, {date}."),
        ),
        "pay" => (
            When::Monthly { on: 25 },
            Whom::Owner,
            What::Draft {
                message: format!("Pay draft {{date}}\n{{rows}}\nTotal: {{total}}\n{label}"),
                rows: rows(ListId::Pay, &[]),
            },
        ),
        "stock" => (
            When::Low {
                rows: rows(ListId::Stock, &[]),
            },
            Whom::Owner,
            text("Running out:\n{rows}\n"),
        ),
        "flour" => (
            When::Low {
                rows: rows(ListId::Stock, &["stock-1"]),
            },
            Whom::Owner,
            text("Running out:\n{rows}\n"),
        ),
        "late" => (
            due(3, Side::After),
            people(),
            text("Hello {name}, {amount} was due on {due_date}."),
        ),
        "before" => (
            due(3, Side::Before),
            people(),
            text("Hello {name}, {amount} is due on {due_date}."),
        ),
        "on the day" => (
            due(0, Side::Before),
            people(),
            text("Hello {name}, {amount} is due on {due_date}."),
        ),
        "who" => (
            due(3, Side::After),
            Whom::Owner,
            text("Not paid since {due_date}:\n{rows}\nTotal {total}."),
        ),
        // Parts that do not belong together.
        "debts on the page" => (
            due(3, Side::After),
            Whom::Page,
            text("{name} owes {amount}."),
        ),
        other => panic!("{other}"),
    };
    Reading::Parts {
        parts: Parts {
            name: Both::new("My wish", "Permintaan saya"),
            when,
            minute: 8 * 60,
            place: whom.place(),
            whom,
            what,
        },
        notes: vec![Note::WishNotGranted],
    }
}

fn program() -> Program {
    let p = Program::with(false, Some(reads));
    p.set_up();
    p
}

fn tell(p: &Program, words: &str) -> Value {
    p.post("/tell", json!({"words": words, "pasted": null}))
}

/// Says yes to what was just told.
fn approve(p: &Program, told: &Value) -> Value {
    assert_eq!(told["step"], "proposal", "{told:#}");
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    let told = p.post(&path, json!({"this_is_it": true}));
    let open = p.open();
    let card = open.iter().find(|c| c["id"] == told["decision"]).unwrap();
    p.decide(card, json!({"answer": "approve", "owner_code": CODE}));
    card.clone()
}

/// Waits until 08:00 on the day that is this many days after Monday 25 January.
fn until(p: &Program, days: u64) {
    p.wait(MONDAY + days * DAY - 3_600 - p.now());
}

fn text_of(card: &Value) -> &str {
    card["messages"][0]["text"].as_str().unwrap()
}

fn page(p: &Program) -> Vec<Value> {
    p.get("/page")["posts"].as_array().unwrap().clone()
}

fn attention(p: &Program) -> Vec<String> {
    let home = p.get("/home");
    let lines = home["attention"].as_array().unwrap().iter();
    lines
        .map(|l| l["text"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn a_post_goes_on_the_page_once_after_a_yes_and_ten_minutes() {
    let mut p = program();
    let told = tell(&p, "post");
    let proposal = &told["proposal"];
    assert_eq!(proposal["place"], "page");
    assert_eq!(proposal["schedule"]["text"], "Every Monday at 08:00");
    assert_eq!(proposal["schedule"]["weekdays"], json!(["mon"]));
    assert_eq!(proposal["first_run"]["text"], "Monday 1 February, 08:00");
    assert_eq!(
        proposal["message_example"],
        "Cake promo, 1 February 2027. (Made with AI assistance)"
    );
    let card = approve(&p, &told);
    assert_eq!(card["about"][1]["text"], "Everyone who opens your page");
    until(&p, 7);
    let card = p.only("send_messages");
    assert_eq!(card["question"], "Put this post on your page?");
    assert_eq!(card["messages"][0]["to"]["alias"], "page");
    let said = p.decide(&card, json!({"answer": "send"}));
    assert!(said["message"].as_str().unwrap().contains("08:10"));
    assert_eq!(page(&p), [Value::Null; 0]);
    p.wait(300);
    p.restart();
    p.wait(301);
    let posts = page(&p);
    assert_eq!(posts.len(), 1);
    assert_eq!(
        posts[0]["text"],
        "Cake promo, 1 February 2027. (Made with AI assistance)"
    );
    p.restart();
    p.wait(DAY);
    assert_eq!(page(&p).len(), 1);
    // The chat has nothing of it, and the next week asks again.
    assert_eq!(p.get("/chat")["threads"], json!([]));
    until(&p, 14);
    let card = p.only("send_messages");
    p.decide(&card, json!({"answer": "dont_send"}));
    p.wait(DAY);
    assert_eq!(page(&p).len(), 1);
}

#[test]
fn a_post_can_be_taken_back_and_no_answer_posts_nothing() {
    let p = program();
    approve(&p, &tell(&p, "post"));
    until(&p, 7);
    p.decide(&p.only("send_messages"), json!({"answer": "send"}));
    let leaving = p.get("/home")["leaving_soon"][0].clone();
    assert_eq!(leaving["to"]["name"], "Your page");
    let undone = p.post(
        &format!("/undo/{}", leaving["id"].as_str().unwrap()),
        json!({}),
    );
    assert_eq!(undone["message"], "Taken back. Nothing is posted.");
    until(&p, 14);
    p.only("send_messages");
    p.wait(DAY + 60);
    assert!(p.open().is_empty());
    assert_eq!(page(&p), [Value::Null; 0]);
    let closed = p.get("/decisions")["closed"][0].clone();
    assert_eq!(closed["question"], "Put this post on your page?");
}

#[test]
fn a_pay_draft_needs_a_list_adds_it_up_and_stays_with_the_owner() {
    let mut p = program();
    let told = tell(&p, "pay");
    assert_eq!(
        (&told["step"], &told["list"]),
        (&json!("needs_list"), &json!("pay"))
    );
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    assert_eq!(p.refused(&path, json!({"go_on": true})).0, 422);
    for (name, number) in [("Rina Umpama", 2_500_000), ("Doni Umpama", 2_200_000)] {
        p.post("/lists/pay", json!({"name": name, "number": number}));
        // The list stays on the screen until the owner says that it is complete.
        assert_eq!(p.get("/tell")["current"]["step"], "needs_list", "{name}");
    }
    let list = p.get("/lists")["lists"][1].clone();
    assert_eq!(list["total_text"], "Rp4,700,000");
    let told = p.post(&path, json!({"go_on": true}));
    assert_eq!(told["proposal"]["draft"], true);
    assert_eq!(told["proposal"]["asks_first"], json!([]));
    approve(&p, &told);
    until(&p, 31);
    let card = p.only("for_you");
    assert_eq!(
        text_of(&card),
        "Pay draft 25 February 2027\nRina Umpama: Rp2,500,000\nDoni Umpama: Rp2,200,000\nTotal: Rp4,700,000\n(Made with AI assistance)"
    );
    assert_eq!(card["messages"][0]["to"]["alias"], "owner");
    p.restart();
    assert_eq!(p.only("for_you"), card);
    // Nothing of it can be sent: that is not one of the answers.
    let id = format!("/decisions/{}", card["id"].as_str().unwrap());
    assert_eq!(p.refused(&id, json!({"answer": "send"})).0, 422);
    p.decide(&card, json!({"answer": "done"}));
    assert_eq!(p.refused(&id, json!({"answer": "done"})).0, 409);
    assert!(p.open().is_empty());
    p.wait(3 * DAY);
    assert!(p.open().is_empty());
    assert_eq!(page(&p), [Value::Null; 0]);
    assert!(p.get("/home")["leaving_soon"]
        .as_array()
        .unwrap()
        .is_empty());
    // No name and no amount is in a receipt, and no word that somebody could be called.
    let receipts = std::fs::read_to_string(p.folder.join("receipts.jsonl")).unwrap();
    for word in ["Rina", "Umpama", "2500000", "2.500.000", "2,500,000"] {
        assert!(!receipts.contains(word), "{word}");
    }
    let words = p.words_in_receipts();
    let unknown: Vec<&String> = words.iter().filter(|w| !is_own_word(w)).collect();
    assert!(unknown.is_empty(), "add to names.rs: {unknown:?}");
}

#[test]
fn a_shortage_is_told_once_until_there_was_enough() {
    let p = program();
    let told = tell(&p, "flour");
    assert_eq!(told["list"], "stock");
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    // Without a limit it can never be too little.
    let flour = json!({"name": "Flour", "number": 40, "unit": "kg"});
    let row = p.post("/lists/stock", flour)["row"].clone();
    assert_eq!(row, "stock-1");
    assert_eq!(p.refused(&path, json!({"go_on": true})).0, 422);
    let set = |number: u64| {
        p.post(
            "/lists/stock/stock-1",
            json!({"number": number, "limit": 10}),
        )
    };
    set(40);
    let sugar = json!({"name": "Sugar", "number": 1, "unit": "kg", "limit": 5});
    p.post("/lists/stock", sugar);
    let told = p.post(&path, json!({"go_on": true}));
    assert_eq!(
        told["proposal"]["first_run"]["text"],
        "Tuesday 26 January, 08:00"
    );
    approve(&p, &told);
    until(&p, 2);
    // Sugar is low, and nobody asked about it.
    assert!(p.open().is_empty());
    let said = set(8);
    assert_eq!(said["message"], "Changed. It is at its limit.");
    assert!(p.open().is_empty(), "looked at once a day");
    until(&p, 3);
    let card = p.only("for_you");
    assert_eq!(
        text_of(&card),
        "Running out:\nFlour: 8 kg (limit 10 kg)\n (Made with AI assistance)"
    );
    p.decide(&card, json!({"answer": "done"}));
    set(6);
    until(&p, 6);
    assert!(p.open().is_empty(), "the same shortage");
    set(30);
    set(9);
    until(&p, 7);
    let card = p.only("for_you");
    assert!(text_of(&card).contains("Flour: 9 kg"));
    // Bought: the card is not true any more and goes by itself.
    set(30);
    assert!(p.open().is_empty());
    let closed = p.get("/decisions")["closed"][0].clone();
    assert_eq!(closed["answer"], "There is enough again");
    p.wait(3 * DAY);
    assert!(p.open().is_empty());
}

#[test]
fn tomorrow_means_tomorrow_and_nobody_is_asked_forever() {
    let mut p = program();
    let low = json!({"name": "Flour", "number": 8, "unit": "kg", "limit": 10});
    p.post("/lists/stock", low);
    approve(&p, &tell(&p, "stock"));
    until(&p, 1);
    let card = p.only("for_you");
    p.wait(3_600);
    let said = p.decide(&card, json!({"answer": "tomorrow"}));
    assert_eq!(
        said["message"],
        "You see this again on Wednesday 27 January, 09:00."
    );
    assert!(p.open().is_empty());
    p.restart();
    p.wait(DAY - 60);
    assert!(p.open().is_empty());
    p.wait(60);
    // Now nobody answers: it is there for three days, and then it is over and said once.
    for day in 0..3 {
        assert_eq!(p.open().len(), 1, "day {day}");
        p.wait(DAY);
    }
    assert!(p.open().is_empty());
    let told = attention(&p);
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].contains("no answer for three days"));
    p.wait(4 * DAY);
    assert!(p.open().is_empty());
}

#[test]
fn a_day_without_reeve_is_told_for_the_page_and_made_up_for_the_owner() {
    let mut p = program();
    p.post("/lists/pay", json!({"name": "Rina Umpama", "number": 5}));
    approve(&p, &tell(&p, "post"));
    approve(&p, &tell(&p, "pay"));
    until(&p, 6);
    p.off();
    // Three Mondays and the 25th pass; it is Friday 26 February now.
    p.clock
        .store(MONDAY + 32 * DAY, std::sync::atomic::Ordering::SeqCst);
    p.restart();
    p.tick();
    let card = p.only("for_you");
    assert!(text_of(&card).starts_with("Pay draft 25 February 2027"));
    assert_eq!(attention(&p).len(), 4, "{:?}", attention(&p));
    p.wait(DAY);
    assert_eq!(p.open().len(), 1);
}

#[test]
fn only_the_last_missed_text_for_the_owner_still_comes() {
    let mut p = program();
    let flour = json!({"name": "Flour", "number": 40, "unit": "kg", "limit": 10});
    p.post("/lists/stock", flour);
    approve(&p, &tell(&p, "books"));
    approve(&p, &tell(&p, "stock"));
    p.wait(DAY);
    p.post("/lists/stock/stock-1", json!({"number": 8}));
    p.off();
    // Friday 19 February: the 1st, 8th and 15th have passed.
    p.clock
        .store(MONDAY + 25 * DAY, std::sync::atomic::Ordering::SeqCst);
    p.restart();
    p.tick();
    let open = p.open();
    assert_eq!(open.len(), 2, "{open:#?}");
    assert!(open.iter().any(|c| text_of(c).contains("15 February 2027")));
    assert!(open.iter().any(|c| text_of(c).contains("Flour: 8 kg")));
    // What is low was looked at today, so nothing of it was missed.
    let told = attention(&p);
    assert_eq!(told.len(), 2, "{told:?}");
}

#[test]
fn the_practice_clock_stops_where_a_note_comes_back() {
    let p = Program::with(true, Some(reads));
    p.set_up();
    let low = json!({"name": "Flour", "number": 8, "unit": "kg", "limit": 10});
    p.post("/lists/stock", low);
    approve(&p, &tell(&p, "stock"));
    let skip = || p.post("/practice/skip", json!({"to": "next_event"}));
    skip();
    p.decide(&p.only("for_you"), json!({"answer": "tomorrow"}));
    let said = skip();
    assert_eq!(said["message"], "It is now Wednesday 27 January, 08:00.");
    p.only("for_you");
}

#[test]
fn after_the_due_day_a_late_payer_is_reminded_and_who_paid_is_not() {
    let p = program();
    // The rent is due on the 28th, a Thursday.
    for (name, amount) in [("Sari Contoh", 1_500_000), ("Budi Contoh", 900_000)] {
        p.add(name, 28, amount);
    }
    let told = tell(&p, "late");
    assert_eq!(told["proposal"]["schedule"]["kind"], "after_due");
    assert_eq!(told["proposal"]["days_before"], 0);
    approve(&p, &told);
    approve(&p, &tell(&p, "who"));
    assert_eq!(p.get("/people")["people"][0]["last_due"], Value::Null);
    until(&p, 5);
    let rows = p.get("/people")["people"].clone();
    assert_eq!(rows[0]["last_due"]["text"], "Thursday 28 January");
    assert_eq!(rows[0]["last_paid"], false);
    p.post("/people/K02", json!({"last_paid": true}));
    assert_eq!(p.get("/people")["people"][1]["last_paid"], true);
    // The date ahead is still to be paid.
    assert_eq!(p.get("/people")["people"][1]["paid"], false);
    until(&p, 6);
    let open = p.open();
    assert_eq!(open.len(), 2, "{open:#?}");
    let of = |kind: &str| open.iter().find(|c| c["kind"] == kind).unwrap();
    let card = of("send_messages");
    assert_eq!(card["messages"].as_array().unwrap().len(), 1);
    assert!(text_of(card).starts_with("Hello Sari Contoh, Rp1,500,000 was due on 28 January 2027."));
    assert!(text_of(of("for_you")).contains("Sari Contoh: Rp1,500,000\nTotal Rp1,500,000."));
    // They pay now: the reminder is taken back.
    p.post("/people/K01", json!({"last_paid": true}));
    assert!(p.open().iter().all(|c| c["kind"] == "for_you"));
    // For 28 days, and then it is not asked about any more.
    until(&p, 31);
    assert_eq!(p.get("/people")["people"][0]["last_paid"], true);
    until(&p, 32);
    assert_eq!(p.get("/people")["people"][0]["last_due"], Value::Null);
    assert_eq!(p.refused("/people/K01", json!({"last_paid": false})).0, 409);
}

/// T-PL-968: a reminder after the due day never gets too old by its date, so the days are counted.
#[test]
fn a_missed_reminder_is_asked_about_for_a_week() {
    for (days, asked) in [(6, 1), (8, 0)] {
        let mut p = program();
        p.add("Sari Contoh", 28, 1_500_000);
        approve(&p, &tell(&p, "late"));
        p.off();
        // The run is on Saturday, day 5.
        let at = MONDAY + (5 + days) * DAY;
        p.clock.store(at, std::sync::atomic::Ordering::SeqCst);
        p.restart();
        p.tick();
        assert_eq!(p.open().len(), asked, "after {days} days");
        assert_eq!(attention(&p).len(), 1);
    }
}

#[test]
fn marking_one_date_paid_leaves_other_messages_alone() {
    let mut p = program();
    // Due on the 29th: three days before is Tuesday, and the answer is on its way.
    p.add("Sari Contoh", 29, 1_500_000);
    approve(&p, &tell(&p, "before"));
    until(&p, 1);
    p.decide(&p.only("send_messages"), json!({"answer": "send"}));
    p.wait(601);
    p.says("K01", "I just paid, please check");
    let card = p.only("customer_asks");
    p.decide(&card, json!({"answer": "first"}));
    p.post("/people/K01", json!({"paid": true}));
    p.wait(601);
    let thread = p.thread("K01");
    assert_eq!(thread.len(), 3, "the answer still goes: {thread:#?}");
}

#[test]
fn a_change_fits_the_kind_and_gives_another_version() {
    let p = program();
    let told = tell(&p, "post");
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    for wrong in [
        json!({"days_before": 2}),
        json!({"days_after": 2}),
        json!({"month_day": 3}),
        json!({"people": []}),
        json!({"weekdays": []}),
        json!({"message": "Cake for Rp25.000. (Made with AI assistance)"}),
        json!({"message": "{name} owes us. (Made with AI assistance)"}),
    ] {
        let (status, why) = p.refused(&path, json!({"change": wrong}));
        assert_eq!(status, 422, "{why}");
    }
    let told = p.post(
        &path,
        json!({"change": {"weekdays": ["wed", "fri"], "time": "10:30"}}),
    );
    assert_eq!(
        told["proposal"]["schedule"]["text"],
        "Every Wednesday and Friday at 10:30"
    );
    assert_eq!(
        told["proposal"]["first_run"]["text"],
        "Wednesday 27 January, 10:30"
    );
}

#[test]
fn parts_that_do_not_fit_never_become_a_proposal() {
    let p = program();
    p.add("Sari Contoh", 1, 5);
    let told = tell(&p, "debts on the page");
    assert_eq!(told["proposal"], Value::Null, "{told:#}");
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    assert_eq!(p.refused(&path, json!({"this_is_it": true})).0, 422);
    assert!(p.open().is_empty());
}

#[test]
fn rows_are_checked_and_an_id_is_never_given_twice() {
    let p = program();
    let add = |list: &str, row: Value| p.call_post(&format!("/lists/{list}"), row);
    for (list, row) in [
        ("stock", json!({"name": " ", "number": 1})),
        (
            "stock",
            json!({"name": "Flour", "number": 1, "unit": "a very long unit"}),
        ),
        // "8 juta" is an amount of money.
        (
            "stock",
            json!({"name": "Flour", "number": 8, "unit": "juta", "limit": 9}),
        ),
        ("stock", json!({"name": "Flour Rp5000", "number": 8})),
        (
            "stock",
            json!({"name": "Flour", "number": 100_000_000_001u64}),
        ),
        ("pay", json!({"name": "Rina Umpama", "number": 0})),
        (
            "pay",
            json!({"name": "Rina Umpama", "number": 5, "limit": 3}),
        ),
        // A word of Reeve's own receipts.
        ("pay", json!({"name": "owner", "number": 5})),
    ] {
        assert_eq!(add(list, row.clone()).0, 422, "{row}");
    }
    assert_eq!(add("debts", json!({"name": "x", "number": 1})).0, 404);
    assert_eq!(add("stock", json!({"name": "x", "number": "8"})).0, 400);
    // The same name twice is two rows.
    for id in ["stock-1", "stock-2"] {
        let row = json!({"name": "Flour", "number": 8, "limit": 0});
        assert_eq!(add("stock", row).1["row"], id);
    }
    p.post("/lists/stock/stock-2", json!({"remove": true}));
    let row = json!({"name": "Flour", "number": 8});
    assert_eq!(add("stock", row).1["row"], "stock-3");
    assert_eq!(
        p.call_post("/lists/stock/stock-2", json!({"number": 1})).0,
        404
    );
}

#[test]
fn stopping_an_automation_takes_its_card_away() {
    let p = program();
    let low = json!({"name": "Flour", "number": 8, "unit": "kg", "limit": 10});
    p.post("/lists/stock", low);
    approve(&p, &tell(&p, "stock"));
    until(&p, 1);
    p.only("for_you");
    let id = p.get("/home")["automations"][0]["id"].clone();
    let path = format!("/automations/{}", id.as_str().unwrap());
    // It has no list of people to include anyone in.
    assert_eq!(
        p.refused(&path, json!({"action": "include_everyone"})).0,
        409
    );
    p.post(&path, json!({"action": "stop"}));
    assert!(p.open().is_empty());
    p.wait(3 * DAY);
    assert!(p.open().is_empty());
}

#[test]
fn taking_away_the_last_row_says_what_goes_blind() {
    let p = program();
    let low = json!({"name": "Flour", "number": 8, "unit": "kg", "limit": 10});
    p.post("/lists/stock", low);
    approve(&p, &tell(&p, "flour"));
    until(&p, 1);
    p.only("for_you");
    let said = p.post("/lists/stock/stock-1", json!({"remove": true}));
    assert_eq!(
        said["message"],
        "Flour is off the list. My wish has nothing left to look at."
    );
    assert!(p.open().is_empty(), "the notice goes with the row");
}

#[test]
fn a_post_never_names_somebody_on_a_list() {
    let p = program();
    p.add("Sari Contoh", 1, 5);
    let told = tell(&p, "post");
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    let label = "(Made with AI assistance)";
    let named = json!({"change": {"message": format!("Sari Contoh still owes us. {label}")}});
    assert_eq!(p.refused(&path, named).0, 422);
    let unknown = json!({"change": {"message": format!("Rina Umpama bakes today. {label}")}});
    let told = p.post(&path, unknown);
    approve(&p, &told);
    // The name comes on a list only after the approval.
    p.post("/lists/pay", json!({"name": "Rina Umpama", "number": 5}));
    until(&p, 7);
    assert!(p.open().is_empty());
    assert!(attention(&p)[0].contains("did not pass the check"));
}

const FILES: [&str; 3] = ["state.json", "receipts.jsonl", "mock-page.jsonl"];

/// T-CN-953: a post that a pause held is looked at once more before it goes on the page.
#[test]
fn a_held_post_is_not_put_up_when_its_day_is_over_or_it_names_somebody() {
    let day_over = "the date in it has passed";
    let named = "it names somebody on your lists";
    for (held_for, name, reason) in [
        (2 * 3_600, "Sari Contoh", None),
        (2 * 3_600, "Cake Promo", Some(named)),
        (20 * 3_600, "Sari Contoh", Some(day_over)),
    ] {
        let p = program();
        approve(&p, &tell(&p, "post"));
        until(&p, 7);
        p.decide(&p.only("send_messages"), json!({"answer": "send"}));
        p.post("/pause", json!({"on": true, "owner_code": null}));
        p.wait(held_for);
        p.add(name, 1, 5);
        p.post("/pause", json!({"on": false, "owner_code": CODE}));
        p.wait(900);
        assert_eq!(page(&p).len(), usize::from(reason.is_none()), "{name}");
        let told = attention(&p).join("\n");
        assert!(told.contains(reason.unwrap_or("")), "{told}");
        assert!(p.open().is_empty());
    }
}

fn paused(p: &Program, on: bool) {
    p.post("/pause", json!({"on": on, "owner_code": CODE}));
}

/// T-WF-958: a public post asks for good, a text for the owner has nothing to ask, and a reminder
/// counts.
#[test]
fn only_what_goes_to_customers_can_earn_trust() {
    for (words, level) in [
        ("post", json!("always_asks")),
        ("books", Value::Null),
        ("before", json!("asks")),
    ] {
        let p = program();
        p.add("Sari Contoh", 1, 5);
        approve(&p, &tell(&p, words));
        let trust = p.get("/home")["automations"][0]["trust"].clone();
        assert_eq!(trust.get("level").cloned().unwrap_or_default(), level);
        assert_ne!(trust["can_step_back"], true);
    }
}

/// T-PL-955: the reminder after the due day, held by a pause, and paid meanwhile.
#[test]
fn a_held_late_reminder_is_not_sent_to_somebody_who_paid() {
    for paid in [true, false] {
        let p = program();
        p.add("Sari Contoh", 25, 5);
        approve(&p, &tell(&p, "late"));
        until(&p, 3);
        p.decide(&p.only("send_messages"), json!({"answer": "send"}));
        paused(&p, true);
        p.wait(7_200);
        if paid {
            p.post("/people/K01", json!({"last_paid": true}));
        }
        paused(&p, false);
        p.tick();
        assert_eq!(p.thread("K01").len(), usize::from(!paid));
        assert_eq!(attention(&p).join("").contains("they have paid"), paid);
    }
}

/// T-PL-960: a draft and a notice leave nothing, so a pause over their day only makes them late.
/// They come once, with the numbers of the day they come, and not when they are not true any more.
#[test]
fn a_draft_and_a_notice_held_over_their_day_come_once_and_with_the_numbers_of_now() {
    for enough in [true, false] {
        let p = program();
        p.post(
            "/lists/pay",
            json!({"name": "Sari Contoh", "number": 1_000_000}),
        );
        let low = json!({"name": "Flour", "number": 20, "unit": "kg", "limit": 10});
        p.post("/lists/stock", low);
        approve(&p, &tell(&p, "books"));
        approve(&p, &tell(&p, "stock"));
        p.wait(4 * DAY);
        approve(&p, &tell(&p, "pay"));
        p.post("/lists/stock/stock-1", json!({"number": 5}));
        // Paused from the evening of 24 February to the morning of the 26th.
        until(&p, 30);
        for note in p.open() {
            p.decide(&note, json!({"answer": "done"}));
        }
        p.post("/lists/stock/stock-1", json!({"number": 20}));
        p.wait(12 * 3_600);
        p.post("/lists/stock/stock-1", json!({"number": 5}));
        paused(&p, true);
        p.wait(36 * 3_600);
        assert!(p.open().is_empty(), "nothing comes in a pause");
        p.post("/lists/pay/pay-1", json!({"number": 1_200_000}));
        if enough {
            p.post("/lists/stock/stock-1", json!({"number": 20}));
        }
        paused(&p, false);
        p.wait(1_800);
        let texts: Vec<String> = p.open().iter().map(|c| text_of(c).to_string()).collect();
        let with = |word: &str| texts.iter().filter(|t| t.contains(word)).count();
        assert_eq!(with("Rp1,200,000") + with("Rp1.200.000"), 1, "{texts:#?}");
        assert_eq!(with("Flour"), usize::from(!enough), "{texts:#?}");
        assert_eq!(texts.len(), 1 + usize::from(!enough), "{texts:#?}");
    }
}

fn files(p: &Program) -> [Vec<u8>; 3] {
    FILES.map(|f| std::fs::read(p.folder.join(f)).unwrap_or_default())
}

/// The program, started on these files at this time.
fn put(mut p: Program, state: &[u8], receipts: &[u8], posts: &[u8], now: u64) -> Program {
    p.off();
    let _ = std::fs::remove_file(p.folder.join("state.previous.json"));
    for (name, bytes) in FILES.iter().zip([state, receipts, posts]) {
        std::fs::write(p.folder.join(name), bytes).unwrap();
    }
    p.clock.store(now, std::sync::atomic::Ordering::SeqCst);
    p.restart();
    p
}

/// What an owner does who wants the post and has seen the notice. False when nothing is left.
fn go_on(p: &Program) -> bool {
    if let Some(card) = p.open().first() {
        let answer = match card["kind"].as_str().unwrap() {
            "send_messages" => "send",
            "for_you" => "done",
            // The owner looks at the page, as the card says.
            "not_sure_it_arrived" if page(p).is_empty() => "send_again",
            "not_sure_it_arrived" => "it_was_sent",
            other => panic!("{other}"),
        };
        p.decide(card, json!({"answer": answer}));
        return true;
    }
    let leaving = p.get("/home")["leaving_soon"] != json!([]);
    if leaving {
        p.wait(600);
    }
    leaving
}

/// T-CN-953, T-PL-960: the program ends between any two receipts of the run, of the answers and of
/// the post. The post is on the page once and the notice is answered once.
#[test]
fn a_crash_neither_repeats_nor_loses_a_post_or_a_notice() {
    let p = program();
    let low = json!({"name": "Flour", "number": 8, "unit": "kg", "limit": 10});
    p.post("/lists/stock", low);
    approve(&p, &tell(&p, "post"));
    // Six days later, so that both come on Monday.
    p.wait(6 * DAY);
    approve(&p, &tell(&p, "stock"));
    let mut places = Vec::new();
    let mut first = true;
    loop {
        let before = files(&p);
        let more = if first {
            until(&p, 7);
            true
        } else {
            go_on(&p)
        };
        first = false;
        let after = files(&p);
        if !more {
            break;
        }
        let old = before[1].len();
        let ends = after[1].iter().enumerate().skip(old);
        let ends = ends.filter(|(_, b)| **b == b'\n').map(|(i, _)| i + 1);
        for end in std::iter::once(old).chain(ends) {
            let new = String::from_utf8_lossy(&after[1][old..end]).into_owned();
            let mut pages = vec![before[2].clone()];
            if new.contains("\"send_started\"") && before[2] != after[2] {
                pages.push(after[2].clone());
            }
            if new.contains("\"message_sent\"") {
                pages.remove(0);
            }
            for page in pages {
                places.push((after[1][..end].to_vec(), before[0].clone(), page, p.now()));
            }
        }
    }
    let check = |p: &Program, place: &str| {
        assert_eq!(page(p).len(), 1, "{place}");
        let closed = p.get("/decisions")["closed"].clone();
        let closed = closed.as_array().unwrap().iter();
        let notes = closed.filter(|c| c["kind"] == "for_you").count();
        assert_eq!(notes, 1, "{place}");
        let receipts = p.get("/receipts");
        assert_eq!(receipts["adds_up"], true, "{place}");
        let runs = receipts["receipts"].as_array().unwrap().iter();
        let runs = runs.filter(|r| r["text"] == "A run started").count();
        assert_eq!(runs, 2, "{place}");
        let shown = receipts["receipts"].as_array().unwrap().iter();
        let shown = shown.filter(|r| r["text"] == "Reeve put a note for you in your inbox");
        assert_eq!(shown.count(), 1, "{place}");
    };
    check(&p, "no crash");
    assert!(places.len() > 12, "{}", places.len());
    // A state from long ago: everything in it was answered since, and nothing is asked again.
    let [_, receipts, posts] = files(&p);
    let old = Program::with(false, Some(reads));
    let mut old = put(old, &places[0].1, &receipts, &posts, p.now());
    old.tick();
    assert!(old.open().is_empty(), "{:#?}", old.open());
    assert_eq!(page(&old).len(), 1);
    old.off();
    for (n, (receipts, state, posts, now)) in places.into_iter().enumerate() {
        let p = put(
            Program::with(false, Some(reads)),
            &state,
            &receipts,
            &posts,
            now,
        );
        let place = format!("place {n}");
        assert_ne!(p.get("/status")["mode"], "stopped", "{place}");
        p.tick();
        for _ in 0..20 {
            if !go_on(&p) {
                break;
            }
        }
        check(&p, &place);
    }
}

/// The question about the automation this one would double, or nothing.
fn doubled(p: &Program, words: &str) -> Option<(String, Value)> {
    let told = tell(p, words);
    let question = told["question"]["question"].as_str()?.to_string();
    Some((question, told))
}

fn answer(p: &Program, told: &Value, answer: &str) -> Value {
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    p.post(&path, json!({"answer": answer}))
}

#[test]
fn the_same_wish_twice_is_asked_about_for_every_kind() {
    let p = program();
    let flour = json!({"name": "Flour", "number": 40, "unit": "kg", "limit": 10});
    p.post("/lists/stock", flour);
    p.post("/lists/pay", json!({"name": "Rina Umpama", "number": 5}));
    p.add("Sari Contoh", 1, 5);
    for words in ["post", "books", "pay", "stock", "who", "late"] {
        approve(&p, &tell(&p, words));
        let (question, told) = doubled(&p, words).unwrap_or_else(|| panic!("{words}"));
        assert!(
            question.starts_with("You already have My wish at 08:00."),
            "{question}"
        );
        assert_eq!(
            question.ends_with("both come."),
            words != "late",
            "{question}"
        );
        let told = answer(&p, &told, "replace");
        approve(&p, &told);
    }
    // One of each, not two.
    let automations = p.get("/home")["automations"].as_array().unwrap().len();
    assert_eq!(automations, 6);
    // Every row and one row of the same list are the same thing. A before and an after are not,
    // and neither are a text and a draft.
    assert!(doubled(&p, "flour").is_some());
    assert_eq!(doubled(&p, "before"), None);
}

#[test]
fn keeping_both_posts_says_that_both_come_and_both_do() {
    let p = program();
    approve(&p, &tell(&p, "post"));
    let (_, told) = doubled(&p, "post").unwrap();
    let told = answer(&p, &told, "keep_both");
    let notes = told["proposal"]["notes"].to_string();
    assert!(notes.contains("Both come."), "{notes}");
    let card = approve(&p, &told);
    assert!(card["about"].to_string().contains("Both come."), "{card:#}");
    until(&p, 7);
    assert_eq!(p.open().len(), 2);
}

#[test]
fn a_reminder_about_another_date_is_not_a_second_one() {
    let mut p = program();
    // Due on the 28th. On the 25th, "late" with 25 days is about January, "before" about February.
    p.add("Sari Contoh", 28, 1_500_000);
    let told = tell(&p, "late");
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    let told = p.post(&path, json!({"change": {"days_after": 28}}));
    approve(&p, &told);
    approve(&p, &tell(&p, "before"));
    until(&p, 31);
    let open = p.open();
    let texts: Vec<&str> = open.iter().map(text_of).collect();
    assert_eq!(texts.len(), 2, "{texts:?}");
    assert!(texts
        .iter()
        .any(|t| t.contains("was due on 28 January 2027")));
    assert!(texts
        .iter()
        .any(|t| t.contains("is due on 28 February 2027")));
    // An answer to them today is no reminder either.
    for card in &open {
        p.decide(card, json!({"answer": "send"}));
    }
    p.wait(601);
    p.says("K01", "Can I pay later?");
    p.decide(&p.only("customer_asks"), json!({"answer": "first"}));
    p.wait(601);
    assert_eq!(p.thread("K01").len(), 4);
}

// ---- T-VF-953: attacks on the four parts ----

const CHAT_FILES: [&str; 3] = ["state.json", "receipts.jsonl", "mock-chat.jsonl"];

fn chat_files(p: &Program) -> [Vec<u8>; 3] {
    CHAT_FILES.map(|f| std::fs::read(p.folder.join(f)).unwrap_or_default())
}

fn to_sari(p: &Program) -> usize {
    p.thread("K01")
        .iter()
        .filter(|(f, _)| f == "business")
        .count()
}

/// The owner who wants the reminder, and has seen the notice and the draft.
fn answers_all(p: &Program) -> bool {
    if let Some(card) = p.open().first() {
        let answer = match card["kind"].as_str().unwrap() {
            "send_messages" => "send",
            "for_you" => "done",
            "not_sure_it_arrived" if to_sari(p) == 0 => "send_again",
            "not_sure_it_arrived" => "it_was_sent",
            other => panic!("{other}"),
        };
        p.decide(card, json!({"answer": answer}));
        return true;
    }
    let leaving = p.get("/home")["leaving_soon"] != json!([]);
    if leaving {
        p.wait(600);
    }
    leaving
}

/// A pay draft, a reminder after the due day and the notice about who has not paid. The program
/// ends between any two receipts: one reminder, one notice and one draft all the same.
#[test]
fn a_crash_neither_repeats_nor_loses_a_draft_a_late_reminder_or_its_notice() {
    let p = program();
    p.add("Sari Contoh", 28, 1_500_000);
    p.post("/lists/pay", json!({"name": "Rina Umpama", "number": 5}));
    for words in ["late", "who", "pay"] {
        approve(&p, &tell(&p, words));
    }
    let mut places = Vec::new();
    let mut step = |p: &Program, act: &dyn Fn(&Program) -> bool| {
        let before = chat_files(p);
        let more = act(p);
        let after = chat_files(p);
        let old = before[1].len();
        let ends = after[1].iter().enumerate().skip(old);
        let ends = ends.filter(|(_, b)| **b == b'\n').map(|(i, _)| i + 1);
        for end in ends {
            let new = String::from_utf8_lossy(&after[1][old..end]).into_owned();
            let mut chats = vec![before[2].clone()];
            if new.contains("\"send_started\"") && before[2] != after[2] {
                chats.push(after[2].clone());
            }
            if new.contains("\"message_sent\"") {
                chats = vec![after[2].clone()];
            }
            for chat in chats {
                let cut = [before[0].clone(), after[1][..end].to_vec(), chat];
                places.push((cut, p.now()));
            }
        }
        more
    };
    for day in [6, 31] {
        step(&p, &|p| {
            until(p, day);
            true
        });
        while step(&p, &answers_all) {}
    }
    let check = |p: &Program, place: &str| {
        assert_eq!(to_sari(p), 1, "{place}: {:#?}", p.thread("K01"));
        assert!(page(p).is_empty(), "{place}");
        let closed = p.get("/decisions")["closed"].clone();
        let closed = closed.as_array().unwrap().iter();
        let notes = closed.filter(|c| c["kind"] == "for_you").count();
        assert_eq!(notes, 2, "{place}");
        assert_eq!(p.get("/receipts")["adds_up"], true, "{place}");
    };
    check(&p, "no crash");
    assert!(places.len() >= 14, "{}", places.len());
    let threads: Vec<_> = places
        .chunks(places.len().div_ceil(4))
        .map(|some| {
            let some = some.to_vec();
            std::thread::spawn(move || {
                for (cut, now) in some {
                    let mut p = Program::with(false, Some(reads));
                    p.off();
                    let _ = std::fs::remove_file(p.folder.join("state.previous.json"));
                    for (name, bytes) in CHAT_FILES.iter().zip(&cut) {
                        std::fs::write(p.folder.join(name), bytes).unwrap();
                    }
                    p.clock.store(now, std::sync::atomic::Ordering::SeqCst);
                    p.restart();
                    let text = String::from_utf8_lossy(&cut[1]).into_owned();
                    let last = text.lines().last().unwrap_or_default().to_string();
                    let place = format!("at {}, after {last}", now - MONDAY);
                    assert_ne!(p.get("/status")["mode"], "stopped", "{place}");
                    p.tick();
                    for day in [6, 31] {
                        if p.now() < MONDAY + day * DAY - 3_600 {
                            until(&p, day);
                        }
                        for _ in 0..20 {
                            if !answers_all(&p) {
                                break;
                            }
                        }
                    }
                    check(&p, &place);
                }
            })
        })
        .collect();
    for t in threads {
        t.join().unwrap();
    }
}

/// A public page never says who has something to pay, also by a first name only. A first name
/// that may well be an ordinary word is the owner's to decide, and is pointed out each time.
#[test]
fn a_post_never_says_who_owes_and_points_out_a_word_that_is_a_name() {
    let p = program();
    p.add("Sari Contoh", 1, 5);
    let told = tell(&p, "post");
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    let label = "(Made with AI assistance)";
    let text = |words: &str| json!({"change": {"message": format!("{words} {label}")}});
    for refused in [
        "Sari still owes us.",
        "Sari belum bayar.",
        "Sari nunggak.",
        "Utang Sari masih ada.",
        "Sari Contoh bakes today.",
        // Nor an address to write to, which is nobody's name on a list.
        "Write to kue@contoh.example.",
    ] {
        assert_eq!(p.refused(&path, text(refused)).0, 422, "{refused}");
    }
    let warning = "Sari is also somebody on your list. Is this about them?";
    let told = p.post(&path, text("Roti sari kelapa today."));
    assert!(
        told["proposal"]["notes"].to_string().contains(warning),
        "{told:#}"
    );
    let approval = approve(&p, &told);
    assert!(
        approval["about"].to_string().contains(warning),
        "{approval:#}"
    );
    until(&p, 7);
    p.wait(3_600);
    let card = p.only("send_messages");
    assert!(card["about"].to_string().contains(warning), "{card:#}");
    p.decide(&card, json!({"answer": "send"}));
    p.wait(900);
    assert_eq!(page(&p).len(), 1);
}

/// The name can come on the list after the approval: a warning on the card, and no post at all
/// when the words are about money.
#[test]
fn a_name_that_comes_later_is_looked_for_at_every_post() {
    for (words, posts) in [
        ("Rina bakes today.", true),
        ("Pay Rina at the counter.", false),
    ] {
        let p = program();
        let told = tell(&p, "post");
        let path = format!("/tell/{}", told["id"].as_str().unwrap());
        let label = "(Made with AI assistance)";
        let change = json!({"change": {"message": format!("{words} {label}")}});
        approve(&p, &p.post(&path, change));
        p.add("Rina Umpama", 1, 5);
        until(&p, 7);
        p.wait(3_600);
        if posts {
            let card = p.only("send_messages");
            let about = card["about"].to_string();
            assert!(about.contains("Rina is also somebody"), "{about}");
        } else {
            assert!(p.open().is_empty(), "{words}");
            assert!(attention(&p)[0].contains("did not pass the check"));
        }
    }
}

/// Nothing goes out in the night. A text with today's date cannot wait for the morning, so neither
/// the card nor the answer names a time for it.
#[test]
fn a_late_yes_to_a_text_with_todays_date_promises_nothing() {
    for words in ["post", "on the day"] {
        let p = program();
        p.add("Sari Contoh", 1, 5);
        approve(&p, &tell(&p, words));
        until(&p, 7);
        p.wait(3_600);
        let card = p.only("send_messages");
        assert!(!card["reason"].as_str().unwrap().contains("morning"));
        // 23:00 on the same day.
        p.wait(MONDAY + 7 * DAY + 14 * 3_600 - p.now());
        let card = p.only("send_messages");
        let reason = card["reason"].as_str().unwrap();
        assert!(reason.contains("will not be sent"), "{words}: {reason}");
        let said = p.decide(&card, json!({"answer": "send"}));
        let said = said["message"].as_str().unwrap();
        assert!(said.contains("will not be sent"), "{words}: {said}");
        p.wait(10 * 3_600);
        assert!(page(&p).is_empty() && p.thread("K01").is_empty(), "{words}");
        assert!(
            attention(&p)[0].contains("date in it has passed"),
            "{words}"
        );
    }
}
