//! Bilingual owner-scoped daily digest and notification preferences (`T-DP-923`, `BP-10`,
//! `F-DP-07`, `F-DC-06`, `SEQ-DP-07`, `SEQ-DC-06`).
//!
//! Plain code only, using synthetic facts and verified ledger records:
//! - Strictly one owner scope: empty owner or any cross-owner item refuses the entire digest.
//! - Summarises what ran, what is held, and what waits for a decision in EN and ID plain words.
//! - Missing departments are named as "nothing to report", never hidden.
//! - Required held decisions are never hidden even when the owner picks urgent-only mode.
//! - Draft only: no real send or live push is ever executed here.

use crate::clarify::explain_label;
use crate::cost_card::rupiah;
use crate::daily_view::{Money, Owned, Problem, ProblemKind};
use crate::history::{describe, Nouns, RunKind, RunRecord};
use crate::p2_card::P2Card;
use crate::p2_defs::{Choice, JARGON};
use crate::role::Role;
use reeve_api::requests::wib_timestamp;
use reeve_connectors::mock_build::looks_secret;
use reeve_receipts::{
    append_checked, sha256_hex, verify, Body, GuardError, Ledger, OperationBody, OperationEvent,
    PiiScanner, Store,
};
use reeve_verify::Lang;
use reeve_workflow::copy::{contains_jargon, Locale};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::fmt;

/// Receipt rail for owner notification and digest preference updates.
pub const PREFS_RAIL: &str = "digest_prefs";

const INTERNAL: [&str; 7] = [
    "audit", "builder", "hash", "ledger", "receipt", "sandbox", "agent",
];

fn pick<'a>(lang: Lang, en: &'a str, id: &'a str) -> &'a str {
    match lang {
        Lang::English => en,
        Lang::Indonesian => id,
    }
}

fn locale(lang: Lang) -> Locale {
    match lang {
        Lang::English => Locale::En,
        Lang::Indonesian => Locale::Id,
    }
}

/// Where the owner wants the daily digest prepared for (`F-DC-06`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DigestChannel {
    #[default]
    InApp,
    WhatsApp,
    Email,
}

/// How often routine updates are gathered (`F-DC-06`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DigestMode {
    #[default]
    DailySummary,
    UrgentDecisionsOnly,
}

/// Owner-scoped notification and digest preferences (`F-DC-06`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationPreferences {
    pub owner: String,
    pub lang: Lang,
    pub channel: DigestChannel,
    pub mode: DigestMode,
    pub hour_wib: u8,
    pub live_push_enabled: bool,
}

impl NotificationPreferences {
    pub fn default_for(owner: &str, lang: Lang) -> Self {
        Self {
            owner: owner.to_string(),
            lang,
            channel: DigestChannel::InApp,
            mode: DigestMode::DailySummary,
            hour_wib: 8,
            live_push_enabled: false,
        }
    }
}

/// Why preference saving failed. Prior settings always remain intact (`F-DC-06`).
#[derive(Debug)]
pub enum PrefError {
    NoOwner,
    OtherOwner,
    WrongRole,
    InvalidHour,
    ClockUnavailable,
    LedgerUnreadable,
    Receipt(GuardError),
}

