//! The held approval card for one audited version (T-CT-802, BP-11.2.2.2, F-CT-01, F-DC-03, SEQ-CT-01).
//!
//! When a version has been checked, Reeve holds it and shows ONE card the owner can answer in one
//! tap. The card is the P2 shape from `docs/06-design/principles.md`: a plain question, a summary of
//! what the version does, the proof it was checked, the cost, 2 to 4 options with exactly one
//! recommended, what happens when nobody answers, and what approving does and does not do.
//!
//! The card is built from parts that already exist and keeps each of them tied to the same version:
//!
//! - the summary ([`crate::version_summary`]), refused when it is for another version or was edited,
//! - the proof badge ([`crate::proof_badge`]), read from the saved check result in the history,
//! - the cost lines ([`crate::cost_card`]),
//! - the hold ([`crate::approval_hold`]), which must be open and inside its 24 hours.
//!
//! The passkey button is only on when every part is on the card and every part allows approval
//! ([`P2Card::passkey_enabled`]). A failed check or a cost above the cap still shows the card, so the
//! owner can read why, but the passkey stays off and "Not yet" is the recommended answer.
//!
//! Data and copy only, in English and Indonesian: no screen framework (decision D-07 is still open),
//! no network, no clock (the caller passes the time), no model.

use crate::approval_hold::{ApprovalHolds, HoldState, DEADLINE_SECS};
use crate::clarify::explain_label;
use crate::cost_card::{build as build_cost, CostBlock, CostInput};
use crate::p2_defs::{Choice, JARGON};
use crate::proof_badge::{badge, BadgeBlock};
use crate::version_summary::{Summary, SummaryError};
use reeve_receipts::Entry;
use reeve_verify::Lang;
use reeve_workflow::copy::contains_jargon;
use serde::{Deserialize, Serialize};

/// Words an owner should never read on this card, in either language.
const INTERNAL: [&str; 7] = [
    "audit", "builder", "hash", "ledger", "receipt", "sandbox", "agent",
];

/// Everything the card is built from.
#[derive(Debug, Clone, Copy)]
pub struct P2Input<'a> {
    /// The version the owner is asked about.
    pub version_hash: &'a str,
    /// The summary made for that version.
    pub summary: &'a Summary,
    /// The history that holds the saved check result.
    pub entries: &'a [Entry],
    /// How many mistakes the checker planted in the run.
    pub planted: u32,
    pub cost: CostInput,
    pub holds: &'a ApprovalHolds,
    /// Unix seconds now. `None` means the clock is not available.
    pub now: Option<u64>,
    pub lang: Lang,
}

/// Why no card was made. Nothing is shown to approve.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum P2Block {
    /// This version is not on hold, so there is nothing to approve.
    NotHeld,
    /// The hold is no longer open: already answered, parked or replaced.
    NotOpen(HoldState),
    /// The 24 hours are over.
    PastDeadline,
    /// The clock is not available.
    NoClock,
    /// The card on screen is for another version.
    Stale,
    /// The parts are not all in the same language.
    MixedLanguage,
    Summary(SummaryError),
    Badge(BadgeBlock),
    Cost(CostBlock),
}

impl P2Block {
    /// What the owner reads, in plain words.
    pub fn owner_message(&self, lang: Lang) -> &'static str {
        match (self, lang) {
            (P2Block::Summary(e), _) => e.owner_message(lang),
            (P2Block::Badge(e), _) => e.owner_message(lang),
            (P2Block::Cost(e), _) => e.owner_message(lang),
            (P2Block::Stale, Lang::English) => {
                "This card is for an older version. Reeve is making a new one."
            }
            (P2Block::Stale, Lang::Indonesian) => {
                "Kartu ini untuk versi yang lebih lama. Reeve sedang membuat yang baru."
            }
            (P2Block::NotOpen(HoldState::Approved), Lang::English) => {
                "You already approved this. Your first answer stands."
            }
            (P2Block::NotOpen(HoldState::Approved), Lang::Indonesian) => {
                "Anda sudah menyetujui ini. Jawaban pertama Anda yang berlaku."
            }
            (P2Block::NotOpen(_) | P2Block::PastDeadline, Lang::English) => {
                "This question is closed. Nothing runs from it."
            }
            (P2Block::NotOpen(_) | P2Block::PastDeadline, Lang::Indonesian) => {
                "Pertanyaan ini sudah ditutup. Tidak ada yang berjalan darinya."
            }
            (_, Lang::English) => "Reeve cannot show this card just now. Nothing was approved.",
            (_, Lang::Indonesian) => {
                "Reeve belum bisa menampilkan kartu ini. Tidak ada yang disetujui."
            }
        }
    }
}

