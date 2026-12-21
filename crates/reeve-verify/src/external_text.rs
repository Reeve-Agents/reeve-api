//! T-VF-901: pseudonymise external text before any external model call (BP-8.5, F-VF-07, SEQ-VF-07).
//!
//! Only the minimum required, pseudonymised content leaves Reeve for an external model call:
//! 1. Structured fields are filtered to an explicit `required_fields` allowlist; unrequested fields
//!    are omitted.
//! 2. Known identifying values (names, phone numbers, emails, addresses, ID numbers, account
//!    numbers) are replaced with stable, locally reversible tokens.
//! 3. Both `reeve_receipts::PiiScanner` and an extended canary/shape scan verify the outbound
//!    payload before it can leave. Any pseudonymiser error or surviving PII holds the call
//!    fail-closed (and optionally writes a `blocked` receipt with no raw PII).
//! 4. Local callers can map model replies back to real values for local handling or for a single
//!    recipient.

use crate::verdict_copy::Lang;
use reeve_receipts::{
    append_checked, sha256_hex, Body, GuardError, Ledger, OperationBody, OperationEvent, PiiKind,
    PiiScanner, Store,
};
use regex::Regex;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::ops::Range;
use std::sync::OnceLock;

/// Rail name recorded when an external model call is held for privacy or pseudonymiser failure.
pub const EGRESS_RAIL: &str = "model_egress";

/// Identifying field categories covered by external-text pseudonymisation (F-VF-07).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FieldKind {
    Name,
    Phone,
    Email,
    Address,
    IdNumber,
    AccountNumber,
}

impl FieldKind {
    fn tag_prefix(self) -> &'static str {
        match self {
            FieldKind::Name => "person",
            FieldKind::Phone => "phone",
            FieldKind::Email => "email",
            FieldKind::Address => "address",
            FieldKind::IdNumber => "id",
            FieldKind::AccountNumber => "account",
        }
    }

    fn from_pii_kind(kind: PiiKind) -> Self {
        match kind {
            PiiKind::Name => FieldKind::Name,
            PiiKind::Phone => FieldKind::Phone,
            PiiKind::Email => FieldKind::Email,
            PiiKind::NationalId => FieldKind::IdNumber,
            PiiKind::Card => FieldKind::AccountNumber,
        }
    }
}

/// One identifying field found in an outbound payload. Carries path and kind only, never value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedField {
    pub path: String,
    pub kind: FieldKind,
}

/// Errors raised by a pseudonymiser before or during redaction or local reply mapping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PseudonymiserError {
    EmptyValue(FieldKind),
    AliasCollision,
    CorruptMapping,
    Backend(String),
}

impl fmt::Display for PseudonymiserError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PseudonymiserError::EmptyValue(k) => write!(f, "empty identifying value for {k:?}"),
            PseudonymiserError::AliasCollision => write!(f, "pseudonym alias collision"),
            PseudonymiserError::CorruptMapping => write!(f, "corrupt local pseudonym map"),
            PseudonymiserError::Backend(msg) => write!(f, "pseudonymiser error: {msg}"),
        }
    }
}

impl std::error::Error for PseudonymiserError {}

/// Port for local pseudonymisation so tests can inject pseudonymiser failures (fail closed).
pub trait TextPseudonymiser {
    fn pseudonymise(&self, text: &str) -> Result<String, PseudonymiserError>;
    fn known_names(&self) -> Vec<String>;
    fn registered_entries(&self) -> Vec<(FieldKind, String)>;
    fn validate(&self) -> Result<(), PseudonymiserError> {
        Ok(())
    }
}

#[derive(Debug, Clone)]
struct MapEntry {
    kind: FieldKind,
    real: String,
    key: String,
    alias: String,
}

/// Bidirectional local pseudonymiser covering names, phones, emails, addresses, IDs and accounts.
#[derive(Debug, Clone, Default)]
pub struct ExternalPseudonymiser {
    entries: Vec<MapEntry>,
}

