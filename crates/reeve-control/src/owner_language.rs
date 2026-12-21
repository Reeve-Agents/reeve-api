//! T-UX-903 (F-UX-07, SEQ-UX-07): the owner picks English or Indonesian once, and every INC-2 owner
//! line follows that choice.
//!
//! - **Choose once.** [`choose`] writes one receipt (rail `language`) in the same hash-chained
//!   ledger as the pause and the spend limit, so the choice survives a restart. Only the owner
//!   chooses. The last choice wins. Choosing the same language again writes nothing.
//! - **Read it.** [`current`] returns the language and where it came from ([`Source`]). When
//!   nothing was chosen, or the ledger cannot be read, the answer is English with a marker. It
//!   never fails and never returns nothing.
//! - **Follow it.** A [`Surface`] is any INC-2 owner line (inbox and day refusals, P2 card refusals,
//!   expiry text, role refusals, pause and spend messages, spend hold cards, Explain first). It is
//!   built from the existing bilingual helpers, so the text is written once, where it already
//!   lives. [`LanguageDesk::render`] shows it in the chosen language.
//! - **Missing translation.** If the Indonesian text is missing or blank, the desk shows the
//!   English text with a visible marker in front, records the key in [`LanguageDesk::fallbacks`],
//!   and never shows a blank line. A line with no text in either language shows a fixed neutral
//!   sentence, also marked and recorded.
//!
//! Customer-authored content is never translated here. Library only: no network, no clock of its
//! own (time comes in as Unix seconds), no model calls.

use crate::approval_hold::HoldError;
use crate::clarify::explain_label;
use crate::daily_view::DailyBlock;
use crate::decision_inbox::InboxBlock;
use crate::global_pause::{PauseBlock, PauseError};
use crate::p2_card::P2Block;
use crate::role::Role;
use crate::spend_limit::{self, Budget, CapError};
use crate::unknown_answer::AnswerError;
use crate::workflow_scope::{ScopeError, ScopeRefusal};
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{
    append_checked, sha256_hex, verify, Body, GuardError, Ledger, OperationBody, OperationEvent,
    PiiScanner, Store,
};
use reeve_verify::Lang;

/// Receipt rail for the language choice.
pub const RAIL: &str = "language";
const REF_ENGLISH: &str = "language:en";
const REF_INDONESIAN: &str = "language:id";

/// Shown in front of English text when the Indonesian text is missing.
const MARK_ENGLISH: &str = "(In English) ";
/// Shown in front of Indonesian text when the English text is missing.
const MARK_INDONESIAN: &str = "(Dalam bahasa Indonesia) ";
const NEUTRAL_ENGLISH: &str = "Reeve needs your attention here. Nothing was changed.";
const NEUTRAL_INDONESIAN: &str = "Reeve membutuhkan perhatian Anda di sini. Tidak ada yang diubah.";

/// The two-letter code kept in the receipt and in settings.
pub fn code(lang: Lang) -> &'static str {
    match lang {
        Lang::English => "en",
        Lang::Indonesian => "id",
    }
}

/// Read a language from a settings value. Case and spaces do not matter. `None` for anything else.
pub fn parse_code(text: &str) -> Option<Lang> {
    match text.trim().to_lowercase().as_str() {
        "en" | "english" | "inggris" => Some(Lang::English),
        "id" | "indonesian" | "indonesia" | "bahasa indonesia" => Some(Lang::Indonesian),
        _ => None,
    }
}

/// Where the current language came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The owner chose it.
    Chosen,
    /// Nothing was chosen yet, so the default (English) is used.
    NotChosenYet,
    /// The records cannot be read or verified, so English is used for now.
    Unreadable,
}

/// The language to show, and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Current {
    pub lang: Lang,
    pub source: Source,
}

/// Why the choice was not saved. The language stays as it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChoiceError {
    /// Only the owner chooses the language.
    WrongRole,
    ClockUnavailable,
    /// The records cannot be read, or the receipt could not be written.
    NotSaved,
}

impl ChoiceError {
    /// Plain words for the owner. `lang` is the language they currently see.
    pub fn owner_message(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (ChoiceError::WrongRole, Lang::English) => {
                "Only the owner can change the language. Nothing was changed."
            }
            (ChoiceError::WrongRole, Lang::Indonesian) => {
                "Hanya pemilik yang bisa mengubah bahasa. Tidak ada yang diubah."
            }
            (_, Lang::English) => {
                "Not done: Reeve could not save the language. It stays as it was."
            }
            (_, Lang::Indonesian) => {
                "Belum berhasil: Reeve tidak bisa menyimpan bahasa. Bahasa tetap seperti semula."
            }
        }
    }
}

