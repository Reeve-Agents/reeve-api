//! Tenant pseudonyms and the egress canary (T-VF-817, BR-014).
//!
//! Real names, phone numbers and room or unit labels become stable aliases before any text goes to a
//! model. The real value comes back only in a message to the person it belongs to. A canary scan
//! checks text on the way out and blocks it when any known real value is still in it. Findings give the
//! kind and position only, never the matched text, so a log of findings cannot leak what it caught.
//! Limits: it only knows the values it was told about (it is not a PII detector, see the receipts
//! privacy scanner for shape checks), and name matching is case-insensitive for ASCII letters only.

use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Name,
    Phone,
    Room,
}

/// One real value found in text that must not contain it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leak {
    pub kind: Kind,
    pub start: usize,
    pub end: usize,
}

struct Entry {
    kind: Kind,
    real: String,
    key: String,
    alias: String,
}

pub struct Pseudonymizer {
    label: String,
    entries: Vec<Entry>,
}

/// A, B, ... Z, AA, AB, ...
fn letters(mut n: usize) -> String {
    let mut s = vec![];
    loop {
        s.push((b'A' + (n % 26) as u8) as char);
        if n < 26 {
            break;
        }
        n = n / 26 - 1;
    }
    s.iter().rev().collect()
}

fn digits(s: &str) -> String {
    let d: String = s.chars().filter(char::is_ascii_digit).collect();
    match d.strip_prefix("62") {
        Some(rest) => format!("0{rest}"),
        None => d,
    }
}

fn is_word(c: Option<char>) -> bool {
    c.is_some_and(|c| c.is_alphanumeric())
}

/// Case-insensitive (ASCII) matches of `needle` that are not inside a longer word.
fn find_words(text: &str, needle: &str) -> Vec<Range<usize>> {
    let (hay, needle) = (text.to_ascii_lowercase(), needle.to_ascii_lowercase());
    let mut out = vec![];
    let mut from = 0;
    while !needle.is_empty() {
        let Some(i) = hay[from..].find(&needle).map(|i| i + from) else {
            break;
        };
        let end = i + needle.len();
        if !is_word(text[..i].chars().next_back()) && !is_word(text[end..].chars().next()) {
            out.push(i..end);
        }
        from = i + text[i..].chars().next().map_or(1, char::len_utf8);
    }
    out
}

/// Runs of digits joined by spaces, dashes, dots, brackets or a leading plus, with 8 or more digits.
fn phone_runs(text: &str) -> Vec<(Range<usize>, String)> {
    let mut out = vec![];
    let mut start: Option<usize> = None;
    let mut last_digit = 0;
    let flush = |start: &mut Option<usize>, last: usize, out: &mut Vec<(Range<usize>, String)>| {
        if let Some(s) = start.take() {
            let run = &text[s..last];
            if run.chars().filter(char::is_ascii_digit).count() >= 8 {
                out.push((s..last, digits(run)));
            }
        }
    };
    for (i, c) in text.char_indices() {
        if c.is_ascii_digit() {
            start.get_or_insert(if i > 0 && text[..i].ends_with('+') {
                i - 1
            } else {
                i
            });
            last_digit = i + 1;
        } else if start.is_some() && !matches!(c, ' ' | '-' | '.' | '(' | ')') {
            flush(&mut start, last_digit, &mut out);
        }
    }
    flush(&mut start, last_digit, &mut out);
    out
}

impl Pseudonymizer {
    /// `label` names the alias of a person, for example `Penghuni` gives `Penghuni A`.
    pub fn new(label: &str) -> Self {
        Self {
            label: label.into(),
            entries: vec![],
        }
    }

    /// Adds a real value and returns its alias. The same value always gets the same alias.
    pub fn register(&mut self, kind: Kind, real: &str) -> String {
        let key = if kind == Kind::Phone {
            digits(real)
        } else {
            real.trim().to_ascii_lowercase()
        };
        if let Some(e) = self.entries.iter().find(|e| e.kind == kind && e.key == key) {
            return e.alias.clone();
        }
        let n = self.entries.iter().filter(|e| e.kind == kind).count();
        let alias = match kind {
            Kind::Name => format!("{} {}", self.label, letters(n)),
            Kind::Phone => format!("[phone {}]", letters(n)),
            Kind::Room => format!("[unit {}]", letters(n)),
        };
        self.entries.push(Entry {
            kind,
            real: real.trim().into(),
            key,
            alias: alias.clone(),
        });
        alias
    }

    fn spans(&self, text: &str) -> Vec<(Range<usize>, usize)> {
        let mut spans = vec![];
        for (i, e) in self.entries.iter().enumerate() {
            if e.kind == Kind::Phone {
                spans.extend(
                    phone_runs(text)
                        .into_iter()
                        .filter(|(_, d)| *d == e.key)
                        .map(|(r, _)| (r, i)),
                );
            } else {
                spans.extend(find_words(text, &e.real).into_iter().map(|r| (r, i)));
            }
        }
        // Longest first, so "Budi Contoh" wins over "Budi"; then drop anything that overlaps.
        spans.sort_by_key(|(r, _)| (std::cmp::Reverse(r.len()), r.start));
        let mut kept: Vec<(Range<usize>, usize)> = vec![];
        for s in spans {
            if kept
                .iter()
                .all(|k| s.0.end <= k.0.start || s.0.start >= k.0.end)
            {
                kept.push(s);
            }
        }
        kept.sort_by_key(|(r, _)| r.start);
        kept
    }

    /// Text for a model: every known real value replaced by its alias.
    pub fn redact(&self, text: &str) -> String {
        let (mut out, mut at) = (String::new(), 0);
        for (r, i) in self.spans(text) {
            out.push_str(&text[at..r.start]);
            out.push_str(&self.entries[i].alias);
            at = r.end;
        }
        out + &text[at..]
    }

    /// Puts the real name back for `recipient` only. Aliases of other people stay as aliases.
    pub fn restore(&self, text: &str, recipient: &str) -> String {
        let key = recipient.trim().to_ascii_lowercase();
        let mut out = text.to_string();
        for e in self
            .entries
            .iter()
            .filter(|e| e.kind == Kind::Name && e.key == key)
        {
            out = replace_words(&out, &e.alias, &e.real);
        }
        out
    }

    /// Canary: every known real value still in `text`, except the recipient's own name. Empty means safe.
    pub fn scan(&self, text: &str, recipient: Option<&str>) -> Vec<Leak> {
        let own = recipient.map(|r| r.trim().to_ascii_lowercase());
        self.spans(text)
            .into_iter()
            .filter(|(_, i)| {
                !(self.entries[*i].kind == Kind::Name
                    && own.as_deref() == Some(self.entries[*i].key.as_str()))
            })
            .map(|(r, i)| Leak {
                kind: self.entries[i].kind,
                start: r.start,
                end: r.end,
            })
            .collect()
    }

    /// Text for a model, or the leaks that block it.
    pub fn guard_prompt<'a>(&self, text: &'a str) -> Result<&'a str, Vec<Leak>> {
        let leaks = self.scan(text, None);
        if leaks.is_empty() {
            Ok(text)
        } else {
            Err(leaks)
        }
    }
}

fn replace_words(text: &str, from: &str, to: &str) -> String {
    let (mut out, mut at) = (String::new(), 0);
    for r in find_words(text, from) {
        out.push_str(&text[at..r.start]);
        out.push_str(to);
        at = r.end;
    }
    out + &text[at..]
}
