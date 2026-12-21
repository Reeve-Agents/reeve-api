//! Plain-words run history (T-WF-853, BP-13.1.1, F-WF-08, F-PL-01, SEQ-WF-08).
//!
//! Every started, skipped, paused or failed scheduled run becomes one line the owner can read, in
//! English or Indonesian, with a link to its receipt. Example:
//! `Monday 08:00: reminded 3 tenants, 1 skipped, 0 problems`.
//!
//! The lines come from the receipts, so they cannot say more than the receipts do. The counts
//! (people reminded, people skipped, problems) come from the run's own result and are passed in;
//! a started run with no result yet says so and does not guess. Receipt reasons are short codes;
//! each one maps to a sentence, and a code the table does not know becomes a general sentence, so
//! no raw code or error text ever reaches the owner.
//!
//! Library only: no clock, no network.

use crate::schedule::Date;
use reeve_receipts::{Body, Entry, LifecycleEvent};
use reeve_workflow::copy::Locale;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How the run ended, in the owner's four words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunKind {
    /// The run started and reminders went out (or are going out).
    Sent,
    /// Reeve chose not to run, and nothing was wrong.
    Skipped,
    /// Reeve held back because automations or this one are paused.
    Paused,
    /// A check failed.
    Failed,
}

/// The result of a run, as counted by the run itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counts {
    pub reminded: u32,
    pub skipped: u32,
    pub problems: u32,
}

/// A noun in one form for exactly 1 and one form for any other number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Noun {
    pub one: String,
    pub many: String,
}

impl Noun {
    pub fn new(one: &str, many: &str) -> Noun {
        Noun {
            one: one.to_string(),
            many: many.to_string(),
        }
    }

    fn pick(&self, n: u32) -> &str {
        if n == 1 {
            &self.one
        } else {
            &self.many
        }
    }
}

/// What the owner calls the people reminded, in each language ("tenants", "penyewa").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Nouns {
    pub en: Noun,
    pub id: Noun,
}

impl Default for Nouns {
    fn default() -> Nouns {
        Nouns {
            en: Noun::new("person", "people"),
            id: Noun::new("orang", "orang"),
        }
    }
}

/// One scheduled run, read from a receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunRecord {
    pub run_id: String,
    /// The receipt's Jakarta time text, for example `2026-12-21T08:00:00+07:00`.
    pub at: String,
    pub kind: RunKind,
    /// The receipt's short reason code, when it has one.
    pub reason: Option<String>,
    pub counts: Option<Counts>,
    pub receipt_hash: String,
}

/// One line of history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryLine {
    pub text: String,
    /// A path to the receipt, shown as a link. Not part of the sentence.
    pub receipt_link: String,
}

const PAUSE_REASONS: [&str; 4] = [
    "paused",
    "version_changed",
    "stopped_after_failures",
    "connector_blocked",
];

impl RunRecord {
    /// Read one ledger entry. Only the schedule and check receipts of a run make a line; every
    /// other kind of entry gives `None`.
    pub fn from_entry(entry: &Entry) -> Option<RunRecord> {
        let body: Body =
            serde_json::from_value(serde_json::Value::Object(entry.fields().clone())).ok()?;
        let Body::Lifecycle(b) = body else {
            return None;
        };
        let reason = b.reason.clone();
        let paused = reason
            .as_deref()
            .is_some_and(|r| PAUSE_REASONS.contains(&r));
        let kind = match b.event {
            LifecycleEvent::ScheduleStarted => RunKind::Sent,
            LifecycleEvent::ScheduleSkipped if paused => RunKind::Paused,
            LifecycleEvent::ScheduleSkipped => RunKind::Skipped,
            LifecycleEvent::ValidatorFailed => RunKind::Failed,
            _ => return None,
        };
        Some(RunRecord {
            run_id: b.run_id,
            at: b.at,
            kind,
            reason,
            counts: None,
            receipt_hash: entry.entry_hash()?.to_string(),
        })
    }
}

