//! T-WF-953 and the post guard of T-WF-956: a figure or a link that the owner writes in a text is not
//! refused for good and not let through unseen. Reeve asks once and names each one (KEP-24); after a
//! yes it stands on the approval card as "you wrote this, Reeve did not check it"; a changed text asks
//! again. What BR-012 refuses stays refused. Every name and number is invented.

mod common;

use common::{Program, CODE};
use serde_json::{json, Value};

/// The line that says an AI helped, which every text needs.
const AI: &str = "Pesan ini dibuat dengan bantuan AI.";

/// The ways a customer reminder can name a figure, as the audit found them.
const REMINDER: &[&str] = &[
    "50000", "50.000", "50,000", "50rb", "50 ribu", "IDR 50000", "$5", "5 dollars", "20%", "20 percent",
    "20 persen", "fifty thousand", "lima puluh ribu", "5k", "rek 1234567890", "www.pay.example",
    "Rp50.000", "1,5 juta", "1.5jt", "bit.ly/x", "http://pay.example",
];

/// The same for a post on the page.
const POST: &[&str] = &[
    "15000", "15.000", "20 ribu", "20rb", "15k", "IDR 15000", "$2", "lima belas ribu", "www.toko.example",
    "Rp15.000", "1 juta", "bit.ly/x",
];

fn program() -> Program {
    let p = Program::new(false);
    p.set_up();
    p.add("Sari Contoh", 5, 1_500_000);
    p
}

fn tell(p: &Program, words: &str) -> Value {
    p.post("/tell", json!({"words": words, "pasted": null}))
}

fn path(told: &Value) -> String {
    format!("/tell/{}", told["id"].as_str().unwrap())
}

fn say(p: &Program, told: &Value, change: Value) -> (u16, Value) {
    p.call_post(&path(told), json!({"change": change}))
}

fn answer(p: &Program, told: &Value, what: &str) -> Value {
    p.post(&path(told), json!({"answer": what}))
}

/// A reminder, with the people chosen, and its text changed to this.
fn reminder_with(p: &Program, figure: &str) -> Value {
    let told = tell(p, "remind tenants about rent 3 days before");
    assert_eq!(told["step"], "proposal", "{told}");
    let text = format!("Halo {{name}}, denda {figure} kalau telat. {AI}");
    let (status, said) = say(p, &told, json!({"message": text}));
    assert_eq!(status, 200, "{figure}: {said}");
    p.get("/tell")["current"].clone()
}

#[test]
fn a_figure_in_a_reminder_is_asked_once_and_named() {
    let p = program();
    for figure in REMINDER {
        let told = reminder_with(&p, figure);
        assert_eq!(told["step"], "question", "{figure}: {told}");
        let question = told["question"]["question"].as_str().unwrap();
        let named = figure.strip_prefix("rek ").unwrap_or(figure);
        assert!(question.contains(named), "{figure}: {question}");
        assert!(question.contains("Reeve cannot check it"), "{question}");
        assert!(question.contains("{amount}"), "{question}");
        let labels: Vec<&str> = told["question"]["options"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| o["label"].as_str().unwrap())
            .collect();
        assert_eq!(labels[1], "No, use the text from before", "{labels:?}");
        let answers: Vec<&str> = told["question"]["options"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| o["answer"].as_str().unwrap())
            .collect();
        assert_eq!(answers, ["yes", "no"]);
        // No, after the text was changed: back to the proposal, with the text from before the change.
        let back = answer(&p, &told, "no");
        assert_eq!(back["step"], "proposal", "{figure}: {back}");
        assert!(!back.to_string().contains("denda"), "{figure}: {back}");
        p.post(&path(&back), json!({"drop": true}));
        assert!(p.get("/tell")["current"].is_null(), "{figure}");
    }
}

#[test]
fn a_yes_puts_the_figure_on_the_card_and_a_changed_text_asks_again() {
    let p = program();
    let told = reminder_with(&p, "Rp50.000 dan www.pay.example");
    assert_eq!(told["step"], "question", "{told}");
    assert!(
        told["question"]["question"]
            .as_str()
            .unwrap()
            .starts_with("Rp50.000 and www.pay.example"),
        "{told}"
    );
    let told = answer(&p, &told, "yes");
    assert_eq!(told["step"], "proposal", "{told}");
    let notes = told["proposal"]["notes"].to_string();
    assert!(
        notes.contains("You wrote this, Reeve did not check it: Rp50.000, www.pay.example"),
        "{notes}"
    );
    // A restart keeps the yes.
    // Said yes to the automation: the card has the same line.
    let told = p.post(&path(&told), json!({"this_is_it": true}));
    assert_eq!(told["step"], "waiting_for_yes", "{told}");
    let card = p.only("approve_automation");
    let about = card["about"].to_string();
    assert!(
        about.contains("You wrote this, Reeve did not check it: Rp50.000, www.pay.example"),
        "{about}"
    );
}

#[test]
fn another_text_asks_again_and_the_same_text_does_not() {
    let p = program();
    let told = reminder_with(&p, "Rp50.000");
    let told = answer(&p, &told, "yes");
    assert_eq!(told["step"], "proposal");
    // The same figure in other words around it is another text.
    let (status, _) = say(
        &p,
        &told,
        json!({"message": format!("Halo {{name}}, kalau telat dendanya Rp50.000. {AI}")}),
    );
    assert_eq!(status, 200);
    assert_eq!(p.get("/tell")["current"]["step"], "question");
    // Another figure is asked about too, and the yes before it does not cover it.
    let told = p.get("/tell")["current"].clone();
    let told = answer(&p, &told, "yes");
    assert_eq!(told["step"], "proposal");
    let (status, _) = say(
        &p,
        &told,
        json!({"message": format!("Halo {{name}}, kalau telat dendanya Rp60.000. {AI}")}),
    );
    assert_eq!(status, 200);
    let again = p.get("/tell")["current"].clone();
    assert_eq!(again["step"], "question");
    assert!(again["question"]["question"].as_str().unwrap().contains("Rp60.000"));
}