impl PrefError {
    pub fn owner_message(&self, lang: Lang) -> &'static str {
        match (self, lang) {
            (PrefError::NoOwner, Lang::English) => {
                "Your preferences could not be saved yet. Sign in first."
            }
            (PrefError::NoOwner, Lang::Indonesian) => {
                "Pengaturan Anda belum bisa disimpan. Masuk dulu."
            }
            (PrefError::OtherOwner, Lang::English) => {
                "These settings belong to another business. Your previous settings remain."
            }
            (PrefError::OtherOwner, Lang::Indonesian) => {
                "Pengaturan ini milik usaha lain. Pengaturan Anda sebelumnya tetap dipakai."
            }
            (PrefError::WrongRole, Lang::English) => {
                "Only the owner or a manager can change digest settings. Previous settings remain."
            }
            (PrefError::WrongRole, Lang::Indonesian) => {
                "Hanya pemilik atau manajer yang bisa mengubah pengaturan ringkasan. Pengaturan lama tetap dipakai."
            }
            (PrefError::InvalidHour, Lang::English) => {
                "Choose an hour between 00 and 23 WIB. Your previous settings remain."
            }
            (PrefError::InvalidHour, Lang::Indonesian) => {
                "Pilih jam antara 00 dan 23 WIB. Pengaturan Anda sebelumnya tetap dipakai."
            }
            (PrefError::ClockUnavailable, Lang::English) => {
                "Reeve could not check the time, so your previous settings remain."
            }
            (PrefError::ClockUnavailable, Lang::Indonesian) => {
                "Reeve tidak bisa memeriksa waktu, jadi pengaturan Anda sebelumnya tetap dipakai."
            }
            (PrefError::LedgerUnreadable | PrefError::Receipt(_), Lang::English) => {
                "Reeve could not save your settings right now. Your previous settings remain."
            }
            (PrefError::LedgerUnreadable | PrefError::Receipt(_), Lang::Indonesian) => {
                "Reeve tidak bisa menyimpan pengaturan saat ini. Pengaturan Anda sebelumnya tetap dipakai."
            }
        }
    }
}

impl fmt::Display for PrefError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.owner_message(Lang::English))
    }
}

impl std::error::Error for PrefError {}

/// In-memory preference book backed by receipt-ledger writes so failed saves retain prior state.
#[derive(Debug, Default, Clone)]
pub struct PreferenceBook {
    by_owner: BTreeMap<String, NotificationPreferences>,
}

impl PreferenceBook {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, owner: &str, default_lang: Lang) -> NotificationPreferences {
        self.by_owner
            .get(owner)
            .cloned()
            .unwrap_or_else(|| NotificationPreferences::default_for(owner, default_lang))
    }

    /// Save updated notification preferences after checking owner scope, role, clock, and ledger.
    /// On any error, the previous preferences remain unchanged (`F-DC-06`).
    pub fn save<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        caller_owner: &str,
        role: Role,
        next: NotificationPreferences,
    ) -> Result<NotificationPreferences, PrefError> {
        let caller = caller_owner.trim();
        if caller.is_empty() || next.owner.trim().is_empty() {
            return Err(PrefError::NoOwner);
        }
        if next.owner != caller {
            return Err(PrefError::OtherOwner);
        }
        if !role.may_decide() {
            return Err(PrefError::WrongRole);
        }
        if next.hour_wib >= 24 {
            return Err(PrefError::InvalidHour);
        }
        let now = now.ok_or(PrefError::ClockUnavailable)?;
        let entries = ledger
            .store()
            .entries()
            .map_err(|_| PrefError::LedgerUnreadable)?;
        if verify(&entries).is_err() {
            return Err(PrefError::LedgerUnreadable);
        }

        let channel_tag = match next.channel {
            DigestChannel::InApp => "app",
            DigestChannel::WhatsApp => "whatsapp",
            DigestChannel::Email => "email",
        };
        let mode_tag = match next.mode {
            DigestMode::DailySummary => "daily",
            DigestMode::UrgentDecisionsOnly => "urgent",
        };
        let summary = format!(
            "{}:{channel_tag}:{mode_tag}:h{:02}:{}",
            next.owner,
            next.hour_wib,
            u8::from(next.live_push_enabled)
        );
        let body = Body::Operation(OperationBody {
            at: wib_timestamp(now as i64),
            operation_id: format!("digest_prefs:{}:{now}", next.owner),
            rail: PREFS_RAIL.into(),
            event: OperationEvent::MessageLogged,
            tenant: None,
            amount: None,
            r#ref: Some(format!("prefs:{channel_tag}:{mode_tag}")),
            channel: Some(channel_tag.into()),
            receipt_hash: sha256_hex(summary.as_bytes()),
            recipe_version_hash: None,
        });
        append_checked(ledger, scanner, &body).map_err(PrefError::Receipt)?;

        self.by_owner.insert(next.owner.clone(), next.clone());
        Ok(next)
    }
}

