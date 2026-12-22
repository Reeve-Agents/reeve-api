//! T-AG-942: the owner's view of business memory (BP-4.1.1.1; F-AG-06, F-UX-07, SEQ-AG-06).
//!
//! The list of things Reeve knows ([`crate::memory_facts::MemoryFacts`]) in plain words, English
//! and Indonesian: each note, where it came from, its date and a mark that says confirmed or not
//! confirmed yet. This is a view model only: no screen, no framework (the web style waits for
//! D-07 Option B and goes through [`crate::web_contract`]), no clock, no network, no model.
//!
//! Rules:
//! - One owner. The list is built for the owner in scope; a list that belongs to another owner is
//!   refused whole ([`MemoryBlock::OtherOwner`]).
//! - An empty list says so and says how notes get here. It does not show an empty table.
//! - A note without a recorded source reads "Source not recorded" and is never shown as confirmed.
//! - Notes that wait for the owner come first. They show the mark "Not confirmed yet" and say Reeve
//!   does not use them for prices, dates or money.
//! - Edit, delete and confirm are offered only to the owner or a manager. A staff member or a
//!   viewer reads the list and gets no actions. The change itself is made through `MemoryFacts`,
//!   which writes its receipt first; this view changes nothing.
//! - A note is text from the owner, a file or a message. It is shown as written, one line, and is
//!   never read as an instruction.
//! - At most [`MAX_SHOWN`] notes are shown, with a count of the rest.
//! - One question at most: "Is this right?" for the first note that waits, 4 options, one
//!   recommendation.

use crate::memory_facts::{FactSource, MemoryFact, MemoryFacts, MAX_SENTENCE_CHARS};
use crate::p2_defs::Choice;
use crate::role::Role;
use reeve_verify::Lang;
use serde::{Deserialize, Serialize};

/// How many notes one screen shows.
pub const MAX_SHOWN: usize = 50;

/// What the owner may do with one note.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryAction {
    Confirm,
    Edit,
    Delete,
}

/// One note as the view reads it. `source` and `date` may be missing in data that came from an
/// older store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawFact {
    pub id: String,
    pub sentence: String,
    pub source: Option<FactSource>,
    pub date: Option<String>,
    pub confirmed: bool,
}

impl From<&MemoryFact> for RawFact {
    fn from(f: &MemoryFact) -> Self {
        RawFact {
            id: f.id.clone(),
            sentence: f.sentence.clone(),
            source: Some(f.source),
            date: Some(f.date.clone()),
            confirmed: f.confirmed,
        }
    }
}

/// One line of the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryRow {
    pub id: String,
    pub sentence: String,
    pub source: String,
    pub date: String,
    pub confirmed: bool,
    /// "Confirmed" or "Not confirmed yet", in the view's language.
    pub mark: String,
    /// Why an unconfirmed note is not used. Empty for a confirmed note.
    pub note: String,
    pub actions: Vec<MemoryAction>,
}

/// The one question, about the first note that waits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryPrompt {
    pub fact_id: String,
    pub question: String,
    pub options: Vec<Choice>,
}

/// Why no view was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryBlock {
    /// The owner scope is empty.
    NoOwner,
    /// The list belongs to another owner.
    OtherOwner,
}

impl MemoryBlock {
    /// What the owner reads. It names no other owner.
    pub fn owner_message(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (MemoryBlock::NoOwner, Lang::English) => {
                "What Reeve knows cannot be shown yet. Sign in first."
            }
            (MemoryBlock::NoOwner, Lang::Indonesian) => {
                "Catatan Reeve belum bisa ditampilkan. Masuk dulu."
            }
            (MemoryBlock::OtherOwner, Lang::English) => {
                "These notes are not shown, because they are not yours."
            }
            (MemoryBlock::OtherOwner, Lang::Indonesian) => {
                "Catatan ini tidak ditampilkan, karena bukan milik Anda."
            }
        }
    }
}

/// What the owner sees.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryView {
    #[serde(skip, default = "default_lang")]
    pub lang: Lang,
    pub title: String,
    /// Set when the list is empty.
    pub empty_note: Option<String>,
    pub rows: Vec<MemoryRow>,
    /// Notes beyond [`MAX_SHOWN`].
    pub more: usize,
    pub waiting: usize,
    pub prompt: Option<MemoryPrompt>,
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

/// One line, no control characters, no longer than a note can be.
fn one_line(text: &str) -> String {
    let flat: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    flat.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(MAX_SENTENCE_CHARS)
        .collect()
}

fn mark(lang: Lang, confirmed: bool) -> &'static str {
    if confirmed {
        pick(lang, "Confirmed", "Sudah dikonfirmasi")
    } else {
        pick(lang, "Not confirmed yet", "Belum dikonfirmasi")
    }
}

