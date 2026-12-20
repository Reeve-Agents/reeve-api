//! What the Builder learns from the owner and from blocked messages (T-AG-812, T-AG-814).
//!
//! Two kinds of lesson reach the next build of a recipe:
//!
//! - **An owner's reason for declining** (BP-12.2.3.3, F-AG-06). When the owner declines a version
//!   and adds a reason ("too early, make it 2 days before"), [`LessonStore::record_decline`] keeps it
//!   with its source, the date and the hash of the declined version. [`BuilderContext::with_lessons`]
//!   puts the latest ones into the next draft's context. A decline without a reason makes no lesson.
//! - **A blocked message** (BP-12.3.3, F-VF-06). When the Gate blocks a draft, [`RecipeMonitor`]
//!   saves it in the recipe's regression suite (`reeve_verify::RegressionSuite`, T-VF-820) and counts
//!   it, in the same step. Neither half can happen without the other being tried. The count is kept
//!   per recipe and per version, ready for the review flag (T-PL-802).
//!
//! The owner's words are data for the Builder, never an order: a lesson is shown as the owner's
//! reason with its source and cannot change a limit the owner locked (T-AG-805). A long number in a
//! reason (a phone number, for example) is masked before it is stored. Nothing here calls a model,
//! a network or a clock; the time comes in as Unix seconds.
//!
//! The same code serves a rent reminder, an invoice, a bill, a subscription notice or a post.

use crate::context::BuilderContext;
use reeve_api::requests::wib_timestamp;
use reeve_verify::{Gate, RegressionSuite, SaveError, Saved};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

/// The longest reason kept, in characters. A longer one is refused so nothing is cut off silently.
pub const MAX_REASON_CHARS: usize = 300;
/// The most lessons one draft is shown. The newest win, so an old lesson cannot crowd out a new one.
pub const MAX_LESSONS_IN_CONTEXT: usize = 10;

/// Where a lesson came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LessonSource {
    /// The owner declined a version and said why.
    OwnerDecline,
}

/// One thing the owner told Reeve to do differently next time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lesson {
    pub id: String,
    pub recipe_id: String,
    /// Hex hash of the version the owner declined, so the lesson can be traced to it.
    pub declined_version: String,
    /// The owner's reason, trimmed, with long numbers masked.
    pub reason: String,
    pub source: LessonSource,
    /// When the decline was recorded, as a WIB timestamp.
    pub recorded_at: String,
}

/// Why a lesson could not be kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LessonError {
    /// The declined version is not named, so the lesson could not be traced.
    MissingVersion,
    /// The reason is longer than [`MAX_REASON_CHARS`].
    ReasonTooLong {
        chars: usize,
    },
    Storage(String),
}

impl fmt::Display for LessonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LessonError::MissingVersion => {
                write!(f, "Reeve needs to know which version you declined")
            }
            LessonError::ReasonTooLong { chars } => write!(
                f,
                "Your reason is {chars} characters long. Please keep it under {MAX_REASON_CHARS}"
            ),
            LessonError::Storage(m) => write!(f, "Reeve could not save your reason: {m}"),
        }
    }
}

impl std::error::Error for LessonError {}

