//! "Is this what you want?" (T-DC-801, BP-11.1.3.3, F-DC-01, F-AG-02, F-VF-03).
//!
//! Before a finished draft goes on to the approval card, the owner confirms in one P2 card that it
//! is what they meant. This module keeps that step safe:
//!
//! - **Confirming locks the target.** [`ConfirmBook::confirm`] locks the exact rulebook and version
//!   the card was about. Only a locked target may go on ([`ConfirmBook::may_proceed`]).
//! - **Declining or silence does nothing.** A "No" and a timeout both leave nothing scheduled and
//!   nothing sent. The draft stays unused. At 23h59m59s the card is still open, at 24h00m00s the
//!   timeout is written down ([`ConfirmBook::sweep`]).
//! - **A receipt for every answer.** Confirm, decline and timeout each write one receipt, and a
//!   timeout is written once however often the sweep runs. If the receipt cannot be saved, the
//!   answer is not taken and the card stays as it was.
//! - **Confirming is not approving.** The receipt is a decision receipt, never an approval. Only
//!   the owner's passkey approval (`approval_hold`) lets anything run.
//!
//! Time is passed in as Unix seconds (`None` when the clock is not available), so tests use a fake
//! clock. Data and copy only, in English and Indonesian: no screen framework (decision D-07 is
//! still open), no network, no model.

use crate::p2_defs::{check, Choice, OnSilence, P2Template, Undo, JARGON};
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{append_checked, sha256_hex, Body, DecisionBody, Ledger, PiiScanner, Store};
use reeve_verify::Lang;

/// The owner has 24 hours to answer, the same as the approval deadline.
pub const CONFIRM_SECS: u64 = 86_400;
/// The name steps use to find this card.
pub const CARD_NAME: &str = "confirm_target";
/// Who wrote the receipt. The owner's own answers and the timeout are told apart by `action`.
const WRITER: &str = "owner-confirmation";
const ACTION_CLASS: &str = "confirmation";
/// Words an owner should never read on this card, in either language.
const INTERNAL: [&str; 7] = [
    "audit", "builder", "hash", "ledger", "receipt", "sandbox", "agent",
];

/// The `action` written in the confirmation receipt.
pub const CONFIRMED: &str = "confirmed";
pub const DECLINED: &str = "declined";
pub const TIMED_OUT: &str = "timed_out";

/// What the owner is asked to confirm: one exact version of one rulebook.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub rulebook_id: String,
    pub version_hash: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Waiting for the owner. Nothing is scheduled.
    Open,
    /// The owner said yes. The target is locked and may go on to the approval card.
    Locked,
    /// The owner said no. Nothing is scheduled.
    Declined,
    /// 24 hours passed. Nothing is scheduled.
    TimedOut,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Confirmation {
    pub target: Target,
    pub asked_at: u64,
    pub deadline: u64,
    pub state: State,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfirmError {
    /// No clock: nothing changes.
    ClockUnavailable,
    /// This version is already waiting or answered.
    AlreadyAsked,
    /// There is no card for this version.
    Unknown,
    /// The card was answered already. The first answer stands.
    AlreadyAnswered(State),
    /// The 24 hours had passed, so the answer is a timeout and nothing is scheduled.
    Expired,
    /// The receipt could not be saved or the ledger could not be read, so nothing changed.
    Receipt,
}

impl ConfirmError {
    /// What the owner reads, in plain words.
    pub fn owner_message(&self, lang: Lang) -> &'static str {
        match (self, lang) {
            (ConfirmError::Expired, Lang::English) => {
                "This question timed out, so nothing was scheduled. Reeve can ask again."
            }
            (ConfirmError::Expired, Lang::Indonesian) => {
                "Pertanyaan ini sudah lewat waktu, jadi tidak ada yang dijadwalkan. Reeve bisa bertanya lagi."
            }
            (ConfirmError::AlreadyAnswered(_), Lang::English) => {
                "You already answered this. Your first answer stands."
            }
            (ConfirmError::AlreadyAnswered(_), Lang::Indonesian) => {
                "Anda sudah menjawab ini. Jawaban pertama Anda yang berlaku."
            }
            (_, Lang::English) => "Nothing changed. Please try again in a moment.",
            (_, Lang::Indonesian) => "Tidak ada yang berubah. Coba lagi sebentar lagi.",
        }
    }
}

fn explain_label(lang: Lang) -> &'static str {
    match lang {
        Lang::English => "Explain first",
        Lang::Indonesian => "Jelaskan dulu",
    }
}

fn at(secs: u64) -> String {
    wib_timestamp(secs as i64)
}

