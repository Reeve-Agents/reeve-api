//! Bilingual mock chat decision messages with P2 buttons, 24-hour decline, role checks, and
//! single-answer enforcement (`T-DC-920`, `BP-10.4.2`, `F-DC-02`, `SEQ-DC-02`).
//!
//! Plain code only, using synthetic data and verified ledger receipts:
//! - One question under 20 words, 2 to 4 options, exactly one recommendation (never Explain first),
//!   impact, risk, cost, and Explain first.
//! - Private customer names, phones, emails, and secrets never appear in chat payloads.
//! - Default if unanswered: declined after 24 hours (`DEADLINE_SECS`).
//! - Only `Owner` and `Manager` may answer (`Role::may_decide`).
//! - Duplicate answers are refused so at most one settlement happens.

use crate::approval_hold::{Hold, HoldState, DEADLINE_SECS};
use crate::clarify::explain_label;
use crate::p2_defs::{Choice, JARGON};
use crate::role::Role;
use reeve_api::requests::wib_timestamp;
use reeve_connectors::mock_build::looks_secret;
use reeve_receipts::{
    append_checked, sha256_hex, verify, Body, GuardError, Ledger, OperationBody, OperationEvent,
    PiiScanner, Store,
};
use reeve_verify::Lang;
use reeve_workflow::copy::contains_jargon;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

/// Receipt rail for chat decision settlements and 24-hour expirations.
pub const RAIL: &str = "chat_decision";

/// Maximum question length in words (P2 rule).
pub const MAX_QUESTION_WORDS: usize = 20;

const INTERNAL: [&str; 7] = [
    "audit", "builder", "hash", "ledger", "receipt", "sandbox", "agent",
];

fn pick<'a>(lang: Lang, en: &'a str, id: &'a str) -> &'a str {
    match lang {
        Lang::English => en,
        Lang::Indonesian => id,
    }
}

/// Chat channel that delivers the mock decision prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatDecisionChannel {
    WhatsApp,
    Email,
}

/// Action carried by one mock button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatButtonAction {
    OpenSecureReview,
    Approve,
    RemindInOneHour,
    Decline,
    ExplainFirst,
}

/// One mock button in a chat decision message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatDecisionButton {
    pub id: String,
    pub label: String,
    pub action: ChatButtonAction,
    pub recommended: bool,
}

/// Lifecycle state of a chat decision message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatDecisionState {
    Open,
    Approved,
    Declined,
    ExpiredDeclined,
}

/// Input used to build a bilingual chat decision message (`F-DC-02`, `BP-10.4.2`).
#[derive(Debug, Clone)]
pub struct ChatDecisionInput<'a> {
    pub decision_id: &'a str,
    pub owner: &'a str,
    pub channel: ChatDecisionChannel,
    pub lang: Lang,
    pub hold: &'a Hold,
    pub question: &'a str,
    pub options: &'a [(ChatButtonAction, &'a str, bool)],
    pub recommendation_reason: &'a str,
    pub impact: &'a str,
    pub risk: &'a str,
    pub cost: &'a str,
    pub explain_first: &'a str,
    pub undo_line: &'a str,
    pub review_link: Option<&'a str>,
}

