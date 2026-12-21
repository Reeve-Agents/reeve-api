//! T-UX-921: bilingual view data for guided first setup (BP-10.1, F-UX-09, SEQ-UX-09).
//!
//! Covers synthetic account details, English/Indonesian language choice, timezone selection,
//! synthetic contact confirmation, synthetic passkey setup, and plain-language terms agreement on
//! the D-07 Option B stack (Rust core + native web UI in `reeve-web` owner style + Tauri 2; never
//! a PWA per KEP-12).
//!
//! Rules:
//! - Library only: no real signup, no network, no clock, no model call.
//! - Incomplete setup **never** activates anything (`can_complete == false`, `workflows_activated == 0`).
//! - Even after all BP-10.1 setup steps finish, zero workflows are activated until built, audited,
//!   and passkey-approved separately.
//! - Main screens use plain business words only in English and Indonesian: one question under 20
//!   words, 2 to 4 options, one recommendation, impact, risk, cost, and "Explain first".

use crate::accessible_view::{Colour, ControlData, Icon, ScreenData, StateData, StateKind};
use crate::clarify::explain_label;
use crate::owner_language::Line;
use crate::p2_defs::{Choice, OnSilence, Undo, JARGON};
use crate::role::Role;
use reeve_api::requests::wib_timestamp;
use reeve_connectors::mock_build::looks_secret;
use reeve_receipts::{
    append_checked, sha256_hex, Body, GuardError, Ledger, OperationBody, OperationEvent,
    PiiScanner, Store,
};
use reeve_verify::Lang;
use reeve_workflow::copy::contains_jargon;
use serde::{Deserialize, Serialize};
use std::fmt;

/// Schema version for INC-3 guided setup and connection setup view data.
pub const CONTRACT_VERSION: &str = "inc3.v1";

/// Reeve is an ordinary web and Tauri application, never an installable PWA (KEP-12).
pub const INSTALLABLE_PWA: bool = false;

/// D-07 Option B owner style reference (`docs/06-design/ux/daily-view-style.md`).
pub const STYLE_REF: &str = "reeve_web_owner";

/// Receipt rail for guided setup events (such as terms agreement).
pub const RAIL: &str = "guided_setup";

/// Current plain-language privacy and terms summary version.
pub const TERMS_VERSION: &str = "terms-v1";

/// Fixed synthetic practice confirmation code for mock contact confirmation (`BP-10.1.1.3`).
pub const SYNTHETIC_OTP_CODE: &str = "000000";

const INTERNAL: [&str; 7] = [
    "audit", "builder", "hash", "ledger", "receipt", "sandbox", "agent",
];

fn pick<'a>(lang: Lang, en: &'a str, id: &'a str) -> &'a str {
    match lang {
        Lang::English => en,
        Lang::Indonesian => id,
    }
}

/// D-07 Option B rendering target metadata for the shell (`T-UX-906` owns rendering).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct D07RenderMeta {
    pub stack: String,
    pub style_ref: String,
    pub installable_pwa: bool,
    pub is_synthetic: bool,
}

impl Default for D07RenderMeta {
    fn default() -> Self {
        Self {
            stack: "d07_option_b".to_string(),
            style_ref: STYLE_REF.to_string(),
            installable_pwa: INSTALLABLE_PWA,
            is_synthetic: true,
        }
    }
}

/// Plain P2-shaped decision card shared by guided setup and mock connection setup screens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetupDecisionCard {
    pub name: String,
    pub question: String,
    pub options: Vec<Choice>,
    pub reason: String,
    pub impact: String,
    pub risk: String,
    pub cost: String,
    pub explain_first: String,
    pub on_silence: OnSilence,
    pub default_line: String,
    pub undo: Undo,
    pub undo_line: String,
}

impl SetupDecisionCard {
    pub fn visible_text(&self) -> String {
        let opts = self
            .options
            .iter()
            .map(|o| o.label.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        format!(
            "{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}",
            self.question,
            opts,
            self.reason,
            self.impact,
            self.risk,
            self.cost,
            self.explain_first,
            self.default_line,
            self.undo_line
        )
    }

    /// Audit helper: checks P2 shape, Explain first placement, and absence of jargon.
    pub fn verify(&self, lang: Lang) -> Vec<String> {
        let mut bad = Vec::new();
        let words = self.question.split_whitespace().count();
        if self.question.trim().is_empty()
            || !self.question.trim_end().ends_with('?')
            || words >= 20
        {
            bad.push("question must be one plain question under 20 words".to_string());
        }
        if !(2..=4).contains(&self.options.len())
            || self.options.iter().any(|o| o.label.trim().is_empty())
        {
            bad.push("decision card must offer 2 to 4 labelled options".to_string());
        }
        if self.options.iter().filter(|o| o.recommended).count() != 1
            || self.reason.trim().is_empty()
        {
            bad.push(
                "decision card must have exactly one recommendation with a reason".to_string(),
            );
        }
        let explain = explain_label(lang);
        if self.options.last().map(|o| o.label.as_str()) != Some(explain)
            || self.options.iter().filter(|o| o.label == explain).count() != 1
        {
            bad.push("Explain first must appear once as the last option".to_string());
        }
        if self
            .options
            .iter()
            .any(|o| o.label == explain && o.recommended)
        {
            bad.push("Explain first must never be recommended".to_string());
        }
        for (label, text) in [
            ("impact", &self.impact),
            ("risk", &self.risk),
            ("cost", &self.cost),
            ("explain_first", &self.explain_first),
            ("default_line", &self.default_line),
            ("undo_line", &self.undo_line),
        ] {
            if text.trim().is_empty() {
                bad.push(format!("{label} must not be empty"));
            }
        }
        if self.on_silence == OnSilence::Proceed && !matches!(self.undo, Undo::Minutes(m) if m > 0)
        {
            bad.push("proceeding on silence requires an undo window".to_string());
        }
        bad.extend(check_plain_text(&self.visible_text()));
        bad
    }
}

/// Shared plain-word audit check used across setup views.
pub(crate) fn check_plain_text(text: &str) -> Vec<String> {
    let mut bad = Vec::new();
    if let Some(w) = contains_jargon(text) {
        bad.push(format!("technical word: {w}"));
    }
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).collect();
    for w in INTERNAL.iter().chain(JARGON.iter()) {
        if words.contains(w) {
            bad.push(format!("internal or technical word: {w}"));
        }
    }
    bad
}

/// Step in the guided setup onboarding flow (`BP-10.1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SetupStep {
    Language,
    Account,
    ContactConfirm,
    Passkey,
    Terms,
    Ready,
}

impl SetupStep {
    pub const ALL: [SetupStep; 6] = [
        SetupStep::Language,
        SetupStep::Account,
        SetupStep::ContactConfirm,
        SetupStep::Passkey,
        SetupStep::Terms,
        SetupStep::Ready,
    ];