impl ExternalPseudonymiser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers an identifying value and returns its deterministic local alias token.
    pub fn register(&mut self, kind: FieldKind, real: &str) -> Result<String, PseudonymiserError> {
        let trimmed = real.trim();
        if trimmed.is_empty() {
            return Err(PseudonymiserError::EmptyValue(kind));
        }
        if is_alias_token(trimmed) {
            return Err(PseudonymiserError::AliasCollision);
        }
        let key = canonical_key(kind, trimmed);
        if key.is_empty() {
            return Err(PseudonymiserError::EmptyValue(kind));
        }
        if let Some(existing) = self.entries.iter().find(|e| e.kind == kind && e.key == key) {
            return Ok(existing.alias.clone());
        }
        let count = self.entries.iter().filter(|e| e.kind == kind).count();
        let alias = format!("[{} {}]", kind.tag_prefix(), letters(count));
        if self.entries.iter().any(|e| e.alias == alias) {
            return Err(PseudonymiserError::AliasCollision);
        }
        self.entries.push(MapEntry {
            kind,
            real: trimmed.to_string(),
            key,
            alias: alias.clone(),
        });
        Ok(alias)
    }

    /// Maps every pseudonym token in `reply` back to its real local value.
    pub fn map_reply_local(&self, reply: &str) -> Result<String, PseudonymiserError> {
        self.validate()?;
        Ok(self.replace_aliases(reply, |_| true))
    }

    /// Restores only the named recipient's real name in `reply`; all other aliases stay hidden.
    pub fn restore_for_recipient(
        &self,
        reply: &str,
        recipient_name: &str,
    ) -> Result<String, PseudonymiserError> {
        self.validate()?;
        let target = canonical_key(FieldKind::Name, recipient_name.trim());
        Ok(self.replace_aliases(reply, |e| e.kind == FieldKind::Name && e.key == target))
    }

    fn replace_aliases(&self, text: &str, allow: impl Fn(&MapEntry) -> bool) -> String {
        let mut out = String::with_capacity(text.len());
        let mut at = 0;
        while let Some(rel_start) = text[at..].find('[') {
            let start = at + rel_start;
            let Some(rel_end) = text[start..].find(']') else {
                break;
            };
            let end = start + rel_end + 1;
            let token = &text[start..end];
            if let Some(entry) = self.entries.iter().find(|e| e.alias == token && allow(e)) {
                out.push_str(&text[at..start]);
                out.push_str(&entry.real);
                at = end;
            } else {
                out.push_str(&text[at..start + 1]);
                at = start + 1;
            }
        }
        out.push_str(&text[at..]);
        out
    }

    fn spans(&self, text: &str) -> Vec<(Range<usize>, usize)> {
        let mut all = Vec::new();
        for (idx, entry) in self.entries.iter().enumerate() {
            let ranges = match entry.kind {
                FieldKind::Name => find_words(text, &entry.real),
                FieldKind::Email => find_emails(text, &entry.key),
                FieldKind::Phone => find_phones(text, &entry.key),
                FieldKind::Address => find_addresses(text, &entry.key),
                FieldKind::IdNumber | FieldKind::AccountNumber => {
                    find_codes(text, &entry.key, &entry.real)
                }
            };
            all.extend(ranges.into_iter().map(|r| (r, idx)));
        }
        // Longest match first so full names/addresses win over substrings, then drop overlaps.
        all.sort_by_key(|(r, _)| (std::cmp::Reverse(r.len()), r.start));
        let mut kept: Vec<(Range<usize>, usize)> = Vec::new();
        for item in all {
            if kept
                .iter()
                .all(|k| item.0.end <= k.0.start || item.0.start >= k.0.end)
            {
                kept.push(item);
            }
        }
        kept.sort_by_key(|(r, _)| r.start);
        kept
    }
}

impl TextPseudonymiser for ExternalPseudonymiser {
    fn validate(&self) -> Result<(), PseudonymiserError> {
        let mut seen = BTreeSet::new();
        for entry in &self.entries {
            if entry.real.trim().is_empty() || entry.key.is_empty() || entry.alias.is_empty() {
                return Err(PseudonymiserError::CorruptMapping);
            }
            if !seen.insert(&entry.alias) {
                return Err(PseudonymiserError::AliasCollision);
            }
        }
        Ok(())
    }

    fn pseudonymise(&self, text: &str) -> Result<String, PseudonymiserError> {
        self.validate()?;
        let mut out = String::with_capacity(text.len());
        let mut at = 0;
        for (range, idx) in self.spans(text) {
            out.push_str(&text[at..range.start]);
            out.push_str(&self.entries[idx].alias);
            at = range.end;
        }
        out.push_str(&text[at..]);
        Ok(out)
    }

