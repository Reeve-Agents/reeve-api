//! T-DP-950 (BP-4.1.2, F-DP-04, F-AG-03, F-CT-07, SEQ-DP-04, BR-031): pass an unusual question to
//! a person.
//!
//! A made-up boarding house stands in for any business. Every name, id and clock is invented.
//! Mock only: 0 sockets, 0 real sends.

use reeve_control::approval_hold::DEADLINE_SECS;
use reeve_control::owner_question::{
    holding_with_time, remember_prompt, Choice, Consent, QuestionDesk, QuestionError, MAX_HISTORY,
};
use reeve_control::reply_routing::{
    route_text, BusinessMemory, Fact, Release, ReplyPolicy, ReplyStanding, Route, Topic,
};
use reeve_control::role::Role;
use reeve_receipts::{Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::validator::Facts;
use reeve_verify::Lang;

const NOW: u64 = 1_795_000_000;
const QUESTION: &str = "Can I bring my pet rabbit to the boarding house?";
const SUGGEST: [&str; 2] = [
    "Small pets are welcome with a deposit. Made with AI assistance.",
    "Sorry, pets are not allowed. Made with AI assistance.",
];

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn ledger() -> Ledger<MemoryStore> {
    Ledger::open(MemoryStore::default()).unwrap()
}

fn facts() -> Facts {
    Facts {
        max_length: 400,
        ..Facts::default()
    }
}

fn memory() -> BusinessMemory {
    BusinessMemory::new(vec![Fact::new(
        "parking",
        Topic::Facilities,
        &["parking"],
        &[],
        "Motorbike parking is free. Made with AI assistance.",
    )])
}

fn unusual(memory: &BusinessMemory, text: &str) -> Route {
    route_text(
        memory,
        ReplyPolicy::EveryReplyApproved,
        &ReplyStanding::none(),
        text,
        false,
        Lang::English,
    )
}

fn open(desk: &mut QuestionDesk, l: &mut Ledger<MemoryStore>, mid: &str) -> String {
    let route = unusual(&memory(), QUESTION);
    desk.ask(
        l,
        &scanner(),
        Some(NOW),
        mid,
        QUESTION,
        &["Asked about rooms", "Booked a single room"],
        &route,
        SUGGEST,
        &facts(),
        Lang::English,
    )
    .unwrap()
    .card
    .id
}

fn receipts(l: &Ledger<MemoryStore>) -> String {
    format!("{:?}", l.store().entries().unwrap())
}

#[test]
fn the_customer_gets_one_honest_holding_message_with_a_time_in_both_languages() {
    let mut desk = QuestionDesk::new();
    let mut l = ledger();
    let route = unusual(&memory(), QUESTION);
    let asked = desk
        .ask(
            &mut l,
            &scanner(),
            Some(NOW),
            "m-1",
            QUESTION,
            &[],
            &route,
            SUGGEST,
            &facts(),
            Lang::English,
        )
        .unwrap();
    assert!(asked.holding.contains("24 hours"));
    assert!(asked
        .holding
        .to_lowercase()
        .contains("made with ai assistance"));
    assert!(holding_with_time(Lang::Indonesian).contains("24 jam"));
    assert!(holding_with_time(Lang::Indonesian)
        .to_lowercase()
        .contains("dibuat dengan bantuan ai"));
    assert_eq!(asked.card.deadline, NOW + DEADLINE_SECS);
}

#[test]
fn the_card_shows_the_last_history_lines_and_exactly_two_suggestions() {
    let mut desk = QuestionDesk::new();
    let mut l = ledger();
    let route = unusual(&memory(), QUESTION);
    let history: Vec<String> = (0..9).map(|i| format!("history line {i}")).collect();
    let refs: Vec<&str> = history.iter().map(String::as_str).collect();
    let asked = desk
        .ask(
            &mut l,
            &scanner(),
            Some(NOW),
            "m-1",
            QUESTION,
            &refs,
            &route,
            SUGGEST,
            &facts(),
            Lang::English,
        )
        .unwrap();
    assert_eq!(asked.card.history.len(), MAX_HISTORY);
    assert_eq!(asked.card.history.last().unwrap(), "history line 8");
    assert_eq!(asked.card.suggestions[0], SUGGEST[0]);
    assert_eq!(asked.card.suggestions[1], SUGGEST[1]);
    assert_eq!(asked.card.question, QUESTION);
}

#[test]
fn a_question_reeve_can_answer_is_not_passed_on_and_bad_suggestions_are_refused() {
    let mut desk = QuestionDesk::new();
    let mut l = ledger();
    let known = unusual(&memory(), "Is there parking?");
    assert!(matches!(known, Route::Draft { .. }));
    let ask = |desk: &mut QuestionDesk, l: &mut Ledger<MemoryStore>, mid, route: &Route, s| {
        desk.ask(
            l,
            &scanner(),
            Some(NOW),
            mid,
            QUESTION,
            &[],
            route,
            s,
            &facts(),
            Lang::English,
        )
    };
    assert!(matches!(
        ask(&mut desk, &mut l, "m-1", &known, SUGGEST),
        Err(QuestionError::NotUnusual)
    ));
    let owner = unusual(&memory(), QUESTION);
    assert!(matches!(
        ask(&mut desk, &mut l, "m-2", &owner, [SUGGEST[0], SUGGEST[0]]),
        Err(QuestionError::BadSuggestion)
    ));
    assert!(matches!(
        ask(&mut desk, &mut l, "m-3", &owner, [SUGGEST[0], ""]),
        Err(QuestionError::BadSuggestion)
    ));
    // The Validator turns away a promise of a figure that is not on the owner's list.
    assert!(matches!(
        ask(
            &mut desk,
            &mut l,
            "m-4",
            &owner,
            [
                SUGGEST[0],
                "Pets cost Rp 999.000 a month. Made with AI assistance."
            ]
        ),
        Err(QuestionError::BadSuggestion)
    ));
    assert!(desk.open_ids().is_empty());
}

#[test]
fn the_same_message_cannot_open_two_questions() {
    let mut desk = QuestionDesk::new();
    let mut l = ledger();
    open(&mut desk, &mut l, "m-1");
    let route = unusual(&memory(), QUESTION);
    assert!(matches!(
        desk.ask(
            &mut l,
            &scanner(),
            Some(NOW),
            "m-1",
            QUESTION,
            &[],
            &route,
            SUGGEST,
            &facts(),
            Lang::English
        ),
        Err(QuestionError::AlreadyAsked)
    ));
}

#[test]
fn the_owner_picks_the_first_the_second_or_writes_their_own() {
    for (choice, expect) in [
        (Choice::First, SUGGEST[0].to_string()),
        (Choice::Second, SUGGEST[1].to_string()),
    ] {
        let mut desk = QuestionDesk::new();
        let mut l = ledger();
        let id = open(&mut desk, &mut l, "m-1");
        let a = desk
            .answer(
                &mut l,
                &scanner(),
                Some(NOW + 60),
                &id,
                Role::Owner,
                choice,
                &facts(),
                Lang::English,
            )
            .unwrap();
        assert_eq!(a.reply, expect);
    }
    let mut desk = QuestionDesk::new();
    let mut l = ledger();
    let id = open(&mut desk, &mut l, "m-1");
    let a = desk
        .answer(
            &mut l,
            &scanner(),
            Some(NOW + 60),
            &id,
            Role::Owner,
            Choice::Own("Rabbits are fine in the garden room.".to_string()),
            &facts(),
            Lang::English,
        )
        .unwrap();
    assert!(a.reply.starts_with("Rabbits are fine"));
    assert!(a.reply.to_lowercase().contains("made with ai assistance"));
}

#[test]
fn an_own_answer_that_fails_the_check_is_refused_and_the_question_stays_open() {
    let mut desk = QuestionDesk::new();
    let mut l = ledger();
    let id = open(&mut desk, &mut l, "m-1");
    let bad = desk.answer(
        &mut l,
        &scanner(),
        Some(NOW + 60),
        &id,
        Role::Owner,
        Choice::Own("Pets cost Rp 999.000 a month.".to_string()),
        &facts(),
        Lang::English,
    );
    assert!(matches!(bad, Err(QuestionError::BadAnswer)));
    assert_eq!(desk.open_ids(), vec![id.as_str()]);
}

#[test]
fn staff_may_answer_but_a_viewer_may_not() {
    let mut desk = QuestionDesk::new();
    let mut l = ledger();
    let id = open(&mut desk, &mut l, "m-1");
    let viewer = desk.answer(
        &mut l,
        &scanner(),
        Some(NOW + 60),
        &id,
        Role::Viewer,
        Choice::First,
        &facts(),
        Lang::English,
    );
    assert!(matches!(viewer, Err(QuestionError::WrongRole)));
    assert!(desk
        .answer(
            &mut l,
            &scanner(),
            Some(NOW + 60),
            &id,
            Role::Staff,
            Choice::First,
            &facts(),
            Lang::English
        )
        .is_ok());
}

#[test]
fn an_answer_after_the_24_hour_decline_is_refused_and_nothing_is_saved() {
    let mut desk = QuestionDesk::new();
    let mut l = ledger();
    let id = open(&mut desk, &mut l, "m-1");
    // One second before the deadline is still fine for a different question.
    let id2 = open(&mut desk, &mut l, "m-2");
    assert!(desk
        .answer(
            &mut l,
            &scanner(),
            Some(NOW + DEADLINE_SECS - 1),
            &id2,
            Role::Owner,
            Choice::First,
            &facts(),
            Lang::English
        )
        .is_ok());
    let late = desk.answer(
        &mut l,
        &scanner(),
        Some(NOW + DEADLINE_SECS),
        &id,
        Role::Owner,
        Choice::First,
        &facts(),
        Lang::English,
    );
    let err = late.unwrap_err();
    assert!(matches!(err, QuestionError::Expired));
    assert!(err.owner_message(Lang::English).contains("24 hours"));
    assert!(err.owner_message(Lang::Indonesian).contains("24 jam"));
    assert!(receipts(&l).contains("question_declined_24h"));
    // The owner cannot save a fact from a declined question either.
    let proof = "0".repeat(64);
    let save = desk.remember(
        &mut l,
        &scanner(),
        Some(NOW + DEADLINE_SECS + 5),
        &id,
        Role::Owner,
        Consent::Yes {
            proof,
            topic: Topic::Facilities,
        },
        &memory(),
    );
    assert!(matches!(save, Err(QuestionError::NotConfirmed)));
    assert!(desk.open_ids().is_empty());
}

#[test]
fn a_second_answer_is_refused_and_the_first_stands() {
    let mut desk = QuestionDesk::new();
    let mut l = ledger();
    let id = open(&mut desk, &mut l, "m-1");
    desk.answer(
        &mut l,
        &scanner(),
        Some(NOW + 60),
        &id,
        Role::Owner,
        Choice::First,
        &facts(),
        Lang::English,
    )
    .unwrap();
    let again = desk.answer(
        &mut l,
        &scanner(),
        Some(NOW + 90),
        &id,
        Role::Owner,
        Choice::Second,
        &facts(),
        Lang::English,
    );
    assert!(matches!(again, Err(QuestionError::AlreadyAnswered)));
}

#[test]
fn a_fact_is_saved_only_with_the_proof_of_the_offer_and_only_by_the_owner_or_a_manager() {
    let mut desk = QuestionDesk::new();
    let mut l = ledger();
    let id = open(&mut desk, &mut l, "m-1");
    let a = desk
        .answer(
            &mut l,
            &scanner(),
            Some(NOW + 60),
            &id,
            Role::Staff,
            Choice::First,
            &facts(),
            Lang::English,
        )
        .unwrap();
    let offer = a.offer.expect("the question has usable words");
    assert_eq!(offer.prompt, "Remember this answer for next time?");
    assert_eq!(
        remember_prompt(Lang::Indonesian),
        "Ingat jawaban ini untuk lain kali?"
    );
    let yes = |proof: &str| Consent::Yes {
        proof: proof.to_string(),
        topic: Topic::Facilities,
    };
    // Staff may answer but may not consent.
    let staff = desk.remember(
        &mut l,
        &scanner(),
        Some(NOW + 70),
        &id,
        Role::Staff,
        yes(&offer.proof),
        &memory(),
    );
    assert!(matches!(staff, Err(QuestionError::WrongRole)));
    // A guessed proof is refused.
    let guess = desk.remember(
        &mut l,
        &scanner(),
        Some(NOW + 70),
        &id,
        Role::Owner,
        yes("not-the-proof"),
        &memory(),
    );
    assert!(matches!(guess, Err(QuestionError::NotConfirmed)));
    // The exact proof from an owner saves the stored answer, not text sent now.
    let saved = desk
        .remember(
            &mut l,
            &scanner(),
            Some(NOW + 80),
            &id,
            Role::Manager,
            yes(&offer.proof),
            &memory(),
        )
        .unwrap();
    assert_eq!(saved.len(), memory().len() + 1);
    assert!(saved.knows(&format!("learned:{id}")));
    // A second yes does nothing.
    let twice = desk.remember(
        &mut l,
        &scanner(),
        Some(NOW + 90),
        &id,
        Role::Owner,
        yes(&offer.proof),
        &saved,
    );
    assert!(matches!(twice, Err(QuestionError::NotConfirmed)));
}

#[test]
fn saying_no_leaves_the_memory_as_it_was() {
    let mut desk = QuestionDesk::new();
    let mut l = ledger();
    let id = open(&mut desk, &mut l, "m-1");
    desk.answer(
        &mut l,
        &scanner(),
        Some(NOW + 60),
        &id,
        Role::Owner,
        Choice::First,
        &facts(),
        Lang::English,
    )
    .unwrap();
    let mem = memory();
    let after = desk
        .remember(
            &mut l,
            &scanner(),
            Some(NOW + 70),
            &id,
            Role::Owner,
            Consent::No,
            &mem,
        )
        .unwrap();
    assert_eq!(after.len(), mem.len());
    assert!(!after.knows(&format!("learned:{id}")));
    assert!(receipts(&l).contains("fact_not_saved_owner_said_no"));
}

#[test]
fn a_saved_fact_answers_the_next_matching_question_and_a_price_still_needs_the_owner() {
    let mut desk = QuestionDesk::new();
    let mut l = ledger();
    let id = open(&mut desk, &mut l, "m-1");
    let a = desk
        .answer(
            &mut l,
            &scanner(),
            Some(NOW + 60),
            &id,
            Role::Owner,
            Choice::First,
            &facts(),
            Lang::English,
        )
        .unwrap();
    let offer = a.offer.unwrap();
    let saved = desk
        .remember(
            &mut l,
            &scanner(),
            Some(NOW + 70),
            &id,
            Role::Owner,
            Consent::Yes {
                proof: offer.proof,
                topic: Topic::Facilities,
            },
            &memory(),
        )
        .unwrap();
    let next = unusual(&saved, "Is a rabbit allowed in the boarding house?");
    match next {
        Route::Draft {
            answer, release, ..
        } => {
            assert_eq!(answer, SUGGEST[0]);
            assert_eq!(release, Release::OwnerApproves);
        }
        other => panic!("expected a draft, got {other:?}"),
    }
    // Saved as a price fact, it still always goes to the owner first.
    let mut desk2 = QuestionDesk::new();
    let id2 = open(&mut desk2, &mut l, "m-2");
    let a2 = desk2
        .answer(
            &mut l,
            &scanner(),
            Some(NOW + 60),
            &id2,
            Role::Owner,
            Choice::First,
            &facts(),
            Lang::English,
        )
        .unwrap();
    let saved2 = desk2
        .remember(
            &mut l,
            &scanner(),
            Some(NOW + 70),
            &id2,
            Role::Owner,
            Consent::Yes {
                proof: a2.offer.unwrap().proof,
                topic: Topic::Price,
            },
            &memory(),
        )
        .unwrap();
    let r = route_text(
        &saved2,
        ReplyPolicy::DEFAULT,
        &ReplyStanding::none(),
        "Is a rabbit allowed in the boarding house?",
        false,
        Lang::English,
    );
    assert!(
        matches!(
            r,
            Route::Draft {
                release: Release::OwnerApproves,
                ..
            }
        ),
        "{r:?}"
    );
}

#[test]
fn a_missing_clock_refuses_every_step_and_receipts_hold_no_text() {
    let mut desk = QuestionDesk::new();
    let mut l = ledger();
    let route = unusual(&memory(), QUESTION);
    let none = desk.ask(
        &mut l,
        &scanner(),
        None,
        "m-1",
        QUESTION,
        &[],
        &route,
        SUGGEST,
        &facts(),
        Lang::English,
    );
    assert!(matches!(none, Err(QuestionError::ClockUnavailable)));
    let id = open(&mut desk, &mut l, "m-1");
    desk.answer(
        &mut l,
        &scanner(),
        Some(NOW + 60),
        &id,
        Role::Owner,
        Choice::First,
        &facts(),
        Lang::English,
    )
    .unwrap();
    let all = receipts(&l);
    assert!(all.contains("question_asked"));
    assert!(all.contains("question_answered_first"));
    for secret in ["rabbit", "pets", "Booked a single room", "Made with AI"] {
        assert!(
            !all.contains(secret),
            "receipts must not hold text: {secret}"
        );
    }
}

#[test]
fn an_own_answer_gets_one_ai_label_in_the_language_of_the_customer() {
    let label_of = |own: &str, lang: Lang| {
        let mut desk = QuestionDesk::new();
        let mut l = ledger();
        let id = open(&mut desk, &mut l, "m-1");
        let own = Choice::Own(own.to_string());
        let now = Some(NOW + 60);
        desk.answer(
            &mut l,
            &scanner(),
            now,
            &id,
            Role::Owner,
            own,
            &facts(),
            lang,
        )
        .unwrap()
        .reply
    };
    assert_eq!(
        label_of("Boleh.", Lang::Indonesian),
        "Boleh. Dibuat dengan bantuan AI."
    );
    assert_eq!(
        label_of("Yes.", Lang::English),
        "Yes. Made with AI assistance."
    );
    // It is there already, in capitals or not and in either language: not a second time.
    for own in [
        "Yes. (Made with AI assistance)",
        "Boleh. dibuat dengan bantuan ai",
    ] {
        assert_eq!(label_of(own, Lang::English), own);
    }
}

#[test]
fn a_question_can_be_closed_without_an_answer_once_and_by_the_right_person() {
    let mut desk = QuestionDesk::new();
    let mut l = ledger();
    let id = open(&mut desk, &mut l, "m-1");
    let (suggestions, deadline) = desk.offer_of(&id).unwrap();
    assert_eq!(suggestions, &SUGGEST);
    assert_eq!(deadline, NOW + DEADLINE_SECS);
    let close = |desk: &mut QuestionDesk, l: &mut Ledger<MemoryStore>, at: u64, role| {
        desk.no_answer(l, &scanner(), Some(at), &id, role)
    };
    let viewer = close(&mut desk, &mut l, NOW + 1, Role::Viewer);
    assert!(matches!(viewer, Err(QuestionError::WrongRole)));
    close(&mut desk, &mut l, NOW + 2, Role::Owner).unwrap();
    assert!(desk.open_ids().is_empty());
    assert!(receipts(&l).contains("question_closed_no_answer"));
    let again = close(&mut desk, &mut l, NOW + 3, Role::Owner);
    assert!(matches!(again, Err(QuestionError::AlreadyAnswered)));
    // After 24 hours it was declined already.
    let mut desk = QuestionDesk::new();
    open(&mut desk, &mut l, "m-1");
    let late = close(&mut desk, &mut l, NOW + DEADLINE_SECS, Role::Owner);
    assert!(matches!(late, Err(QuestionError::Expired)));
    assert!(desk.offer_of("nothing").is_none());
}

/// Only a question whose answer was given can open again, once at a time, with a new day to answer.
#[test]
fn a_question_opens_again_only_after_an_answer() {
    let (mut l, sc) = (ledger(), scanner());
    let mut desk = QuestionDesk::new();
    let id = open(&mut desk, &mut l, "m-1");
    let later = NOW + 3_600;
    let again = |desk: &mut QuestionDesk, l: &mut Ledger<MemoryStore>, mid: &str, two| {
        desk.open_again(l, &sc, Some(later), mid, QUESTION, two, &facts())
    };
    let two = [SUGGEST[1], SUGGEST[0]];
    assert!(matches!(
        again(&mut desk, &mut l, "m-1", two),
        Err(QuestionError::AlreadyAsked)
    ));
    let give = |desk: &mut QuestionDesk, l: &mut Ledger<MemoryStore>| {
        let (at, who) = (Some(later), Role::Owner);
        desk.answer(
            l,
            &scanner(),
            at,
            &id,
            who,
            Choice::First,
            &facts(),
            Lang::Indonesian,
        )
    };
    give(&mut desk, &mut l).unwrap();
    assert!(matches!(
        again(&mut desk, &mut l, "m-1", [two[0], two[0]]),
        Err(QuestionError::BadSuggestion)
    ));
    assert!(desk.open_ids().is_empty());
    again(&mut desk, &mut l, "m-1", two).unwrap();
    assert_eq!(desk.open_ids(), [id.as_str()]);
    let (offered, until) = desk.offer_of(&id).unwrap();
    assert_eq!((offered[0].as_str(), until), (two[0], later + 24 * 3_600));
    assert_eq!(give(&mut desk, &mut l).unwrap().reply, two[0]);
    // One that a person closed stays closed, and one that was never asked opens.
    again(&mut desk, &mut l, "m-1", two).unwrap();
    desk.no_answer(&mut l, &sc, Some(later), &id, Role::Owner)
        .unwrap();
    assert!(matches!(
        again(&mut desk, &mut l, "m-1", two),
        Err(QuestionError::NotWaiting)
    ));
    again(&mut desk, &mut l, "m-2", two).unwrap();
    assert_eq!(desk.open_ids().len(), 1);
}