    pub fn label(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (SetupStep::Language, Lang::English) => "Language and timezone",
            (SetupStep::Language, Lang::Indonesian) => "Bahasa dan zona waktu",
            (SetupStep::Account, Lang::English) => "Business details",
            (SetupStep::Account, Lang::Indonesian) => "Info usaha",
            (SetupStep::ContactConfirm, Lang::English) => "Confirm contact",
            (SetupStep::ContactConfirm, Lang::Indonesian) => "Konfirmasi kontak",
            (SetupStep::Passkey, Lang::English) => "Device passkey",
            (SetupStep::Passkey, Lang::Indonesian) => "Passkey perangkat",
            (SetupStep::Terms, Lang::English) => "Data and terms",
            (SetupStep::Terms, Lang::Indonesian) => "Data dan ketentuan",
            (SetupStep::Ready, Lang::English) => "Setup ready",
            (SetupStep::Ready, Lang::Indonesian) => "Pengaturan siap",
        }
    }
}

/// Indonesian / regional timezones offered during guided setup (`BP-10.1.1.2`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimezoneChoice {
    Wib,
    Wita,
    Wit,
}

impl TimezoneChoice {
    pub const ALL: [TimezoneChoice; 3] = [
        TimezoneChoice::Wib,
        TimezoneChoice::Wita,
        TimezoneChoice::Wit,
    ];

    pub fn iana_name(self) -> &'static str {
        match self {
            TimezoneChoice::Wib => "Asia/Jakarta",
            TimezoneChoice::Wita => "Asia/Makassar",
            TimezoneChoice::Wit => "Asia/Jayapura",
        }
    }

    pub fn label(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (TimezoneChoice::Wib, Lang::English) => "Western Indonesia (WIB)",
            (TimezoneChoice::Wib, Lang::Indonesian) => "Waktu Indonesia Barat (WIB)",
            (TimezoneChoice::Wita, Lang::English) => "Central Indonesia (WITA)",
            (TimezoneChoice::Wita, Lang::Indonesian) => "Waktu Indonesia Tengah (WITA)",
            (TimezoneChoice::Wit, Lang::English) => "Eastern Indonesia (WIT)",
            (TimezoneChoice::Wit, Lang::Indonesian) => "Waktu Indonesia Timur (WIT)",
        }
    }
}

/// Contact channel chosen during synthetic account creation (`BP-10.1.1.3`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContactChannel {
    WhatsApp,
    Email,
}

impl ContactChannel {
    pub fn label(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (ContactChannel::WhatsApp, Lang::English) => "WhatsApp",
            (ContactChannel::WhatsApp, Lang::Indonesian) => "WhatsApp",
            (ContactChannel::Email, Lang::English) => "Email",
            (ContactChannel::Email, Lang::Indonesian) => "Email",
        }
    }
}

/// Synthetic account draft (`BP-10.1.1.1`). No real signup or personal details.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyntheticAccount {
    pub owner_alias: String,
    pub business_name: String,
    pub contact_channel: ContactChannel,
    pub synthetic_contact_label: String,
}

impl SyntheticAccount {
    pub fn new(
        owner_alias: &str,
        business_name: &str,
        contact_channel: ContactChannel,
        synthetic_contact_label: &str,
    ) -> Result<Self, SetupError> {
        let owner = owner_alias.trim();
        let biz = business_name.trim();
        let contact = synthetic_contact_label.trim();
        if owner.is_empty()
            || owner.chars().count() > 64
            || biz.is_empty()
            || biz.chars().count() > 80
            || contact.is_empty()
            || contact.chars().count() > 64
        {
            return Err(SetupError::InvalidField("account_details"));
        }
        if looks_secret(owner) || looks_secret(biz) || looks_secret(contact) {
            return Err(SetupError::UnsafeInput);
        }
        Ok(Self {
            owner_alias: owner.to_string(),
            business_name: biz.to_string(),
            contact_channel,
            synthetic_contact_label: contact.to_string(),
        })
    }
}

/// Confirmation status for the synthetic contact check (`BP-10.1.1.3`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ContactVerification {
    Unverified,
    Verified { at: u64 },
}

/// Backup device choice (`BP-10.1.2.3`). Deferring is allowed without blocking setup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "choice", rename_all = "snake_case")]
pub enum BackupDeviceChoice {
    Undecided,
    AddedSynthetic { backup_id: String },
    Later,
}

/// Synthetic passkey step state (`BP-10.1.2`). Explicitly marked synthetic, never real hardware.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum PasskeyStepState {
    NotRegistered,
    RegisteredSynthetic {
        credential_id: String,
        is_synthetic: bool,
        backup: BackupDeviceChoice,
    },
}

/// Plain-language terms agreement state (`BP-10.1.3`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum TermsStepState {
    Pending,
    Agreed {
        at: u64,
        summary_version: String,
        receipt_hash: String,
    },
}

/// Requirement missing before guided setup can finish (`BP-10.1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MissingRequirement {
    Language,
    Timezone,
    Account,
    ContactConfirmation,
    Passkey,
    Terms,
    Discarded,
}

impl MissingRequirement {
    pub fn owner_message(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Self::Language, Lang::English) => "Pick your language first.",
            (Self::Language, Lang::Indonesian) => "Pilih bahasa Anda dulu.",
            (Self::Timezone, Lang::English) => "Pick your timezone first.",
            (Self::Timezone, Lang::Indonesian) => "Pilih zona waktu Anda dulu.",
            (Self::Account, Lang::English) => "Fill in your name, business name, and contact.",
            (Self::Account, Lang::Indonesian) => "Isi nama, nama usaha, dan kontak Anda.",
            (Self::ContactConfirmation, Lang::English) => "Confirm your contact code first.",
            (Self::ContactConfirmation, Lang::Indonesian) => "Konfirmasi kode kontak Anda dulu.",
            (Self::Passkey, Lang::English) => "Set up your practice passkey first.",
            (Self::Passkey, Lang::Indonesian) => "Atur passkey latihan Anda dulu.",
            (Self::Terms, Lang::English) => "Agree to how Reeve handles your data first.",
            (Self::Terms, Lang::Indonesian) => "Setujui cara Reeve menjaga data Anda dulu.",
            (Self::Discarded, Lang::English) => "This setup draft was discarded.",
            (Self::Discarded, Lang::Indonesian) => "Draf pengaturan ini sudah dibuang.",
        }
    }
}

/// Why a setup operation or activation check failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupError {
    NoOwner,
    OtherOwner,
    WrongRole,
    ClockUnavailable,
    InvalidField(&'static str),
    UnsafeInput,
    WrongVerificationCode,
    CorruptDraft,
    Incomplete(Vec<MissingRequirement>),
    Receipt(GuardError),
}

