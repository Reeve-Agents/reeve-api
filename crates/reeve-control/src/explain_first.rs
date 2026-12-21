//! T-DC-900: Explain first decision data (BP-1.5, F-DC-03, SEQ-DC-03).
//!
//! Prepares plain business context for an owner decision using the decision inbox
//! ([`crate::decision_inbox`]) and the held P2 card ([`crate::p2_card`]).
//!
//! Rules:
//! - Reading an explanation never settles a decision (`settled == false`) and never mutates the
//!   hold.
//! - Option count stays 2 to 4, with exactly one recommendation that is never "Explain first".
//! - Unavailable explanations or changed action versions fail closed and never grant approval.
//! - Library only: no screen framework (D-07 open), no network, no clock, no model calls.

use crate::approval_hold::{Hold, HoldState, DEADLINE_SECS};
use crate::clarify::explain_label;
use crate::decision_inbox::{DecisionInboxView, InboxAction, InboxItem, ItemStatus};
use crate::p2_card::{approve_label, P2Card};
use crate::p2_defs::{Choice, JARGON};
use crate::role::Role;
use reeve_verify::Lang;
use reeve_workflow::copy::contains_jargon;
use serde::{Deserialize, Serialize};

const INTERNAL: [&str; 7] = [
    "audit", "builder", "hash", "ledger", "receipt", "sandbox", "agent",
];

fn pick<'a>(lang: Lang, en: &'a str, id: &'a str) -> &'a str {
    match lang {
        Lang::English => en,
        Lang::Indonesian => id,
    }
}

/// Inputs for building Explain first decision data. All borrows are immutable.
#[derive(Debug, Clone, Copy)]
pub struct ExplainInput<'a> {
    pub inbox: &'a DecisionInboxView,
    pub version_hash: &'a str,
    pub card: Option<&'a P2Card>,
    pub hold: Option<&'a Hold>,
}

/// Why no explanation view could be built. Nothing is approved or settled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExplainBlock {
    NoOwner,
    NotFound,
    WrongLanguage,
    ActionChanged,
    Unavailable,
}

impl ExplainBlock {
    /// Plain-language owner message in English or Indonesian.
    pub fn owner_message(&self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Self::NoOwner, Lang::English) => {
                "This explanation cannot be shown yet. Sign in first."
            }
            (Self::NoOwner, Lang::Indonesian) => {
                "Penjelasan ini belum bisa ditampilkan. Masuk dulu."
            }
            (Self::NotFound, Lang::English) => {
                "This decision is no longer waiting in your inbox. Nothing was approved."
            }
            (Self::NotFound, Lang::Indonesian) => {
                "Keputusan ini tidak lagi menunggu di kotak Anda. Tidak ada yang disetujui."
            }
            (Self::WrongLanguage, Lang::English) => {
                "This explanation is not shown because the card uses another language."
            }
            (Self::WrongLanguage, Lang::Indonesian) => {
                "Penjelasan ini tidak ditampilkan karena kartunya memakai bahasa lain."
            }
            (Self::ActionChanged, Lang::English) => {
                "This action changed after it was held. The old approval cannot be used, and Reeve is preparing a new summary."
            }
            (Self::ActionChanged, Lang::Indonesian) => {
                "Tindakan ini berubah setelah ditahan. Persetujuan lama tidak bisa dipakai, dan Reeve sedang menyiapkan ringkasan baru."
            }
            (Self::Unavailable, Lang::English) => {
                "The explanation is unavailable right now. Nothing was approved, and you can ask your manager to explain."
            }
            (Self::Unavailable, Lang::Indonesian) => {
                "Penjelasan belum tersedia saat ini. Tidak ada yang disetujui, dan Anda bisa meminta manajer menjelaskan."
            }
        }
    }
}

/// F-DC-03 P2 prompt shown with the explanation so the owner returns to the unchanged choice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplainPrompt {
    pub question: String,
    pub options: Vec<Choice>,
    pub reason: String,
    pub impact: String,
    pub risk: String,
    pub cost: String,
    pub default_line: String,
    pub undo_line: String,
}