/// The confirmation cards, in memory. The receipts are the record that survives a restart.
#[derive(Debug, Default)]
pub struct ConfirmBook {
    items: Vec<Confirmation>,
}

impl ConfirmBook {
    pub fn new() -> Self {
        ConfirmBook::default()
    }

    pub fn get(&self, version_hash: &str) -> Option<&Confirmation> {
        self.items
            .iter()
            .find(|c| c.target.version_hash == version_hash)
    }

    /// Ask. The card is open for [`CONFIRM_SECS`]. Nothing is scheduled.
    pub fn ask(&mut self, target: Target, now: Option<u64>) -> Result<(), ConfirmError> {
        let now = now.ok_or(ConfirmError::ClockUnavailable)?;
        if self.get(&target.version_hash).is_some() {
            return Err(ConfirmError::AlreadyAsked);
        }
        self.items.push(Confirmation {
            target,
            asked_at: now,
            deadline: now + CONFIRM_SECS,
            state: State::Open,
        });
        Ok(())
    }

    /// May this version go on to the approval card? Only when the owner confirmed it.
    pub fn may_proceed(&self, version_hash: &str) -> bool {
        matches!(self.get(version_hash), Some(c) if c.state == State::Locked)
    }

    /// The locked target of a rulebook, if the owner confirmed one.
    pub fn locked(&self, rulebook_id: &str) -> Option<&Target> {
        self.items
            .iter()
            .find(|c| c.state == State::Locked && c.target.rulebook_id == rulebook_id)
            .map(|c| &c.target)
    }

    /// The owner said yes: lock the target and write the receipt.
    pub fn confirm<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        version_hash: &str,
        now: Option<u64>,
    ) -> Result<(), ConfirmError> {
        self.answer(ledger, scanner, version_hash, now, State::Locked)
    }

    /// The owner said no: nothing is scheduled, and a receipt says so.
    pub fn decline<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        version_hash: &str,
        now: Option<u64>,
    ) -> Result<(), ConfirmError> {
        self.answer(ledger, scanner, version_hash, now, State::Declined)
    }

    fn answer<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        version_hash: &str,
        now: Option<u64>,
        to: State,
    ) -> Result<(), ConfirmError> {
        let now = now.ok_or(ConfirmError::ClockUnavailable)?;
        let i = self.index(version_hash)?;
        let c = &self.items[i];
        if c.state != State::Open {
            return Err(ConfirmError::AlreadyAnswered(c.state));
        }
        if now >= c.deadline {
            // Too late: the answer is a timeout, and nothing is scheduled.
            self.time_out(ledger, scanner, i, now)?;
            return Err(ConfirmError::Expired);
        }
        let action = if to == State::Locked {
            CONFIRMED
        } else {
            DECLINED
        };
        receipt(ledger, scanner, &self.items[i].target, now, action)?;
        self.items[i].state = to;
        Ok(())
    }

    /// Time out every open card whose 24 hours have passed. Returns the versions timed out by this
    /// call. Running it again changes nothing and writes nothing.
    pub fn sweep<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
    ) -> Result<Vec<String>, ConfirmError> {
        let now = now.ok_or(ConfirmError::ClockUnavailable)?;
        let due: Vec<usize> = (0..self.items.len())
            .filter(|i| self.items[*i].state == State::Open && now >= self.items[*i].deadline)
            .collect();
        let mut out = Vec::new();
        for i in due {
            self.time_out(ledger, scanner, i, now)?;
            out.push(self.items[i].target.version_hash.clone());
        }
        Ok(out)
    }

    fn time_out<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        i: usize,
        now: u64,
    ) -> Result<(), ConfirmError> {
        receipt(ledger, scanner, &self.items[i].target, now, TIMED_OUT)?;
        self.items[i].state = State::TimedOut;
        Ok(())
    }

    fn index(&self, version_hash: &str) -> Result<usize, ConfirmError> {
        self.items
            .iter()
            .position(|c| c.target.version_hash == version_hash)
            .ok_or(ConfirmError::Unknown)
    }
}

/// One decision receipt. It carries the version (as a digest) and the rulebook, never free text.
fn receipt<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    target: &Target,
    now: u64,
    action: &str,
) -> Result<(), ConfirmError> {
    append_checked(
        ledger,
        scanner,
        &Body::Decision(DecisionBody {
            at: at(now),
            workspace: "owner".to_string(),
            run_id: format!(
                "confirm-{}",
                &sha256_hex(target.version_hash.as_bytes())[..12]
            ),
            agent: WRITER.to_string(),
            conversation_id: target.rulebook_id.clone(),
            trace_hash: target.version_hash.clone(),
            action: Some(action.to_string()),
            action_class: Some(ACTION_CLASS.to_string()),
            subject: None,
        }),
    )
    .map(|_| ())
    .map_err(|_| ConfirmError::Receipt)
}

