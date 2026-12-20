//! Owner-facing wording for recipe steps and goal sentences (T-WF-806, T-WF-800).
//!
//! Every phrase exists in English and Indonesian and uses plain business words only.
//! `contains_jargon` is the shared scan that tests, and later callers, use to keep
//! technical words out of text an owner will read.
use crate::predicates::Predicate;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Locale {
    En,
    Id,
}

pub const LOCALES: [Locale; 2] = [Locale::En, Locale::Id];

/// What an owner calls the amount that is due.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bill {
    Rent,
    Invoice,
    Bill,
}

pub const BILLS: [Bill; 3] = [Bill::Rent, Bill::Invoice, Bill::Bill];

/// Every step an owner can see in a reminder recipe, in the order they happen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Step {
    CheckUnpaidRooms,
    PrepareReminder,
    CheckWording,
    AskBeforeSending,
    SendApprovedReminder,
    KeepRecord,
}

pub const ORDER: [Step; 6] = [
    Step::CheckUnpaidRooms,
    Step::PrepareReminder,
    Step::CheckWording,
    Step::AskBeforeSending,
    Step::SendApprovedReminder,
    Step::KeepRecord,
];

impl Step {
    /// One plain phrase for this step in the owner's language.
    pub fn label(self, locale: Locale) -> &'static str {
        match (self, locale) {
            (Step::CheckUnpaidRooms, Locale::En) => "Check unpaid rooms",
            (Step::CheckUnpaidRooms, Locale::Id) => "Cek kamar yang belum bayar",
            (Step::PrepareReminder, Locale::En) => "Prepare reminder",
            (Step::PrepareReminder, Locale::Id) => "Siapkan pengingat",
            (Step::CheckWording, Locale::En) => "Check the wording",
            (Step::CheckWording, Locale::Id) => "Periksa kata-katanya",
            (Step::AskBeforeSending, Locale::En) => "Ask before sending",
            (Step::AskBeforeSending, Locale::Id) => "Tanya dulu sebelum kirim",
            (Step::SendApprovedReminder, Locale::En) => "Send the approved reminder",
            (Step::SendApprovedReminder, Locale::Id) => "Kirim pengingat yang disetujui",
            (Step::KeepRecord, Locale::En) => "Keep a record",
            (Step::KeepRecord, Locale::Id) => "Simpan catatannya",
        }
    }

    /// Position in the owner-facing order, starting at 1.
    pub fn position(self) -> usize {
        ORDER.iter().position(|s| *s == self).map_or(0, |i| i + 1)
    }
}

/// Words an owner should never read. Whole words match exactly; stems of four or
/// more letters also match longer forms (for example "nodes", "tokens").
const BANNED_WORDS: &[&str] = &[
    "api", "sql", "cli", "sdk", "url", "uuid", "jwt", "hmac", "http", "https", "yaml", "cron",
    "mcp", "wasm",
];
const BANNED_STEMS: &[&str] = &[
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
];

/// Returns the first technical word found, or `None` when the text is plain.
pub fn contains_jargon(text: &str) -> Option<&'static str> {
    let lower = text.to_lowercase();
    for word in lower.split(|c: char| !c.is_alphanumeric()) {
        if word.is_empty() {
            continue;
        }
        if let Some(hit) = BANNED_WORDS.iter().find(|b| **b == word) {
            return Some(hit);
        }
        if let Some(hit) = BANNED_STEMS.iter().find(|b| word.starts_with(**b)) {
            return Some(hit);
        }
    }
    None
}

fn bill_noun(bill: Bill, locale: Locale) -> &'static str {
    match (bill, locale) {
        (Bill::Rent, Locale::En) => "rent",
        (Bill::Invoice, Locale::En) => "the invoice",
        (Bill::Bill, Locale::En) => "the bill",
        (Bill::Rent, Locale::Id) => "sewa",
        (Bill::Invoice, Locale::Id) => "faktur",
        (Bill::Bill, Locale::Id) => "tagihan",
    }
}