/// Plain-word explanation paired with the unchanged decision and hold snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplainFirstView {
    pub owner: String,
    pub role: Role,
    pub lang: Lang,
    pub rulebook_id: String,
    pub version_hash: String,
    pub status: ItemStatus,
    pub hold_state: HoldState,
    pub settled: bool,
    pub can_approve: bool,
    pub title: String,
    pub question: String,
    pub summary: String,
    pub context: Vec<String>,
    pub role_note: Option<String>,
    pub review_prompt: ExplainPrompt,
    pub decision_options: Vec<Choice>,
    pub default_line: String,
    pub undo_line: String,
}

fn default_hold_state(status: ItemStatus) -> HoldState {
    match status {
        ItemStatus::Held => HoldState::Open,
        ItemStatus::Declined => HoldState::Declined,
        ItemStatus::Expired => HoldState::Parked,
    }
}

fn default_line_for(lang: Lang, card: Option<&P2Card>) -> String {
    if let Some(c) = card {
        if !c.default_line.trim().is_empty() {
            return c.default_line.clone();
        }
    }
    let hours = DEADLINE_SECS / 3600;
    match lang {
        Lang::English => {
            format!("If you do not answer within {hours} hours, a held item is declined and nothing runs.")
        }
        Lang::Indonesian => {
            format!("Jika Anda tidak menjawab dalam {hours} jam, item tertahan ditolak dan tidak ada yang berjalan.")
        }
    }
}

fn explain_prompt(lang: Lang, default_line: &str) -> ExplainPrompt {
    let choice = |label: &str, recommended: bool| Choice {
        label: label.to_string(),
        recommended,
    };
    ExplainPrompt {
        question: pick(lang, "Review the explanation?", "Tinjau penjelasannya?").to_string(),
        options: vec![
            choice(
                pick(lang, "Back to the decision", "Kembali ke keputusan"),
                true,
            ),
            choice(
                pick(
                    lang,
                    "Ask the manager to explain",
                    "Minta manajer menjelaskan",
                ),
                false,
            ),
            choice(explain_label(lang), false),
        ],
        reason: pick(
            lang,
            "The explanation changes nothing, so the choice and its default are still yours.",
            "Penjelasan tidak mengubah apa pun, jadi pilihan dan aturan bawaannya tetap milik Anda.",
        )
        .to_string(),
        impact: pick(
            lang,
            "The decision waits while you read.",
            "Keputusan tetap menunggu saat Anda membaca.",
        )
        .to_string(),
        risk: pick(
            lang,
            "If the action changed meanwhile, the old approval cannot be used and a new summary is shown.",
            "Jika tindakan berubah sementara itu, persetujuan lama tidak bisa dipakai dan ringkasan baru ditampilkan.",
        )
        .to_string(),
        cost: pick(
            lang,
            "Rp0 for the stored explanation.",
            "Rp0 untuk penjelasan tersimpan.",
        )
        .to_string(),
        default_line: default_line.to_string(),
        undo_line: pick(
            lang,
            "Close the explanation at any time.",
            "Tutup penjelasan kapan saja.",
        )
        .to_string(),
    }
}

fn build_decision_options(
    role: Role,
    lang: Lang,
    item: &InboxItem,
    card: Option<&P2Card>,
    can_approve: bool,
) -> Vec<Choice> {
    if !role.may_decide() {
        return Vec::new();
    }
    if item.status == ItemStatus::Held {
        if let Some(c) = card {
            let approve = approve_label(lang);
            let mut opts = c.options.clone();
            if !can_approve {
                let mut picked_safe = false;
                for opt in &mut opts {
                    if opt.label == approve || opt.label == explain_label(lang) {
                        opt.recommended = false;
                    } else if !picked_safe {
                        opt.recommended = true;
                        picked_safe = true;
                    } else {
                        opt.recommended = false;
                    }
                }
            }
            return opts;
        }
    }
    let recommended_action = if can_approve && item.actions.contains(&InboxAction::Approve) {
        InboxAction::Approve
    } else if item.actions.contains(&InboxAction::RequestChange) {
        InboxAction::RequestChange
    } else if item.actions.contains(&InboxAction::RequestNewReview) {
        InboxAction::RequestNewReview
    } else {
        InboxAction::Decline
    };
    item.actions
        .iter()
        .map(|a| Choice {
            label: a.label(lang).to_string(),
            recommended: *a == recommended_action && *a != InboxAction::ExplainFirst,
        })
        .collect()
}

