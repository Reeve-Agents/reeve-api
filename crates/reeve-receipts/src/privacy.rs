//! Privacy gate for ledger bodies (BR-014, T-VF-850).
//!
//! A receipt may hold aliases like `K03`, hashes and run ids, never a real name, phone number,
//! email, national ID number or card number. [`PiiScanner`] looks at every string in a body or an
//! entry. [`append_checked`] refuses to store a body that has a finding, so a raw name cannot reach
//! the chain (the chain cannot be edited afterwards).
//!
//! Limits, stated plainly:
//! - Names are found only if the scanner was given them. It cannot guess that a word is a name.
//! - Phone, ID and card numbers are found by shape, the same shapes as `packages/meko/src/pseudonym.ts`.
//! - A finding names the field and the kind, never the matched text, so an error cannot leak it.

use crate::body::Body;
use crate::ledger::{Entry, Ledger, LedgerError, Store};
use serde_json::Value;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PiiKind {
    Name,
    Email,
    Phone,
    /// Sixteen digits in a row, the shape of an Indonesian ID number.
    NationalId,
    /// Thirteen to nineteen digits, with single spaces or dashes allowed between them.
    Card,
}

/// Where the scanner found something, never what it found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// JSON path of the string, such as `$.subject` or `$.items[2]`.
    pub path: String,
    pub kind: PiiKind,
}

#[derive(Debug, Clone, Default)]
pub struct PiiScanner {
    /// Known real names, lower case.
    names: Vec<String>,
}

impl PiiScanner {
    /// `names` are the real names Reeve knows (the alias map's left side). They stay in the caller.
    pub fn new<I, T>(names: I) -> PiiScanner
    where
        I: IntoIterator<Item = T>,
        T: AsRef<str>,
    {
        let names = names
            .into_iter()
            .map(|n| one_space(&n.as_ref().to_lowercase()))
            .filter(|n| !n.is_empty())
            .collect();
        PiiScanner { names }
    }

    /// Scan every string value (not the keys) of a JSON value.
    pub fn scan(&self, value: &Value) -> Vec<Finding> {
        let mut out = Vec::new();
        self.walk(value, "$", &mut out);
        out
    }

    /// Scan a body the way it would be stored.
    pub fn scan_body(&self, body: &Body) -> Vec<Finding> {
        match serde_json::to_value(body) {
            Ok(v) => self.scan(&v),
            // A body that cannot become JSON cannot be stored either.
            Err(_) => Vec::new(),
        }
    }

    /// Scan stored entries, such as a whole ledger file. The chain fields are hex hashes and are skipped.
    pub fn scan_entries(&self, entries: &[Entry]) -> Vec<(usize, Finding)> {
        let mut out = Vec::new();
        for (i, e) in entries.iter().enumerate() {
            let v = Value::Object(e.fields().clone());
            out.extend(self.scan(&v).into_iter().map(|f| (i, f)));
        }
        out
    }

    fn walk(&self, value: &Value, path: &str, out: &mut Vec<Finding>) {
        match value {
            Value::String(s) => {
                for kind in self.scan_str(s) {
                    out.push(Finding {
                        path: path.to_string(),
                        kind,
                    });
                }
            }
            Value::Array(items) => {
                for (i, v) in items.iter().enumerate() {
                    self.walk(v, &format!("{path}[{i}]"), out);
                }
            }
            Value::Object(map) => {
                for (k, v) in map {
                    self.walk(v, &format!("{path}.{k}"), out);
                }
            }
            _ => {}
        }
    }

    /// The kinds found in one string, each at most once.
    pub fn scan_str(&self, s: &str) -> Vec<PiiKind> {
        let mut kinds = Vec::new();
        // A SHA-256 hex digest can hold a long run of digits by chance. It is not a number.
        if is_sha256_hex(s) {
            return kinds;
        }
        if self.has_name(s) {
            kinds.push(PiiKind::Name);
        }
        if has_email(s) {
            kinds.push(PiiKind::Email);
        }
        let (phone, id, card) = number_kinds(s);
        if phone {
            kinds.push(PiiKind::Phone);
        }
        if id {
            kinds.push(PiiKind::NationalId);
        }
        if card {
            kinds.push(PiiKind::Card);
        }
        kinds
    }

    fn has_name(&self, s: &str) -> bool {
        let hay: Vec<char> = one_space(&s.to_lowercase()).chars().collect();
        self.names.iter().any(|name| {
            let needle: Vec<char> = name.chars().collect();
            if needle.len() > hay.len() {
                return false;
            }
            (0..=hay.len() - needle.len()).any(|i| {
                hay[i..i + needle.len()] == needle[..]
                    && (i == 0 || !hay[i - 1].is_alphanumeric())
                    && (i + needle.len() == hay.len() || !hay[i + needle.len()].is_alphanumeric())
            })
        })
    }
}

/// The first `n` characters of a hash, for an id in a receipt. By chance they can be digits and
/// nothing else, and look like a phone, identity or card number: [`append_checked`] would refuse that
/// receipt each time. Then the first digit is written as a letter that no hash has (`0` is `g`, `9` is
/// `p`). Every other id stays as it always was.
pub fn short_id(hash: &str, n: usize) -> String {
    let id: String = hash.chars().take(n).collect();
    match id.bytes().next() {
        Some(first) if first.is_ascii_digit() && number_kinds(&id) != (false, false, false) => {
            format!("{}{}", char::from(b'g' + first - b'0'), &id[1..])
        }
        _ => id,
    }
}