    fn known_names(&self) -> Vec<String> {
        self.entries
            .iter()
            .filter(|e| e.kind == FieldKind::Name)
            .map(|e| e.real.clone())
            .collect()
    }

    fn registered_entries(&self) -> Vec<(FieldKind, String)> {
        self.entries
            .iter()
            .map(|e| (e.kind, e.real.clone()))
            .collect()
    }
}

/// Internal input to an external model call before minimisation and pseudonymisation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalRequest {
    pub task: String,
    pub fields: BTreeMap<String, String>,
    pub required_fields: BTreeSet<String>,
    pub context_text: Option<String>,
}

/// Verified, minimised, pseudonymised payload ready for an external model call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboundPayload {
    pub task: String,
    pub fields: BTreeMap<String, String>,
    pub context_text: Option<String>,
    pub omitted_fields: Vec<String>,
}

impl OutboundPayload {
    /// Exact JSON payload sent to the external model (contains only minimised, pseudonymised data).
    pub fn to_model_json(&self) -> Value {
        json!({
            "task": self.task,
            "fields": self.fields,
            "context_text": self.context_text,
        })
    }
}

/// Why an external model call was held fail-closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HoldReason {
    InvalidRequest,
    PseudonymiserFailed(PseudonymiserError),
    SurvivingPii(Vec<DetectedField>),
    ReceiptFailed(String),
}

impl HoldReason {
    /// Short code safe to store in a ledger receipt (never contains raw input text).
    pub fn receipt_code(&self) -> &'static str {
        match self {
            HoldReason::InvalidRequest => "invalid_external_request",
            HoldReason::PseudonymiserFailed(_) => "pseudonymiser_error",
            HoldReason::SurvivingPii(_) => "egress_pii_held",
            HoldReason::ReceiptFailed(_) => "egress_receipt_failed",
        }
    }

    /// Plain business-first owner message without technical jargon or raw personal data.
    pub fn owner_message(&self, lang: Lang) -> &'static str {
        match (self, lang) {
            (HoldReason::InvalidRequest, Lang::English) => {
                "Reeve held this request back because the task details were incomplete."
            }
            (HoldReason::InvalidRequest, Lang::Indonesian) => {
                "Reeve menahan permintaan ini karena detail tugas belum lengkap."
            }
            (HoldReason::PseudonymiserFailed(_) | HoldReason::SurvivingPii(_), Lang::English) => {
                "Reeve held this request back because personal details could not be safely hidden."
            }
            (
                HoldReason::PseudonymiserFailed(_) | HoldReason::SurvivingPii(_),
                Lang::Indonesian,
            ) => "Reeve menahan permintaan ini karena detail pribadi belum bisa disembunyikan dengan aman.",
            (HoldReason::ReceiptFailed(_), Lang::English) => {
                "Reeve held this request back because the safety record could not be saved."
            }
            (HoldReason::ReceiptFailed(_), Lang::Indonesian) => {
                "Reeve menahan permintaan ini karena catatan keamanan tidak bisa disimpan."
            }
        }
    }
}

impl fmt::Display for HoldReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HoldReason::InvalidRequest => write!(f, "external model request has an empty task"),
            HoldReason::PseudonymiserFailed(e) => write!(f, "call held: {e}"),
            HoldReason::SurvivingPii(hits) => {
                write!(f, "call held: identifying fields in outbound payload:")?;
                for h in hits {
                    write!(f, " {} ({:?})", h.path, h.kind)?;
                }
                Ok(())
            }
            HoldReason::ReceiptFailed(msg) => write!(f, "call held: receipt failed: {msg}"),
        }
    }
}

impl std::error::Error for HoldReason {}

