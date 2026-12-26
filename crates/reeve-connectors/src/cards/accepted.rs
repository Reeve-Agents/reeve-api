//! The receipts of accepted cards (T-CN-755, third PR): `cards/accepted.json` holds, for each real
//! card, its id, its version and the hash of the card over the canonical form that the receipts use.
//! A card that changed has to have a new version: a new hash with an old version is refused. The
//! Rust code decides; `scripts/checks/check-cards.mjs` only runs `run` through the example
//! `check_cards` and prints what it says.
//!
//! The recorded answers are not in the hash: the card says which files it has, and the check looks
//! that they are there.

use super::check::{judge_file_with, More, Refusal, Verdict};
use super::Card;
use reeve_receipts::{canonical_json, sha256_hex};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The name of the file with the receipts, beside the cards.
pub const ACCEPTED: &str = "accepted.json";

/// The folder of the invented example cards: they are checked, and they have no receipt.
pub const EXAMPLES: &str = "examples";

/// The hash of a card: SHA-256 of its canonical JSON, the one the receipts use.
pub fn card_hash(card: &Card) -> String {
    let value = serde_json::to_value(card).expect("a card is JSON");
    let text = canonical_json(&value).expect("a card has only whole numbers");
    sha256_hex(text.as_bytes())
}

/// One accepted card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    pub id: String,
    pub version: u32,
    pub hash: String,
}

/// The file `accepted.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Accepted {
    pub cards: Vec<Receipt>,
}

impl Accepted {
    /// Reads the file: ids once each, in order, a version from 1 and a hash of 64 hex digits.
    pub fn read(text: &str) -> Result<Accepted, String> {
        let accepted: Accepted = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let mut last: Option<&str> = None;
        for r in &accepted.cards {
            let hex = r.hash.len() == 64
                && r.hash
                    .bytes()
                    .all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'));
            if r.version == 0 || !hex {
                return Err(format!(
                    "`{}` has a version from 1 and a hash of 64 hex digits",
                    r.id
                ));
            }
            if last.is_some_and(|l| l >= r.id.as_str()) {
                return Err(format!(
                    "`{}` is twice or out of order: ids go in order, once each",
                    r.id
                ));
            }
            last = Some(&r.id);
        }
        Ok(accepted)
    }

    /// The file as it is written: in order, with a line at the end.
    pub fn text(&self) -> String {
        let mut text = serde_json::to_string_pretty(self).expect("receipts are JSON");
        text.push('\n');
        text
    }

    fn of(&self, id: &str) -> Option<&Receipt> {
        self.cards.iter().find(|r| r.id == id)
    }
}

fn refusal(id: &str, why: String) -> Refusal {
    Refusal {
        part: super::PARTS[0],
        why: format!("{id}: {why}"),
    }
}

/// What the receipts say about the cards that are there. Nothing is refused for a card that is as it
/// was accepted. Refused: a card with no receipt, a changed card with the same version, a version
/// that went down, a card with a new version that has no new receipt yet, and a receipt of a card
/// that is not there.
pub fn compare(found: &[Card], accepted: &Accepted) -> Vec<Refusal> {
    let mut out = Vec::new();
    for card in found {
        let hash = card_hash(card);
        match accepted.of(&card.id) {
            None => out.push(refusal(
                &card.id,
                "has no receipt in accepted.json: run `accept` once the card is good".into(),
            )),
            Some(r) if r.version == card.version && r.hash != hash => out.push(refusal(
                &card.id,
                format!(
                    "changed since it was accepted but its version is still {}: the version goes up when anything in the card changes",
                    r.version
                ),
            )),
            Some(r) if card.version < r.version => out.push(refusal(
                &card.id,
                format!("the version went down, from {} to {}", r.version, card.version),
            )),
            Some(r) if card.version > r.version => out.push(refusal(
                &card.id,
                format!(
                    "version {} is accepted, the card is at {}: run `accept` to write its receipt",
                    r.version, card.version
                ),
            )),
            Some(_) => {}
        }
    }
    for r in &accepted.cards {
        if !found.iter().any(|c| c.id == r.id) {
            out.push(refusal(
                &r.id,
                "has a receipt in accepted.json but no card: run `accept` to take it out".into(),
            ));
        }
    }
    out
}

/// The receipts after the cards were accepted: each card with its version and hash. A new hash with
/// an old version, or a version that went down, is refused and nothing is written.
pub fn accept(found: &[Card], accepted: &Accepted) -> Result<Accepted, Vec<Refusal>> {
    let mut refused = Vec::new();
    let mut cards = BTreeMap::new();
    for card in found {
        let hash = card_hash(card);
        if let Some(r) = accepted.of(&card.id) {
            let same_version = r.version == card.version && r.hash != hash;
            if same_version || card.version < r.version {
                refused.extend(compare(std::slice::from_ref(card), accepted));
                continue;
            }
        }
        let receipt = Receipt {
            id: card.id.clone(),
            version: card.version,
            hash,
        };
        cards.insert(card.id.clone(), receipt);
    }
    if refused.is_empty() {
        Ok(Accepted {
            cards: cards.into_values().collect(),
        })
    } else {
        Err(refused)
    }
}

