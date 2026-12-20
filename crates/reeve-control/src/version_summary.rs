//! The plain-word summary of what a version does (T-WF-811, BP-12.2.1.1, F-WF-01, F-DC-01).
//!
//! The approval card opens with one sentence the owner can read in five seconds, for example
//! "Every day at 08:00 WIB, check rent due in 3 days; ask you before sending any reminder", then two
//! short lists: what Reeve does on its own and what waits for the owner's OK first.
//!
//! The summary is built from the same typed schedule and conditions the version runs on
//! ([`TriggerBlock`]), never typed by hand, and it is tied to one frozen version:
//!
//! - A summary carries the version hash it was made for. [`Summary::show`] is given the hash of the
//!   version now on the approval card and refuses a summary made for another version
//!   ([`SummaryError::Stale`]).
//! - The summary also carries a fingerprint of its own words. A summary whose words were edited after
//!   it was made is refused too ([`SummaryError::Tampered`]).
//! - Reeve never sends without asking (BR-001), so the "asks first" list always holds the send step.
//!
//! Data and copy only, in English and Indonesian: no screen framework (decision D-07 is still open),
//! no network, no model.

use crate::p2_defs::JARGON;
use reeve_receipts::sha256_hex;
use reeve_verify::{Frozen, Lang};
use reeve_workflow::copy::{contains_jargon, Bill, Locale, Step};
use reeve_workflow::predicates::Predicate;
use reeve_workflow::recipe::TriggerBlock;
use reeve_workflow::triggers::Trigger;

/// Words an owner should never read on this card, in either language.
const INTERNAL: [&str; 7] = [
    "audit", "builder", "hash", "ledger", "receipt", "sandbox", "agent",
];

/// Steps Reeve does by itself, and the one step that waits for the owner, in the order they happen.
pub const RUNS_ALONE: [Step; 4] = [
    Step::CheckUnpaidRooms,
    Step::PrepareReminder,
    Step::CheckWording,
    Step::KeepRecord,
];
pub const ASKS_FIRST: [Step; 1] = [Step::SendApprovedReminder];

/// Why no summary was made or shown. Nothing is shown to approve.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SummaryError {
    /// The version has no hash to tie the summary to.
    NoVersion,
    /// The version does not run on a schedule of whole days, so the sentence would be wrong.
    NotWholeDays,
    /// The version has no conditions, so there is nothing to say about what it checks.
    NoConditions,
    /// The conditions mean nothing is owed, so a reminder makes no sense.
    NothingOwed,
    /// The summary was made for another version.
    Stale,
    /// The words of the summary changed after it was made.
    Tampered,
}

impl SummaryError {
    /// What the owner reads, in plain words.
    pub fn owner_message(&self, lang: Lang) -> &'static str {
        match (self, lang) {
            (SummaryError::Stale, Lang::English) => {
                "This summary is for an older version. Reeve is writing a new one."
            }
            (SummaryError::Stale, Lang::Indonesian) => {
                "Ringkasan ini untuk versi yang lebih lama. Reeve sedang menulis yang baru."
            }
            (SummaryError::Tampered, Lang::English) => {
                "This summary does not match what was written. Reeve will not show it."
            }
            (SummaryError::Tampered, Lang::Indonesian) => {
                "Ringkasan ini tidak sama dengan yang ditulis. Reeve tidak akan menampilkannya."
            }
            (_, Lang::English) => {
                "Reeve cannot describe this version in plain words yet, so there is nothing to approve."
            }
            (_, Lang::Indonesian) => {
                "Reeve belum bisa menjelaskan versi ini dengan kata sederhana, jadi belum ada yang bisa disetujui."
            }
        }
    }
}

fn locale(lang: Lang) -> Locale {
    match lang {
        Lang::English => Locale::En,
        Lang::Indonesian => Locale::Id,
    }
}

fn bill_noun(bill: Bill, lang: Lang) -> &'static str {
    match (bill, lang) {
        (Bill::Rent, Lang::English) => "rent",
        (Bill::Invoice, Lang::English) => "invoices",
        (Bill::Bill, Lang::English) => "bills",
        (Bill::Rent, Lang::Indonesian) => "sewa",
        (Bill::Invoice, Lang::Indonesian) => "faktur",
        (Bill::Bill, Lang::Indonesian) => "tagihan",
    }
}

