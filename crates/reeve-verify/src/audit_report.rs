//! T-VF-809: no audit ends silently.
//!
//! When an audit finishes, the owner gets one verdict in plain words and the ledger gets one
//! hash-chained receipt ([`crate::append_audit`]). [`complete`] does both in one step and returns both
//! in one [`Completed`], so a caller cannot show a verdict and forget the receipt, or the other way
//! round.
//!
//! The receipt is written first. If the ledger refuses it, the result is **not** a pass: a pass that
//! cannot be proven later must not let anything go live. The owner still gets a verdict, with one
//! extra line saying the result was not saved. A fail whose receipt cannot be saved says the same.
//!
//! The same step fits a rent reminder, an invoice, a bill, a subscription notice or a post.

use crate::ledger_bridge::{append_audit, AuditResult};
use crate::verdict_copy::{owner_lines, AuditSummary, Lang};
use reeve_receipts::{Entry, Ledger, PiiScanner, Store};

/// Which audit this is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunInfo<'a> {
    /// ISO time of the audit.
    pub at: &'a str,
    pub run_id: &'a str,
    /// Hex SHA-256 of the version that was audited.
    pub version_hash: &'a str,
}

/// The result of one finished audit: the words and the receipt together.
#[derive(Debug, Clone)]
pub struct Completed {
    passed: bool,
    lines: Vec<String>,
    receipt: Option<Entry>,
}

impl Completed {
    /// True only when the audit passed and its receipt is in the ledger.
    pub fn passed(&self) -> bool {
        self.passed
    }

    /// What the owner reads. Never empty.
    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    /// The hash-chained receipt, or `None` when the ledger refused it.
    pub fn receipt(&self) -> Option<&Entry> {
        self.receipt.as_ref()
    }

    /// True when the receipt was saved.
    pub fn saved(&self) -> bool {
        self.receipt.is_some()
    }
}

/// The score for the receipt: the share of planted mistakes caught, from 0 to 100.
fn percent(summary: &AuditSummary) -> u8 {
    if summary.planted == 0 {
        return 0;
    }
    let caught = summary.caught.min(summary.planted);
    (u64::from(caught) * 100 / u64::from(summary.planted)) as u8
}

/// Finish one audit: save the receipt, then word the verdict. See the module doc.
pub fn complete<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    run: &RunInfo<'_>,
    summary: &AuditSummary,
    lang: Lang,
) -> Completed {
    let audited = AuditResult {
        at: run.at,
        run_id: run.run_id,
        version_hash: run.version_hash,
        passed: summary.passed(),
        score: percent(summary),
        counts: Some((summary.planted, summary.caught.min(summary.planted))),
        suite_version: None,
    };
    let receipt = append_audit(ledger, scanner, &audited).ok();
    let mut lines = owner_lines(summary, lang);
    if receipt.is_none() {
        lines.push(
            match lang {
                Lang::English => "Reeve could not save this result, so it does not count yet.",
                Lang::Indonesian => {
                    "Reeve tidak bisa menyimpan hasil ini, jadi belum dianggap lolos."
                }
            }
            .to_string(),
        );
    }
    Completed {
        passed: summary.passed() && receipt.is_some(),
        lines,
        receipt,
    }
}
