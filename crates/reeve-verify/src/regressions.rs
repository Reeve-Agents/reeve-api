//! T-VF-820: a message the checks once blocked becomes a permanent test for its recipe.
//!
//! When the Gate blocks a draft, the draft and the reasons it was refused are saved here, one case
//! per exact text. Every time the recipe is re-audited or rebuilt, [`RegressionSuite::replay`] runs
//! each saved draft through the current checks again. A case that no longer gets the same refusal is
//! a regression, and [`RegressionSuite::require_all_caught`] stops the rebuild until it is fixed.
//! The recipe can change in any way (new prices, looser rules, a different pack check); the saved
//! case does not change.
//!
//! Privacy: a blocked draft can hold a personal number (rule R24). Digits in such a number are
//! replaced by zeros before the case is stored, and the case is kept only if it is still refused for
//! the same reasons. A case that cannot be saved safely is refused, never stored as it was.
//!
//! The same suite fits a rent reminder, an invoice, a bill, a subscription notice or a post.

use crate::gate::{draft_hash, Gate};
use crate::validator::validate;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::sync::OnceLock;

/// The most cases one recipe keeps. A suite that grows without limit would make every rebuild slow.
pub const MAX_CASES: usize = 200;

/// One blocked message and why it was refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockedCase {
    /// Hex SHA-256 of the saved text (after any digit masking).
    pub id: String,
    /// The draft text that was blocked.
    pub draft: String,
    /// The rule ids and pack check codes that refused it. A replay must refuse it for all of them.
    pub expected: Vec<String>,
}

/// The saved blocked cases of one recipe.
///
/// A suite read back from storage is checked case by case ([`RegressionSuite::from_json`] and any
/// other `serde` route, such as a suite held inside another stored record): a damaged or edited
/// suite is refused instead of being read as a suite that catches everything.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "StoredSuite")]
pub struct RegressionSuite {
    pub recipe_id: String,
    cases: Vec<BlockedCase>,
}

/// A suite as stored, before its cases are checked.
#[derive(Deserialize)]
struct StoredSuite {
    recipe_id: String,
    cases: Vec<BlockedCase>,
}

impl TryFrom<StoredSuite> for RegressionSuite {
    type Error = String;

    /// Every case must keep the promise `save_blocked` made: at least one reason to replay, an id
    /// that is the hash of its own text, no second case with the same id, and no more cases than
    /// [`MAX_CASES`]. A case with no reason would be "caught" by anything.
    fn try_from(stored: StoredSuite) -> Result<Self, String> {
        if stored.cases.len() > MAX_CASES {
            return Err(format!("more than {MAX_CASES} saved cases"));
        }
        let mut seen = std::collections::BTreeSet::new();
        for case in &stored.cases {
            if case.expected.is_empty() {
                return Err("a saved case has no refusal reason".to_string());
            }
            if case.id != draft_hash(&case.draft) {
                return Err("a saved case does not match its own text".to_string());
            }
            if !seen.insert(case.id.as_str()) {
                return Err("the same case is saved twice".to_string());
            }
        }
        Ok(RegressionSuite {
            recipe_id: stored.recipe_id,
            cases: stored.cases,
        })
    }
}

/// What happened when a case was offered to the suite.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Saved {
    New,
    /// The same text was already saved. Its reasons were merged in.
    Known,
}

/// Why a case was not saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveError {
    /// The draft was not blocked, so there is no refusal to protect.
    NothingBlocked,
    /// The draft holds personal numbers and cannot be kept without them.
    PersonalData,
    /// The suite is full.
    Full,
}

impl SaveError {
    pub fn owner_message(&self) -> &'static str {
        match self {
            SaveError::NothingBlocked => "Reeve only keeps messages that were blocked.",
            SaveError::PersonalData => {
                "Reeve did not keep this blocked message because it shows personal numbers."
            }
            SaveError::Full => {
                "Reeve already keeps the most blocked messages it can for this recipe."
            }
        }
    }
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.owner_message())
    }
}

impl std::error::Error for SaveError {}

/// A saved case that the current checks no longer refuse in the same way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Regression {
    pub id: String,
    /// The reasons that no longer apply.
    pub missing: Vec<String>,
}

/// The result of running every saved case once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replay {
    pub ran: usize,
    pub still_caught: usize,
    pub regressions: Vec<Regression>,
}

/// The rebuild or re-audit stopped because a blocked message is no longer blocked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegressionFound {
    pub count: usize,
}

