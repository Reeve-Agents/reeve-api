//! Synthetic connector health tracking, expiry warnings, rate limits, and reconnect recovery
//! (`T-CN-924`, `BP-14.3.1`, `BP-14.3.2`, `BP-14.3.3`, `F-CN-11`, `SEQ-CN-11`).
//!
//! Builds on [`FakePermissionStore`] and [`crate::connector_consent`], keeping every send fail-closed
//! when connector health is unhealthy, expired, revoked, suspect-blocked, rate-limited, or
//! unknown. All data is synthetic and offline: no network, no clock of its own, no model calls.

use crate::clarify::explain_label;
use crate::connector_consent::{connector_state, ConnectorState};
use crate::global_pause::{credential_ok, PasskeyRecord};
use crate::p2_defs::{Choice, JARGON};
use crate::role::Role;
use reeve_api::requests::wib_timestamp;
use reeve_connectors::consent_store::FakePermissionStore;
use reeve_connectors::mock_build::looks_secret;
use reeve_receipts::{
    append_checked, sha256_hex, verify, Body, GuardError, Ledger, OperationBody, OperationEvent,
    PiiScanner, Store,
};
use reeve_verify::Lang;
use reeve_workflow::copy::{contains_jargon, Locale};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

/// Receipt rail for connector health checks, warnings, pauses, rate limits, and reconnects.
pub const RAIL: &str = "connector_health";

/// Expiry warning window before expiry (3 days in seconds).
pub const WARN_WINDOW_SECS: u64 = 3 * 86_400;

/// Per-minute rate-limit sliding window (`BP-14.3.3.1`).
pub const RATE_WINDOW_SECS: u64 = 60;

/// After this many failed reconnects, show the app's own help page and offer a person to ask.
pub const MAX_RECONNECT_FAILURES: u32 = 2;

const INTERNAL: [&str; 7] = [
    "audit", "builder", "hash", "ledger", "receipt", "sandbox", "agent",
];

const PREFIX_OK: &str = "health_ok:";
const PREFIX_WARN: &str = "health_warn:";
const PREFIX_EXPIRED: &str = "health_expired:";
const PREFIX_UNHEALTHY: &str = "health_unhealthy:";
const PREFIX_UNKNOWN: &str = "health_unknown:";
const PREFIX_RATE_LIMITED: &str = "health_rate_limited:";
const PREFIX_RECONNECTED: &str = "health_reconnected:";
const PREFIX_RECONNECT_FAIL: &str = "health_reconnect_failed:";
const PREFIX_PAUSED: &str = "health_paused:";
const PREFIX_RESUMED: &str = "health_resumed:";

fn pick<'a>(lang: Lang, en: &'a str, id: &'a str) -> &'a str {
    match lang {
        Lang::English => en,
        Lang::Indonesian => id,
    }
}

fn encode_ts(ts: u64) -> String {
    format!("t{ts:x}")
}

fn decode_ts(s: &str) -> Option<u64> {
    let hex = s.strip_prefix('t')?;
    u64::from_str_radix(hex, 16).ok()
}

fn format_wib_date(ts: u64, lang: Lang) -> String {
    let Ok(i) = i64::try_from(ts) else {
        return pick(lang, "soon", "segera").to_string();
    };
    let stamp = wib_timestamp(i);
    let Some(year) = stamp.get(0..4) else {
        return pick(lang, "soon", "segera").to_string();
    };
    let Some(month) = stamp.get(5..7).and_then(|m| m.parse::<usize>().ok()) else {
        return pick(lang, "soon", "segera").to_string();
    };
    let Some(day) = stamp.get(8..10).and_then(|d| d.parse::<u8>().ok()) else {
        return pick(lang, "soon", "segera").to_string();
    };
    let months = match lang {
        Lang::English => [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ],
        Lang::Indonesian => [
            "Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des",
        ],
    };
    let Some(m_name) = month.checked_sub(1).and_then(|idx| months.get(idx)) else {
        return pick(lang, "soon", "segera").to_string();
    };
    format!("{day} {m_name} {year}")
}

/// Traffic-light health indicator shown to the owner (`F-CN-11`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HealthLevel {
    Green,
    Yellow,
    Red,
}

/// Detailed synthetic health state for one connected app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HealthStatus {
    Unknown,
    Healthy {
        last_ok_at: u64,
        expires_at: Option<u64>,
        expiry_guessed: bool,
    },
    ExpiringSoon {
        last_ok_at: u64,
        expires_at: u64,
        expiry_guessed: bool,
    },
    Expired {
        expired_at: u64,
        paused_workflows: BTreeSet<String>,
    },
    Revoked {
        paused_workflows: BTreeSet<String>,
    },
    SuspectBlocked {
        paused_workflows: BTreeSet<String>,
    },
    Unhealthy {
        failed_at: u64,
        reconnect_failures: u32,
        paused_workflows: BTreeSet<String>,
    },
    RateLimited {
        retry_after_secs: u64,
        delayed_count: u32,
    },
}

impl HealthStatus {
    pub fn level(&self) -> HealthLevel {
        match self {
            HealthStatus::Healthy {
                expiry_guessed: false,
                ..
            } => HealthLevel::Green,
            HealthStatus::Healthy {
                expiry_guessed: true,
                ..
            }
            | HealthStatus::ExpiringSoon { .. } => HealthLevel::Yellow,
            HealthStatus::Unknown
            | HealthStatus::Expired { .. }
            | HealthStatus::Revoked { .. }
            | HealthStatus::SuspectBlocked { .. }
            | HealthStatus::Unhealthy { .. }
            | HealthStatus::RateLimited { .. } => HealthLevel::Red,
        }
    }
}

/// Why a send or workflow run was held because of connector health (fail closed).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HealthBlock {
    Unknown,
    Expired,
    Revoked,
    SuspectBlocked,
    Unhealthy,
    RateLimited { retry_after_secs: u64 },
    ClockUnavailable,
    Unreadable,
}

