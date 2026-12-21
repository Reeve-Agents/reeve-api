//! T-UX-901: decision inbox view model (BP-1.5, F-UX-03, F-CT-07, SEQ-UX-03).
//!
//! Returns held, declined and expired items with only the safe actions available for each, in
//! plain business words (English and Indonesian). View model only: no screen, no framework
//! (rendering waits for D-07), no clock of its own, no network, no model calls.
//!
//! Expiry is modeled from hold data (`HoldState::Parked`, `HoldState::Open` at/past `deadline`,
//! or `deadline <= held_at`); T-CT-902 implements the 24-hour expiry transition itself.
//!
//! Rules:
//! - One owner scope: empty owner returns [`InboxBlock::NoOwner`]; any other owner's item refuses
//!   the whole view ([`InboxBlock::OtherOwner`]).
//! - Role access: `Owner` and `Manager` see all owner items and get safe decision actions; `Staff`
//!   see `StaffVisible` and `AllRoles`; `Viewer` sees only `AllRoles`. Neither `Staff` nor
//!   `Viewer` ever receives decision actions.
//! - Expired, declined, changed, failed-check and clockless items never show an approve action.

use crate::approval_hold::{Hold, HoldState, DEADLINE_SECS};
use crate::clarify::explain_label;
use crate::daily_view::{Owned, Prompt};
use crate::p2_card::{approve_label, P2Card};
use crate::p2_defs::{Choice, JARGON};
use crate::role::Role;
use reeve_verify::Lang;
use reeve_workflow::copy::contains_jargon;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;

const INTERNAL: [&str; 7] = [
    "audit", "builder", "hash", "ledger", "receipt", "sandbox", "agent",
];

fn pick<'a>(lang: Lang, en: &'a str, id: &'a str) -> &'a str {
    match lang {
        Lang::English => en,
        Lang::Indonesian => id,
    }
}

/// Who inside one owner's business may see a held item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessScope {
    #[default]
    OwnerAndManager,
    StaffVisible,
    AllRoles,
}

impl AccessScope {
    /// True when `role` is permitted to view an item with this visibility.
    pub fn allows_view(self, role: Role) -> bool {
        match role {
            Role::Owner | Role::Manager => true,
            Role::Staff => matches!(self, AccessScope::StaffVisible | AccessScope::AllRoles),
            Role::Viewer => matches!(self, AccessScope::AllRoles),
        }
    }
}

/// Synthetic or stored hold prepared for the decision inbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboxHold {
    pub hold: Hold,
    pub lang: Lang,
    pub question: String,
    pub summary: String,
    pub impact: String,
    pub risk: String,
    pub cost: String,
    pub explain_first: String,
    pub checks_passed: bool,
    /// True if the underlying item changed after being held.
    pub version_changed: bool,
    pub access: AccessScope,
}

impl InboxHold {
    /// Build an inbox input from a [`Hold`] and its audited [`P2Card`].
    pub fn from_card(hold: Hold, card: &P2Card, access: AccessScope) -> InboxHold {
        let lang = card.lang;
        let explain_first = if card.proof.is_empty() {
            pick(
                lang,
                "Reeve checks every rule before asking you to approve.",
                "Reeve memeriksa setiap aturan sebelum meminta persetujuan Anda.",
            )
            .to_string()
        } else {
            card.proof.join(" ")
        };
        let cost = card
            .cost
            .get(1)
            .or_else(|| card.cost.first())
            .cloned()
            .unwrap_or_default();
        InboxHold {
            lang,
            question: card.question.clone(),
            summary: card.summary.first().cloned().unwrap_or_default(),
            impact: card.undo_line.clone(),
            risk: card.default_line.clone(),
            cost,
            explain_first,
            checks_passed: card.passkey_enabled(),
            version_changed: card.version_hash != hold.version_hash,
            access,
            hold,
        }
    }
}

/// Input needed to build the decision inbox view model.
#[derive(Debug, Clone, Copy)]
pub struct InboxInput<'a> {
    pub owner: &'a str,
    pub role: Role,
    pub lang: Lang,
    /// Unix seconds when the caller has a clock; `None` withholds approval safely.
    pub now: Option<u64>,
    pub holds: &'a [Owned<InboxHold>],
}

/// Why no inbox view could be built.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InboxBlock {
    NoOwner,
    OtherOwner,
    WrongLanguage,
}

