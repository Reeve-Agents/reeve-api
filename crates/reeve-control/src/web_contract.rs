//! T-UX-902: web view integration contract (BP-16.2, F-UX-06, SEQ-UX-06).
//!
//! Typed, serde-serialisable view models with stable snake_case field names for an ordinary web
//! app. Screen rendering and framework choice wait for D-07; Reeve is never a PWA (KEP-12).
//!
//! Rules:
//! - Reuses existing INC-2 view types directly (`decision_inbox`, `explain_first`,
//!   `decision_deadline`, `spend_limit`, `workflow_scope`, `daily_view`, `status_view`, `p2_card`)
//!   without duplicating their payloads.
//! - Loading, offline and error states never allow approval or sending (`can_approve == false`).
//! - Cached offline payloads strip approve actions so stale screens cannot trigger actions.
//! - Session expiry returns the F-UX-06 P2 prompt ("Sign in again?") with 2 to 4 options, one
//!   recommendation and "Explain first" never recommended.
//! - Plain business words only in English and Indonesian; no technical codes or internal words.

use crate::approval_hold::Hold;
use crate::clarify::explain_label;
use crate::daily_view::{DailyBlock, DailyView};
use crate::decision_deadline::{deadline_view, DeadlineView};
use crate::decision_inbox::{DecisionInboxView, InboxAction, InboxBlock};
use crate::explain_first::{ExplainBlock, ExplainFirstView};
use crate::list_view::{ListBlock, ListView};
use crate::memory_view::{MemoryBlock, MemoryView};
use crate::p2_card::{approve_label, P2Block, P2Card};
use crate::p2_defs::{Choice, P2Template, JARGON};
use crate::spend_limit::{hold_card, Budget, Hold as SpendHold, HoldCard};
use crate::status_view::Status;
use crate::workflow_scope::ScopeRefusal;
use reeve_verify::Lang;
use reeve_workflow::copy::contains_jargon;
use serde::{Deserialize, Serialize};

/// Stable schema version for the INC-2 web view contract.
pub const CONTRACT_VERSION: &str = "inc2.v1";

/// Reeve is an ordinary web application, never an installable PWA (KEP-12).
pub const INSTALLABLE_PWA: bool = false;

const INTERNAL: [&str; 7] = [
    "audit", "builder", "hash", "ledger", "receipt", "sandbox", "agent",
];

fn pick<'a>(lang: Lang, en: &'a str, id: &'a str) -> &'a str {
    match lang {
        Lang::English => en,
        Lang::Indonesian => id,
    }
}

/// INC-2 views exposed to the web app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Inc2Screen {
    DailyView,
    DecisionInbox,
    ExplainFirst,
    Deadline,
    SpendLimit,
    WorkflowScope,
    HealthStatus,
    BusinessMemory,
    SharedList,
}

impl Inc2Screen {
    fn label(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Self::DailyView, Lang::English) => "your day",
            (Self::DailyView, Lang::Indonesian) => "hari Anda",
            (Self::DecisionInbox, Lang::English) => "your decision inbox",
            (Self::DecisionInbox, Lang::Indonesian) => "kotak keputusan Anda",
            (Self::ExplainFirst, Lang::English) => "the explanation",
            (Self::ExplainFirst, Lang::Indonesian) => "penjelasan",
            (Self::Deadline, Lang::English) => "the review deadline",
            (Self::Deadline, Lang::Indonesian) => "batas waktu tinjauan",
            (Self::SpendLimit, Lang::English) => "your monthly budget",
            (Self::SpendLimit, Lang::Indonesian) => "anggaran bulanan Anda",
            (Self::WorkflowScope, Lang::English) => "the approval check",
            (Self::WorkflowScope, Lang::Indonesian) => "pemeriksaan persetujuan",
            (Self::HealthStatus, Lang::English) => "your business status",
            (Self::HealthStatus, Lang::Indonesian) => "status usaha Anda",
            (Self::BusinessMemory, Lang::English) => "your business notes",
            (Self::BusinessMemory, Lang::Indonesian) => "catatan usaha Anda",
            (Self::SharedList, Lang::English) => "your requests and orders",
            (Self::SharedList, Lang::Indonesian) => "permintaan dan pesanan Anda",
        }
    }
}

