//! The cost and monthly cap part of the approval card (T-CT-803, BP-12.2.1.3, F-CT-05, F-AG-07, BR-020).
//!
//! The owner sees one plain line for the estimated cost this month and one for the monthly cap, for
//! example "Rp0 of Rp0 monthly cap". Code and mock steps in INC-1 cost Rp0, and the cap is Rp0 too
//! (BR-020: no new spend without Hans's approval).
//!
//! The card is built from data, never from fixed text. [`build`] refuses to make a card when:
//!
//! - the cost field is missing ([`CostBlock::MissingEstimate`]),
//! - the cost was never measured ([`CostBlock::Unmeasured`]), so Reeve never shows a guess as a fact,
//! - the cap is missing ([`CostBlock::MissingCap`]), or
//! - a code or mock step claims a cost above Rp0 ([`CostBlock::CodeOrMockNotFree`]).
//!
//! A cost above the cap still gets a card, but it says so and [`CostCard::may_approve`] is false.
//!
//! Data and copy only, in English and Indonesian: no screen framework (decision D-07 is still open),
//! no network, no model.

use crate::p2_defs::JARGON;
use reeve_verify::Lang;

/// Words an owner should never read on this card, in either language.
const INTERNAL: [&str; 7] = [
    "audit", "builder", "hash", "ledger", "receipt", "sandbox", "agent",
];

/// What produces the cost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Plain code. Always free.
    Code,
    /// A test double. Always free.
    Mock,
    /// A paid model call. Needs a cap above Rp0.
    Model,
}

/// The cost of one version for one month.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Estimate {
    /// Measured in whole rupiah.
    Measured { rupiah: u64, source: Source },
    /// Nobody measured it yet.
    Unmeasured,
}

/// Everything the card needs. `None` means the field is missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CostInput {
    pub estimate: Option<Estimate>,
    /// The active monthly cap in whole rupiah. `Some(0)` is a real cap of Rp0.
    pub monthly_cap: Option<u64>,
}

impl CostInput {
    /// The INC-1 case: code or mock only, Rp0 of an Rp0 cap.
    pub fn free_code() -> CostInput {
        CostInput {
            estimate: Some(Estimate::Measured {
                rupiah: 0,
                source: Source::Code,
            }),
            monthly_cap: Some(0),
        }
    }
}

/// Why no card was made. Nothing is shown to approve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CostBlock {
    MissingEstimate,
    Unmeasured,
    MissingCap,
    CodeOrMockNotFree,
}

impl CostBlock {
    /// What the owner reads, in plain words.
    pub fn owner_message(&self, lang: Lang) -> &'static str {
        match (self, lang) {
            (CostBlock::CodeOrMockNotFree, Lang::English) => {
                "The cost does not add up, so there is nothing to approve yet. Reeve is checking it."
            }
            (CostBlock::CodeOrMockNotFree, Lang::Indonesian) => {
                "Biayanya tidak cocok, jadi belum ada yang bisa disetujui. Reeve sedang memeriksanya."
            }
            (CostBlock::MissingCap, Lang::English) => {
                "Your monthly cap is not set, so there is nothing to approve yet."
            }
            (CostBlock::MissingCap, Lang::Indonesian) => {
                "Batas bulanan Anda belum diatur, jadi belum ada yang bisa disetujui."
            }
            (_, Lang::English) => {
                "The cost is not known yet, so there is nothing to approve yet. Reeve is working it out."
            }
            (_, Lang::Indonesian) => {
                "Biayanya belum diketahui, jadi belum ada yang bisa disetujui. Reeve sedang menghitungnya."
            }
        }
    }
}

/// The cost lines of the approval card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostCard {
    pub lang: Lang,
    pub estimated: u64,
    pub cap: u64,
    pub heading: String,
    /// "Estimated cost this month: Rp0".
    pub cost_line: String,
    /// "Rp0 of Rp0 monthly cap".
    pub cap_line: String,
    pub note: String,
}

impl CostCard {
    /// The cost fits inside the cap.
    pub fn within_cap(&self) -> bool {
        self.estimated <= self.cap
    }