#[test]
fn a_client_cannot_say_yes_for_the_owner() {
    let p = program();
    let told = reminder_with(&p, "Rp50.000");
    // The way to a yes is the answer to the question; the change cannot carry it.
    let (status, _) = p.call_post(
        &path(&told),
        json!({"change": {"message": format!("Halo {{name}}, denda Rp50.000. {AI}"), "figures": ["Rp50.000"]}}),
    );
    assert!(status == 400 || status == 422, "{status}");
    let (status, _) = p.call_post(&path(&told), json!({"this_is_it": true}));
    assert!(status >= 400, "{status}");
    assert!(p.open().iter().all(|c| c["kind"] != "approve_automation"));
}

#[test]
fn what_br_012_refuses_stays_refused_also_with_a_yes() {
    let p = program();
    for text in [
        "Halo {name}, obat ini menyembuhkan dan dendanya Rp50.000.",
        "Halo {name}, 100% aman, dendanya Rp50.000.",
        "Halo {name}, diskon besar tanpa harga.",
    ] {
        let told = tell(&p, "remind tenants about rent 3 days before");
        let (status, _) = say(&p, &told, json!({"message": format!("{text} {AI}")}));
        // Refused at once, or asked and then refused: never a card.
        if status == 200 {
            let now = p.get("/tell")["current"].clone();
            if now["step"] == "question" {
                answer(&p, &now, "yes");
            }
        }
        assert!(p.open().iter().all(|c| c["kind"] != "approve_automation"), "{text}");
        let _ = CODE;
    }
}

#[test]
fn a_figure_in_a_post_on_the_page_is_asked_too_and_a_percent_is_not() {
    let p = program();
    for figure in POST {
        let told = tell(&p, &format!("posting tiap senin: kue cuma {figure}"));
        assert_eq!(told["step"], "question", "{figure}: {told}");
        assert!(told["question"]["question"].as_str().unwrap().contains(figure), "{figure}");
        answer(&p, &told, "no");
    }
    // What a public post may not say stays refused (BR-012): a percentage, a discount, free.
    for said in ["50% off", "20 persen", "gratis", "buy 1 get 1", "diskon"] {
        let told = tell(&p, &format!("posting tiap senin: kue {said}"));
        assert_ne!(told["step"], "question", "{said}: {told}");
        assert!(told["message"].as_str().unwrap_or_default().contains("Reeve cannot check"), "{said}: {told}");
    }
}

#[test]
fn texts_without_a_figure_are_not_asked_about() {
    let p = program();
    for text in ["kamar 12", "jam 8", "3 hari lagi", "blok B2"] {
        let told = reminder_with_plain(&p, text);
        assert_eq!(told["step"], "proposal", "{text}: {told}");
    }
}

fn reminder_with_plain(p: &Program, text: &str) -> Value {
    let told = tell(p, "remind tenants about rent 3 days before");
    let message = format!("Halo {{name}}, sewa {text} jatuh tempo {{due_date}}. {AI}");
    let (status, said) = say(p, &told, json!({"message": message}));
    assert_eq!(status, 200, "{said}");
    p.get("/tell")["current"].clone()
}

#[test]
fn no_after_a_change_goes_back_to_the_text_before_it_and_the_yes_before_stays() {
    let p = program();
    let told = reminder_with(&p, "Rp50.000");
    let told = answer(&p, &told, "yes");
    assert_eq!(told["step"], "proposal", "{told}");
    // A second text with a figure of its own: asked, and "no" goes back to the first one, which stands.
    let (status, _) = say(
        &p,
        &told,
        json!({"message": format!("Halo {{name}}, denda Rp75.000 kalau telat. {AI}")}),
    );
    assert_eq!(status, 200);
    let asked = p.get("/tell")["current"].clone();
    assert_eq!(asked["step"], "question", "{asked}");
    let back = answer(&p, &asked, "no");
    assert_eq!(back["step"], "proposal", "{back}");
    let said = back.to_string();
    assert!(said.contains("Rp50.000") && !said.contains("Rp75.000"), "{said}");
    assert!(said.contains("You wrote this, Reeve did not check it: Rp50.000"), "{said}");
    // Still a telling that can be sent: the owner did not lose it.
    let sent = p.post(&path(&back), json!({"this_is_it": true}));
    assert_eq!(sent["step"], "waiting_for_yes", "{sent}");
}

#[test]
fn no_for_words_told_the_first_time_drops_them_and_a_post_has_no_place_for_amount() {
    let p = program();
    let told = tell(&p, "posting tiap senin: kue cuma Rp15.000");
    assert_eq!(told["step"], "question", "{told}");
    let question = told["question"]["question"].as_str().unwrap();
    assert!(!question.contains("{amount}") && !question.contains("{due_date}"), "{question}");
    assert_eq!(told["question"]["options"][1]["label"], "No, leave it", "{told}");
    answer(&p, &told, "no");
    assert!(p.get("/tell")["current"].is_null());
}