/// Typed failure reasons mapped to plain business messages without raw error codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebErrorKind {
    SessionExpired,
    Unauthorized,
    OtherOwner,
    VersionChanged,
    ClockUnavailable,
    WrongLanguage,
    Unavailable,
}

/// F-UX-06 P2 prompt shown when the owner's session expired.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorPrompt {
    pub question: String,
    pub options: Vec<Choice>,
    pub reason: String,
    pub impact: String,
    pub risk: String,
    pub cost: String,
    pub default_line: String,
    pub undo_line: String,
}

/// View state while data is being fetched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoadingState {
    pub contract_version: String,
    pub installable_pwa: bool,
    pub screen: Inc2Screen,
    pub lang: Lang,
    pub message: String,
    pub cancel_label: String,
    pub can_approve: bool,
}

/// View state when the browser has no connection. Approvals are always off.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfflineState<T> {
    pub contract_version: String,
    pub installable_pwa: bool,
    pub screen: Inc2Screen,
    pub lang: Lang,
    pub message: String,
    pub next_step: String,
    pub retry_label: String,
    pub can_approve: bool,
    pub stale_note: Option<String>,
    pub cached: Option<T>,
}

/// View state when loading failed or the session expired.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorState {
    pub contract_version: String,
    pub installable_pwa: bool,
    pub screen: Inc2Screen,
    pub lang: Lang,
    pub kind: WebErrorKind,
    pub message: String,
    pub next_step: String,
    pub retry_label: Option<String>,
    pub can_approve: bool,
    pub prompt: Option<ErrorPrompt>,
}

/// View state when authorised data is ready to render.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadyState<T> {
    pub contract_version: String,
    pub installable_pwa: bool,
    pub screen: Inc2Screen,
    pub lang: Lang,
    pub can_approve: bool,
    pub data: T,
}

/// Typed envelope for every INC-2 web view state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum WebView<T> {
    Loading(LoadingState),
    Offline(OfflineState<T>),
    Error(ErrorState),
    Ready(ReadyState<T>),
}

/// Capability hooks implemented by existing INC-2 view models so the envelope never duplicates
/// their fields and enforces offline/error safety.
pub trait ContractView {
    fn screen(&self) -> Inc2Screen;
    fn lang(&self) -> Lang;
    fn view_can_approve(&self) -> bool;
    fn strip_approval(&mut self);
    fn visible_text(&self) -> String;
}

impl ContractView for DecisionInboxView {
    fn screen(&self) -> Inc2Screen {
        Inc2Screen::DecisionInbox
    }
    fn lang(&self) -> Lang {
        self.lang
    }
    fn view_can_approve(&self) -> bool {
        self.held.iter().any(|item| item.can_approve)
    }
    fn strip_approval(&mut self) {
        for item in self
            .held
            .iter_mut()
            .chain(self.declined.iter_mut())
            .chain(self.expired.iter_mut())
        {
            item.can_approve = false;
            item.actions.retain(|a| *a != InboxAction::Approve);
        }
        self.prompt = None;
    }
    fn visible_text(&self) -> String {
        self.text()
    }
}

impl ContractView for DailyView {
    fn screen(&self) -> Inc2Screen {
        Inc2Screen::DailyView
    }
    fn lang(&self) -> Lang {
        self.lang
    }
    fn view_can_approve(&self) -> bool {
        self.decisions.iter().any(|d| d.can_approve)
    }
    fn strip_approval(&mut self) {
        for d in &mut self.decisions {
            d.can_approve = false;
        }
        self.prompt = None;
    }
    fn visible_text(&self) -> String {
        self.text()
    }
}

impl ContractView for MemoryView {
    fn screen(&self) -> Inc2Screen {
        Inc2Screen::BusinessMemory
    }
    fn lang(&self) -> Lang {
        self.lang
    }
    // Confirming a note is not an approval of an action; the view has no approve button.
    fn view_can_approve(&self) -> bool {
        false
    }
    fn strip_approval(&mut self) {
        // Offline or after an error nobody may change a note: the question and the buttons go.
        self.prompt = None;
        for r in &mut self.rows {
            r.actions.clear();
        }
    }
    // Only the words Reeve writes. The notes are the owner's own text.
    fn visible_text(&self) -> String {
        self.reeve_words()
    }
}