/// Why a chat decision message could not be built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildError {
    NoOwner,
    InvalidDecisionId,
    InvalidDeadline,
    HoldNotOpen,
    QuestionEmpty,
    QuestionTooLong(usize),
    InvalidOptionCount(usize),
    InvalidRecommendationCount(usize),
    ExplainFirstRecommended,
    MissingExplainFirst,
    MissingText(&'static str),
    PrivateDataOrSecret,
    TechnicalWord(String),
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BuildError::NoOwner => write!(f, "owner is empty"),
            BuildError::InvalidDecisionId => write!(f, "invalid decision id"),
            BuildError::InvalidDeadline => {
                write!(f, "hold deadline must be 24 hours after held_at")
            }
            BuildError::HoldNotOpen => write!(f, "hold is not open"),
            BuildError::QuestionEmpty => write!(f, "question is empty"),
            BuildError::QuestionTooLong(n) => write!(f, "question has {n} words (max 20)"),
            BuildError::InvalidOptionCount(n) => write!(f, "need 2 to 4 options, got {n}"),
            BuildError::InvalidRecommendationCount(n) => {
                write!(f, "need exactly 1 recommendation, got {n}")
            }
            BuildError::ExplainFirstRecommended => {
                write!(f, "Explain first may never be the recommended option")
            }
            BuildError::MissingExplainFirst => write!(f, "Explain first option is required"),
            BuildError::MissingText(field) => write!(f, "missing plain text for {field}"),
            BuildError::PrivateDataOrSecret => {
                write!(
                    f,
                    "private details or secrets are not allowed in chat messages"
                )
            }
            BuildError::TechnicalWord(w) => {
                write!(f, "technical or internal word not allowed: {w}")
            }
        }
    }
}

impl std::error::Error for BuildError {}

/// Bilingual mock chat decision message (`T-DC-920`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatDecisionMessage {
    pub decision_id: String,
    pub owner: String,
    pub channel: ChatDecisionChannel,
    pub lang: Lang,
    pub version_hash: String,
    pub question: String,
    pub options: Vec<ChatDecisionButton>,
    pub recommendation_reason: String,
    pub impact: String,
    pub risk: String,
    pub cost: String,
    pub explain_first: String,
    pub default_line: String,
    pub undo_line: String,
    pub review_link: Option<String>,
    pub held_at: u64,
    pub expires_at: u64,
    pub state: ChatDecisionState,
    pub reminder_sent: bool,
}

/// Synthetic WhatsApp Cloud API interactive payload (uses `list` when 4 buttons, `buttons` up to 3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WhatsAppInteractivePayload {
    pub channel: String,
    pub interactive_kind: String,
    pub body_text: String,
    pub buttons: Vec<Choice>,
    pub footer_text: String,
}

/// Synthetic owner email decision payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmailDecisionPayload {
    pub channel: String,
    pub subject: String,
    pub body_text: String,
    pub buttons: Vec<Choice>,
    pub review_link: Option<String>,
}

fn check_plain_text(s: &str, field: &'static str, scanner: &PiiScanner) -> Result<(), BuildError> {
    if s.trim().is_empty() {
        return Err(BuildError::MissingText(field));
    }
    if s.contains('\u{2014}') {
        return Err(BuildError::TechnicalWord("em_dash".into()));
    }
    if !scanner.scan_str(s).is_empty() || looks_secret(s) {
        return Err(BuildError::PrivateDataOrSecret);
    }
    if let Some(w) = contains_jargon(s) {
        return Err(BuildError::TechnicalWord(w.to_string()));
    }
    let lower = s.to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).collect();
    for w in INTERNAL.iter().chain(JARGON.iter()) {
        if words.contains(w) {
            return Err(BuildError::TechnicalWord((*w).to_string()));
        }
    }
    Ok(())
}