/// `Some(true)` for a timing condition, `Some(false)` for a balance condition, `None` when nothing
/// is owed.
fn kind(p: Predicate) -> Option<bool> {
    match p {
        Predicate::ThreeDaysBefore
        | Predicate::DueTomorrow
        | Predicate::DueToday
        | Predicate::OneDayLate
        | Predicate::ThreeDaysLate
        | Predicate::TenDaysLate => Some(true),
        Predicate::Unpaid | Predicate::PositiveBalance => Some(false),
        Predicate::Paid | Predicate::ZeroBalance => None,
    }
}

fn condition(p: Predicate, lang: Lang) -> &'static str {
    match (p, lang) {
        (Predicate::ThreeDaysBefore, Lang::English) => "due in 3 days",
        (Predicate::DueTomorrow, Lang::English) => "due tomorrow",
        (Predicate::DueToday, Lang::English) => "due today",
        (Predicate::OneDayLate, Lang::English) => "1 day late",
        (Predicate::ThreeDaysLate, Lang::English) => "3 days late",
        (Predicate::TenDaysLate, Lang::English) => "10 days late",
        (Predicate::Unpaid, Lang::English) => "still unpaid",
        (Predicate::PositiveBalance, Lang::English) => "with money still owed",
        (Predicate::ThreeDaysBefore, Lang::Indonesian) => "yang jatuh tempo 3 hari lagi",
        (Predicate::DueTomorrow, Lang::Indonesian) => "yang jatuh tempo besok",
        (Predicate::DueToday, Lang::Indonesian) => "yang jatuh tempo hari ini",
        (Predicate::OneDayLate, Lang::Indonesian) => "yang terlambat 1 hari",
        (Predicate::ThreeDaysLate, Lang::Indonesian) => "yang terlambat 3 hari",
        (Predicate::TenDaysLate, Lang::Indonesian) => "yang terlambat 10 hari",
        (Predicate::Unpaid, Lang::Indonesian) => "yang belum dibayar",
        (Predicate::PositiveBalance, Lang::Indonesian) => "yang masih ada sisanya",
        (Predicate::Paid | Predicate::ZeroBalance, _) => "",
    }
}

fn clock(minute_wib: u16) -> String {
    format!("{:02}:{:02}", minute_wib / 60, minute_wib % 60)
}

/// The one sentence. Built from the schedule and conditions, so it cannot say more than the version
/// does.
pub fn sentence(block: &TriggerBlock, bill: Bill, lang: Lang) -> Result<String, SummaryError> {
    let (interval, minute) = match &block.trigger {
        Trigger::Schedule {
            interval_minutes,
            minute_wib,
        } if *interval_minutes >= 1440 && interval_minutes % 1440 == 0 => {
            (*interval_minutes / 1440, *minute_wib)
        }
        _ => return Err(SummaryError::NotWholeDays),
    };
    if block.all.is_empty() {
        return Err(SummaryError::NoConditions);
    }
    if block.all.iter().any(|p| kind(*p).is_none()) {
        return Err(SummaryError::NothingOwed);
    }
    // A balance condition is implied by a timing condition, so only say it alone.
    let has_timing = block.all.iter().any(|p| kind(*p) == Some(true));
    let parts: Vec<&str> = block
        .all
        .iter()
        .filter(|p| !has_timing || kind(**p) == Some(true))
        .map(|p| condition(*p, lang))
        .collect();
    let noun = bill_noun(bill, lang);
    let time = clock(minute);
    Ok(match lang {
        Lang::English => {
            let every = if interval == 1 {
                "Every day".to_string()
            } else {
                format!("Every {interval} days")
            };
            format!(
                "{every} at {time} WIB, check {noun} {}; ask you before sending any reminder",
                parts.join(" and ")
            )
        }
        Lang::Indonesian => {
            let every = if interval == 1 {
                "Setiap hari".to_string()
            } else {
                format!("Setiap {interval} hari")
            };
            format!(
                "{every} pukul {time} WIB, cek {noun} {}; tanya Anda dulu sebelum mengirim pengingat apa pun",
                parts.join(" dan ")
            )
        }
    })
}

