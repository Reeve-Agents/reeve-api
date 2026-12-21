//! Describe narrow connector consent in plain business words (T-CN-920, BP-14.2.1, F-CN-01).
//!
//! Before an app is linked, the owner sees only the narrow actions that were asked for, in English
//! and Indonesian, with sending, paying, deleting and general writes marked "asks you first".
//! Broader permissions (wildcards, admin scopes, multi-scope strings, mode mismatches) and missing
//! permissions are rejected fail-closed.
//!
//! Library only: no network, no clock, no model call, no real account.

use crate::mock_build::looks_secret;
use crate::mock_registry::{is_wildcard, Mode, ToolSpec};
use reeve_receipts::{canonical_json, sha256_hex};
use reeve_workflow::copy::{contains_jargon, Locale};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeSet;
use std::fmt;

const MAX_TEXT_CHARS: usize = 160;
const MAX_CONNECTOR_CHARS: usize = 48;
const MAX_ACTION_CHARS: usize = 64;

const BROAD_AREAS: [&str; 13] = [
    "admin",
    "all",
    "any",
    "root",
    "full",
    "global",
    "manage",
    "owner",
    "superuser",
    "wildcard",
    "read_write",
    "readwrite",
    "write_all",
];

/// What kind of thing an action does. Sending, paying, deleting and writing always ask first
/// (`BP-14.2.1.2`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    Read,
    Draft,
    Send,
    Pay,
    Delete,
    Write,
}

impl ActionKind {
    /// True when the action must be marked "asks you first" before connecting.
    pub fn must_ask_first(self) -> bool {
        matches!(
            self,
            ActionKind::Send | ActionKind::Pay | ActionKind::Delete | ActionKind::Write
        )
    }

    /// The exact permission mode suffix allowed for this action kind.
    pub fn allowed_modes(self) -> &'static [&'static str] {
        match self {
            ActionKind::Read => &["read"],
            ActionKind::Draft => &["draft", "read"],
            ActionKind::Send => &["send", "write"],
            ActionKind::Pay => &["pay", "write"],
            ActionKind::Delete => &["delete", "write"],
            ActionKind::Write => &["write"],
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            ActionKind::Read => "read",
            ActionKind::Draft => "draft",
            ActionKind::Send => "send",
            ActionKind::Pay => "pay",
            ActionKind::Delete => "delete",
            ActionKind::Write => "write",
        }
    }
}

/// One permitted mock action requested for a connector.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsentAction {
    pub id: String,
    pub kind: ActionKind,
    /// Single narrow permission, shaped `area:mode` (for example `whatsapp:send` or `records:read`).
    pub permission: String,
    /// Plain English business words, with no technical terms or raw ids.
    pub plain_en: String,
    /// Plain Indonesian business words, with no technical terms or raw ids.
    pub plain_id: String,
    pub ask_first: bool,
}

/// Request to describe narrow consent for one connector.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsentRequest {
    pub connector_id: String,
    pub app_name_en: String,
    pub app_name_id: String,
    pub actions: Vec<ConsentAction>,
    pub cost_en: Option<String>,
    pub cost_id: Option<String>,
}

/// Why a consent request was rejected. Nothing is shown or granted when this happens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConsentError {
    BadConnector(String),
    MissingPermissions,
    DuplicateAction(String),
    BadActionId(String),
    UnapprovedAction(String),
    MissingPermission(String),
    BroadPermission {
        action_id: String,
        permission: String,
    },
    WrongMode {
        action_id: String,
        permission: String,
    },
    MustAskFirst(String),
    BadPlainText {
        action_id: String,
        reason: String,
    },
}

impl ConsentError {
    /// Plain owner-facing explanation in English or Indonesian.
    pub fn owner_message(&self, locale: Locale) -> &'static str {
        match (self, locale) {
            (ConsentError::MissingPermissions | ConsentError::MissingPermission(_), Locale::En) => {
                "This connection did not say clearly what it needs to do, so nothing was connected."
            }
            (ConsentError::MissingPermissions | ConsentError::MissingPermission(_), Locale::Id) => {
                "Sambungan ini tidak menjelaskan izinnya dengan lengkap, jadi belum ada yang dihubungkan."
            }
            (ConsentError::BroadPermission { .. } | ConsentError::WrongMode { .. }, Locale::En) => {
                "This connection asked for wider access than needed, so Reeve refused it."
            }
            (ConsentError::BroadPermission { .. } | ConsentError::WrongMode { .. }, Locale::Id) => {
                "Sambungan ini meminta akses lebih luas dari yang diperlukan, jadi Reeve menolaknya."
            }
            (ConsentError::MustAskFirst(_), Locale::En) => {
                "Sending, paying and deleting must always ask you first, so Reeve refused this setup."
            }
            (ConsentError::MustAskFirst(_), Locale::Id) => {
                "Mengirim, membayar, dan menghapus harus selalu bertanya kepada Anda dulu, jadi pengaturan ini ditolak."
            }
            (_, Locale::En) => {
                "This connection request could not be checked safely, so nothing was connected."
            }
            (_, Locale::Id) => {
                "Permintaan sambungan ini tidak bisa diperiksa dengan aman, jadi belum ada yang dihubungkan."
            }
        }
    }
}

