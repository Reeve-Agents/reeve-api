//! T-VF-813: the proof badge on the approval card.
//!
//! The card says "Checked by a separate Reeve checker" and shows how many of the planted test
//! mistakes the checker caught. The count is never typed in. It is read from the audit receipt in
//! the hash-chained ledger, for the exact version the owner is about to approve.
//!
//! A new receipt stores the raw count next to the score: how many mistakes were planted and how
//! many were caught. The badge reads that count directly, so it is exact for any number of planted
//! mistakes, and the `planted` number the caller passes is ignored.
//!
//! An older receipt stores only the pass or fail verdict and a score from 0 to 100 (the share
//! caught). For those, the caller passes how many mistakes were planted and the count is worked
//! back from the score. That is exact only when the answer is unique, which holds for up to 100
//! planted mistakes. For more, or when no whole number fits the score, the badge refuses to show a
//! count.
//!
//! The badge is shown only when the ledger chain verifies, a receipt for this version exists, and
//! the verdict agrees with the count. Otherwise the owner gets a plain sentence and approval stays
//! off.
//!
//! This is a framework-free view model. On-screen rendering waits for the UI framework decision
//! (ADR-0006, D-07). The same badge fits a rent reminder, an invoice, a bill, a subscription
//! notice or a post.

use reeve_receipts::{verify, Entry};
use reeve_verify::{audit_counts_of, audit_of, Lang};

/// The badge title in English.
pub const LABEL_EN: &str = "Checked by a separate Reeve checker";
/// The badge title in Indonesian.
pub const LABEL_ID: &str = "Diperiksa oleh pemeriksa Reeve yang terpisah";

/// Words that must not show on an owner card.
const INTERNAL: [&str; 7] = [
    "audit", "builder", "hash", "ledger", "receipt", "sandbox", "agent",
];

/// Why no badge can be shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BadgeBlock {
    /// No check result is saved for this version.
    NoCheck,
    /// The saved history does not verify, so nothing in it can be trusted.
    BrokenHistory,
    /// The saved result carries no score, so no count can be read.
    NoScore,
    /// No planted mistakes, so there is nothing to count.
    NothingPlanted,
    /// No single whole count fits the saved score and the planted number.
    CountNotExact,
    /// The saved verdict says pass but not every planted mistake was caught.
    Disagrees,
    /// The shown badge no longer matches the saved result.
    Stale,
}

impl BadgeBlock {
    /// The words for the owner. No technical terms.
    pub fn owner_message(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (BadgeBlock::NoCheck, Lang::English) => {
                "Not checked yet by a separate checker. You cannot approve this yet."
            }
            (BadgeBlock::NoCheck, Lang::Indonesian) => {
                "Belum diperiksa oleh pemeriksa terpisah. Anda belum bisa menyetujui ini."
            }
            (BadgeBlock::BrokenHistory, Lang::English) => {
                "The saved check history does not add up, so Reeve cannot show the result. You cannot approve this yet."
            }
            (BadgeBlock::BrokenHistory, Lang::Indonesian) => {
                "Riwayat pemeriksaan yang tersimpan tidak cocok, jadi Reeve tidak bisa menampilkan hasilnya. Anda belum bisa menyetujui ini."
            }
            (BadgeBlock::NoScore, Lang::English) => {
                "The check result has no count, so Reeve cannot show it. You cannot approve this yet."
            }
            (BadgeBlock::NoScore, Lang::Indonesian) => {
                "Hasil pemeriksaan tidak memuat jumlah, jadi Reeve tidak bisa menampilkannya. Anda belum bisa menyetujui ini."
            }
            (BadgeBlock::NothingPlanted, Lang::English) => {
                "The checker added no test mistakes, so there is nothing to show. You cannot approve this yet."
            }
            (BadgeBlock::NothingPlanted, Lang::Indonesian) => {
                "Pemeriksa tidak menambahkan kesalahan uji, jadi tidak ada yang bisa ditampilkan. Anda belum bisa menyetujui ini."
            }
            (BadgeBlock::CountNotExact, Lang::English) => {
                "Reeve cannot show an exact count for this check. You cannot approve this yet."
            }
            (BadgeBlock::CountNotExact, Lang::Indonesian) => {
                "Reeve tidak bisa menampilkan jumlah yang pasti untuk pemeriksaan ini. Anda belum bisa menyetujui ini."
            }
            (BadgeBlock::Disagrees, Lang::English) => {
                "The check result does not match its own count. You cannot approve this yet."
            }
            (BadgeBlock::Disagrees, Lang::Indonesian) => {
                "Hasil pemeriksaan tidak cocok dengan jumlahnya sendiri. Anda belum bisa menyetujui ini."
            }
            (BadgeBlock::Stale, Lang::English) => {
                "This check result is out of date. Reeve will load the current one."
            }
            (BadgeBlock::Stale, Lang::Indonesian) => {
                "Hasil pemeriksaan ini sudah usang. Reeve akan memuat yang terbaru."
            }
        }
    }
}