/// The buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Yes,
    No,
    ExplainFirst,
}

impl Answer {
    pub fn label(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Answer::Yes, Lang::English) => "Yes, that is right",
            (Answer::Yes, Lang::Indonesian) => "Ya, benar",
            (Answer::No, Lang::English) => "No, leave it",
            (Answer::No, Lang::Indonesian) => "Tidak, biarkan",
            (Answer::ExplainFirst, lang) => explain_label(lang),
        }
    }
}

/// What the owner sees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmCard {
    pub lang: Lang,
    pub target: Target,
    /// What the draft does, in plain words (see the plain-word summary of a version).
    pub summary: String,
    pub template: P2Template,
}

/// Build the card. `summary` is the plain-word description of what the draft does.
pub fn confirm_card(lang: Lang, target: &Target, summary: &str) -> ConfirmCard {
    let choice = |a: Answer, recommended: bool| Choice {
        label: a.label(lang).to_string(),
        recommended,
    };
    let choices = vec![
        choice(Answer::Yes, true),
        choice(Answer::No, false),
        choice(Answer::ExplainFirst, false),
    ];
    let template = match lang {
        Lang::English => P2Template {
            name: CARD_NAME.to_string(),
            question: "Is this what you want?".to_string(),
            choices,
            reason: "The draft was written from what you asked for. Saying yes only moves it to your final approval.".to_string(),
            impact: "Yes: this exact draft is kept for your final approval. No: nothing is scheduled and the draft stays unused.".to_string(),
            risk: "If it is not what you meant, say no. Nothing runs or is sent until you approve it with your passkey.".to_string(),
            cost: "Free. This question does not use your monthly limit.".to_string(),
            explain_first: "Reeve wrote this draft from your request and its own checks passed. This question makes sure it matches what you meant before you are asked to approve it.".to_string(),
            on_silence: OnSilence::Skip,
            silence_after: "24 hours, then nothing is scheduled and the draft stays unused".to_string(),
            undo: Undo::No,
        },
        Lang::Indonesian => P2Template {
            name: CARD_NAME.to_string(),
            question: "Apakah ini yang Anda inginkan?".to_string(),
            choices,
            reason: "Draf ini ditulis dari permintaan Anda. Menjawab ya hanya memindahkannya ke persetujuan akhir Anda.".to_string(),
            impact: "Ya: draf yang persis ini disimpan untuk persetujuan akhir Anda. Tidak: tidak ada yang dijadwalkan dan draf tidak dipakai.".to_string(),
            risk: "Jika bukan yang Anda maksud, jawab tidak. Tidak ada yang berjalan atau terkirim sebelum Anda menyetujuinya dengan passkey.".to_string(),
            cost: "Gratis. Pertanyaan ini tidak memakai batas bulanan Anda.".to_string(),
            explain_first: "Reeve menulis draf ini dari permintaan Anda dan pemeriksaannya sendiri sudah lolos. Pertanyaan ini memastikan isinya sesuai maksud Anda sebelum Anda diminta menyetujui.".to_string(),
            on_silence: OnSilence::Skip,
            silence_after: "24 jam, lalu tidak ada yang dijadwalkan dan draf tidak dipakai".to_string(),
            undo: Undo::No,
        },
    };
    ConfirmCard {
        lang,
        target: target.clone(),
        summary: summary.to_string(),
        template,
    }
}

/// Problems with a card, in plain words. Empty means it is valid.
pub fn check_card(card: &ConfirmCard) -> Vec<String> {
    let t = &card.template;
    let mut bad = check(t);
    let want = [Answer::Yes, Answer::No, Answer::ExplainFirst].map(|a| a.label(card.lang));
    let labels: Vec<&str> = t.choices.iter().map(|c| c.label.as_str()).collect();
    if labels != want {
        bad.push("the buttons must be yes, no, explain first".to_string());
    }
    if t.choices
        .iter()
        .any(|c| c.recommended && c.label == explain_label(card.lang))
    {
        bad.push("explain first must never be the recommendation".to_string());
    }
    if t.on_silence != OnSilence::Skip {
        bad.push("silence must do nothing and schedule nothing".to_string());
    }
    if card.summary.trim().is_empty() {
        bad.push("the card must say what the draft does".to_string());
    }
    if card.target.rulebook_id.is_empty() || card.target.version_hash.is_empty() {
        bad.push("the card must name the exact version".to_string());
    }
    let all = [
        &card.summary,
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