    /// Approving is only possible when the cost fits inside the cap. A raise of the cap is a
    /// question for Hans first (BR-020).
    pub fn may_approve(&self) -> bool {
        self.within_cap()
    }

    /// All the text of the card, for tests and for one place to read it.
    pub fn text(&self) -> String {
        format!(
            "{}\n{}\n{}\n{}",
            self.heading, self.cost_line, self.cap_line, self.note
        )
    }
}

/// Whole rupiah with the grouping each language reads: "Rp1.500.000" or "Rp1,500,000".
pub fn rupiah(amount: u64, lang: Lang) -> String {
    let sep = match lang {
        Lang::English => ',',
        Lang::Indonesian => '.',
    };
    let digits = amount.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(sep);
        }
        out.push(c);
    }
    format!("Rp{out}")
}

/// Make the card, or say why not. A missing or unmeasured cost never reaches the owner as a number.
pub fn build(input: CostInput, lang: Lang) -> Result<CostCard, CostBlock> {
    let estimate = input.estimate.ok_or(CostBlock::MissingEstimate)?;
    let (estimated, source) = match estimate {
        Estimate::Unmeasured => return Err(CostBlock::Unmeasured),
        Estimate::Measured { rupiah, source } => (rupiah, source),
    };
    let cap = input.monthly_cap.ok_or(CostBlock::MissingCap)?;
    if matches!(source, Source::Code | Source::Mock) && estimated != 0 {
        return Err(CostBlock::CodeOrMockNotFree);
    }
    let cost = rupiah(estimated, lang);
    let cap_text = rupiah(cap, lang);
    let within = estimated <= cap;
    let (heading, cost_line, cap_line) = match lang {
        Lang::English => (
            "What this costs".to_string(),
            format!("Estimated cost this month: {cost}"),
            format!("{cost} of {cap_text} monthly cap"),
        ),
        Lang::Indonesian => (
            "Biaya ini".to_string(),
            format!("Perkiraan biaya bulan ini: {cost}"),
            format!("{cost} dari batas bulanan {cap_text}"),
        ),
    };
    let note = match (lang, within, estimated) {
        (Lang::English, false, _) => {
            "This is above your monthly cap, so it will not run unless you raise the cap first."
        }
        (Lang::Indonesian, false, _) => {
            "Ini di atas batas bulanan Anda, jadi tidak akan jalan kecuali Anda menaikkan batasnya dulu."
        }
        (Lang::English, true, 0) => "Nothing here costs money. Reeve asks you before any spend.",
        (Lang::Indonesian, true, 0) => {
            "Tidak ada biaya di sini. Reeve bertanya dulu sebelum ada pengeluaran."
        }
        (Lang::English, true, _) => "This fits inside your cap. Reeve asks you before any spend.",
        (Lang::Indonesian, true, _) => {
            "Ini masih di dalam batas Anda. Reeve bertanya dulu sebelum ada pengeluaran."
        }
    }
    .to_string();
    Ok(CostCard {
        lang,
        estimated,
        cap,
        heading,
        cost_line,
        cap_line,
        note,
    })
}

/// Problems with a finished card. An empty list means the card is fit to show.
pub fn check_card(card: &CostCard) -> Vec<String> {
    let mut bad = Vec::new();
    let cost = rupiah(card.estimated, card.lang);
    let cap = rupiah(card.cap, card.lang);
    if !card.cost_line.contains(&cost) {
        bad.push("the cost line must show the estimated cost in rupiah".to_string());
    }
    if !card.cap_line.starts_with(&cost) || !card.cap_line.contains(&cap) {
        bad.push("the cap line must read cost of cap in rupiah".to_string());
    }
    let says_above = match card.lang {
        Lang::English => card.note.contains("above your monthly cap"),
        Lang::Indonesian => card.note.contains("di atas batas bulanan"),
    };
    if says_above == card.within_cap() {
        bad.push("the note must say so when the cost is above the cap".to_string());
    }
    for (name, text) in [
        ("heading", &card.heading),
        ("cost line", &card.cost_line),
        ("cap line", &card.cap_line),
        ("note", &card.note),
    ] {
        if text.trim().is_empty() {
            bad.push(format!("the {name} is empty"));
        }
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
