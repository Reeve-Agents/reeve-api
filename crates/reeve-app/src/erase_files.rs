//! T-PL-969: the files of the workspace, in one list. A file that may hold words of a customer is
//! on it, with what it is called for the owner; a test fails when the program writes a file that is
//! not on it, so that the next new file (like the practice mail) cannot be forgotten.
//!
//! The erase looks for itself at its end: it searches these files for the name, the number in each
//! way of writing it, the email and the words of the chat, and says that all is gone only when
//! nothing is found.

use crate::core::Core;
use crate::erase_words::Who;
use serde_json::Value;
use std::fs;

/// One file of the workspace folder.
pub struct Kept {
    pub name: &'static str,
    /// It may hold words of a customer: the erase searches it.
    pub may_hold_words: bool,
    /// What it is, for the owner, when something is still in it.
    pub says: (&'static str, &'static str),
}

const RECORDS: (&str, &str) = ("your records", "catatan Anda");

/// Every file that the program writes in the workspace folder.
pub const FILES: [Kept; 11] = [
    Kept {
        name: "state.json",
        may_hold_words: true,
        says: RECORDS,
    },
    Kept {
        name: "state.previous.json",
        may_hold_words: true,
        says: RECORDS,
    },
    Kept {
        name: "state.next",
        may_hold_words: true,
        says: RECORDS,
    },
    Kept {
        name: "state.previous.next",
        may_hold_words: true,
        says: RECORDS,
    },
    Kept {
        name: "receipts.jsonl",
        may_hold_words: true,
        says: ("your receipts", "catatan bukti Anda"),
    },
    Kept {
        name: "mock-chat.jsonl",
        may_hold_words: true,
        says: ("the messages of other people", "pesan orang lain"),
    },
    Kept {
        name: "mock-chat.jsonl.erasing",
        may_hold_words: true,
        says: ("the messages of other people", "pesan orang lain"),
    },
    Kept {
        name: "mock-page.jsonl",
        may_hold_words: true,
        says: ("your practice page", "halaman latihan Anda"),
    },
    Kept {
        name: "practice-mail.jsonl",
        may_hold_words: true,
        says: ("the practice mail", "surel latihan"),
    },
    // The imported files of the book never change; the erase only looks, by `book_files_with`.
    Kept {
        name: "book",
        may_hold_words: true,
        says: (
            "the imported files of your book",
            "berkas buku yang Anda impor",
        ),
    },
    // The lock only holds the number of the program that has the folder.
    Kept {
        name: "reeve.lock",
        may_hold_words: false,
        says: ("", ""),
    },
];

/// A value that is a code of the program and not words: it is not looked at.
fn is_code(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '-' | ':'))
}

/// The words in the values of a JSON text, one line at a time, without the names of the fields.
fn values(text: &str) -> Vec<String> {
    fn walk(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::String(s) if !is_code(s) => out.push(s.clone()),
            Value::Array(all) => all.iter().for_each(|x| walk(x, out)),
            Value::Object(map) => map.values().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for line in text.lines() {
        match serde_json::from_str::<Value>(line) {
            Ok(v) => walk(&v, &mut out),
            Err(_) => out.push(line.to_string()),
        }
    }
    out
}

/// Ten words of a text, at every place it has, in small letters.
pub fn windows_of(texts: &[String]) -> Vec<String> {
    let mut all = Vec::new();
    for text in texts {
        let words: Vec<String> = text.split_whitespace().map(|w| w.to_lowercase()).collect();
        for w in words.windows(10) {
            all.push(w.join(" "));
        }
    }
    all
}

impl Core {
    /// Which files still hold this person: the name, a number, an email, or ten words of what they
    /// wrote. `own` is their code: their own lines in the chat must be empty, and what others wrote
    /// is only looked at for the name, the number and the email.
    pub(crate) fn files_that_hold(
        &self,
        who: &Who,
        windows: &[String],
        own: &str,
    ) -> Vec<&'static Kept> {
        let folder = self.workspace.folder();
        let mut found = Vec::new();
        for file in FILES.iter().filter(|f| f.may_hold_words) {
            // The imported files of the book: only the name of a thing can hold a name, and a file
            // is never changed.
            if file.name == "book" {
                if !who.name.is_empty() && !self.book_files_with(&who.name).is_empty() {
                    found.push(file);
                }
                continue;
            }
            let Ok(text) = fs::read_to_string(folder.join(file.name)) else {
                continue;
            };
            let holds = if file.name.starts_with("mock-chat") {
                text.lines().any(|line| {
                    let Ok(Value::Object(said)) = serde_json::from_str::<Value>(line) else {
                        return false;
                    };
                    let alias = said.get("alias").and_then(Value::as_str).unwrap_or("");
                    let words = said.get("text").and_then(Value::as_str).unwrap_or("");
                    if alias == own {
                        !words.is_empty()
                    } else {
                        who.is_in(words)
                    }
                })
            } else {
                values(&text).iter().any(|v| {
                    who.is_in(v) || {
                        let small = v
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ")
                            .to_lowercase();
                        windows.iter().any(|w| small.contains(w.as_str()))
                    }
                })
            };
            if holds {
                found.push(file);
            }
        }
        found
    }
}