impl ChatDecisionMessage {
    /// Build and validate a mock chat decision message from a held action (`F-DC-02`).
    pub fn build(input: ChatDecisionInput<'_>, scanner: &PiiScanner) -> Result<Self, BuildError> {
        if input.owner.trim().is_empty() {
            return Err(BuildError::NoOwner);
        }
        if input.decision_id.trim().is_empty()
            || !input
                .decision_id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        {
            return Err(BuildError::InvalidDecisionId);
        }
        if input.hold.state != HoldState::Open {
            return Err(BuildError::HoldNotOpen);
        }
        if input.hold.held_at.checked_add(DEADLINE_SECS) != Some(input.hold.deadline) {
            return Err(BuildError::InvalidDeadline);
        }
        if input.question.trim().is_empty() {
            return Err(BuildError::QuestionEmpty);
        }
        let word_count = input.question.split_whitespace().count();
        if word_count > MAX_QUESTION_WORDS {
            return Err(BuildError::QuestionTooLong(word_count));
        }
        check_plain_text(input.question, "question", scanner)?;
        check_plain_text(
            input.recommendation_reason,
            "recommendation_reason",
            scanner,
        )?;
        check_plain_text(input.impact, "impact", scanner)?;
        check_plain_text(input.risk, "risk", scanner)?;
        check_plain_text(input.cost, "cost", scanner)?;
        check_plain_text(input.explain_first, "explain_first", scanner)?;
        check_plain_text(input.undo_line, "undo_line", scanner)?;
        if let Some(link) = input.review_link {
            if link.trim().is_empty() || !scanner.scan_str(link).is_empty() || looks_secret(link) {
                return Err(BuildError::PrivateDataOrSecret);
            }
        }

        if !(2..=4).contains(&input.options.len()) {
            return Err(BuildError::InvalidOptionCount(input.options.len()));
        }
        let rec_count = input.options.iter().filter(|(_, _, rec)| *rec).count();
        if rec_count != 1 {
            return Err(BuildError::InvalidRecommendationCount(rec_count));
        }
        let has_explain = input
            .options
            .iter()
            .any(|(act, _, _)| *act == ChatButtonAction::ExplainFirst);
        if !has_explain {
            return Err(BuildError::MissingExplainFirst);
        }
        if input
            .options
            .iter()
            .any(|(act, _, rec)| *act == ChatButtonAction::ExplainFirst && *rec)
        {
            return Err(BuildError::ExplainFirstRecommended);
        }

        let mut buttons = Vec::with_capacity(input.options.len());
        for (idx, (act, label, rec)) in input.options.iter().enumerate() {
            check_plain_text(label, "option", scanner)?;
            buttons.push(ChatDecisionButton {
                id: format!("{}:opt-{}", input.decision_id, idx + 1),
                label: (*label).to_string(),
                action: *act,
                recommended: *rec,
            });
        }

        let default_line = pick(
            input.lang,
            "Default: declined after 24 hours if unanswered.",
            "Bawaan: ditolak setelah 24 jam jika tidak dijawab.",
        )
        .to_string();

        Ok(Self {
            decision_id: input.decision_id.to_string(),
            owner: input.owner.to_string(),
            channel: input.channel,
            lang: input.lang,
            version_hash: input.hold.version_hash.clone(),
            question: input.question.to_string(),
            options: buttons,
            recommendation_reason: input.recommendation_reason.to_string(),
            impact: input.impact.to_string(),
            risk: input.risk.to_string(),
            cost: input.cost.to_string(),
            explain_first: input.explain_first.to_string(),
            default_line,
            undo_line: input.undo_line.to_string(),
            review_link: input.review_link.map(str::to_string),
            held_at: input.hold.held_at,
            expires_at: input.hold.deadline,
            state: ChatDecisionState::Open,
            reminder_sent: false,
        })
    }