impl fmt::Display for ConsentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConsentError::BadConnector(id) => write!(f, "invalid connector id: {id}"),
            ConsentError::MissingPermissions => write!(f, "no permitted actions were requested"),
            ConsentError::DuplicateAction(id) => write!(f, "duplicate action id: {id}"),
            ConsentError::BadActionId(id) => write!(f, "invalid action id: {id}"),
            ConsentError::UnapprovedAction(id) => write!(f, "action not offered: {id}"),
            ConsentError::MissingPermission(id) => write!(f, "missing permission for action: {id}"),
            ConsentError::BroadPermission {
                action_id,
                permission,
            } => write!(f, "permission too broad for {action_id}: {permission}"),
            ConsentError::WrongMode {
                action_id,
                permission,
            } => write!(f, "permission mode mismatch for {action_id}: {permission}"),
            ConsentError::MustAskFirst(id) => {
                write!(f, "action {id} must be marked ask_first")
            }
            ConsentError::BadPlainText { action_id, reason } => {
                write!(f, "unsafe or unclear wording for {action_id}: {reason}")
            }
        }
    }
}

impl std::error::Error for ConsentError {}

/// One button on the consent card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsentChoice {
    pub label: String,
    pub recommended: bool,
}

/// One permitted action formatted for the owner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DescribedAction {
    pub id: String,
    pub kind: ActionKind,
    pub permission: String,
    pub text: String,
    pub ask_first: bool,
    pub ask_first_label: Option<String>,
}

/// Owner-facing consent description in one language.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalizedConsent {
    pub locale: String,
    pub question: String,
    pub permitted_actions: Vec<DescribedAction>,
    pub ask_first_actions: Vec<DescribedAction>,
    pub summary_lines: Vec<String>,
    pub choices: Vec<ConsentChoice>,
    pub reason: String,
    pub impact: String,
    pub risk: String,
    pub cost: String,
    pub explain_first: String,
    pub default_note: String,
    pub undo_note: String,
}

/// Bilingual narrow consent description (`T-CN-920`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsentDescription {
    pub connector_id: String,
    pub consent_hash: String,
    pub english: LocalizedConsent,
    pub indonesian: LocalizedConsent,
}

impl ConsentDescription {
    pub fn for_locale(&self, locale: Locale) -> &LocalizedConsent {
        match locale {
            Locale::En => &self.english,
            Locale::Id => &self.indonesian,
        }
    }

    /// Audit helper: check both languages for plain business words, ask-first marking, P2 shape,
    /// and absence of jargon, secrets, or raw technical identifiers. Empty means valid.
    pub fn verify_plain(&self, actions: &[ConsentAction]) -> Vec<String> {
        let mut problems = Vec::new();
        for (tag, loc) in [("en", &self.english), ("id", &self.indonesian)] {
            if loc.permitted_actions.len() != actions.len() {
                problems.push(format!("{tag}: permitted action count mismatch"));
            }
            if loc.question.split_whitespace().count() >= 20 || !loc.question.ends_with('?') {
                problems.push(format!("{tag}: invalid P2 question"));
            }
            if !(2..=4).contains(&loc.choices.len())
                || loc.choices.iter().filter(|c| c.recommended).count() != 1
            {
                problems.push(format!("{tag}: invalid choices"));
            }
            let explain_label = if tag == "en" {
                "Explain first"
            } else {
                "Jelaskan dulu"
            };
            if loc
                .choices
                .iter()
                .any(|c| c.recommended && c.label == explain_label)
            {
                problems.push(format!("{tag}: explain first cannot be recommended"));
            }
            for act in &loc.permitted_actions {
                if act.ask_first && act.ask_first_label.is_none() {
                    problems.push(format!("{tag}: ask-first action {} missing label", act.id));
                }
            }
            let mut texts = vec![
                loc.question.as_str(),
                loc.reason.as_str(),
                loc.impact.as_str(),
                loc.risk.as_str(),
                loc.cost.as_str(),
                loc.explain_first.as_str(),
                loc.default_note.as_str(),
                loc.undo_note.as_str(),
            ];
            for s in &loc.summary_lines {
                texts.push(s.as_str());
            }
            for a in &loc.permitted_actions {
                texts.push(a.text.as_str());
            }
            for t in texts {
                if t.trim().is_empty() {
                    problems.push(format!("{tag}: empty text"));
                    continue;
                }
                if let Some(j) = contains_jargon(t) {
                    problems.push(format!("{tag}: jargon word '{j}' in '{t}'"));
                }
                if looks_secret(t) {
                    problems.push(format!("{tag}: secret-like text in '{t}'"));
                }
                if t.contains('\u{2014}') || t.contains('\u{2013}') {
                    problems.push(format!("{tag}: dash found in '{t}'"));
                }
                for a in actions {
                    if t.contains(&a.id) || t.contains(&a.permission) {
                        problems.push(format!("{tag}: raw id or permission leaked in '{t}'"));
                    }
                }
            }
        }
        problems
    }
}

