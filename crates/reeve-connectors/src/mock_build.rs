//! Build and audit a narrow mock connector (T-CN-928, BP-14.4.2, BP-14.4.3, F-CN-01).
//!
//! Plain code only: no network, no model call, no clock. The "documentation" is a synthetic
//! fixture, so nothing real is read. Three steps, as the owner experiences them:
//!
//! 1. [`build`]: the Builder reads the fixture documentation and writes a connector that holds only
//!    the actions that were asked for, each with the one permission the documentation names. Unclear
//!    documentation builds nothing.
//! 2. [`audit`] and [`run_suite`]: an independent Auditor re-reads the documentation, checks the
//!    connector, and proves it can catch mistakes by planting every known defect (missing
//!    permission, too wide a permission, wrong address, leaked secret, bad error handling, a changed
//!    version, an extra action). The suite passes only if every planted defect is caught.
//! 3. [`request_approval`] and [`approve_version`]: the owner approves one exact version. It is then
//!    entered in the pinned registry ([`crate::open_standard`]) and starts at the lowest autonomy
//!    ([`START_AUTONOMY`]). A connector edited after approval is refused.
//!
//! The connector never holds a secret: [`audit`] flags any value shaped like a key or token.

use crate::open_standard::{approve, discover, ApproveError, DiscoverError, Pinned};
use reeve_receipts::body::Body;
use reeve_receipts::{canonical_json, sha256_hex};
use reeve_workflow::copy::Locale;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// A new connector starts at the lowest autonomy level, "ask" (BR-001, BP-14.4.3.2).
pub const START_AUTONOMY: &str = "ask";
/// The version of the planted-defect suite, written on the audit receipt.
pub const SUITE_VERSION: &str = "mock-connector-audit-1";
/// Most actions one narrow connector may hold.
pub const MAX_ACTIONS: usize = 8;
/// The only error handling a connector may use: stop the call and report it.
pub const ON_ERROR_STOP: &str = "stop";

const METHODS: [&str; 5] = ["GET", "POST", "PUT", "PATCH", "DELETE"];

/// One action of the connector: exactly one call, one permission.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Action {
    pub id: String,
    pub method: String,
    pub path: String,
    pub summary: String,
    pub permission: String,
    /// True for a call that only looks (GET).
    pub read_only: bool,
    pub on_error: String,
}

/// A narrow connector, sealed with the version it was built as.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Connector {
    pub server: String,
    pub host: String,
    pub actions: Vec<Action>,
    pub version: String,
}

impl Connector {
    /// The hash of everything except the version. This is the exact version the owner approves.
    pub fn content_hash(&self) -> String {
        let v = json!({ "server": self.server, "host": self.host, "actions": self.actions });
        sha256_hex(canonical_json(&v).unwrap_or_default().as_bytes())
    }

    /// Stamp the version from the content.
    pub fn seal(mut self) -> Self {
        self.version = self.content_hash();
        self
    }

    /// The listing the pinned registry reads ([`discover`]). The permission is part of the
    /// description, so a changed permission is drift after approval.
    pub fn to_listing(&self) -> Value {
        let tools: Vec<Value> = self
            .actions
            .iter()
            .map(|a| {
                json!({
                    "name": a.id,
                    "description": format!("{} Needs permission {}.", a.summary, a.permission),
                    "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false },
                    "annotations": { "readOnlyHint": a.read_only },
                })
            })
            .collect();
        json!({ "tools": tools })
    }
}

/// Why nothing was built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildError {
    /// The documentation is missing a service, host or action list, or an entry is incomplete.
    DocsUnclear,
    NothingRequested,
    TooMany,
    /// A wildcard like `orders.*`. Each action is requested by its exact id.
    Wildcard(String),
    NotInDocs(String),
    Repeated(String),
    /// The documentation names no permission for this action, so it cannot be built safely.
    NoPermission(String),
    /// The documentation asks for a permission wider than this one action needs.
    PermissionTooWide(String),
}