impl SetupError {
    pub fn owner_message(&self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Self::NoOwner, Lang::English) => "Sign in first to continue setup.",
            (Self::NoOwner, Lang::Indonesian) => "Masuk dulu untuk melanjutkan pengaturan.",
            (Self::OtherOwner, Lang::English) => {
                "This draft belongs to someone else, so nothing was opened."
            }
            (Self::OtherOwner, Lang::Indonesian) => "Draf ini milik orang lain, jadi tidak dibuka.",
            (Self::WrongRole, Lang::English) => "Only the owner can complete account setup.",
            (Self::WrongRole, Lang::Indonesian) => {
                "Hanya pemilik yang bisa menyelesaikan pengaturan akun."
            }
            (Self::ClockUnavailable, Lang::English) => {
                "Reeve could not read the current time, so nothing was activated."
            }
            (Self::ClockUnavailable, Lang::Indonesian) => {
                "Reeve tidak bisa membaca waktu saat ini, jadi belum ada yang diaktifkan."
            }
            (Self::WrongVerificationCode, Lang::English) => {
                "That confirmation code did not match. Try again."
            }
            (Self::WrongVerificationCode, Lang::Indonesian) => {
                "Kode konfirmasi itu belum cocok. Coba lagi."
            }
            (Self::CorruptDraft, Lang::English) => {
                "The saved setup draft could not be read, so nothing was activated."
            }
            (Self::CorruptDraft, Lang::Indonesian) => {
                "Draf pengaturan yang tersimpan tidak bisa dibaca, jadi belum ada yang diaktifkan."
            }
            (Self::Incomplete(_), Lang::English) => {
                "Setup is not finished yet, so nothing was activated."
            }
            (Self::Incomplete(_), Lang::Indonesian) => {
                "Pengaturan belum selesai, jadi belum ada yang diaktifkan."
            }
            (_, Lang::English) => "Reeve could not save that step safely. Nothing was activated.",
            (_, Lang::Indonesian) => {
                "Reeve tidak bisa menyimpan langkah itu dengan aman. Belum ada yang diaktifkan."
            }
        }
    }
}

impl fmt::Display for SetupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoOwner => write!(f, "empty owner id"),
            Self::OtherOwner => write!(f, "draft belongs to another owner"),
            Self::WrongRole => write!(f, "only the owner can complete setup"),
            Self::ClockUnavailable => write!(f, "clock unavailable"),
            Self::InvalidField(field) => write!(f, "invalid setup field: {field}"),
            Self::UnsafeInput => write!(f, "unsafe input rejected"),
            Self::WrongVerificationCode => write!(f, "verification code mismatch"),
            Self::CorruptDraft => write!(f, "corrupt setup draft"),
            Self::Incomplete(reqs) => write!(f, "incomplete setup: {} step(s) missing", reqs.len()),
            Self::Receipt(e) => write!(f, "receipt error: {e}"),
        }
    }
}

impl std::error::Error for SetupError {}

/// Tracks whether any workflow was activated. Setup must leave `active_workflows == 0`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActivationState {
    pub account_ready: bool,
    pub active_workflows: usize,
}

/// Outcome of completing `BP-10.1` setup. Never activates workflows automatically.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetupCompletion {
    pub owner_id: String,
    pub account_ready: bool,
    pub is_synthetic: bool,
    pub workflows_activated: usize,
    pub lang: Lang,
    pub timezone: TimezoneChoice,
    pub message: String,
}

/// Mutable draft of guided setup (`BP-10.1`, `F-UX-09`, `SEQ-UX-09`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetupDraft {
    pub owner_id: String,
    pub lang: Lang,
    pub language_confirmed: bool,
    pub timezone: Option<TimezoneChoice>,
    pub account: Option<SyntheticAccount>,
    pub contact_verified: ContactVerification,
    pub passkey: PasskeyStepState,
    pub terms: TermsStepState,
    pub saved_later: bool,
    pub discarded: bool,
    pub setup_completed: bool,
    pub workflows_activated: usize,
}

impl SetupDraft {
    /// Start an empty guided setup draft for `owner_id` (nothing active).
    pub fn new(owner_id: &str) -> Result<Self, SetupError> {
        let owner = owner_id.trim();
        if owner.is_empty() || owner.chars().count() > 64 {
            return Err(SetupError::NoOwner);
        }
        if looks_secret(owner) {
            return Err(SetupError::UnsafeInput);
        }
        Ok(Self {
            owner_id: owner.to_string(),
            lang: Lang::English,
            language_confirmed: false,
            timezone: None,
            account: None,
            contact_verified: ContactVerification::Unverified,
            passkey: PasskeyStepState::NotRegistered,
            terms: TermsStepState::Pending,
            saved_later: false,
            discarded: false,
            setup_completed: false,
            workflows_activated: 0,
        })
    }

    pub fn choose_language_and_timezone(&mut self, lang: Lang, timezone: TimezoneChoice) {
        self.lang = lang;
        self.language_confirmed = true;
        self.timezone = Some(timezone);
        self.saved_later = false;
    }

    pub fn set_synthetic_account(&mut self, account: SyntheticAccount) {
        self.account = Some(account);
        self.contact_verified = ContactVerification::Unverified;
        self.saved_later = false;
    }

    pub fn confirm_contact_code(&mut self, code: &str, now: Option<u64>) -> Result<(), SetupError> {
        if self.account.is_none() {
            return Err(SetupError::Incomplete(vec![MissingRequirement::Account]));
        }
        let now = now.ok_or(SetupError::ClockUnavailable)?;
        if code.trim() != SYNTHETIC_OTP_CODE {
            return Err(SetupError::WrongVerificationCode);
        }
        self.contact_verified = ContactVerification::Verified { at: now };
        self.saved_later = false;
        Ok(())
    }

    pub fn register_synthetic_passkey(&mut self, credential_id: &str) -> Result<(), SetupError> {
        let cred = credential_id.trim();
        if cred.is_empty() || cred.chars().count() > 64 || looks_secret(cred) {
            return Err(SetupError::InvalidField("credential_id"));
        }
        self.passkey = PasskeyStepState::RegisteredSynthetic {
            credential_id: cred.to_string(),
            is_synthetic: true,
            backup: BackupDeviceChoice::Undecided,
        };
        self.saved_later = false;
        Ok(())
    }

    pub fn set_backup_device_choice(
        &mut self,
        choice: BackupDeviceChoice,
    ) -> Result<(), SetupError> {
        match &mut self.passkey {
            PasskeyStepState::NotRegistered => {
                Err(SetupError::Incomplete(vec![MissingRequirement::Passkey]))
            }
            PasskeyStepState::RegisteredSynthetic { backup, .. } => {
                if let BackupDeviceChoice::AddedSynthetic { backup_id } = &choice {
                    if backup_id.trim().is_empty()
                        || backup_id.chars().count() > 64
                        || looks_secret(backup_id)
                    {
                        return Err(SetupError::InvalidField("backup_id"));
                    }
                }
                *backup = choice;
                Ok(())
            }
        }
    }