pub(crate) fn valid_slug(s: &str, max: usize) -> bool {
    !s.is_empty()
        && s.len() <= max
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

fn valid_action_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_ACTION_CHARS
        && !is_wildcard(s)
        && s.split('.').count() <= 2
        && s.split('.')
            .all(|part| !part.is_empty() && valid_slug(part, MAX_ACTION_CHARS))
}

fn check_permission(action: &ConsentAction) -> Result<(), ConsentError> {
    let perm = action.permission.trim();
    if perm.is_empty() {
        return Err(ConsentError::MissingPermission(action.id.clone()));
    }
    if perm != action.permission || is_wildcard(perm) || perm.contains([' ', '\t', '\n', ',', ';'])
    {
        return Err(ConsentError::BroadPermission {
            action_id: action.id.clone(),
            permission: action.permission.clone(),
        });
    }
    let Some((area, mode)) = perm.split_once(':') else {
        return Err(ConsentError::BroadPermission {
            action_id: action.id.clone(),
            permission: action.permission.clone(),
        });
    };
    if mode.contains(':') || !valid_slug(area, 32) || !valid_slug(mode, 16) {
        return Err(ConsentError::BroadPermission {
            action_id: action.id.clone(),
            permission: action.permission.clone(),
        });
    }
    let area_lower = area.to_ascii_lowercase();
    if BROAD_AREAS.contains(&area_lower.as_str()) {
        return Err(ConsentError::BroadPermission {
            action_id: action.id.clone(),
            permission: action.permission.clone(),
        });
    }
    if BROAD_AREAS.contains(&mode) || mode == "read_write" || mode == "readwrite" {
        return Err(ConsentError::BroadPermission {
            action_id: action.id.clone(),
            permission: action.permission.clone(),
        });
    }
    if !action.kind.allowed_modes().contains(&mode) {
        return Err(ConsentError::WrongMode {
            action_id: action.id.clone(),
            permission: action.permission.clone(),
        });
    }
    Ok(())
}

fn check_plain_text(action_id: &str, text: &str, forbidden: &[&str]) -> Result<(), ConsentError> {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_TEXT_CHARS {
        return Err(ConsentError::BadPlainText {
            action_id: action_id.to_string(),
            reason: "empty or too long".into(),
        });
    }
    if trimmed.contains(['_', '*', ':', '\u{2014}', '\u{2013}']) {
        return Err(ConsentError::BadPlainText {
            action_id: action_id.to_string(),
            reason: "contains symbol or underscore".into(),
        });
    }
    if trimmed
        .split_whitespace()
        .any(|w| w.contains('.') && !w.ends_with('.'))
    {
        return Err(ConsentError::BadPlainText {
            action_id: action_id.to_string(),
            reason: "contains raw dotted identifier".into(),
        });
    }
    if let Some(j) = contains_jargon(trimmed) {
        return Err(ConsentError::BadPlainText {
            action_id: action_id.to_string(),
            reason: format!("contains jargon: {j}"),
        });
    }
    if looks_secret(trimmed) {
        return Err(ConsentError::BadPlainText {
            action_id: action_id.to_string(),
            reason: "looks like a secret".into(),
        });
    }
    for f in forbidden {
        if !f.is_empty() && trimmed.contains(f) {
            return Err(ConsentError::BadPlainText {
                action_id: action_id.to_string(),
                reason: "contains raw identifier".into(),
            });
        }
    }
    Ok(())
}