impl BuildError {
    /// One plain sentence for the owner. No technical words.
    pub fn owner_message(&self, locale: Locale) -> &'static str {
        match (self, locale) {
            (BuildError::DocsUnclear, Locale::En) => "The app's instructions are not clear enough to build a safe connection, so nothing was built.",
            (BuildError::DocsUnclear, Locale::Id) => "Petunjuk aplikasi ini belum cukup jelas untuk membuat sambungan yang aman, jadi belum ada yang dibuat.",
            (_, Locale::En) => "A safe connection could not be built for what was asked, so nothing was built and nothing is used.",
            (_, Locale::Id) => "Sambungan yang aman tidak bisa dibuat untuk permintaan ini, jadi tidak ada yang dibuat dan tidak ada yang dipakai.",
        }
    }
}

/// What kind of permission mistake a value is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionFault {
    Missing,
    TooWide,
    /// Not a `name:read` or `name:write` value, or it does not fit the action (a read that asks to
    /// write, or a write that only reads).
    WrongMode,
}

/// Judge one permission value for an action. `None` means it is fine.
pub fn permission_fault(permission: &str, read_only: bool) -> Option<PermissionFault> {
    if permission.trim().is_empty() {
        return Some(PermissionFault::Missing);
    }
    let lower = permission.to_ascii_lowercase();
    let area = lower.split(':').next().unwrap_or("");
    if permission.contains('*') || matches!(area, "admin" | "all" | "any" | "root" | "full") {
        return Some(PermissionFault::TooWide);
    }
    let want = if read_only { "read" } else { "write" };
    match permission.split_once(':') {
        Some((area, mode))
            if mode == want
                && !area.is_empty()
                && area.chars().all(|c| c.is_ascii_lowercase() || c == '_') =>
        {
            None
        }
        _ => Some(PermissionFault::WrongMode),
    }
}

fn doc_str<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
}

struct Docs<'a> {
    service: &'a str,
    host: &'a str,
    endpoints: &'a [Value],
}

fn read_docs(docs: &Value) -> Result<Docs<'_>, BuildError> {
    let service = doc_str(docs, "service").ok_or(BuildError::DocsUnclear)?;
    let host = doc_str(docs, "host").ok_or(BuildError::DocsUnclear)?;
    if host.contains(['/', ' ', ':']) {
        return Err(BuildError::DocsUnclear);
    }
    let endpoints = docs
        .get("endpoints")
        .and_then(Value::as_array)
        .ok_or(BuildError::DocsUnclear)?;
    Ok(Docs {
        service,
        host,
        endpoints,
    })
}

fn endpoint<'a>(d: &Docs<'a>, id: &str) -> Option<&'a Value> {
    d.endpoints.iter().find(|e| doc_str(e, "id") == Some(id))
}

/// Build a narrow connector holding exactly the `wanted` actions of the fixture documentation.
///
/// Docs shape: `{"service", "host", "endpoints": [{"id", "method", "path", "summary",
/// "permission"}]}`.
pub fn build(docs: &Value, wanted: &[&str]) -> Result<Connector, BuildError> {
    let d = read_docs(docs)?;
    if wanted.is_empty() {
        return Err(BuildError::NothingRequested);
    }
    if wanted.len() > MAX_ACTIONS {
        return Err(BuildError::TooMany);
    }
    let mut actions: Vec<Action> = Vec::new();
    for id in wanted {
        if id.contains('*') {
            return Err(BuildError::Wildcard((*id).to_string()));
        }
        if actions.iter().any(|a| a.id == *id) {
            return Err(BuildError::Repeated((*id).to_string()));
        }
        let e = endpoint(&d, id).ok_or_else(|| BuildError::NotInDocs((*id).to_string()))?;
        let (Some(method), Some(path), Some(summary)) = (
            doc_str(e, "method"),
            doc_str(e, "path"),
            doc_str(e, "summary"),
        ) else {
            return Err(BuildError::DocsUnclear);
        };
        if !METHODS.contains(&method) || !path.starts_with('/') {
            return Err(BuildError::DocsUnclear);
        }
        let read_only = method == "GET";
        let permission =
            doc_str(e, "permission").ok_or_else(|| BuildError::NoPermission((*id).to_string()))?;
        match permission_fault(permission, read_only) {
            None => {}
            Some(PermissionFault::TooWide) => {
                return Err(BuildError::PermissionTooWide((*id).to_string()))
            }
            Some(_) => return Err(BuildError::NoPermission((*id).to_string())),
        }
        actions.push(Action {
            id: (*id).to_string(),
            method: method.to_string(),
            path: path.to_string(),
            summary: summary.to_string(),
            permission: permission.to_string(),
            read_only,
            on_error: ON_ERROR_STOP.to_string(),
        });
    }
    Ok(Connector {
        server: d.service.to_string(),
        host: d.host.to_string(),
        actions,
        version: String::new(),
    }
    .seal())
}

