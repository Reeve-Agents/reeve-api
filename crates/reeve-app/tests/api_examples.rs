//! Every example the screens are built from is read into its type and written back the same, in both
//! languages. A field that is renamed, left out or made up fails here.

use reeve_app::api::*;
use reeve_app::rooms::ROUTES;
use reeve_app::web::Method;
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

/// It has nothing to say, in both languages.
fn lock_still_here(seen: &mut BTreeSet<String>) {
    let e = example("lock-still-here");
    same::<Done>("lock-still-here", &e["en"]);
    assert_eq!(e["en"], e["id"]);
    serde_json::from_value::<LockCall>(e["request"].clone()).unwrap();
    seen.insert("lock-still-here".into());
}

#[test]
fn every_example_has_the_shape_of_its_route() {
    let seen = &mut BTreeSet::new();
    answer::<Status>(seen, "status");
    both::<Setup, Done>(seen, "setup");
    both::<LanguageChoice, Done>(seen, "language");
    answer::<LockView>(seen, "lock");
    answer::<LockView>(seen, "lock-locked");
    both::<LockCall, Done>(seen, "lock-open");
    both::<LockCall, Done>(seen, "lock-now");
    both::<LockCall, Done>(seen, "lock-minutes");
    lock_still_here(seen);
    both::<LockCall, Refusal>(seen, "lock-wrong");
    answer::<Refusal>(seen, "error-locked");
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
    both::<Tell, Telling>(seen, "tell-guess");
    answer::<People>(seen, "people");
    both::<AddPerson, PersonDone>(seen, "people-add");
    both::<ChangePerson, PersonDone>(seen, "people-change");
    both::<PeopleLines, PeopleRead>(seen, "people-lines");
    both::<AgreeAll, Done>(seen, "people-agreed");
    answer::<Lists>(seen, "lists");
    both::<AddRow, RowDone>(seen, "lists-add");
    both::<ChangeRow, RowDone>(seen, "lists-change");
    answer::<Bills>(seen, "bills");
    answer::<Promises>(seen, "promises");
    both::<AddPromise, PromiseDone>(seen, "promise-add");
    both::<ChangePromise, PromiseDone>(seen, "promise-came");
    both::<ChangePromise, PromiseDone>(seen, "promise-named");
    both::<PromiseLines, PromisesRead>(seen, "promise-lines");
    both::<CameIn, Done>(seen, "came-in");
    both::<MakeText, TextMade>(seen, "promise-text");
    answer::<CameAfter>(seen, "came-after");
    answer::<Desk>(seen, "desk");
    both::<ReadBill, BillRead>(seen, "bill-read");
    both::<ReadBill, BillRead>(seen, "bill-read-free");
    both::<ReadBill, BillRead>(seen, "bill-read-signed");
    both::<AddBill, BillAdded>(seen, "bill-add");
    both::<ChangeBill, BillDone>(seen, "bill-change");
    answer::<BillsWeek>(seen, "bills-week");
    both::<WeekLimit, Done>(seen, "bills-week-limit");
    both::<ApproveWeek, Done>(seen, "bills-week-approve");
    answer::<PayMonthView>(seen, "pay");
    answer::<SlipView>(seen, "pay-slip");
    answer::<MonthPage>(seen, "month");
    both::<AddTyped, Done>(seen, "month-typed");
    both::<ChangeTyped, Done>(seen, "month-typed-change");
    answer::<Hand>(seen, "hand");
    both::<HandOpenIn, HandOpened>(seen, "hand-open");
    both::<HandEmailIn, HandEmailed>(seen, "hand-email");
    both::<HandEmailIn, Done>(seen, "hand-email-undo");
    both::<HandOpenIn, HandOpened>(seen, "hand-open-link");
    both::<HandAnswerIn, Done>(seen, "hand-answer");
    both::<HandCameIn, Done>(seen, "hand-came-in");
    both::<ChangePay, Done>(seen, "pay-change");
    both::<GiveAdvance, Done>(seen, "pay-advance");
    both::<ChangeAdvance, Done>(seen, "pay-advance-change");
    both::<NewCorrection, Done>(seen, "pay-correction");
    both::<ChangeCorrection, Done>(seen, "pay-correction-change");
    answer::<PayMonthView>(seen, "pay-suggested");
    both::<ApprovePay, Done>(seen, "pay-approve");
    both::<ReopenPay, Done>(seen, "pay-reopen");
    both::<MarkPaid, Done>(seen, "pay-paid");
    answer::<Page>(seen, "page");
    answer::<Answers>(seen, "answers");
    both::<ChangeAnswer, Done>(seen, "answers-change");
    both::<ChangeClass, Done>(seen, "answer-class");
    both::<AddFact, Done>(seen, "facts-add");
    both::<ChangeFact, Done>(seen, "facts-change");
    answer::<Ads>(seen, "ads");
    both::<SayAds, Done>(seen, "ads-amount");
    both::<SayAds, Done>(seen, "ads-none");
    answer::<Earned>(seen, "earned");
    answer::<Earned>(seen, "earned-month");
    answer::<EarnedFrom>(seen, "earned-from");
    answer::<BookQuestions>(seen, "book-questions");
    both::<SayBook, Done>(seen, "book-answer");
    answer::<Things>(seen, "things");
    both::<SayThing, Done>(seen, "thing-cost");
    both::<SayThing, Refusal>(seen, "thing-nothing");
    both::<SayThing, Done>(seen, "thing-unknown");
    both::<SayThing, Done>(seen, "thing-same");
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
    answer::<BackupView>(seen, "backup");
    answer::<BackupView>(seen, "backup-late");
    both::<BackupCall, BackupDone>(seen, "backup-code");
    both::<Recover, Done>(seen, "recover");
    answer::<RestoreView>(seen, "restore");
    answer::<RestoreView>(seen, "restore-people");
    both::<RestoreCall, Done>(seen, "restore-answer");
    answer::<EraseView>(seen, "erase");
    both::<EraseCall, Done>(seen, "erase-done");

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
            // Who has paid is a fact, and the other presses are the people.
            if d.kind == DecisionKind::WhoPaid {
                assert!(d.options.iter().all(|o| !o.recommended) && !d.unpaid.is_empty());
                continue;
            }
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

/// The list of routes is what the lock is tested with, so it may not miss one that has an example.
#[test]
fn every_route_has_an_example_and_every_example_a_route() {
    let mut routes: BTreeSet<(bool, String, bool)> = ROUTES
        .iter()
        .map(|(method, room, more)| (*method == Method::Get, room.to_string(), *more))
        .collect();
    let all = routes.clone();
    for file in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/api")).unwrap() {
        let path = file.unwrap().path();
        let e: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let address = e["path"]
            .as_str()
            .unwrap()
            .strip_prefix("/api/v1/")
            .unwrap();
        let (room, more) = address.split_once('/').unwrap_or((address, ""));
        let route = (e["method"] == "GET", room.to_string(), !more.is_empty());
        assert!(all.contains(&route), "{}: {route:?}", path.display());
        routes.remove(&route);
    }
    assert_eq!(routes, BTreeSet::new(), "a route without an example");
}