impl ContractView for ListView {
    fn screen(&self) -> Inc2Screen {
        Inc2Screen::SharedList
    }
    fn lang(&self) -> Lang {
        self.lang
    }
    // Looking at a line is not an approval of an action; the view has no approve button.
    fn view_can_approve(&self) -> bool {
        false
    }
    fn strip_approval(&mut self) {
        // Offline or after an error nobody may answer a line: the question and the buttons go.
        self.prompt = None;
        for r in &mut self.rows {
            r.can_answer = false;
        }
    }
    // Only the words Reeve writes. Aliases and customer words are data.
    fn visible_text(&self) -> String {
        self.reeve_words()
    }
}

fn strip_recommended_approve(options: &mut [Choice], lang: Lang) {
    let approve = approve_label(lang);
    for opt in options.iter_mut() {
        if opt.label == approve {
            opt.recommended = false;
        }
    }
    if !options.iter().any(|o| o.recommended) {
        if let Some(safe) = options
            .iter_mut()
            .find(|o| o.label != approve && o.label != explain_label(lang))
        {
            safe.recommended = true;
        }
    }
}

impl ContractView for P2Card {
    fn screen(&self) -> Inc2Screen {
        Inc2Screen::DecisionInbox
    }
    fn lang(&self) -> Lang {
        self.lang
    }
    fn view_can_approve(&self) -> bool {
        self.passkey_enabled()
    }
    fn strip_approval(&mut self) {
        strip_recommended_approve(&mut self.options, self.lang);
    }
    fn visible_text(&self) -> String {
        self.text()
    }
}

impl ContractView for ExplainFirstView {
    fn screen(&self) -> Inc2Screen {
        Inc2Screen::ExplainFirst
    }
    fn lang(&self) -> Lang {
        self.lang
    }
    fn view_can_approve(&self) -> bool {
        self.can_approve
    }
    fn strip_approval(&mut self) {
        self.can_approve = false;
        strip_recommended_approve(&mut self.decision_options, self.lang);
    }
    fn visible_text(&self) -> String {
        self.text()
    }
}

/// Serialisable wrapper for [`DeadlineView`] (`decision_deadline`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeadlineContractView {
    pub lang: Lang,
    pub default: String,
    pub deadline: String,
    pub message: String,
    pub can_answer: bool,
}

impl DeadlineContractView {
    pub fn from_view(lang: Lang, view: DeadlineView) -> Self {
        Self {
            lang,
            default: view.default.to_string(),
            deadline: view.deadline,
            message: view.message,
            can_answer: view.can_answer,
        }
    }
}

impl ContractView for DeadlineContractView {
    fn screen(&self) -> Inc2Screen {
        Inc2Screen::Deadline
    }
    fn lang(&self) -> Lang {
        self.lang
    }
    fn view_can_approve(&self) -> bool {
        self.can_answer
    }
    fn strip_approval(&mut self) {
        self.can_answer = false;
    }
    fn visible_text(&self) -> String {
        format!("{}\n{}\n{}", self.default, self.deadline, self.message)
    }
}

/// Wrapper pairing a [`HoldCard`] (`spend_limit`) with its display language.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpendLimitView {
    pub lang: Lang,
    pub card: HoldCard,
}

impl ContractView for SpendLimitView {
    fn screen(&self) -> Inc2Screen {
        Inc2Screen::SpendLimit
    }
    fn lang(&self) -> Lang {
        self.lang
    }
    fn view_can_approve(&self) -> bool {
        false
    }
    fn strip_approval(&mut self) {}
    fn visible_text(&self) -> String {
        let opts = self
            .card
            .options
            .iter()
            .map(|o| o.label.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        format!("{}\n{}\n{opts}", self.card.question, self.card.detail)
    }
}

/// Wrapper pairing a [`ScopeCard`] (`workflow_scope`) with its active display language.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowScopeView {
    pub lang: Lang,
    pub summary: String,
    pub card: P2Template,
}