/// P2 decision prompt for choosing daily summary vs urgent-only notifications (`F-DC-06`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreferencePrompt {
    pub question: String,
    pub options: Vec<Choice>,
    pub impact: String,
    pub risk: String,
    pub cost: String,
    pub default_line: String,
    pub undo_line: String,
}

/// Build the F-DC-06 P2 prompt for digest preferences.
pub fn preference_prompt(lang: Lang) -> PreferencePrompt {
    let c = |label: &str, recommended: bool| Choice {
        label: label.to_string(),
        recommended,
    };
    PreferencePrompt {
        question: pick(lang, "Receive a daily summary?", "Terima ringkasan harian?").to_string(),
        options: vec![
            c(
                pick(lang, "Use the daily summary", "Gunakan ringkasan harian"),
                true,
            ),
            c(
                pick(
                    lang,
                    "Only urgent decisions, no summary",
                    "Hanya keputusan mendesak, tanpa ringkasan",
                ),
                false,
            ),
            c(
                pick(lang, "Keep current settings", "Pertahankan pengaturan saat ini"),
                false,
            ),
            c(explain_label(lang), false),
        ],
        impact: pick(
            lang,
            "One short summary each day reduces interruptions, while urgent held decisions still arrive right away.",
            "Satu ringkasan singkat setiap hari mengurangi gangguan, sementara keputusan tertahan mendesak tetap datang langsung.",
        )
        .to_string(),
        risk: pick(
            lang,
            "A routine update waits until the next daily summary.",
            "Pembaruan rutin menunggu sampai ringkasan harian berikutnya.",
        )
        .to_string(),
        cost: pick(
            lang,
            "Rp0 (free in this app)",
            "Rp0 (gratis di aplikasi ini)",
        )
        .to_string(),
        default_line: pick(
            lang,
            "Default if unanswered: current settings stay.",
            "Bawaan jika tidak dijawab: pengaturan saat ini tetap dipakai.",
        )
        .to_string(),
        undo_line: pick(
            lang,
            "You can change these settings again at any time.",
            "Anda dapat mengubah pengaturan ini lagi kapan saja.",
        )
        .to_string(),
    }
}

/// Why a held item is waiting, in plain business terms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeldKind {
    WaitingApproval,
    PausedAutomation,
    ConnectorIssue,
    SafetyCheckFailed,
    BudgetReached,
}

/// One synthetic held-work entry for the digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldItem {
    pub department_id: String,
    pub subject: String,
    pub kind: HeldKind,
    pub count: u32,
}

/// Synthetic facts for one business department (`F-DP-07`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DepartmentFacts {
    pub department_id: String,
    pub name_en: String,
    pub name_id: String,
    pub runs: Vec<RunRecord>,
    pub held: Vec<HeldItem>,
}

/// Input bundle used to prepare one owner's daily digest (`F-DP-07`).
#[derive(Debug, Clone, Copy)]
pub struct DigestInput<'a> {
    pub owner: &'a str,
    pub lang: Lang,
    pub date_label: &'a str,
    pub now: Option<u64>,
    pub nouns: &'a Nouns,
    pub departments: &'a [Owned<DepartmentFacts>],
    pub problems: &'a [Owned<Problem>],
    pub decisions: &'a [Owned<P2Card>],
    pub money: Option<&'a Owned<Money>>,
    pub preferences: &'a NotificationPreferences,
    pub ledger_intact: Option<bool>,
    pub chat_available: bool,
}

/// Why no digest was prepared. Fails closed without revealing other owners' data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DigestBlock {
    NoOwner,
    OtherOwner,
    WrongLanguage,
    PrivateDataDetected,
}

