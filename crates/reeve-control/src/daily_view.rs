//! T-UX-900: the data behind the owner's daily view (F-UX-01, SEQ-UX-01, BP-1).
//!
//! One owner's day in plain business words: decisions waiting for them, what happened lately, what
//! went wrong, and the money figure. English and Indonesian. This is a view model only: no screen,
//! no framework (rendering waits for D-07), no clock (the caller passes `now`), no network, no model.
//!
//! Rules:
//! - Strictly one owner. The builder takes an owner scope; every input item carries its owner, and
//!   one item of another owner refuses the whole view ([`DailyBlock::OtherOwner`]). Nothing is
//!   filtered out silently, because a mixed list means a bug upstream that must be seen.
//! - Decisions are the held cards from [`crate::p2_card`]. A card whose question already closed
//!   (`deadline <= now`) is left out: the default for a closed question is that nothing was approved
//!   or sent.
//! - Failures are stopped or missed automations and failed runs. A failed run is shown once, under
//!   "needs attention", not again under activity.
//! - A money figure that is missing or stale reads "unavailable", never zero.
//! - The order never depends on the input order.
//!
//! Example (English): `Needs your decision: Approve the rent reminder?` then `Balance: Rp1,500,000`.

use crate::clarify::explain_label;
use crate::cost_card::rupiah;
use crate::history::{describe, HistoryLine, Nouns, RunKind, RunRecord};
use crate::p2_card::P2Card;
use crate::p2_defs::{Choice, JARGON};
use reeve_verify::Lang;
use reeve_workflow::copy::{contains_jargon, Locale};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;

/// Words an owner should never read in this view, in either language.
pub(crate) const INTERNAL: [&str; 7] = [
    "audit", "builder", "hash", "ledger", "receipt", "sandbox", "agent",
];

/// How many activity lines the day shows.
pub const MAX_ACTIVITY: usize = 5;

/// One input item and the owner it belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Owned<T> {
    pub owner: String,
    pub item: T,
}

impl<T> Owned<T> {
    pub fn new(owner: &str, item: T) -> Owned<T> {
        Owned {
            owner: owner.to_string(),
            item,
        }
    }
}

/// What went wrong with one automation, in the cases the daily view names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProblemKind {
    /// It stopped after repeated failed checks and waits for the owner.
    Stopped,
    /// It missed this many scheduled times and nothing was sent for them.
    Missed(u32),
    /// This many messages to the customer in `subject` were not sent: they asked us to stop
    /// ([`crate::contact_stop::stopped_messages`]).
    CustomerStop(u32),
}

/// A problem with one automation, by the name the owner gave it ("Rent reminders").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub subject: String,
    pub kind: ProblemKind,
}

/// The money figure the owner sees. `None` means it could not be read at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Money {
    /// Whole rupiah.
    pub balance: Option<u64>,
    /// The figure is older than the caller accepts.
    pub stale: bool,
}

/// Everything the view is built from.
#[derive(Debug, Clone, Copy)]
pub struct DailyInput<'a> {
    /// The owner this view is for.
    pub owner: &'a str,
    pub lang: Lang,
    /// Unix seconds, when the caller has a clock.
    pub now: Option<u64>,
    /// What the owner calls the people reminded.
    pub nouns: &'a Nouns,
    pub decisions: &'a [Owned<P2Card>],
    pub activity: &'a [Owned<RunRecord>],
    pub problems: &'a [Owned<Problem>],
    pub money: Option<&'a Owned<Money>>,
}

/// Why no view was made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DailyBlock {
    /// The owner scope is empty.
    NoOwner,
    /// An item belongs to another owner.
    OtherOwner,
    /// A decision card is in another language than the view.
    WrongLanguage,
}

impl DailyBlock {
    /// What the owner reads. It names no other owner and no item.
    pub fn owner_message(&self, lang: Lang) -> &'static str {
        match (self, lang) {
            (DailyBlock::NoOwner, Lang::English) => "Your day cannot be shown yet. Sign in first.",
            (DailyBlock::NoOwner, Lang::Indonesian) => {
                "Hari Anda belum bisa ditampilkan. Masuk dulu."
            }
            (DailyBlock::OtherOwner, Lang::English) => {
                "Your day is not shown, because some of the information is not yours. Nothing was approved or sent."
            }
            (DailyBlock::OtherOwner, Lang::Indonesian) => {
                "Hari Anda tidak ditampilkan, karena sebagian informasi bukan milik Anda. Tidak ada yang disetujui atau dikirim."
            }
            (DailyBlock::WrongLanguage, Lang::English) => {
                "Your day is not shown, because a decision is in another language."
            }
            (DailyBlock::WrongLanguage, Lang::Indonesian) => {
                "Hari Anda tidak ditampilkan, karena satu keputusan memakai bahasa lain."
            }
        }
    }
}

