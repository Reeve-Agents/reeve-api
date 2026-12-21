//! T-UX-922: bilingual view data for mock connection setup (BP-14.1, BP-10.4, F-UX-09, F-CN-01).
//!
//! Covers:
//! - App discovery & ranking for the owner's business type (`BP-14.1.1`, `BP-10.4.1`), plus
//!   missing-app demand requests with stopgap file-upload prompt (`BP-14.1.2`, `BP-10.4.1.3`).
//! - Narrow app-by-app consent (`BP-10.4.2`) reusing [`reeve_connectors::consent`],
//!   [`reeve_connectors::consent_store::FakePermissionStore`], and vault [`SecretRef`] mapped to
//!   opaque [`CredentialRef`] (never raw secrets).
//! - Safe read-only mock connection testing (`BP-10.4.3`) reusing
//!   [`reeve_connectors::connection_test::test_connection`] with plain green/amber/red status
//!   labels (never colour alone) and fail-closed holds when consent is skipped, the vault is
//!   locked/missing, or the mock test fails.
//!
//! Library only: no real account, no real message, no network, no clock, no model call.

use crate::accessible_view::{Colour, ControlData, Icon, ScreenData, StateData, StateKind};
use crate::clarify::explain_label;
use crate::connector_consent::{
    grant_consent, require_active_consent, ConnectorBlock, ConsentOpError,
};
use crate::global_pause::PasskeyRecord;
use crate::guided_setup::{check_plain_text, D07RenderMeta, SetupDecisionCard, CONTRACT_VERSION};
use crate::owner_language::Line;
use crate::p2_defs::{Choice, OnSilence, Undo};
use crate::role::Role;
use reeve_connectors::connection_test::{test_connection, Connection, Probe};
use reeve_connectors::consent::{
    describe_narrow_consent, ConsentError, ConsentRequest, DescribedAction, LocalizedConsent,
};
use reeve_connectors::consent_store::{
    CredentialError, CredentialRef, FakePermissionStore, StoredPermission,
};
use reeve_connectors::mock_build::looks_secret;
use reeve_connectors::open_standard::Pinned;
use reeve_connectors::vault::{SecretRef, SecretVault, VaultError, VaultHold};
use reeve_receipts::{append_checked, Ledger, PiiScanner, Store};
use reeve_verify::Lang;
use reeve_workflow::copy::Locale;
use serde::{Deserialize, Serialize};
use std::fmt;

fn pick<'a>(lang: Lang, en: &'a str, id: &'a str) -> &'a str {
    match lang {
        Lang::English => en,
        Lang::Indonesian => id,
    }
}

fn to_locale(lang: Lang) -> Locale {
    match lang {
        Lang::English => Locale::En,
        Lang::Indonesian => Locale::Id,
    }
}

/// Business kind used to rank suggested mock apps (`BP-14.1.1.1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BusinessFit {
    Rent,
    Invoices,
    Orders,
    Appointments,
    General,
}

/// Plain non-colour status tone (`BP-10.4.3.3`). Always paired with text labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatusTone {
    Green,
    Amber,
    Red,
}

impl StatusTone {
    pub fn label(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (StatusTone::Green, Lang::English) => "Connected",
            (StatusTone::Green, Lang::Indonesian) => "Terhubung",
            (StatusTone::Amber, Lang::English) => "Waiting for check",
            (StatusTone::Amber, Lang::Indonesian) => "Menunggu pemeriksaan",
            (StatusTone::Red, Lang::English) => "On hold",
            (StatusTone::Red, Lang::Indonesian) => "Ditahan",
        }
    }
}

/// One mock app offered during guided setup (`BP-14.1.1`, `BP-10.4.1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppCatalogEntry {
    pub connector_id: String,
    pub name_en: String,
    pub name_id: String,
    pub purpose_en: String,
    pub purpose_id: String,
    pub fits: Vec<BusinessFit>,
    pub safe_to_use: bool,
    pub is_mock: bool,
}

/// Bilingual view row for one app option (`BP-14.1.1`, `BP-10.4.1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppChoiceView {
    pub connector_id: String,
    pub name: String,
    pub purpose: String,
    pub needed_by_automation: bool,
    pub already_has_app: Option<bool>,
    pub safe_to_use: bool,
    pub is_mock: bool,
    pub badge_label: String,
}

/// Non-PII demand record when an owner asks for a missing app (`BP-14.1.2.1`, `BP-10.4.1.3`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissingAppRequest {
    pub app_name: String,
    pub use_case: String,
    pub request_count: u32,
}

/// View returned after logging a missing-app request with a stopgap card (`BP-14.1.2.2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissingAppView {
    pub contract_version: String,
    pub render: D07RenderMeta,
    pub lang: Lang,
    pub request: MissingAppRequest,
    pub summary: String,
    pub stopgap_card: SetupDecisionCard,
}

/// App choices screen data (`BP-14.1.1`, `BP-10.4.1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppChoicesView {
    pub contract_version: String,
    pub render: D07RenderMeta,
    pub lang: Lang,
    pub title: String,
    pub subtitle: String,
    pub apps: Vec<AppChoiceView>,
    pub decision_card: SetupDecisionCard,
}

impl AppChoicesView {
    pub fn visible_text(&self) -> String {
        let mut parts = vec![
            self.title.clone(),
            self.subtitle.clone(),
            self.decision_card.visible_text(),
        ];
        for app in &self.apps {
            parts.push(app.name.clone());
            parts.push(app.purpose.clone());
            parts.push(app.badge_label.clone());
        }
        parts.join("\n")
    }
}

/// Narrow consent view for one mock app (`BP-10.4.2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsentStepView {
    pub contract_version: String,
    pub render: D07RenderMeta,
    pub lang: Lang,
    pub connector_id: String,
    pub app_name: String,
    pub consent_hash: String,
    /// Opaque vault reference handle only (`CredentialRef`), never a secret value.
    pub credential_ref: String,
    pub permitted_actions: Vec<DescribedAction>,
    pub ask_first_actions: Vec<DescribedAction>,
    pub summary_lines: Vec<String>,
    pub sign_in_note: String,
    pub decision_card: SetupDecisionCard,
}