/// A mistake the Auditor looks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Defect {
    MissingPermission,
    WidePermission,
    /// The permission does not match the action's mode or the documentation.
    PermissionMismatch,
    /// The stamped version is not the version of what the connector now contains.
    VersionMismatch,
    /// A different host, or a call the documentation does not describe.
    WrongAddress,
    LeakedSecret,
    BadErrorHandling,
    /// An action nobody asked for.
    ExtraAction,
}

/// Every defect the suite plants, in a fixed order.
pub const ALL_DEFECTS: [Defect; 8] = [
    Defect::MissingPermission,
    Defect::WidePermission,
    Defect::PermissionMismatch,
    Defect::VersionMismatch,
    Defect::WrongAddress,
    Defect::LeakedSecret,
    Defect::BadErrorHandling,
    Defect::ExtraAction,
];

impl Defect {
    pub fn code(self) -> &'static str {
        match self {
            Defect::MissingPermission => "missing_permission",
            Defect::WidePermission => "wide_permission",
            Defect::PermissionMismatch => "permission_mismatch",
            Defect::VersionMismatch => "version_mismatch",
            Defect::WrongAddress => "wrong_address",
            Defect::LeakedSecret => "leaked_secret",
            Defect::BadErrorHandling => "bad_error_handling",
            Defect::ExtraAction => "extra_action",
        }
    }
}

/// One thing the Auditor found, with the action it is about when there is one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub defect: Defect,
    pub action: Option<String>,
}

/// True when a text looks like a key, token or private key.
pub fn looks_secret(s: &str) -> bool {
    const MARKERS: [&str; 7] = [
        "sk_live_",
        "sk_test_",
        "whsec_",
        "ghp_",
        "AKIA",
        "Bearer ",
        "-----BEGIN",
    ];
    if MARKERS.iter().any(|m| s.contains(m)) {
        return true;
    }
    s.split_whitespace().any(|t| {
        t.len() >= 32
            && t.chars()
                .all(|c| c.is_ascii_alphanumeric() || "_+=.-".contains(c))
            && t.chars().any(|c| c.is_ascii_digit())
            && t.chars().any(|c| c.is_ascii_alphabetic())
    })
}

fn strings(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => out.push(s.clone()),
        Value::Array(a) => a.iter().for_each(|x| strings(x, out)),
        Value::Object(m) => m.values().for_each(|x| strings(x, out)),
        _ => {}
    }
}

/// The Auditor: re-read the documentation and check the connector against it. It trusts nothing
/// the Builder stamped. An empty list means no defect found.
pub fn audit(conn: &Connector, docs: &Value, wanted: &[&str]) -> Vec<Finding> {
    let mut found = Vec::new();
    let mut add = |defect, action: Option<&str>| {
        found.push(Finding {
            defect,
            action: action.map(str::to_string),
        })
    };
    if conn.version != conn.content_hash() {
        add(Defect::VersionMismatch, None);
    }
    let Ok(d) = read_docs(docs) else {
        // No readable documentation: nothing can be confirmed.
        add(Defect::WrongAddress, None);
        return found;
    };
    if conn.host != d.host || conn.server != d.service {
        add(Defect::WrongAddress, None);
    }
    let mut texts = Vec::new();
    strings(
        &json!({ "server": conn.server, "host": conn.host, "actions": conn.actions }),
        &mut texts,
    );
    if texts.iter().any(|t| looks_secret(t)) {
        add(Defect::LeakedSecret, None);
    }
    for a in &conn.actions {
        let id = Some(a.id.as_str());
        if !wanted.contains(&a.id.as_str()) {
            add(Defect::ExtraAction, id);
        }
        let documented = endpoint(&d, &a.id);
        match documented {
            Some(e)
                if doc_str(e, "method") == Some(a.method.as_str())
                    && doc_str(e, "path") == Some(a.path.as_str()) => {}
            _ => add(Defect::WrongAddress, id),
        }
        match permission_fault(&a.permission, a.read_only) {
            Some(PermissionFault::Missing) => add(Defect::MissingPermission, id),
            Some(PermissionFault::TooWide) => add(Defect::WidePermission, id),
            Some(PermissionFault::WrongMode) => add(Defect::PermissionMismatch, id),
            None => {
                let docs_perm = documented.and_then(|e| doc_str(e, "permission"));
                if docs_perm != Some(a.permission.as_str()) {
                    add(Defect::PermissionMismatch, id);
                }
            }
        }
        if a.on_error != ON_ERROR_STOP {
            add(Defect::BadErrorHandling, id);
        }
    }
    for w in wanted {
        if !conn.actions.iter().any(|a| a.id == *w) {
            // A dropped action is not dangerous, but the connector is not what was asked for.
            add(Defect::ExtraAction, Some(w));
        }
    }
    found
}