    /// Record terms acceptance (`BP-10.1.3.2`) into the hash-chained ledger.
    pub fn accept_terms<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        role: Role,
    ) -> Result<(), SetupError> {
        if role != Role::Owner {
            return Err(SetupError::WrongRole);
        }
        let now = now.ok_or(SetupError::ClockUnavailable)?;
        let summary_en = terms_summary_lines(Lang::English).join(" ");
        let receipt_hash = sha256_hex(format!("{TERMS_VERSION}:{summary_en}").as_bytes());
        let body = Body::Operation(OperationBody {
            at: wib_timestamp(now as i64),
            operation_id: format!("setup:terms:{}", self.owner_id),
            rail: RAIL.to_string(),
            event: OperationEvent::MessageLogged,
            tenant: None,
            amount: None,
            r#ref: Some(format!("terms_agreed:{TERMS_VERSION}")),
            channel: None,
            receipt_hash: receipt_hash.clone(),
            recipe_version_hash: None,
        });
        append_checked(ledger, scanner, &body).map_err(SetupError::Receipt)?;
        self.terms = TermsStepState::Agreed {
            at: now,
            summary_version: TERMS_VERSION.to_string(),
            receipt_hash,
        };
        self.saved_later = false;
        Ok(())
    }

    /// Mark draft as saved for later (`F-UX-09`, `SEQ-UX-09`). Never activates anything.
    pub fn save_for_later(&mut self) {
        self.saved_later = true;
        self.setup_completed = false;
        self.workflows_activated = 0;
    }

    /// Discard the draft (`F-UX-09`). Never activates anything.
    pub fn discard(&mut self) {
        self.discarded = true;
        self.saved_later = false;
        self.setup_completed = false;
        self.workflows_activated = 0;
    }

    pub fn save_draft_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".to_string())
    }

    /// Restore a saved draft for `expected_owner`. Fails closed on corrupt JSON or wrong owner.
    pub fn restore_draft_json(expected_owner: &str, raw: &str) -> Result<Self, SetupError> {
        if expected_owner.trim().is_empty() {
            return Err(SetupError::NoOwner);
        }
        let draft: SetupDraft = serde_json::from_str(raw).map_err(|_| SetupError::CorruptDraft)?;
        if draft.owner_id.trim().is_empty() {
            return Err(SetupError::CorruptDraft);
        }
        if draft.owner_id != expected_owner {
            return Err(SetupError::OtherOwner);
        }
        if draft.workflows_activated != 0 {
            return Err(SetupError::CorruptDraft);
        }
        Ok(draft)
    }

    pub fn missing_requirements(&self) -> Vec<MissingRequirement> {
        if self.discarded {
            return vec![MissingRequirement::Discarded];
        }
        let mut missing = Vec::new();
        if !self.language_confirmed {
            missing.push(MissingRequirement::Language);
        }
        if self.timezone.is_none() {
            missing.push(MissingRequirement::Timezone);
        }
        if self.account.is_none() {
            missing.push(MissingRequirement::Account);
        }
        if !matches!(self.contact_verified, ContactVerification::Verified { .. }) {
            missing.push(MissingRequirement::ContactConfirmation);
        }
        if !matches!(self.passkey, PasskeyStepState::RegisteredSynthetic { .. }) {
            missing.push(MissingRequirement::Passkey);
        }
        if !matches!(self.terms, TermsStepState::Agreed { .. }) {
            missing.push(MissingRequirement::Terms);
        }
        missing
    }

    pub fn can_complete(&self) -> bool {
        self.missing_requirements().is_empty() && !self.discarded
    }

    pub fn current_step(&self) -> SetupStep {
        if !self.language_confirmed || self.timezone.is_none() {
            SetupStep::Language
        } else if self.account.is_none() {
            SetupStep::Account
        } else if !matches!(self.contact_verified, ContactVerification::Verified { .. }) {
            SetupStep::ContactConfirm
        } else if !matches!(self.passkey, PasskeyStepState::RegisteredSynthetic { .. }) {
            SetupStep::Passkey
        } else if !matches!(self.terms, TermsStepState::Agreed { .. }) {
            SetupStep::Terms
        } else {
            SetupStep::Ready
        }
    }

    /// Finish onboarding identity setup (`BP-10.1`). Refuses fail-closed if any step is missing.
    /// Even when complete, zero workflows are activated (`active_workflows` stays `0`).
    pub fn complete_setup(
        &mut self,
        role: Role,
        activation: &mut ActivationState,
    ) -> Result<SetupCompletion, SetupError> {
        if role != Role::Owner {
            return Err(SetupError::WrongRole);
        }
        let missing = self.missing_requirements();
        if !missing.is_empty() {
            self.setup_completed = false;
            self.workflows_activated = 0;
            activation.account_ready = false;
            return Err(SetupError::Incomplete(missing));
        }
        let tz = self
            .timezone
            .ok_or_else(|| SetupError::Incomplete(vec![MissingRequirement::Timezone]))?;
        self.setup_completed = true;
        self.workflows_activated = 0;
        activation.account_ready = true;
        // Guided setup never activates workflows; workflows require separate audit + passkey approval.
        Ok(SetupCompletion {
            owner_id: self.owner_id.clone(),
            account_ready: true,
            is_synthetic: true,
            workflows_activated: activation.active_workflows,
            lang: self.lang,
            timezone: tz,
            message: pick(
                self.lang,
                "Your practice account setup is ready. No automation is active yet.",
                "Pengaturan akun latihan Anda sudah siap. Belum ada otomatisasi yang aktif.",
            )
            .to_string(),
        })
    }
}

/// Progress item shown in the guided setup stepper (non-colour label + status).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepProgressItem {
    pub step: SetupStep,
    pub label: String,
    pub state_label: String,
    pub completed: bool,
    pub current: bool,
}

/// Plain-language data for the language & timezone step (`BP-10.1.1.2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageStepView {
    pub selected_lang: Lang,
    pub selected_timezone: Option<TimezoneChoice>,
    pub timezone_options: Vec<TimezoneOptionView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimezoneOptionView {
    pub choice: TimezoneChoice,
    pub iana: String,
    pub label: String,
}

/// Plain-language data for the synthetic account and OTP step (`BP-10.1.1.1`, `BP-10.1.1.3`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountStepView {
    pub is_synthetic: bool,
    pub synthetic_badge: String,
    pub owner_alias: Option<String>,
    pub business_name: Option<String>,
    pub contact_channel: Option<ContactChannel>,
    pub synthetic_contact_label: Option<String>,
    pub contact_confirmed: bool,
    pub status_label: String,
}