impl InboxBlock {
    pub fn owner_message(&self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Self::NoOwner, Lang::English) => "Your decision inbox cannot be shown yet. Sign in first.",
            (Self::NoOwner, Lang::Indonesian) => "Kotak keputusan Anda belum bisa ditampilkan. Masuk dulu.",
            (Self::OtherOwner, Lang::English) => "Your decision inbox is not shown, because some of the information is not yours. Nothing was approved or sent.",
            (Self::OtherOwner, Lang::Indonesian) => "Kotak keputusan Anda tidak ditampilkan, karena sebagian informasi bukan milik Anda. Tidak ada yang disetujui atau dikirim.",
            (Self::WrongLanguage, Lang::English) => "Your decision inbox is not shown, because an item is in another language.",
            (Self::WrongLanguage, Lang::Indonesian) => "Kotak keputusan Anda tidak ditampilkan, karena satu item memakai bahasa lain.",
        }
    }
}

/// Status of an item inside the decision inbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemStatus {
    Held,
    Declined,
    Expired,
}

impl ItemStatus {
    pub fn label(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Self::Held, Lang::English) => "Waiting for your decision",
            (Self::Held, Lang::Indonesian) => "Menunggu keputusan Anda",
            (Self::Declined, Lang::English) => "Declined",
            (Self::Declined, Lang::Indonesian) => "Ditolak",
            (Self::Expired, Lang::English) => "Expired after 24 hours",
            (Self::Expired, Lang::Indonesian) => "Kedaluwarsa setelah 24 jam",
        }
    }
}

/// Safe actions that may appear on an inbox item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InboxAction {
    Approve,
    Decline,
    RequestChange,
    RequestNewReview,
    ExplainFirst,
}

impl InboxAction {
    /// True for actions that change or initiate a decision; false for read-only explanation.
    pub fn is_decision(self) -> bool {
        !matches!(self, Self::ExplainFirst)
    }

    pub fn label(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Self::Approve, _) => approve_label(lang),
            (Self::Decline, Lang::English) => "Decline",
            (Self::Decline, Lang::Indonesian) => "Tolak",
            (Self::RequestChange, Lang::English) => "Change it first",
            (Self::RequestChange, Lang::Indonesian) => "Ubah dulu",
            (Self::RequestNewReview, Lang::English) => "Ask again",
            (Self::RequestNewReview, Lang::Indonesian) => "Minta lagi",
            (Self::ExplainFirst, _) => explain_label(lang),
        }
    }
}

/// One decision inbox entry ready for screen rendering.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InboxItem {
    pub rulebook_id: String,
    pub version_hash: String,
    pub status: ItemStatus,
    pub status_label: String,
    pub status_note: String,
    pub question: String,
    pub summary: String,
    pub impact: String,
    pub risk: String,
    pub cost: String,
    pub explain_first: String,
    pub held_at: u64,
    pub deadline: u64,
    pub can_approve: bool,
    pub actions: Vec<InboxAction>,
}

/// Complete decision inbox view model for one owner and role.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionInboxView {
    pub owner: String,
    pub role: Role,
    pub lang: Lang,
    pub now: Option<u64>,
    pub title: String,
    pub summary_line: String,
    pub role_note: Option<String>,
    pub held: Vec<InboxItem>,
    pub declined: Vec<InboxItem>,
    pub expired: Vec<InboxItem>,
    pub prompt: Option<Prompt>,
    pub default_line: String,
}

/// Section headings in English and Indonesian for the screen.
pub fn headings(lang: Lang) -> [&'static str; 3] {
    match lang {
        Lang::English => ["Needs your decision", "Declined", "Expired"],
        Lang::Indonesian => ["Perlu keputusan Anda", "Ditolak", "Kedaluwarsa"],
    }
}

fn classify(hold: &Hold, now: Option<u64>) -> Option<ItemStatus> {
    match hold.state {
        HoldState::Declined => Some(ItemStatus::Declined),
        HoldState::Parked => Some(ItemStatus::Expired),
        HoldState::Open => {
            if hold.deadline <= hold.held_at || now.is_some_and(|t| t >= hold.deadline) {
                Some(ItemStatus::Expired)
            } else {
                Some(ItemStatus::Held)
            }
        }
        HoldState::Approved | HoldState::ChangeRequested | HoldState::Replaced => None,
    }
}

fn safe_actions(
    role: Role,
    status: ItemStatus,
    item: &InboxHold,
    now: Option<u64>,
) -> Vec<InboxAction> {
    if !role.may_decide() {
        return vec![InboxAction::ExplainFirst];
    }
    match status {
        ItemStatus::Held => {
            let fields_ok = [
                &item.question,
                &item.summary,
                &item.impact,
                &item.risk,
                &item.cost,
                &item.explain_first,
            ]
            .iter()
            .all(|s| !s.trim().is_empty());
            let mut actions = Vec::new();
            if now.is_some_and(|t| t < item.hold.deadline)
                && item.checks_passed
                && !item.version_changed
                && fields_ok
            {
                actions.push(InboxAction::Approve);
            }
            actions.extend([
                InboxAction::Decline,
                InboxAction::RequestChange,
                InboxAction::ExplainFirst,
            ]);
            actions
        }
        ItemStatus::Declined | ItemStatus::Expired => {
            vec![InboxAction::RequestNewReview, InboxAction::ExplainFirst]
        }
    }
}