/// The label of the passkey button.
pub fn approve_label(lang: Lang) -> &'static str {
    match lang {
        Lang::English => "Approve with passkey",
        Lang::Indonesian => "Setujui dengan passkey",
    }
}

pub fn wait_label(lang: Lang) -> &'static str {
    match lang {
        Lang::English => "Not yet",
        Lang::Indonesian => "Belum dulu",
    }
}

fn change_label(lang: Lang) -> &'static str {
    match lang {
        Lang::English => "Change it first",
        Lang::Indonesian => "Ubah dulu",
    }
}

/// The card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct P2Card {
    pub lang: Lang,
    /// The version the card is for.
    pub version_hash: String,
    /// One plain question.
    pub question: String,
    /// What the version does, what runs alone and what asks first.
    pub summary: Vec<String>,
    /// The proof that a separate checker looked at it.
    pub proof: Vec<String>,
    /// Estimated cost and the monthly cap.
    pub cost: Vec<String>,
    /// 2 to 4 options, exactly one recommended. The first is the passkey button.
    pub options: Vec<Choice>,
    /// What happens when nobody answers.
    pub default_line: String,
    /// What approving does and does not do, and what can be taken back.
    pub undo_line: String,
    /// Unix seconds when the question closes.
    pub deadline: u64,
    /// The check passed and the cost fits the cap. Set when the card is built.
    allowed: bool,
}

fn blank(lines: &[String]) -> bool {
    lines.is_empty() || lines.iter().any(|l| l.trim().is_empty())
}

impl P2Card {
    /// The words of the card in one text, for tests and for one place to read it.
    pub fn text(&self) -> String {
        let mut out = vec![self.question.clone()];
        out.extend(self.summary.iter().cloned());
        out.extend(self.proof.iter().cloned());
        out.extend(self.cost.iter().cloned());
        out.extend(self.options.iter().map(|o| o.label.clone()));
        out.push(self.default_line.clone());
        out.push(self.undo_line.clone());
        out.join("\n")
    }

    /// Every part of the P2 summary is on the card: question, summary, proof, cost, options, default
    /// and undo note. An empty or blank part is a missing part.
    pub fn all_fields_render(&self) -> bool {
        !self.question.trim().is_empty()
            && !blank(&self.summary)
            && !blank(&self.proof)
            && !blank(&self.cost)
            && (2..=4).contains(&self.options.len())
            && self.options.iter().all(|o| !o.label.trim().is_empty())
            && self.options.iter().filter(|o| o.recommended).count() == 1
            && self
                .options
                .iter()
                .any(|o| o.label == approve_label(self.lang))
            && !self.default_line.trim().is_empty()
            && !self.undo_line.trim().is_empty()
    }

    /// The passkey button works only when every field renders and the check and the cost both allow
    /// approval. Otherwise it stays off.
    pub fn passkey_enabled(&self) -> bool {
        self.allowed && self.all_fields_render()
    }

    /// Show the card again for the version now on screen. A card for another version is refused.
    pub fn show(&self, current_hash: &str) -> Result<&P2Card, P2Block> {
        if self.version_hash != current_hash {
            return Err(P2Block::Stale);
        }
        Ok(self)
    }
}

fn question(lang: Lang) -> String {
    match lang {
        Lang::English => "Turn on this version of your rules?".to_string(),
        Lang::Indonesian => "Aktifkan versi aturan ini?".to_string(),
    }
}

fn default_line(lang: Lang) -> String {
    let hours = DEADLINE_SECS / 3600;
    match lang {
        Lang::English => format!(
            "If you do not answer, nothing runs. After {hours} hours this version is declined and kept in your held list."
        ),
        Lang::Indonesian => format!(
            "Jika Anda tidak menjawab, tidak ada yang berjalan. Setelah {hours} jam versi ini ditolak dan disimpan di daftar tertahan."
        ),
    }
}

fn undo_line(lang: Lang) -> String {
    match lang {
        Lang::English => "Approving does not send anything by itself. Every reminder still waits for your OK, and you can say no to any of them.".to_string(),
        Lang::Indonesian => "Menyetujui tidak mengirim apa pun sendiri. Setiap pengingat tetap menunggu persetujuan Anda, dan Anda bisa menolak yang mana pun.".to_string(),
    }
}