/// The badge for one version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProofBadge {
    pub lang: Lang,
    /// The version the check was for.
    pub version_hash: String,
    /// Position of the saved result in the history.
    pub seq: i64,
    pub passed: bool,
    /// Mistakes the checker added on purpose.
    pub planted: u32,
    /// Mistakes the checker caught, read from the saved result.
    pub caught: u32,
    pub label: String,
    pub result_line: String,
}

impl ProofBadge {
    /// What the owner reads, top to bottom.
    pub fn text(&self) -> Vec<String> {
        vec![self.label.clone(), self.result_line.clone()]
    }

    /// True when the check passed. A failed check shows the badge but never allows approval.
    pub fn may_approve(&self) -> bool {
        self.passed && self.caught == self.planted
    }

    /// Show the badge again against the history as it is now. A badge that no longer matches the
    /// saved result is refused, so a stale count is never shown.
    pub fn show(&self, entries: &[Entry]) -> Result<Vec<String>, BadgeBlock> {
        let fresh = badge(entries, &self.version_hash, self.planted, self.lang)?;
        if &fresh != self {
            return Err(BadgeBlock::Stale);
        }
        Ok(self.text())
    }
}

/// Work the caught count back from the score. `Some` only when exactly one whole count fits.
fn caught_from_score(score: i64, planted: u32) -> Option<u32> {
    let p = i64::from(planted);
    let mut hits = (0..=p).filter(|c| c * 100 / p == score);
    let first = hits.next()?;
    if hits.next().is_some() {
        return None;
    }
    u32::try_from(first).ok()
}

/// Build the badge for `version_hash` from the history. `planted` is how many mistakes the checker
/// planted in that run. The newest saved result for the version is the one shown.
pub fn badge(
    entries: &[Entry],
    version_hash: &str,
    planted: u32,
    lang: Lang,
) -> Result<ProofBadge, BadgeBlock> {
    if verify(entries).is_err() {
        return Err(BadgeBlock::BrokenHistory);
    }
    let found = entries
        .iter()
        .filter_map(|e| audit_of(e).map(|(h, passed, score)| (e.seq(), h, passed, score)))
        .rfind(|(_, h, _, _)| *h == version_hash);
    let Some((seq, _, passed, score)) = found else {
        return Err(BadgeBlock::NoCheck);
    };
    let raw = entries
        .iter()
        .find(|e| e.seq() == seq)
        .and_then(audit_counts_of);
    let (planted, caught) = match raw {
        // The receipt carries the raw count: read it, ignore the caller's number.
        Some((p, c)) => {
            // A saved score that does not match the saved count is not trusted.
            if p > 0 && score.is_some_and(|s| s != i64::from(c) * 100 / i64::from(p)) {
                return Err(BadgeBlock::Disagrees);
            }
            (p, c)
        }
        None => {
            let score = score.ok_or(BadgeBlock::NoScore)?;
            if planted == 0 {
                return Err(BadgeBlock::NothingPlanted);
            }
            let caught = caught_from_score(score, planted).ok_or(BadgeBlock::CountNotExact)?;
            (planted, caught)
        }
    };
    if planted == 0 {
        return Err(BadgeBlock::NothingPlanted);
    }
    if passed && caught != planted {
        return Err(BadgeBlock::Disagrees);
    }
    let (label, result_line) = match lang {
        Lang::English => (
            LABEL_EN.to_string(),
            if passed {
                format!(
                    "The checker added {planted} test mistakes on purpose and caught {caught} of {planted}."
                )
            } else {
                format!(
                    "The checker added {planted} test mistakes on purpose and caught {caught} of {planted}. It found problems, so do not approve yet."
                )
            },
        ),
        Lang::Indonesian => (
            LABEL_ID.to_string(),
            if passed {
                format!(
                    "Pemeriksa sengaja menambahkan {planted} kesalahan uji dan menangkap {caught} dari {planted}."
                )
            } else {
                format!(
                    "Pemeriksa sengaja menambahkan {planted} kesalahan uji dan menangkap {caught} dari {planted}. Ditemukan masalah, jadi jangan setujui dulu."
                )
            },
        ),
    };
    Ok(ProofBadge {
        lang,
        version_hash: version_hash.to_string(),
        seq: seq.unwrap_or(-1),
        passed,
        planted,
        caught,
        label,
        result_line,
    })
}

/// Checks on a built badge. Returns what is wrong, empty when fine.
pub fn check_badge(b: &ProofBadge) -> Vec<String> {
    let mut problems = Vec::new();
    for line in b.text() {
        let low = line.to_lowercase();
        for w in INTERNAL {
            if low.contains(w) {
                problems.push(format!("internal word \"{w}\" on the card"));
            }
        }
        if reeve_workflow::copy::contains_jargon(&line).is_some() {
            problems.push("jargon on the card".to_string());
        }
        if reeve_verify::jargon_in(&line).is_some() {
            problems.push("technical text on the card".to_string());
        }
    }
    let wanted = match b.lang {
        Lang::English => LABEL_EN,
        Lang::Indonesian => LABEL_ID,
    };
    if b.label != wanted {
        problems.push("badge title changed".to_string());
    }
    if !b.result_line.contains(&b.caught.to_string())
        || !b.result_line.contains(&b.planted.to_string())
    {
        problems.push("count on the card is not the count read from the history".to_string());
    }
    problems
}
