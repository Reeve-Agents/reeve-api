//! The "Keep it simple, or drop it?" card (T-DC-802, BP-12.1.4.3, F-DC-01, F-AG-02).
//!
//! When Reeve has tried three times to build something and its own checks stopped it every time
//! (`reeve_verify::repair`, [`reeve_verify::MAX_ROUNDS`]), no fourth automated try runs. The owner
//! decides, with one P2 decision message: simplify the request, pause it for later, or drop it. An
//! "Explain first" button is always there and is never the recommendation.
//!
//! Silence is the safe default: nothing changes, the version that is live now (if any) stays as it
//! is, and the card is asked again. A request that is waiting for this answer is in
//! [`Status::OwnerDecision`], and nothing in this module moves it anywhere: only an approved,
//! audited version can go live (`Request::activate`), so no half-built rule can go live because
//! time passed.
//!
//! Data and copy only, in English and Indonesian, so any screen can draw it later (decision D-07 is
//! still open). No clock, no network, no model.

use crate::p2_defs::{check, Choice, OnSilence, P2Template, Undo, JARGON};
use reeve_verify::{Lang, Request, Status};

/// The name steps use to find this card.
pub const CARD_NAME: &str = "fix_cap_reached";
/// Words an owner should never read on this card, in either language.
const INTERNAL: [&str; 7] = [
    "audit", "builder", "hash", "ledger", "receipt", "sandbox", "agent",
];

/// The answers the owner can give.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeepSimpleAnswer {
    /// Ask for less (fewer steps, one case at a time) and try once more.
    Simplify,
    /// Leave it for now. Nothing runs and nothing is lost.
    PauseForLater,
    /// Stop working on this request.
    Drop,
    /// Show a plain explanation first, then ask again.
    ExplainFirst,
}

/// Every answer, in the order the buttons appear.
pub const ANSWERS: [KeepSimpleAnswer; 4] = [
    KeepSimpleAnswer::Simplify,
    KeepSimpleAnswer::PauseForLater,
    KeepSimpleAnswer::Drop,
    KeepSimpleAnswer::ExplainFirst,
];

impl KeepSimpleAnswer {
    /// The button label.
    pub fn label(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (KeepSimpleAnswer::Simplify, Lang::English) => "Simplify it",
            (KeepSimpleAnswer::Simplify, Lang::Indonesian) => "Sederhanakan",
            (KeepSimpleAnswer::PauseForLater, Lang::English) => "Pause for later",
            (KeepSimpleAnswer::PauseForLater, Lang::Indonesian) => "Tunda dulu",
            (KeepSimpleAnswer::Drop, Lang::English) => "Drop it",
            (KeepSimpleAnswer::Drop, Lang::Indonesian) => "Batalkan",
            (KeepSimpleAnswer::ExplainFirst, Lang::English) => "Explain first",
            (KeepSimpleAnswer::ExplainFirst, Lang::Indonesian) => "Jelaskan dulu",
        }
    }
}

/// What an answer (or silence) leads to. None of them puts anything live.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    /// Start a new, smaller request. It goes through the same checks and the owner's approval.
    StartSimplerRequest,
    /// Keep the request on hold. Nothing runs.
    Pause,
    /// Stop working on the request.
    Drop,
    /// Keep the old version and do nothing, then ask again at the next check. This is what
    /// silence and "Explain first" lead to.
    KeepOldAndAskAgain,
}

impl Resolution {
    /// Always false: no answer to this card makes a rule go live. The new request that
    /// [`Resolution::StartSimplerRequest`] opens must still pass the checks and be approved.
    pub fn goes_live(self) -> bool {
        false
    }
}

/// Where an answer leads. `None` is silence.
pub fn resolve(answer: Option<KeepSimpleAnswer>) -> Resolution {
    match answer {
        Some(KeepSimpleAnswer::Simplify) => Resolution::StartSimplerRequest,
        Some(KeepSimpleAnswer::PauseForLater) => Resolution::Pause,
        Some(KeepSimpleAnswer::Drop) => Resolution::Drop,
        Some(KeepSimpleAnswer::ExplainFirst) | None => Resolution::KeepOldAndAskAgain,
    }
}

/// What the owner sees when the fix limit is reached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeepSimpleCard {
    pub lang: Lang,
    pub template: P2Template,
}

impl KeepSimpleCard {
    /// What happens when the owner says nothing.
    pub fn on_silence(&self) -> Resolution {
        resolve(None)
    }
}

fn choice(answer: KeepSimpleAnswer, lang: Lang, recommended: bool) -> Choice {
    Choice {
        label: answer.label(lang).to_string(),
        recommended,
    }
}