impl HealthBlock {
    pub fn code(self) -> &'static str {
        match self {
            HealthBlock::Unknown => "health_unknown",
            HealthBlock::Expired => "health_expired",
            HealthBlock::Revoked => "health_revoked",
            HealthBlock::SuspectBlocked => "health_suspect_blocked",
            HealthBlock::Unhealthy => "health_unhealthy",
            HealthBlock::RateLimited { .. } => "health_rate_limited",
            HealthBlock::ClockUnavailable => "health_clock_unavailable",
            HealthBlock::Unreadable => "health_unreadable",
        }
    }

    /// Plain business words for the owner in English or Indonesian.
    pub fn owner_message(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (HealthBlock::Unknown, Lang::English) => {
                "Reeve has not confirmed this app connection yet, so nothing was sent."
            }
            (HealthBlock::Unknown, Lang::Indonesian) => {
                "Reeve belum bisa memastikan sambungan aplikasi ini, jadi tidak ada yang dikirim."
            }
            (HealthBlock::Expired, Lang::English) => {
                "This app sign-in expired, so its work is paused until you reconnect."
            }
            (HealthBlock::Expired, Lang::Indonesian) => {
                "Masuk ke aplikasi ini sudah kedaluwarsa, jadi pekerjaannya dijeda sampai Anda sambungkan lagi."
            }
            (HealthBlock::Revoked, Lang::English) => {
                "This app was disconnected, so affected work stopped and nothing was sent."
            }
            (HealthBlock::Revoked, Lang::Indonesian) => {
                "Aplikasi ini sudah diputus, jadi pekerjaan terkait dihentikan dan tidak ada yang dikirim."
            }
            (HealthBlock::SuspectBlocked, Lang::English) => {
                "This app was blocked for safety, so all of its actions are stopped."
            }
            (HealthBlock::SuspectBlocked, Lang::Indonesian) => {
                "Aplikasi ini diblokir demi keamanan, jadi semua tindakannya dihentikan."
            }
            (HealthBlock::Unhealthy, Lang::English) => {
                "This app is not answering right now, so its work is paused and nothing was sent."
            }
            (HealthBlock::Unhealthy, Lang::Indonesian) => {
                "Aplikasi ini sedang tidak merespons, jadi pekerjaannya dijeda dan tidak ada yang dikirim."
            }
            (HealthBlock::RateLimited { .. }, Lang::English) => {
                "This app reached its per-minute limit, so the remaining messages wait their turn."
            }
            (HealthBlock::RateLimited { .. }, Lang::Indonesian) => {
                "Aplikasi ini mencapai batas per menitnya, jadi pesan lainnya menunggu giliran."
            }
            (HealthBlock::ClockUnavailable, Lang::English) => {
                "Reeve could not check the time for this app connection, so nothing was sent."
            }
            (HealthBlock::ClockUnavailable, Lang::Indonesian) => {
                "Reeve tidak bisa memeriksa waktu untuk sambungan aplikasi ini, jadi tidak ada yang dikirim."
            }
            (HealthBlock::Unreadable, Lang::English) => {
                "Reeve could not verify the saved app health record, so nothing was sent."
            }
            (HealthBlock::Unreadable, Lang::Indonesian) => {
                "Reeve tidak bisa memverifikasi catatan kesehatan aplikasi, jadi tidak ada yang dikirim."
            }
        }
    }
}

impl fmt::Display for HealthBlock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.owner_message(Lang::English))
    }
}

impl std::error::Error for HealthBlock {}

/// Synthetic health check inputs for one connected app (`BP-14.3.1`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectorFacts {
    pub connector_id: String,
    pub app_name_en: String,
    pub app_name_id: String,
    pub expires_at: Option<u64>,
    pub probe_ok: bool,
    pub per_minute_limit: Option<u32>,
    pub help_url: Option<String>,
}

/// Errors returned by health check or reconnect operations.
#[derive(Debug)]
pub enum HealthOpError {
    InvalidInput(&'static str),
    ClockUnavailable,
    LedgerUnreadable,
    WrongRole,
    NoPasskey,
    NotRegistered(String),
    SuspectBlocked(String),
    ConsentMissing(String),
    Receipt(GuardError),
}

impl HealthOpError {
    pub fn owner_message(&self, lang: Lang) -> &'static str {
        match (self, lang) {
            (HealthOpError::WrongRole, Lang::English) => {
                "Only the owner or a manager can reconnect an app."
            }
            (HealthOpError::WrongRole, Lang::Indonesian) => {
                "Hanya pemilik atau manajer yang bisa menyambungkan aplikasi lagi."
            }
            (HealthOpError::NoPasskey, Lang::English) => "Reconnecting an app needs your passkey.",
            (HealthOpError::NoPasskey, Lang::Indonesian) => {
                "Menyambungkan aplikasi lagi memerlukan passkey Anda."
            }
            (HealthOpError::ClockUnavailable, Lang::English) => {
                "Reeve could not read the time, so nothing was changed."
            }
            (HealthOpError::ClockUnavailable, Lang::Indonesian) => {
                "Reeve tidak bisa membaca waktu, jadi tidak ada yang diubah."
            }
            (HealthOpError::SuspectBlocked(_), Lang::English) => {
                "This app is blocked for safety and cannot be reconnected yet."
            }
            (HealthOpError::SuspectBlocked(_), Lang::Indonesian) => {
                "Aplikasi ini diblokir demi keamanan dan belum bisa disambungkan lagi."
            }
            (HealthOpError::ConsentMissing(_), Lang::English) => {
                "Approve the app permissions again before reconnecting."
            }
            (HealthOpError::ConsentMissing(_), Lang::Indonesian) => {
                "Setujui izin aplikasi lagi sebelum menyambungkan ulang."
            }
            (_, Lang::English) => {
                "Reeve could not update the app connection safely, so it stays paused."
            }
            (_, Lang::Indonesian) => {
                "Reeve tidak bisa memperbarui sambungan aplikasi dengan aman, jadi tetap dijeda."
            }
        }
    }
}