/// Plain-language data for the synthetic passkey step (`BP-10.1.2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PasskeyStepView {
    pub is_synthetic: bool,
    pub synthetic_badge: String,
    pub explanation: String,
    pub registered: bool,
    pub backup_status: String,
}

/// Plain-language data for the data & terms agreement step (`BP-10.1.3`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TermsStepView {
    pub summary_version: String,
    pub summary_lines: Vec<String>,
    pub agreed: bool,
    pub status_label: String,
}

/// Complete bilingual-ready view model for guided first setup (`T-UX-921`, `D-07` Option B).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuidedSetupView {
    pub contract_version: String,
    pub render: D07RenderMeta,
    pub owner_id: String,
    pub lang: Lang,
    pub title: String,
    pub subtitle: String,
    pub current_step: SetupStep,
    pub progress: Vec<StepProgressItem>,
    pub can_complete: bool,
    pub workflows_activated: usize,
    pub missing_steps: Vec<String>,
    pub language_step: LanguageStepView,
    pub account_step: AccountStepView,
    pub passkey_step: PasskeyStepView,
    pub terms_step: TermsStepView,
    pub decision_card: SetupDecisionCard,
    pub save_later_card: SetupDecisionCard,
}

impl GuidedSetupView {
    pub fn visible_text(&self) -> String {
        let mut parts = vec![
            self.title.clone(),
            self.subtitle.clone(),
            self.account_step.synthetic_badge.clone(),
            self.account_step.status_label.clone(),
            self.passkey_step.synthetic_badge.clone(),
            self.passkey_step.explanation.clone(),
            self.passkey_step.backup_status.clone(),
            self.terms_step.status_label.clone(),
            self.decision_card.visible_text(),
            self.save_later_card.visible_text(),
        ];
        for item in &self.progress {
            parts.push(item.label.clone());
            parts.push(item.state_label.clone());
        }
        for line in &self.terms_step.summary_lines {
            parts.push(line.clone());
        }
        for m in &self.missing_steps {
            parts.push(m.clone());
        }
        parts.join("\n")
    }
}

/// One-sentence explanation of passkeys (`BP-10.1.2.1`).
pub fn passkey_explanation(lang: Lang) -> &'static str {
    match lang {
        Lang::English => {
            "A passkey uses your own phone or laptop to approve important actions in one tap, with no password to remember."
        }
        Lang::Indonesian => {
            "Passkey memakai ponsel atau laptop Anda sendiri untuk menyetujui tindakan penting dengan satu ketukan, tanpa kata sandi yang perlu diingat."
        }
    }
}

/// One-page plain summary of what Reeve keeps private vs pseudonymises (`BP-10.1.3.1`).
pub fn terms_summary_lines(lang: Lang) -> Vec<String> {
    match lang {
        Lang::English => vec![
            "App sign-in keys stay on your own device and never leave it.".to_string(),
            "Customer names, phone numbers, and private numbers are masked before any outside text check.".to_string(),
            "Nothing sends messages or spends money without your approval first.".to_string(),
            "Reeve never sells or shares your business records.".to_string(),
        ],
        Lang::Indonesian => vec![
            "Kunci masuk aplikasi tetap tersimpan di perangkat Anda sendiri dan tidak pernah keluar.".to_string(),
            "Nama pelanggan, nomor telepon, dan angka pribadi disamarkan sebelum pemeriksaan teks di luar.".to_string(),
            "Tidak ada yang mengirim pesan atau mengeluarkan uang tanpa persetujuan Anda dulu.".to_string(),
            "Reeve tidak pernah menjual atau membagikan catatan usaha Anda.".to_string(),
        ],
    }
}

/// F-UX-09 decision card: "Save your setup and continue later?".
pub fn save_and_resume_card(lang: Lang) -> SetupDecisionCard {
    let explain = explain_label(lang).to_string();
    match lang {
        Lang::English => SetupDecisionCard {
            name: "save_guided_setup".to_string(),
            question: "Save your setup and continue later?".to_string(),
            options: vec![
                Choice {
                    label: "Save and continue later".to_string(),
                    recommended: true,
                },
                Choice {
                    label: "Discard draft".to_string(),
                    recommended: false,
                },
                Choice {
                    label: explain,
                    recommended: false,
                },
            ],
            reason: "Saving avoids re-entering the details later.".to_string(),
            impact: "Your setup stays incomplete and nothing starts running.".to_string(),
            risk: "A saved draft may need a quick review when you return.".to_string(),
            cost: "Free, Rp0.".to_string(),
            explain_first:
                "Reeve saves only your draft setup steps. No automation is turned on until everything is finished, checked, and approved.".to_string(),
            on_silence: OnSilence::Wait,
            default_line: "If unanswered: keep as draft and do not activate anything.".to_string(),
            undo: Undo::Minutes(60),
            undo_line: "You can edit or delete the draft anytime before approval.".to_string(),
        },
        Lang::Indonesian => SetupDecisionCard {
            name: "save_guided_setup".to_string(),
            question: "Simpan pengaturan dan lanjutkan nanti?".to_string(),
            options: vec![
                Choice {
                    label: "Simpan dan lanjutkan nanti".to_string(),
                    recommended: true,
                },
                Choice {
                    label: "Buang draf".to_string(),
                    recommended: false,
                },
                Choice {
                    label: explain,
                    recommended: false,
                },
            ],
            reason: "Menyimpan menghindarkan Anda mengetik ulang nanti.".to_string(),
            impact: "Pengaturan tetap belum selesai dan belum ada yang berjalan.".to_string(),
            risk: "Draf yang disimpan mungkin perlu diperiksa ulang saat Anda kembali.".to_string(),
            cost: "Gratis, Rp0.".to_string(),
            explain_first:
                "Reeve hanya menyimpan draf langkah pengaturan Anda. Tidak ada otomatisasi yang aktif sebelum semua selesai, diperiksa, dan disetujui.".to_string(),
            on_silence: OnSilence::Wait,
            default_line: "Jika tidak dijawab: simpan sebagai draf dan jangan aktifkan apa pun.".to_string(),
            undo: Undo::Minutes(60),
            undo_line: "Anda bisa mengubah atau menghapus draf kapan saja sebelum disetujui.".to_string(),
        },
    }
}