fn audience(bill: Bill, locale: Locale) -> &'static str {
    match (bill, locale) {
        (Bill::Rent, Locale::En) => "unpaid tenants",
        (Bill::Invoice, Locale::En) => "customers with unpaid invoices",
        (Bill::Bill, Locale::En) => "people with unpaid bills",
        (Bill::Rent, Locale::Id) => "penyewa yang belum bayar",
        (Bill::Invoice, Locale::Id) => "pelanggan yang fakturnya belum dibayar",
        (Bill::Bill, Locale::Id) => "orang yang tagihannya belum dibayar",
    }
}

/// The "when" part of the goal sentence, in plain words.
pub fn timing_phrase(when: Predicate, bill: Bill, locale: Locale) -> String {
    let b = bill_noun(bill, locale);
    match (when, locale) {
        (Predicate::ThreeDaysBefore, Locale::En) => format!("Three days before {b} is due"),
        (Predicate::DueTomorrow, Locale::En) => format!("One day before {b} is due"),
        (Predicate::DueToday, Locale::En) => format!("On the day {b} is due"),
        (Predicate::OneDayLate, Locale::En) => format!("One day after {b} was due"),
        (Predicate::ThreeDaysLate, Locale::En) => format!("Three days after {b} was due"),
        (Predicate::TenDaysLate, Locale::En) => format!("Ten days after {b} was due"),
        (Predicate::Unpaid, Locale::En) => format!("While {b} is still unpaid"),
        (Predicate::Paid, Locale::En) => format!("Once {b} is paid"),
        (Predicate::PositiveBalance, Locale::En) => format!("While money is still owed on {b}"),
        (Predicate::ZeroBalance, Locale::En) => format!("Once nothing is owed on {b}"),
        (Predicate::ThreeDaysBefore, Locale::Id) => format!("Tiga hari sebelum {b} jatuh tempo"),
        (Predicate::DueTomorrow, Locale::Id) => format!("Satu hari sebelum {b} jatuh tempo"),
        (Predicate::DueToday, Locale::Id) => format!("Pada hari {b} jatuh tempo"),
        (Predicate::OneDayLate, Locale::Id) => format!("Satu hari setelah {b} jatuh tempo"),
        (Predicate::ThreeDaysLate, Locale::Id) => format!("Tiga hari setelah {b} jatuh tempo"),
        (Predicate::TenDaysLate, Locale::Id) => format!("Sepuluh hari setelah {b} jatuh tempo"),
        (Predicate::Unpaid, Locale::Id) => format!("Selama {b} belum dibayar"),
        (Predicate::Paid, Locale::Id) => format!("Setelah {b} dibayar"),
        (Predicate::PositiveBalance, Locale::Id) => {
            format!("Selama masih ada sisa yang harus dibayar pada {b}")
        }
        (Predicate::ZeroBalance, Locale::Id) => {
            format!("Setelah tidak ada lagi sisa yang harus dibayar pada {b}")
        }
    }
}