    /// Standard `F-DC-02` "Review this held reminder?" bilingual chat message.
    pub fn review_held_reminder(
        decision_id: &str,
        owner: &str,
        channel: ChatDecisionChannel,
        lang: Lang,
        hold: &Hold,
        review_link: &str,
        scanner: &PiiScanner,
    ) -> Result<Self, BuildError> {
        let open_label = pick(lang, "Open the secure review", "Buka tinjauan aman");
        let remind_label = pick(lang, "Remind me in 1 hour", "Ingatkan saya dalam 1 jam");
        let decline_label = pick(lang, "Decline", "Tolak");
        let explain = explain_label(lang);

        let options = [
            (ChatButtonAction::OpenSecureReview, open_label, true),
            (ChatButtonAction::RemindInOneHour, remind_label, false),
            (ChatButtonAction::Decline, decline_label, false),
            (ChatButtonAction::ExplainFirst, explain, false),
        ];

        Self::build(
            ChatDecisionInput {
                decision_id,
                owner,
                channel,
                lang,
                hold,
                question: pick(
                    lang,
                    "Review this held reminder?",
                    "Tinjau pengingat yang tertahan ini?",
                ),
                options: &options,
                recommendation_reason: pick(
                    lang,
                    "You see the full message before choosing, and the chat shows no private details.",
                    "Anda melihat isi lengkapnya sebelum memilih, dan chat tidak menampilkan detail pribadi.",
                ),
                impact: pick(
                    lang,
                    "A late review may delay the reminder.",
                    "Tinjauan yang terlambat dapat menunda pengingat.",
                ),
                risk: pick(
                    lang,
                    "Someone else could see the chat, so it holds only a link and no names or amounts.",
                    "Orang lain bisa melihat chat, jadi pesan ini hanya berisi tautan tanpa nama atau nominal.",
                ),
                cost: pick(
                    lang,
                    "Rp0 charged by Reeve.",
                    "Rp0 biaya dari Reeve.",
                ),
                explain_first: pick(
                    lang,
                    "Reeve paused this reminder until you confirm it inside the secure page.",
                    "Reeve menahan pengingat ini sampai Anda mengonfirmasinya di halaman aman.",
                ),
                undo_line: pick(
                    lang,
                    "Decline is final for this action; ask again to start over.",
                    "Penolakan bersifat final untuk tindakan ini; minta lagi untuk mengulang.",
                ),
                review_link: Some(review_link),
            },
            scanner,
        )
    }

    /// Standard `BP-10.4.2` "Allow Reeve to use this app?" bilingual chat consent prompt.
    pub fn allow_app_prompt(
        decision_id: &str,
        owner: &str,
        channel: ChatDecisionChannel,
        lang: Lang,
        hold: &Hold,
        app_name: &str,
        scanner: &PiiScanner,
    ) -> Result<Self, BuildError> {
        let allow_label = pick(lang, "Allow narrow actions", "Izinkan tindakan terbatas");
        let decline_label = pick(lang, "Not now", "Belum sekarang");
        let explain = explain_label(lang);
        let options = [
            (ChatButtonAction::Approve, allow_label, true),
            (ChatButtonAction::Decline, decline_label, false),
            (ChatButtonAction::ExplainFirst, explain, false),
        ];
        let question = match lang {
            Lang::English => format!("Allow Reeve to use {app_name}?"),
            Lang::Indonesian => format!("Izinkan Reeve memakai {app_name}?"),
        };
        let impact = match lang {
            Lang::English => {
                format!("Reeve can connect to {app_name} only for the listed actions.")
            }
            Lang::Indonesian => {
                format!("Reeve hanya dapat terhubung ke {app_name} untuk tindakan yang tercantum.")
            }
        };
        Self::build(
            ChatDecisionInput {
                decision_id,
                owner,
                channel,
                lang,
                hold,
                question: &question,
                options: &options,
                recommendation_reason: pick(
                    lang,
                    "Only the narrow actions you selected are included.",
                    "Hanya tindakan terbatas yang Anda pilih yang disertakan.",
                ),
                impact: &impact,
                risk: pick(
                    lang,
                    "You can disconnect this app at any time and stop its work right away.",
                    "Anda bisa memutus aplikasi ini kapan saja dan menghentikan pekerjaannya langsung.",
                ),
                cost: pick(lang, "Rp0 to connect.", "Rp0 untuk menghubungkan."),
                explain_first: pick(
                    lang,
                    "Reeve asks before connecting any app and keeps your sign-in in your device vault.",
                    "Reeve bertanya sebelum menghubungkan aplikasi dan menyimpan akses Anda di brankas perangkat.",
                ),
                undo_line: pick(
                    lang,
                    "Remove the app in one tap to revoke access.",
                    "Hapus aplikasi dalam satu ketukan untuk mencabut akses.",
                ),
                review_link: None,
            },
            scanner,
        )
    }

