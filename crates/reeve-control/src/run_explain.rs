//! Explain a run in plain words (T-AG-923, BP-11, F-AG-08, SEQ-AG-08).
//!
//! The owner asks "what happened in this run?". The answer is a short business explanation in
//! English and Indonesian, built only from the facts the caller passes in (what the run's own
//! record says). Three promises:
//!
//! - **Nothing is invented.** A fact that is missing is named as missing ("the record does not
//!   show: how many people were reminded"). No number, time, reason or outcome is guessed.
//! - **Claims are checked.** An agent draft may assert things ("it reminded 5 people", "it sent
//!   the message"). [`Claim`]s are compared with the facts; only facts reach the text, and every
//!   claim the facts do not support is counted as left out. A claim never changes the text.
//! - **Private content is left out.** People appear only as pseudonyms like `K03`. Real names,
//!   phone numbers, emails, ID or card numbers, message text and anything that looks like an
//!   order to the reader never reach the text. A free-text label is shown only when it is plain,
//!   short and clean; otherwise the text says "this automation".
//!
//! Library only: no clock, no network, no model calls. The same facts always give the same text.

use crate::history::{reason_words, when_known, Counts, RunKind};
use reeve_receipts::privacy::PiiScanner;
use reeve_verify::sanitize::tag_untrusted;
use reeve_verify::Lang;
use reeve_workflow::copy::Locale;
use serde::{Deserialize, Serialize};

/// Most pseudonyms named in one explanation. Others are counted, not listed.
pub const MAX_NAMED: usize = 5;

/// Longest label shown, in characters.
pub const MAX_LABEL: usize = 40;

/// What the run's own record says. Every field may be missing; a missing field is never filled in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunFacts {
    /// The run's reference, shown only if it is short and made of letters, digits, `-` and `_`.
    pub run_id: Option<String>,
    /// The owner's name for the automation. Untrusted free text.
    pub label: Option<String>,
    /// The record's Jakarta time, for example `2026-12-21T08:00:00+07:00`.
    pub at: Option<String>,
    pub kind: Option<RunKind>,
    /// The record's short reason code.
    pub reason: Option<String>,
    pub counts: Option<Counts>,
    /// People the run touched. Only pseudonyms like `K03` are ever shown. Untrusted text.
    pub people: Vec<String>,
    /// The record's SHA-256 digest in lower-case hex. A value of any other shape is not shown.
    pub receipt_hash: Option<String>,
}

/// Something a draft says about the run, to be checked against the facts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Claim {
    Kind(RunKind),
    Reminded(u32),
    Skipped(u32),
    Problems(u32),
    /// "A message went out" (`true`) or "nothing went out" (`false`).
    AnythingSent(bool),
    /// A reason code.
    Reason(String),
    /// A person, by pseudonym.
    Person(String),
}

/// What the facts say about one claim.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// The facts say the same.
    Supported,
    /// The facts say something else.
    Contradicted,
    /// The facts do not cover it.
    NotInFacts,
    /// It names a person by something other than a pseudonym. Never repeated.
    Private,
}

/// The verdict for the claim at `index` in the list that was passed in. The claim's own content
/// is not copied here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimCheck {
    pub index: usize,
    pub verdict: Verdict,
}

/// A fact the explanation needed and did not have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Missing {
    When,
    WhatHappened,
    Reason,
    Counts,
    Proof,
}

impl Missing {
    fn words(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Self::When, Lang::English) => "when it ran",
            (Self::When, Lang::Indonesian) => "kapan berjalan",
            (Self::WhatHappened, Lang::English) => "what happened",
            (Self::WhatHappened, Lang::Indonesian) => "apa yang terjadi",
            (Self::Reason, Lang::English) => "why it did not run",
            (Self::Reason, Lang::Indonesian) => "mengapa tidak berjalan",
            (Self::Counts, Lang::English) => "how many people were reminded",
            (Self::Counts, Lang::Indonesian) => "berapa orang yang diingatkan",
            (Self::Proof, Lang::English) => "the proof of this run",
            (Self::Proof, Lang::Indonesian) => "bukti proses ini",
        }
    }
}