impl ContractView for WorkflowScopeView {
    fn screen(&self) -> Inc2Screen {
        Inc2Screen::WorkflowScope
    }
    fn lang(&self) -> Lang {
        self.lang
    }
    fn view_can_approve(&self) -> bool {
        false
    }
    fn strip_approval(&mut self) {}
    fn visible_text(&self) -> String {
        let opts = self
            .card
            .choices
            .iter()
            .map(|o| o.label.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        format!(
            "{}\n{}\n{}\n{}\n{}\n{}\n{}\n{opts}",
            self.summary,
            self.card.question,
            self.card.reason,
            self.card.impact,
            self.card.risk,
            self.card.cost,
            self.card.explain_first
        )
    }
}

/// Wrapper pairing [`Status`] (`status_view`) with its display language.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthStatusView {
    pub lang: Lang,
    pub headline: String,
    pub reasons_text: Vec<String>,
    pub status: Status,
}

impl ContractView for HealthStatusView {
    fn screen(&self) -> Inc2Screen {
        Inc2Screen::HealthStatus
    }
    fn lang(&self) -> Lang {
        self.lang
    }
    fn view_can_approve(&self) -> bool {
        false
    }
    fn strip_approval(&mut self) {}
    fn visible_text(&self) -> String {
        format!("{}\n{}", self.headline, self.reasons_text.join("\n"))
    }
}

fn session_expired_prompt(lang: Lang) -> ErrorPrompt {
    let choice = |label: &str, recommended: bool| Choice {
        label: label.to_string(),
        recommended,
    };
    ErrorPrompt {
        question: pick(lang, "Sign in again?", "Masuk lagi?").to_string(),
        options: vec![
            choice(pick(lang, "Sign in", "Masuk"), true),
            choice(pick(lang, "Not now", "Nanti dulu"), false),
            choice(explain_label(lang), false),
        ],
        reason: pick(
            lang,
            "Signing in restores access to your workspace without changing held decisions.",
            "Masuk kembali memulihkan akses ke ruang kerja tanpa mengubah keputusan tertahan.",
        )
        .to_string(),
        impact: pick(
            lang,
            "You may resume reviewing held work after signing in.",
            "Anda dapat melanjutkan meninjau pekerjaan tertahan setelah masuk.",
        )
        .to_string(),
        risk: pick(
            lang,
            "An interrupted check may not have finished yet.",
            "Pemeriksaan yang terputus mungkin belum selesai.",
        )
        .to_string(),
        cost: pick(lang, "Rp0 to sign in again.", "Rp0 untuk masuk kembali.").to_string(),
        default_line: pick(
            lang,
            "If you do not answer, nothing changes and held items stay on hold.",
            "Jika Anda tidak menjawab, tidak ada yang berubah dan item tetap ditahan.",
        )
        .to_string(),
        undo_line: pick(
            lang,
            "Close the sign-in screen at any time.",
            "Tutup layar masuk kapan saja.",
        )
        .to_string(),
    }
}

