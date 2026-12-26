//! What an owner meets on the first day (findings W6-4R-8 and W6-4R-9): the guess the answer offers
//! is in a field of its own, and a refusal says which box of the form is at fault.

mod common;

use common::{Program, CODE};
use reeve_app::api::Tongue;
use reeve_app::web::Method;
use serde_json::{json, Value};

fn business() -> Program {
    let p = Program::new(true);
    p.set_up();
    p
}

fn example(name: &str) -> Value {
    let path = format!("{}/api/{name}.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn the_guess_is_a_field_and_still_ends_at_the_card_with_the_yes() {
    let p = business();
    let frozen = example("tell-guess");
    for (tongue, language) in [(Tongue::En, "en"), (Tongue::Id, "id")] {
        let say = |words: &str| {
            let body = json!({"words": words, "pasted": null});
            let (status, told) = p.call(Method::Post, "/tell", tongue, body);
            assert_eq!(status, 200, "{told}");
            told
        };
        let told = say(frozen["request"]["words"].as_str().unwrap());
        for field in ["words", "step", "message", "guess", "question", "proposal"] {
            assert_eq!(told[field], frozen[language][field], "{language}: {field}");
        }
        let guess = told["guess"].as_str().unwrap();
        assert!(told["message"].as_str().unwrap().contains(guess), "{told}");

        // As if the owner had typed it: a proposal or a question, and nothing is on.
        let next = say(guess);
        assert_ne!(next["step"], "not_possible", "{next}");
        assert_eq!(next["guess"], Value::Null);
        assert!(p.open().is_empty(), "{:?}", p.open());
        assert_eq!(p.get("/home")["automations"], json!([]));
        p.post(
            &format!("/tell/{}", next["id"].as_str().unwrap()),
            json!({"drop": true}),
        );
    }
}

#[test]
fn a_refusal_without_a_guess_has_none() {
    let p = business();
    let told = p.post("/tell", json!({"words": "post every monday: 50% off all cakes", "pasted": null}));
    assert_eq!(told["step"], "not_possible", "{told}");
    assert_eq!(told["guess"], Value::Null);
}

fn field(p: &Program, path: &str, body: Value) -> String {
    let (status, said) = p.call_post(path, body);
    assert!(status >= 400, "{path}: {said}");
    said["error"]["field"]
        .as_str()
        .unwrap_or_else(|| panic!("{path} names no box: {said}"))
        .to_string()
}

#[test]
fn a_refusal_names_the_box() {
    let p = business();
    let person = |name: &str, day: u8, amount: u64, phone: &str, email: &str| {
        json!({"name": name, "due_day": day, "amount": amount, "phone": phone, "email": email})
    };
    for (body, at) in [
        (person("x", 5, 1, "", ""), "name"),
        (person(&"a".repeat(61), 5, 1, "", ""), "name"),
        (person("Sari Contoh", 40, 1, "", ""), "due_day"),
        (person("Sari Contoh", 5, 0, "", ""), "amount"),
        (person("Sari Contoh", 5, 1, "<img src=x>", ""), "phone"),
        (person("Sari Contoh", 5, 1, "", "nobody"), "email"),
    ] {
        assert_eq!(field(&p, "/people", body.clone()), at, "{body}");
    }
    let row = |name: &str, number: u64, unit: &str, limit: u64| {
        json!({"name": name, "number": number, "unit": unit, "limit": limit})
    };
    for (body, at) in [
        (row("", 1, "kg", 1), "name"),
        (row("Flour", u64::MAX, "kg", 1), "number"),
        (row("Flour", 1, "kg", u64::MAX), "limit"),
        (row("Flour", 1, &"k".repeat(80), 1), "unit"),
    ] {
        assert_eq!(field(&p, "/lists/stock", body.clone()), at, "{body}");
    }
    assert_eq!(field(&p, "/facts", json!({"name": "", "value": "x"})), "name");
    assert_eq!(field(&p, "/facts", json!({"name": "Hours", "value": ""})), "value");
    assert_eq!(field(&p, "/tell", json!({"words": " ", "pasted": null})), "words");
}

#[test]
fn a_refused_setup_names_the_box() {
    let p = Program::new(true);
    let setup = |name: &str, code: &str| json!({"business_name": name, "language": "en", "owner_code": code});
    assert_eq!(field(&p, "/setup", setup("", "482913")), "name");
    assert_eq!(field(&p, "/setup", setup("Warung Contoh", "111111")), "code");
    assert_ne!(CODE, "111111");
}