impl ConsentStepView {
    pub fn visible_text(&self) -> String {
        let mut parts = vec![
            self.app_name.clone(),
            self.sign_in_note.clone(),
            self.decision_card.visible_text(),
        ];
        parts.extend(self.summary_lines.clone());
        for a in &self.permitted_actions {
            parts.push(a.text.clone());
            if let Some(lbl) = &a.ask_first_label {
                parts.push(lbl.clone());
            }
        }
        parts.join("\n")
    }
}

/// Outcome kind of the mock connection check (`BP-10.4.3`, `T-UX-922`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TestOutcome {
    PendingCheck,
    Connected {
        date: String,
        looks: usize,
        changes: usize,
        digest_prefix: String,
    },
    SkippedConsent,
    ConsentBlocked {
        reason: String,
    },
    VaultHold {
        reason: String,
    },
    Held {
        why: String,
    },
}

/// Bilingual view data for connection testing and status (`BP-10.4.3`, `F-CN-01`, `T-UX-922`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionTestView {
    pub contract_version: String,
    pub render: D07RenderMeta,
    pub lang: Lang,
    pub connector_id: String,
    pub app_name: String,
    /// Opaque handle only; `None` if consent was skipped before linking.
    pub credential_ref: Option<String>,
    pub is_ready: bool,
    pub can_send: bool,
    pub tone: StatusTone,
    pub status_label: String,
    pub status_detail: String,
    pub owner_test_notice: Option<String>,
    pub outcome: TestOutcome,
    pub decision_card: SetupDecisionCard,
}

impl ConnectionTestView {
    pub fn visible_text(&self) -> String {
        let mut parts = vec![
            self.app_name.clone(),
            self.status_label.clone(),
            self.status_detail.clone(),
            self.decision_card.visible_text(),
        ];
        if let Some(n) = &self.owner_test_notice {
            parts.push(n.clone());
        }
        parts.join("\n")
    }
}

/// Errors while preparing or running mock connection setup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectionSetupError {
    InvalidAppRequest(&'static str),
    UnsafeInput,
    PiiDetected,
    Consent(ConsentError),
    Credential(CredentialError),
    Vault(VaultError),
    ConsentOp(String),
    Receipt(String),
}

impl ConnectionSetupError {
    pub fn owner_message(&self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Self::Consent(e), Lang::English) => e.owner_message(Locale::En),
            (Self::Consent(e), Lang::Indonesian) => e.owner_message(Locale::Id),
            (Self::Vault(e), Lang::English) => e.hold().owner_message(Locale::En),
            (Self::Vault(e), Lang::Indonesian) => e.hold().owner_message(Locale::Id),
            (Self::PiiDetected | Self::UnsafeInput, Lang::English) => {
                "Do not include personal details or private keys in this request."
            }
            (Self::PiiDetected | Self::UnsafeInput, Lang::Indonesian) => {
                "Jangan masukkan data pribadi atau kunci rahasia di permintaan ini."
            }
            (_, Lang::English) => {
                "Reeve could not finish this app connection safely, so it stays on hold."
            }
            (_, Lang::Indonesian) => {
                "Reeve tidak bisa menyelesaikan sambungan aplikasi ini dengan aman, jadi ditahan."
            }
        }
    }
}

impl fmt::Display for ConnectionSetupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidAppRequest(why) => write!(f, "invalid app request: {why}"),
            Self::UnsafeInput => write!(f, "unsafe input rejected"),
            Self::PiiDetected => write!(f, "personal data rejected in demand request"),
            Self::Consent(e) => write!(f, "consent error: {e}"),
            Self::Credential(e) => write!(f, "credential reference error: {e}"),
            Self::Vault(e) => write!(f, "vault error: {e}"),
            Self::ConsentOp(why) => write!(f, "consent operation error: {why}"),
            Self::Receipt(why) => write!(f, "receipt error: {why}"),
        }
    }
}

impl std::error::Error for ConnectionSetupError {}

/// Bridge a vault [`SecretRef`] into an opaque [`CredentialRef`] without exposing any secret.
///
/// Format: `vault-ref:<workspace>:<connector>:<label>`.
pub fn credential_ref_from_secret_ref(
    secret_ref: &SecretRef,
) -> Result<CredentialRef, ConnectionSetupError> {
    secret_ref.validate().map_err(ConnectionSetupError::Vault)?;
    let raw = format!(
        "vault-ref:{}:{}:{}",
        secret_ref.workspace(),
        secret_ref.connector(),
        secret_ref.label()
    );
    CredentialRef::new(&raw).map_err(ConnectionSetupError::Credential)
}

/// Default mock app catalog for INC-3 guided setup (practice/mock only; zero real accounts).
pub fn default_mock_catalog() -> Vec<AppCatalogEntry> {
    vec![
        AppCatalogEntry {
            connector_id: "whatsapp".to_string(),
            name_en: "WhatsApp Business (practice)".to_string(),
            name_id: "WhatsApp Business (latihan)".to_string(),
            purpose_en: "Send approved reminders to customers on WhatsApp.".to_string(),
            purpose_id: "Kirim pengingat yang disetujui ke pelanggan di WhatsApp.".to_string(),
            fits: vec![
                BusinessFit::Rent,
                BusinessFit::Invoices,
                BusinessFit::Orders,
                BusinessFit::Appointments,
                BusinessFit::General,
            ],
            safe_to_use: true,
            is_mock: true,
        },
        AppCatalogEntry {
            connector_id: "email".to_string(),
            name_en: "Owner email (practice)".to_string(),
            name_id: "Email pemilik (latihan)".to_string(),
            purpose_en: "Draft and send approved reminders from your own mailbox.".to_string(),
            purpose_id: "Siapkan dan kirim pengingat yang disetujui dari kotak surat Anda."
                .to_string(),
            fits: vec![
                BusinessFit::Invoices,
                BusinessFit::Appointments,
                BusinessFit::General,
            ],
            safe_to_use: true,
            is_mock: true,
        },
        AppCatalogEntry {
            connector_id: "mock_records".to_string(),
            name_en: "Customer sheet (practice)".to_string(),
            name_id: "Daftar pelanggan (latihan)".to_string(),
            purpose_en: "Read unpaid rows from a practice records sheet.".to_string(),
            purpose_id: "Baca baris yang belum dibayar dari lembar catatan latihan.".to_string(),
            fits: vec![
                BusinessFit::Rent,
                BusinessFit::Invoices,
                BusinessFit::General,
            ],
            safe_to_use: true,
            is_mock: true,
        },
        AppCatalogEntry {
            connector_id: "mock_shop".to_string(),
            name_en: "Order list (practice)".to_string(),
            name_id: "Daftar pesanan (latihan)".to_string(),
            purpose_en: "Read open orders in a practice store list.".to_string(),
            purpose_id: "Baca pesanan terbuka di daftar toko latihan.".to_string(),
            fits: vec![BusinessFit::Orders],
            safe_to_use: true,
            is_mock: true,
        },
    ]
}