    /// Convert to a mock WhatsApp Cloud API interactive payload (`F-DC-02`).
    pub fn to_whatsapp_payload(&self) -> WhatsAppInteractivePayload {
        let interactive_kind = if self.options.len() <= 3 {
            "buttons"
        } else {
            "list"
        };
        let rec_label = self
            .options
            .iter()
            .find(|o| o.recommended)
            .map(|o| o.label.as_str())
            .unwrap_or("");
        let mut lines = vec![
            self.question.clone(),
            format!(
                "{}: {rec_label} ({})",
                pick(self.lang, "Recommended", "Disarankan"),
                self.recommendation_reason
            ),
            format!("{}: {}", pick(self.lang, "Impact", "Dampak"), self.impact),
            format!("{}: {}", pick(self.lang, "Risk", "Risiko"), self.risk),
            format!("{}: {}", pick(self.lang, "Cost", "Biaya"), self.cost),
            self.default_line.clone(),
            self.undo_line.clone(),
        ];
        if let Some(link) = &self.review_link {
            lines.push(format!("{}: {link}", pick(self.lang, "Open", "Buka")));
        }
        WhatsAppInteractivePayload {
            channel: "whatsapp".into(),
            interactive_kind: interactive_kind.into(),
            body_text: lines.join("\n"),
            buttons: self
                .options
                .iter()
                .map(|o| Choice {
                    label: o.label.clone(),
                    recommended: o.recommended,
                })
                .collect(),
            footer_text: self.default_line.clone(),
        }
    }

    /// Convert to a mock owner email decision payload (`F-DC-02`).
    pub fn to_email_payload(&self) -> EmailDecisionPayload {
        let wa = self.to_whatsapp_payload();
        EmailDecisionPayload {
            channel: "email".into(),
            subject: self.question.clone(),
            body_text: wa.body_text,
            buttons: wa.buttons,
            review_link: self.review_link.clone(),
        }
    }
}

/// Outcome of answering one chat decision button.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatAnswerOutcome {
    Approved { settled: bool },
    Declined { settled: bool },
    SecureReviewOpened { url: Option<String>, settled: bool },
    ReminderScheduled { settled: bool },
    Explanation { text: String, settled: bool },
}

/// Why an answer was refused.
#[derive(Debug)]
pub enum ChatAnswerError {
    NotFound,
    OtherOwner,
    WrongRole(&'static str),
    ClockUnavailable,
    Expired,
    DuplicateAnswer,
    ReminderAlreadySent,
    LedgerUnreadable,
    Receipt(GuardError),
}

impl ChatAnswerError {
    pub fn owner_message(&self, lang: Lang) -> &'static str {
        match (self, lang) {
            (ChatAnswerError::NotFound, Lang::English) => {
                "This decision is no longer waiting. Nothing was changed."
            }
            (ChatAnswerError::NotFound, Lang::Indonesian) => {
                "Keputusan ini tidak lagi menunggu. Tidak ada yang diubah."
            }
            (ChatAnswerError::OtherOwner, Lang::English) => {
                "This decision belongs to another business. Nothing was changed."
            }
            (ChatAnswerError::OtherOwner, Lang::Indonesian) => {
                "Keputusan ini milik usaha lain. Tidak ada yang diubah."
            }
            (ChatAnswerError::WrongRole(msg), _) => msg,
            (ChatAnswerError::ClockUnavailable, Lang::English) => {
                "Reeve could not check the time, so this decision stays on hold."
            }
            (ChatAnswerError::ClockUnavailable, Lang::Indonesian) => {
                "Reeve tidak bisa memeriksa waktu, jadi keputusan ini tetap ditahan."
            }
            (ChatAnswerError::Expired, Lang::English) => {
                "This decision expired after 24 hours and was declined. Nothing was sent."
            }
            (ChatAnswerError::Expired, Lang::Indonesian) => {
                "Keputusan ini kedaluwarsa setelah 24 jam dan ditolak. Tidak ada yang dikirim."
            }
            (ChatAnswerError::DuplicateAnswer, Lang::English) => {
                "This decision was already answered. Nothing was changed."
            }
            (ChatAnswerError::DuplicateAnswer, Lang::Indonesian) => {
                "Keputusan ini sudah dijawab. Tidak ada yang diubah."
            }
            (ChatAnswerError::ReminderAlreadySent, Lang::English) => {
                "A reminder was already sent for this decision."
            }
            (ChatAnswerError::ReminderAlreadySent, Lang::Indonesian) => {
                "Pengingat sudah pernah dikirim untuk keputusan ini."
            }
            (ChatAnswerError::LedgerUnreadable | ChatAnswerError::Receipt(_), Lang::English) => {
                "Reeve could not record your answer safely, so the decision stays held."
            }
            (ChatAnswerError::LedgerUnreadable | ChatAnswerError::Receipt(_), Lang::Indonesian) => {
                "Reeve tidak bisa mencatat jawaban Anda dengan aman, jadi keputusan tetap ditahan."
            }
        }
    }
}