fn status_note(status: ItemStatus, item: &InboxHold, now: Option<u64>, lang: Lang) -> String {
    match status {
        ItemStatus::Held if item.version_changed => pick(
            lang,
            "This item changed after it was held, so the old approval cannot be used.",
            "Item ini berubah setelah ditahan, jadi persetujuan lama tidak bisa dipakai.",
        ),
        ItemStatus::Held if !item.checks_passed => pick(
            lang,
            "Checks or budget limits do not allow approval yet.",
            "Pemeriksaan atau batas anggaran belum mengizinkan persetujuan.",
        ),
        ItemStatus::Held if now.is_none() => pick(
            lang,
            "Current time is unavailable, so approval is paused safely.",
            "Waktu saat ini tidak tersedia, jadi persetujuan ditahan dengan aman.",
        ),
        ItemStatus::Held => pick(
            lang,
            "Waiting for your answer before the 24-hour deadline.",
            "Menunggu jawaban Anda sebelum batas waktu 24 jam.",
        ),
        ItemStatus::Declined => pick(
            lang,
            "Declined. Nothing went live. Start a new request if you want it again.",
            "Ditolak. Tidak ada yang berjalan. Mulai permintaan baru jika ingin lagi.",
        ),
        ItemStatus::Expired => pick(
            lang,
            "No answer within 24 hours, so it was declined and nothing went live.",
            "Tidak ada jawaban dalam 24 jam, jadi ditolak dan tidak ada yang berjalan.",
        ),
    }
    .to_string()
}

fn summary_line(lang: Lang, held: usize, declined: usize, expired: usize) -> String {
    if held == 0 && declined == 0 && expired == 0 {
        return pick(
            lang,
            "Nothing in your decision inbox.",
            "Tidak ada item di kotak keputusan Anda.",
        )
        .to_string();
    }
    match lang {
        Lang::English => format!(
            "{} waiting, {declined} declined, {expired} expired.",
            if held == 1 {
                "1".to_string()
            } else {
                held.to_string()
            }
        ),
        Lang::Indonesian => format!("{held} menunggu, {declined} ditolak, {expired} kedaluwarsa."),
    }
}

fn prompt(lang: Lang) -> Prompt {
    let c = |label: &str, recommended: bool| Choice {
        label: label.to_string(),
        recommended,
    };
    Prompt {
        question: pick(
            lang,
            "Review this held action?",
            "Tinjau tindakan tertahan ini?",
        )
        .to_string(),
        options: vec![
            c(pick(lang, "Review now", "Tinjau sekarang"), true),
            c(pick(lang, "Decline", "Tolak"), false),
            c(explain_label(lang), false),
        ],
    }
}

