//! T-VF-810: the owner reads business risks in plain words. No technical word gets through.
//!
//! All values are invented. The cases are rent reminders only as an example.

use reeve_verify::validator::RULES;
use reeve_verify::{jargon_in, owner_lines, risk_from_raw, AuditSummary, Lang, Risk};

const CLASSES: [&str; 9] = [
    "boundary", "logic", "policy", "wiring", "wording", "schedule", "missing", "formula", "safety",
];

fn summary(planted: u32, caught: u32, problems: Vec<Risk>) -> AuditSummary {
    AuditSummary {
        planted,
        caught,
        problems,
    }
}

#[test]
fn a_pass_is_one_line_with_the_real_counts() {
    let s = summary(24, 24, vec![]);
    assert!(s.passed());
    assert_eq!(
        owner_lines(&s, Lang::English),
        ["Checked by a separate checker: 24 of 24 test mistakes caught"]
    );
    assert_eq!(
        owner_lines(&s, Lang::Indonesian),
        ["Diperiksa oleh pemeriksa terpisah: 24 dari 24 kesalahan uji tertangkap"]
    );
}

#[test]
fn the_pass_line_follows_the_counts_it_is_given() {
    let lines = owner_lines(&summary(26, 26, vec![]), Lang::English);
    assert_eq!(
        lines[0],
        "Checked by a separate checker: 26 of 26 test mistakes caught"
    );
}

#[test]
fn a_fail_lists_one_sentence_per_risk_and_nothing_technical() {
    let s = summary(
        24,
        22,
        vec![
            Risk::WrongAmount,
            Risk::UnknownPrice,
            Risk::WrongAmount,
            Risk::UnsafeSend,
        ],
    );
    assert!(!s.passed());
    let lines = owner_lines(&s, Lang::English);
    assert_eq!(
        lines.len(),
        4,
        "one count line and three different risks: {lines:?}"
    );
    assert_eq!(
        lines[0],
        "Checked by a separate checker: 22 of 24 test mistakes caught."
    );
    assert_eq!(lines[1], Risk::WrongAmount.english());
    assert_eq!(lines[2], Risk::UnknownPrice.english());
    assert_eq!(lines[3], Risk::UnsafeSend.english());
}

#[test]
fn fewer_caught_than_planted_never_reads_as_a_pass() {
    let s = summary(24, 23, vec![]);
    assert!(!s.passed());
    let lines = owner_lines(&s, Lang::English);
    assert!(lines[0].ends_with("23 of 24 test mistakes caught."));
    assert_eq!(lines[1], Risk::Unexplained.english());
}

#[test]
fn a_problem_found_with_every_planted_mistake_caught_is_still_a_fail() {
    let s = summary(24, 24, vec![Risk::PersonalData]);
    assert!(!s.passed());
    assert!(owner_lines(&s, Lang::English).contains(&Risk::PersonalData.english().to_string()));
}

#[test]
fn nothing_planted_is_not_reported_as_checked() {
    let s = summary(0, 0, vec![]);
    assert!(!s.passed());
    assert_eq!(
        owner_lines(&s, Lang::English),
        ["Not checked yet by a separate checker."]
    );
}

#[test]
fn a_count_above_the_planted_number_is_cut_down() {
    let lines = owner_lines(&summary(5, 9, vec![Risk::TooLong]), Lang::English);
    assert!(lines[0].contains("5 of 5"), "{}", lines[0]);
}

#[test]
fn the_jargon_scan_finds_zero_technical_words_in_every_sentence() {
    for risk in Risk::ALL {
        for text in [risk.english(), risk.indonesian()] {
            assert_eq!(jargon_in(text), None, "{risk:?}: {text}");
            assert!(text.ends_with('.'), "{risk:?} is one sentence");
            assert!(text.chars().count() < 120, "{risk:?} is short");
        }
    }
    for planted in [summary(24, 24, vec![]), summary(24, 20, Risk::ALL.to_vec())] {
        for lang in [Lang::English, Lang::Indonesian] {
            for line in owner_lines(&planted, lang) {
                assert_eq!(jargon_in(&line), None, "{line}");
            }
        }
    }
}

#[test]
fn the_jargon_scan_does_catch_technical_words() {
    for bad in [
        "Rule R10 failed.",
        "thread 'main' panicked at src/main.rs:12:5",
        "reeve_verify::gate::GateError",
        "called unwrap on a None value",
        "hash 9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
        "Traceback (most recent call last)",
        "refused_tool_drift",
        "validateDraft failed",
        "at line 42",
        "HTTP 500",
    ] {
        assert!(jargon_in(bad).is_some(), "should be caught: {bad}");
    }
    assert_eq!(
        jargon_in("A message could show a price that is not in your list."),
        None
    );
}

#[test]
fn every_validator_rule_and_every_planted_class_has_its_own_sentence() {
    let mut seen = std::collections::HashSet::new();
    for rule in RULES {
        let risk = Risk::from_rule(rule).unwrap_or_else(|| panic!("no sentence for rule {rule}"));
        assert!(seen.insert(risk), "{rule} shares a sentence");
    }
    for class in CLASSES {
        let risk = Risk::from_class(class).unwrap_or_else(|| panic!("no sentence for {class}"));
        assert!(seen.insert(risk), "{class} shares a sentence");
    }
    assert_eq!(seen.len(), 21);
    assert_eq!(Risk::ALL.len(), 22);
}

#[test]
fn raw_failure_text_never_reaches_the_owner() {
    let trace = "thread 'main' panicked at crates/reeve-verify/src/gate.rs:91:9:\n\
                 called `Result::unwrap()` on an `Err` value: LedgerUntrusted\n\
                 stack backtrace:\n   0: 0x1042a1f2c - std::panicking::begin_panic";
    assert_eq!(risk_from_raw(trace), Risk::Unexplained);
    assert_eq!(risk_from_raw("R10"), Risk::UnknownPrice);
    assert_eq!(risk_from_raw(" formula "), Risk::WrongAmount);
    let lines = owner_lines(&summary(24, 20, vec![risk_from_raw(trace)]), Lang::English);
    let all = lines.join("\n");
    for needle in [
        "panicked",
        "gate.rs",
        "unwrap",
        "0x1042",
        "backtrace",
        "LedgerUntrusted",
    ] {
        assert!(!all.contains(needle), "{needle} leaked: {all}");
    }
    assert_eq!(jargon_in(&all), None);
}