fn summary_lines(s: &Summary) -> Vec<String> {
    vec![
        s.headline.clone(),
        format!("{}: {}", s.heading_alone, s.runs_alone.join(", ")),
        format!("{}: {}", s.heading_asks, s.asks_first.join(", ")),
    ]
}

/// Build the one held approval card for the audited version.
pub fn build(input: P2Input<'_>) -> Result<P2Card, P2Block> {
    let now = input.now.ok_or(P2Block::NoClock)?;
    let hold = input
        .holds
        .get(input.version_hash)
        .ok_or(P2Block::NotHeld)?;
    if hold.state != HoldState::Open {
        return Err(P2Block::NotOpen(hold.state));
    }
    if now >= hold.deadline {
        return Err(P2Block::PastDeadline);
    }
    if input.summary.lang != input.lang {
        return Err(P2Block::MixedLanguage);
    }
    let summary = input
        .summary
        .show(input.version_hash)
        .map_err(P2Block::Summary)?;
    let proof = badge(input.entries, input.version_hash, input.planted, input.lang)
        .map_err(P2Block::Badge)?;
    let cost = build_cost(input.cost, input.lang).map_err(P2Block::Cost)?;

    let allowed = proof.may_approve() && cost.may_approve();
    let lang = input.lang;
    let options = vec![
        Choice {
            label: approve_label(lang).to_string(),
            recommended: allowed,
        },
        Choice {
            label: wait_label(lang).to_string(),
            recommended: !allowed,
        },
        Choice {
            label: change_label(lang).to_string(),
            recommended: false,
        },
        Choice {
            label: explain_label(lang).to_string(),
            recommended: false,
        },
    ];
    Ok(P2Card {
        lang,
        version_hash: input.version_hash.to_string(),
        question: question(lang),
        summary: summary_lines(summary),
        proof: proof.text(),
        cost: vec![
            cost.heading.clone(),
            cost.cost_line.clone(),
            cost.cap_line.clone(),
            cost.note.clone(),
        ],
        options,
        default_line: default_line(lang),
        undo_line: undo_line(lang),
        deadline: hold.deadline,
        allowed,
    })
}

/// Problems with a finished card. An empty list means it is fit to show.
pub fn check_card(card: &P2Card) -> Vec<String> {
    let mut bad = Vec::new();
    for (name, lines) in [
        ("summary", &card.summary),
        ("proof", &card.proof),
        ("cost", &card.cost),
    ] {
        if blank(lines) {
            bad.push(format!("the {name} part is missing or blank"));
        }
    }
    if card.question.trim().is_empty() {
        bad.push("the question is empty".to_string());
    }
    if card.question.split_whitespace().count() > 20 || !card.question.trim_end().ends_with('?') {
        bad.push("the question must be one short question".to_string());
    }
    if !(2..=4).contains(&card.options.len()) {
        bad.push("the card needs 2 to 4 options".to_string());
    }
    if card.options.iter().filter(|o| o.recommended).count() != 1 {
        bad.push("exactly one option must be recommended".to_string());
    }
    if !card
        .options
        .iter()
        .any(|o| o.label == explain_label(card.lang))
    {
        bad.push("the card needs an Explain first option".to_string());
    }
    let approve = card
        .options
        .iter()
        .find(|o| o.label == approve_label(card.lang));
    match approve {
        None => bad.push("the card needs the passkey option".to_string()),
        Some(o) if o.recommended != card.allowed => {
            bad.push("the passkey option is recommended only when approval is allowed".to_string());
        }
        Some(_) => {}
    }
    if !card
        .default_line
        .contains(&(DEADLINE_SECS / 3600).to_string())
    {
        bad.push("the default line must say after how many hours it closes".to_string());
    }
    if card.default_line.trim().is_empty() {
        bad.push("the default line is empty".to_string());
    }
    if card.undo_line.trim().is_empty() {
        bad.push("the undo line is empty".to_string());
    }
    if let Some(word) = contains_jargon(&card.text()) {
        bad.push(format!("technical word: {word}"));
    }
    let lower = card.text().to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).collect();
    for w in INTERNAL.iter().chain(JARGON.iter()) {
        if words.contains(w) {
            bad.push(format!("internal or technical word: {w}"));
        }
    }
    bad
}