impl fmt::Display for ChatAnswerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.owner_message(Lang::English))
    }
}

impl std::error::Error for ChatAnswerError {}

/// Stateful store managing active chat decisions, 24-hour decline expiry, and duplicate-answer
/// protection backed by the verified receipt ledger (`T-DC-920`).
#[derive(Debug, Default, Clone)]
pub struct ChatDecisionBook {
    messages: BTreeMap<String, ChatDecisionMessage>,
}

impl ChatDecisionBook {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, msg: ChatDecisionMessage) {
        self.messages.insert(msg.decision_id.clone(), msg);
    }

    pub fn get(&self, decision_id: &str) -> Option<&ChatDecisionMessage> {
        self.messages.get(decision_id)
    }

    /// Decline any open decisions whose 24-hour window has elapsed (`now >= expires_at`).
    pub fn expire_overdue<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
    ) -> Result<Vec<String>, ChatAnswerError> {
        let now = now.ok_or(ChatAnswerError::ClockUnavailable)?;
        let entries = ledger
            .store()
            .entries()
            .map_err(|_| ChatAnswerError::LedgerUnreadable)?;
        if verify(&entries).is_err() {
            return Err(ChatAnswerError::LedgerUnreadable);
        }

        let mut expired_ids = Vec::new();
        for (id, msg) in &mut self.messages {
            if msg.state == ChatDecisionState::Open && now >= msg.expires_at {
                append_decision_op(
                    ledger,
                    scanner,
                    now,
                    format!("chat_decision:expire:{id}"),
                    OperationEvent::Blocked,
                    format!("chat_decision_expired:{id}"),
                    msg.channel,
                    &msg.version_hash,
                )?;
                msg.state = ChatDecisionState::ExpiredDeclined;
                expired_ids.push(id.clone());
            }
        }
        Ok(expired_ids)
    }

    /// Answer a chat decision button after enforcing owner scope, role, 24-hour expiry, and
    /// single-answer settlement.
    #[allow(clippy::too_many_arguments)]
    pub fn answer<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        caller_owner: &str,
        role: Role,
        decision_id: &str,
        action: ChatButtonAction,
    ) -> Result<ChatAnswerOutcome, ChatAnswerError> {
        let now = now.ok_or(ChatAnswerError::ClockUnavailable)?;
        let entries = ledger
            .store()
            .entries()
            .map_err(|_| ChatAnswerError::LedgerUnreadable)?;
        if verify(&entries).is_err() {
            return Err(ChatAnswerError::LedgerUnreadable);
        }

        let msg = self
            .messages
            .get_mut(decision_id)
            .ok_or(ChatAnswerError::NotFound)?;
        if caller_owner.trim().is_empty() || caller_owner != msg.owner {
            return Err(ChatAnswerError::OtherOwner);
        }
        if !role.may_decide() {
            return Err(ChatAnswerError::WrongRole(role.refusal(msg.lang)));
        }

        match msg.state {
            ChatDecisionState::ExpiredDeclined => return Err(ChatAnswerError::Expired),
            ChatDecisionState::Approved | ChatDecisionState::Declined => {
                return Err(ChatAnswerError::DuplicateAnswer);
            }
            ChatDecisionState::Open => {}
        }

        // Check 24-hour deadline before answering; late answers auto-decline and fail closed.
        if now >= msg.expires_at {
            append_decision_op(
                ledger,
                scanner,
                now,
                format!("chat_decision:expire:{decision_id}"),
                OperationEvent::Blocked,
                format!("chat_decision_expired:{decision_id}"),
                msg.channel,
                &msg.version_hash,
            )?;
            msg.state = ChatDecisionState::ExpiredDeclined;
            return Err(ChatAnswerError::Expired);
        }

        // Also check ledger for any prior settlement (survives restarts if re-populated).
        let already_settled = entries.iter().any(|e| {
            let f = e.fields();
            f.get("kind").and_then(|v| v.as_str()) == Some("operation")
                && f.get("rail").and_then(|v| v.as_str()) == Some(RAIL)
                && f.get("ref").and_then(|v| v.as_str())
                    == Some(&format!("chat_decision_settled:{decision_id}"))
        });
        if already_settled {
            return Err(ChatAnswerError::DuplicateAnswer);
        }

        match action {
            ChatButtonAction::ExplainFirst => Ok(ChatAnswerOutcome::Explanation {
                text: msg.explain_first.clone(),
                settled: false,
            }),
            ChatButtonAction::RemindInOneHour => {
                if msg.reminder_sent {
                    return Err(ChatAnswerError::ReminderAlreadySent);
                }
                append_decision_op(
                    ledger,
                    scanner,
                    now,
                    format!("chat_decision:remind:{decision_id}"),
                    OperationEvent::MessageLogged,
                    format!("chat_decision_reminded:{decision_id}"),
                    msg.channel,
                    &msg.version_hash,
                )?;
                msg.reminder_sent = true;
                Ok(ChatAnswerOutcome::ReminderScheduled { settled: false })
            }
            ChatButtonAction::OpenSecureReview => Ok(ChatAnswerOutcome::SecureReviewOpened {
                url: msg.review_link.clone(),
                settled: false,
            }),
            ChatButtonAction::Approve => {
                append_decision_op(
                    ledger,
                    scanner,
                    now,
                    format!("chat_decision:approve:{decision_id}"),
                    OperationEvent::MessageLogged,
                    format!("chat_decision_settled:{decision_id}"),
                    msg.channel,
                    &msg.version_hash,
                )?;
                msg.state = ChatDecisionState::Approved;
                Ok(ChatAnswerOutcome::Approved { settled: true })
            }
            ChatButtonAction::Decline => {
                append_decision_op(
                    ledger,
                    scanner,
                    now,
                    format!("chat_decision:decline:{decision_id}"),
                    OperationEvent::Blocked,
                    format!("chat_decision_settled:{decision_id}"),
                    msg.channel,
                    &msg.version_hash,
                )?;
                msg.state = ChatDecisionState::Declined;
                Ok(ChatAnswerOutcome::Declined { settled: true })
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn append_decision_op<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    at: u64,
    operation_id: String,
    event: OperationEvent,
    r#ref: String,
    channel: ChatDecisionChannel,
    version_hash: &str,
) -> Result<(), ChatAnswerError> {
    let ch = match channel {
        ChatDecisionChannel::WhatsApp => "whatsapp",
        ChatDecisionChannel::Email => "email",
    };
    let body = Body::Operation(OperationBody {
        at: wib_timestamp(at as i64),
        operation_id,
        rail: RAIL.into(),
        event,
        tenant: None,
        amount: None,
        r#ref: Some(r#ref),
        channel: Some(ch.into()),
        receipt_hash: sha256_hex(version_hash.as_bytes()),
        recipe_version_hash: Some(version_hash.to_string()),
    });
    append_checked(ledger, scanner, &body)
        .map(|_| ())
        .map_err(ChatAnswerError::Receipt)
}