impl fmt::Display for HealthOpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HealthOpError::InvalidInput(why) => write!(f, "invalid connector health input: {why}"),
            HealthOpError::ClockUnavailable => write!(f, "clock unavailable"),
            HealthOpError::LedgerUnreadable => write!(f, "ledger unreadable"),
            HealthOpError::WrongRole => write!(f, "role may not reconnect connector"),
            HealthOpError::NoPasskey => write!(f, "passkey required"),
            HealthOpError::NotRegistered(id) => write!(f, "connector {id} is not registered"),
            HealthOpError::SuspectBlocked(id) => write!(f, "connector {id} is suspect-blocked"),
            HealthOpError::ConsentMissing(id) => {
                write!(f, "connector {id} has no active permission in store")
            }
            HealthOpError::Receipt(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for HealthOpError {}

#[derive(Debug, Clone)]
struct ConnectorEntry {
    connector_id: String,
    app_name_en: String,
    app_name_id: String,
    status: HealthStatus,
    per_minute_limit: Option<u32>,
    help_url: Option<String>,
    recent_calls: VecDeque<u64>,
    delayed_count: u32,
    reconnect_failures: u32,
    paused_workflows: BTreeSet<String>,
}

/// P2 reconnect prompt (`F-CN-11`), single or batched when multiple apps expire the same day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconnectPrompt {
    pub connector_ids: Vec<String>,
    pub question: String,
    pub options: Vec<Choice>,
    pub reason: String,
    pub impact: String,
    pub risk: String,
    pub cost: String,
    pub default_line: String,
    pub undo_line: String,
}

/// Plain owner-facing row for one connected app (`F-CN-11`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectorHealthRow {
    pub connector_id: String,
    pub app_name: String,
    pub level: HealthLevel,
    pub status_line: String,
    pub paused_workflows: Vec<String>,
    pub guessed_expiry_note: Option<String>,
    pub rate_limit_note: Option<String>,
    pub reconnect_help_note: Option<String>,
    pub help_url: Option<String>,
}

/// Result of one daily check sweep.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DailyHealthReport {
    pub rows: Vec<ConnectorHealthRow>,
    pub paused_workflows: BTreeSet<String>,
    pub prompts: Vec<ReconnectPrompt>,
}

/// Outcome of an owner reconnect attempt (`BP-14.3.2`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReconnectResult {
    Restored {
        resumed_workflows: BTreeSet<String>,
    },
    Failed {
        attempts: u32,
        show_help: bool,
        help_url: Option<String>,
        message_en: String,
        message_id: String,
    },
}

fn validate_label(s: &str, field: &'static str) -> Result<(), HealthOpError> {
    if s.trim().is_empty() || looks_secret(s) {
        return Err(HealthOpError::InvalidInput(field));
    }
    Ok(())
}

/// Tracks synthetic connector health, expiry, rate limits, and paused work.
#[derive(Debug, Default, Clone)]
pub struct ConnectorHealthMonitor {
    entries: BTreeMap<String, ConnectorEntry>,
}

impl ConnectorHealthMonitor {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a connector with unknown health until a daily check or reconnect succeeds.
    pub fn register(
        &mut self,
        connector_id: &str,
        app_name_en: &str,
        app_name_id: &str,
        per_minute_limit: Option<u32>,
        help_url: Option<&str>,
    ) -> Result<(), HealthOpError> {
        validate_label(connector_id, "connector_id")?;
        validate_label(app_name_en, "app_name_en")?;
        validate_label(app_name_id, "app_name_id")?;
        if let Some(url) = help_url {
            validate_label(url, "help_url")?;
        }
        self.entries
            .entry(connector_id.to_string())
            .and_modify(|e| {
                e.app_name_en = app_name_en.to_string();
                e.app_name_id = app_name_id.to_string();
                e.per_minute_limit = per_minute_limit;
                e.help_url = help_url.map(str::to_string);
            })
            .or_insert_with(|| ConnectorEntry {
                connector_id: connector_id.to_string(),
                app_name_en: app_name_en.to_string(),
                app_name_id: app_name_id.to_string(),
                status: HealthStatus::Unknown,
                per_minute_limit,
                help_url: help_url.map(str::to_string),
                recent_calls: VecDeque::new(),
                delayed_count: 0,
                reconnect_failures: 0,
                paused_workflows: BTreeSet::new(),
            });
        Ok(())
    }

    /// Current health status for a registered connector, or [`HealthStatus::Unknown`].
    pub fn status(&self, connector_id: &str) -> HealthStatus {
        self.entries
            .get(connector_id)
            .map(|e| e.status.clone())
            .unwrap_or(HealthStatus::Unknown)
    }

    /// Sync revoked and suspect-blocked permissions from [`FakePermissionStore`] and the ledger.
    pub fn sync_from_consent<S: Store>(
        &mut self,
        store: &FakePermissionStore,
        ledger: &Ledger<S>,
    ) -> Result<(), HealthOpError> {
        let entries = ledger
            .store()
            .entries()
            .map_err(|_| HealthOpError::LedgerUnreadable)?;
        if verify(&entries).is_err() {
            return Err(HealthOpError::LedgerUnreadable);
        }
        for (id, entry) in &mut self.entries {
            let consent = connector_state(ledger, id);
            if store.is_suspect_blocked(id) || matches!(consent, ConnectorState::SuspectBlocked) {
                entry.paused_workflows.extend(store.affected_workflows(id));
                entry.status = HealthStatus::SuspectBlocked {
                    paused_workflows: entry.paused_workflows.clone(),
                };
            } else if matches!(
                consent,
                ConnectorState::Revoked | ConnectorState::NotGranted
            ) || store.permission(id).is_none()
            {
                entry.paused_workflows.extend(store.affected_workflows(id));
                if !matches!(entry.status, HealthStatus::Unknown) {
                    entry.status = HealthStatus::Revoked {
                        paused_workflows: entry.paused_workflows.clone(),
                    };
                }
            }
        }
        Ok(())
    }