/// The cards of a folder: the files `*.json` of the folder itself, not `accepted.json`, and the
/// ones in `examples/`.
fn files_of(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let list = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut all: Vec<PathBuf> = list
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "json"))
        .filter(|p| p.file_name().is_some_and(|n| n != ACCEPTED))
        .collect();
    all.sort();
    Ok(all)
}

/// What `check` and `accept` print, and whether they are fine with what they saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub lines: Vec<String>,
    pub ok: bool,
}

fn say(report: &mut Report, ok: bool, line: String) {
    report.ok &= ok;
    report
        .lines
        .push(format!("{}  {line}", if ok { "ok  " } else { "FAIL" }));
}

fn judge_all(dir: &Path, today: i64, more: More, report: &mut Report) -> Result<Vec<Card>, String> {
    let mut real = Vec::new();
    let examples = dir.join(EXAMPLES);
    let mut files: Vec<(PathBuf, bool)> = files_of(dir)?.into_iter().map(|p| (p, true)).collect();
    if examples.is_dir() {
        files.extend(files_of(&examples)?.into_iter().map(|p| (p, false)));
    }
    for (path, is_real) in files {
        let name = path
            .strip_prefix(dir)
            .unwrap_or(&path)
            .display()
            .to_string();
        let verdict: Verdict = judge_file_with(&path, today, more);
        for r in &verdict.refusals {
            say(report, false, format!("{name}: {r}"));
        }
        for note in &verdict.notes {
            report.lines.push(format!("info  {name}: {note}"));
        }
        if let (true, Some(card)) = (verdict.accepted(), verdict.card) {
            if is_real {
                real.push(card);
            }
        }
        if verdict.refusals.is_empty() {
            let kind = if is_real { "card" } else { "invented card" };
            say(report, true, format!("{name}: a good {kind}"));
        }
    }
    Ok(real)
}

fn read_accepted(dir: &Path) -> Result<Accepted, String> {
    let path = dir.join(ACCEPTED);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    Accepted::read(&text).map_err(|e| format!("{ACCEPTED}: {e}"))
}

/// `check`: every card of the folder is good, and is as it was accepted. The age of the terms is a
/// line of information here and never a failure: it is judged by Reeve's clock when Reeve runs.
pub fn check(dir: &Path, today: i64) -> Report {
    check_with(dir, today, &|_| Vec::new())
}

/// [`check`] with more rules of a crate that knows more (the form of a file).
pub fn check_with(dir: &Path, today: i64, more: More) -> Report {
    let mut report = Report {
        lines: Vec::new(),
        ok: true,
    };
    let real = match judge_all(dir, today, more, &mut report) {
        Ok(real) => real,
        Err(e) => {
            say(&mut report, false, e);
            return report;
        }
    };
    match read_accepted(dir) {
        Err(e) => say(&mut report, false, e),
        Ok(accepted) => {
            let problems = compare(&real, &accepted);
            for r in &problems {
                say(&mut report, false, r.to_string());
            }
            if problems.is_empty() {
                say(
                    &mut report,
                    true,
                    format!("{ACCEPTED}: {} card(s) as accepted", accepted.cards.len()),
                );
            }
        }
    }
    report
}

/// `accept`: writes `accepted.json` for the cards that are good. Nothing is written when one card is
/// not good, or has a new hash with an old version.
pub fn accept_folder(dir: &Path, today: i64) -> Report {
    accept_folder_with(dir, today, &|_| Vec::new())
}

/// [`accept_folder`] with more rules.
pub fn accept_folder_with(dir: &Path, today: i64, more: More) -> Report {
    let mut report = Report {
        lines: Vec::new(),
        ok: true,
    };
    let real = match judge_all(dir, today, more, &mut report) {
        Ok(real) => real,
        Err(e) => {
            say(&mut report, false, e);
            return report;
        }
    };
    if !report.ok {
        report
            .lines
            .push("nothing was written: a card is not good".into());
        return report;
    }
    let was = match read_accepted(dir) {
        Ok(was) => was,
        // A folder with no file yet starts with none.
        Err(_) if !dir.join(ACCEPTED).exists() => Accepted::default(),
        Err(e) => {
            say(&mut report, false, e);
            return report;
        }
    };
    match accept(&real, &was) {
        Err(refused) => {
            for r in refused {
                say(&mut report, false, r.to_string());
            }
            report.lines.push("nothing was written".into());
        }
        Ok(now) if now == was => {
            say(&mut report, true, format!("{ACCEPTED}: nothing changed"));
        }
        Ok(now) => match std::fs::write(dir.join(ACCEPTED), now.text()) {
            Ok(()) => say(
                &mut report,
                true,
                format!("{ACCEPTED}: written, {} card(s)", now.cards.len()),
            ),
            Err(e) => say(&mut report, false, format!("{ACCEPTED}: {e}")),
        },
    }
    report
}