/// Minimise, pseudonymise, and verify an outbound external model payload (fail closed).
pub fn prepare_external_payload<P: TextPseudonymiser>(
    pseudonymiser: &P,
    request: &ExternalRequest,
) -> Result<OutboundPayload, HoldReason> {
    if request.task.trim().is_empty() {
        return Err(HoldReason::InvalidRequest);
    }
    pseudonymiser
        .validate()
        .map_err(HoldReason::PseudonymiserFailed)?;

    let task = pseudonymiser
        .pseudonymise(&request.task)
        .map_err(HoldReason::PseudonymiserFailed)?;

    let mut fields = BTreeMap::new();
    let mut omitted_fields = Vec::new();
    for (k, v) in &request.fields {
        if request.required_fields.contains(k) {
            let safe_val = pseudonymiser
                .pseudonymise(v)
                .map_err(HoldReason::PseudonymiserFailed)?;
            fields.insert(k.clone(), safe_val);
        } else {
            omitted_fields.push(k.clone());
        }
    }

    let context_text = match &request.context_text {
        Some(text) => Some(
            pseudonymiser
                .pseudonymise(text)
                .map_err(HoldReason::PseudonymiserFailed)?,
        ),
        None => None,
    };

    let payload = OutboundPayload {
        task,
        fields,
        context_text,
        omitted_fields,
    };

    verify_outbound_payload(pseudonymiser, &payload)?;
    Ok(payload)
}

/// Prepare an external model payload and write a `blocked` ledger receipt when held.
pub fn prepare_external_payload_recorded<P: TextPseudonymiser, S: Store>(
    pseudonymiser: &P,
    request: &ExternalRequest,
    ledger: &mut Ledger<S>,
    receipt_scanner: &PiiScanner,
    at: &str,
    run_id: &str,
) -> Result<OutboundPayload, HoldReason> {
    match prepare_external_payload(pseudonymiser, request) {
        Ok(payload) => Ok(payload),
        Err(hold) => {
            let body = Body::Operation(OperationBody {
                at: at.to_string(),
                operation_id: run_id.to_string(),
                rail: EGRESS_RAIL.to_string(),
                event: OperationEvent::Blocked,
                tenant: None,
                amount: None,
                r#ref: Some(hold.receipt_code().to_string()),
                channel: None,
                receipt_hash: sha256_hex(request.task.as_bytes()),
                recipe_version_hash: None,
            });
            match append_checked(ledger, receipt_scanner, &body) {
                Ok(_) => {}
                Err(GuardError::Ledger(e)) => {
                    return Err(HoldReason::ReceiptFailed(e.to_string()));
                }
                Err(GuardError::RawPii(_)) => {
                    return Err(HoldReason::ReceiptFailed(
                        "receipt held by privacy gate".into(),
                    ));
                }
            }
            Err(hold)
        }
    }
}

/// Verify an already-constructed outbound payload using `PiiScanner` + registered canaries + shapes.
pub fn verify_outbound_payload<P: TextPseudonymiser>(
    pseudonymiser: &P,
    payload: &OutboundPayload,
) -> Result<(), HoldReason> {
    let model_json = payload.to_model_json();
    let scanner = PiiScanner::new(pseudonymiser.known_names());
    let mut findings: Vec<DetectedField> = scanner
        .scan(&model_json)
        .into_iter()
        .map(|f| DetectedField {
            path: f.path,
            kind: FieldKind::from_pii_kind(f.kind),
        })
        .collect();

    let registered = pseudonymiser.registered_entries();
    scan_json_extras(&model_json, "$", &scanner, &registered, &mut findings);

    if findings.is_empty() {
        Ok(())
    } else {
        Err(HoldReason::SurvivingPii(findings))
    }
}

