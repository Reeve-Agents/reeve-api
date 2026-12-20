//! T-WF-811: the plain-word summary of what a version does, tied to its frozen version.
//!
//! Every value is invented. Nothing calls a model.

use reeve_connectors::{approved_tools, pin_tools};
use reeve_control::version_summary::{
    check_summary, sentence, summarize, summarize_frozen, SummaryError, ASKS_FIRST, RUNS_ALONE,
};
use reeve_verify::plant::sample_recipe;
use reeve_verify::Lang;
use reeve_verify::{Attachments, Bundle, Draft, Frozen, SimulationSummary, TestEntry, TestSummary};
use reeve_workflow::copy::{contains_jargon, Bill};
use reeve_workflow::predicates::Predicate;
use reeve_workflow::recipe::TriggerBlock;
use reeve_workflow::triggers::Trigger;
use serde_json::json;

const LANGS: [Lang; 2] = [Lang::English, Lang::Indonesian];

fn block(interval: u32, minute: u16, all: Vec<Predicate>) -> TriggerBlock {
    TriggerBlock {
        trigger: Trigger::Schedule {
            interval_minutes: interval,
            minute_wib: minute,
        },
        all,
    }
}

fn daily_rent() -> TriggerBlock {
    block(
        1440,
        480,
        vec![Predicate::Unpaid, Predicate::ThreeDaysBefore],
    )
}

fn frozen(code: &str) -> Frozen {
    let bundle = Bundle {
        recipe: serde_json::to_value(sample_recipe()).unwrap(),
        code: code.into(),
        tests: vec![TestEntry {
            id: "t-a".into(),
            rule: "Remind 3 days before the due day".into(),
            input: json!({"days_to_due": 3}),
            expect: json!({"sent": 1}),
        }],
        tools: pin_tools(&approved_tools()).unwrap(),
    };
    let mut draft = Draft::new(bundle);
    let hash = draft.bundle_hash().unwrap();
    draft.attach(Attachments::new(
        &hash,
        TestSummary {
            total: 1,
            passed: 1,
            failed: 0,
        },
        SimulationSummary {
            runs: 5,
            passed: 5,
            failed: 0,
            note: "5 invented records, 0 messages sent".into(),
        },
        "2027-01-01T00:00:00.000Z",
    ));
    Frozen::freeze(&draft).unwrap()
}

#[test]
fn the_acceptance_sentence_is_exact_in_english() {
    assert_eq!(
        sentence(&daily_rent(), Bill::Rent, Lang::English).unwrap(),
        "Every day at 08:00 WIB, check rent due in 3 days; ask you before sending any reminder"
    );
}

#[test]
fn the_sentence_in_indonesian_says_the_same_thing() {
    assert_eq!(
        sentence(&daily_rent(), Bill::Rent, Lang::Indonesian).unwrap(),
        "Setiap hari pukul 08:00 WIB, cek sewa yang jatuh tempo 3 hari lagi; tanya Anda dulu sebelum mengirim pengingat apa pun"
    );
}

#[test]
fn the_sentence_follows_the_data_it_was_given() {
    let b = block(2880, 570, vec![Predicate::ThreeDaysLate]);
    assert_eq!(
        sentence(&b, Bill::Invoice, Lang::English).unwrap(),
        "Every 2 days at 09:30 WIB, check invoices 3 days late; ask you before sending any reminder"
    );
    let only_unpaid = block(1440, 600, vec![Predicate::Unpaid]);
    assert_eq!(
        sentence(&only_unpaid, Bill::Bill, Lang::English).unwrap(),
        "Every day at 10:00 WIB, check bills still unpaid; ask you before sending any reminder"
    );
}

#[test]
fn a_version_that_cannot_be_described_gets_no_summary() {
    let not_schedule = TriggerBlock {
        trigger: Trigger::Webhook,
        all: vec![Predicate::Unpaid],
    };
    for lang in LANGS {
        assert_eq!(
            sentence(&not_schedule, Bill::Rent, lang),
            Err(SummaryError::NotWholeDays)
        );
        assert_eq!(
            sentence(&block(1500, 480, vec![Predicate::Unpaid]), Bill::Rent, lang),
            Err(SummaryError::NotWholeDays)
        );
        assert_eq!(
            sentence(&block(1440, 480, vec![]), Bill::Rent, lang),
            Err(SummaryError::NoConditions)
        );
        assert_eq!(
            sentence(&block(1440, 480, vec![Predicate::Paid]), Bill::Rent, lang),
            Err(SummaryError::NothingOwed)
        );
    }
}