fn error_copy(
    kind: WebErrorKind,
    lang: Lang,
) -> (&'static str, &'static str, Option<&'static str>) {
    match (kind, lang) {
        (WebErrorKind::SessionExpired, Lang::English) => (
            "Your session ended, so nothing was approved or sent.",
            "Sign in again to review your workspace.",
            Some("Sign in"),
        ),
        (WebErrorKind::SessionExpired, Lang::Indonesian) => (
            "Sesi Anda berakhir, jadi tidak ada yang disetujui atau dikirim.",
            "Masuk lagi untuk meninjau ruang kerja Anda.",
            Some("Masuk"),
        ),
        (WebErrorKind::Unauthorized, Lang::English) => (
            "Your account cannot approve changes on this screen.",
            "Ask the business owner or a manager to review it.",
            None,
        ),
        (WebErrorKind::Unauthorized, Lang::Indonesian) => (
            "Akun Anda tidak dapat menyetujui perubahan di layar ini.",
            "Minta pemilik usaha atau manajer meninjaunya.",
            None,
        ),
        (WebErrorKind::OtherOwner, Lang::English) => (
            "This screen is not shown because some information belongs to another business. Nothing was approved or sent.",
            "Return to your own workspace and try again.",
            Some("Try again"),
        ),
        (WebErrorKind::OtherOwner, Lang::Indonesian) => (
            "Layar ini tidak ditampilkan karena sebagian informasi milik usaha lain. Tidak ada yang disetujui atau dikirim.",
            "Kembali ke ruang kerja Anda lalu coba lagi.",
            Some("Coba lagi"),
        ),
        (WebErrorKind::VersionChanged, Lang::English) => (
            "This item changed after it was held, so the old approval cannot be used.",
            "Reload to review the newest version.",
            Some("Reload"),
        ),
        (WebErrorKind::VersionChanged, Lang::Indonesian) => (
            "Item ini berubah setelah ditahan, jadi persetujuan lama tidak bisa dipakai.",
            "Muat ulang untuk meninjau versi terbaru.",
            Some("Muat ulang"),
        ),
        (WebErrorKind::ClockUnavailable, Lang::English) => (
            "Current time is unavailable, so approvals are paused safely.",
            "Try again in a moment.",
            Some("Try again"),
        ),
        (WebErrorKind::ClockUnavailable, Lang::Indonesian) => (
            "Waktu saat ini tidak tersedia, jadi persetujuan ditahan dengan aman.",
            "Coba lagi sebentar lagi.",
            Some("Coba lagi"),
        ),
        (WebErrorKind::WrongLanguage, Lang::English) => (
            "Some lines use another language, so this view is held safely.",
            "Switch language in Settings or reload.",
            Some("Reload"),
        ),
        (WebErrorKind::WrongLanguage, Lang::Indonesian) => (
            "Sebagian baris memakai bahasa lain, jadi tampilan ini ditahan dengan aman.",
            "Ganti bahasa di Pengaturan atau muat ulang.",
            Some("Muat ulang"),
        ),
        (WebErrorKind::Unavailable, Lang::English) => (
            "Reeve could not load this screen just now. Nothing was approved or sent.",
            "Wait a moment and try again.",
            Some("Try again"),
        ),
        (WebErrorKind::Unavailable, Lang::Indonesian) => (
            "Reeve belum bisa memuat layar ini. Tidak ada yang disetujui atau dikirim.",
            "Tunggu sebentar lalu coba lagi.",
            Some("Coba lagi"),
        ),
    }
}

impl<T> WebView<T> {
    /// Loading state before data arrives.
    pub fn loading(screen: Inc2Screen, lang: Lang) -> Self {
        let what = screen.label(lang);
        let message = match lang {
            Lang::English => format!("Loading {what}..."),
            Lang::Indonesian => format!("Memuat {what}..."),
        };
        Self::Loading(LoadingState {
            contract_version: CONTRACT_VERSION.to_string(),
            installable_pwa: INSTALLABLE_PWA,
            screen,
            lang,
            message,
            cancel_label: pick(lang, "Cancel", "Batal").to_string(),
            can_approve: false,
        })
    }

    /// Offline state with no cached data.
    pub fn offline(screen: Inc2Screen, lang: Lang) -> Self {
        Self::Offline(OfflineState {
            contract_version: CONTRACT_VERSION.to_string(),
            installable_pwa: INSTALLABLE_PWA,
            screen,
            lang,
            message: pick(
                lang,
                "You are offline. Nothing was approved or sent.",
                "Anda sedang luring. Tidak ada yang disetujui atau dikirim.",
            )
            .to_string(),
            next_step: pick(
                lang,
                "Wait for a connection, then try again.",
                "Tunggu koneksi kembali, lalu coba lagi.",
            )
            .to_string(),
            retry_label: pick(lang, "Try again", "Coba lagi").to_string(),
            can_approve: false,
            stale_note: None,
            cached: None,
        })
    }

    /// Error state with plain business impact and next step.
    pub fn error(screen: Inc2Screen, lang: Lang, kind: WebErrorKind) -> Self {
        let (message, next_step, retry_label) = error_copy(kind, lang);
        Self::Error(ErrorState {
            contract_version: CONTRACT_VERSION.to_string(),
            installable_pwa: INSTALLABLE_PWA,
            screen,
            lang,
            kind,
            message: message.to_string(),
            next_step: next_step.to_string(),
            retry_label: retry_label.map(str::to_string),
            can_approve: false,
            prompt: (kind == WebErrorKind::SessionExpired).then(|| session_expired_prompt(lang)),
        })
    }
}