fn row(lang: Lang, may_change: bool, f: &RawFact) -> MemoryRow {
    // A note with no source cannot be called confirmed.
    let confirmed = f.confirmed && f.source.is_some();
    let source = match f.source {
        Some(s) => s.label(lang).to_string(),
        None => pick(lang, "Source not recorded", "Sumber tidak tercatat").to_string(),
    };
    let date = match &f.date {
        Some(d) if !d.trim().is_empty() => one_line(d),
        _ => pick(lang, "Date not recorded", "Tanggal tidak tercatat").to_string(),
    };
    let note = if confirmed {
        String::new()
    } else {
        pick(
            lang,
            "Reeve does not use this for prices, dates or money until you confirm it.",
            "Reeve tidak memakai ini untuk harga, tanggal, atau uang sampai Anda konfirmasi.",
        )
        .to_string()
    };
    let actions = match (may_change, confirmed) {
        (false, _) => Vec::new(),
        (true, true) => vec![MemoryAction::Edit, MemoryAction::Delete],
        (true, false) => vec![
            MemoryAction::Confirm,
            MemoryAction::Edit,
            MemoryAction::Delete,
        ],
    };
    MemoryRow {
        id: f.id.clone(),
        sentence: one_line(&f.sentence),
        source,
        date,
        confirmed,
        mark: mark(lang, confirmed).to_string(),
        note,
        actions,
    }
}

fn prompt(lang: Lang, first: &MemoryRow) -> MemoryPrompt {
    let question = match lang {
        Lang::English => format!("Is this right? \"{}\"", first.sentence),
        Lang::Indonesian => format!("Apakah ini benar? \"{}\"", first.sentence),
    };
    // Leaving it alone changes nothing, so it is the recommended answer.
    let labels = [
        (pick(lang, "Yes, it is right", "Ya, benar"), false),
        (pick(lang, "Fix it", "Perbaiki"), false),
        (pick(lang, "Delete it", "Hapus"), false),
        (pick(lang, "Leave it for now", "Biarkan dulu"), true),
    ];
    MemoryPrompt {
        fact_id: first.id.clone(),
        question,
        options: labels
            .map(|(label, recommended)| Choice {
                label: label.to_string(),
                recommended,
            })
            .to_vec(),
    }
}

/// Builds the view from raw notes. Notes that wait come first; inside each group the order of the
/// input is kept.
pub fn build_rows(lang: Lang, role: Role, facts: &[RawFact]) -> MemoryView {
    let may_change = role.may_decide();
    let mut rows: Vec<MemoryRow> = facts.iter().map(|f| row(lang, may_change, f)).collect();
    rows.sort_by_key(|r| r.confirmed);
    let waiting = rows.iter().filter(|r| !r.confirmed).count();
    let more = rows.len().saturating_sub(MAX_SHOWN);
    rows.truncate(MAX_SHOWN);
    let prompt = (may_change && waiting > 0)
        .then(|| rows.first().map(|first| prompt(lang, first)))
        .flatten();
    let empty_note = facts.is_empty().then(|| {
        pick(
            lang,
            "Reeve does not know anything about your business yet. Tell it, or add a file, and it will appear here for you to check.",
            "Reeve belum tahu apa-apa tentang usaha Anda. Beri tahu, atau tambahkan file, lalu catatannya muncul di sini untuk Anda periksa.",
        )
        .to_string()
    });
    MemoryView {
        lang,
        title: pick(lang, "What Reeve knows", "Yang Reeve ketahui").to_string(),
        empty_note,
        rows,
        more,
        waiting,
        prompt,
    }
}

/// Builds the owner's view. `list_owner` is whose list this is.
pub fn build(
    owner: &str,
    list_owner: &str,
    lang: Lang,
    role: Role,
    facts: &MemoryFacts,
) -> Result<MemoryView, MemoryBlock> {
    if owner.trim().is_empty() {
        return Err(MemoryBlock::NoOwner);
    }
    if owner != list_owner {
        return Err(MemoryBlock::OtherOwner);
    }
    let raw: Vec<RawFact> = facts.list().iter().map(RawFact::from).collect();
    Ok(build_rows(lang, role, &raw))
}

impl MemoryView {
    /// The words an owner reads, one block per note. The notes themselves are the owner's own
    /// data; [`crate::web_contract`] checks only the words Reeve adds around them.
    pub fn text(&self) -> String {
        let mut out = vec![self.title.clone()];
        if let Some(e) = &self.empty_note {
            out.push(e.clone());
        }
        for r in &self.rows {
            out.push(format!(
                "{} | {} | {} | {}",
                r.sentence, r.source, r.date, r.mark
            ));
            if !r.note.is_empty() {
                out.push(r.note.clone());
            }
        }
        if self.more > 0 {
            out.push(match self.lang {
                Lang::English => format!("{} more notes are not shown.", self.more),
                Lang::Indonesian => format!("{} catatan lain tidak ditampilkan.", self.more),
            });
        }
        if let Some(p) = &self.prompt {
            out.push(p.question.clone());
            out.extend(p.options.iter().map(|o| o.label.clone()));
        }
        out.join("\n")
    }

    /// Only the words Reeve writes: no note text. Used by the web contract word check.
    pub fn reeve_words(&self) -> String {
        let mut out = vec![self.title.clone()];
        if let Some(e) = &self.empty_note {
            out.push(e.clone());
        }
        for r in &self.rows {
            out.extend([r.source.clone(), r.date.clone(), r.mark.clone()]);
            if !r.note.is_empty() {
                out.push(r.note.clone());
            }
        }
        if let Some(p) = &self.prompt {
            out.extend(p.options.iter().map(|o| o.label.clone()));
        }
        out.join("\n")
    }
}