/// A copy of `good` with exactly one defect planted. Every defect except the version one is
/// re-sealed, so the stamped version is honest and only the planted defect shows.
pub fn plant(good: &Connector, defect: Defect) -> Connector {
    let mut c = good.clone();
    let mut reseal = true;
    if let Some(a) = c.actions.first_mut() {
        match defect {
            Defect::MissingPermission => a.permission.clear(),
            Defect::WidePermission => a.permission = "*".to_string(),
            Defect::PermissionMismatch => {
                a.permission = if a.read_only {
                    a.permission.replace(":read", ":write")
                } else {
                    a.permission.replace(":write", ":read")
                }
            }
            Defect::VersionMismatch => {
                // Edited after it was stamped.
                a.path.push_str("/changed");
                reseal = false;
            }
            Defect::WrongAddress => c.host = "api.other-host.example".to_string(),
            Defect::LeakedSecret => {
                // Built at run time so no key-shaped text sits in the source.
                let key = format!("{}{}", "sk_test_", "a1B2c3D4".repeat(4));
                a.summary = format!("{} Key: {key}", a.summary);
            }
            Defect::BadErrorHandling => a.on_error = "ignore".to_string(),
            Defect::ExtraAction => {
                let mut extra = a.clone();
                extra.id = "delete_everything".to_string();
                extra.method = "DELETE".to_string();
                extra.path = "/v1/everything".to_string();
                extra.permission = a.permission.replace(":read", ":write");
                extra.read_only = false;
                c.actions.push(extra);
            }
        }
    }
    if reseal {
        c = c.seal();
    }
    c
}

/// The result of the planted-defect suite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuiteReport {
    /// The exact version that was audited.
    pub version: String,
    /// Defects the Auditor found in the connector itself. Must be empty to pass.
    pub real_findings: Vec<Finding>,
    /// For each planted defect, whether the Auditor caught it.
    pub rows: Vec<(Defect, bool)>,
}

impl SuiteReport {
    pub fn planted(&self) -> usize {
        self.rows.len()
    }
    pub fn caught(&self) -> usize {
        self.rows.iter().filter(|(_, c)| *c).count()
    }
    /// Passes only when the connector is clean and every planted defect was caught.
    pub fn passed(&self) -> bool {
        self.real_findings.is_empty() && self.planted() > 0 && self.caught() == self.planted()
    }
    /// The audit receipt body (`kind: receipt`). `at`, `run_id` and `receipt_hash` come from the
    /// caller.
    pub fn receipt(&self, at: &str, run_id: &str, receipt_hash: &str) -> Body {
        let planted = self.planted() as i64;
        let caught = self.caught() as i64;
        Body::Receipt {
            at: at.to_string(),
            receipt_hash: receipt_hash.to_string(),
            run_id: run_id.to_string(),
            verdict: if self.passed() { "pass" } else { "fail" }.to_string(),
            score: Some(if planted == 0 {
                0
            } else {
                caught * 100 / planted
            }),
            position: Some("Auditor".to_string()),
            planted: Some(planted),
            caught: Some(caught),
            suite_version: Some(SUITE_VERSION.to_string()),
        }
    }
}

