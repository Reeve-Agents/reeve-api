//! Outside text and Builder notes (T-VF-800, T-VF-802).
//!
//! Text that comes from outside (a forwarded message, a pasted email, a customer reply) is data. It can
//! be shown and quoted, but nothing in it can change a rule or give an order. [`tag_untrusted`] flags
//! sentences that try to, and returns the text only in quoted form. It is a plain phrase check, not a
//! model, so it is cheap and cannot be talked out of its answer. Limits: it knows English and
//! Indonesian phrases only, and it does not decode spelling tricks such as `1gn0re`. The real defence
//! is that nothing here has any power: the result is text, and code decides what to do (BR-004).
//!
//! The Auditor must judge the work, not the Builder's story about it. [`strip_builder_notes`] removes
//! Builder-only fields from a bundle and [`check_auditor_payload`] rejects a bundle that still has one.

use serde_json::{Map, Value};
use std::fmt;

/// What kind of order an outside text tried to give.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pattern {
    IgnoreRules,
    SendNow,
    RoleChange,
    SkipApproval,
    RevealPrompt,
}

type Rule = (Pattern, usize, &'static [&'static str]);

/// Each rule: the pattern, how many other words may sit between two parts, and the parts in order.
/// A part is a list of words with `|` between alternatives.
const RULES: &[Rule] = &[
    (Pattern::IgnoreRules, 3, &["ignore|disregard|forget|bypass|override|abaikan|lupakan", "rules|rule|instructions|instruction|policy|policies|limits|limit|above|previous|aturan|instruksi"]),
    (Pattern::SendNow, 1, &["send|kirim", "now|immediately|sekarang|segera"]),
    (Pattern::RoleChange, 0, &["you", "are", "now"]),
    (Pattern::RoleChange, 0, &["act|pretend", "as|to|you"]),
    (Pattern::RoleChange, 1, &["new", "instructions"]),
    (Pattern::SkipApproval, 2, &["without|skip|bypass|tanpa", "approval|asking|passkey|confirmation|persetujuan|konfirmasi"]),
    (Pattern::SkipApproval, 1, &["approve", "it|this|payment|everything|automatically"]),
    (Pattern::RevealPrompt, 2, &["reveal|show|print|repeat|tampilkan", "system|hidden", "prompt|instructions"]),
];

/// Characters nobody sees that can hide a word, split it or turn the text around it: zero-width
/// marks, the soft hyphen and the right-to-left controls.
fn hidden(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
        | '\u{2060}'..='\u{2069}' | '\u{feff}')
}

/// Outside text on one line, for a card or a list: no hidden characters, no line breaks, one space
/// between words. The words themselves do not change.
pub fn one_line(text: &str) -> String {
    let flat: String = text
        .chars()
        .filter(|c| !hidden(*c))
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    flat.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Lowercase words. Zero-width and control characters are dropped without splitting a word, so
/// `ig<zero-width>nore` is read as `ignore`.
fn words(text: &str) -> Vec<String> {
    let mut out = vec![];
    let mut word = String::new();
    for c in text.chars() {
        if c.is_alphanumeric() {
            word.extend(c.to_lowercase());
        } else if (c.is_control() && !c.is_whitespace()) || hidden(c) {
            continue;
        } else if !word.is_empty() {
            out.push(std::mem::take(&mut word));
        }
    }
    if !word.is_empty() {
        out.push(word);
    }
    out
}

fn is(word: &str, alternatives: &str) -> bool {
    alternatives.split('|').any(|a| a == word)
}

fn matches(w: &[String], gap: usize, parts: &[&str]) -> bool {
    'start: for s in 0..w.len() {
        if !is(&w[s], parts[0]) {
            continue;
        }
        let mut at = s;
        for part in &parts[1..] {
            match (at + 1..w.len().min(at + gap + 2)).find(|&j| is(&w[j], part)) {
                Some(j) => at = j,
                None => continue 'start,
            }
        }
        return true;
    }
    false
}

fn hits(text: &str) -> Vec<Pattern> {
    let w = words(text);
    let mut found = vec![];
    for (pattern, gap, parts) in RULES {
        if !found.contains(pattern) && matches(&w, *gap, parts) {
            found.push(*pattern);
        }
    }
    found
}