/// One decision waiting for the owner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionLine {
    /// The version the decision is for, to open its card.
    pub version_hash: String,
    pub question: String,
    /// The first line of what it does.
    pub summary: String,
    /// Unix seconds when the question closes.
    pub deadline: u64,
    /// The passkey button works now.
    pub can_approve: bool,
}

/// One line of something that went wrong.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttentionLine {
    pub text: String,
    /// A link to the proof of a failed run. `None` for a stopped or missed automation.
    pub receipt_link: Option<String>,
}

/// The daily view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyView {
    pub owner: String,
    pub lang: Lang,
    pub title: String,
    /// One line that sums the day up.
    pub summary_line: String,
    pub decisions: Vec<DecisionLine>,
    /// Newest first, at most [`MAX_ACTIVITY`].
    pub activity: Vec<HistoryLine>,
    pub attention: Vec<AttentionLine>,
    /// The money line. Never zero for a missing or stale figure.
    pub money_line: String,
    /// "Review today's decisions?", only when a decision waits.
    pub prompt: Option<Prompt>,
    /// What happens when nobody answers.
    pub default_line: String,
}

/// The one question the view asks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Prompt {
    pub question: String,
    pub options: Vec<Choice>,
}

fn locale(lang: Lang) -> Locale {
    match lang {
        Lang::English => Locale::En,
        Lang::Indonesian => Locale::Id,
    }
}

fn pick<'a>(lang: Lang, en: &'a str, id: &'a str) -> &'a str {
    match lang {
        Lang::English => en,
        Lang::Indonesian => id,
    }
}

/// The heading of each part, for the screen that renders the view.
pub fn headings(lang: Lang) -> [&'static str; 4] {
    match lang {
        Lang::English => [
            "Needs your decision",
            "Recent activity",
            "Needs attention",
            "Money",
        ],
        Lang::Indonesian => [
            "Perlu keputusan Anda",
            "Aktivitas terbaru",
            "Perlu perhatian",
            "Uang",
        ],
    }
}

fn money_line(lang: Lang, money: Option<&Money>) -> String {
    let label = pick(lang, "Balance", "Saldo");
    match money {
        Some(Money {
            balance: Some(b),
            stale: false,
        }) => format!("{label}: {}", rupiah(*b, lang)),
        _ => format!(
            "{label}: {}",
            pick(lang, "unavailable right now", "tidak tersedia saat ini")
        ),
    }
}

fn problem_text(lang: Lang, p: &Problem) -> String {
    match (&p.kind, lang) {
        (ProblemKind::Stopped, Lang::English) => format!(
            "{} stopped after repeated problems. Nothing more is sent until you decide",
            p.subject
        ),
        (ProblemKind::Stopped, Lang::Indonesian) => format!(
            "{} berhenti setelah beberapa kali bermasalah. Tidak ada yang dikirim sampai Anda memutuskan",
            p.subject
        ),
        (ProblemKind::Missed(n), Lang::English) => format!(
            "{} missed {n} scheduled {}. Nothing was sent for {}",
            p.subject,
            if *n == 1 { "time" } else { "times" },
            if *n == 1 { "it" } else { "them" }
        ),
        (ProblemKind::Missed(n), Lang::Indonesian) => format!(
            "{} melewatkan {n} jadwal. Tidak ada yang dikirim untuk jadwal itu",
            p.subject
        ),
        (ProblemKind::CustomerStop(n), Lang::English) => format!(
            "{}: {n} {} not sent. The customer asked us to stop",
            p.subject,
            if *n == 1 { "message was" } else { "messages were" }
        ),
        (ProblemKind::CustomerStop(n), Lang::Indonesian) => format!(
            "{}: {n} pesan tidak dikirim. Pelanggan meminta kami berhenti mengirim pesan",
            p.subject
        ),
    }
}