/// Rank and filter mock app choices (`BP-14.1.1`, `BP-10.4.1`).
pub fn build_app_choices_view(
    catalog: &[AppCatalogEntry],
    fit: BusinessFit,
    search_query: &str,
    needed_ids: &[&str],
    owned_ids: &[(&str, bool)],
    lang: Lang,
) -> AppChoicesView {
    let query = search_query.trim().to_ascii_lowercase();
    let mut ranked: Vec<&AppCatalogEntry> = catalog
        .iter()
        .filter(|entry| {
            if query.is_empty() {
                return true;
            }
            entry.name_en.to_ascii_lowercase().contains(&query)
                || entry.name_id.to_ascii_lowercase().contains(&query)
                || entry.purpose_en.to_ascii_lowercase().contains(&query)
                || entry.purpose_id.to_ascii_lowercase().contains(&query)
        })
        .collect();

    ranked.sort_by_key(|entry| {
        let needed = needed_ids.contains(&entry.connector_id.as_str());
        let fits = entry.fits.contains(&fit);
        (!needed, !fits, entry.connector_id.clone())
    });

    let apps: Vec<AppChoiceView> = ranked
        .into_iter()
        .map(|entry| {
            let needed = needed_ids.contains(&entry.connector_id.as_str());
            let already_has_app = owned_ids
                .iter()
                .find(|(id, _)| *id == entry.connector_id)
                .map(|(_, has)| *has);
            let badge_label = if needed {
                pick(lang, "Needed for this work", "Diperlukan untuk tugas ini")
            } else if entry.safe_to_use {
                pick(lang, "Safe practice app", "Aplikasi latihan aman")
            } else {
                pick(lang, "Needs review", "Perlu ditinjau")
            };
            AppChoiceView {
                connector_id: entry.connector_id.clone(),
                name: pick(lang, &entry.name_en, &entry.name_id).to_string(),
                purpose: pick(lang, &entry.purpose_en, &entry.purpose_id).to_string(),
                needed_by_automation: needed,
                already_has_app,
                safe_to_use: entry.safe_to_use,
                is_mock: entry.is_mock,
                badge_label: badge_label.to_string(),
            }
        })
        .collect();

    let explain = explain_label(lang).to_string();
    let decision_card = match lang {
        Lang::English => SetupDecisionCard {
            name: "choose_apps".to_string(),
            question: "Which of these apps do you use?".to_string(),
            options: vec![
                Choice {
                    label: "Connect selected apps".to_string(),
                    recommended: true,
                },
                Choice {
                    label: "Request a missing app".to_string(),
                    recommended: false,
                },
                Choice {
                    label: explain,
                    recommended: false,
                },
            ],
            reason: "Reeve links only the apps this work needs.".to_string(),
            impact: "Opens the permission summary for each app you pick.".to_string(),
            risk: "Picking nothing keeps everything disconnected and nothing runs.".to_string(),
            cost: "Free in practice mode.".to_string(),
            explain_first: "These are practice apps. Linking one still asks your permission action by action before anything can run.".to_string(),
            on_silence: OnSilence::Wait,
            default_line: "If unanswered: wait and connect no apps.".to_string(),
            undo: Undo::Minutes(60),
            undo_line: "You can disconnect any app later in one tap.".to_string(),
        },
        Lang::Indonesian => SetupDecisionCard {
            name: "choose_apps".to_string(),
            question: "Aplikasi mana yang sudah Anda pakai?".to_string(),
            options: vec![
                Choice {
                    label: "Hubungkan aplikasi terpilih".to_string(),
                    recommended: true,
                },
                Choice {
                    label: "Minta aplikasi yang belum ada".to_string(),
                    recommended: false,
                },
                Choice {
                    label: explain,
                    recommended: false,
                },
            ],
            reason: "Reeve hanya menghubungkan aplikasi yang dibutuhkan pekerjaan ini.".to_string(),
            impact: "Membuka ringkasan izin untuk setiap aplikasi yang Anda pilih.".to_string(),
            risk: "Jika tidak memilih, semua tetap terputus dan belum ada yang berjalan.".to_string(),
            cost: "Gratis dalam mode latihan.".to_string(),
            explain_first: "Ini adalah aplikasi latihan. Menghubungkan satu aplikasi tetap meminta izin Anda per tindakan sebelum berjalan.".to_string(),
            on_silence: OnSilence::Wait,
            default_line: "Jika tidak dijawab: tunggu dan jangan hubungkan aplikasi.".to_string(),
            undo: Undo::Minutes(60),
            undo_line: "Anda bisa memutus aplikasi mana saja nanti dengan satu ketukan.".to_string(),
        },
    };

    AppChoicesView {
        contract_version: CONTRACT_VERSION.to_string(),
        render: D07RenderMeta::default(),
        lang,
        title: pick(lang, "Choose your apps", "Pilih aplikasi Anda").to_string(),
        subtitle: pick(
            lang,
            "Pick only the practice apps your business uses today.",
            "Pilih hanya aplikasi latihan yang dipakai usaha Anda saat ini.",
        )
        .to_string(),
        apps,
        decision_card,
    }
}