impl<T: ContractView> WebView<T> {
    /// Offline state carrying read-only cached data with approval stripped.
    pub fn offline_cached(screen: Inc2Screen, lang: Lang, mut cached: T) -> Self {
        cached.strip_approval();
        Self::Offline(OfflineState {
            contract_version: CONTRACT_VERSION.to_string(),
            installable_pwa: INSTALLABLE_PWA,
            screen,
            lang,
            message: pick(
                lang,
                "You are offline. Nothing was approved or sent.",
                "Anda sedang luring. Tidak ada yang disetujui atau dikirim.",
            )
            .to_string(),
            next_step: pick(
                lang,
                "Wait for a connection before approving or changing anything.",
                "Tunggu koneksi kembali sebelum menyetujui atau mengubah apa pun.",
            )
            .to_string(),
            retry_label: pick(lang, "Try again", "Coba lagi").to_string(),
            can_approve: false,
            stale_note: Some(
                pick(
                    lang,
                    "Showing saved information from earlier. It may be out of date.",
                    "Menampilkan info tersimpan sebelumnya. Data ini mungkin sudah lama.",
                )
                .to_string(),
            ),
            cached: Some(cached),
        })
    }

    /// Ready state wrapping an existing INC-2 view model.
    pub fn ready(data: T) -> Self {
        let screen = data.screen();
        let lang = data.lang();
        let can_approve = data.view_can_approve();
        Self::Ready(ReadyState {
            contract_version: CONTRACT_VERSION.to_string(),
            installable_pwa: INSTALLABLE_PWA,
            screen,
            lang,
            can_approve,
            data,
        })
    }

    /// True only when the view is ready and its underlying model permits approval.
    pub fn can_approve(&self) -> bool {
        match self {
            Self::Ready(r) => r.can_approve && r.data.view_can_approve(),
            Self::Loading(_) | Self::Offline(_) | Self::Error(_) => false,
        }
    }
}

/// Adapt `explain_first::build` result into the web contract.
pub fn from_explain_result(
    lang: Lang,
    result: Result<ExplainFirstView, ExplainBlock>,
) -> WebView<ExplainFirstView> {
    match result {
        Ok(view) => WebView::ready(view),
        Err(ExplainBlock::NoOwner) => {
            WebView::error(Inc2Screen::ExplainFirst, lang, WebErrorKind::SessionExpired)
        }
        Err(ExplainBlock::WrongLanguage) => {
            WebView::error(Inc2Screen::ExplainFirst, lang, WebErrorKind::WrongLanguage)
        }
        Err(ExplainBlock::ActionChanged) => {
            WebView::error(Inc2Screen::ExplainFirst, lang, WebErrorKind::VersionChanged)
        }
        Err(ExplainBlock::NotFound | ExplainBlock::Unavailable) => {
            WebView::error(Inc2Screen::ExplainFirst, lang, WebErrorKind::Unavailable)
        }
    }
}

/// Adapt `decision_inbox::build` result into the web contract.
pub fn from_inbox_result(
    lang: Lang,
    result: Result<DecisionInboxView, InboxBlock>,
) -> WebView<DecisionInboxView> {
    match result {
        Ok(view) => WebView::ready(view),
        Err(InboxBlock::NoOwner) => WebView::error(
            Inc2Screen::DecisionInbox,
            lang,
            WebErrorKind::SessionExpired,
        ),
        Err(InboxBlock::OtherOwner) => {
            WebView::error(Inc2Screen::DecisionInbox, lang, WebErrorKind::OtherOwner)
        }
        Err(InboxBlock::WrongLanguage) => {
            WebView::error(Inc2Screen::DecisionInbox, lang, WebErrorKind::WrongLanguage)
        }
    }
}

/// Adapt `daily_view::build` result into the web contract.
pub fn from_daily_result(lang: Lang, result: Result<DailyView, DailyBlock>) -> WebView<DailyView> {
    match result {
        Ok(view) => WebView::ready(view),
        Err(DailyBlock::NoOwner) => {
            WebView::error(Inc2Screen::DailyView, lang, WebErrorKind::SessionExpired)
        }
        Err(DailyBlock::OtherOwner) => {
            WebView::error(Inc2Screen::DailyView, lang, WebErrorKind::OtherOwner)
        }
        Err(DailyBlock::WrongLanguage) => {
            WebView::error(Inc2Screen::DailyView, lang, WebErrorKind::WrongLanguage)
        }
    }
}

