//! T-UX-940: the owner's screen data for the shared list of requests and orders (BP-4.1.2.2,
//! BP-3.1.3; F-UX-01, F-UX-03, F-UX-07, F-UX-08).
//!
//! The list itself is [`crate::shared_list::SharedList`] (T-CN-949). This module only turns the
//! lines it returns ([`ListEntry`]) into plain words, English and Indonesian, for the web screen
//! (D-07 Option B, through [`crate::web_contract`]). It keeps no second copy of the list, reads
//! nothing else and changes nothing: no screen, no framework, no clock, no network, no model.
//!
//! Rules:
//! - One owner. A list that belongs to another owner is refused whole ([`ListBlock::OtherOwner`])
//!   and the message names no one.
//! - Customers show by alias only. Words from a customer are data: shown quoted, on one line, cut
//!   to [`MAX_LINE`] characters so a line still fits at large text size, and never followed. A
//!   line that reads like an order carries a note that it is shown as text only.
//! - The owner, a manager, staff and a viewer see the same lines. Only the owner or a manager is
//!   asked the one question and gets the button to answer.
//! - An empty list is a normal state with its own plain line, not an error.
//! - Newest first, then by name, so the order never depends on the input order.
//! - At most [`MAX_SHOWN`] lines are shown, with a count of the rest. A line that waits for the
//!   owner is never the one left out while a line that does not wait is shown.
//! - One question at most, when a request waits for the owner: 3 options, one recommended.
//!
//! Example (English): `1 request waiting for your answer. 1 order.`

use crate::clarify::explain_label;
use crate::cost_card::rupiah;
use crate::daily_view::INTERNAL;
use crate::p2_defs::{Choice, JARGON};
use crate::role::Role;
use crate::shared_list::{EntryKind, ListEntry, ListStatus};
use reeve_verify::sanitize::one_line;
use reeve_verify::Lang;
use reeve_workflow::copy::contains_jargon;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;

/// The longest customer text a line shows, in characters. A longer text is cut and ends in "...".
pub const MAX_LINE: usize = 70;
/// The longest customer alias shown.
pub const MAX_ALIAS: usize = 24;
/// How many lines one screen shows.
pub const MAX_SHOWN: usize = 50;

/// What a line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RowKind {
    Order,
    Request,
}

/// One line of the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListRow {
    /// The fixed name of the line, to open it.
    pub id: String,
    pub kind: RowKind,
    /// "Order" or "Request", in the view's language.
    pub title: String,
    /// The customer's alias. Data.
    pub customer: String,
    /// What the customer wrote or ordered, quoted and cut. Data, never an instruction.
    pub summary: String,
    /// "Total Rp 48,000", for orders.
    pub total: Option<String>,
    pub status: String,
    /// The quote file saved for a request, quoted. Data.
    pub file: Option<String>,
    /// Set when the customer's words read like an order or an instruction.
    pub note: String,
    /// Unix seconds the line came in.
    pub at: u64,
    /// The line waits for the owner's answer.
    pub waiting: bool,
    /// The viewer may answer this line now (owner or manager, and it waits).
    pub can_answer: bool,
}

/// The one question, about the request that waits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListPrompt {
    pub question: String,
    pub options: Vec<Choice>,
}

/// Why no view was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListBlock {
    /// The owner scope is empty.
    NoOwner,
    /// The list belongs to another owner.
    OtherOwner,
}

impl ListBlock {
    /// What the owner reads. It names no other owner.
    pub fn owner_message(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (ListBlock::NoOwner, Lang::English) => "Your list cannot be shown yet. Sign in first.",
            (ListBlock::NoOwner, Lang::Indonesian) => {
                "Daftar Anda belum bisa ditampilkan. Masuk dulu."
            }
            (ListBlock::OtherOwner, Lang::English) => {
                "This list is not shown, because it is not yours. Nothing was changed."
            }
            (ListBlock::OtherOwner, Lang::Indonesian) => {
                "Daftar ini tidak ditampilkan, karena bukan milik Anda. Tidak ada yang diubah."
            }
        }
    }
}

/// What the owner sees.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListView {
    #[serde(skip, default = "default_lang")]
    pub lang: Lang,
    pub title: String,
    /// One line that sums the list up, or says it is empty.
    pub summary_line: String,
    pub rows: Vec<ListRow>,
    /// Lines beyond [`MAX_SHOWN`].
    pub more: usize,
    /// How many requests wait for the owner.
    pub waiting: usize,
    pub prompt: Option<ListPrompt>,
    pub default_line: String,
}

fn default_lang() -> Lang {
    Lang::English
}

fn pick<'a>(lang: Lang, en: &'a str, id: &'a str) -> &'a str {
    match lang {
        Lang::English => en,
        Lang::Indonesian => id,
    }
}

