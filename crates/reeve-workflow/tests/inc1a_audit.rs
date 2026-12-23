//! Audit of INC-1a rows T-WF-800 and T-WF-806 (second look by a worker who did not build them).
//! Each test was written after a planted fault in the code was NOT caught by the row's own tests.

use reeve_workflow::copy::{
    contains_jargon, goal_sentence, Bill, Locale, Step, BILLS, LOCALES, ORDER,
};
use reeve_workflow::predicates::Predicate;

const ALL: [Predicate; 10] = [
    Predicate::ThreeDaysBefore,
    Predicate::DueTomorrow,
    Predicate::DueToday,
    Predicate::OneDayLate,
    Predicate::ThreeDaysLate,
    Predicate::TenDaysLate,
    Predicate::Unpaid,
    Predicate::Paid,
    Predicate::PositiveBalance,
    Predicate::ZeroBalance,
];

// Planted faults: each word or stem of the banned list removed in turn. The row's test only tried
// six of them.
#[test]
fn every_word_and_stem_on_the_banned_list_is_caught_alone_and_in_a_longer_form() {
    for word in [
        "api", "sql", "cli", "sdk", "url", "uuid", "jwt", "hmac", "http", "https", "yaml", "cron",
        "mcp", "wasm",
    ] {
        assert!(
            contains_jargon(&format!("Open the {word} page")).is_some(),
            "{word}"
        );
        assert!(
            contains_jargon(&word.to_uppercase()).is_some(),
            "{word} upper case"
        );
    }
    for stem in [
        "node",
        "webhook",
        "json",
        "token",
        "deploy",
        "endpoint",
        "payload",
        "schema",
        "oauth",
        "callback",
        "regex",
        "predicate",
        "idempot",
        "database",
        "outbox",
    ] {
        assert!(contains_jargon(&format!("a {stem}")).is_some(), "{stem}");
        assert!(
            contains_jargon(&format!("two {stem}s here")).is_some(),
            "{stem}s"
        );
    }
    // Plain words next to them are left alone.
    for ok in [
        "Check unpaid rooms",
        "Tanya dulu sebelum kirim",
        "Capital of apiculture",
        "Tokoh utama",
    ] {
        assert_eq!(contains_jargon(ok), None, "{ok}");
    }
}

// Planted faults: "the ask is dropped from the sentence" in each language, "a paid bill gets a goal".
#[test]
fn every_goal_sentence_names_the_ask_in_both_languages_and_never_a_technical_word() {
    for locale in LOCALES {
        for bill in BILLS {
            for when in ALL {
                let s = goal_sentence(when, bill, locale);
                if matches!(when, Predicate::Paid | Predicate::ZeroBalance) {
                    assert!(
                        s.is_none(),
                        "{when:?} owes nothing, so there is no reminder goal"
                    );
                    continue;
                }
                let s = s.unwrap_or_else(|| panic!("{when:?} {bill:?} {locale:?}"));
                let asks = match locale {
                    Locale::En => s.ends_with("and asks you before sending"),
                    Locale::Id => s.ends_with("dan bertanya kepada Anda sebelum mengirim"),
                };
                assert!(asks, "{s}");
                assert_eq!(contains_jargon(&s), None, "{s}");
            }
        }
    }
}

// The sentence in the acceptance text, word for word.
#[test]
fn the_acceptance_sentence_reads_as_written() {
    assert_eq!(
        goal_sentence(Predicate::ThreeDaysBefore, Bill::Rent, Locale::En).as_deref(),
        Some("Three days before rent is due, Reeve drafts reminders to unpaid tenants and asks you before sending")
    );
    assert_eq!(
        goal_sentence(Predicate::ThreeDaysBefore, Bill::Rent, Locale::Id).as_deref(),
        Some("Tiga hari sebelum sewa jatuh tempo, Reeve menyiapkan pengingat untuk penyewa yang belum bayar dan bertanya kepada Anda sebelum mengirim")
    );
}

// Planted fault: "the Indonesian label of one step is the English text".
#[test]
fn no_step_label_is_the_same_in_both_languages_and_the_ask_comes_before_the_send() {
    for step in ORDER {
        assert_ne!(step.label(Locale::En), step.label(Locale::Id), "{step:?}");
    }
    assert!(Step::AskBeforeSending.position() < Step::SendApprovedReminder.position());
    assert_eq!(ORDER.len(), 6);
}