/// Adapt `memory_view::build` result into the web contract.
pub fn from_memory_result(
    lang: Lang,
    result: Result<MemoryView, MemoryBlock>,
) -> WebView<MemoryView> {
    match result {
        Ok(view) => WebView::ready(view),
        Err(MemoryBlock::NoOwner) => WebView::error(
            Inc2Screen::BusinessMemory,
            lang,
            WebErrorKind::SessionExpired,
        ),
        Err(MemoryBlock::OtherOwner) => {
            WebView::error(Inc2Screen::BusinessMemory, lang, WebErrorKind::OtherOwner)
        }
    }
}

/// Adapt `list_view::build` result into the web contract.
pub fn from_list_result(lang: Lang, result: Result<ListView, ListBlock>) -> WebView<ListView> {
    match result {
        Ok(view) => WebView::ready(view),
        Err(ListBlock::NoOwner) => {
            WebView::error(Inc2Screen::SharedList, lang, WebErrorKind::SessionExpired)
        }
        Err(ListBlock::OtherOwner) => {
            WebView::error(Inc2Screen::SharedList, lang, WebErrorKind::OtherOwner)
        }
    }
}

/// Adapt `p2_card::build` result into the web contract.
pub fn from_p2_result(lang: Lang, result: Result<P2Card, P2Block>) -> WebView<P2Card> {
    match result {
        Ok(card) => WebView::ready(card),
        Err(P2Block::NoClock) => WebView::error(
            Inc2Screen::DecisionInbox,
            lang,
            WebErrorKind::ClockUnavailable,
        ),
        Err(P2Block::Stale) => WebView::error(
            Inc2Screen::DecisionInbox,
            lang,
            WebErrorKind::VersionChanged,
        ),
        Err(P2Block::MixedLanguage) => {
            WebView::error(Inc2Screen::DecisionInbox, lang, WebErrorKind::WrongLanguage)
        }
        Err(_) => WebView::error(Inc2Screen::DecisionInbox, lang, WebErrorKind::Unavailable),
    }
}

/// Adapt `decision_deadline::deadline_view` into the web contract.
pub fn deadline_contract_view(
    hold: &Hold,
    now: Option<u64>,
    lang: Lang,
) -> WebView<DeadlineContractView> {
    if now.is_none() {
        return WebView::error(Inc2Screen::Deadline, lang, WebErrorKind::ClockUnavailable);
    }
    match deadline_view(hold, now, lang) {
        Some(view) => WebView::ready(DeadlineContractView::from_view(lang, view)),
        None => WebView::error(Inc2Screen::Deadline, lang, WebErrorKind::Unavailable),
    }
}

/// Adapt `spend_limit::hold_card` into the web contract.
pub fn spend_limit_view(
    lang: Lang,
    hold: &SpendHold,
    budget: Option<&Budget>,
) -> WebView<SpendLimitView> {
    match hold_card(hold, budget, lang) {
        Some(card) => WebView::ready(SpendLimitView { lang, card }),
        None => WebView::error(Inc2Screen::SpendLimit, lang, WebErrorKind::Unavailable),
    }
}

/// Adapt `workflow_scope::ScopeRefusal` into the web contract.
pub fn workflow_scope_view(lang: Lang, refusal: &ScopeRefusal) -> WebView<WorkflowScopeView> {
    match &refusal.card {
        Some(card) => WebView::ready(WorkflowScopeView {
            lang,
            summary: refusal.owner_message(lang).to_string(),
            card: card.for_lang(lang).clone(),
        }),
        None => WebView::error(Inc2Screen::WorkflowScope, lang, WebErrorKind::Unavailable),
    }
}