/// Record a missing-app request without personal data and offer a file-upload stopgap (`BP-14.1.2`,
/// `BP-10.4.1.3`).
pub fn request_missing_app(
    demand_log: &mut Vec<MissingAppRequest>,
    scanner: &PiiScanner,
    app_name: &str,
    use_case: &str,
    lang: Lang,
) -> Result<MissingAppView, ConnectionSetupError> {
    let name = app_name.trim();
    let need = use_case.trim();
    if name.is_empty() || name.chars().count() > 48 || need.is_empty() || need.chars().count() > 120
    {
        return Err(ConnectionSetupError::InvalidAppRequest(
            "empty or oversized app request",
        ));
    }
    if looks_secret(name) || looks_secret(need) {
        return Err(ConnectionSetupError::UnsafeInput);
    }
    let name_val = serde_json::Value::String(name.to_string());
    let need_val = serde_json::Value::String(need.to_string());
    if !scanner.scan(&name_val).is_empty() || !scanner.scan(&need_val).is_empty() {
        return Err(ConnectionSetupError::PiiDetected);
    }
    let normalized = name.to_ascii_lowercase();
    let entry = if let Some(existing) = demand_log
        .iter_mut()
        .find(|item| item.app_name.to_ascii_lowercase() == normalized)
    {
        existing.request_count = existing.request_count.saturating_add(1);
        existing.use_case = need.to_string();
        existing.clone()
    } else {
        let created = MissingAppRequest {
            app_name: name.to_string(),
            use_case: need.to_string(),
            request_count: 1,
        };
        demand_log.push(created.clone());
        created
    };

    let explain = explain_label(lang).to_string();
    let (summary, stopgap_card) = match lang {
        Lang::English => (
            format!(
                "Request noted for {}. We recorded your need without personal details.",
                entry.app_name
            ),
            SetupDecisionCard {
                name: "missing_app_stopgap".to_string(),
                question: "Use a file upload for now?".to_string(),
                options: vec![
                    Choice {
                        label: "Use a file upload".to_string(),
                        recommended: true,
                    },
                    Choice {
                        label: "Wait for this app".to_string(),
                        recommended: false,
                    },
                    Choice {
                        label: explain,
                        recommended: false,
                    },
                ],
                reason: "Uploading a table file lets you start without waiting for a new app.".to_string(),
                impact: "Reeve reads only the practice file you upload and links no account.".to_string(),
                risk: "Manual uploads need a fresh file whenever your numbers change.".to_string(),
                cost: "Free, Rp0.".to_string(),
                explain_first: "While your requested app is not ready yet, you can export a sheet as a file and let Reeve prepare drafts from it.".to_string(),
                on_silence: OnSilence::Wait,
                default_line: "If unanswered: keep the request saved and wait.".to_string(),
                undo: Undo::Minutes(60),
                undo_line: "You can remove the file or switch apps anytime.".to_string(),
            },
        ),
        Lang::Indonesian => (
            format!(
                "Permintaan untuk {} dicatat tanpa data pribadi.",
                entry.app_name
            ),
            SetupDecisionCard {
                name: "missing_app_stopgap".to_string(),
                question: "Pakai unggah berkas dulu?".to_string(),
                options: vec![
                    Choice {
                        label: "Pakai unggah berkas".to_string(),
                        recommended: true,
                    },
                    Choice {
                        label: "Tunggu aplikasi ini".to_string(),
                        recommended: false,
                    },
                    Choice {
                        label: explain,
                        recommended: false,
                    },
                ],
                reason: "Mengunggah berkas tabel memungkinkan Anda mulai tanpa menunggu aplikasi baru.".to_string(),
                impact: "Reeve hanya membaca berkas latihan yang Anda unggah dan tidak menghubungkan akun.".to_string(),
                risk: "Unggah manual perlu berkas baru setiap kali catatan Anda berubah.".to_string(),
                cost: "Gratis, Rp0.".to_string(),
                explain_first: "Selama aplikasi yang diminta belum tersedia, Anda bisa mengekspor tabel sebagai berkas agar Reeve menyiapkan draf.".to_string(),
                on_silence: OnSilence::Wait,
                default_line: "Jika tidak dijawab: simpan permintaan saja dan tunggu.".to_string(),
                undo: Undo::Minutes(60),
                undo_line: "Anda bisa menghapus berkas atau beralih aplikasi kapan saja.".to_string(),
            },
        ),
    };

    Ok(MissingAppView {
        contract_version: CONTRACT_VERSION.to_string(),
        render: D07RenderMeta::default(),
        lang,
        request: entry,
        summary,
        stopgap_card,
    })
}

fn consent_card_from_localized(connector_id: &str, loc: &LocalizedConsent) -> SetupDecisionCard {
    SetupDecisionCard {
        name: format!("consent_{connector_id}"),
        question: loc.question.clone(),
        options: loc
            .choices
            .iter()
            .map(|c| Choice {
                label: c.label.clone(),
                recommended: c.recommended,
            })
            .collect(),
        reason: loc.reason.clone(),
        impact: loc.impact.clone(),
        risk: loc.risk.clone(),
        cost: loc.cost.clone(),
        explain_first: loc.explain_first.clone(),
        on_silence: OnSilence::Wait,
        default_line: loc.default_note.clone(),
        undo: Undo::Minutes(60),
        undo_line: loc.undo_note.clone(),
    }
}

/// Build the bilingual narrow-consent view for one mock app (`BP-10.4.2`), reusing
/// `reeve_connectors::consent::describe_narrow_consent` and an opaque vault `SecretRef` ->
/// `CredentialRef` handle. Fails closed if consent scope is missing, broad, or invalid.
pub fn build_consent_step_view(
    request: &ConsentRequest,
    secret_ref: &SecretRef,
    lang: Lang,
) -> Result<ConsentStepView, ConnectionSetupError> {
    let cred_ref = credential_ref_from_secret_ref(secret_ref)?;
    let desc = describe_narrow_consent(request).map_err(ConnectionSetupError::Consent)?;
    let loc = desc.for_locale(to_locale(lang));
    let app_name = match lang {
        Lang::English => request.app_name_en.clone(),
        Lang::Indonesian => request.app_name_id.clone(),
    };
    let sign_in_note = match lang {
        Lang::English => format!(
            "Practice link: in live use you sign in on {app_name}'s own page, never inside Reeve."
        ),
        Lang::Indonesian => format!(
            "Tautan latihan: saat dipakai nyata Anda masuk di halaman {app_name} sendiri, bukan di dalam Reeve."
        ),
    };
    Ok(ConsentStepView {
        contract_version: CONTRACT_VERSION.to_string(),
        render: D07RenderMeta::default(),
        lang,
        connector_id: desc.connector_id.clone(),
        app_name,
        consent_hash: desc.consent_hash.clone(),
        credential_ref: cred_ref.as_str().to_string(),
        permitted_actions: loc.permitted_actions.clone(),
        ask_first_actions: loc.ask_first_actions.clone(),
        summary_lines: loc.summary_lines.clone(),
        sign_in_note,
        decision_card: consent_card_from_localized(&request.connector_id, loc),
    })
}