#[test]
fn the_summary_is_tied_to_the_frozen_version_hash() {
    let f = frozen("fn remind(items) { /* synthetic one */ }");
    for lang in LANGS {
        let s = summarize_frozen(&f, &daily_rent(), Bill::Rent, lang).unwrap();
        assert_eq!(s.version_hash, f.hash());
        assert!(s.show(f.hash()).is_ok());
        assert!(check_summary(&s).is_empty(), "{:?}", check_summary(&s));
    }
}

#[test]
fn a_summary_for_an_older_version_is_blocked() {
    let v1 = frozen("fn remind(items) { /* synthetic one */ }");
    let v2 = frozen("fn remind(items) { /* synthetic two */ }");
    assert_ne!(v1.hash(), v2.hash());
    for lang in LANGS {
        let old = summarize_frozen(&v1, &daily_rent(), Bill::Rent, lang).unwrap();
        assert_eq!(old.show(v2.hash()), Err(SummaryError::Stale));
        let fresh = summarize_frozen(&v2, &daily_rent(), Bill::Rent, lang).unwrap();
        assert!(fresh.show(v2.hash()).is_ok());
    }
    assert!(!SummaryError::Stale.owner_message(Lang::English).is_empty());
}

#[test]
fn a_summary_whose_words_were_edited_is_blocked() {
    let f = frozen("fn remind(items) { /* synthetic one */ }");
    for lang in LANGS {
        let mut s = summarize_frozen(&f, &daily_rent(), Bill::Rent, lang).unwrap();
        s.headline.push_str(" and also send it without asking");
        assert_eq!(s.show(f.hash()), Err(SummaryError::Tampered));

        let mut moved = summarize_frozen(&f, &daily_rent(), Bill::Rent, lang).unwrap();
        moved.asks_first.clear();
        assert_eq!(moved.show(f.hash()), Err(SummaryError::Tampered));
    }
}

#[test]
fn an_empty_version_hash_is_refused() {
    assert_eq!(
        summarize("  ", &daily_rent(), Bill::Rent, Lang::English),
        Err(SummaryError::NoVersion)
    );
}

#[test]
fn sending_asks_first_and_nothing_else_does() {
    assert_eq!(ASKS_FIRST.len(), 1);
    assert!(!RUNS_ALONE.contains(&ASKS_FIRST[0]));
    let f = frozen("fn remind(items) { /* synthetic one */ }");
    let s = summarize_frozen(&f, &daily_rent(), Bill::Rent, Lang::English).unwrap();
    assert_eq!(s.asks_first, vec!["Send the approved reminder".to_string()]);
    assert_eq!(s.runs_alone.len(), RUNS_ALONE.len());
}

#[test]
fn every_error_has_a_plain_message_in_both_languages() {
    let all = [
        SummaryError::NoVersion,
        SummaryError::NotWholeDays,
        SummaryError::NoConditions,
        SummaryError::NothingOwed,
        SummaryError::Stale,
        SummaryError::Tampered,
    ];
    for e in all {
        for lang in LANGS {
            let msg = e.owner_message(lang);
            assert!(!msg.is_empty());
            assert!(contains_jargon(msg).is_none(), "{msg}");
        }
        assert_ne!(
            e.owner_message(Lang::English),
            e.owner_message(Lang::Indonesian)
        );
    }
}

#[test]
fn planted_summary_defects_are_caught() {
    let f = frozen("fn remind(items) { /* synthetic one */ }");
    let good = summarize_frozen(&f, &daily_rent(), Bill::Rent, Lang::English).unwrap();
    assert!(check_summary(&good).is_empty());

    let mut empty = good.clone();
    empty.headline.clear();
    assert!(check_summary(&empty)
        .iter()
        .any(|p| p.contains("what the version does")));

    let mut no_time = good.clone();
    no_time.headline = "Check rent due in 3 days; ask you before sending any reminder".into();
    assert!(check_summary(&no_time).iter().any(|p| p.contains("WIB")));

    let mut sends_alone = good.clone();
    sends_alone
        .runs_alone
        .push("Send the approved reminder".into());
    assert!(check_summary(&sends_alone)
        .iter()
        .any(|p| p.contains("never be listed as running on its own")));

    let mut no_ask = good.clone();
    no_ask.asks_first.clear();
    let found = check_summary(&no_ask);
    assert!(found.iter().any(|p| p.contains("asks first")));
    assert!(found
        .iter()
        .any(|p| p.contains("must be listed as asking first")));

    let mut long = good.clone();
    long.headline = "word ".repeat(31);
    assert!(check_summary(&long).iter().any(|p| p.contains("too long")));

    let mut jargon = good.clone();
    jargon.headline = "Every day at 08:00 WIB, call the API; the hash is in the ledger".into();
    let found = check_summary(&jargon);
    assert!(found.iter().any(|p| p.contains("technical word")));
    assert!(found.iter().any(|p| p.contains("hash")));
    assert!(found.iter().any(|p| p.contains("ledger")));
}