impl DigestBlock {
    pub fn owner_message(&self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Self::NoOwner, Lang::English) => "Your daily summary cannot be shown yet. Sign in first.",
            (Self::NoOwner, Lang::Indonesian) => {
                "Ringkasan harian Anda belum bisa ditampilkan. Masuk dulu."
            }
            (Self::OtherOwner, Lang::English) => {
                "Your daily summary is not shown, because some of the information is not yours."
            }
            (Self::OtherOwner, Lang::Indonesian) => {
                "Ringkasan harian Anda tidak ditampilkan, karena sebagian informasi bukan milik Anda."
            }
            (Self::WrongLanguage, Lang::English) => {
                "Your daily summary is not shown, because a waiting decision uses another language."
            }
            (Self::WrongLanguage, Lang::Indonesian) => {
                "Ringkasan harian Anda tidak ditampilkan, karena satu keputusan menunggu memakai bahasa lain."
            }
            (Self::PrivateDataDetected, Lang::English) => {
                "Your daily summary stays on hold because private contact details were found in a draft."
            }
            (Self::PrivateDataDetected, Lang::Indonesian) => {
                "Ringkasan harian Anda ditahan karena detail kontak pribadi ditemukan di dalam draf."
            }
        }
    }
}

/// One department's section in the prepared digest. Empty departments explicitly say "nothing to report".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DepartmentSection {
    pub department_id: String,
    pub department_name: String,
    pub ran_count: usize,
    pub held_count: u32,
    pub summary_line: String,
}

/// One decision waiting for the owner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DigestDecision {
    pub version_hash: String,
    pub question: String,
    pub deadline: u64,
    pub can_approve: bool,
}

/// Delivery state of the prepared digest. In INC-3 mock mode this is ALWAYS a draft (no live send).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DraftDeliveryMode {
    InAppDraftOnly,
    ChatFallbackInAppDraft,
    UrgentDecisionsOnlyInAppDraft,
}

/// Prepared bilingual daily digest draft (`T-DP-923`, `F-DP-07`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyDigest {
    pub owner: String,
    pub lang: Lang,
    pub date_label: String,
    pub title: String,
    pub ran_lines: Vec<String>,
    pub held_lines: Vec<String>,
    pub decisions: Vec<DigestDecision>,
    pub departments: Vec<DepartmentSection>,
    pub money_line: String,
    pub integrity_line: Option<String>,
    pub channel_prompt: PreferencePrompt,
    pub delivery_mode: DraftDeliveryMode,
    pub delivery_note: String,
    pub app_link: String,
    pub is_draft: bool,
    pub live_sent: bool,
    pub plain_text: String,
}

fn held_line(lang: Lang, h: &HeldItem) -> String {
    match (h.kind, lang) {
        (HeldKind::WaitingApproval, Lang::English) => {
            format!("{} ({}): waiting for your approval", h.subject, h.count)
        }
        (HeldKind::WaitingApproval, Lang::Indonesian) => {
            format!("{} ({}): menunggu persetujuan Anda", h.subject, h.count)
        }
        (HeldKind::PausedAutomation, Lang::English) => {
            format!("{} ({}): paused until you resume", h.subject, h.count)
        }
        (HeldKind::PausedAutomation, Lang::Indonesian) => {
            format!("{} ({}): dijeda sampai Anda lanjutkan", h.subject, h.count)
        }
        (HeldKind::ConnectorIssue, Lang::English) => {
            format!(
                "{} ({}): app connection needs attention",
                h.subject, h.count
            )
        }
        (HeldKind::ConnectorIssue, Lang::Indonesian) => {
            format!(
                "{} ({}): sambungan aplikasi perlu perhatian",
                h.subject, h.count
            )
        }
        (HeldKind::SafetyCheckFailed, Lang::English) => {
            format!("{} ({}): paused after a failed check", h.subject, h.count)
        }
        (HeldKind::SafetyCheckFailed, Lang::Indonesian) => {
            format!(
                "{} ({}): dijeda setelah pemeriksaan gagal",
                h.subject, h.count
            )
        }
        (HeldKind::BudgetReached, Lang::English) => {
            format!("{} ({}): monthly limit reached", h.subject, h.count)
        }
        (HeldKind::BudgetReached, Lang::Indonesian) => {
            format!("{} ({}): batas bulanan tercapai", h.subject, h.count)
        }
    }
}