/// The owner's language. English when nothing was chosen or the ledger cannot be read.
pub fn current<S: Store>(ledger: &Ledger<S>) -> Current {
    let Ok(entries) = ledger.store().entries() else {
        return unreadable();
    };
    if verify(&entries).is_err() {
        return unreadable();
    }
    let mut found = None;
    for e in &entries {
        let f = e.fields();
        let text = |k: &str| f.get(k).and_then(|v| v.as_str());
        if text("kind") == Some("operation") && text("rail") == Some(RAIL) {
            match text("ref") {
                Some(REF_ENGLISH) => found = Some(Lang::English),
                Some(REF_INDONESIAN) => found = Some(Lang::Indonesian),
                _ => {}
            }
        }
    }
    match found {
        Some(lang) => Current {
            lang,
            source: Source::Chosen,
        },
        None => Current {
            lang: Lang::English,
            source: Source::NotChosenYet,
        },
    }
}

fn unreadable() -> Current {
    Current {
        lang: Lang::English,
        source: Source::Unreadable,
    }
}

/// Save the owner's language. Owner only. The same language again writes nothing.
pub fn choose<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    role: Role,
    lang: Lang,
) -> Result<(), ChoiceError> {
    if role != Role::Owner {
        return Err(ChoiceError::WrongRole);
    }
    let now = now
        .and_then(|n| i64::try_from(n).ok())
        .ok_or(ChoiceError::ClockUnavailable)?;
    let before = current(ledger);
    if before.source == Source::Unreadable {
        return Err(ChoiceError::NotSaved);
    }
    if before.source == Source::Chosen && before.lang == lang {
        return Ok(());
    }
    let body = Body::Operation(OperationBody {
        at: wib_timestamp(now),
        operation_id: format!("{RAIL}:{}", code(lang)),
        rail: RAIL.into(),
        event: OperationEvent::MessageLogged,
        tenant: None,
        amount: None,
        r#ref: Some(
            match lang {
                Lang::English => REF_ENGLISH,
                Lang::Indonesian => REF_INDONESIAN,
            }
            .into(),
        ),
        channel: None,
        receipt_hash: sha256_hex(RAIL.as_bytes()),
        recipe_version_hash: None,
    });
    append_checked(ledger, scanner, &body)
        .map(|_| ())
        .map_err(|_: GuardError| ChoiceError::NotSaved)
}

/// One owner line in both languages. The Indonesian text may be missing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// A stable name, used when a fallback is recorded. No owner data.
    pub key: &'static str,
    pub english: String,
    pub indonesian: Option<String>,
}

impl Line {
    pub fn new(key: &'static str, english: &str, indonesian: Option<&str>) -> Line {
        Line {
            key,
            english: english.to_string(),
            indonesian: indonesian.map(str::to_string),
        }
    }

    pub(crate) fn pair(key: &'static str, english: &str, indonesian: &str) -> Line {
        Line::new(key, english, Some(indonesian))
    }

    pub(crate) fn both(key: &'static str, f: impl Fn(Lang) -> String) -> Line {
        Line::pair(key, &f(Lang::English), &f(Lang::Indonesian))
    }
}

/// What the owner reads for one line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub text: String,
    /// The language the text is really in.
    pub lang: Lang,
    /// True when the wanted language was missing and the text is marked.
    pub fell_back: bool,
}

fn blank(s: &str) -> bool {
    s.trim().is_empty()
}

impl Line {
    /// The line in `want`. Never blank, never a failure.
    pub fn show(&self, want: Lang) -> Shown {
        let english_ok = !blank(&self.english);
        let indonesian = self.indonesian.as_deref().filter(|s| !blank(s));
        match (want, english_ok, indonesian) {
            (Lang::English, true, _) => Shown {
                text: self.english.clone(),
                lang: Lang::English,
                fell_back: false,
            },
            (Lang::Indonesian, _, Some(id)) => Shown {
                text: id.to_string(),
                lang: Lang::Indonesian,
                fell_back: false,
            },
            (Lang::Indonesian, true, None) => Shown {
                text: format!("{MARK_ENGLISH}{}", self.english),
                lang: Lang::English,
                fell_back: true,
            },
            (Lang::English, false, Some(id)) => Shown {
                text: format!("{MARK_INDONESIAN}{id}"),
                lang: Lang::Indonesian,
                fell_back: true,
            },
            (Lang::English, false, None) => Shown {
                text: NEUTRAL_ENGLISH.to_string(),
                lang: Lang::English,
                fell_back: true,
            },
            (Lang::Indonesian, false, None) => Shown {
                text: NEUTRAL_INDONESIAN.to_string(),
                lang: Lang::Indonesian,
                fell_back: true,
            },
        }
    }
}