/// Build the decision inbox view for one owner and role.
pub fn build(input: InboxInput<'_>) -> Result<DecisionInboxView, InboxBlock> {
    let owner = input.owner.trim();
    if owner.is_empty() {
        return Err(InboxBlock::NoOwner);
    }
    if !input.holds.iter().all(|h| h.owner == owner) {
        return Err(InboxBlock::OtherOwner);
    }
    if input.holds.iter().any(|h| h.item.lang != input.lang) {
        return Err(InboxBlock::WrongLanguage);
    }

    let lang = input.lang;
    let (mut held, mut declined, mut expired) = (Vec::new(), Vec::new(), Vec::new());

    for entry in input.holds {
        let src = &entry.item;
        if !src.access.allows_view(input.role) {
            continue;
        }
        let Some(status) = classify(&src.hold, input.now) else {
            continue;
        };
        let actions = safe_actions(input.role, status, src, input.now);
        let item = InboxItem {
            rulebook_id: src.hold.rulebook_id.clone(),
            version_hash: src.hold.version_hash.clone(),
            status,
            status_label: status.label(lang).to_string(),
            status_note: status_note(status, src, input.now, lang),
            question: src.question.clone(),
            summary: src.summary.clone(),
            impact: src.impact.clone(),
            risk: src.risk.clone(),
            cost: src.cost.clone(),
            explain_first: src.explain_first.clone(),
            held_at: src.hold.held_at,
            deadline: src.hold.deadline,
            can_approve: actions.contains(&InboxAction::Approve),
            actions,
        };
        match status {
            ItemStatus::Held => held.push(item),
            ItemStatus::Declined => declined.push(item),
            ItemStatus::Expired => expired.push(item),
        }
    }

    held.sort_by(|a, b| {
        (
            a.deadline,
            a.held_at,
            &a.rulebook_id,
            &a.version_hash,
            &a.question,
        )
            .cmp(&(
                b.deadline,
                b.held_at,
                &b.rulebook_id,
                &b.version_hash,
                &b.question,
            ))
    });
    for list in [&mut declined, &mut expired] {
        list.sort_by(|a, b| {
            (
                Reverse(a.deadline),
                Reverse(a.held_at),
                &a.rulebook_id,
                &a.version_hash,
                &a.question,
            )
                .cmp(&(
                    Reverse(b.deadline),
                    Reverse(b.held_at),
                    &b.rulebook_id,
                    &b.version_hash,
                    &b.question,
                ))
        });
    }

    let hours = DEADLINE_SECS / 3600;
    let default_line = match lang {
        Lang::English => format!("If you do not answer within {hours} hours, a held item is declined and nothing runs."),
        Lang::Indonesian => format!("Jika Anda tidak menjawab dalam {hours} jam, item tertahan ditolak dan tidak ada yang berjalan."),
    };

    Ok(DecisionInboxView {
        owner: owner.to_string(),
        role: input.role,
        lang,
        now: input.now,
        title: pick(lang, "Decision inbox", "Kotak keputusan").to_string(),
        summary_line: summary_line(lang, held.len(), declined.len(), expired.len()),
        role_note: (!input.role.may_decide()).then(|| input.role.refusal(lang).to_string()),
        prompt: (!held.is_empty() && input.role.may_decide()).then(|| prompt(lang)),
        held,
        declined,
        expired,
        default_line,
    })
}

impl DecisionInboxView {
    /// All visible items across held, declined and expired sections.
    pub fn all_items(&self) -> impl Iterator<Item = &InboxItem> {
        self.held
            .iter()
            .chain(self.declined.iter())
            .chain(self.expired.iter())
    }

    /// Plain words of the view for jargon and internal-word checks.
    pub fn text(&self) -> String {
        let mut out = vec![self.title.clone(), self.summary_line.clone()];
        if let Some(note) = &self.role_note {
            out.push(note.clone());
        }
        for item in self.all_items() {
            out.extend([
                item.status_label.clone(),
                item.status_note.clone(),
                item.question.clone(),
                item.summary.clone(),
                item.impact.clone(),
                item.risk.clone(),
                item.cost.clone(),
                item.explain_first.clone(),
            ]);
            out.extend(item.actions.iter().map(|a| a.label(self.lang).to_string()));
        }
        if let Some(p) = &self.prompt {
            out.push(p.question.clone());
            out.extend(p.options.iter().map(|o| o.label.clone()));
        }
        out.push(self.default_line.clone());
        out.join("\n")
    }
}

/// Problems with a finished decision inbox view. Empty means it is fit to show.
pub fn check_view(view: &DecisionInboxView) -> Vec<String> {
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
    for item in view.all_items() {
        if item.question.trim().is_empty() || item.summary.trim().is_empty() {
            bad.push("an item is missing a question or summary".to_string());
        }
        if item.can_approve != item.actions.contains(&InboxAction::Approve) {
            bad.push("can_approve disagrees with available actions".to_string());
        }
        if matches!(item.status, ItemStatus::Declined | ItemStatus::Expired)
            && (item.can_approve || item.actions.contains(&InboxAction::Approve))
        {
            bad.push("declined or expired item must not show approve".to_string());
        }
        if !view.role.may_decide()
            && (item.can_approve || item.actions.iter().any(|a| a.is_decision()))
        {
            bad.push("staff or viewer must not receive decision actions".to_string());
        }
    }
    match (
        &view.prompt,
        !view.held.is_empty() && view.role.may_decide(),
    ) {
        (None, true) => bad.push("held items wait for a decider without a prompt".to_string()),
        (Some(_), false) => bad.push("prompt shown when no held item can be decided".to_string()),
        (Some(p), true) => {
            if !(2..=4).contains(&p.options.len())
                || p.options.iter().filter(|o| o.recommended).count() != 1
                || !p
                    .options
                    .iter()
                    .any(|o| o.label == explain_label(view.lang))
            {
                bad.push(
                    "prompt needs 2 to 4 options, one recommended, and Explain first".to_string(),
                );
            }
        }
        (None, false) => {}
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