/// Day of the week for a calendar day (0 is Sunday). Sakamoto's method.
fn weekday(d: Date) -> usize {
    const T: [i64; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if d.month < 3 { d.year - 1 } else { d.year };
    ((y + y / 4 - y / 100 + y / 400 + T[(d.month - 1) as usize] + i64::from(d.day)) % 7) as usize
}

const DAYS_EN: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
const DAYS_ID: [&str; 7] = [
    "Minggu", "Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu",
];

/// `Monday 08:00` from `2026-12-21T08:00:00+07:00`. A text that is not a Jakarta time gives
/// the plain word for "an unknown time".
pub(crate) fn when(at: &str, locale: Locale) -> String {
    when_known(at, locale).unwrap_or_else(|| match locale {
        Locale::En => "Unknown time".to_string(),
        Locale::Id => "Waktu tidak diketahui".to_string(),
    })
}

/// The same text as [`when`], or `None` when `at` is not a Jakarta time.
pub(crate) fn when_known(at: &str, locale: Locale) -> Option<String> {
    let (date, time) = at.split_once('T')?;
    let mut d = date.split('-');
    let year: i64 = d.next()?.parse().ok()?;
    let month: u32 = d.next()?.parse().ok()?;
    let day: u32 = d.next()?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let hm = time.get(..5)?;
    let names = match locale {
        Locale::En => &DAYS_EN,
        Locale::Id => &DAYS_ID,
    };
    Some(format!(
        "{} {hm}",
        names[weekday(Date { year, month, day })]
    ))
}

/// The plain sentence for a receipt reason. A code that is not listed gets a general sentence.
pub fn reason_words(code: Option<&str>, locale: Locale) -> &'static str {
    match (code.unwrap_or(""), locale) {
        ("retired", Locale::En) => "this automation was switched off",
        ("retired", Locale::Id) => "otomasi ini sudah dimatikan",
        ("draft", Locale::En) => "it is not approved yet",
        ("draft", Locale::Id) => "belum disetujui",
        ("not_schedule", Locale::En) => "it is not set to run on a schedule",
        ("not_schedule", Locale::Id) => "tidak diatur berjalan sesuai jadwal",
        ("bad_schedule", Locale::En) => "its schedule is not valid",
        ("bad_schedule", Locale::Id) => "jadwalnya tidak valid",
        ("unknown_workflow", Locale::En) => "Reeve did not know this automation",
        ("unknown_workflow", Locale::Id) => "Reeve tidak mengenal otomasi ini",
        ("paused", Locale::En) => "automations are paused",
        ("paused", Locale::Id) => "otomasi sedang dijeda",
        ("version_changed", Locale::En) => "the saved version is not the one you approved",
        ("version_changed", Locale::Id) => "versi tersimpan bukan yang Anda setujui",
        ("unaudited", Locale::En) => "this version has not passed the required check yet",
        ("unaudited", Locale::Id) => "versi ini belum lolos pemeriksaan yang diperlukan",
        ("duplicate_ignored", Locale::En) => "it had already run for this day",
        ("duplicate_ignored", Locale::Id) => "sudah berjalan untuk hari ini",
        ("missed_window", Locale::En) => "Reeve was offline on that day",
        ("missed_window", Locale::Id) => "Reeve sedang tidak aktif pada hari itu",
        ("stopped_after_failures", Locale::En) => "it stopped after 3 failed checks in a row",
        ("stopped_after_failures", Locale::Id) => {
            "berhenti setelah 3 pemeriksaan gagal berturut-turut"
        }
        ("connector_blocked", Locale::En) => "a connected app was disconnected or blocked",
        ("connector_blocked", Locale::Id) => "aplikasi terhubung telah diputus atau diblokir",
        (_, Locale::En) => "Reeve could not run it",
        (_, Locale::Id) => "Reeve tidak dapat menjalankannya",
    }
}

fn count_words(n: u32, noun: &Noun) -> String {
    format!("{n} {}", noun.pick(n))
}

/// One plain-words line for one run.
pub fn describe(run: &RunRecord, nouns: &Nouns, locale: Locale) -> HistoryLine {
    let when = when(&run.at, locale);
    let why = reason_words(run.reason.as_deref(), locale);
    let text = match (run.kind, locale) {
        (RunKind::Sent, Locale::En) => match run.counts {
            Some(c) => format!(
                "{when}: reminded {}, {} skipped, {} {}",
                count_words(c.reminded, &nouns.en),
                c.skipped,
                c.problems,
                if c.problems == 1 {
                    "problem"
                } else {
                    "problems"
                }
            ),
            None => format!("{when}: started, the results are not in yet"),
        },
        (RunKind::Sent, Locale::Id) => match run.counts {
            Some(c) => format!(
                "{when}: mengingatkan {}, {} dilewati, {} masalah",
                count_words(c.reminded, &nouns.id),
                c.skipped,
                c.problems
            ),
            None => format!("{when}: dimulai, hasilnya belum masuk"),
        },
        (RunKind::Skipped, Locale::En) => format!("{when}: skipped, {why}. Nothing was sent"),
        (RunKind::Skipped, Locale::Id) => {
            format!("{when}: dilewati, {why}. Tidak ada yang dikirim")
        }
        (RunKind::Paused, Locale::En) => format!("{when}: paused, {why}. Nothing was sent"),
        (RunKind::Paused, Locale::Id) => format!("{when}: dijeda, {why}. Tidak ada yang dikirim"),
        (RunKind::Failed, Locale::En) => {
            format!("{when}: did not finish, a check did not pass. Nothing more was sent")
        }
        (RunKind::Failed, Locale::Id) => {
            format!(
                "{when}: tidak selesai, satu pemeriksaan tidak lolos. Tidak ada lagi yang dikirim"
            )
        }
    };
    HistoryLine {
        text,
        receipt_link: format!("/receipts/{}", run.receipt_hash),
    }
}

/// History for a list of ledger entries, oldest first. Entries that are not a scheduled run are
/// left out. `counts` holds each run's result by run id.
pub fn lines(
    entries: &[Entry],
    counts: &BTreeMap<String, Counts>,
    nouns: &Nouns,
    locale: Locale,
) -> Vec<HistoryLine> {
    entries
        .iter()
        .filter_map(RunRecord::from_entry)
        .map(|mut r| {
            r.counts = counts.get(&r.run_id).copied();
            describe(&r, nouns, locale)
        })
        .collect()
}