fn step_decision_card(draft: &SetupDraft, step: SetupStep) -> SetupDecisionCard {
    let lang = draft.lang;
    let explain = explain_label(lang).to_string();
    match (step, lang) {
        (SetupStep::Language, Lang::English) => SetupDecisionCard {
            name: "setup_language".to_string(),
            question: "Pick your language and timezone?".to_string(),
            options: vec![
                Choice {
                    label: "Use selected language".to_string(),
                    recommended: true,
                },
                Choice {
                    label: "Switch language".to_string(),
                    recommended: false,
                },
                Choice {
                    label: explain,
                    recommended: false,
                },
            ],
            reason: "Every screen and message follows the language you pick here.".to_string(),
            impact: "All owner screens switch to your chosen language and local time.".to_string(),
            risk: "Low: you can change language or timezone later in Settings.".to_string(),
            cost: "Free, Rp0.".to_string(),
            explain_first: "Choosing Indonesian or English sets how Reeve speaks to you and formats your local times.".to_string(),
            on_silence: OnSilence::Wait,
            default_line: "If unanswered: wait and keep setup paused.".to_string(),
            undo: Undo::Minutes(60),
            undo_line: "Change language anytime in Settings.".to_string(),
        },
        (SetupStep::Language, Lang::Indonesian) => SetupDecisionCard {
            name: "setup_language".to_string(),
            question: "Pilih bahasa dan zona waktu Anda?".to_string(),
            options: vec![
                Choice {
                    label: "Pakai bahasa terpilih".to_string(),
                    recommended: true,
                },
                Choice {
                    label: "Ganti bahasa".to_string(),
                    recommended: false,
                },
                Choice {
                    label: explain,
                    recommended: false,
                },
            ],
            reason: "Semua layar dan pesan akan mengikuti bahasa yang Anda pilih di sini.".to_string(),
            impact: "Seluruh layar pemilik memakai bahasa dan waktu lokal pilihan Anda.".to_string(),
            risk: "Rendah: Anda bisa mengubah bahasa atau zona waktu nanti di Pengaturan.".to_string(),
            cost: "Gratis, Rp0.".to_string(),
            explain_first: "Memilih bahasa Indonesia atau Inggris menentukan cara Reeve berbicara kepada Anda dan format waktu lokal.".to_string(),
            on_silence: OnSilence::Wait,
            default_line: "Jika tidak dijawab: tunggu dan biarkan pengaturan dijeda.".to_string(),
            undo: Undo::Minutes(60),
            undo_line: "Ubah bahasa kapan saja di Pengaturan.".to_string(),
        },
        (SetupStep::Account | SetupStep::ContactConfirm, Lang::English) => SetupDecisionCard {
            name: "setup_account".to_string(),
            question: "Save these practice business details?".to_string(),
            options: vec![
                Choice {
                    label: "Save practice details".to_string(),
                    recommended: true,
                },
                Choice {
                    label: "Save for later".to_string(),
                    recommended: false,
                },
                Choice {
                    label: explain,
                    recommended: false,
                },
            ],
            reason: "This practice profile prepares your workspace without a live signup.".to_string(),
            impact: "Saves your practice business name and confirmed contact locally.".to_string(),
            risk: "No real account is created and no real message is sent.".to_string(),
            cost: "Free, Rp0.".to_string(),
            explain_first: "In this preview, Reeve checks a practice confirmation code without sending any real message.".to_string(),
            on_silence: OnSilence::Wait,
            default_line: "If unanswered: keep as incomplete draft.".to_string(),
            undo: Undo::Minutes(60),
            undo_line: "Edit your business details anytime before finishing.".to_string(),
        },
        (SetupStep::Account | SetupStep::ContactConfirm, Lang::Indonesian) => SetupDecisionCard {
            name: "setup_account".to_string(),
            question: "Simpan info usaha latihan ini?".to_string(),
            options: vec![
                Choice {
                    label: "Simpan info latihan".to_string(),
                    recommended: true,
                },
                Choice {
                    label: "Simpan untuk nanti".to_string(),
                    recommended: false,
                },
                Choice {
                    label: explain,
                    recommended: false,
                },
            ],
            reason: "Profil latihan ini menyiapkan ruang kerja tanpa pendaftaran nyata.".to_string(),
            impact: "Menyimpan nama usaha latihan dan kontak terkonfirmasi secara lokal.".to_string(),
            risk: "Tidak ada akun nyata yang dibuat dan tidak ada pesan nyata yang dikirim.".to_string(),
            cost: "Gratis, Rp0.".to_string(),
            explain_first: "Dalam pratinjau ini, Reeve memeriksa kode konfirmasi latihan tanpa mengirim pesan nyata.".to_string(),
            on_silence: OnSilence::Wait,
            default_line: "Jika tidak dijawab: simpan sebagai draf belum selesai.".to_string(),
            undo: Undo::Minutes(60),
            undo_line: "Ubah info usaha kapan saja sebelum selesai.".to_string(),
        },
        (SetupStep::Passkey, Lang::English) => SetupDecisionCard {
            name: "setup_passkey".to_string(),
            question: "Set up your practice passkey now?".to_string(),
            options: vec![
                Choice {
                    label: "Set up practice passkey".to_string(),
                    recommended: true,
                },
                Choice {
                    label: "Add backup later".to_string(),
                    recommended: false,
                },
                Choice {
                    label: explain,
                    recommended: false,
                },
            ],
            reason: "A passkey confirms your approvals without passwords.".to_string(),
            impact: "Prepares a practice passkey for this preview and lets you defer a backup device.".to_string(),
            risk: "This is a practice passkey only, not a real device key yet.".to_string(),
            cost: "Free, Rp0.".to_string(),
            explain_first: passkey_explanation(Lang::English).to_string(),
            on_silence: OnSilence::Wait,
            default_line: "If unanswered: leave passkey unset and keep setup inactive.".to_string(),
            undo: Undo::Minutes(60),
            undo_line: "You can replace or add a backup device later.".to_string(),
        },
        (SetupStep::Passkey, Lang::Indonesian) => SetupDecisionCard {
            name: "setup_passkey".to_string(),
            question: "Atur passkey latihan Anda sekarang?".to_string(),
            options: vec![
                Choice {
                    label: "Atur passkey latihan".to_string(),
                    recommended: true,
                },
                Choice {
                    label: "Tambah cadangan nanti".to_string(),
                    recommended: false,
                },
                Choice {
                    label: explain,
                    recommended: false,
                },
            ],
            reason: "Passkey memastikan persetujuan Anda tanpa kata sandi.".to_string(),
            impact: "Menyiapkan passkey latihan untuk pratinjau ini dan menunda perangkat cadangan.".to_string(),
            risk: "Ini baru passkey latihan, bukan kunci perangkat nyata.".to_string(),
            cost: "Gratis, Rp0.".to_string(),
            explain_first: passkey_explanation(Lang::Indonesian).to_string(),
            on_silence: OnSilence::Wait,
            default_line: "Jika tidak dijawab: biarkan passkey kosong dan jangan aktifkan apa pun.".to_string(),
            undo: Undo::Minutes(60),
            undo_line: "Anda bisa mengganti atau menambah perangkat cadangan nanti.".to_string(),
        },
        (SetupStep::Terms, Lang::English) => SetupDecisionCard {
            name: "setup_terms".to_string(),
            question: "Agree to how Reeve handles your data?".to_string(),
            options: vec![
                Choice {
                    label: "Agree and save record".to_string(),
                    recommended: true,
                },
                Choice {
                    label: "Not now".to_string(),
                    recommended: false,
                },
                Choice {
                    label: explain,
                    recommended: false,
                },
            ],
            reason: "Recording your agreement completes account setup safely.".to_string(),
            impact: "Saves a dated agreement record while keeping all automations off.".to_string(),
            risk: "No automation can start until you build, check, and approve one separately.".to_string(),
            cost: "Free, Rp0.".to_string(),
            explain_first: terms_summary_lines(Lang::English).join(" "),
            on_silence: OnSilence::Wait,
            default_line: "If unanswered: do not agree and keep setup incomplete.".to_string(),
            undo: Undo::No,
            undo_line: "You can review your data settings anytime in Settings.".to_string(),
        },
        (SetupStep::Terms, Lang::Indonesian) => SetupDecisionCard {
            name: "setup_terms".to_string(),
            question: "Setujui cara Reeve menjaga data Anda?".to_string(),
            options: vec![
                Choice {
                    label: "Setuju dan simpan catatan".to_string(),
                    recommended: true,
                },
                Choice {
                    label: "Belum sekarang".to_string(),
                    recommended: false,
                },
                Choice {
                    label: explain,
                    recommended: false,
                },
            ],
            reason: "Mencatat persetujuan Anda menyelesaikan pengaturan akun dengan aman.".to_string(),
            impact: "Menyimpan catatan persetujuan bertanggal dan membiarkan semua otomatisasi nonaktif.".to_string(),
            risk: "Tidak ada otomatisasi yang berjalan sebelum dibuat, diperiksa, dan disetujui terpisah.".to_string(),
            cost: "Gratis, Rp0.".to_string(),
            explain_first: terms_summary_lines(Lang::Indonesian).join(" "),
            on_silence: OnSilence::Wait,
            default_line: "Jika tidak dijawab: belum setuju dan pengaturan tetap belum selesai.".to_string(),
            undo: Undo::No,
            undo_line: "Anda bisa meninjau pengaturan data kapan saja di Pengaturan.".to_string(),
        },
        (SetupStep::Ready, Lang::English) => SetupDecisionCard {
            name: "setup_ready".to_string(),
            question: "Continue to connect your first app?".to_string(),
            options: vec![
                Choice {
                    label: "Choose apps next".to_string(),
                    recommended: true,
                },
                Choice {
                    label: "Stay on setup summary".to_string(),
                    recommended: false,
                },
                Choice {
                    label: explain,
                    recommended: false,
                },
            ],
            reason: "Account setup is finished and nothing is active yet.".to_string(),
            impact: "Opens the app selection step without sending or spending anything.".to_string(),
            risk: "None: every app connection still asks your permission first.".to_string(),
            cost: "Free, Rp0.".to_string(),
            explain_first: "Finishing account setup prepares your workspace only. Connecting apps and approving reminders happen step by step next.".to_string(),
            on_silence: OnSilence::Wait,
            default_line: "If unanswered: wait here with no active automation.".to_string(),
            undo: Undo::Minutes(60),
            undo_line: "You can edit any setup choice before connecting apps.".to_string(),
        },
        (SetupStep::Ready, Lang::Indonesian) => SetupDecisionCard {
            name: "setup_ready".to_string(),
            question: "Lanjut memilih aplikasi pertama Anda?".to_string(),
            options: vec![
                Choice {
                    label: "Pilih aplikasi berikut".to_string(),
                    recommended: true,
                },
                Choice {
                    label: "Tetap di ringkasan".to_string(),
                    recommended: false,
                },
                Choice {
                    label: explain,
                    recommended: false,
                },
            ],
            reason: "Pengaturan akun selesai dan belum ada yang aktif.".to_string(),
            impact: "Membuka langkah pilih aplikasi tanpa mengirim atau membelanjakan apa pun.".to_string(),
            risk: "Nihil: setiap sambungan aplikasi tetap meminta izin Anda dulu.".to_string(),
            cost: "Gratis, Rp0.".to_string(),
            explain_first: "Menyelesaikan pengaturan akun hanya menyiapkan ruang kerja Anda. Menghubungkan aplikasi dan menyetujui pengingat dilakukan bertahap setelah ini.".to_string(),
            on_silence: OnSilence::Wait,
            default_line: "Jika tidak dijawab: tunggu di sini tanpa otomatisasi aktif.".to_string(),
            undo: Undo::Minutes(60),
            undo_line: "Anda bisa mengubah pilihan pengaturan sebelum menghubungkan aplikasi.".to_string(),
        },
    }
}