fn scan_json_extras(
    value: &Value,
    path: &str,
    scanner: &PiiScanner,
    registered: &[(FieldKind, String)],
    out: &mut Vec<DetectedField>,
) {
    match value {
        Value::String(s) => {
            for (kind, real) in registered {
                let survived = match kind {
                    FieldKind::Name => !find_words(s, real).is_empty(),
                    FieldKind::Email => !find_emails(s, &real.to_ascii_lowercase()).is_empty(),
                    FieldKind::Phone => !find_phones(s, &canonical_phone(real)).is_empty(),
                    FieldKind::Address => !find_addresses(s, &canonical_words(real)).is_empty(),
                    FieldKind::IdNumber | FieldKind::AccountNumber => {
                        !find_codes(s, &canonical_code(real), real).is_empty()
                    }
                };
                if survived {
                    push_unique(out, path, *kind);
                }
            }
            let stripped = strip_alias_tokens(s);
            if has_address_shape(&stripped) {
                push_unique(out, path, FieldKind::Address);
            }
            if has_id_shape(&stripped) {
                push_unique(out, path, FieldKind::IdNumber);
            }
            if has_account_shape(&stripped) {
                push_unique(out, path, FieldKind::AccountNumber);
            }
        }
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                scan_json_extras(item, &format!("{path}[{i}]"), scanner, registered, out);
            }
        }
        Value::Object(map) => {
            for (k, v) in map {
                let key_path = format!("{path}.<key:{k}>");
                for kind in scanner.scan_str(k) {
                    push_unique(out, &key_path, FieldKind::from_pii_kind(kind));
                }
                scan_json_extras(
                    &Value::String(k.clone()),
                    &key_path,
                    scanner,
                    registered,
                    out,
                );
                let field_path = format!("{path}.{k}");
                if let (Some(kind), Value::String(raw)) = (sensitive_field_kind(k), v) {
                    let trimmed = raw.trim();
                    if !trimmed.is_empty() && !is_alias_token(trimmed) {
                        push_unique(out, &field_path, kind);
                    }
                }
                scan_json_extras(v, &field_path, scanner, registered, out);
            }
        }
        _ => {}
    }
}

fn push_unique(out: &mut Vec<DetectedField>, path: &str, kind: FieldKind) {
    if !out.iter().any(|d| d.path == path && d.kind == kind) {
        out.push(DetectedField {
            path: path.to_string(),
            kind,
        });
    }
}

struct ShapePatterns {
    address_id: Regex,
    address_en: Regex,
    address_block: Regex,
    id_dashed_16: Regex,
    npwp: Regex,
    id_labeled: Regex,
    account_labeled: Regex,
    account_grouped: Regex,
    account_digits: Regex,
    iso_date: Regex,
}

fn shapes() -> &'static ShapePatterns {
    static P: OnceLock<ShapePatterns> = OnceLock::new();
    P.get_or_init(|| {
        let re = |p: &str| Regex::new(p).expect("valid egress shape regex");
        ShapePatterns {
            address_id: re(r"(?i)\b(?:jl|jalan|gg|gang)\b\.?\s+[a-z0-9][a-z0-9\s.,/-]{2,60}"),
            address_en: re(
                r"(?i)\b\d{1,5}\s+[a-z][a-z\s]{1,30}\b(?:street|st|road|rd|avenue|ave|lane|ln|boulevard|blvd)\b\.?",
            ),
            address_block: re(r"(?i)\brt\s*\d{1,3}\s*/\s*rw\s*\d{1,3}\b"),
            id_dashed_16: re(r"\b\d{4}[-\s]\d{4}[-\s]\d{4}[-\s]\d{4}\b"),
            npwp: re(r"\b\d{2}\.\d{3}\.\d{3}\.\d-\d{3}\.\d{3}\b"),
            id_labeled: re(
                r"(?i)\b(?:nik|ktp|npwp|sim|passport|no\.?\s*ktp|id\s*no\.?)\s*[:#-]?\s*[a-z0-9-]{6,22}\b",
            ),
            account_labeled: re(
                r"(?i)\b(?:account|acct|rekening|no\.?\s*rek(?:ening)?|rek|virtual\s*account|va|iban)\s*(?:no\.?|number|#|:)?\s*[a-z]{0,4}[-\s]?\d[\d\s-]{5,22}\d\b",
            ),
            account_grouped: re(r"\b\d{2,5}-\d{3,6}-\d{2,6}(?:-\d{1,4})?\b"),
            account_digits: re(r"(?i)(?:rp\.?\s*)?\b\d{10,19}\b"),
            iso_date: re(r"^\d{4}-\d{2}-\d{2}$"),
        }
    })
}

fn has_address_shape(s: &str) -> bool {
    let p = shapes();
    p.address_id.is_match(s) || p.address_en.is_match(s) || p.address_block.is_match(s)
}

fn has_id_shape(s: &str) -> bool {
    let p = shapes();
    p.id_dashed_16.is_match(s) || p.npwp.is_match(s) || p.id_labeled.is_match(s)
}

fn has_account_shape(s: &str) -> bool {
    let p = shapes();
    if p.account_labeled.is_match(s) {
        return true;
    }
    for m in p.account_grouped.find_iter(s) {
        if !p.iso_date.is_match(m.as_str()) {
            return true;
        }
    }
    for m in p.account_digits.find_iter(s) {
        if !m.as_str().to_ascii_lowercase().starts_with("rp") {
            return true;
        }
    }
    false
}

