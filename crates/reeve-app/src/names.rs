//! Names that Reeve cannot tell from its own words (T-PL-954, BR-014).
//!
//! No receipt may hold a name, so every receipt is searched for the names on the lists before it is
//! written. A person who is only called "Sent" or "K01" would be found in receipts that are about
//! nobody, and then none could be written any more. Such a name is refused when it is added, and one
//! that is already on a list is not searched for: it looks the same as the word, so finding it
//! would prove nothing.

/// Every word in the receipts of this program. `tests/names.rs` runs a busy month and fails when a
/// word is missing here.
const OWN: &[&str] = &[
    "accepted",
    "again",
    "answer",
    "answered",
    "app",
    "appointment",
    "approval",
    "approved",
    "ask",
    "asked",
    "auditor",
    "automation",
    "blocked",
    "changed",
    "chat",
    "check",
    "cleared",
    "closed",
    "code",
    "contact",
    "control",
    "customer",
    "date",
    "day",
    "decision",
    "declined",
    "delivered",
    "done",
    "draft",
    "due",
    "fail",
    "failed",
    "first",
    "gate",
    "genesis",
    "global",
    "held",
    "hours",
    "idem",
    "in",
    "inbound",
    "inbox",
    "invoice",
    "late",
    "lifecycle",
    "list",
    "low",
    "match",
    "message",
    "messages",
    "missed",
    "mock",
    "money",
    "named",
    "no",
    "not",
    "note",
    "notice",
    "off",
    "operation",
    "order",
    "other",
    "outbound",
    "outbox",
    "own",
    "owner",
    "page",
    "paid",
    "pass",
    "passed",
    "pause",
    "paused",
    "pay",
    "plan",
    "post",
    "price",
    "question",
    "questions",
    "queued",
    "receipt",
    "reeve",
    "reminder",
    "reminders",
    "renewal",
    "rent",
    "reopened",
    "replies",
    "reply",
    "resend",
    "resume",
    "resumed",
    "retry",
    "routing",
    "run",
    "schedule",
    "scheduler",
    "scope",
    "second",
    "send",
    "sent",
    "shown",
    "skipped",
    "staged",
    "started",
    "stock",
    "stop",
    "stopped",
    "switched",
    "tick",
    "tomorrow",
    "undo",
    "undone",
    "unknown",
    "unsure",
    "unusual",
    "validator",
    "version",
    "waited",
    "workflow",
    "yes",
];

/// Whether this word can stand in a receipt by itself.
fn own(word: &str) -> bool {
    let letters = word.trim_end_matches(|c: char| c.is_ascii_digit());
    // A number, a time ("29t08", "24h") or the code of a person.
    let code = letters.is_empty() || letters == "k" || word.starts_with(|c: char| c.is_numeric());
    code || OWN.contains(&word)
}

/// A name that is nothing but such words. One other word is enough: "Kamar K01", "Sent Mahesa".
pub fn is_own_word(name: &str) -> bool {
    let name = name.to_lowercase();
    let mut words = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty());
    words.all(own)
}
