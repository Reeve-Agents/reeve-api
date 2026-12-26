//! `reeve --examples` (T-PL-953): the screens with the frozen example data, for building them. It
//! keeps nothing and changes nothing.

use crate::api::Tongue;
use crate::screens::Screens;
use crate::web::{not_here, Call, Method, Reply, Rooms};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};

macro_rules! examples {
    ($($name:literal),* $(,)?) => {
        &[$(($name, include_str!(concat!("../api/", $name, ".json")))),*]
    };
}

const EXAMPLES: &[(&str, &str)] = examples![
    "status",
    "setup",
    "language",
    "lock",
    "lock-locked",
    "lock-open",
    "lock-now",
    "lock-minutes",
    "lock-still-here",
    "lock-wrong",
    "home",
    "tell-now",
    "ready",
    "tell",
    "tell-question",
    "tell-answer",
    "tell-post-question",
    "tell-post",
    "tell-post-offer",
    "tell-draft",
    "tell-stock",
    "people",
    "people-add",
    "people-change",
    "people-agreed",
    "people-lines",
    "lists",
    "lists-add",
    "lists-change",
    "bills",
    "promises",
    "promise-add",
    "promise-came",
    "promise-named",
    "promise-lines",
    "came-in",
    "promise-text",
    "came-after",
    "desk",
    "bill-read",
    "bill-add",
    "bill-read-free",
    "bill-read-signed",
    "bill-change",
    "bills-week",
    "bills-week-limit",
    "bills-week-approve",
    "pay",
    "pay-slip",
    "month",
    "month-typed",
    "month-typed-change",
    "hand",
    "hand-open",
    "hand-email",
    "hand-email-undo",
    "hand-open-link",
    "hand-answer",
    "hand-came-in",
    "pay-change",
    "pay-advance",
    "pay-advance-change",
    "pay-correction",
    "pay-correction-change",
    "pay-suggested",
    "pay-approve",
    "pay-reopen",
    "pay-paid",
    "page",
    "answers",
    "answers-change",
    "answer-class",
    "facts-add",
    "facts-change",
    "ads",
    "ads-amount",
    "ads-none",
    "earned",
    "earned-month",
    "earned-from",
    "book-questions",
    "book-answer",
    "things",
    "thing-cost",
    "thing-nothing",
    "thing-unknown",
    "thing-same",
    "decisions",
    "decision-answer",
    "decision-approve",
    "automation-change",
    "chat",
    "chat-say",
    "undo",
    "receipts",
    "pause",
    "practice-skip",
    "error",
    "error-stopped",
    "error-locked",
    "backup",
    "backup-late",
    "backup-code",
    "recover",
    "restore",
    "restore-people",
    "restore-answer",
    "erase",
    "erase-done",
];

pub struct Examples {
    screens: Screens,
    /// So that the lock can be tried: it is the one thing the examples remember.
    locked: AtomicBool,
}

impl Examples {
    pub fn new(screens: Screens) -> Examples {
        Examples {
            screens,
            locked: AtomicBool::new(false),
        }
    }

    /// Which example answers this call, with the lock in front as in the real program.
    fn answers(&self, call: &Call) -> Option<&'static str> {
        let name = name_of(call);
        if !self.locked.load(Ordering::SeqCst) {
            if name == Some("lock-now") {
                self.locked.store(true, Ordering::SeqCst);
            }
            return name;
        }
        let pauses = String::from_utf8_lossy(&call.body).contains("\"on\":true");
        Some(match name {
            Some("lock") => "lock-locked",
            Some("pause") if pauses => "pause",
            Some("recover") => "recover",
            Some("lock-open") => {
                self.locked.store(false, Ordering::SeqCst);
                "lock-open"
            }
            Some("lock-wrong") => "lock-wrong",
            _ => "error-locked",
        })
    }
}