/// The summary of one frozen version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub lang: Lang,
    /// The version this summary was made for.
    pub version_hash: String,
    pub headline: String,
    pub heading_alone: String,
    pub runs_alone: Vec<String>,
    pub heading_asks: String,
    pub asks_first: Vec<String>,
    fingerprint: String,
}

impl Summary {
    /// The words of the summary in one text, for tests and for one place to read it.
    pub fn text(&self) -> String {
        let mut out = vec![self.headline.clone(), self.heading_alone.clone()];
        out.extend(self.runs_alone.iter().cloned());
        out.push(self.heading_asks.clone());
        out.extend(self.asks_first.iter().cloned());
        out.join("\n")
    }

    fn fingerprint_of(version_hash: &str, text: &str) -> String {
        sha256_hex(format!("{version_hash}\n{text}").as_bytes())
    }

    /// Hand the summary to the approval card, but only when it still fits `current_hash`, the
    /// version now on the card, and its words are as written.
    pub fn show(&self, current_hash: &str) -> Result<&Summary, SummaryError> {
        if self.version_hash != current_hash {
            return Err(SummaryError::Stale);
        }
        if self.fingerprint != Self::fingerprint_of(&self.version_hash, &self.text()) {
            return Err(SummaryError::Tampered);
        }
        Ok(self)
    }
}

/// Make the summary for a version with this hash.
pub fn summarize(
    version_hash: &str,
    block: &TriggerBlock,
    bill: Bill,
    lang: Lang,
) -> Result<Summary, SummaryError> {
    if version_hash.trim().is_empty() {
        return Err(SummaryError::NoVersion);
    }
    let headline = sentence(block, bill, lang)?;
    let loc = locale(lang);
    let (heading_alone, heading_asks) = match lang {
        Lang::English => ("Runs on its own", "Asks you first"),
        Lang::Indonesian => ("Jalan sendiri", "Tanya Anda dulu"),
    };
    let mut summary = Summary {
        lang,
        version_hash: version_hash.to_string(),
        headline,
        heading_alone: heading_alone.to_string(),
        runs_alone: RUNS_ALONE
            .iter()
            .map(|s| s.label(loc).to_string())
            .collect(),
        heading_asks: heading_asks.to_string(),
        asks_first: ASKS_FIRST
            .iter()
            .map(|s| s.label(loc).to_string())
            .collect(),
        fingerprint: String::new(),
    };
    summary.fingerprint = Summary::fingerprint_of(version_hash, &summary.text());
    Ok(summary)
}

/// Make the summary for a frozen version, using its own hash.
pub fn summarize_frozen(
    frozen: &Frozen,
    block: &TriggerBlock,
    bill: Bill,
    lang: Lang,
) -> Result<Summary, SummaryError> {
    summarize(frozen.hash(), block, bill, lang)
}

/// Problems with a finished summary. An empty list means it is fit to show.
pub fn check_summary(summary: &Summary) -> Vec<String> {
    let mut bad = Vec::new();
    if summary.headline.trim().is_empty() {
        bad.push("the summary must say what the version does".to_string());
    }
    if summary.headline.split_whitespace().count() > 30 {
        bad.push("the summary sentence is too long to read at a glance".to_string());
    }
    if !summary.headline.contains("WIB") {
        bad.push("the summary must say when, in WIB".to_string());
    }
    if summary.asks_first.is_empty() {
        bad.push("the summary must say what asks first".to_string());
    }
    if summary.runs_alone.is_empty() {
        bad.push("the summary must say what runs on its own".to_string());
    }
    let sending = Step::SendApprovedReminder.label(locale(summary.lang));
    if summary.runs_alone.iter().any(|s| s == sending) {
        bad.push("sending must never be listed as running on its own".to_string());
    }
    if !summary.asks_first.iter().any(|s| s == sending) {
        bad.push("sending must be listed as asking first".to_string());
    }
    if let Some(word) = contains_jargon(&summary.text()) {
        bad.push(format!("technical word: {word}"));
    }
    let lower = summary.text().to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).collect();
    for w in INTERNAL.iter().chain(JARGON.iter()) {
        if words.contains(w) {
            bad.push(format!("internal or technical word: {w}"));
        }
    }
    bad
}