fn strip_alias_tokens(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut at = 0;
    while let Some(rel_start) = s[at..].find('[') {
        let start = at + rel_start;
        let Some(rel_end) = s[start..].find(']') else {
            break;
        };
        let end = start + rel_end + 1;
        if is_alias_token(&s[start..end]) {
            out.push_str(&s[at..start]);
            out.push_str("ALIAS");
            at = end;
        } else {
            out.push_str(&s[at..start + 1]);
            at = start + 1;
        }
    }
    out.push_str(&s[at..]);
    out
}

fn sensitive_field_kind(key: &str) -> Option<FieldKind> {
    let norm = key.trim().to_ascii_lowercase();
    match norm.as_str() {
        "name" | "full_name" | "customer_name" | "tenant_name" | "real_name" => {
            Some(FieldKind::Name)
        }
        "phone" | "phone_number" | "mobile" | "whatsapp" => Some(FieldKind::Phone),
        "email" | "email_address" => Some(FieldKind::Email),
        "address" | "home_address" | "street_address" => Some(FieldKind::Address),
        "id_number" | "national_id" | "nik" | "ktp" | "npwp" | "passport" => {
            Some(FieldKind::IdNumber)
        }
        "account_number" | "bank_account" | "card_number" | "iban" => {
            Some(FieldKind::AccountNumber)
        }
        _ => None,
    }
}

fn is_alias_token(s: &str) -> bool {
    let Some(inner) = s.strip_prefix('[').and_then(|v| v.strip_suffix(']')) else {
        return false;
    };
    let Some((prefix, code)) = inner.split_once(' ') else {
        return false;
    };
    matches!(
        prefix,
        "person" | "phone" | "email" | "address" | "id" | "account"
    ) && !code.is_empty()
        && code.bytes().all(|b| b.is_ascii_uppercase())
}

fn letters(mut n: usize) -> String {
    let mut s = Vec::new();
    loop {
        s.push((b'A' + (n % 26) as u8) as char);
        if n < 26 {
            break;
        }
        n = n / 26 - 1;
    }
    s.iter().rev().collect()
}

fn canonical_key(kind: FieldKind, value: &str) -> String {
    match kind {
        FieldKind::Name | FieldKind::Email => value.trim().to_ascii_lowercase(),
        FieldKind::Phone => canonical_phone(value),
        FieldKind::Address => canonical_words(value),
        FieldKind::IdNumber | FieldKind::AccountNumber => canonical_code(value),
    }
}

fn canonical_phone(s: &str) -> String {
    let d: String = s.chars().filter(char::is_ascii_digit).collect();
    match d.strip_prefix("62") {
        Some(rest) if rest.starts_with('8') => format!("0{rest}"),
        _ => d,
    }
}