/// Which example answers this call.
fn name_of(call: &Call) -> Option<&'static str> {
    let said = String::from_utf8_lossy(&call.body);
    let (first, rest) = call
        .path
        .trim_start_matches('/')
        .split_once('/')
        .unwrap_or((call.path.trim_start_matches('/'), ""));
    Some(match (call.method, first, rest.is_empty()) {
        (Method::Get, "status", true) => "status",
        (Method::Get, "home", true) => "home",
        (Method::Get, "tell", true) => "tell-now",
        (Method::Get, "ready", true) => "ready",
        (Method::Get, "people", true) => "people",
        (Method::Post, "people-lines", true) => "people-lines",
        (Method::Post, "people-agreed", true) => "people-agreed",
        (Method::Get, "lists", true) => "lists",
        (Method::Get, "bills", true) => "bills",
        (Method::Get, "promises", true) => "promises",
        (Method::Post, "promises", true) => "promise-add",
        (Method::Post, "promises", false) if said.contains("promised") => "promise-named",
        (Method::Post, "promises", false) => "promise-came",
        (Method::Post, "promise-lines", true) => "promise-lines",
        (Method::Post, "came-in", true) => "came-in",
        (Method::Post, "promise-text", true) => "promise-text",
        (Method::Get, "came-after", true) => "came-after",
        (Method::Get, "desk", true) => "desk",
        (Method::Get, "bills", false) if rest == "week" => "bills-week",
        (Method::Get, "pay", false) if rest.contains("/slip/") => "pay-slip",
        (Method::Get, "month", false) => "month",
        (Method::Post, "month", false) if rest.contains("/typed/") => "month-typed-change",
        (Method::Post, "month", false) => "month-typed",
        (Method::Get, "hand", true) => "hand",
        (Method::Post, "hand", false) if rest.ends_with("/open") && rest.starts_with("hand-2") => {
            "hand-open-link"
        }
        (Method::Post, "hand", false) if rest.ends_with("/open") => "hand-open",
        (Method::Post, "hand", false) if rest.ends_with("/email") => "hand-email",
        (Method::Post, "hand", false) if rest.ends_with("/email-undo") => "hand-email-undo",
        (Method::Post, "hand", false) if rest.ends_with("/answer") => "hand-answer",
        (Method::Post, "hand", false) if rest.ends_with("/came-in") => "hand-came-in",
        (Method::Get, "pay", false) if rest == "2027-04" => "pay-suggested",
        (Method::Get, "pay", false) => "pay",
        (Method::Post, "pay", false) if rest == "advances" => "pay-advance",
        (Method::Post, "pay", false) if rest.starts_with("advances/") => "pay-advance-change",
        (Method::Post, "pay", false) if rest == "corrections" => "pay-correction",
        (Method::Post, "pay", false) if rest.starts_with("corrections/") => "pay-correction-change",
        (Method::Post, "pay", false) if rest.ends_with("/reopen") => "pay-reopen",
        (Method::Post, "pay", false) if rest.ends_with("/approve") && said.contains("482915") => {
            "pay-approve"
        }
        (Method::Post, "pay", false) if rest.ends_with("/approve") => "error",
        (Method::Post, "pay", false) if rest.contains("/paid/") => "pay-paid",
        (Method::Post, "pay", false) => "pay-change",
        (Method::Post, "bills", false) if rest == "read" && said.contains("Diskon") => {
            "bill-read-signed"
        }
        (Method::Post, "bills", false) if rest == "read" && said.contains("nota") => {
            "bill-read-free"
        }
        (Method::Post, "bills", false) if rest == "read" => "bill-read",
        (Method::Post, "bills", false) if rest == "week/limit" => "bills-week-limit",
        (Method::Post, "bills", false) if rest == "week/approve" && said.contains("482915") => {
            "bills-week-approve"
        }
        (Method::Post, "bills", false) if rest == "week/approve" => "error",
        (Method::Post, "bills", false) => "bill-change",
        (Method::Post, "bills", true) => "bill-add",
        (Method::Get, "page", true) => "page",
        (Method::Get, "answers", true) => "answers",
        (Method::Post, "answers", false) => "answers-change",
        (Method::Post, "answer-classes", false) => "answer-class",
        (Method::Post, "facts", true) => "facts-add",
        (Method::Post, "facts", false) => "facts-change",
        (Method::Get, "ads", true) => "ads",
        (Method::Post, "ads", false) if said.contains("no_ads") => "ads-none",
        (Method::Post, "ads", false) => "ads-amount",
        (Method::Get, "earned", true) => "earned",
        (Method::Get, "earned", false) if rest.contains('/') => "earned-from",
        (Method::Get, "earned", false) => "earned-month",
        (Method::Get, "book-questions", true) => "book-questions",
        (Method::Post, "book-questions", false) => "book-answer",
        (Method::Get, "things", true) => "things",
        (Method::Post, "things", false) if said.contains("same_as") => "thing-same",
        (Method::Post, "things", false) if said.contains("unknown") => "thing-unknown",
        (Method::Post, "things", false)
            if said.contains("\"cost\":0") && !said.contains("nothing") =>
        {
            "thing-nothing"
        }
        (Method::Post, "things", false) => "thing-cost",
        (Method::Get, "decisions", true) => "decisions",
        (Method::Get, "chat", true) => "chat",
        (Method::Get, "receipts", true) => "receipts",
        (Method::Post, "setup", true) => "setup",
        (Method::Post, "language", true) => "language",
        (Method::Get, "lock", true) => "lock",
        (Method::Post, "lock", true) if said.contains("\"action\":\"minutes\"") => "lock-minutes",
        (Method::Post, "lock", true) if said.contains("\"action\":\"lock\"") => "lock-now",
        (Method::Post, "lock", true) if said.contains("still_here") => "lock-still-here",
        (Method::Post, "lock", true) if said.contains("482915") => "lock-open",
        (Method::Post, "lock", true) => "lock-wrong",
        // The owner words pick the example: "make_code" shows the code once; "late" shows a copy that
        // did not work.
        (Method::Get, "backup", true) => "backup",
        (Method::Post, "backup", true) if said.contains("make_code") => "backup-code",
        (Method::Post, "backup", true) if said.contains("late") => "backup-late",
        (Method::Post, "backup", true) => "backup-code",
        (Method::Post, "recover", true) => "recover",
        (Method::Get, "restore", true) => "restore",
        (Method::Get, "erase", true) => "erase",
        (Method::Post, "erase", true) => "erase-done",
        (Method::Post, "restore", true) => "restore-answer",
        // The owner's words pick the example, so that each kind can be tried.
        (Method::Post, "tell", true) if said.contains("customers") => "tell-question",
        (Method::Post, "tell", true) if said.contains("post") => "tell-post-question",
        (Method::Post, "tell", true) if said.contains("draft") => "tell-draft",
        (Method::Post, "tell", true) if said.contains("stok") || said.contains("flour") => {
            "tell-stock"
        }
        (Method::Post, "tell", true) => "tell",
        (Method::Post, "tell", false) if rest == "tell-2" => "tell-post",
        (Method::Post, "tell", false) => "tell-answer",
        (Method::Post, "people", true) => "people-add",
        (Method::Post, "people", false) => "people-change",
        (Method::Post, "lists", false) if rest.contains('/') => "lists-change",
        (Method::Post, "lists", false) => "lists-add",
        // The owner code of the examples is 482915. Any other is wrong, to see those words too.
        (Method::Post, "decisions", false) if !said.contains("\"approve\"") => "decision-answer",
        (Method::Post, "decisions", false) if said.contains("482915") => "decision-approve",
        (Method::Post, "decisions", false) => "error",
        (Method::Post, "automations", false) => "automation-change",
        (Method::Post, "chat", false) => "chat-say",
        (Method::Post, "undo", false) => "undo",
        (Method::Post, "pause", true) => "pause",
        (Method::Post, "practice", false) => "practice-skip",
        _ => return None,
    })
}

impl Rooms for Examples {
    fn answer(&self, call: &Call) -> Reply {
        let example = self
            .answers(call)
            .and_then(|name| EXAMPLES.iter().find(|(n, _)| *n == name))
            .and_then(|(_, text)| serde_json::from_str::<Value>(text).ok());
        let Some(example) = example else {
            return not_here(call.lang);
        };
        let status = example["status"].as_u64().unwrap_or(200) as u16;
        let lang = match call.lang {
            Tongue::En => "en",
            Tongue::Id => "id",
        };
        Reply::json(status, &example[lang])
    }

    fn screen(&self, path: &str) -> Option<Reply> {
        self.screens.get(path)
    }
}