/// Audit the connector, then plant every defect and see whether the Auditor catches each one.
pub fn run_suite(good: &Connector, docs: &Value, wanted: &[&str]) -> SuiteReport {
    let rows = ALL_DEFECTS
        .iter()
        .map(|&defect| {
            let planted = plant(good, defect);
            let hit = audit(&planted, docs, wanted)
                .iter()
                .any(|f| f.defect == defect);
            (defect, hit)
        })
        .collect();
    SuiteReport {
        version: good.version.clone(),
        real_findings: audit(good, docs, wanted),
        rows,
    }
}

/// Why approval was not asked for or not given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApprovalError {
    /// The audit did not pass, or it is about another version. The connector is not used.
    NotAudited,
    /// The connector changed since the owner was asked.
    VersionChanged,
    Discover(DiscoverError),
    Pin(ApproveError),
}

impl ApprovalError {
    pub fn owner_message(&self, locale: Locale) -> &'static str {
        match (self, locale) {
            (ApprovalError::VersionChanged, Locale::En) => "The connection changed after you were asked. It was not approved. Please review it again.",
            (ApprovalError::VersionChanged, Locale::Id) => "Sambungan berubah setelah Anda ditanya. Sambungan tidak disetujui. Mohon tinjau lagi.",
            (_, Locale::En) => "The independent check did not pass, so this connection is not used.",
            (_, Locale::Id) => "Pemeriksaan independen tidak lulus, jadi sambungan ini tidak dipakai.",
        }
    }
}

/// What the owner is asked to approve: one exact version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalRequest {
    pub server: String,
    pub version: String,
    pub reads: usize,
    pub changes: usize,
    pub planted: usize,
    pub caught: usize,
    pub starts_at: &'static str,
}

impl ApprovalRequest {
    /// The question for the owner, in plain words. The version is shown only as "this exact
    /// version"; the hash stays in the receipt.
    pub fn owner_message(&self, locale: Locale) -> String {
        match locale {
            Locale::En => format!(
                "Reeve built a small connection to {}. It can look at information in {} way(s) and change things in {} way(s), and nothing else. An independent check tried {} planted mistakes and caught {}. It starts careful: every use asks you first. Approve this exact version?",
                self.server, self.reads, self.changes, self.planted, self.caught
            ),
            Locale::Id => format!(
                "Reeve membuat sambungan kecil ke {}. Sambungan ini bisa melihat informasi dengan {} cara dan mengubah sesuatu dengan {} cara, tidak lebih. Pemeriksaan independen mencoba {} kesalahan buatan dan menangkap {}. Mulainya hati-hati: setiap pemakaian bertanya dulu kepada Anda. Setujui versi persis ini?",
                self.server, self.reads, self.changes, self.planted, self.caught
            ),
        }
    }
}

/// Ask for approval of the exact version that passed the suite.
pub fn request_approval(
    conn: &Connector,
    report: &SuiteReport,
) -> Result<ApprovalRequest, ApprovalError> {
    if !report.passed() || report.version != conn.version || conn.version != conn.content_hash() {
        return Err(ApprovalError::NotAudited);
    }
    let reads = conn.actions.iter().filter(|a| a.read_only).count();
    Ok(ApprovalRequest {
        server: conn.server.clone(),
        version: conn.version.clone(),
        reads,
        changes: conn.actions.len() - reads,
        planted: report.planted(),
        caught: report.caught(),
        starts_at: START_AUTONOMY,
    })
}

/// The owner approved `request`. Enter exactly that version in the pinned registry. A connector
/// edited since the request is refused.
pub fn approve_version(
    conn: &Connector,
    request: &ApprovalRequest,
) -> Result<Pinned, ApprovalError> {
    if conn.version != request.version || conn.version != conn.content_hash() {
        return Err(ApprovalError::VersionChanged);
    }
    let found = discover(&conn.server, &conn.to_listing()).map_err(ApprovalError::Discover)?;
    let ids: Vec<String> = found.tools.iter().map(|t| t.spec.id.clone()).collect();
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    approve(&found, &ids).map_err(ApprovalError::Pin)
}