/// Words with one plain space between them, so "Ani  Contoh", "Ani\tContoh" and a line break inside
/// a name are the name all the same.
fn one_space(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn has_email(s: &str) -> bool {
    let chars: Vec<char> = s.chars().collect();
    let local = |c: char| c.is_alphanumeric() || "._%+-".contains(c);
    let domain = |c: char| c.is_alphanumeric() || ".-".contains(c);
    chars.iter().enumerate().any(|(at, &c)| {
        if c != '@' {
            return false;
        }
        let has_local = at > 0 && local(chars[at - 1]);
        let rest: String = chars[at + 1..].iter().take_while(|&&c| domain(c)).collect();
        // A dot inside the domain, then at least two letters after the last dot. The full stop of
        // the sentence around it is not part of the address.
        let rest = rest.trim_end_matches(['.', '-']);
        let tld_ok = rest.rsplit_once('.').is_some_and(|(host, tld)| {
            !host.is_empty() && tld.chars().filter(|c| c.is_alphabetic()).count() >= 2
        });
        has_local && tld_ok
    })
}

/// Phone, national ID and card shapes in `s`. A number counts only when no letter or digit touches it.
fn number_kinds(s: &str) -> (bool, bool, bool) {
    let chars: Vec<char> = s.chars().collect();
    let in_run = |c: char| c.is_ascii_digit() || "+-() ".contains(c);
    let (mut phone, mut id, mut card) = (false, false, false);
    let mut i = 0;
    while i < chars.len() {
        if !in_run(chars[i]) {
            i += 1;
            continue;
        }
        let mut start = i;
        while i < chars.len() && in_run(chars[i]) {
            i += 1;
        }
        // Separators at the edges belong to the text around the number, not to the number.
        let mut end = i;
        let edge = |c: char| " -()".contains(c);
        while start < end && edge(chars[start]) {
            start += 1;
        }
        while end > start && edge(chars[end - 1]) {
            end -= 1;
        }
        if start == end {
            continue;
        }
        let run: String = chars[start..end].iter().collect();
        let touches_word =
            |idx: Option<usize>| idx.is_some_and(|j| chars[j].is_alphanumeric() || chars[j] == '_');
        if touches_word(start.checked_sub(1)) || touches_word((end < chars.len()).then_some(end)) {
            continue;
        }
        // Each piece between spaces, and the whole run with its separators removed.
        let mut candidates: Vec<String> = run.split(' ').map(strip_separators).collect();
        candidates.push(strip_separators(&run).replace(' ', ""));
        phone |= candidates.iter().any(|c| is_phone(c));
        let this_id = run.split(' ').any(|p| is_digits(p) && p.len() == 16);
        id |= this_id;
        // Cards: digits with single separators, 13 to 19 of them.
        let digits = run.chars().filter(char::is_ascii_digit).count();
        card |=
            !this_id && (13..=19).contains(&digits) && !run.contains('+') && !run.contains("  ");
    }
    (phone, id, card)
}

fn strip_separators(s: &str) -> String {
    s.chars()
        .filter(|c| *c != '-' && *c != '(' && *c != ')')
        .collect()
}

fn is_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// Indonesian mobile (`+628…`, `628…`, `08…`, 9 to 13 digits after the prefix rules of the TypeScript
/// pattern) or any international number (`+` and 8 to 15 digits).
fn is_phone(c: &str) -> bool {
    let (plus, body) = match c.strip_prefix('+') {
        Some(rest) => (true, rest),
        None => (false, c),
    };
    if !is_digits(body) {
        return false;
    }
    let id_mobile = |after_prefix: &str| {
        after_prefix.starts_with('8') && (8..=12).contains(&after_prefix.len())
    };
    if let Some(rest) = body.strip_prefix("62") {
        if id_mobile(rest) {
            return true;
        }
    }
    if !plus {
        if let Some(rest) = body.strip_prefix('0') {
            return id_mobile(rest);
        }
        return false;
    }
    (8..=15).contains(&body.len())
}

/// A body was refused, or the ledger could not store it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuardError {
    /// The body holds personal data. Nothing was stored. Findings carry fields, not values.
    RawPii(Vec<Finding>),
    Ledger(LedgerError),
}

impl GuardError {
    /// The words for the owner. Technical detail stays in `Display`.
    pub fn owner_message(&self) -> &'static str {
        match self {
            GuardError::RawPii(_) => {
                "Reeve held this back: it contained personal details. Nothing was recorded or sent."
            }
            GuardError::Ledger(e) => e.owner_message(),
        }
    }
}

impl fmt::Display for GuardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GuardError::RawPii(findings) => {
                write!(f, "raw personal data in the receipt:")?;
                for x in findings {
                    write!(f, " {} ({:?})", x.path, x.kind)?;
                }
                Ok(())
            }
            GuardError::Ledger(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for GuardError {}

/// Scan, then append. A body with a finding is never stored.
pub fn append_checked<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    body: &Body,
) -> Result<Entry, GuardError> {
    let findings = scanner.scan_body(body);
    if !findings.is_empty() {
        return Err(GuardError::RawPii(findings));
    }
    ledger.append(body).map_err(GuardError::Ledger)
}

/// Write-ahead with the privacy gate: scan, store the receipt, then run `send`.
/// A body with a finding means `send` is never called.
pub fn write_ahead_checked<S: Store, R>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    body: &Body,
    send: impl FnOnce(&Entry) -> R,
) -> Result<R, GuardError> {
    let entry = append_checked(ledger, scanner, body)?;
    Ok(send(&entry))
}