    /// Run a daily synthetic health check across connected apps (`BP-14.3.1`), recording receipts
    /// in the ledger and pausing workflows whose connector expired, failed, or was revoked.
    pub fn run_daily_check<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        store: &FakePermissionStore,
        now: Option<u64>,
        facts: &[ConnectorFacts],
        lang: Lang,
    ) -> Result<DailyHealthReport, HealthOpError> {
        let now = now.ok_or(HealthOpError::ClockUnavailable)?;
        let entries = ledger
            .store()
            .entries()
            .map_err(|_| HealthOpError::LedgerUnreadable)?;
        if verify(&entries).is_err() {
            return Err(HealthOpError::LedgerUnreadable);
        }

        let mut paused_all = BTreeSet::new();
        for f in facts {
            self.register(
                &f.connector_id,
                &f.app_name_en,
                &f.app_name_id,
                f.per_minute_limit,
                f.help_url.as_deref(),
            )?;
            let mut affected = store.affected_workflows(&f.connector_id);
            if let Some(existing) = self.entries.get(&f.connector_id) {
                affected.extend(existing.paused_workflows.iter().cloned());
            }

            let consent = connector_state(ledger, &f.connector_id);
            if store.is_suspect_blocked(&f.connector_id)
                || matches!(consent, ConnectorState::SuspectBlocked)
            {
                let entry = self.entries.get_mut(&f.connector_id).unwrap();
                entry.paused_workflows = affected.clone();
                entry.status = HealthStatus::SuspectBlocked {
                    paused_workflows: affected.clone(),
                };
                paused_all.extend(affected);
                continue;
            }
            if matches!(
                consent,
                ConnectorState::Revoked | ConnectorState::NotGranted
            ) || store.permission(&f.connector_id).is_none()
            {
                let entry = self.entries.get_mut(&f.connector_id).unwrap();
                entry.paused_workflows = affected.clone();
                entry.status = HealthStatus::Revoked {
                    paused_workflows: affected.clone(),
                };
                paused_all.extend(affected.clone());
                for wf in &affected {
                    append_health_op(
                        ledger,
                        scanner,
                        now,
                        format!("health:pause:{}:{wf}:{now}", f.connector_id),
                        OperationEvent::Blocked,
                        format!("{PREFIX_PAUSED}{wf}"),
                        &f.connector_id,
                        sha256_hex(wf.as_bytes()),
                    )?;
                }
                continue;
            }

            if let Some(exp) = f.expires_at {
                if now >= exp {
                    let entry = self.entries.get_mut(&f.connector_id).unwrap();
                    entry.paused_workflows = affected.clone();
                    entry.status = HealthStatus::Expired {
                        expired_at: exp,
                        paused_workflows: affected.clone(),
                    };
                    paused_all.extend(affected.clone());
                    append_health_op(
                        ledger,
                        scanner,
                        now,
                        format!("health:expired:{}:{now}", f.connector_id),
                        OperationEvent::Blocked,
                        format!("{PREFIX_EXPIRED}{}:{}", f.connector_id, encode_ts(exp)),
                        &f.connector_id,
                        sha256_hex(f.connector_id.as_bytes()),
                    )?;
                    for wf in &affected {
                        append_health_op(
                            ledger,
                            scanner,
                            now,
                            format!("health:pause:{}:{wf}:{now}", f.connector_id),
                            OperationEvent::Blocked,
                            format!("{PREFIX_PAUSED}{wf}"),
                            &f.connector_id,
                            sha256_hex(wf.as_bytes()),
                        )?;
                    }
                    continue;
                }
            }

            if !f.probe_ok {
                let entry = self.entries.get_mut(&f.connector_id).unwrap();
                entry.paused_workflows = affected.clone();
                let reconnect_failures = entry.reconnect_failures;
                entry.status = HealthStatus::Unhealthy {
                    failed_at: now,
                    reconnect_failures,
                    paused_workflows: affected.clone(),
                };
                paused_all.extend(affected.clone());
                append_health_op(
                    ledger,
                    scanner,
                    now,
                    format!("health:unhealthy:{}:{now}", f.connector_id),
                    OperationEvent::Blocked,
                    format!("{PREFIX_UNHEALTHY}{}", f.connector_id),
                    &f.connector_id,
                    sha256_hex(f.connector_id.as_bytes()),
                )?;
                for wf in &affected {
                    append_health_op(
                        ledger,
                        scanner,
                        now,
                        format!("health:pause:{}:{wf}:{now}", f.connector_id),
                        OperationEvent::Blocked,
                        format!("{PREFIX_PAUSED}{wf}"),
                        &f.connector_id,
                        sha256_hex(wf.as_bytes()),
                    )?;
                }
                continue;
            }

            let expiry_guessed = f.expires_at.is_none();
            if let Some(exp) = f.expires_at {
                if exp.saturating_sub(now) <= WARN_WINDOW_SECS {
                    let entry = self.entries.get_mut(&f.connector_id).unwrap();
                    entry.status = HealthStatus::ExpiringSoon {
                        last_ok_at: now,
                        expires_at: exp,
                        expiry_guessed,
                    };
                    append_health_op(
                        ledger,
                        scanner,
                        now,
                        format!("health:warn:{}:{now}", f.connector_id),
                        OperationEvent::MessageLogged,
                        format!("{PREFIX_WARN}{}:{}", f.connector_id, encode_ts(exp)),
                        &f.connector_id,
                        sha256_hex(f.connector_id.as_bytes()),
                    )?;
                    continue;
                }
            }

            let entry = self.entries.get_mut(&f.connector_id).unwrap();
            entry.status = HealthStatus::Healthy {
                last_ok_at: now,
                expires_at: f.expires_at,
                expiry_guessed,
            };
            let suffix = f
                .expires_at
                .map(|exp| format!(":{}", encode_ts(exp)))
                .unwrap_or_default();
            append_health_op(
                ledger,
                scanner,
                now,
                format!("health:ok:{}:{now}", f.connector_id),
                OperationEvent::MessageLogged,
                format!("{PREFIX_OK}{}{suffix}", f.connector_id),
                &f.connector_id,
                sha256_hex(f.connector_id.as_bytes()),
            )?;
        }

        Ok(DailyHealthReport {
            rows: self.owner_summary(Some(now), lang),
            paused_workflows: paused_all,
            prompts: self.reconnect_prompts(Some(now), lang),
        })
    }

    /// Record an explicit `Unknown` health marker in the ledger so restarts fail closed too.
    pub fn record_unknown<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        connector_id: &str,
    ) -> Result<(), HealthOpError> {
        let now = now.ok_or(HealthOpError::ClockUnavailable)?;
        let entries = ledger
            .store()
            .entries()
            .map_err(|_| HealthOpError::LedgerUnreadable)?;
        if verify(&entries).is_err() {
            return Err(HealthOpError::LedgerUnreadable);
        }
        if let Some(entry) = self.entries.get_mut(connector_id) {
            entry.status = HealthStatus::Unknown;
        }
        append_health_op(
            ledger,
            scanner,
            now,
            format!("health:unknown:{connector_id}:{now}"),
            OperationEvent::Blocked,
            format!("{PREFIX_UNKNOWN}{connector_id}"),
            connector_id,
            sha256_hex(connector_id.as_bytes()),
        )
    }

    /// Fail-closed check before sending through `connector_id` for `workflow_id`.
    /// Unknown or unhealthy connectors always return `Err(HealthBlock::...)`.
    pub fn check_send<S: Store>(
        &mut self,
        store: &FakePermissionStore,
        ledger: &Ledger<S>,
        now: Option<u64>,
        connector_id: &str,
        workflow_id: &str,
    ) -> Result<(), HealthBlock> {
        let now = now.ok_or(HealthBlock::ClockUnavailable)?;
        let entries = ledger
            .store()
            .entries()
            .map_err(|_| HealthBlock::Unreadable)?;
        if verify(&entries).is_err() {
            return Err(HealthBlock::Unreadable);
        }
        if store.is_suspect_blocked(connector_id)
            || matches!(
                connector_state(ledger, connector_id),
                ConnectorState::SuspectBlocked
            )
        {
            return Err(HealthBlock::SuspectBlocked);
        }
        if store.permission(connector_id).is_none()
            || matches!(
                connector_state(ledger, connector_id),
                ConnectorState::Revoked | ConnectorState::NotGranted
            )
        {
            return Err(HealthBlock::Revoked);
        }

        let Some(entry) = self.entries.get_mut(connector_id) else {
            return Err(HealthBlock::Unknown);
        };
        if entry.paused_workflows.contains(workflow_id) {
            return Err(match entry.status {
                HealthStatus::Expired { .. } => HealthBlock::Expired,
                HealthStatus::Revoked { .. } => HealthBlock::Revoked,
                HealthStatus::SuspectBlocked { .. } => HealthBlock::SuspectBlocked,
                _ => HealthBlock::Unhealthy,
            });
        }
        match &entry.status {
            HealthStatus::Unknown => return Err(HealthBlock::Unknown),
            HealthStatus::Expired { .. } => return Err(HealthBlock::Expired),
            HealthStatus::Revoked { .. } => return Err(HealthBlock::Revoked),
            HealthStatus::SuspectBlocked { .. } => return Err(HealthBlock::SuspectBlocked),
            HealthStatus::Unhealthy { .. } => return Err(HealthBlock::Unhealthy),
            HealthStatus::Healthy {
                expires_at: Some(exp),
                ..
            }
            | HealthStatus::ExpiringSoon {
                expires_at: exp, ..
            } if now >= *exp => {
                return Err(HealthBlock::Expired);
            }
            HealthStatus::RateLimited {
                retry_after_secs, ..
            } => {
                return Err(HealthBlock::RateLimited {
                    retry_after_secs: *retry_after_secs,
                });
            }
            HealthStatus::Healthy { .. } | HealthStatus::ExpiringSoon { .. } => {}
        }

        if let Some(limit) = entry.per_minute_limit {
            while let Some(&front) = entry.recent_calls.front() {
                if now.saturating_sub(front) >= RATE_WINDOW_SECS {
                    entry.recent_calls.pop_front();
                } else {
                    break;
                }
            }
            if limit == 0 || entry.recent_calls.len() >= limit as usize {
                let retry_after_secs = entry
                    .recent_calls
                    .front()
                    .map(|&oldest| {
                        RATE_WINDOW_SECS
                            .saturating_sub(now.saturating_sub(oldest))
                            .max(1)
                    })
                    .unwrap_or(RATE_WINDOW_SECS);
                entry.delayed_count = entry.delayed_count.saturating_add(1);
                return Err(HealthBlock::RateLimited { retry_after_secs });
            }
        }
        Ok(())
    }

    /// Consume one per-minute rate slot for `connector_id`, or record a rate-limit hold in the
    /// ledger (`BP-14.3.3.1`, `BP-14.3.3.2`).
    pub fn acquire_rate_slot<S: Store>(
        &mut self,
        store: &FakePermissionStore,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        connector_id: &str,
        workflow_id: &str,
    ) -> Result<(), HealthBlock> {
        let res = self.check_send(store, ledger, now, connector_id, workflow_id);
        match res {
            Ok(()) => {
                let t = now.ok_or(HealthBlock::ClockUnavailable)?;
                if let Some(entry) = self.entries.get_mut(connector_id) {
                    entry.recent_calls.push_back(t);
                }
                Ok(())
            }
            Err(HealthBlock::RateLimited { retry_after_secs }) => {
                if let Some(t) = now {
                    let until = t.saturating_add(retry_after_secs);
                    let _ = append_health_op(
                        ledger,
                        scanner,
                        t,
                        format!("health:ratelimit:{connector_id}:{t}"),
                        OperationEvent::Blocked,
                        format!("{PREFIX_RATE_LIMITED}{connector_id}:{}", encode_ts(until)),
                        connector_id,
                        sha256_hex(connector_id.as_bytes()),
                    );
                }
                Err(HealthBlock::RateLimited { retry_after_secs })
            }
            Err(other) => Err(other),
        }
    }

    /// Attempt to reconnect a connector and resume paused workflows without duplicating sends
    /// (`BP-14.3.2`, `SEQ-CN-11`).
    #[allow(clippy::too_many_arguments)]
    pub fn reconnect<S: Store>(
        &mut self,
        store: &FakePermissionStore,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        role: Role,
        passkey: Option<PasskeyRecord<'_>>,
        connector_id: &str,
        new_expires_at: Option<u64>,
        reconnect_ok: bool,
    ) -> Result<ReconnectResult, HealthOpError> {
        if !role.may_decide() {
            return Err(HealthOpError::WrongRole);
        }
        let now = now.ok_or(HealthOpError::ClockUnavailable)?;
        let _passkey = passkey
            .filter(|p| credential_ok(p.credential_id))
            .ok_or(HealthOpError::NoPasskey)?;
        let entries = ledger
            .store()
            .entries()
            .map_err(|_| HealthOpError::LedgerUnreadable)?;
        if verify(&entries).is_err() {
            return Err(HealthOpError::LedgerUnreadable);
        }
        if store.is_suspect_blocked(connector_id)
            || matches!(
                connector_state(ledger, connector_id),
                ConnectorState::SuspectBlocked
            )
        {
            return Err(HealthOpError::SuspectBlocked(connector_id.to_string()));
        }
        if store.permission(connector_id).is_none()
            || !matches!(
                connector_state(ledger, connector_id),
                ConnectorState::Granted { .. }
            )
        {
            return Err(HealthOpError::ConsentMissing(connector_id.to_string()));
        }
        if !self.entries.contains_key(connector_id) {
            return Err(HealthOpError::NotRegistered(connector_id.to_string()));
        }

        if reconnect_ok {
            let resumed = {
                let entry = self.entries.get_mut(connector_id).unwrap();
                let resumed = std::mem::take(&mut entry.paused_workflows);
                entry.reconnect_failures = 0;
                entry.delayed_count = 0;
                entry.recent_calls.clear();
                entry.status = HealthStatus::Healthy {
                    last_ok_at: now,
                    expires_at: new_expires_at,
                    expiry_guessed: new_expires_at.is_none(),
                };
                resumed
            };
            let suffix = new_expires_at
                .map(|exp| format!(":{}", encode_ts(exp)))
                .unwrap_or_default();
            append_health_op(
                ledger,
                scanner,
                now,
                format!("health:reconnect:{connector_id}:{now}"),
                OperationEvent::MessageLogged,
                format!("{PREFIX_RECONNECTED}{connector_id}{suffix}"),
                connector_id,
                sha256_hex(connector_id.as_bytes()),
            )?;
            for wf in &resumed {
                append_health_op(
                    ledger,
                    scanner,
                    now,
                    format!("health:resume:{connector_id}:{wf}:{now}"),
                    OperationEvent::MessageLogged,
                    format!("{PREFIX_RESUMED}{wf}"),
                    connector_id,
                    sha256_hex(wf.as_bytes()),
                )?;
            }
            return Ok(ReconnectResult::Restored {
                resumed_workflows: resumed,
            });
        }

        let (attempts, help_url, paused, app_en, app_id) = {
            let entry = self.entries.get_mut(connector_id).unwrap();
            entry.reconnect_failures = entry.reconnect_failures.saturating_add(1);
            entry
                .paused_workflows
                .extend(store.affected_workflows(connector_id));
            let paused = entry.paused_workflows.clone();
            entry.status = HealthStatus::Unhealthy {
                failed_at: now,
                reconnect_failures: entry.reconnect_failures,
                paused_workflows: paused.clone(),
            };
            (
                entry.reconnect_failures,
                entry.help_url.clone(),
                paused,
                entry.app_name_en.clone(),
                entry.app_name_id.clone(),
            )
        };
        append_health_op(
            ledger,
            scanner,
            now,
            format!("health:reconnect_fail:{connector_id}:{now}:{attempts}"),
            OperationEvent::Blocked,
            format!("{PREFIX_RECONNECT_FAIL}{connector_id}"),
            connector_id,
            sha256_hex(connector_id.as_bytes()),
        )?;
        for wf in &paused {
            append_health_op(
                ledger,
                scanner,
                now,
                format!("health:pause:{connector_id}:{wf}:{now}"),
                OperationEvent::Blocked,
                format!("{PREFIX_PAUSED}{wf}"),
                connector_id,
                sha256_hex(wf.as_bytes()),
            )?;
        }
        let show_help = attempts >= MAX_RECONNECT_FAILURES;
        let (message_en, message_id) = if show_help {
            (
                format!(
                    "{app_en} could not reconnect twice. Open the app help page or ask a person to help."
                ),
                format!(
                    "{app_id} gagal disambungkan dua kali. Buka halaman bantuan aplikasi atau minta seseorang membantu."
                ),
            )
        } else {
            (
                format!("{app_en} could not reconnect yet. Nothing was sent."),
                format!("{app_id} belum bisa disambungkan lagi. Tidak ada yang dikirim."),
            )
        };
        Ok(ReconnectResult::Failed {
            attempts,
            show_help,
            help_url,
            message_en,
            message_id,
        })
    }

    /// Plain-words traffic-light summary for the owner (`F-CN-11`).
    pub fn owner_summary(&self, now: Option<u64>, lang: Lang) -> Vec<ConnectorHealthRow> {
        let mut rows = Vec::new();
        for entry in self.entries.values() {
            let app = match lang {
                Lang::English => &entry.app_name_en,
                Lang::Indonesian => &entry.app_name_id,
            };
            let (level, status_line, guessed_expiry_note) = match &entry.status {
                HealthStatus::Unknown => (
                    HealthLevel::Red,
                    match lang {
                        Lang::English => format!("{app}: not checked yet, nothing is sent"),
                        Lang::Indonesian => {
                            format!("{app}: belum diperiksa, tidak ada yang dikirim")
                        }
                    },
                    None,
                ),
                HealthStatus::Healthy {
                    expires_at: Some(exp),
                    ..
                } if now.is_some_and(|t| t >= *exp) => (
                    HealthLevel::Red,
                    match lang {
                        Lang::English => {
                            format!("{app}: sign-in expired, paused until you reconnect")
                        }
                        Lang::Indonesian => {
                            format!("{app}: masuk kedaluwarsa, dijeda sampai disambungkan lagi")
                        }
                    },
                    None,
                ),
                HealthStatus::Healthy { expiry_guessed, .. } => {
                    let level = if *expiry_guessed {
                        HealthLevel::Yellow
                    } else {
                        HealthLevel::Green
                    };
                    let line = match lang {
                        Lang::English => format!("{app}: working"),
                        Lang::Indonesian => format!("{app}: berfungsi"),
                    };
                    let note = expiry_guessed.then(|| {
                        pick(
                            lang,
                            "This app gives no expiry date, so Reeve checks with one harmless read each day as a guess.",
                            "Aplikasi ini tidak memberi tanggal kedaluwarsa, jadi Reeve mengecek lewat satu bacaan aman setiap hari sebagai perkiraan.",
                        )
                        .to_string()
                    });
                    (level, line, note)
                }
                HealthStatus::ExpiringSoon {
                    expires_at,
                    expiry_guessed,
                    ..
                } => {
                    let when = format_wib_date(*expires_at, lang);
                    let line = match lang {
                        Lang::English => format!("{app}: sign in again by {when}"),
                        Lang::Indonesian => format!("{app}: masuk lagi sebelum {when}"),
                    };
                    let note = expiry_guessed.then(|| {
                        pick(
                            lang,
                            "This expiry date is a guess because the app does not share one.",
                            "Tanggal kedaluwarsa ini perkiraan karena aplikasi tidak memberikannya.",
                        )
                        .to_string()
                    });
                    (HealthLevel::Yellow, line, note)
                }
                HealthStatus::Expired { .. } => (
                    HealthLevel::Red,
                    match lang {
                        Lang::English => {
                            format!("{app}: sign-in expired, paused until you reconnect")
                        }
                        Lang::Indonesian => {
                            format!("{app}: masuk kedaluwarsa, dijeda sampai disambungkan lagi")
                        }
                    },
                    None,
                ),
                HealthStatus::Revoked { .. } => (
                    HealthLevel::Red,
                    match lang {
                        Lang::English => {
                            format!("{app}: disconnected, paused until approved again")
                        }
                        Lang::Indonesian => {
                            format!("{app}: diputus, dijeda sampai disetujui lagi")
                        }
                    },
                    None,
                ),
                HealthStatus::SuspectBlocked { .. } => (
                    HealthLevel::Red,
                    match lang {
                        Lang::English => format!("{app}: blocked for safety"),
                        Lang::Indonesian => format!("{app}: diblokir demi keamanan"),
                    },
                    None,
                ),
                HealthStatus::Unhealthy { .. } => (
                    HealthLevel::Red,
                    match lang {
                        Lang::English => format!("{app}: not answering, paused until fixed"),
                        Lang::Indonesian => {
                            format!("{app}: tidak merespons, dijeda sampai diperbaiki")
                        }
                    },
                    None,
                ),
                HealthStatus::RateLimited {
                    retry_after_secs, ..
                } => (
                    HealthLevel::Red,
                    match lang {
                        Lang::English => {
                            format!("{app}: busy limit reached, waiting {retry_after_secs} seconds")
                        }
                        Lang::Indonesian => format!(
                            "{app}: batas sibuk tercapai, menunggu {retry_after_secs} detik"
                        ),
                    },
                    None,
                ),
            };

            let rate_limit_note = (entry.delayed_count > 0).then(|| match lang {
                Lang::English => format!(
                    "{} actions waited for this app's per-minute limit.",
                    entry.delayed_count
                ),
                Lang::Indonesian => format!(
                    "{} tindakan menunggu giliran karena batas per menit aplikasi ini.",
                    entry.delayed_count
                ),
            });

            let reconnect_help_note = (entry.reconnect_failures >= MAX_RECONNECT_FAILURES).then(|| {
                pick(
                    lang,
                    "Reconnect failed twice. Open the app's help page or ask a person to check it.",
                    "Penyambungan ulang gagal dua kali. Buka halaman bantuan aplikasi atau minta seseorang memeriksa.",
                )
                .to_string()
            });

            rows.push(ConnectorHealthRow {
                connector_id: entry.connector_id.clone(),
                app_name: app.clone(),
                level,
                status_line,
                paused_workflows: entry.paused_workflows.iter().cloned().collect(),
                guessed_expiry_note,
                rate_limit_note,
                reconnect_help_note,
                help_url: (entry.reconnect_failures >= MAX_RECONNECT_FAILURES)
                    .then(|| entry.help_url.clone())
                    .flatten(),
            });
        }
        rows
    }

    /// Build P2 reconnect decision prompts (`F-CN-11`). Multiple apps expiring on the same WIB
    /// day are combined into one message instead of spamming separate alerts.
    pub fn reconnect_prompts(&self, now: Option<u64>, lang: Lang) -> Vec<ReconnectPrompt> {
        let mut by_day: BTreeMap<String, Vec<(&ConnectorEntry, u64)>> = BTreeMap::new();
        for entry in self.entries.values() {
            if let HealthStatus::ExpiringSoon { expires_at, .. } = entry.status {
                if now.is_some_and(|t| t >= expires_at) {
                    continue;
                }
                let day = format_wib_date(expires_at, lang);
                by_day.entry(day).or_default().push((entry, expires_at));
            }
        }
        let mut out = Vec::new();
        for (day, items) in by_day {
            let connector_ids: Vec<String> =
                items.iter().map(|(e, _)| e.connector_id.clone()).collect();
            let names: Vec<&str> = items
                .iter()
                .map(|(e, _)| match lang {
                    Lang::English => e.app_name_en.as_str(),
                    Lang::Indonesian => e.app_name_id.as_str(),
                })
                .collect();
            let joined = names.join(", ");
            let question = if items.len() == 1 {
                match lang {
                    Lang::English => format!("{joined} needs a sign-in by {day}. Reconnect now?"),
                    Lang::Indonesian => {
                        format!("{joined} perlu masuk lagi sebelum {day}. Sambungkan sekarang?")
                    }
                }
            } else {
                match lang {
                    Lang::English => {
                        format!("{joined} need a sign-in by {day}. Reconnect now?")
                    }
                    Lang::Indonesian => {
                        format!("{joined} perlu masuk lagi sebelum {day}. Sambungkan sekarang?")
                    }
                }
            };
            let choice = |label: &str, recommended: bool| Choice {
                label: label.to_string(),
                recommended,
            };
            out.push(ReconnectPrompt {
                connector_ids,
                question,
                options: vec![
                    choice(pick(lang, "Reconnect now", "Sambungkan sekarang"), true),
                    choice(pick(lang, "Remind me later", "Ingatkan nanti"), false),
                    choice(
                        pick(lang, "Pause its automations", "Jeda otomatisasinya"),
                        false,
                    ),
                    choice(explain_label(lang), false),
                ],
                reason: pick(
                    lang,
                    "Reconnecting before expiry keeps your scheduled reminders running without interruption.",
                    "Menyambungkan lagi sebelum kedaluwarsa menjaga pengingat terjadwal tetap berjalan tanpa henti.",
                )
                .to_string(),
                impact: pick(
                    lang,
                    "If the sign-in expires, automations using this app pause until you reconnect.",
                    "Jika masa masuk habis, otomatisasi yang memakai aplikasi ini dijeda sampai disambungkan lagi.",
                )
                .to_string(),
                risk: pick(
                    lang,
                    "Reeve only asks for the same narrow permissions you already approved.",
                    "Reeve hanya meminta izin terbatas yang sudah Anda setujui sebelumnya.",
                )
                .to_string(),
                cost: pick(lang, "Rp0 (free)", "Rp0 (gratis)").to_string(),
                default_line: pick(
                    lang,
                    "Default if unanswered: remind in the daily summary, then pause on the expiry day.",
                    "Bawaan jika tidak dijawab: ingatkan di ringkasan harian, lalu jeda pada hari kedaluwarsa.",
                )
                .to_string(),
                undo_line: pick(
                    lang,
                    "Reconnecting restores the paused automations.",
                    "Menyambungkan lagi akan memulihkan otomatisasi yang dijeda.",
                )
                .to_string(),
            });
        }
        out
    }
}