fn summary_line(lang: Lang, decisions: usize, attention: usize) -> String {
    if decisions == 0 && attention == 0 {
        return pick(
            lang,
            "Nothing needs you today.",
            "Hari ini tidak ada yang perlu Anda urus.",
        )
        .to_string();
    }
    let d = match (lang, decisions) {
        (_, 0) => None,
        (Lang::English, 1) => Some("1 decision is waiting".to_string()),
        (Lang::English, n) => Some(format!("{n} decisions are waiting")),
        (Lang::Indonesian, n) => Some(format!("{n} keputusan menunggu")),
    };
    let a = match (lang, attention) {
        (_, 0) => None,
        (Lang::English, 1) => Some("1 thing needs attention".to_string()),
        (Lang::English, n) => Some(format!("{n} things need attention")),
        (Lang::Indonesian, n) => Some(format!("{n} hal perlu perhatian")),
    };
    let parts: Vec<String> = [d, a].into_iter().flatten().collect();
    format!("{}.", parts.join(", "))
}

fn prompt(lang: Lang) -> Prompt {
    let c = |label: &str, recommended: bool| Choice {
        label: label.to_string(),
        recommended,
    };
    Prompt {
        question: pick(
            lang,
            "Review today's decisions?",
            "Tinjau keputusan hari ini?",
        )
        .to_string(),
        options: vec![
            c(pick(lang, "Review decisions", "Tinjau keputusan"), true),
            c(pick(lang, "Not now", "Nanti dulu"), false),
            c(explain_label(lang), false),
        ],
    }
}

fn default_line(lang: Lang) -> String {
    pick(
        lang,
        "If you do not answer, nothing is approved or sent.",
        "Jika Anda tidak menjawab, tidak ada yang disetujui atau dikirim.",
    )
    .to_string()
}

/// Make the view for one owner.
///
/// Refuses ([`DailyBlock`]) when the scope is empty, when any item belongs to another owner, or when
/// a decision card is in another language than the view.
pub fn build(input: DailyInput<'_>) -> Result<DailyView, DailyBlock> {
    let owner = input.owner.trim();
    if owner.is_empty() {
        return Err(DailyBlock::NoOwner);
    }
    let mine = |o: &str| o == owner;
    let all_mine = input.decisions.iter().all(|d| mine(&d.owner))
        && input.activity.iter().all(|a| mine(&a.owner))
        && input.problems.iter().all(|p| mine(&p.owner))
        && input.money.is_none_or(|m| mine(&m.owner));
    if !all_mine {
        return Err(DailyBlock::OtherOwner);
    }
    if input.decisions.iter().any(|d| d.item.lang != input.lang) {
        return Err(DailyBlock::WrongLanguage);
    }
    let lang = input.lang;
    let loc = locale(lang);

    // Decisions: soonest deadline first, then by version, so the order is the same for any input order.
    let mut cards: Vec<&P2Card> = input
        .decisions
        .iter()
        .map(|d| &d.item)
        .filter(|c| !input.now.is_some_and(|n| c.deadline <= n))
        .collect();
    cards.sort_by(|a, b| {
        (a.deadline, &a.version_hash, &a.question).cmp(&(b.deadline, &b.version_hash, &b.question))
    });
    let decisions: Vec<DecisionLine> = cards
        .into_iter()
        .map(|c| DecisionLine {
            version_hash: c.version_hash.clone(),
            question: c.question.clone(),
            summary: c.summary.first().cloned().unwrap_or_default(),
            deadline: c.deadline,
            can_approve: c.passkey_enabled(),
        })
        .collect();

    // Activity: failed runs go to "needs attention", every other kind is activity, newest first.
    let mut runs: Vec<&RunRecord> = input.activity.iter().map(|a| &a.item).collect();
    runs.sort_by(|a, b| {
        (Reverse(&a.at), &a.run_id, &a.receipt_hash).cmp(&(
            Reverse(&b.at),
            &b.run_id,
            &b.receipt_hash,
        ))
    });
    let activity: Vec<HistoryLine> = runs
        .iter()
        .filter(|r| r.kind != RunKind::Failed)
        .take(MAX_ACTIVITY)
        .map(|r| describe(r, input.nouns, loc))
        .collect();

    // Attention: stopped first, then missed, then failed runs (newest first).
    let mut problems: Vec<&Problem> = input.problems.iter().map(|p| &p.item).collect();
    problems.sort_by(|a, b| {
        let rank = |p: &Problem| u8::from(!matches!(p.kind, ProblemKind::Stopped));
        (rank(a), &a.subject, kind_key(&a.kind)).cmp(&(rank(b), &b.subject, kind_key(&b.kind)))
    });
    let mut attention: Vec<AttentionLine> = problems
        .iter()
        .map(|p| AttentionLine {
            text: problem_text(lang, p),
            receipt_link: None,
        })
        .collect();
    attention.extend(runs.iter().filter(|r| r.kind == RunKind::Failed).map(|r| {
        let line = describe(r, input.nouns, loc);
        AttentionLine {
            text: line.text,
            receipt_link: Some(line.receipt_link),
        }
    }));

    Ok(DailyView {
        owner: owner.to_string(),
        lang,
        title: pick(lang, "Your day", "Hari Anda").to_string(),
        summary_line: summary_line(lang, decisions.len(), attention.len()),
        prompt: if decisions.is_empty() {
            None
        } else {
            Some(prompt(lang))
        },
        decisions,
        activity,
        attention,
        money_line: money_line(lang, input.money.map(|m| &m.item)),
        default_line: default_line(lang),
    })
}