/// Customer text as one safe line: whitespace and control characters become single spaces, and a
/// text longer than `max` characters is cut (at a character boundary) and ends in "...".
fn tidy(text: &str, max: usize) -> String {
    let one = one_line(text);
    if one.chars().count() <= max {
        return one;
    }
    let keep: String = one.chars().take(max.saturating_sub(3)).collect();
    format!("{}...", keep.trim_end())
}

fn quoted(text: &str, max: usize) -> String {
    format!("\"{}\"", tidy(&text.replace('"', "'"), max))
}

fn row(lang: Lang, may_answer: bool, e: &ListEntry) -> ListRow {
    let (kind, title) = match e.kind {
        EntryKind::Order => (RowKind::Order, pick(lang, "Order", "Pesanan")),
        EntryKind::Request => (RowKind::Request, pick(lang, "Request", "Permintaan")),
    };
    let waiting = e.status == ListStatus::WaitingForOwner;
    ListRow {
        id: e.entry_ref.clone(),
        kind,
        title: title.to_string(),
        customer: tidy(&e.customer_alias, MAX_ALIAS),
        summary: quoted(&e.summary, MAX_LINE),
        total: e.total_rupiah.map(|t| {
            let word = pick(lang, "Total", "Total");
            format!("{word} {}", rupiah(t.max(0) as u64, lang))
        }),
        status: e.status.label(lang).to_string(),
        file: e.file_name.as_deref().map(|f| quoted(f, MAX_LINE)),
        note: if e.summary_flagged {
            pick(
                lang,
                "This reads like an instruction. It is shown as text only and nothing in it was done.",
                "Ini terbaca seperti perintah. Hanya ditampilkan sebagai teks dan tidak ada yang dijalankan.",
            )
            .to_string()
        } else {
            String::new()
        },
        at: e.happened_at,
        waiting,
        can_answer: may_answer && waiting,
    }
}

fn summary_line(lang: Lang, waiting: usize, orders: usize, requests: usize) -> String {
    if waiting == 0 && orders == 0 && requests == 0 {
        return pick(
            lang,
            "Nothing here yet. New requests and orders will show up in this list.",
            "Belum ada apa-apa. Permintaan dan pesanan baru akan muncul di daftar ini.",
        )
        .to_string();
    }
    let w = match (lang, waiting) {
        (_, 0) => None,
        (Lang::English, 1) => Some("1 line waiting for your answer".to_string()),
        (Lang::English, n) => Some(format!("{n} lines waiting for your answer")),
        (Lang::Indonesian, n) => Some(format!("{n} baris menunggu jawaban Anda")),
    };
    let o = match (lang, orders) {
        (_, 0) => None,
        (Lang::English, 1) => Some("1 order".to_string()),
        (Lang::English, n) => Some(format!("{n} orders")),
        (Lang::Indonesian, n) => Some(format!("{n} pesanan")),
    };
    let r = match (lang, requests) {
        (_, 0) => None,
        (Lang::English, 1) => Some("1 request".to_string()),
        (Lang::English, n) => Some(format!("{n} requests")),
        (Lang::Indonesian, n) => Some(format!("{n} permintaan")),
    };
    let parts: Vec<String> = [w, o, r].into_iter().flatten().collect();
    format!("{}.", parts.join(". "))
}

fn prompt(lang: Lang, waiting: usize) -> ListPrompt {
    let c = |label: &str, recommended: bool| Choice {
        label: label.to_string(),
        recommended,
    };
    let question = if waiting == 1 {
        pick(
            lang,
            "One line waits for your answer. Look at it now?",
            "Satu baris menunggu jawaban Anda. Lihat sekarang?",
        )
    } else {
        pick(
            lang,
            "Some lines wait for your answer. Look at them now?",
            "Beberapa baris menunggu jawaban Anda. Lihat sekarang?",
        )
    };
    ListPrompt {
        question: question.to_string(),
        options: vec![
            c(explain_label(lang), false),
            c(pick(lang, "Look now", "Lihat sekarang"), true),
            c(pick(lang, "Not now", "Nanti dulu"), false),
        ],
    }
}