/// Check persisted connector health in the receipt ledger before a send (`dispatch_due_in_scope`)
/// or run start (`RunStarter::tick_in_scope`). Unreadable ledgers, explicit unhealthy/expired/unknown
/// entries, or recorded expiry timestamps that have passed (`now >= exp`) fail closed.
pub fn check_ledger_health<S: Store>(
    ledger: &Ledger<S>,
    now: u64,
    connector_id: &str,
    workflow_id: &str,
) -> Result<(), HealthBlock> {
    let entries = ledger
        .store()
        .entries()
        .map_err(|_| HealthBlock::Unreadable)?;
    if verify(&entries).is_err() {
        return Err(HealthBlock::Unreadable);
    }
    let mut state: Option<Result<(), HealthBlock>> = None;
    let mut paused_workflows: BTreeSet<String> = BTreeSet::new();

    for e in &entries {
        let f = e.fields();
        let text = |k: &str| f.get(k).and_then(|v| v.as_str());
        if text("kind") != Some("operation") || text("rail") != Some(RAIL) {
            continue;
        }
        let Some(r#ref) = text("ref") else {
            continue;
        };
        if let Some(wf) = r#ref.strip_prefix(PREFIX_PAUSED) {
            paused_workflows.insert(wf.to_string());
        } else if let Some(wf) = r#ref.strip_prefix(PREFIX_RESUMED) {
            paused_workflows.remove(wf);
        } else if let Some(rest) = r#ref.strip_prefix(PREFIX_OK) {
            let (id, exp) = split_id_ts(rest);
            if id == connector_id {
                state = Some(match exp {
                    Some(exp_ts) if now >= exp_ts => Err(HealthBlock::Expired),
                    _ => Ok(()),
                });
            }
        } else if let Some(rest) = r#ref.strip_prefix(PREFIX_RECONNECTED) {
            let (id, exp) = split_id_ts(rest);
            if id == connector_id {
                state = Some(match exp {
                    Some(exp_ts) if now >= exp_ts => Err(HealthBlock::Expired),
                    _ => Ok(()),
                });
            }
        } else if let Some(rest) = r#ref.strip_prefix(PREFIX_WARN) {
            let (id, exp) = split_id_ts(rest);
            if id == connector_id {
                state = Some(match exp {
                    Some(exp_ts) if now >= exp_ts => Err(HealthBlock::Expired),
                    _ => Ok(()),
                });
            }
        } else if let Some(rest) = r#ref.strip_prefix(PREFIX_EXPIRED) {
            let (id, _) = split_id_ts(rest);
            if id == connector_id {
                state = Some(Err(HealthBlock::Expired));
            }
        } else if let Some(id) = r#ref.strip_prefix(PREFIX_UNHEALTHY) {
            if id == connector_id {
                state = Some(Err(HealthBlock::Unhealthy));
            }
        } else if let Some(id) = r#ref.strip_prefix(PREFIX_RECONNECT_FAIL) {
            if id == connector_id {
                state = Some(Err(HealthBlock::Unhealthy));
            }
        } else if let Some(id) = r#ref.strip_prefix(PREFIX_UNKNOWN) {
            if id == connector_id {
                state = Some(Err(HealthBlock::Unknown));
            }
        } else if let Some(rest) = r#ref.strip_prefix(PREFIX_RATE_LIMITED) {
            let (id, until) = split_id_ts(rest);
            if id == connector_id {
                state = Some(match until {
                    Some(until_ts) if now < until_ts => Err(HealthBlock::RateLimited {
                        retry_after_secs: until_ts - now,
                    }),
                    _ => Ok(()),
                });
            }
        }
    }

    if paused_workflows.contains(workflow_id) {
        return Err(state.and_then(Result::err).unwrap_or(HealthBlock::Expired));
    }
    state.unwrap_or(Ok(()))
}