/// Build the D-07 Option B guided setup view model from a [`SetupDraft`].
pub fn build_view(draft: &SetupDraft) -> GuidedSetupView {
    let lang = draft.lang;
    let current = draft.current_step();
    let missing = draft.missing_requirements();
    let step_done = |step: SetupStep| -> bool {
        match step {
            SetupStep::Language => draft.language_confirmed && draft.timezone.is_some(),
            SetupStep::Account => draft.account.is_some(),
            SetupStep::ContactConfirm => {
                matches!(draft.contact_verified, ContactVerification::Verified { .. })
            }
            SetupStep::Passkey => {
                matches!(draft.passkey, PasskeyStepState::RegisteredSynthetic { .. })
            }
            SetupStep::Terms => matches!(draft.terms, TermsStepState::Agreed { .. }),
            SetupStep::Ready => draft.can_complete() && draft.setup_completed,
        }
    };
    let progress = SetupStep::ALL
        .into_iter()
        .map(|step| {
            let completed = step_done(step);
            let is_current = step == current;
            let state_label = if completed {
                pick(lang, "Done", "Selesai")
            } else if is_current {
                pick(lang, "Current step", "Langkah saat ini")
            } else {
                pick(lang, "Waiting", "Menunggu")
            };
            StepProgressItem {
                step,
                label: step.label(lang).to_string(),
                state_label: state_label.to_string(),
                completed,
                current: is_current,
            }
        })
        .collect();

    let timezone_options = TimezoneChoice::ALL
        .into_iter()
        .map(|choice| TimezoneOptionView {
            choice,
            iana: choice.iana_name().to_string(),
            label: choice.label(lang).to_string(),
        })
        .collect();

    let contact_confirmed = matches!(draft.contact_verified, ContactVerification::Verified { .. });
    let account_step = AccountStepView {
        is_synthetic: true,
        synthetic_badge: pick(
            lang,
            "Practice setup (no real account)",
            "Pengaturan latihan (tanpa akun nyata)",
        )
        .to_string(),
        owner_alias: draft.account.as_ref().map(|a| a.owner_alias.clone()),
        business_name: draft.account.as_ref().map(|a| a.business_name.clone()),
        contact_channel: draft.account.as_ref().map(|a| a.contact_channel),
        synthetic_contact_label: draft
            .account
            .as_ref()
            .map(|a| a.synthetic_contact_label.clone()),
        contact_confirmed,
        status_label: if draft.account.is_none() {
            pick(lang, "Not filled yet", "Belum diisi")
        } else if contact_confirmed {
            pick(lang, "Contact confirmed", "Kontak terkonfirmasi")
        } else {
            pick(
                lang,
                "Waiting for confirmation code",
                "Menunggu kode konfirmasi",
            )
        }
        .to_string(),
    };

    let (registered, backup_status) = match &draft.passkey {
        PasskeyStepState::NotRegistered => (
            false,
            pick(lang, "Not set up yet", "Belum diatur").to_string(),
        ),
        PasskeyStepState::RegisteredSynthetic { backup, .. } => {
            let status = match backup {
                BackupDeviceChoice::Undecided => pick(
                    lang,
                    "Backup device optional",
                    "Perangkat cadangan opsional",
                ),
                BackupDeviceChoice::AddedSynthetic { .. } => pick(
                    lang,
                    "Practice backup added",
                    "Cadangan latihan ditambahkan",
                ),
                BackupDeviceChoice::Later => {
                    pick(lang, "Backup device deferred", "Perangkat cadangan ditunda")
                }
            };
            (true, status.to_string())
        }
    };

    let passkey_step = PasskeyStepView {
        is_synthetic: true,
        synthetic_badge: pick(
            lang,
            "Practice passkey (preview only)",
            "Passkey latihan (hanya pratinjau)",
        )
        .to_string(),
        explanation: passkey_explanation(lang).to_string(),
        registered,
        backup_status,
    };

    let agreed = matches!(draft.terms, TermsStepState::Agreed { .. });
    let terms_step = TermsStepView {
        summary_version: TERMS_VERSION.to_string(),
        summary_lines: terms_summary_lines(lang),
        agreed,
        status_label: if agreed {
            pick(lang, "Agreed and recorded", "Disetujui dan dicatat")
        } else {
            pick(
                lang,
                "Waiting for your agreement",
                "Menunggu persetujuan Anda",
            )
        }
        .to_string(),
    };

    GuidedSetupView {
        contract_version: CONTRACT_VERSION.to_string(),
        render: D07RenderMeta::default(),
        owner_id: draft.owner_id.clone(),
        lang,
        title: pick(lang, "Guided first setup", "Pengaturan awal terpandu").to_string(),
        subtitle: if draft.can_complete() {
            pick(
                lang,
                "Setup details are complete. No automation is active until approved.",
                "Detail pengaturan lengkap. Belum ada otomatisasi aktif sebelum disetujui.",
            )
            .to_string()
        } else {
            pick(
                lang,
                "Complete each step at your pace. Incomplete setup never starts anything.",
                "Lengkapi setiap langkah sesuai tempo Anda. Pengaturan belum selesai tidak menyalakan apa pun.",
            )
            .to_string()
        },
        current_step: current,
        progress,
        can_complete: draft.can_complete(),
        workflows_activated: 0,
        missing_steps: missing
            .iter()
            .map(|m| m.owner_message(lang).to_string())
            .collect(),
        language_step: LanguageStepView {
            selected_lang: lang,
            selected_timezone: draft.timezone,
            timezone_options,
        },
        account_step,
        passkey_step,
        terms_step,
        decision_card: step_decision_card(draft, current),
        save_later_card: save_and_resume_card(lang),
    }
}

