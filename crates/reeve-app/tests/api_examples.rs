//! Every example the screens are built from is read into its type and written back the same, in both
//! languages. A field that is renamed, left out or made up fails here.

use reeve_app::api::*;
use serde::{de::DeserializeOwned, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;

fn example(name: &str) -> Value {
    let path = format!("{}/api/{name}.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap()
}

fn same<T: DeserializeOwned + Serialize>(name: &str, value: &Value) {
    let typed: T = serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(&serde_json::to_value(typed).unwrap(), value, "{name}");
}

fn answer<A: DeserializeOwned + Serialize>(seen: &mut BTreeSet<String>, name: &str) {
    let e = example(name);
    same::<A>(name, &e["en"]);
    same::<A>(name, &e["id"]);
    assert_ne!(e["en"], e["id"], "{name}: the two languages are the same");
    seen.insert(name.to_string());
}

fn both<R: DeserializeOwned, A: DeserializeOwned + Serialize>(
    seen: &mut BTreeSet<String>,
    name: &str,
) {
    answer::<A>(seen, name);
    // A call may leave out what is not used, so it is only read.
    serde_json::from_value::<R>(example(name)["request"].clone())
        .unwrap_or_else(|e| panic!("{name}: {e}"));
}

#[test]
fn every_example_has_the_shape_of_its_route() {
    let seen = &mut BTreeSet::new();
    answer::<Status>(seen, "status");
    both::<Setup, Done>(seen, "setup");
    both::<LanguageChoice, Done>(seen, "language");
    answer::<Home>(seen, "home");
    answer::<TellNow>(seen, "tell-now");
    answer::<ReadySentences>(seen, "ready");
    both::<Tell, Telling>(seen, "tell");
    both::<Tell, Telling>(seen, "tell-question");
    both::<Tell, Telling>(seen, "tell-post-offer");
    both::<TellAnswer, Telling>(seen, "tell-answer");
    both::<Tell, Telling>(seen, "tell-post-question");
    both::<TellAnswer, Telling>(seen, "tell-post");
    both::<Tell, Telling>(seen, "tell-draft");
    both::<Tell, Telling>(seen, "tell-stock");
    answer::<People>(seen, "people");
    both::<AddPerson, PersonDone>(seen, "people-add");
    both::<ChangePerson, PersonDone>(seen, "people-change");
    both::<PeopleLines, PeopleRead>(seen, "people-lines");
    both::<AgreeAll, Done>(seen, "people-agreed");
    answer::<Lists>(seen, "lists");
    both::<AddRow, RowDone>(seen, "lists-add");
    both::<ChangeRow, RowDone>(seen, "lists-change");
    answer::<Bills>(seen, "bills");
    both::<ReadBill, BillRead>(seen, "bill-read");
    both::<AddBill, BillAdded>(seen, "bill-add");
    answer::<Page>(seen, "page");
    answer::<Answers>(seen, "answers");
    both::<ChangeAnswer, Done>(seen, "answers-change");
    both::<ChangeClass, Done>(seen, "answer-class");
    both::<AddFact, Done>(seen, "facts-add");
    both::<ChangeFact, Done>(seen, "facts-change");
    answer::<Decisions>(seen, "decisions");
    both::<Decide, Done>(seen, "decision-answer");
    both::<Decide, Done>(seen, "decision-approve");
    both::<ChangeAutomation, Done>(seen, "automation-change");
    answer::<Chat>(seen, "chat");
    both::<Say, Done>(seen, "chat-say");
    answer::<Done>(seen, "undo");
    answer::<Receipts>(seen, "receipts");
    both::<Pause, Done>(seen, "pause");
    both::<Skip, Done>(seen, "practice-skip");
    both::<Decide, Refusal>(seen, "error");
    both::<Decide, Refusal>(seen, "error-stopped");

    let files: BTreeSet<String> = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/api"))
        .unwrap()
        .map(|f| f.unwrap().path())
        .map(|p| p.file_stem().unwrap().to_str().unwrap().to_string())
        .collect();
    assert_eq!(&files, seen, "an example nobody checks");
}

#[test]
fn every_list_of_choices_has_one_recommended_and_nothing_calls_the_code_a_passkey() {
    for lang in ["en", "id"] {
        let decisions: Decisions =
            serde_json::from_value(example("decisions")[lang].clone()).unwrap();
        for d in &decisions.open {
            assert_eq!(d.options.iter().filter(|o| o.recommended).count(), 1);
            assert!((2..=4).contains(&d.options.len()), "{}", d.id);
        }
    }
    for file in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/api")).unwrap() {
        let text = std::fs::read_to_string(file.unwrap().path()).unwrap();
        assert!(!text.to_lowercase().contains("passkey"));
    }
}

#[test]
fn a_call_with_a_field_nobody_knows_is_refused() {
    let odd = serde_json::json!({"answer": "send", "owner_c0de": "482915"});
    assert!(serde_json::from_value::<Decide>(odd).is_err());
}