fn canonical_words(s: &str) -> String {
    let mut words = Vec::new();
    let mut cur = String::new();
    for c in s.chars() {
        if c.is_alphanumeric() {
            cur.push(c.to_ascii_lowercase());
        } else if !cur.is_empty() {
            words.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        words.push(cur);
    }
    words.join(" ")
}

fn canonical_code(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn is_word(c: Option<char>) -> bool {
    c.is_some_and(char::is_alphanumeric)
}

fn find_words(text: &str, needle: &str) -> Vec<Range<usize>> {
    let (hay, needle) = (text.to_ascii_lowercase(), needle.to_ascii_lowercase());
    let mut out = Vec::new();
    let mut from = 0;
    while !needle.is_empty() {
        let Some(i) = hay[from..].find(&needle).map(|i| i + from) else {
            break;
        };
        let end = i + needle.len();
        if !is_word(text[..i].chars().next_back()) && !is_word(text[end..].chars().next()) {
            out.push(i..end);
        }
        from = i + text[i..].chars().next().map_or(1, char::len_utf8);
    }
    out
}

fn find_emails(text: &str, key: &str) -> Vec<Range<usize>> {
    let hay = text.to_ascii_lowercase();
    let is_local = |c: char| c.is_alphanumeric() || "._%+-".contains(c);
    let is_domain = |c: char| c.is_alphanumeric() || ".-".contains(c);
    let mut out = Vec::new();
    let mut from = 0;
    while !key.is_empty() {
        let Some(i) = hay[from..].find(key).map(|i| i + from) else {
            break;
        };
        let end = i + key.len();
        let before_ok = text[..i].chars().next_back().is_none_or(|c| !is_local(c));
        let after_ok = text[end..].chars().next().is_none_or(|c| !is_domain(c));
        if before_ok && after_ok {
            out.push(i..end);
        }
        from = i + text[i..].chars().next().map_or(1, char::len_utf8);
    }
    out
}

fn find_phones(text: &str, key: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    let mut last_digit = 0;
    let mut flush = |start: &mut Option<usize>, last: usize| {
        if let Some(s) = start.take() {
            let run = &text[s..last];
            if run.chars().filter(char::is_ascii_digit).count() >= 8 && canonical_phone(run) == key
            {
                out.push(s..last);
            }
        }
    };
    for (i, c) in text.char_indices() {
        if c.is_ascii_digit() {
            start.get_or_insert(if i > 0 && text[..i].ends_with('+') {
                i - 1
            } else {
                i
            });
            last_digit = i + 1;
        } else if start.is_some() && !matches!(c, ' ' | '-' | '.' | '(' | ')') {
            flush(&mut start, last_digit);
        }
    }
    flush(&mut start, last_digit);
    out
}

fn alnum_tokens(text: &str, ascii_only: bool) -> Vec<(usize, usize, String)> {
    let mut tokens = Vec::new();
    let mut cur_start: Option<usize> = None;
    let mut cur = String::new();
    for (i, c) in text.char_indices() {
        let keep = if ascii_only {
            c.is_ascii_alphanumeric()
        } else {
            c.is_alphanumeric()
        };
        if keep {
            cur_start.get_or_insert(i);
            cur.push(c.to_ascii_lowercase());
        } else if let Some(s) = cur_start.take() {
            tokens.push((s, i, std::mem::take(&mut cur)));
        }
    }
    if let Some(s) = cur_start {
        tokens.push((s, text.len(), cur));
    }
    tokens
}

fn find_addresses(text: &str, canonical_key: &str) -> Vec<Range<usize>> {
    let target: Vec<&str> = canonical_key.split(' ').filter(|w| !w.is_empty()).collect();
    if target.is_empty() {
        return Vec::new();
    }
    let tokens = alnum_tokens(text, false);
    if tokens.len() < target.len() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for w in tokens.windows(target.len()) {
        let words_match = w.iter().zip(&target).all(|((_, _, t), want)| t == *want);
        let gaps_ok = w.windows(2).all(|pair| {
            text[pair[0].1..pair[1].0]
                .chars()
                .all(|c| !c.is_alphanumeric())
        });
        if words_match && gaps_ok {
            out.push(w[0].0..w[target.len() - 1].1);
        }
    }
    out
}

fn find_codes(text: &str, key: &str, raw: &str) -> Vec<Range<usize>> {
    let mut out = find_words(text, raw);
    if key.is_empty() {
        return out;
    }
    let tokens = alnum_tokens(text, true);
    for s in 0..tokens.len() {
        let mut concat = String::new();
        for e in s..tokens.len() {
            if e > s {
                let gap = &text[tokens[e - 1].1..tokens[e].0];
                if gap.is_empty()
                    || gap.contains("  ")
                    || !gap.chars().all(|c| matches!(c, ' ' | '-' | '.' | '/'))
                {
                    break;
                }
            }
            concat.push_str(&tokens[e].2);
            if concat.len() == key.len() {
                if concat == key {
                    let start = tokens[s].0;
                    let end = tokens[e].1;
                    let prev_joined = s > 0 && {
                        let gap = &text[tokens[s - 1].1..start];
                        !gap.is_empty() && gap.chars().all(|c| matches!(c, '-' | '.' | '/'))
                    };
                    let next_joined = e + 1 < tokens.len() && {
                        let gap = &text[end..tokens[e + 1].0];
                        !gap.is_empty() && gap.chars().all(|c| matches!(c, '-' | '.' | '/'))
                    };
                    let range = start..end;
                    if !prev_joined && !next_joined && !out.contains(&range) {
                        out.push(range);
                    }
                }
                break;
            }
            if concat.len() > key.len() {
                break;
            }
        }
    }
    out
}
