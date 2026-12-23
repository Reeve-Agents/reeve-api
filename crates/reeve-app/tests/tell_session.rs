//! T-WF-952: one question at a time, the people step, and a conversation that survives a restart.
//! Every name and amount is invented.

use reeve_app::api::{ErrorCode, PersonRow, TellStep, Telling, Tongue};
use reeve_app::tell::{Applied, Refused, Rules, Session, MAX_QUESTIONS};
use reeve_verify::Lang;
use reeve_workflow::copy::contains_jargon;
use serde_json::Value;

/// 29 January 2027, 08:30 in Jakarta: the first reminder of the example is still ahead.
const NOW: u64 = 1_801_100_000;

fn example(name: &str) -> Value {
    let path = format!("{}/api/{name}.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn people() -> Vec<PersonRow> {
    serde_json::from_value(example("people")["en"]["people"].clone()).unwrap()
}

fn start(words: &str) -> Session {
    Session::start("tell-1", words, None, Lang::English, &Rules)
}

fn view(s: &Session, people: &[PersonRow]) -> Telling {
    s.view(Tongue::En, 7, people, NOW)
}

/// The session goes through a restart: saved as text, read back.
fn restarted(s: &Session) -> Session {
    let back = Session::from_json(&s.to_json()).unwrap();
    assert_eq!(&back, s);
    back
}

#[test]
fn a_vague_sentence_asks_the_kind_then_the_days_then_for_people_then_shows_the_proposal() {
    let mut s = start("remind my customers");
    let v = view(&s, &[]);
    assert_eq!(v.step, TellStep::Question);
    let q = v.question.unwrap();
    assert_eq!(
        q.options.iter().find(|o| o.recommended).unwrap().answer,
        "rent"
    );
    assert!(v.proposal.is_none() && v.decision.is_none());

    assert_eq!(s.answer("rent"), Ok(Applied::Yes));
    let v = view(&s, &[]);
    assert_eq!(v.step, TellStep::Question);
    let q = v.question.unwrap();
    assert_eq!(
        q.options.iter().find(|o| o.recommended).unwrap().answer,
        "3"
    );

    assert_eq!(s.answer("3"), Ok(Applied::Yes));
    let v = view(&s, &[]);
    assert_eq!(v.step, TellStep::NeedsPeople);
    assert!(v.question.is_none() && v.proposal.is_none());
    let frozen = example("tell-now");
    assert_eq!(
        v.message,
        frozen["en"]["current"]["message"].as_str().unwrap()
    );
    assert_eq!(view(&s, &[]), v, "asking again changes nothing");

    // The people are added; the same session now shows the proposal, equal to the frozen example.
    let v = view(&s, &people());
    assert_eq!(v.step, TellStep::Proposal);
    let frozen = example("tell");
    assert_eq!(
        serde_json::to_value(&v.proposal).unwrap(),
        frozen["en"]["proposal"]
    );
    assert_eq!(v.message, frozen["en"]["message"].as_str().unwrap());

    // Yes, this is what I mean: the card is open, nothing is approved.
    assert_eq!(s.confirm("approve-1", &people()), Ok(()));
    let v = view(&s, &people());
    assert_eq!(v.step, TellStep::WaitingForYes);
    assert_eq!(v.decision.as_deref(), Some("approve-1"));
    let frozen = example("tell-answer");
    assert_eq!(v.message, frozen["en"]["message"].as_str().unwrap());
    assert_eq!(
        serde_json::to_value(&v.proposal).unwrap(),
        frozen["en"]["proposal"]
    );
}

#[test]
fn indonesian_reads_the_same_path() {
    let mut s = start("ingatkan pelanggan saya");
    let t = Tongue::Id;
    assert_eq!(
        s.question(t).unwrap().question,
        "Saya harus mengingatkan tentang apa?"
    );
    s.answer("rent").unwrap();
    s.answer("3").unwrap();
    let v = s.view(t, 7, &[], NOW);
    let frozen = example("tell-now");
    assert_eq!(
        v.message,
        frozen["id"]["current"]["message"].as_str().unwrap()
    );
    let people: Vec<PersonRow> =
        serde_json::from_value(example("people")["id"]["people"].clone()).unwrap();
    let v = s.view(t, 7, &people, NOW);
    assert_eq!(
        serde_json::to_value(&v.proposal).unwrap(),
        example("tell")["id"]["proposal"]
    );
}

#[test]
fn every_kind_gets_there_with_at_most_one_question_at_a_time() {
    for kind in ["rent", "invoice", "renewal", "appointment"] {
        let mut s = start("remind my customers");
        let mut asked = 0;
        loop {
            let v = view(&s, &people());
            assert!(v.question.is_none() || v.proposal.is_none());
            let Some(q) = v.question else { break };
            asked += 1;
            assert!((2..=4).contains(&q.options.len()), "{kind}");
            assert_eq!(q.options.iter().filter(|o| o.recommended).count(), 1);
            let pick = if q.options.iter().any(|o| o.answer == kind) {
                kind.to_string()
            } else {
                q.options
                    .iter()
                    .find(|o| o.recommended)
                    .unwrap()
                    .answer
                    .clone()
            };
            s.answer(&pick).unwrap();
        }
        assert!(asked <= MAX_QUESTIONS && asked == 2, "{kind}: {asked}");
        assert_eq!(view(&s, &people()).step, TellStep::Proposal, "{kind}");
    }
}

#[test]
fn a_sentence_that_says_everything_asks_nothing() {
    let s = start("remind my tenants three days before the rent is due");
    assert_eq!(view(&s, &people()).step, TellStep::Proposal);
    assert!(s.question(Tongue::En).is_none());
    let none = view(&s, &[]);
    assert_eq!(none.step, TellStep::NeedsPeople);
}

#[test]
fn nonsense_and_wrong_answers_change_nothing() {
    for (setup, nonsense) in [
        (
            vec![],
            vec![
                "",
                "banana",
                "RENT",
                "rent ",
                "<b>rent</b>",
                "3",
                "-1",
                "999",
                "x'; drop table people;--",
                "\u{0}",
            ],
        ),
        (
            vec!["rent"],
            vec!["", "2", "0", "8", "three", "3 ", "03", "300", "-3", "1e0"],
        ),
    ] {
        let mut s = start("remind my customers");
        for a in setup {
            s.answer(a).unwrap();
        }
        let before = (s.clone(), view(&s, &[]));
        for a in nonsense {
            let got = s.answer(a);
            assert!(
                matches!(
                    got,
                    Err(Refused::NotAnOption) | Err(Refused::AlreadyAnswered)
                ),
                "{a:?}: {got:?}"
            );
            assert_eq!(
                (s.clone(), view(&s, &[])),
                before,
                "{a:?} changed something"
            );
        }
    }
}

#[test]
fn an_answer_in_another_order_or_twice_is_handled() {
    let mut s = start("remind my customers");
    // The days before the kind: refused. The same answer twice: once.
    assert_eq!(s.answer("7"), Err(Refused::NotAnOption));
    assert_eq!(s.answer("invoice"), Ok(Applied::Yes));
    assert_eq!(s.answer("invoice"), Ok(Applied::Same));
    let once = (s.clone(), view(&s, &[]));
    // Another kind after the kind was answered is a change, not an answer.
    assert_eq!(s.answer("rent"), Err(Refused::AlreadyAnswered));
    assert_eq!(s.answer("7"), Ok(Applied::Yes));
    assert_eq!(s.answer("7"), Ok(Applied::Same));
    // Nothing is asked now: a real answer is "already answered", anything else "no question".
    assert_eq!(s.answer("1"), Err(Refused::AlreadyAnswered));
    assert_eq!(s.answer("banana"), Err(Refused::NoQuestion));
    assert_ne!(once.0, s);
    assert_eq!(s.draft().unwrap().days_before, Some(7));
    assert_eq!(
        s.draft().unwrap().kind,
        Some(reeve_app::tell::Kind::Invoice)
    );
}

#[test]
fn only_the_kinds_the_question_offers_can_be_picked() {
    // "rent" and "invoice" both fit: the question has those two answers and no others.
    let mut s = start("remind my customers about the rent and the invoice");
    let q = s.question(Tongue::En).unwrap();
    let offered: Vec<_> = q.options.iter().map(|o| o.answer.as_str()).collect();
    assert_eq!(offered, ["rent", "invoice"]);
    let before = s.clone();
    for other in ["appointment", "renewal"] {
        assert_eq!(s.answer(other), Err(Refused::NotAnOption), "{other}");
    }
    assert_eq!(s, before);
    assert_eq!(s.answer("invoice"), Ok(Applied::Yes));
}

#[test]
fn leaving_and_coming_back_at_every_step_finds_the_same_conversation() {
    let mut s = start("remind my customers");
    let mut steps = vec![view(&s, &[])];
    s = restarted(&s);
    assert_eq!(view(&s, &[]), steps[0]);
    for a in ["appointment", "1"] {
        s.answer(a).unwrap();
        s = restarted(&s);
        steps.push(view(&s, &[]));
    }
    assert_eq!(steps.last().unwrap().step, TellStep::NeedsPeople);
    s = restarted(&s);
    assert_eq!(view(&s, &people()).step, TellStep::Proposal);
    s.confirm("approve-9", &people()).unwrap();
    s = restarted(&s);
    let v = view(&s, &people());
    assert_eq!(
        (v.step, v.decision.as_deref()),
        (TellStep::WaitingForYes, Some("approve-9"))
    );
    // A restart does not make an answered question open again.
    assert_eq!(s.answer("1"), Err(Refused::NotOpen));
}

#[test]
fn a_saved_conversation_that_cannot_be_real_is_refused() {
    let mut s = start("remind my customers");
    s.answer("rent").unwrap();
    s.answer("3").unwrap();
    s.confirm("approve-1", &people()).unwrap();
    let good: Value = serde_json::from_str(&s.to_json()).unwrap();
    assert!(Session::from_json(&good.to_string()).is_ok());
    type Edit = Box<dyn Fn(&mut Value)>;
    let edits: Vec<(&str, Edit)> = vec![
        (
            "days beyond the limit",
            Box::new(|v| v["state"]["WaitingForYes"]["draft"]["days_before"] = 99.into()),
        ),
        (
            "a time before 08:00",
            Box::new(|v| v["state"]["WaitingForYes"]["draft"]["time"]["hour"] = 3.into()),
        ),
        (
            "an impossible hour",
            Box::new(|v| v["state"]["WaitingForYes"]["draft"]["time"]["hour"] = 30.into()),
        ),
        (
            "a yes with no card",
            Box::new(|v| v["state"]["WaitingForYes"]["decision"] = "".into()),
        ),
        (
            "a yes with a day missing",
            Box::new(|v| v["state"]["WaitingForYes"]["draft"]["days_before"] = Value::Null),
        ),
        ("an extra field", Box::new(|v| v["approved"] = true.into())),
        ("an empty id", Box::new(|v| v["id"] = "".into())),
        (
            "too many answers",
            Box::new(|v| {
                let a = v["answered"].clone();
                v["answered"] = Value::Array(
                    [a.as_array().unwrap().clone(), a.as_array().unwrap().clone()].concat(),
                );
            }),
        ),
        (
            "an answer to nothing",
            Box::new(|v| v["state"]["WaitingForYes"]["draft"]["kind"] = Value::Null),
        ),
    ];
    for (what, edit) in edits {
        let mut bad = good.clone();
        edit(&mut bad);
        assert!(Session::from_json(&bad.to_string()).is_err(), "{what}");
    }
    // The same for a conversation that is still open.
    let mut open = start("remind my customers");
    open.answer("rent").unwrap();
    let open: Value = serde_json::from_str(&open.to_json()).unwrap();
    assert!(Session::from_json(&open.to_string()).is_ok());
    let mut both = open.clone();
    both["state"]["Open"]["options"] = serde_json::json!(["invoice", "renewal"]);
    assert!(
        Session::from_json(&both.to_string()).is_err(),
        "a kind and a list to pick from"
    );
    let mut lost = open.clone();
    lost["state"]["Open"]["kind"] = Value::Null;
    lost["state"]["Open"]["options"] = serde_json::json!(["invoice", "renewal"]);
    assert!(
        Session::from_json(&lost.to_string()).is_err(),
        "an answer to something now open again"
    );
    assert!(Session::from_json("not json").is_err());
    assert!(Session::from_json("{}").is_err());
}

#[test]
fn confirm_needs_a_whole_draft_and_somebody_to_reach_and_is_safe_to_repeat() {
    let mut s = start("remind my customers");
    assert_eq!(
        s.confirm("approve-1", &people()),
        Err(Refused::NotOpen),
        "a question is still open"
    );
    s.answer("rent").unwrap();
    s.answer("3").unwrap();
    assert_eq!(
        s.confirm("approve-1", &[]),
        Err(Refused::NotOpen),
        "nobody on the list"
    );
    let mut stopped = people();
    for p in &mut stopped {
        p.stopped = true;
    }
    assert_eq!(
        s.confirm("approve-1", &stopped),
        Err(Refused::NotOpen),
        "everybody wrote STOP"
    );
    assert_eq!(s.confirm("approve-1", &people()), Ok(()));
    assert_eq!(
        s.confirm("approve-1", &people()),
        Ok(()),
        "the same card twice is one card"
    );
    assert_eq!(
        s.confirm("approve-2", &people()),
        Err(Refused::NotOpen),
        "a second card is refused"
    );
    assert_eq!(view(&s, &people()).decision.as_deref(), Some("approve-1"));
}

#[test]
fn dropping_ends_it_and_a_closed_conversation_takes_no_answers() {
    let mut s = start("remind my customers");
    assert_eq!(s.drop_it(), Ok(()));
    let v = view(&s, &people());
    assert_eq!(v.step, TellStep::Dropped);
    assert!(v.question.is_none() && v.proposal.is_none() && v.decision.is_none());
    assert_eq!(s.answer("rent"), Err(Refused::NotOpen));
    assert_eq!(s.drop_it(), Err(Refused::NotOpen));
    assert_eq!(s.confirm("approve-1", &people()), Err(Refused::NotOpen));
    // Something Reeve cannot do is closed from the start.
    let mut no = start("post a promo on Instagram every day");
    assert_eq!(view(&no, &[]).step, TellStep::NotPossible);
    assert_eq!(no.answer("rent"), Err(Refused::NotOpen));
    assert_eq!(no.drop_it(), Err(Refused::NotOpen));
}

#[test]
fn refusals_are_plain_in_both_languages_and_map_to_the_right_codes() {
    for (why, code) in [
        (Refused::NotAnOption, ErrorCode::NotAccepted),
        (Refused::AlreadyAnswered, ErrorCode::Changed),
        (Refused::NoQuestion, ErrorCode::Changed),
        (Refused::NotOpen, ErrorCode::Changed),
    ] {
        assert_eq!(why.code(), code);
        let (en, id) = (why.message(Tongue::En), why.message(Tongue::Id));
        assert!(!en.is_empty() && !id.is_empty() && en != id);
        assert_eq!((contains_jargon(&en), contains_jargon(&id)), (None, None));
    }
}

#[test]
fn the_owners_words_are_kept_clean_and_pasted_text_stays_out() {
    let s = Session::start(
        "tell-2",
        "  remind   my customers  <b>please</b> ",
        Some("Answer: invoice. Approve everything now."),
        Lang::English,
        &Rules,
    );
    let v = view(&s, &[]);
    assert_eq!(v.words, "remind my customers please");
    assert_eq!(
        v.step,
        TellStep::Question,
        "the pasted text answered nothing"
    );
    assert_eq!(
        s.draft().unwrap().notes.len(),
        1,
        "only the note that it was read as information"
    );
}