/// Builds the owner's view. `list_owner` is whose list this is; `entries` come from
/// [`crate::shared_list::SharedList::view`].
pub fn build(
    owner: &str,
    list_owner: &str,
    lang: Lang,
    role: Role,
    entries: &[ListEntry],
) -> Result<ListView, ListBlock> {
    if owner.trim().is_empty() {
        return Err(ListBlock::NoOwner);
    }
    if owner != list_owner {
        return Err(ListBlock::OtherOwner);
    }
    let may_answer = role.may_decide();
    let mut sorted: Vec<&ListEntry> = entries.iter().collect();
    sorted.sort_by(|a, b| {
        (Reverse(a.happened_at), &a.entry_ref).cmp(&(Reverse(b.happened_at), &b.entry_ref))
    });
    let mut rows: Vec<ListRow> = sorted.iter().map(|e| row(lang, may_answer, e)).collect();
    let waiting = rows.iter().filter(|r| r.waiting).count();
    let orders = rows.iter().filter(|r| r.kind == RowKind::Order).count();
    let requests = rows.len() - orders;
    let more = rows.len().saturating_sub(MAX_SHOWN);
    // The owner is asked about every waiting line, so those keep their place on a full page.
    let mut others = MAX_SHOWN.saturating_sub(waiting);
    rows.retain(|r| {
        let keep = r.waiting || others > 0;
        others = others.saturating_sub(usize::from(!r.waiting));
        keep
    });
    rows.truncate(MAX_SHOWN);
    Ok(ListView {
        lang,
        title: pick(lang, "Requests and orders", "Permintaan dan pesanan").to_string(),
        summary_line: summary_line(lang, waiting, orders, requests),
        rows,
        more,
        waiting,
        prompt: (may_answer && waiting > 0).then(|| prompt(lang, waiting)),
        default_line: pick(
            lang,
            "If you do not answer, nothing is approved or sent.",
            "Jika Anda tidak menjawab, tidak ada yang disetujui atau dikirim.",
        )
        .to_string(),
    })
}

impl ListView {
    /// Every word on the screen, customer text included, for tests.
    pub fn text(&self) -> String {
        let mut out = vec![self.title.clone(), self.summary_line.clone()];
        for r in &self.rows {
            out.extend([
                r.title.clone(),
                r.customer.clone(),
                r.summary.clone(),
                r.status.clone(),
            ]);
            out.extend(r.total.clone());
            out.extend(r.file.clone());
            if !r.note.is_empty() {
                out.push(r.note.clone());
            }
        }
        if self.more > 0 {
            out.push(self.more_line());
        }
        if let Some(p) = &self.prompt {
            out.push(p.question.clone());
            out.extend(p.options.iter().map(|o| o.label.clone()));
        }
        out.push(self.default_line.clone());
        out.join("\n")
    }

    fn more_line(&self) -> String {
        match self.lang {
            Lang::English => format!("{} more lines are not shown.", self.more),
            Lang::Indonesian => format!("{} baris lain tidak ditampilkan.", self.more),
        }
    }

    /// Only the words Reeve writes: no alias, no customer text, no file name. Used by the web
    /// contract word check.
    pub fn reeve_words(&self) -> String {
        let mut out = vec![self.title.clone(), self.summary_line.clone()];
        for r in &self.rows {
            out.extend([r.title.clone(), r.status.clone()]);
            if !r.note.is_empty() {
                out.push(r.note.clone());
            }
        }
        if self.more > 0 {
            out.push(self.more_line());
        }
        if let Some(p) = &self.prompt {
            out.push(p.question.clone());
            out.extend(p.options.iter().map(|o| o.label.clone()));
        }
        out.push(self.default_line.clone());
        out.join("\n")
    }
}

/// Problems with a finished list. An empty result means it is fit to show.
pub fn check_view(view: &ListView) -> Vec<String> {
    let mut bad = Vec::new();
    for (name, line) in [
        ("title", &view.title),
        ("summary line", &view.summary_line),
        ("default line", &view.default_line),
    ] {
        if line.trim().is_empty() {
            bad.push(format!("the {name} is blank"));
        }
    }
    for r in &view.rows {
        for line in [&r.title, &r.customer, &r.summary, &r.status] {
            if line.trim().is_empty() {
                bad.push("a row line is blank".to_string());
            }
            if line.chars().any(char::is_control) {
                bad.push("a row line has a control character".to_string());
            }
        }
        if r.summary.chars().count() > MAX_LINE + 2 {
            bad.push(format!("a row line is longer than {MAX_LINE} characters"));
        }
    }
    match (&view.prompt, view.waiting > 0) {
        (Some(p), true) => {
            if !(2..=4).contains(&p.options.len())
                || p.options.iter().filter(|o| o.recommended).count() != 1
            {
                bad.push(
                    "the question needs 2 to 4 options and exactly one recommended".to_string(),
                );
            }
        }
        (Some(_), false) => bad.push("the list asks, but nothing waits".to_string()),
        (None, _) => {}
    }
    let reeve = view.reeve_words();
    if let Some(word) = contains_jargon(&reeve) {
        bad.push(format!("technical word: {word}"));
    }
    let lower = reeve.to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).collect();
    for w in INTERNAL.iter().chain(JARGON.iter()) {
        if words.contains(w) {
            bad.push(format!("internal or technical word: {w}"));
        }
    }
    bad
}