/// Grant narrow consent in fake storage + verified ledger using the vault `SecretRef` mapped to
/// `CredentialRef`. Fails closed on wrong role, missing passkey, suspect block, or invalid scope.
#[allow(clippy::too_many_arguments)]
pub fn approve_consent_step<S: Store>(
    store: &mut FakePermissionStore,
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    role: Role,
    passkey: Option<PasskeyRecord<'_>>,
    request: &ConsentRequest,
    secret_ref: &SecretRef,
    workflows: &[&str],
) -> Result<StoredPermission, ConnectionSetupError> {
    let cred_ref = credential_ref_from_secret_ref(secret_ref)?;
    grant_consent(
        store, ledger, scanner, now, role, passkey, request, cred_ref, workflows,
    )
    .map_err(|e| match e {
        ConsentOpError::BadConsent(ce) => ConnectionSetupError::Consent(ce),
        other => ConnectionSetupError::ConsentOp(other.to_string()),
    })
}

/// Build the fail-closed view when the owner skips consent (`T-UX-922` Auditor check).
pub fn skipped_consent_view(connector_id: &str, app_name: &str, lang: Lang) -> ConnectionTestView {
    let explain = explain_label(lang).to_string();
    let (status_detail, decision_card) = match lang {
        Lang::English => (
            format!(
                "You skipped permission for {app_name}. Nothing was linked, tested, or sent."
            ),
            SetupDecisionCard {
                name: format!("retry_consent_{connector_id}"),
                question: "Allow permissions for this app?".to_string(),
                options: vec![
                    Choice {
                        label: "Review permissions".to_string(),
                        recommended: true,
                    },
                    Choice {
                        label: "Leave disconnected".to_string(),
                        recommended: false,
                    },
                    Choice {
                        label: explain,
                        recommended: false,
                    },
                ],
                reason: "Reeve cannot test or use an app before you review and allow its actions.".to_string(),
                impact: "Shows the narrow permission list; nothing runs yet.".to_string(),
                risk: "Leaving it disconnected keeps related reminders on hold.".to_string(),
                cost: "Free, Rp0.".to_string(),
                explain_first: "Skipping permission keeps the app disconnected so Reeve never reads or sends through it.".to_string(),
                on_silence: OnSilence::Wait,
                default_line: "If unanswered: keep the app disconnected.".to_string(),
                undo: Undo::Minutes(60),
                undo_line: "You can connect or disconnect anytime.".to_string(),
            },
        ),
        Lang::Indonesian => (
            format!(
                "Anda melewati izin untuk {app_name}. Tidak ada yang ditautkan, diuji, atau dikirim."
            ),
            SetupDecisionCard {
                name: format!("retry_consent_{connector_id}"),
                question: "Izinkan akses untuk aplikasi ini?".to_string(),
                options: vec![
                    Choice {
                        label: "Tinjau izin".to_string(),
                        recommended: true,
                    },
                    Choice {
                        label: "Biarkan terputus".to_string(),
                        recommended: false,
                    },
                    Choice {
                        label: explain,
                        recommended: false,
                    },
                ],
                reason: "Reeve tidak bisa menguji atau memakai aplikasi sebelum Anda meninjau dan mengizinkan tindakannya.".to_string(),
                impact: "Menampilkan daftar izin sempit; belum ada yang berjalan.".to_string(),
                risk: "Membiarkannya terputus menahan pengingat terkait.".to_string(),
                cost: "Gratis, Rp0.".to_string(),
                explain_first: "Melewati izin membuat aplikasi tetap terputus sehingga Reeve tidak membaca atau mengirim lewat aplikasi ini.".to_string(),
                on_silence: OnSilence::Wait,
                default_line: "Jika tidak dijawab: biarkan aplikasi tetap terputus.".to_string(),
                undo: Undo::Minutes(60),
                undo_line: "Anda bisa menghubungkan atau memutus kapan saja.".to_string(),
            },
        ),
    };

    ConnectionTestView {
        contract_version: CONTRACT_VERSION.to_string(),
        render: D07RenderMeta::default(),
        lang,
        connector_id: connector_id.to_string(),
        app_name: app_name.to_string(),
        credential_ref: None,
        is_ready: false,
        can_send: false,
        tone: StatusTone::Red,
        status_label: StatusTone::Red.label(lang).to_string(),
        status_detail,
        owner_test_notice: None,
        outcome: TestOutcome::SkippedConsent,
        decision_card,
    }
}