/// Adapt `status_view::Status` into the web contract.
pub fn health_status_view(lang: Lang, status: Status) -> WebView<HealthStatusView> {
    let pick_line = |(en, id): (&'static str, &'static str)| match lang {
        Lang::English => en.to_string(),
        Lang::Indonesian => id.to_string(),
    };
    let headline = pick_line(status.state.lines());
    let reasons_text = status
        .reasons
        .iter()
        .map(|r| pick_line(r.lines()))
        .collect();
    WebView::ready(HealthStatusView {
        lang,
        headline,
        reasons_text,
        status,
    })
}

/// Check that a web view contract state obeys safety, P2, non-PWA and plain-word rules.
pub fn check_contract<T: ContractView>(view: &WebView<T>) -> Vec<String> {
    let mut bad = Vec::new();
    let mut texts = Vec::new();

    match view {
        WebView::Loading(s) => {
            if s.installable_pwa {
                bad.push("web view must never require PWA installation".to_string());
            }
            if s.can_approve {
                bad.push("loading state must never allow approval".to_string());
            }
            if s.message.trim().is_empty() || s.cancel_label.trim().is_empty() {
                bad.push("loading state is missing text or cancel label".to_string());
            }
            texts.push(s.message.clone());
            texts.push(s.cancel_label.clone());
        }
        WebView::Offline(s) => {
            if s.installable_pwa {
                bad.push("web view must never require PWA installation".to_string());
            }
            if s.can_approve {
                bad.push("offline state must never allow approval".to_string());
            }
            if s.message.trim().is_empty()
                || s.next_step.trim().is_empty()
                || s.retry_label.trim().is_empty()
            {
                bad.push("offline state is missing message, next step or retry label".to_string());
            }
            if let Some(c) = &s.cached {
                if c.view_can_approve() {
                    bad.push("cached offline payload must not keep approve enabled".to_string());
                }
                if s.stale_note.as_deref().is_none_or(|n| n.trim().is_empty()) {
                    bad.push("cached offline view must carry a stale note".to_string());
                }
                texts.push(c.visible_text());
            }
            texts.extend([
                s.message.clone(),
                s.next_step.clone(),
                s.retry_label.clone(),
            ]);
            if let Some(n) = &s.stale_note {
                texts.push(n.clone());
            }
        }
        WebView::Error(s) => {
            if s.installable_pwa {
                bad.push("web view must never require PWA installation".to_string());
            }
            if s.can_approve {
                bad.push("error state must never allow approval".to_string());
            }
            if s.message.trim().is_empty() || s.next_step.trim().is_empty() {
                bad.push("error state is missing message or next step".to_string());
            }
            texts.push(s.message.clone());
            texts.push(s.next_step.clone());
            if let Some(r) = &s.retry_label {
                texts.push(r.clone());
            }
            if s.kind == WebErrorKind::SessionExpired && s.prompt.is_none() {
                bad.push("session expired error must include the Sign in again prompt".to_string());
            }
            if let Some(p) = &s.prompt {
                let explain = explain_label(s.lang);
                if !(2..=4).contains(&p.options.len())
                    || p.options.iter().filter(|o| o.recommended).count() != 1
                    || !p.options.iter().any(|o| o.label == explain)
                    || p.options
                        .iter()
                        .any(|o| o.label == explain && o.recommended)
                {
                    bad.push("error prompt broke P2 option rules".to_string());
                }
                texts.extend([
                    p.question.clone(),
                    p.reason.clone(),
                    p.impact.clone(),
                    p.risk.clone(),
                    p.cost.clone(),
                    p.default_line.clone(),
                    p.undo_line.clone(),
                ]);
                texts.extend(p.options.iter().map(|o| o.label.clone()));
            }
        }
        WebView::Ready(s) => {
            if s.installable_pwa {
                bad.push("web view must never require PWA installation".to_string());
            }
            if s.can_approve != s.data.view_can_approve() {
                bad.push("ready can_approve disagrees with view data".to_string());
            }
            texts.push(s.data.visible_text());
        }
    }

    let joined = texts.join("\n");
    if let Some(w) = contains_jargon(&joined) {
        bad.push(format!("technical word: {w}"));
    }
    let lower = joined.to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).collect();
    for w in INTERNAL.iter().chain(JARGON.iter()) {
        if words.contains(w) {
            bad.push(format!("internal or technical word: {w}"));
        }
    }
    bad
}