/// Check persisted health across all channels used by a workflow before starting a scheduled run.
pub fn check_workflow_health<S: Store>(
    ledger: &Ledger<S>,
    now: u64,
    channels: &[String],
    workflow_id: &str,
) -> Result<(), HealthBlock> {
    if channels.is_empty() {
        return check_ledger_health(ledger, now, "", workflow_id);
    }
    for ch in channels {
        check_ledger_health(ledger, now, ch, workflow_id)?;
    }
    Ok(())
}

fn split_id_ts(rest: &str) -> (&str, Option<u64>) {
    match rest.rsplit_once(':') {
        Some((id, ts)) => (id, decode_ts(ts)),
        None => (rest, None),
    }
}

#[allow(clippy::too_many_arguments)]
fn append_health_op<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    at: u64,
    operation_id: String,
    event: OperationEvent,
    r#ref: String,
    connector_id: &str,
    receipt_hash: String,
) -> Result<(), HealthOpError> {
    let body = Body::Operation(OperationBody {
        at: wib_timestamp(at as i64),
        operation_id,
        rail: RAIL.into(),
        event,
        tenant: None,
        amount: None,
        r#ref: Some(r#ref),
        channel: Some(connector_id.to_string()),
        receipt_hash,
        recipe_version_hash: None,
    });
    append_checked(ledger, scanner, &body)
        .map(|_| ())
        .map_err(HealthOpError::Receipt)
}

/// Validate owner-facing text of a [`ConnectorHealthRow`] for jargon or internal words.
pub fn check_row_text(row: &ConnectorHealthRow, lang: Lang) -> Vec<String> {
    let loc = match lang {
        Lang::English => Locale::En,
        Lang::Indonesian => Locale::Id,
    };
    let mut text_parts = vec![row.app_name.as_str(), row.status_line.as_str()];
    if let Some(n) = &row.guessed_expiry_note {
        text_parts.push(n);
    }
    if let Some(n) = &row.rate_limit_note {
        text_parts.push(n);
    }
    if let Some(n) = &row.reconnect_help_note {
        text_parts.push(n);
    }
    let joined = text_parts.join(" ");
    let _ = loc;
    let mut bad = Vec::new();
    if let Some(w) = contains_jargon(&joined) {
        bad.push(format!("jargon: {w}"));
    }
    let lower = joined.to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).collect();
    for w in INTERNAL.iter().chain(JARGON.iter()) {
        if words.contains(w) {
            bad.push(format!("internal: {w}"));
        }
    }
    bad
}