/// Build the amber "waiting for safe check" view after consent is linked (`BP-10.4.3.3`).
pub fn pending_connection_view(
    connector_id: &str,
    app_name: &str,
    secret_ref: &SecretRef,
    lang: Lang,
) -> Result<ConnectionTestView, ConnectionSetupError> {
    let cred_ref = credential_ref_from_secret_ref(secret_ref)?;
    let explain = explain_label(lang).to_string();
    let (status_detail, decision_card) = match lang {
        Lang::English => (
            format!(
                "{app_name} is linked and waiting for a safe read-only check. Nothing has been sent."
            ),
            SetupDecisionCard {
                name: format!("run_safe_check_{connector_id}"),
                question: "Run a safe connection check now?".to_string(),
                options: vec![
                    Choice {
                        label: "Run safe check".to_string(),
                        recommended: true,
                    },
                    Choice {
                        label: "Check later".to_string(),
                        recommended: false,
                    },
                    Choice {
                        label: explain,
                        recommended: false,
                    },
                ],
                reason: "A read-only check confirms the link works without changing anything.".to_string(),
                impact: "Reads one harmless practice item and records only its fingerprint.".to_string(),
                risk: "None: no real message is sent and nothing is written.".to_string(),
                cost: "Free in practice mode.".to_string(),
                explain_first: "Reeve checks each linked app with one read-only item before marking it ready.".to_string(),
                on_silence: OnSilence::Wait,
                default_line: "If unanswered: keep waiting and send nothing.".to_string(),
                undo: Undo::Minutes(60),
                undo_line: "You can disconnect this app anytime.".to_string(),
            },
        ),
        Lang::Indonesian => (
            format!(
                "{app_name} sudah ditautkan dan menunggu pemeriksaan baca aman. Tidak ada yang dikirim."
            ),
            SetupDecisionCard {
                name: format!("run_safe_check_{connector_id}"),
                question: "Jalankan pemeriksaan sambungan aman sekarang?".to_string(),
                options: vec![
                    Choice {
                        label: "Jalankan tes aman".to_string(),
                        recommended: true,
                    },
                    Choice {
                        label: "Periksa nanti".to_string(),
                        recommended: false,
                    },
                    Choice {
                        label: explain,
                        recommended: false,
                    },
                ],
                reason: "Pemeriksaan baca saja memastikan tautan bekerja tanpa mengubah apa pun.".to_string(),
                impact: "Membaca satu data latihan yang aman dan hanya mencatat sidik hasilnya.".to_string(),
                risk: "Nihil: tidak ada pesan nyata yang dikirim dan tidak ada yang ditulis.".to_string(),
                cost: "Gratis dalam mode latihan.".to_string(),
                explain_first: "Reeve memeriksa setiap aplikasi yang ditautkan dengan satu data baca saja sebelum menandainya siap.".to_string(),
                on_silence: OnSilence::Wait,
                default_line: "Jika tidak dijawab: tetap menunggu dan jangan kirim apa pun.".to_string(),
                undo: Undo::Minutes(60),
                undo_line: "Anda bisa memutus aplikasi ini kapan saja.".to_string(),
            },
        ),
    };
    Ok(ConnectionTestView {
        contract_version: CONTRACT_VERSION.to_string(),
        render: D07RenderMeta::default(),
        lang,
        connector_id: connector_id.to_string(),
        app_name: app_name.to_string(),
        credential_ref: Some(cred_ref.as_str().to_string()),
        is_ready: false,
        can_send: false,
        tone: StatusTone::Amber,
        status_label: StatusTone::Amber.label(lang).to_string(),
        status_detail,
        owner_test_notice: None,
        outcome: TestOutcome::PendingCheck,
        decision_card,
    })
}

/// Inputs to test one mock connection safely (`BP-10.4.3`).
pub struct ConnectionTestInput<'a> {
    pub store: &'a FakePermissionStore,
    pub vault: Option<&'a dyn SecretVault>,
    pub secret_ref: Option<&'a SecretRef>,
    pub pinned: &'a Pinned,
    pub probe: &'a dyn Probe,
    pub action_id: &'a str,
    pub tool_id: &'a str,
    pub workflow_id: &'a str,
    pub app_name: &'a str,
    pub date: &'a str,
    pub lang: Lang,
}

fn hold_card(connector_id: &str, lang: Lang, why_explain: &str) -> SetupDecisionCard {
    let explain = explain_label(lang).to_string();
    match lang {
        Lang::English => SetupDecisionCard {
            name: format!("retest_{connector_id}"),
            question: "Try the safe check again?".to_string(),
            options: vec![
                Choice {
                    label: "Try safe check again".to_string(),
                    recommended: true,
                },
                Choice {
                    label: "Keep on hold".to_string(),
                    recommended: false,
                },
                Choice {
                    label: explain,
                    recommended: false,
                },
            ],
            reason: "Testing again only reads one practice item and sends nothing.".to_string(),
            impact: "Checks whether the app responds normally now.".to_string(),
            risk: "If it still fails, the app stays safely on hold.".to_string(),
            cost: "Free in practice mode.".to_string(),
            explain_first: why_explain.to_string(),
            on_silence: OnSilence::Wait,
            default_line: "If unanswered: keep this app on hold.".to_string(),
            undo: Undo::Minutes(60),
            undo_line: "You can disconnect this app anytime.".to_string(),
        },
        Lang::Indonesian => SetupDecisionCard {
            name: format!("retest_{connector_id}"),
            question: "Coba pemeriksaan aman lagi?".to_string(),
            options: vec![
                Choice {
                    label: "Coba pemeriksaan lagi".to_string(),
                    recommended: true,
                },
                Choice {
                    label: "Biarkan ditahan".to_string(),
                    recommended: false,
                },
                Choice {
                    label: explain,
                    recommended: false,
                },
            ],
            reason: "Menguji lagi hanya membaca satu data latihan dan tidak mengirim apa pun."
                .to_string(),
            impact: "Memeriksa apakah aplikasi sudah merespons dengan normal.".to_string(),
            risk: "Jika masih gagal, aplikasi tetap ditahan dengan aman.".to_string(),
            cost: "Gratis dalam mode latihan.".to_string(),
            explain_first: why_explain.to_string(),
            on_silence: OnSilence::Wait,
            default_line: "Jika tidak dijawab: biarkan aplikasi ini ditahan.".to_string(),
            undo: Undo::Minutes(60),
            undo_line: "Anda bisa memutus aplikasi ini kapan saja.".to_string(),
        },
    }
}