impl RegressionFound {
    pub fn owner_message(&self) -> String {
        match self.count {
            1 => "This change would let through a message that was blocked before. Reeve stopped it."
                .to_string(),
            n => format!(
                "This change would let through {n} messages that were blocked before. Reeve stopped it."
            ),
        }
    }
}

impl fmt::Display for RegressionFound {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.owner_message())
    }
}

impl std::error::Error for RegressionFound {}

fn number_runs() -> &'static Regex {
    static P: OnceLock<Regex> = OnceLock::new();
    P.get_or_init(|| Regex::new(r"\+?\d[\d -]{6,}\d").expect("fixed number pattern"))
}

/// Replace every digit in a long number (7 or more characters) with a zero.
fn mask_numbers(text: &str) -> String {
    number_runs()
        .replace_all(text, |m: &regex::Captures| {
            m[0].chars()
                .map(|c| if c.is_ascii_digit() { '0' } else { c })
                .collect::<String>()
        })
        .into_owned()
}

/// The rule ids and pack codes that refuse a draft under this recipe, sorted without repeats.
fn refusals(gate: &Gate<'_>, text: &str) -> Vec<String> {
    let mut codes: Vec<String> = validate(text, gate.facts, gate.rules)
        .iter()
        .map(|h| h.rule.to_string())
        .collect();
    for check in &gate.extra {
        codes.extend(check(text));
    }
    codes.sort();
    codes.dedup();
    codes
}

impl RegressionSuite {
    pub fn new(recipe_id: &str) -> RegressionSuite {
        RegressionSuite {
            recipe_id: recipe_id.to_string(),
            cases: Vec::new(),
        }
    }

    pub fn cases(&self) -> &[BlockedCase] {
        &self.cases
    }

    /// Save a blocked draft with the reasons the Gate gave (`GateError::Failed(codes)`).
    ///
    /// The draft is checked again under `gate` first: a draft that this recipe does not block cannot
    /// be saved as blocked. With personal numbers in it, the numbers are masked and the case is kept
    /// only if the masked text is still refused for every reason.
    pub fn save_blocked(
        &mut self,
        gate: &Gate<'_>,
        draft: &str,
        codes: &[String],
    ) -> Result<Saved, SaveError> {
        let mut wanted: Vec<String> = codes.to_vec();
        wanted.sort();
        wanted.dedup();
        if wanted.is_empty() || refusals(gate, draft).is_empty() {
            return Err(SaveError::NothingBlocked);
        }
        let text = if wanted.iter().any(|c| c == "R24") {
            mask_numbers(draft)
        } else {
            draft.to_string()
        };
        let now = refusals(gate, &text);
        if wanted.iter().any(|c| !now.contains(c)) {
            return Err(SaveError::PersonalData);
        }
        let id = draft_hash(&text);
        if let Some(known) = self.cases.iter_mut().find(|c| c.id == id) {
            for code in wanted {
                if !known.expected.contains(&code) {
                    known.expected.push(code);
                }
            }
            known.expected.sort();
            return Ok(Saved::Known);
        }
        if self.cases.len() >= MAX_CASES {
            return Err(SaveError::Full);
        }
        self.cases.push(BlockedCase {
            id,
            draft: text,
            expected: wanted,
        });
        Ok(Saved::New)
    }

    /// Run every saved draft through the current checks. Nothing is written or sent.
    pub fn replay(&self, gate: &Gate<'_>) -> Replay {
        let mut regressions = Vec::new();
        for case in &self.cases {
            let now = refusals(gate, &case.draft);
            let missing: Vec<String> = case
                .expected
                .iter()
                .filter(|c| !now.contains(c))
                .cloned()
                .collect();
            if !missing.is_empty() {
                regressions.push(Regression {
                    id: case.id.clone(),
                    missing,
                });
            }
        }
        Replay {
            ran: self.cases.len(),
            still_caught: self.cases.len() - regressions.len(),
            regressions,
        }
    }

    /// The step a rebuild or re-audit calls: pass only if every saved case is still refused.
    pub fn require_all_caught(&self, gate: &Gate<'_>) -> Result<Replay, RegressionFound> {
        let replay = self.replay(gate);
        if replay.regressions.is_empty() {
            Ok(replay)
        } else {
            Err(RegressionFound {
                count: replay.regressions.len(),
            })
        }
    }

    /// The suite as JSON, to be stored with the recipe.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("a suite is plain data")
    }

    /// Read a stored suite. A text that is not a suite, or whose cases do not check out (see
    /// [`RegressionSuite`]), gives `None`.
    pub fn from_json(text: &str) -> Option<RegressionSuite> {
        serde_json::from_str(text).ok()
    }
}