fn problem_held_line(lang: Lang, p: &Problem) -> String {
    match (&p.kind, lang) {
        (ProblemKind::Stopped, Lang::English) => {
            format!("{}: stopped after repeated problems", p.subject)
        }
        (ProblemKind::Stopped, Lang::Indonesian) => {
            format!("{}: berhenti setelah beberapa masalah", p.subject)
        }
        (ProblemKind::Missed(n), Lang::English) => {
            format!("{}: missed {n} scheduled checks", p.subject)
        }
        (ProblemKind::Missed(n), Lang::Indonesian) => {
            format!("{}: melewatkan {n} jadwal", p.subject)
        }
        (ProblemKind::CustomerStop(n), Lang::English) => {
            format!("{}: {n} not sent, the customer asked us to stop", p.subject)
        }
        (ProblemKind::CustomerStop(n), Lang::Indonesian) => {
            format!(
                "{}: {n} tidak dikirim, pelanggan meminta berhenti",
                p.subject
            )
        }
    }
}

fn money_summary(lang: Lang, money: Option<&Money>) -> String {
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

/// Build an owner-scoped daily digest draft in plain English or Indonesian (`T-DP-923`).
/// Never performs a real send (`is_draft == true`, `live_sent == false`).
pub fn build_digest(
    input: DigestInput<'_>,
    scanner: &PiiScanner,
) -> Result<DailyDigest, DigestBlock> {
    let owner = input.owner.trim();
    if owner.is_empty() || input.preferences.owner.trim().is_empty() {
        return Err(DigestBlock::NoOwner);
    }
    let mine = |o: &str| o == owner;
    let all_mine = mine(&input.preferences.owner)
        && input.departments.iter().all(|d| mine(&d.owner))
        && input.problems.iter().all(|p| mine(&p.owner))
        && input.decisions.iter().all(|c| mine(&c.owner))
        && input.money.is_none_or(|m| mine(&m.owner));
    if !all_mine {
        return Err(DigestBlock::OtherOwner);
    }
    if input.preferences.lang != input.lang
        || input.decisions.iter().any(|c| c.item.lang != input.lang)
    {
        return Err(DigestBlock::WrongLanguage);
    }

    let lang = input.lang;
    let loc = locale(lang);

    let mut depts: Vec<&DepartmentFacts> = input.departments.iter().map(|d| &d.item).collect();
    depts.sort_by(|a, b| a.department_id.cmp(&b.department_id));

    let mut all_runs: Vec<&RunRecord> = Vec::new();
    let mut held_lines: Vec<String> = Vec::new();
    let mut dept_sections: Vec<DepartmentSection> = Vec::new();

    for dept in &depts {
        let dept_name = match lang {
            Lang::English => dept.name_en.clone(),
            Lang::Indonesian => dept.name_id.clone(),
        };
        let ok_runs: Vec<&RunRecord> = dept
            .runs
            .iter()
            .filter(|r| r.kind != RunKind::Failed)
            .collect();
        let failed_runs: Vec<&RunRecord> = dept
            .runs
            .iter()
            .filter(|r| r.kind == RunKind::Failed)
            .collect();
        let held_count: u32 = dept
            .held
            .iter()
            .map(|h| h.count)
            .sum::<u32>()
            .saturating_add(failed_runs.len() as u32);
        let ran_count = ok_runs.len();

        let summary_line = if ran_count == 0 && held_count == 0 {
            format!(
                "{dept_name}: {}",
                pick(lang, "nothing to report", "tidak ada laporan")
            )
        } else {
            match lang {
                Lang::English => {
                    format!("{dept_name}: {ran_count} ran, {held_count} held")
                }
                Lang::Indonesian => {
                    format!("{dept_name}: {ran_count} berjalan, {held_count} ditahan")
                }
            }
        };
        dept_sections.push(DepartmentSection {
            department_id: dept.department_id.clone(),
            department_name: dept_name,
            ran_count,
            held_count,
            summary_line,
        });

        all_runs.extend(ok_runs);
        for f in failed_runs {
            held_lines.push(describe(f, input.nouns, loc).text);
        }
        let mut dept_held: Vec<&HeldItem> = dept.held.iter().collect();
        dept_held.sort_by(|a, b| a.subject.cmp(&b.subject));
        for h in dept_held {
            held_lines.push(held_line(lang, h));
        }
    }

    let mut problems: Vec<&Problem> = input.problems.iter().map(|p| &p.item).collect();
    problems.sort_by(|a, b| a.subject.cmp(&b.subject));
    for p in problems {
        held_lines.push(problem_held_line(lang, p));
    }

    all_runs.sort_by(|a, b| {
        (Reverse(&a.at), &a.run_id, &a.receipt_hash).cmp(&(
            Reverse(&b.at),
            &b.run_id,
            &b.receipt_hash,
        ))
    });
    let mut ran_lines: Vec<String> = all_runs
        .iter()
        .map(|r| describe(r, input.nouns, loc).text)
        .collect();
    if input.preferences.mode == DigestMode::UrgentDecisionsOnly {
        // Routine activity is folded away in urgent-only mode, while held items and decisions stay visible.
        ran_lines.clear();
    } else if ran_lines.is_empty() {
        ran_lines.push(
            pick(
                lang,
                "Nothing ran automatically today.",
                "Belum ada yang berjalan otomatis hari ini.",
            )
            .to_string(),
        );
    }

    // Open decisions: never hidden even in UrgentDecisionsOnly mode (`F-DC-06`).
    let mut cards: Vec<&P2Card> = input
        .decisions
        .iter()
        .map(|c| &c.item)
        .filter(|c| !input.now.is_some_and(|n| c.deadline <= n))
        .collect();
    cards.sort_by(|a, b| {
        (a.deadline, &a.version_hash, &a.question).cmp(&(b.deadline, &b.version_hash, &b.question))
    });
    let decisions: Vec<DigestDecision> = cards
        .into_iter()
        .map(|c| DigestDecision {
            version_hash: c.version_hash.clone(),
            question: c.question.clone(),
            deadline: c.deadline,
            can_approve: input.now.is_some() && c.passkey_enabled(),
        })
        .collect();

    if held_lines.is_empty() {
        held_lines.push(
            pick(
                lang,
                "Nothing is held right now.",
                "Tidak ada yang ditahan saat ini.",
            )
            .to_string(),
        );
    }

    let money_line = money_summary(lang, input.money.map(|m| &m.item));
    let integrity_line = input.ledger_intact.map(|ok| {
        if ok {
            pick(
                lang,
                "Saved records check: intact.",
                "Pemeriksaan catatan tersimpan: utuh.",
            )
            .to_string()
        } else {
            pick(
                lang,
                "Saved records check: mismatch found, open Reeve to review.",
                "Pemeriksaan catatan tersimpan: ada ketidakcocokan, buka Reeve untuk memeriksa.",
            )
            .to_string()
        }
    });

    let (delivery_mode, delivery_note) = match (
        input.preferences.mode,
        input.preferences.channel,
        input.preferences.live_push_enabled,
        input.chat_available,
    ) {
        (DigestMode::UrgentDecisionsOnly, _, _, _) => (
            DraftDeliveryMode::UrgentDecisionsOnlyInAppDraft,
            pick(
                lang,
                "Routine news is muted by your settings; waiting decisions and held items still show here as a draft.",
                "Berita rutin dimatikan oleh pengaturan Anda; keputusan menunggu dan item tertahan tetap tampil di sini sebagai draf.",
            )
            .to_string(),
        ),
        (_, DigestChannel::WhatsApp | DigestChannel::Email, true, false) => (
            DraftDeliveryMode::ChatFallbackInAppDraft,
            pick(
                lang,
                "Your chat app could not be reached, so this summary stays here as a draft and will retry once.",
                "Aplikasi chat Anda belum bisa dihubungi, jadi ringkasan ini tetap di sini sebagai draf dan akan dicoba sekali lagi.",
            )
            .to_string(),
        ),
        _ => (
            DraftDeliveryMode::InAppDraftOnly,
            pick(
                lang,
                "Draft preview only: nothing was sent outside Reeve.",
                "Pratinjau draf saja: tidak ada yang dikirim keluar dari Reeve.",
            )
            .to_string(),
        ),
    };

    let title = match lang {
        Lang::English => format!("Reeve daily summary, {}", input.date_label),
        Lang::Indonesian => format!("Ringkasan harian Reeve, {}", input.date_label),
    };
    let app_link = "/?view=daily".to_string();

    let mut text_parts = vec![title.clone()];
    text_parts.extend(ran_lines.iter().cloned());
    text_parts.extend(held_lines.iter().cloned());
    for d in &decisions {
        text_parts.push(d.question.clone());
    }
    for s in &dept_sections {
        text_parts.push(s.summary_line.clone());
    }
    text_parts.push(money_line.clone());
    if let Some(i) = &integrity_line {
        text_parts.push(i.clone());
    }
    text_parts.push(delivery_note.clone());
    let plain_text = text_parts.join("\n");

    if !scanner.scan_str(&plain_text).is_empty() || looks_secret(&plain_text) {
        return Err(DigestBlock::PrivateDataDetected);
    }

    Ok(DailyDigest {
        owner: owner.to_string(),
        lang,
        date_label: input.date_label.to_string(),
        title,
        ran_lines,
        held_lines,
        decisions,
        departments: dept_sections,
        money_line,
        integrity_line,
        channel_prompt: preference_prompt(lang),
        delivery_mode,
        delivery_note,
        app_link,
        is_draft: true,
        live_sent: false,
        plain_text,
    })
}

/// Check that a prepared digest uses only plain business words and contains no jargon, internal
/// terms, em dashes, or private details.
pub fn check_digest(digest: &DailyDigest, scanner: &PiiScanner) -> Vec<String> {
    let mut bad = Vec::new();
    if digest.title.trim().is_empty() || digest.money_line.trim().is_empty() {
        bad.push("missing title or money line".to_string());
    }
    if !digest.is_draft || digest.live_sent {
        bad.push("digest must remain draft-only with live_sent == false".to_string());
    }
    if digest.plain_text.contains('\u{2014}') {
        bad.push("em dash is not allowed".to_string());
    }
    if !scanner.scan_str(&digest.plain_text).is_empty() {
        bad.push("private data leaked into digest".to_string());
    }
    if let Some(w) = contains_jargon(&digest.plain_text) {
        bad.push(format!("technical word: {w}"));
    }
    let lower = digest.plain_text.to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).collect();
    for w in INTERNAL.iter().chain(JARGON.iter()) {
        if words.contains(w) {
            bad.push(format!("internal or technical word: {w}"));
        }
    }
    let p = &digest.channel_prompt;
    if !(2..=4).contains(&p.options.len())
        || p.options.iter().filter(|o| o.recommended).count() != 1
        || p.options
            .iter()
            .any(|o| o.recommended && o.label == explain_label(digest.lang))
    {
        bad.push("invalid channel prompt options".to_string());
    }
    bad
}