/// Run the safe read-only mock connection check (`BP-10.4.3`) and return bilingual view data.
///
/// Fails closed before touching `probe`:
/// - Missing, revoked, or suspect-blocked consent in `store` / `ledger` never calls `probe`.
/// - Missing or locked secret in `vault` (when `vault` and `secret_ref` are supplied) never calls `probe`.
/// - Any failed/unavailable/non-read-only/secret-looking probe result stays `Red` (`is_ready == false`).
///
/// Returns `(view, Option<Connection>)` so callers can record `Connection::receipt(...)` in the ledger.
pub fn run_mock_connection_test<S: Store>(
    ledger: &Ledger<S>,
    input: ConnectionTestInput<'_>,
) -> (ConnectionTestView, Option<Connection>) {
    let lang = input.lang;
    let locale = to_locale(lang);
    let connector_id = input.pinned.server.clone();
    let app_name = input.app_name.to_string();

    // Gate 1: active narrow consent + non-revoked ledger state.
    if let Err(block) = require_active_consent(
        input.store,
        ledger,
        &connector_id,
        input.action_id,
        input.workflow_id,
    ) {
        let msg = block.owner_message(lang).to_string();
        let outcome = if matches!(block, ConnectorBlock::NotGranted) {
            TestOutcome::SkippedConsent
        } else {
            TestOutcome::ConsentBlocked {
                reason: msg.clone(),
            }
        };
        let view = ConnectionTestView {
            contract_version: CONTRACT_VERSION.to_string(),
            render: D07RenderMeta::default(),
            lang,
            connector_id: connector_id.clone(),
            app_name,
            credential_ref: input
                .store
                .permission(&connector_id)
                .map(|p| p.credential_ref.as_str().to_string()),
            is_ready: false,
            can_send: false,
            tone: StatusTone::Red,
            status_label: StatusTone::Red.label(lang).to_string(),
            status_detail: msg.clone(),
            owner_test_notice: None,
            outcome,
            decision_card: hold_card(&connector_id, lang, &msg),
        };
        return (view, None);
    }

    let cred_ref_str = input
        .store
        .permission(&connector_id)
        .map(|p| p.credential_ref.as_str().to_string());

    // Gate 2: local vault availability check (if vault/secret_ref provided).
    if let (Some(vault), Some(secret_ref)) = (input.vault, input.secret_ref) {
        let vault_hold: Option<VaultHold> = match vault.has(secret_ref) {
            Ok(true) => None,
            Ok(false) => Some(
                VaultError::NotFound {
                    reference: secret_ref.clone(),
                }
                .hold(),
            ),
            Err(e) => Some(e.hold()),
        };
        if let Some(hold) = vault_hold {
            let msg = hold.owner_message(locale).to_string();
            let view = ConnectionTestView {
                contract_version: CONTRACT_VERSION.to_string(),
                render: D07RenderMeta::default(),
                lang,
                connector_id: connector_id.clone(),
                app_name,
                credential_ref: cred_ref_str,
                is_ready: false,
                can_send: false,
                tone: StatusTone::Red,
                status_label: StatusTone::Red.label(lang).to_string(),
                status_detail: msg.clone(),
                owner_test_notice: None,
                outcome: TestOutcome::VaultHold {
                    reason: msg.clone(),
                },
                decision_card: hold_card(&connector_id, lang, &msg),
            };
            return (view, None);
        }
    }

    // Gate 3: harmless read-only check (`reeve_connectors::connection_test`).
    let conn = test_connection(input.pinned, input.probe, input.tool_id, input.date);
    let status_detail = conn.owner_message(locale);
    let explain = explain_label(lang).to_string();

    let view = match &conn {
        Connection::Connected {
            date,
            may_do,
            digest,
            ..
        } => {
            let owner_test_notice = Some(match lang {
                Lang::English => format!(
                    "Practice check passed for {app_name}. No real message was sent."
                ),
                Lang::Indonesian => format!(
                    "Pemeriksaan latihan berhasil untuk {app_name}. Tidak ada pesan nyata yang dikirim."
                ),
            });
            let decision_card = match lang {
                Lang::English => SetupDecisionCard {
                    name: format!("confirm_connection_{connector_id}"),
                    question: "Keep this practice app connected?".to_string(),
                    options: vec![
                        Choice {
                            label: "Keep connected".to_string(),
                            recommended: true,
                        },
                        Choice {
                            label: "Disconnect now".to_string(),
                            recommended: false,
                        },
                        Choice {
                            label: explain,
                            recommended: false,
                        },
                    ],
                    reason: "The safe read check worked and nothing changed outside Reeve.".to_string(),
                    impact: "Marks this practice app ready for draft reminders; sends still ask you first.".to_string(),
                    risk: "None: every real send stays off until you approve a workflow separately.".to_string(),
                    cost: "Free in practice mode.".to_string(),
                    explain_first: "Reeve read one harmless practice item to confirm the link works, and recorded only a fingerprint of the check.".to_string(),
                    on_silence: OnSilence::Wait,
                    default_line: "If unanswered: keep ready and wait for your next step.".to_string(),
                    undo: Undo::Minutes(60),
                    undo_line: "Disconnect anytime in one tap.".to_string(),
                },
                Lang::Indonesian => SetupDecisionCard {
                    name: format!("confirm_connection_{connector_id}"),
                    question: "Pertahankan sambungan aplikasi latihan ini?".to_string(),
                    options: vec![
                        Choice {
                            label: "Pertahankan sambungan".to_string(),
                            recommended: true,
                        },
                        Choice {
                            label: "Putuskan sekarang".to_string(),
                            recommended: false,
                        },
                        Choice {
                            label: explain,
                            recommended: false,
                        },
                    ],
                    reason: "Pemeriksaan baca aman berhasil dan tidak ada yang diubah di luar Reeve.".to_string(),
                    impact: "Menandai aplikasi latihan ini siap untuk draf pengingat; mengirim tetap bertanya kepada Anda dulu.".to_string(),
                    risk: "Nihil: pengiriman nyata tetap mati sebelum Anda menyetujui alur kerja secara terpisah.".to_string(),
                    cost: "Gratis dalam mode latihan.".to_string(),
                    explain_first: "Reeve membaca satu data latihan yang aman untuk memastikan tautan bekerja, dan hanya mencatat sidik pemeriksaannya.".to_string(),
                    on_silence: OnSilence::Wait,
                    default_line: "Jika tidak dijawab: tetap siap dan tunggu langkah Anda berikutnya.".to_string(),
                    undo: Undo::Minutes(60),
                    undo_line: "Putuskan kapan saja dengan satu ketukan.".to_string(),
                },
            };
            ConnectionTestView {
                contract_version: CONTRACT_VERSION.to_string(),
                render: D07RenderMeta::default(),
                lang,
                connector_id,
                app_name,
                credential_ref: cred_ref_str,
                is_ready: true,
                can_send: false,
                tone: StatusTone::Green,
                status_label: StatusTone::Green.label(lang).to_string(),
                status_detail,
                owner_test_notice,
                outcome: TestOutcome::Connected {
                    date: date.clone(),
                    looks: may_do.looks,
                    changes: may_do.changes,
                    digest_prefix: digest.chars().take(16).collect(),
                },
                decision_card,
            }
        }
        Connection::Held { why, .. } => ConnectionTestView {
            contract_version: CONTRACT_VERSION.to_string(),
            render: D07RenderMeta::default(),
            lang,
            connector_id: connector_id.clone(),
            app_name,
            credential_ref: cred_ref_str,
            is_ready: false,
            can_send: false,
            tone: StatusTone::Red,
            status_label: StatusTone::Red.label(lang).to_string(),
            status_detail: status_detail.clone(),
            owner_test_notice: None,
            outcome: TestOutcome::Held {
                why: why.code().to_string(),
            },
            decision_card: hold_card(&connector_id, lang, &status_detail),
        },
    };
    (view, Some(conn))
}