/// The finished explanation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Explanation {
    pub english: String,
    pub indonesian: String,
    /// A path to the proof, shown as a link. Not part of the sentences. `None` when the facts
    /// have no usable digest.
    pub receipt_link: Option<String>,
    pub missing: Vec<Missing>,
    pub checks: Vec<ClaimCheck>,
    /// People who were not named, to keep their details private.
    pub people_not_named: usize,
    /// The label was not shown because it was not plain.
    pub label_hidden: bool,
    /// The record disagrees with itself, so its numbers were left out.
    pub inconsistent: bool,
}

impl Explanation {
    pub fn text(&self, lang: Lang) -> &str {
        match lang {
            Lang::English => &self.english,
            Lang::Indonesian => &self.indonesian,
        }
    }

    /// How many claims the facts did not support.
    pub fn left_out(&self) -> usize {
        self.checks
            .iter()
            .filter(|c| c.verdict != Verdict::Supported)
            .count()
    }
}

/// `K03`: one capital letter and two or three digits.
fn is_pseudonym(s: &str) -> bool {
    let b = s.as_bytes();
    (3..=4).contains(&b.len()) && b[0].is_ascii_uppercase() && b[1..].iter().all(u8::is_ascii_digit)
}

fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn plain_run_id(s: &str) -> bool {
    (1..=40).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// A label is shown only if it is short, plain letters, digits, spaces and `- _ .`, carries no
/// private shape, and gives no order.
fn plain_label(s: &str, scanner: &PiiScanner) -> bool {
    let s = s.trim();
    !s.is_empty()
        && s.chars().count() <= MAX_LABEL
        && s.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'))
        && scanner.scan_str(s).is_empty()
        && !tag_untrusted(s).is_flagged()
}

/// The counts, when the record agrees with itself. A run that did not send cannot have reminded
/// anyone.
fn usable_counts(f: &RunFacts) -> (Option<Counts>, bool) {
    match (f.kind, f.counts) {
        (Some(RunKind::Sent) | None, c) => (c, false),
        (Some(_), Some(c)) if c.reminded > 0 => (None, true),
        (Some(_), c) => (c, false),
    }
}

fn verdict(claim: &Claim, f: &RunFacts, counts: Option<Counts>, shown: &[String]) -> Verdict {
    let num = |want: u32, have: Option<u32>| match have {
        None => Verdict::NotInFacts,
        Some(h) if h == want => Verdict::Supported,
        Some(_) => Verdict::Contradicted,
    };
    match claim {
        Claim::Kind(k) => match f.kind {
            None => Verdict::NotInFacts,
            Some(have) if have == *k => Verdict::Supported,
            Some(_) => Verdict::Contradicted,
        },
        Claim::Reminded(n) => num(*n, counts.map(|c| c.reminded)),
        Claim::Skipped(n) => num(*n, counts.map(|c| c.skipped)),
        Claim::Problems(n) => num(*n, counts.map(|c| c.problems)),
        Claim::AnythingSent(want) => {
            let sent = match (f.kind, counts) {
                (Some(RunKind::Skipped | RunKind::Paused), _) => Some(false),
                (Some(RunKind::Sent), Some(c)) => Some(c.reminded > 0),
                _ => None,
            };
            match sent {
                None => Verdict::NotInFacts,
                Some(s) if s == *want => Verdict::Supported,
                Some(_) => Verdict::Contradicted,
            }
        }
        Claim::Reason(code) => match &f.reason {
            None => Verdict::NotInFacts,
            Some(have) if have == code => Verdict::Supported,
            Some(_) => Verdict::Contradicted,
        },
        Claim::Person(alias) => {
            if !is_pseudonym(alias) {
                Verdict::Private
            } else if shown.contains(alias) {
                Verdict::Supported
            } else {
                Verdict::NotInFacts
            }
        }
    }
}

fn plural<'a>(n: usize, one: &'a str, many: &'a str) -> &'a str {
    if n == 1 {
        one
    } else {
        many
    }
}

fn join(items: &[&str], and: &str) -> String {
    match items {
        [] => String::new(),
        [a] => (*a).to_string(),
        [rest @ .., last] => format!("{} {and} {last}", rest.join(", ")),
    }
}

struct Parts<'a> {
    lang: Lang,
    label: Option<&'a str>,
    when: Option<String>,
    kind: Option<RunKind>,
    reason: Option<&'a str>,
    counts: Option<Counts>,
}