/// Validate one [`ConsentAction`]. Used by both consent description and fake storage restore.
pub fn validate_action(action: &ConsentAction) -> Result<(), ConsentError> {
    if !valid_action_id(&action.id) {
        return Err(ConsentError::BadActionId(action.id.clone()));
    }
    check_permission(action)?;
    if action.kind.must_ask_first() && !action.ask_first {
        return Err(ConsentError::MustAskFirst(action.id.clone()));
    }
    let mut forbidden: Vec<&str> = vec![action.permission.as_str()];
    if action.id.contains(['.', '_', '-']) {
        forbidden.push(action.id.as_str());
    }
    check_plain_text(&action.id, &action.plain_en, &forbidden)?;
    check_plain_text(&action.id, &action.plain_id, &forbidden)?;
    Ok(())
}

/// Validate a full [`ConsentRequest`] and return its canonical consent hash.
pub fn validate_request(req: &ConsentRequest) -> Result<String, ConsentError> {
    if !valid_slug(&req.connector_id, MAX_CONNECTOR_CHARS)
        || BROAD_AREAS.contains(&req.connector_id.as_str())
    {
        return Err(ConsentError::BadConnector(req.connector_id.clone()));
    }
    check_plain_text(&req.connector_id, &req.app_name_en, &[])?;
    check_plain_text(&req.connector_id, &req.app_name_id, &[])?;
    if let Some(c) = &req.cost_en {
        check_plain_text(&req.connector_id, c, &[])?;
    }
    if let Some(c) = &req.cost_id {
        check_plain_text(&req.connector_id, c, &[])?;
    }
    if req.actions.is_empty() {
        return Err(ConsentError::MissingPermissions);
    }
    let mut seen = BTreeSet::new();
    for action in &req.actions {
        if !seen.insert(action.id.clone()) {
            return Err(ConsentError::DuplicateAction(action.id.clone()));
        }
        validate_action(action)?;
    }
    Ok(consent_hash(&req.connector_id, &req.actions))
}

/// Canonical SHA-256 hash of a connector id and its permitted actions.
pub fn consent_hash(connector_id: &str, actions: &[ConsentAction]) -> String {
    let mut sorted: Vec<_> = actions
        .iter()
        .map(|a| {
            json!({
                "id": a.id,
                "kind": a.kind.code(),
                "permission": a.permission,
                "ask_first": a.ask_first,
            })
        })
        .collect();
    sorted.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    let value = json!({
        "connector_id": connector_id,
        "actions": sorted,
    });
    sha256_hex(canonical_json(&value).unwrap_or_default().as_bytes())
}

/// Build a narrow [`ConsentRequest`] from an app's offered [`ToolSpec`] list, keeping only the
/// exact actions in `permitted`. Any unoffered, wildcard, or mode-mismatched item is rejected.
/// Unpermitted actions on the app never appear in the request.
pub fn narrow_request_from_tools(
    connector_id: &str,
    app_name_en: &str,
    app_name_id: &str,
    offered: &[ToolSpec],
    permitted: &[(&str, ActionKind, &str, &str, bool)],
) -> Result<ConsentRequest, ConsentError> {
    if permitted.is_empty() {
        return Err(ConsentError::MissingPermissions);
    }
    let mut actions = Vec::with_capacity(permitted.len());
    for &(tool_id, kind, plain_en, plain_id, ask_first) in permitted {
        if !valid_action_id(tool_id) {
            return Err(ConsentError::BadActionId(tool_id.to_string()));
        }
        let Some(spec) = offered.iter().find(|t| t.id == tool_id) else {
            return Err(ConsentError::UnapprovedAction(tool_id.to_string()));
        };
        let mode_ok = match spec.mode {
            Mode::Read => kind == ActionKind::Read,
            Mode::Write => kind != ActionKind::Read,
        };
        if !mode_ok {
            return Err(ConsentError::WrongMode {
                action_id: spec.id.clone(),
                permission: spec.scope.clone(),
            });
        }
        actions.push(ConsentAction {
            id: spec.id.clone(),
            kind,
            permission: spec.scope.clone(),
            plain_en: plain_en.to_string(),
            plain_id: plain_id.to_string(),
            ask_first,
        });
    }
    let req = ConsentRequest {
        connector_id: connector_id.to_string(),
        app_name_en: app_name_en.to_string(),
        app_name_id: app_name_id.to_string(),
        actions,
        cost_en: None,
        cost_id: None,
    };
    validate_request(&req)?;
    Ok(req)
}

/// Describe only the permitted mock actions and ask-first actions in English and Indonesian
/// (`T-CN-920`). Rejects broader or missing permissions.
pub fn describe_narrow_consent(req: &ConsentRequest) -> Result<ConsentDescription, ConsentError> {
    let consent_hash = validate_request(req)?;
    let english = build_localized(req, Locale::En);
    let indonesian = build_localized(req, Locale::Id);
    Ok(ConsentDescription {
        connector_id: req.connector_id.clone(),
        consent_hash,
        english,
        indonesian,
    })
}