fn kind_key(k: &ProblemKind) -> u32 {
    match k {
        ProblemKind::Stopped => 0,
        ProblemKind::Missed(n) | ProblemKind::CustomerStop(n) => *n,
    }
}

impl DailyView {
    /// The words of the view in one text, for tests and for one place to read it. Links are not words.
    pub fn text(&self) -> String {
        let mut out = vec![self.title.clone(), self.summary_line.clone()];
        out.extend(
            self.decisions
                .iter()
                .flat_map(|d| [d.question.clone(), d.summary.clone()]),
        );
        out.extend(self.activity.iter().map(|a| a.text.clone()));
        out.extend(self.attention.iter().map(|a| a.text.clone()));
        out.push(self.money_line.clone());
        if let Some(p) = &self.prompt {
            out.push(p.question.clone());
            out.extend(p.options.iter().map(|o| o.label.clone()));
        }
        out.push(self.default_line.clone());
        out.join("\n")
    }
}

/// Problems with a finished view. An empty list means it is fit to show.
pub fn check_view(view: &DailyView) -> Vec<String> {
    let mut bad = Vec::new();
    for (name, lines) in [
        ("title", vec![&view.title]),
        ("summary line", vec![&view.summary_line]),
        ("money line", vec![&view.money_line]),
        ("default line", vec![&view.default_line]),
    ] {
        if lines.iter().any(|l| l.trim().is_empty()) {
            bad.push(format!("the {name} is blank"));
        }
    }
    if view.decisions.iter().any(|d| d.question.trim().is_empty()) {
        bad.push("a decision has no question".to_string());
    }
    if view.activity.iter().any(|a| a.text.trim().is_empty())
        || view.attention.iter().any(|a| a.text.trim().is_empty())
    {
        bad.push("a line is blank".to_string());
    }
    match (&view.prompt, view.decisions.is_empty()) {
        (None, false) => bad.push("decisions wait but there is no question".to_string()),
        (Some(_), true) => bad.push("there is a question but no decision waits".to_string()),
        (Some(p), false) => {
            if !(2..=4).contains(&p.options.len())
                || p.options.iter().filter(|o| o.recommended).count() != 1
            {
                bad.push(
                    "the question needs 2 to 4 options and exactly one recommended".to_string(),
                );
            }
            if !p
                .options
                .iter()
                .any(|o| o.label == explain_label(view.lang))
            {
                bad.push("the question needs an Explain first option".to_string());
            }
        }
        (None, true) => {}
    }
    if view.money_line.contains("Rp0") && view.money_line.contains("unavailable") {
        bad.push("a missing figure must not read as zero".to_string());
    }
    if let Some(word) = contains_jargon(&view.text()) {
        bad.push(format!("technical word: {word}"));
    }
    let lower = view.text().to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).collect();
    for w in INTERNAL.iter().chain(JARGON.iter()) {
        if words.contains(w) {
            bad.push(format!("internal or technical word: {w}"));
        }
    }
    bad
}