fn locale(lang: Lang) -> Locale {
    match lang {
        Lang::English => Locale::En,
        Lang::Indonesian => Locale::Id,
    }
}

/// The first sentence or two: what happened.
fn what_happened(p: &Parts<'_>) -> String {
    let en = p.lang == Lang::English;
    let subject = match (p.label, en) {
        (Some(l), true) => format!("the automation \"{l}\""),
        (Some(l), false) => format!("otomasi \"{l}\""),
        (None, true) => "this automation".to_string(),
        (None, false) => "otomasi ini".to_string(),
    };
    let lead = match (&p.when, en) {
        (Some(w), true) => format!("On {w}, {subject}"),
        (Some(w), false) => format!("Pada {w}, {subject}"),
        (None, _) => {
            let mut s = subject.clone();
            s[..1].make_ascii_uppercase();
            s
        }
    };
    let why = reason_words(p.reason, locale(p.lang));
    match (p.kind, en) {
        (None, true) => {
            format!("{lead}: the record does not say what happened. Nothing is guessed.")
        }
        (None, false) => {
            format!("{lead}: catatan tidak menyebut apa yang terjadi. Tidak ada yang ditebak.")
        }
        (Some(RunKind::Sent), true) => match p.counts {
            Some(c) => format!(
                "{lead} ran. It reminded {} {}, skipped {} and had {} {}.",
                c.reminded,
                plural(c.reminded as usize, "person", "people"),
                c.skipped,
                c.problems,
                plural(c.problems as usize, "problem", "problems"),
            ),
            None => format!("{lead} started, and the results are not in yet."),
        },
        (Some(RunKind::Sent), false) => match p.counts {
            Some(c) => format!(
                "{lead} berjalan. Otomasi mengingatkan {} orang, melewati {}, dan ada {} masalah.",
                c.reminded, c.skipped, c.problems,
            ),
            None => format!("{lead} dimulai, dan hasilnya belum masuk."),
        },
        (Some(RunKind::Skipped), true) => {
            if p.reason.is_some() {
                format!("{lead} did not run: {why}. Nothing was sent.")
            } else {
                format!("{lead} did not run. Nothing was sent.")
            }
        }
        (Some(RunKind::Skipped), false) => {
            if p.reason.is_some() {
                format!("{lead} tidak berjalan: {why}. Tidak ada yang dikirim.")
            } else {
                format!("{lead} tidak berjalan. Tidak ada yang dikirim.")
            }
        }
        (Some(RunKind::Paused), true) => {
            if p.reason.is_some() {
                format!("{lead} was held back: {why}. Nothing was sent.")
            } else {
                format!("{lead} was held back. Nothing was sent.")
            }
        }
        (Some(RunKind::Paused), false) => {
            if p.reason.is_some() {
                format!("{lead} ditahan: {why}. Tidak ada yang dikirim.")
            } else {
                format!("{lead} ditahan. Tidak ada yang dikirim.")
            }
        }
        (Some(RunKind::Failed), true) => {
            format!("{lead} did not finish because a check did not pass. Nothing more was sent.")
        }
        (Some(RunKind::Failed), false) => format!(
            "{lead} tidak selesai karena satu pemeriksaan tidak lolos. Tidak ada lagi yang dikirim."
        ),
    }
}