/// Audit a guided setup view for D-07 non-PWA rules, zero-activation invariants, P2 format, and
/// plain business wording. Empty means valid.
pub fn verify_view(view: &GuidedSetupView) -> Vec<String> {
    let mut bad = Vec::new();
    if view.render.installable_pwa {
        bad.push("guided setup must never require PWA installation".to_string());
    }
    if view.workflows_activated != 0 {
        bad.push("guided setup must never activate workflows".to_string());
    }
    if !view.missing_steps.is_empty() && view.can_complete {
        bad.push("incomplete setup must never report can_complete = true".to_string());
    }
    if !view.account_step.is_synthetic || !view.passkey_step.is_synthetic {
        bad.push("INC-3 guided setup must remain explicitly synthetic".to_string());
    }
    bad.extend(view.decision_card.verify(view.lang));
    bad.extend(view.save_later_card.verify(view.lang));
    bad.extend(check_plain_text(&view.visible_text()));
    bad
}

/// Build accessible screen data (`T-UX-904`) pairing English and Indonesian setup views so
/// `accessible_view::check` can verify control labels and non-colour status descriptions.
pub fn accessible_screen(en: &GuidedSetupView, id: &GuidedSetupView) -> ScreenData {
    let mut controls: Vec<ControlData> = en
        .decision_card
        .options
        .iter()
        .enumerate()
        .map(|(i, opt)| {
            let id_label = id.decision_card.options.get(i).map(|c| c.label.as_str());
            ControlData::new(
                &format!("setup-choice-{}", i + 1),
                Line::new("setup_choice", &opt.label, id_label),
            )
        })
        .collect();
    for (i, opt) in en.save_later_card.options.iter().enumerate() {
        let id_label = id.save_later_card.options.get(i).map(|c| c.label.as_str());
        if !controls.iter().any(|c| c.label.english == opt.label) {
            controls.push(ControlData::new(
                &format!("setup-save-{}", i + 1),
                Line::new("setup_save_choice", &opt.label, id_label),
            ));
        }
    }
    let state = if en.can_complete {
        StateData {
            state: StateKind::Held,
            name: Line::pair("setup_state_name", "Setup ready", "Pengaturan siap"),
            description: Line::pair(
                "setup_state_desc",
                "Setup is complete and no automation is active yet.",
                "Pengaturan selesai dan belum ada otomatisasi aktif.",
            ),
            icon: Some(Icon::Clock),
            colour: Some(Colour::Green),
        }
    } else {
        StateData {
            state: StateKind::Held,
            name: Line::pair("setup_state_name", "Setup incomplete", "Belum selesai"),
            description: Line::pair(
                "setup_state_desc",
                "Setup is still a draft, so nothing is active or sent.",
                "Pengaturan masih draf, jadi belum ada yang aktif atau terkirim.",
            ),
            icon: Some(Icon::Pause),
            colour: Some(Colour::Amber),
        }
    };
    ScreenData {
        screen: "guided_setup",
        controls,
        states: vec![state],
    }
}