fn push_unique(lines: &mut Vec<String>, candidate: &str) {
    let trimmed = candidate.trim();
    if !trimmed.is_empty() && !lines.iter().any(|existing| existing == trimmed) {
        lines.push(trimmed.to_string());
    }
}

/// Build the Explain first view from an inbox item and optional P2 card without changing the hold.
pub fn build(input: ExplainInput<'_>) -> Result<ExplainFirstView, ExplainBlock> {
    if input.inbox.owner.trim().is_empty() {
        return Err(ExplainBlock::NoOwner);
    }
    let lang = input.inbox.lang;
    let item = input
        .inbox
        .all_items()
        .find(|i| i.version_hash == input.version_hash)
        .ok_or(ExplainBlock::NotFound)?;

    if let Some(hold) = input.hold {
        if hold.version_hash != item.version_hash || hold.rulebook_id != item.rulebook_id {
            return Err(ExplainBlock::ActionChanged);
        }
    }
    if let Some(card) = input.card {
        if card.lang != lang {
            return Err(ExplainBlock::WrongLanguage);
        }
        if card.show(&item.version_hash).is_err() {
            return Err(ExplainBlock::ActionChanged);
        }
        if !card.all_fields_render() {
            return Err(ExplainBlock::Unavailable);
        }
    }
    if item.question.trim().is_empty()
        || item.summary.trim().is_empty()
        || item.explain_first.trim().is_empty()
    {
        return Err(ExplainBlock::Unavailable);
    }

    let can_approve = item.status == ItemStatus::Held
        && item.can_approve
        && input.inbox.role.may_decide()
        && input.card.is_none_or(P2Card::passkey_enabled);

    let mut context = Vec::new();
    push_unique(&mut context, &item.explain_first);
    push_unique(&mut context, &item.status_note);
    if let Some(card) = input.card {
        for line in card.summary.iter().skip(1) {
            push_unique(&mut context, line);
        }
        for line in &card.proof {
            push_unique(&mut context, line);
        }
        for line in &card.cost {
            push_unique(&mut context, line);
        }
    }
    push_unique(&mut context, &item.impact);
    push_unique(&mut context, &item.risk);
    push_unique(&mut context, &item.cost);

    let default_line = default_line_for(lang, input.card);
    let undo_line = input
        .card
        .map(|c| c.undo_line.clone())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            pick(
                lang,
                "Closing this explanation changes nothing.",
                "Menutup penjelasan ini tidak mengubah apa pun.",
            )
            .to_string()
        });

    Ok(ExplainFirstView {
        owner: input.inbox.owner.clone(),
        role: input.inbox.role,
        lang,
        rulebook_id: item.rulebook_id.clone(),
        version_hash: item.version_hash.clone(),
        status: item.status,
        hold_state: input
            .hold
            .map_or_else(|| default_hold_state(item.status), |h| h.state),
        settled: false,
        can_approve,
        title: explain_label(lang).to_string(),
        question: input
            .card
            .map_or_else(|| item.question.clone(), |c| c.question.clone()),
        summary: item.summary.clone(),
        context,
        role_note: (!input.inbox.role.may_decide()).then(|| input.inbox.role.refusal(lang).into()),
        review_prompt: explain_prompt(lang, &default_line),
        decision_options: build_decision_options(
            input.inbox.role,
            lang,
            item,
            input.card,
            can_approve,
        ),
        default_line,
        undo_line,
    })
}

/// True when the hold record is byte-for-byte identical before and after Explain first.
pub fn hold_unchanged(before: &Hold, after: &Hold) -> bool {
    before == after
}