/// An INC-2 owner line. Each one is built from the helper that already holds its words.
#[derive(Debug, Clone, Copy)]
pub enum Surface<'a> {
    /// The decision inbox cannot be shown (T-UX-901).
    InboxBlocked(&'a InboxBlock),
    /// The daily view cannot be shown (T-UX-900).
    DayBlocked(&'a DailyBlock),
    /// A P2 approval card cannot be shown (T-UX-901, P2 card).
    CardBlocked(&'a P2Block),
    /// A review expired or could not be updated (T-CT-902).
    ReviewRefused(&'a HoldError),
    /// This role may look but not answer.
    RoleRefused(Role),
    /// New work did not start because of the global pause (T-CT-900).
    PauseBlocked(PauseBlock),
    /// A pause or restart was refused (T-CT-900).
    PauseRefused(&'a PauseError),
    /// An answer to an unsure message was refused.
    AnswerRefused(&'a AnswerError),
    /// The monthly budget could not be changed (T-CT-901).
    BudgetRefused(CapError),
    /// A call was held by the monthly budget (T-CT-901): the card question.
    BudgetHeld(&'a spend_limit::Hold, Option<&'a Budget>),
    /// A run or message went beyond the approved workflow and was stopped (T-CT-014).
    ScopeRefused(&'a ScopeRefusal),
    /// An approval of a workflow was not stored (T-CT-014).
    ScopeApprovalRefused(&'a ScopeError),
    /// The "Explain first" choice label (T-DC-900 builds its data on this label).
    ExplainFirst,
    /// The language could not be saved.
    LanguageRefused(ChoiceError),
}

impl Surface<'_> {
    /// The line in both languages.
    pub fn line(&self) -> Line {
        match *self {
            Surface::InboxBlocked(b) => Line::both("inbox_blocked", |l| b.owner_message(l).into()),
            Surface::DayBlocked(b) => Line::both("day_blocked", |l| b.owner_message(l).into()),
            Surface::CardBlocked(b) => Line::both("card_blocked", |l| b.owner_message(l).into()),
            Surface::ReviewRefused(e) => Line::pair(
                "review_refused",
                e.owner_message(),
                e.owner_message_indonesian(),
            ),
            Surface::RoleRefused(r) => Line::both("role_refused", |l| r.refusal(l).into()),
            Surface::PauseBlocked(b) => Line::both("pause_blocked", |l| b.owner_message(l).into()),
            Surface::PauseRefused(e) => Line::both("pause_refused", |l| e.owner_message(l).into()),
            Surface::AnswerRefused(e) => {
                Line::both("answer_refused", |l| e.owner_message(l).into())
            }
            Surface::BudgetRefused(e) => {
                Line::both("budget_refused", |l| e.owner_message(l).into())
            }
            Surface::BudgetHeld(h, b) => Line::both("budget_held", |l| {
                spend_limit::hold_card(h, b, l)
                    .map(|c| c.question)
                    .unwrap_or_else(|| match l {
                        Lang::English => "This work is on hold. Nothing was spent.".into(),
                        Lang::Indonesian => {
                            "Pekerjaan ini ditahan. Tidak ada uang yang terpakai.".into()
                        }
                    })
            }),
            Surface::ScopeRefused(r) => Line::both("scope_refused", |l| r.owner_message(l).into()),
            Surface::ScopeApprovalRefused(e) => {
                Line::both("scope_approval_refused", |l| e.owner_message(l).into())
            }
            Surface::ExplainFirst => Line::both("explain_first", |l| explain_label(l).into()),
            Surface::LanguageRefused(e) => {
                Line::both("language_refused", |l| e.owner_message(l).into())
            }
        }
    }
}

/// One screen's language: the choice, the lines shown and the fallbacks recorded.
#[derive(Debug, Clone)]
pub struct LanguageDesk {
    current: Current,
    fallbacks: Vec<&'static str>,
}

impl LanguageDesk {
    pub fn new(current: Current) -> LanguageDesk {
        LanguageDesk {
            current,
            fallbacks: vec![],
        }
    }

    /// The language every builder of INC-2 view data should be given for this owner.
    pub fn lang(&self) -> Lang {
        self.current.lang
    }

    pub fn source(&self) -> Source {
        self.current.source
    }

    /// Show a line in the owner's language. A fallback is marked in the text and recorded once.
    pub fn show(&mut self, line: &Line) -> String {
        let shown = line.show(self.current.lang);
        if shown.fell_back && !self.fallbacks.contains(&line.key) {
            self.fallbacks.push(line.key);
        }
        shown.text
    }

    pub fn render(&mut self, surface: &Surface<'_>) -> String {
        self.show(&surface.line())
    }

    /// The keys of lines that fell back, in the order first met. Empty when every line was found.
    pub fn fallbacks(&self) -> &[&'static str] {
        &self.fallbacks
    }

    /// One plain sentence to show once when any line fell back. `None` when nothing did.
    pub fn fallback_notice(&self) -> Option<&'static str> {
        if self.fallbacks.is_empty() {
            return None;
        }
        Some(match self.current.lang {
            Lang::English => "Some text is not translated yet. It is shown with a marker.",
            Lang::Indonesian => {
                "Sebagian teks belum diterjemahkan. Teks itu tampil dengan tanda khusus."
            }
        })
    }
}