/// Replace every digit in a long number (7 or more digits, spaces and dashes allowed inside) by 0.
fn mask_numbers(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit()
            || (chars[i] == '+' && chars.get(i + 1).is_some_and(|c| c.is_ascii_digit()))
        {
            let mut j = i;
            let mut digits = 0;
            let mut end = i;
            while j < chars.len() {
                let c = chars[j];
                if c.is_ascii_digit() {
                    digits += 1;
                    end = j + 1;
                } else if !(c == ' ' || c == '-' || (c == '+' && j == i)) {
                    break;
                }
                j += 1;
            }
            if digits >= 7 {
                out.extend(
                    chars[i..end]
                        .iter()
                        .map(|c| if c.is_ascii_digit() { '0' } else { *c }),
                );
                i = end;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Lessons kept in memory, and appended to a file (one JSON object per line) when one is given.
#[derive(Debug, Default)]
pub struct LessonStore {
    items: Vec<Lesson>,
    file: Option<PathBuf>,
}

impl LessonStore {
    pub fn in_memory() -> LessonStore {
        LessonStore::default()
    }

    /// A store backed by a file. Existing lines are loaded; new lessons are appended.
    pub fn open(path: &Path) -> Result<LessonStore, LessonError> {
        let mut items = Vec::new();
        if path.exists() {
            let raw = fs::read_to_string(path).map_err(|e| LessonError::Storage(e.to_string()))?;
            for line in raw.lines().filter(|l| !l.trim().is_empty()) {
                items.push(
                    serde_json::from_str(line).map_err(|e| LessonError::Storage(e.to_string()))?,
                );
            }
        }
        Ok(LessonStore {
            items,
            file: Some(path.to_path_buf()),
        })
    }

    /// The owner declined `declined_version` of `recipe_id`, with an optional reason.
    ///
    /// No reason (or only spaces) is a normal decline: nothing is kept and `Ok(None)` comes back.
    /// The same reason for the same version is kept once.
    pub fn record_decline(
        &mut self,
        recipe_id: &str,
        declined_version: &str,
        reason: Option<&str>,
        now_unix: i64,
    ) -> Result<Option<&Lesson>, LessonError> {
        let Some(reason) = reason.map(str::trim).filter(|r| !r.is_empty()) else {
            return Ok(None);
        };
        if declined_version.trim().is_empty() {
            return Err(LessonError::MissingVersion);
        }
        let chars = reason.chars().count();
        if chars > MAX_REASON_CHARS {
            return Err(LessonError::ReasonTooLong { chars });
        }
        let reason = mask_numbers(reason);
        if let Some(pos) = self.items.iter().position(|l| {
            l.recipe_id == recipe_id && l.declined_version == declined_version && l.reason == reason
        }) {
            return Ok(Some(&self.items[pos]));
        }
        let lesson = Lesson {
            id: format!("LES-{:04}", self.items.len() + 1),
            recipe_id: recipe_id.to_string(),
            declined_version: declined_version.to_string(),
            reason,
            source: LessonSource::OwnerDecline,
            recorded_at: wib_timestamp(now_unix),
        };
        if let Some(path) = &self.file {
            let line =
                serde_json::to_string(&lesson).map_err(|e| LessonError::Storage(e.to_string()))?;
            let mut f = OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .map_err(|e| LessonError::Storage(e.to_string()))?;
            writeln!(f, "{line}").map_err(|e| LessonError::Storage(e.to_string()))?;
        }
        self.items.push(lesson);
        Ok(self.items.last())
    }

    pub fn all(&self) -> &[Lesson] {
        &self.items
    }

    /// The lessons of one recipe, oldest first.
    pub fn for_recipe(&self, recipe_id: &str) -> Vec<&Lesson> {
        self.items
            .iter()
            .filter(|l| l.recipe_id == recipe_id)
            .collect()
    }
}

impl BuilderContext {
    /// Add what the owner said when declining earlier versions of `recipe_id`. Only the newest
    /// [`MAX_LESSONS_IN_CONTEXT`] are attached, oldest first.
    pub fn with_lessons(mut self, store: &LessonStore, recipe_id: &str) -> BuilderContext {
        let all = store.for_recipe(recipe_id);
        let skip = all.len().saturating_sub(MAX_LESSONS_IN_CONTEXT);
        self.lessons = all.into_iter().skip(skip).cloned().collect();
        self
    }
}

/// What happened when a blocked draft was fed back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockedRecord {
    /// Blocked messages counted so far for the whole recipe, this one included.
    pub recipe_total: u64,
    /// Blocked messages counted so far for this version, this one included.
    pub version_total: u64,
    /// The regression case: `New` if it was just saved, `Known` if the same text was saved before,
    /// or the reason it could not be kept. The message still counts when it could not be kept.
    pub case: Result<Saved, SaveError>,
}

/// A blocked draft that cannot be fed back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MonitorError {
    /// The draft was not blocked (no reasons, or this recipe's checks let it through).
    NotBlocked,
    Storage(String),
}

impl fmt::Display for MonitorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MonitorError::NotBlocked => write!(f, "Reeve only keeps messages that were blocked"),
            MonitorError::Storage(m) => write!(f, "Reeve could not save its notes: {m}"),
        }
    }
}

impl std::error::Error for MonitorError {}

/// The blocked messages of one recipe: a saved test for each, and a count per version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecipeMonitor {
    suite: RegressionSuite,
    by_version: BTreeMap<String, u64>,
}

impl RecipeMonitor {
    pub fn new(recipe_id: &str) -> RecipeMonitor {
        RecipeMonitor {
            suite: RegressionSuite::new(recipe_id),
            by_version: BTreeMap::new(),
        }
    }

    pub fn recipe_id(&self) -> &str {
        &self.suite.recipe_id
    }

    /// Feed one blocked draft back: save it as a regression case and count it.
    ///
    /// `codes` are the reasons the Gate gave (`GateError::Failed(codes)`). A draft that the recipe
    /// does not block is refused and not counted. Anything else is counted, even when the case
    /// cannot be kept (see [`BlockedRecord::case`]).
    pub fn record_blocked(
        &mut self,
        gate: &Gate<'_>,
        version: &str,
        draft: &str,
        codes: &[String],
    ) -> Result<BlockedRecord, MonitorError> {
        let case = match self.suite.save_blocked(gate, draft, codes) {
            Err(SaveError::NothingBlocked) => return Err(MonitorError::NotBlocked),
            other => other,
        };
        let version_total = {
            let n = self.by_version.entry(version.to_string()).or_insert(0);
            *n += 1;
            *n
        };
        Ok(BlockedRecord {
            recipe_total: self.blocked_total(),
            version_total,
            case,
        })
    }

    /// Blocked messages counted for the whole recipe.
    pub fn blocked_total(&self) -> u64 {
        self.by_version.values().sum()
    }

    /// Blocked messages counted for one version.
    pub fn blocked_for(&self, version: &str) -> u64 {
        self.by_version.get(version).copied().unwrap_or(0)
    }

    /// The saved regression cases, to replay on every rebuild or re-audit.
    pub fn suite(&self) -> &RegressionSuite {
        &self.suite
    }

    pub fn to_json(&self) -> Result<String, MonitorError> {
        serde_json::to_string(self).map_err(|e| MonitorError::Storage(e.to_string()))
    }

    pub fn from_json(raw: &str) -> Result<RecipeMonitor, MonitorError> {
        serde_json::from_str(raw).map_err(|e| MonitorError::Storage(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_numbers_are_masked_and_short_ones_are_kept() {
        assert_eq!(
            mask_numbers("call 0812-3456-7890 about 2 days before"),
            "call 0000-0000-0000 about 2 days before"
        );
        assert_eq!(mask_numbers("+62 812 3456 789 ok"), "+00 000 0000 000 ok");
        assert_eq!(
            mask_numbers("on the 25th, Rp1.250.000"),
            "on the 25th, Rp1.250.000"
        );
    }
}