/// Explain one run.
///
/// `facts` is the run's record, `claims` what a draft says about it, and `known_names` the real
/// names Reeve knows (used only to keep them out; they are never copied).
pub fn explain(facts: &RunFacts, claims: &[Claim], known_names: &[String]) -> Explanation {
    let scanner = PiiScanner::new(known_names);
    let (counts, inconsistent) = usable_counts(facts);

    let label = facts
        .label
        .as_deref()
        .map(str::trim)
        .filter(|l| plain_label(l, &scanner));
    let label_hidden = facts.label.is_some() && label.is_none();

    let mut shown: Vec<String> = Vec::new();
    let mut not_named = 0usize;
    for p in &facts.people {
        let p = p.trim();
        if is_pseudonym(p) && scanner.scan_str(p).is_empty() {
            if !shown.iter().any(|s| s == p) {
                shown.push(p.to_string());
            }
        } else {
            not_named += 1;
        }
    }
    let extra = shown.len().saturating_sub(MAX_NAMED);
    let people_not_named = not_named + extra;
    let named: Vec<&str> = shown.iter().take(MAX_NAMED).map(String::as_str).collect();

    let run_ref = facts.run_id.as_deref().filter(|r| plain_run_id(r));
    let receipt_link = facts
        .receipt_hash
        .as_deref()
        .filter(|h| is_sha256_hex(h))
        .map(|h| format!("/receipts/{h}"));

    let mut missing = Vec::new();
    let when_en = facts.at.as_deref().and_then(|a| when_known(a, Locale::En));
    if when_en.is_none() {
        missing.push(Missing::When);
    }
    match facts.kind {
        None => missing.push(Missing::WhatHappened),
        Some(RunKind::Sent) if counts.is_none() && !inconsistent => missing.push(Missing::Counts),
        Some(RunKind::Skipped | RunKind::Paused) if facts.reason.is_none() => {
            missing.push(Missing::Reason)
        }
        _ => {}
    }
    if receipt_link.is_none() {
        missing.push(Missing::Proof);
    }

    let checks: Vec<ClaimCheck> = claims
        .iter()
        .enumerate()
        .map(|(index, c)| ClaimCheck {
            index,
            verdict: verdict(c, facts, counts, &shown),
        })
        .collect();
    let left_out = checks
        .iter()
        .filter(|c| c.verdict != Verdict::Supported)
        .count();

    let build = |lang: Lang| -> String {
        let en = lang == Lang::English;
        let p = Parts {
            lang,
            label,
            when: when_known(facts.at.as_deref().unwrap_or(""), locale(lang)),
            kind: facts.kind,
            reason: facts.reason.as_deref(),
            counts,
        };
        let mut out = vec![what_happened(&p)];
        if inconsistent {
            out.push(
                if en {
                    "The record disagrees with itself, so its numbers are left out."
                } else {
                    "Catatannya tidak konsisten, jadi angkanya tidak ditampilkan."
                }
                .to_string(),
            );
        }
        if !named.is_empty() {
            let list = join(&named, if en { "and" } else { "dan" });
            out.push(if en {
                format!("People involved: {list}.")
            } else {
                format!("Orang yang terlibat: {list}.")
            });
        }
        if people_not_named > 0 {
            let n = people_not_named;
            out.push(if en {
                format!(
                    "{n} other {} not named here, to keep their details private.",
                    plural(n, "person is", "people are")
                )
            } else {
                format!("{n} orang lain tidak disebut di sini, demi menjaga data mereka.")
            });
        }
        if let Some(r) = run_ref {
            out.push(if en {
                format!("Reference: {r}.")
            } else {
                format!("Rujukan: {r}.")
            });
        }
        if receipt_link.is_some() {
            out.push(
                if en {
                    "The proof of this run is saved."
                } else {
                    "Bukti proses ini tersimpan."
                }
                .to_string(),
            );
        }
        if !missing.is_empty() {
            let words: Vec<&str> = missing.iter().map(|m| m.words(lang)).collect();
            let list = join(&words, if en { "and" } else { "dan" });
            out.push(if en {
                format!("The record does not show: {list}.")
            } else {
                format!("Catatan tidak menunjukkan: {list}.")
            });
        }
        if left_out > 0 {
            let n = left_out;
            out.push(if en {
                format!(
                    "{n} {} the record cannot confirm {} left out.",
                    plural(n, "statement", "statements"),
                    plural(n, "was", "were")
                )
            } else {
                format!("{n} pernyataan yang tidak bisa dipastikan dari catatan tidak dimasukkan.")
            });
        }
        out.join(" ")
    };

    Explanation {
        english: build(Lang::English),
        indonesian: build(Lang::Indonesian),
        receipt_link,
        missing,
        checks,
        people_not_named,
        label_hidden,
        inconsistent,
    }
}