impl ExplainFirstView {
    /// All owner-visible text joined for jargon and internal-word checks.
    pub fn text(&self) -> String {
        let mut out = vec![
            self.title.clone(),
            self.question.clone(),
            self.summary.clone(),
        ];
        out.extend(self.context.iter().cloned());
        if let Some(note) = &self.role_note {
            out.push(note.clone());
        }
        out.extend([
            self.review_prompt.question.clone(),
            self.review_prompt.reason.clone(),
            self.review_prompt.impact.clone(),
            self.review_prompt.risk.clone(),
            self.review_prompt.cost.clone(),
            self.review_prompt.default_line.clone(),
            self.review_prompt.undo_line.clone(),
        ]);
        out.extend(self.review_prompt.options.iter().map(|o| o.label.clone()));
        out.extend(self.decision_options.iter().map(|o| o.label.clone()));
        out.push(self.default_line.clone());
        out.push(self.undo_line.clone());
        out.join("\n")
    }
}

fn check_options(options: &[Choice], explain: &str, where_name: &str, bad: &mut Vec<String>) {
    if !(2..=4).contains(&options.len()) || options.iter().any(|o| o.label.trim().is_empty()) {
        bad.push(format!("{where_name} must have 2 to 4 labelled options"));
    }
    if options.iter().filter(|o| o.recommended).count() != 1 {
        bad.push(format!("{where_name} must have exactly one recommendation"));
    }
    if !options.iter().any(|o| o.label == explain) {
        bad.push(format!("{where_name} must include Explain first"));
    }
    if options.iter().any(|o| o.label == explain && o.recommended) {
        bad.push(format!("{where_name} must never recommend Explain first"));
    }
}

/// Problems with an Explain first view. Empty means it is fit to show.
pub fn check_view(view: &ExplainFirstView) -> Vec<String> {
    let mut bad = Vec::new();
    if view.settled {
        bad.push("Explain first must never settle the decision".to_string());
    }
    for (name, val) in [
        ("owner", &view.owner),
        ("rulebook_id", &view.rulebook_id),
        ("version_hash", &view.version_hash),
        ("title", &view.title),
        ("question", &view.question),
        ("summary", &view.summary),
        ("default_line", &view.default_line),
        ("undo_line", &view.undo_line),
        ("prompt question", &view.review_prompt.question),
        ("prompt reason", &view.review_prompt.reason),
        ("prompt impact", &view.review_prompt.impact),
        ("prompt risk", &view.review_prompt.risk),
        ("prompt cost", &view.review_prompt.cost),
        ("prompt default", &view.review_prompt.default_line),
        ("prompt undo", &view.review_prompt.undo_line),
    ] {
        if val.trim().is_empty() {
            bad.push(format!("{name} is blank"));
        }
    }
    if view.context.is_empty() || view.context.iter().any(|c| c.trim().is_empty()) {
        bad.push("explanation context is empty".to_string());
    }
    if view.review_prompt.question.split_whitespace().count() > 20
        || !view.review_prompt.question.trim_end().ends_with('?')
    {
        bad.push("review prompt question must be one short question".to_string());
    }

    let explain = explain_label(view.lang);
    check_options(
        &view.review_prompt.options,
        explain,
        "review prompt",
        &mut bad,
    );
    if view.role.may_decide() {
        check_options(
            &view.decision_options,
            explain,
            "decision options",
            &mut bad,
        );
        let approve = approve_label(view.lang);
        if !view.can_approve
            && view
                .decision_options
                .iter()
                .any(|o| o.label == approve && o.recommended)
        {
            bad.push("disabled approve option must not be recommended".to_string());
        }
        if view.status != ItemStatus::Held
            && (view.can_approve || view.decision_options.iter().any(|o| o.label == approve))
        {
            bad.push("closed item must not expose approve".to_string());
        }
    } else if !view.decision_options.is_empty() || view.can_approve || view.role_note.is_none() {
        bad.push("staff or viewer must not receive decision options".to_string());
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