fn build_localized(req: &ConsentRequest, locale: Locale) -> LocalizedConsent {
    let en = locale == Locale::En;
    let app = if en {
        &req.app_name_en
    } else {
        &req.app_name_id
    };
    let mut permitted_actions = Vec::with_capacity(req.actions.len());
    let mut ask_first_actions = Vec::new();
    let mut summary_lines = Vec::with_capacity(req.actions.len());

    for a in &req.actions {
        let text = if en { &a.plain_en } else { &a.plain_id }
            .trim()
            .to_string();
        let ask_first_label = a.ask_first.then(|| {
            if en {
                "Asks you first".to_string()
            } else {
                "Tanya Anda dulu".to_string()
            }
        });
        let line = match (a.ask_first, en) {
            (false, true) => format!("May do: {text}"),
            (true, true) => format!("Asks you first: {text}"),
            (false, false) => format!("Boleh dilakukan: {text}"),
            (true, false) => format!("Tanya Anda dulu: {text}"),
        };
        summary_lines.push(line);
        let described = DescribedAction {
            id: a.id.clone(),
            kind: a.kind,
            permission: a.permission.clone(),
            text,
            ask_first: a.ask_first,
            ask_first_label,
        };
        if a.ask_first {
            ask_first_actions.push(described.clone());
        }
        permitted_actions.push(described);
    }

    let read_only_only = req.actions.iter().all(|a| !a.ask_first);
    let allow_label = match (read_only_only, en) {
        (true, true) => "Allow read only",
        (false, true) => "Allow listed actions",
        (true, false) => "Izinkan baca saja",
        (false, false) => "Izinkan tindakan ini",
    };
    let choices = vec![
        ConsentChoice {
            label: allow_label.to_string(),
            recommended: true,
        },
        ConsentChoice {
            label: if en { "Not now" } else { "Nanti saja" }.to_string(),
            recommended: false,
        },
        ConsentChoice {
            label: if en { "Explain first" } else { "Jelaskan dulu" }.to_string(),
            recommended: false,
        },
    ];
    let default_cost = if en {
        "Free in practice mode."
    } else {
        "Gratis dalam mode latihan."
    };
    let cost = match locale {
        Locale::En => req
            .cost_en
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(default_cost),
        Locale::Id => req
            .cost_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(default_cost),
    }
    .to_string();

    if en {
        LocalizedConsent {
            locale: "en".to_string(),
            question: format!("Allow Reeve to use {app}?"),
            permitted_actions,
            ask_first_actions,
            summary_lines,
            choices,
            reason: "Reeve asks only for the exact actions listed here.".to_string(),
            impact: format!("Reeve can do only what is listed for {app}, and nothing else."),
            risk: if read_only_only {
                "Low: Reeve only reads and changes nothing.".to_string()
            } else {
                "Actions marked asks you first still wait for your approval before anything leaves."
                    .to_string()
            },
            cost,
            explain_first: format!(
                "Reeve shows the exact list for {app} so nothing hidden can run. You can remove access at any time."
            ),
            default_note: "If you do not answer within 7 days, nothing is connected.".to_string(),
            undo_note: "You can disconnect this app at any time in one tap.".to_string(),
        }
    } else {
        LocalizedConsent {
            locale: "id".to_string(),
            question: format!("Izinkan Reeve memakai {app}?"),
            permitted_actions,
            ask_first_actions,
            summary_lines,
            choices,
            reason: "Reeve hanya meminta tindakan persis seperti yang tertulis di sini."
                .to_string(),
            impact: format!(
                "Reeve hanya bisa melakukan yang terdaftar untuk {app}, tidak yang lain."
            ),
            risk: if read_only_only {
                "Rendah: Reeve hanya membaca dan tidak mengubah apa pun.".to_string()
            } else {
                "Tindakan yang ditandai tanya Anda dulu tetap menunggu persetujuan Anda sebelum ada yang keluar."
                    .to_string()
            },
            cost,
            explain_first: format!(
                "Reeve menampilkan daftar persis untuk {app} agar tidak ada hal tersembunyi yang berjalan. Anda bisa memutus akses kapan saja."
            ),
            default_note: "Jika Anda tidak menjawab dalam 7 hari, tidak ada yang dihubungkan."
                .to_string(),
            undo_note: "Anda bisa memutus aplikasi ini kapan saja dengan satu ketukan."
                .to_string(),
        }
    }
}