/// Run [`run_mock_connection_test`] and append the resulting connection receipt into `ledger`
/// when the probe ran.
pub fn run_and_record_mock_connection_test<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    input: ConnectionTestInput<'_>,
    at: &str,
    operation_id: &str,
    receipt_hash: &str,
) -> Result<ConnectionTestView, ConnectionSetupError> {
    let tool_id = input.tool_id.to_string();
    let (view, maybe_conn) = run_mock_connection_test(ledger, input);
    if let Some(conn) = maybe_conn {
        let body = conn.receipt(&tool_id, at, operation_id, receipt_hash);
        append_checked(ledger, scanner, &body)
            .map_err(|e| ConnectionSetupError::Receipt(e.to_string()))?;
    }
    Ok(view)
}

/// Audit [`AppChoicesView`] for D-07 non-PWA rules, P2 format, and plain words.
pub fn verify_app_choices_view(view: &AppChoicesView) -> Vec<String> {
    let mut bad = Vec::new();
    if view.render.installable_pwa {
        bad.push("app choices view must never require PWA installation".to_string());
    }
    if view.apps.iter().any(|a| !a.is_mock) {
        bad.push("INC-3 app choices must stay mock-only".to_string());
    }
    bad.extend(view.decision_card.verify(view.lang));
    bad.extend(check_plain_text(&view.visible_text()));
    bad
}

/// Audit [`ConsentStepView`] for D-07 non-PWA rules, opaque credential handle, P2 format, and
/// plain words.
pub fn verify_consent_step_view(view: &ConsentStepView) -> Vec<String> {
    let mut bad = Vec::new();
    if view.render.installable_pwa {
        bad.push("consent step view must never require PWA installation".to_string());
    }
    if CredentialRef::new(&view.credential_ref).is_err() {
        bad.push("consent step view carries invalid credential reference".to_string());
    }
    bad.extend(view.decision_card.verify(view.lang));
    bad.extend(check_plain_text(&view.visible_text()));
    bad
}

/// Audit [`ConnectionTestView`] for fail-closed status/readiness, non-colour labels, P2 format,
/// and plain words.
pub fn verify_connection_test_view(view: &ConnectionTestView) -> Vec<String> {
    let mut bad = Vec::new();
    if view.render.installable_pwa {
        bad.push("connection test view must never require PWA installation".to_string());
    }
    if view.status_label.trim().is_empty() || view.status_detail.trim().is_empty() {
        bad.push("connection status must always include plain text labels".to_string());
    }
    if view.can_send {
        bad.push("connection setup must never send real messages".to_string());
    }
    match view.outcome {
        TestOutcome::Connected { .. } => {
            if !view.is_ready || view.tone != StatusTone::Green {
                bad.push("connected outcome must be Green and ready".to_string());
            }
        }
        TestOutcome::PendingCheck => {
            if view.is_ready || view.tone != StatusTone::Amber {
                bad.push("pending check outcome must stay Amber and not ready".to_string());
            }
        }
        TestOutcome::SkippedConsent
        | TestOutcome::ConsentBlocked { .. }
        | TestOutcome::VaultHold { .. }
        | TestOutcome::Held { .. } => {
            if view.is_ready || view.tone != StatusTone::Red {
                bad.push("failed or skipped outcome must stay Red and not ready".to_string());
            }
        }
    }
    bad.extend(view.decision_card.verify(view.lang));
    bad.extend(check_plain_text(&view.visible_text()));
    bad
}

/// Build accessible screen data (`T-UX-904`) pairing English and Indonesian connection test views.
pub fn accessible_connection_screen(
    en: &ConnectionTestView,
    id: &ConnectionTestView,
) -> ScreenData {
    let controls: Vec<ControlData> = en
        .decision_card
        .options
        .iter()
        .enumerate()
        .map(|(i, opt)| {
            let id_label = id.decision_card.options.get(i).map(|c| c.label.as_str());
            ControlData::new(
                &format!("conn-choice-{}", i + 1),
                Line::new("conn_choice", &opt.label, id_label),
            )
        })
        .collect();
    let (colour, icon) = match en.tone {
        StatusTone::Green => (Colour::Green, Icon::Plug),
        StatusTone::Amber => (Colour::Amber, Icon::Clock),
        StatusTone::Red => (Colour::Red, Icon::Warning),
    };
    let (desc_en, desc_id) = match en.tone {
        StatusTone::Green => (
            en.owner_test_notice
                .as_deref()
                .unwrap_or("Connected safely. Every use still asks you first."),
            id.owner_test_notice
                .as_deref()
                .unwrap_or("Terhubung dengan aman. Setiap pemakaian tetap bertanya dulu."),
        ),
        StatusTone::Amber => (
            "Waiting for your permission or safe check before connecting.",
            "Menunggu izin atau pemeriksaan aman Anda sebelum terhubung.",
        ),
        StatusTone::Red => (
            "Connection is on hold. Nothing was sent or changed.",
            "Sambungan ditahan. Tidak ada yang dikirim atau diubah.",
        ),
    };
    let state = StateData {
        state: StateKind::Held,
        name: Line::pair("conn_state_name", &en.status_label, &id.status_label),
        description: Line::pair("conn_state_desc", desc_en, desc_id),
        icon: Some(icon),
        colour: Some(colour),
    };
    ScreenData {
        screen: "connection_setup",
        controls,
        states: vec![state],
    }
}