/// One plain sentence: when it happens, what Reeve does, and that it asks first.
/// Reeve never sends without asking (BR-001), so the ask is always part of the sentence.
/// Returns `None` for conditions that mean nothing is owed, because a reminder goal
/// makes no sense there.
pub fn goal_sentence(when: Predicate, bill: Bill, locale: Locale) -> Option<String> {
    if matches!(when, Predicate::Paid | Predicate::ZeroBalance) {
        return None;
    }
    let timing = timing_phrase(when, bill, locale);
    let who = audience(bill, locale);
    Some(match locale {
        Locale::En => format!("{timing}, Reeve drafts reminders to {who} and asks you before sending"),
        Locale::Id => format!(
            "{timing}, Reeve menyiapkan pengingat untuk {who} dan bertanya kepada Anda sebelum mengirim"
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    const ALL_PREDICATES: [Predicate; 10] = [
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

    #[test]
    fn named_steps_match_the_agreed_phrases() {
        assert_eq!(
            Step::CheckUnpaidRooms.label(Locale::En),
            "Check unpaid rooms"
        );
        assert_eq!(Step::PrepareReminder.label(Locale::En), "Prepare reminder");
        assert_eq!(
            Step::AskBeforeSending.label(Locale::En),
            "Ask before sending"
        );
    }

    #[test]
    fn every_step_has_plain_labels_in_both_locales() {
        let mut seen = HashSet::new();
        for step in ORDER {
            for locale in LOCALES {
                let label = step.label(locale);
                assert!(!label.trim().is_empty(), "{step:?} {locale:?} is empty");
                assert_eq!(contains_jargon(label), None, "{step:?} {locale:?}: {label}");
                assert!(label.split_whitespace().count() <= 6, "too long: {label}");
                assert!(
                    seen.insert((locale == Locale::En, label)),
                    "duplicate: {label}"
                );
            }
            assert_ne!(step.label(Locale::En), step.label(Locale::Id));
        }
    }

    #[test]
    fn order_is_unique_complete_and_ends_with_ask_before_send() {
        assert_eq!(ORDER.iter().collect::<HashSet<_>>().len(), ORDER.len());
        for (i, step) in ORDER.iter().enumerate() {
            assert_eq!(step.position(), i + 1);
        }
        assert!(Step::AskBeforeSending.position() < Step::SendApprovedReminder.position());
        assert!(Step::CheckUnpaidRooms.position() < Step::PrepareReminder.position());
    }

    #[test]
    fn jargon_scan_catches_technical_words_and_spares_plain_ones() {
        for bad in [
            "Call the API",
            "Send a webhook",
            "Read the JSON",
            "Refresh the token",
            "Deploy now",
            "Visit a node",
            "Check the nodes",
            "see https link",
        ] {
            assert!(contains_jargon(bad).is_some(), "missed: {bad}");
        }
        for ok in [
            "Check unpaid rooms",
            "Kirim pengingat yang disetujui",
            "Visit the city capital",
        ] {
            assert_eq!(contains_jargon(ok), None, "false alarm: {ok}");
        }
    }

    #[test]
    fn the_rent_goal_reads_as_agreed() {
        assert_eq!(
            goal_sentence(Predicate::ThreeDaysBefore, Bill::Rent, Locale::En).unwrap(),
            "Three days before rent is due, Reeve drafts reminders to unpaid tenants and asks you before sending"
        );
        assert_eq!(
            goal_sentence(Predicate::ThreeDaysBefore, Bill::Rent, Locale::Id).unwrap(),
            "Tiga hari sebelum sewa jatuh tempo, Reeve menyiapkan pengingat untuk penyewa yang belum bayar dan bertanya kepada Anda sebelum mengirim"
        );
    }

    fn render_all() -> String {
        let mut out = String::new();
        for locale in LOCALES {
            for bill in BILLS {
                for when in ALL_PREDICATES {
                    let Some(sentence) = goal_sentence(when, bill, locale) else {
                        continue;
                    };
                    out.push_str(&format!("{locale:?} {bill:?} {when:?}: {sentence}\n"));
                }
            }
        }
        out
    }

    #[test]
    fn every_goal_sentence_is_plain_and_asks_first() {
        for locale in LOCALES {
            for bill in BILLS {
                for when in ALL_PREDICATES {
                    let Some(s) = goal_sentence(when, bill, locale) else {
                        assert!(matches!(when, Predicate::Paid | Predicate::ZeroBalance));
                        continue;
                    };
                    assert_eq!(contains_jargon(&s), None, "{s}");
                    assert!(s.starts_with(|c: char| c.is_uppercase()), "{s}");
                    assert_eq!(s.matches(',').count(), 1, "one clause break: {s}");
                    assert!(!s.ends_with('.'), "{s}");
                    let asks = match locale {
                        Locale::En => s.ends_with("asks you before sending"),
                        Locale::Id => s.ends_with("bertanya kepada Anda sebelum mengirim"),
                    };
                    assert!(asks, "must ask first: {s}");
                }
            }
        }
    }

    #[test]
    fn goal_sentences_match_the_golden_file() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/golden/goal-sentences.txt"
        );
        let actual = render_all();
        if std::env::var("REEVE_UPDATE_GOLDEN").is_ok() {
            std::fs::create_dir_all(std::path::Path::new(path).parent().unwrap()).unwrap();
            std::fs::write(path, &actual).unwrap();
        }
        let golden = std::fs::read_to_string(path).expect("golden file missing");
        assert_eq!(
            actual, golden,
            "set REEVE_UPDATE_GOLDEN=1 to refresh after a reviewed wording change"
        );
        assert_eq!(contains_jargon(&golden), None);
    }
}