/// Build the card. `subject` is the owner's own noun, for example "the invoice reminders" or
/// "the weekly post".
pub fn keep_simple_card(lang: Lang, subject: &str) -> KeepSimpleCard {
    let choices = ANSWERS
        .iter()
        .map(|a| choice(*a, lang, *a == KeepSimpleAnswer::Simplify))
        .collect();
    let template = match lang {
        Lang::English => P2Template {
            name: CARD_NAME.to_string(),
            question: "Keep it simple, or drop it?".to_string(),
            choices,
            reason: "A smaller version has the best chance of passing, and you approve it before anything runs.".to_string(),
            impact: format!("Simplify: Reeve builds a smaller version of {subject} for you to check. Pause: nothing changes now. Drop: Reeve stops working on {subject}."),
            risk: "A smaller version does less. Nothing goes live until you approve it, and what runs today stays as it is.".to_string(),
            cost: "Simplify: one more try, counted in your monthly limit. Pause and drop: free.".to_string(),
            explain_first: format!("Reeve tried to build {subject} three times and its own checks stopped it every time, so none of it is live. Simplifying means asking for less, for example fewer steps or one case at a time."),
            on_silence: OnSilence::Wait,
            silence_after: "48 hours, then Reeve asks again".to_string(),
            undo: Undo::Minutes(60),
        },
        Lang::Indonesian => P2Template {
            name: CARD_NAME.to_string(),
            question: "Sederhanakan saja, atau batalkan?".to_string(),
            choices,
            reason: "Versi yang lebih kecil paling mungkin lolos pemeriksaan, dan Anda menyetujuinya dulu sebelum apa pun berjalan.".to_string(),
            impact: format!("Sederhanakan: Reeve membuat versi {subject} yang lebih kecil untuk Anda periksa. Tunda: tidak ada yang berubah sekarang. Batalkan: Reeve berhenti mengerjakan {subject}."),
            risk: "Versi yang lebih kecil mengerjakan lebih sedikit. Tidak ada yang berjalan sebelum Anda setuju, dan yang berjalan hari ini tetap seperti sekarang.".to_string(),
            cost: "Sederhanakan: satu percobaan lagi, masuk batas bulanan Anda. Tunda dan batalkan: gratis.".to_string(),
            explain_first: format!("Reeve sudah mencoba membuat {subject} tiga kali dan pemeriksaannya sendiri menghentikannya setiap kali, jadi belum ada yang berjalan. Menyederhanakan berarti meminta lebih sedikit, misalnya langkah lebih sedikit atau satu kasus dulu."),
            on_silence: OnSilence::Wait,
            silence_after: "48 jam, lalu Reeve bertanya lagi".to_string(),
            undo: Undo::Minutes(60),
        },
    };
    KeepSimpleCard { lang, template }
}

/// The card for a request, or `None` when the request is not waiting for the owner. Only a request
/// that used all its rounds ([`Status::OwnerDecision`]) gets it.
pub fn for_request(request: &Request, lang: Lang, subject: &str) -> Option<KeepSimpleCard> {
    (request.status() == Status::OwnerDecision).then(|| keep_simple_card(lang, subject))
}

/// Problems with a card, in plain words. Empty means it is valid. The Auditor expects this to be
/// empty for the card in both languages.
pub fn check_card(card: &KeepSimpleCard) -> Vec<String> {
    let t = &card.template;
    let mut bad = check(t);
    let want = ANSWERS.map(|a| a.label(card.lang));
    let labels: Vec<&str> = t.choices.iter().map(|c| c.label.as_str()).collect();
    if labels != want {
        bad.push("the options must be simplify, pause, drop, explain first".to_string());
    }
    if t.choices
        .iter()
        .any(|c| c.recommended && c.label == KeepSimpleAnswer::ExplainFirst.label(card.lang))
    {
        bad.push("explain first must never be the recommendation".to_string());
    }
    if t.on_silence != OnSilence::Wait {
        bad.push("silence must keep the old version and do nothing".to_string());
    }
    let all = [
        &t.question,
        &t.reason,
        &t.impact,
        &t.risk,
        &t.cost,
        &t.explain_first,
        &t.silence_after,
    ]
    .map(|s| s.to_lowercase())
    .join(" ");
    let words: Vec<&str> = all.split(|c: char| !c.is_alphanumeric()).collect();
    for w in INTERNAL.iter().chain(JARGON.iter()) {
        if words.contains(w) {
            bad.push(format!("internal or technical word: {w}"));
        }
    }
    bad
}