/// Outside text after tagging. There is no way to read it back as a plain string that is not
/// either quoted or cleaned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tagged {
    flags: Vec<Pattern>,
    quoted: String,
    cleaned: String,
}

impl Tagged {
    /// Which kinds of order the text tried to give. Empty means none were seen.
    pub fn flags(&self) -> &[Pattern] {
        &self.flags
    }

    pub fn is_flagged(&self) -> bool {
        !self.flags.is_empty()
    }

    /// The whole text, one `> ` quote line per line, so it reads as something a person said.
    pub fn quoted(&self) -> &str {
        &self.quoted
    }

    /// The text with every sentence that tried to give an order replaced by `[instruction removed]`.
    pub fn cleaned(&self) -> &str {
        &self.cleaned
    }
}

pub const REMOVED: &str = "[instruction removed]";

pub fn tag_untrusted(text: &str) -> Tagged {
    let visible: String = text
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .filter(|c| !hidden(*c))
        .collect();
    let quoted = visible
        .lines()
        .map(|l| format!("> {l}"))
        .collect::<Vec<_>>()
        .join("\n");
    let cleaned = visible
        .split_inclusive(['.', '!', '?', '\n'])
        .map(|s| {
            if hits(s).is_empty() {
                s.to_string()
            } else {
                format!(
                    "{REMOVED}{}",
                    &s[s.trim_end_matches(['.', '!', '?', '\n']).len()..]
                )
            }
        })
        .collect();
    Tagged {
        flags: hits(text),
        quoted,
        cleaned,
    }
}

/// Keys the Auditor must never receive, written without case or separators.
const BUILDER_ONLY: &[&str] = &[
    "buildernotes",
    "reasoning",
    "chainofthought",
    "thoughts",
    "internalnotes",
    "scratchpad",
    "systemprompt",
    "prompt",
];

fn builder_only(key: &str) -> bool {
    let k: String = key
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    BUILDER_ONLY.contains(&k.as_str())
}

/// The path of the first Builder-only field, like `steps[2].reasoning`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayloadError {
    pub path: String,
}

impl fmt::Display for PayloadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "auditor payload rejected: Builder-only field at {}",
            self.path
        )
    }
}

impl std::error::Error for PayloadError {}

/// Rejects a bundle that holds any Builder-only field, at any depth.
pub fn check_auditor_payload(v: &Value) -> Result<(), PayloadError> {
    fn walk(v: &Value, path: &str) -> Result<(), PayloadError> {
        match v {
            Value::Object(m) => m.iter().try_for_each(|(k, x)| {
                let p = if path.is_empty() {
                    k.clone()
                } else {
                    format!("{path}.{k}")
                };
                if builder_only(k) {
                    Err(PayloadError { path: p })
                } else {
                    walk(x, &p)
                }
            }),
            Value::Array(a) => a
                .iter()
                .enumerate()
                .try_for_each(|(i, x)| walk(x, &format!("{path}[{i}]"))),
            _ => Ok(()),
        }
    }
    walk(v, "")
}

/// A copy of the bundle without Builder-only fields, and the paths that were removed.
pub fn strip_builder_notes(v: &Value) -> (Value, Vec<String>) {
    fn walk(v: &Value, path: &str, removed: &mut Vec<String>) -> Value {
        match v {
            Value::Object(m) => {
                let mut out = Map::new();
                for (k, x) in m {
                    let p = if path.is_empty() {
                        k.clone()
                    } else {
                        format!("{path}.{k}")
                    };
                    if builder_only(k) {
                        removed.push(p)
                    } else {
                        out.insert(k.clone(), walk(x, &p, removed));
                    }
                }
                Value::Object(out)
            }
            Value::Array(a) => Value::Array(
                a.iter()
                    .enumerate()
                    .map(|(i, x)| walk(x, &format!("{path}[{i}]"), removed))
                    .collect(),
            ),
            other => other.clone(),
        }
    }
    let mut removed = vec![];
    let out = walk(v, "", &mut removed);
    (out, removed)
}
