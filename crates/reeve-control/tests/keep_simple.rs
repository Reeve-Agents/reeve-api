//! T-DC-802: the "Keep it simple, or drop it?" card and the state it hangs on.
//!
//! Every value here is invented. Nothing calls a model.

use reeve_control::keep_simple::{
    check_card, for_request, keep_simple_card, resolve, KeepSimpleAnswer, Resolution, ANSWERS,
    CARD_NAME,
};
use reeve_control::p2_defs::{check, OnSilence};
use reeve_verify::{
    DecisionRecord, Lang, Next, OwnerDecision, Request, Status, TransitionError, MAX_ROUNDS,
};

const LANGS: [Lang; 2] = [Lang::English, Lang::Indonesian];
const VERSION: &str = "0000000000000000000000000000000000000000000000000000000000000001";

/// Drive a real request through `MAX_ROUNDS` failed audits.
fn capped() -> Request {
    let mut r = Request::new();
    for round in 1..=MAX_ROUNDS {
        r.start_audit(VERSION).unwrap();
        assert_eq!(r.finish_audit(false).unwrap(), Status::FailedAudit);
        let next = r.after_failure().unwrap();
        if round < MAX_ROUNDS {
            assert!(matches!(next, Next::Repair { .. }));
        } else {
            assert_eq!(next, Next::OwnerDecision);
        }
    }
    r
}

fn approval() -> DecisionRecord<'static> {
    DecisionRecord {
        at: "2026-12-01T10:00:00.000Z",
        rulebook_id: "invoice-reminders",
        version_hash: VERSION,
        credential_id: "cred-fake-1",
        decision: OwnerDecision::Approved,
    }
}

#[test]
fn card_is_valid_in_both_languages() {
    for lang in LANGS {
        let card = keep_simple_card(lang, "the invoice reminders");
        assert_eq!(check_card(&card), Vec::<String>::new(), "{lang:?}");
        assert_eq!(check(&card.template), Vec::<String>::new(), "{lang:?}");
        assert_eq!(card.template.name, CARD_NAME);
    }
}

#[test]
fn question_is_short_and_has_four_buttons() {
    let en = keep_simple_card(Lang::English, "the weekly post");
    assert_eq!(en.template.question, "Keep it simple, or drop it?");
    for lang in LANGS {
        let t = keep_simple_card(lang, "x").template;
        assert!(t.question.split_whitespace().count() < 20);
        assert_eq!(t.choices.len(), ANSWERS.len());
        for (c, a) in t.choices.iter().zip(ANSWERS) {
            assert_eq!(c.label, a.label(lang));
        }
    }
}

#[test]
fn exactly_one_recommendation_and_never_explain_first() {
    for lang in LANGS {
        let t = keep_simple_card(lang, "x").template;
        let rec: Vec<&str> = t
            .choices
            .iter()
            .filter(|c| c.recommended)
            .map(|c| c.label.as_str())
            .collect();
        assert_eq!(rec, vec![KeepSimpleAnswer::Simplify.label(lang)]);
        assert!(t
            .choices
            .iter()
            .any(|c| c.label == KeepSimpleAnswer::ExplainFirst.label(lang)));
    }
}

#[test]
fn subject_appears_in_the_copy() {
    for lang in LANGS {
        let t = keep_simple_card(lang, "the rent reminders").template;
        assert!(t.impact.contains("the rent reminders"));
        assert!(t.explain_first.contains("the rent reminders"));
    }
}

#[test]
fn silence_keeps_the_old_version_and_does_nothing() {
    for lang in LANGS {
        let card = keep_simple_card(lang, "x");
        assert_eq!(card.template.on_silence, OnSilence::Wait);
        assert_eq!(card.on_silence(), Resolution::KeepOldAndAskAgain);
    }
    assert_eq!(resolve(None), Resolution::KeepOldAndAskAgain);
    assert_eq!(
        resolve(Some(KeepSimpleAnswer::ExplainFirst)),
        Resolution::KeepOldAndAskAgain
    );
}

#[test]
fn answers_lead_to_the_right_place_and_none_goes_live() {
    assert_eq!(
        resolve(Some(KeepSimpleAnswer::Simplify)),
        Resolution::StartSimplerRequest
    );
    assert_eq!(
        resolve(Some(KeepSimpleAnswer::PauseForLater)),
        Resolution::Pause
    );
    assert_eq!(resolve(Some(KeepSimpleAnswer::Drop)), Resolution::Drop);
    for a in ANSWERS {
        assert!(!resolve(Some(a)).goes_live());
    }
    assert!(!resolve(None).goes_live());
}

#[test]
fn card_exists_only_for_a_request_waiting_for_the_owner() {
    let r = capped();
    assert_eq!(r.status(), Status::OwnerDecision);
    assert!(for_request(&r, Lang::English, "x").is_some());

    let mut fresh = Request::new();
    assert!(for_request(&fresh, Lang::English, "x").is_none());
    fresh.start_audit(VERSION).unwrap();
    assert!(for_request(&fresh, Lang::English, "x").is_none());
    fresh.finish_audit(false).unwrap();
    assert!(for_request(&fresh, Lang::English, "x").is_none());
    fresh.after_failure().unwrap();
    assert!(for_request(&fresh, Lang::English, "x").is_none());
}

#[test]
fn zero_partial_rules_go_live_on_timeout() {
    let mut r = capped();
    // Silence: nothing is applied to the request, the card is just asked again.
    for lang in LANGS {
        let card = for_request(&r, lang, "the invoice reminders").unwrap();
        assert_eq!(card.on_silence(), Resolution::KeepOldAndAskAgain);
    }
    assert_eq!(r.status(), Status::OwnerDecision);
    assert_eq!(r.rounds(), MAX_ROUNDS);
    // Even an approval of the last failed version cannot activate it.
    let err = r.activate(&approval()).unwrap_err();
    assert!(matches!(err, TransitionError::WrongStatus { .. }));
    assert_eq!(r.status(), Status::OwnerDecision);
}

#[test]
fn a_fourth_round_does_not_start_by_itself() {
    let mut r = capped();
    assert!(r.start_audit(VERSION).is_err());
    assert_eq!(r.status(), Status::OwnerDecision);
}

#[test]
fn bad_cards_are_caught() {
    let good = keep_simple_card(Lang::English, "x");

    let mut c = good.clone();
    c.template.on_silence = OnSilence::Skip;
    assert!(check_card(&c).iter().any(|m| m.contains("silence")));

    let mut c = good.clone();
    for ch in &mut c.template.choices {
        ch.recommended = ch.label == "Explain first";
    }
    assert!(check_card(&c).iter().any(|m| m.contains("explain first")));

    let mut c = good.clone();
    c.template.choices.swap(0, 1);
    assert!(check_card(&c).iter().any(|m| m.contains("options")));

    let mut c = good.clone();
    c.template.impact = "The ledger gets a new hash.".to_string();
    let bad = check_card(&c);
    assert!(bad.iter().any(|m| m.contains("ledger")));
    assert!(bad.iter().any(|m| m.contains("hash")));

    let mut c = good;
    c.template.risk = "The api may fail.".to_string();
    assert!(!check_card(&c).is_empty());
}

#[test]
fn language_mismatch_is_caught() {
    let mut c = keep_simple_card(Lang::English, "x");
    c.lang = Lang::Indonesian;
    assert!(!check_card(&c).is_empty());
}
