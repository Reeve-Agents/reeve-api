//! T-WF-856: the owner's way out for a hard-blocked draft.
//!
//! A draft that failed its safety checks twice, or was held for the owner, is blocked for good at
//! every exit (T-VF-819). The owner or a manager may release **one** such draft, and only through
//! one decision card ([`release_card`], the P2 shape):
//!
//! | Answer (EN / ID) | What happens | Receipt (on the blocked draft's run) |
//! |---|---|---|
//! | Keep it blocked / Tetap blokir | Stays blocked. This is also what silence means. | `blocked`, ref `owner_keep_blocked` (silence: `owner_silent`) |
//! | Release this one / Lepaskan yang ini | Lifts the block for **this version only**. A written reason is required. The draft must still pass the safety checks again before it can go anywhere. | `exception_raised`, ref `owner_released:r<code of the reason>` |
//! | Explain first / Jelaskan dulu | Nothing changes. The question stays open. | `blocked`, ref `owner_asked_why` |
//!
//! Rules:
//! - Only the owner or a manager may answer ([`Role::may_decide`]).
//! - The answer names the version it was shown, by hash. If that is not the version the card was
//!   raised for, the answer is refused: a release never reaches a different version.
//! - A stale answer (never raised here, or the draft is no longer blocked) and a repeat answer (the
//!   draft was already released, or the same keep answer twice) are refused with a plain reason, and
//!   the refusal is written down too.
//! - The block history stays. Release only adds one receipt; no earlier receipt changes. The reason
//!   is never stored, only a short code of it. No receipt holds the message text.
//! - **Release lifts the hold, it does not skip the checks** (BR-012). The release receipt cuts the
//!   old failure history for that run and that text; the Validator must pass the text again, and
//!   one new failure blocks it again. See [`reeve_verify::record_owner_release`].
//!
//! **Pending questions live in memory only** (BL-004, one process). [`ReleaseDesk`] is lost on a
//! restart. After a restart, call [`ReleaseDesk::raise`] again for every held draft: the ledger
//! remembers a release, so a draft that was released is not raised again, and the same answer is
//! still refused.
//!
//! This module is data and copy only, so any screen can draw it later (decision D-07 is on hold).
//! It does not show the held message: that is the held message card's job
//! ([`crate::held_inbox`]). The same steps fit a rent reminder, an invoice, a bill, a subscription
//! notice or a post. Library only: no network, no clock of its own, no model calls.

use crate::p2_defs::{check, Choice, OnSilence, P2Template, Undo, JARGON};
use crate::role::Role;
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{
    append_checked, verify, Body, GuardError, Ledger, OperationBody, OperationEvent, PiiScanner,
    Store,
};
use reeve_verify::{
    is_blocked, record_owner_release, HeldDraft, Lang, ReleaseError, RELEASE_RAIL,
    RELEASE_REF_PREFIX,
};

/// The name steps use to find this card.
pub const CARD_NAME: &str = "draft_release";
/// The most characters a written reason may have.
pub const MAX_REASON_CHARS: usize = 500;
/// The cost shown on the card: the mock chat is free.
const MOCK_COST: &str = "Rp0";

/// Receipt ref: the owner chose to keep the draft blocked.
pub const REF_KEEP: &str = "owner_keep_blocked";
/// Receipt ref: nobody answered, so the draft stays blocked.
pub const REF_SILENT: &str = "owner_silent";
/// Receipt ref: the owner asked for the explanation.
pub const REF_EXPLAIN: &str = "owner_asked_why";
/// Refusal refs.
pub const REF_WRONG_ROLE: &str = "release_wrong_role";
pub const REF_NOT_WAITING: &str = "release_not_waiting";
pub const REF_REPEAT: &str = "release_repeat";
pub const REF_HASH_MISMATCH: &str = "release_hash_mismatch";
pub const REF_NO_REASON: &str = "release_reason_missing";

/// The three buttons of the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseAnswer {
    KeepBlocked,
    ReleaseThisOne,
    ExplainFirst,
}

impl ReleaseAnswer {
    /// The button label, the same words as the card.
    pub fn label(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (ReleaseAnswer::KeepBlocked, Lang::English) => "Keep it blocked",
            (ReleaseAnswer::ReleaseThisOne, Lang::English) => "Release this one",
            (ReleaseAnswer::ExplainFirst, Lang::English) => "Explain first",
            (ReleaseAnswer::KeepBlocked, Lang::Indonesian) => "Tetap blokir",
            (ReleaseAnswer::ReleaseThisOne, Lang::Indonesian) => "Lepaskan yang ini",
            (ReleaseAnswer::ExplainFirst, Lang::Indonesian) => "Jelaskan dulu",
        }
    }

    /// Read a button label back (either language). `None` for any other text.
    pub fn from_label(label: &str) -> Option<ReleaseAnswer> {
        [
            ReleaseAnswer::KeepBlocked,
            ReleaseAnswer::ReleaseThisOne,
            ReleaseAnswer::ExplainFirst,
        ]
        .into_iter()
        .find(|a| a.label(Lang::English) == label || a.label(Lang::Indonesian) == label)
    }
}

/// One answer from one person to one open question.
#[derive(Debug, Clone, Copy)]
pub struct ReleaseReply<'a> {
    /// The run the blocked draft belongs to.
    pub run_id: &'a str,
    /// The version the person was shown, as its SHA-256 hex.
    pub version_hash: &'a str,
    /// Who answered.
    pub role: Role,
    /// What they chose.
    pub answer: ReleaseAnswer,
    /// The written reason. Required for "release", ignored for the other answers.
    pub reason: Option<&'a str>,
}

/// What an accepted answer did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseOutcome {
    /// The draft stays blocked. The question stays open.
    StillBlocked,
    /// The block is lifted for this version. It must still pass the checks before it goes anywhere.
    Released,
    /// Nothing changed. Show the card's "explain first" text. The question stays open.
    Explained,
}

/// Why an answer was refused. Nothing was released, and nothing changed except the refusal receipt.
#[derive(Debug)]
pub enum ReleaseAnswerError {
    /// Only the owner or a manager may answer.
    WrongRole,
    /// The question is not open here: never raised, lost in a restart, or the draft is not blocked.
    NotWaiting,
    /// The draft was already released, or this keep answer was already given.
    AlreadyAnswered,
    /// The answer was for another version than the card.
    HashMismatch,
    /// "Release" needs a written reason.
    ReasonRequired,
    /// The written reason is longer than [`MAX_REASON_CHARS`].
    ReasonTooLong,
    /// The clock is not available.
    ClockUnavailable,
    /// The ledger chain does not verify.
    LedgerUntrusted,
    /// The receipt could not be written, so nothing changed.
    Receipt(GuardError),
}

impl ReleaseAnswerError {
    /// The plain words for the owner. No ids, hashes or field names.
    pub fn owner_message(&self, lang: Lang) -> &'static str {
        match (self, lang) {
            (ReleaseAnswerError::WrongRole, _) => Role::Viewer.refusal(lang),
            (ReleaseAnswerError::NotWaiting, Lang::English) => {
                "This question is no longer open, so Reeve ignored the answer. Nothing was released."
            }
            (ReleaseAnswerError::NotWaiting, Lang::Indonesian) => {
                "Pertanyaan ini sudah tidak terbuka, jadi Reeve mengabaikan jawabannya. Tidak ada yang dilepas."
            }
            (ReleaseAnswerError::AlreadyAnswered, Lang::English) => {
                "This question was already answered. Reeve kept the first answer and did nothing new."
            }
            (ReleaseAnswerError::AlreadyAnswered, Lang::Indonesian) => {
                "Pertanyaan ini sudah dijawab. Reeve memakai jawaban pertama dan tidak melakukan apa pun lagi."
            }
            (ReleaseAnswerError::HashMismatch, Lang::English) => {
                "This answer was for a different version of the message, so Reeve did nothing. Nothing was released."
            }
            (ReleaseAnswerError::HashMismatch, Lang::Indonesian) => {
                "Jawaban ini untuk versi pesan yang berbeda, jadi Reeve tidak melakukan apa pun. Tidak ada yang dilepas."
            }
            (ReleaseAnswerError::ReasonRequired, Lang::English) => {
                "Please write why you are releasing it. Nothing was released."
            }
            (ReleaseAnswerError::ReasonRequired, Lang::Indonesian) => {
                "Tulis dulu alasan Anda melepasnya. Tidak ada yang dilepas."
            }
            (ReleaseAnswerError::ReasonTooLong, Lang::English) => {
                "Your reason is too long. Please shorten it. Nothing was released."
            }
            (ReleaseAnswerError::ReasonTooLong, Lang::Indonesian) => {
                "Alasan Anda terlalu panjang. Mohon persingkat. Tidak ada yang dilepas."
            }
            (ReleaseAnswerError::ClockUnavailable, Lang::English) => {
                "Reeve could not read the time, so it did nothing. Nothing was released."
            }
            (ReleaseAnswerError::ClockUnavailable, Lang::Indonesian) => {
                "Reeve tidak bisa membaca waktu, jadi tidak melakukan apa pun. Tidak ada yang dilepas."
            }
            (ReleaseAnswerError::LedgerUntrusted, Lang::English) => {
                "Reeve could not trust its own records, so it did nothing. Nothing was released."
            }
            (ReleaseAnswerError::LedgerUntrusted, Lang::Indonesian) => {
                "Reeve tidak bisa memercayai catatannya sendiri, jadi tidak melakukan apa pun. Tidak ada yang dilepas."
            }
            (ReleaseAnswerError::Receipt(_), Lang::English) => {
                "Reeve could not write this down, so nothing changed. Please try again."
            }
            (ReleaseAnswerError::Receipt(_), Lang::Indonesian) => {
                "Reeve tidak bisa mencatat ini, jadi tidak ada yang berubah. Coba lagi."
            }
        }
    }
}

impl std::fmt::Display for ReleaseAnswerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReleaseAnswerError::WrongRole => write!(f, "role may not decide"),
            ReleaseAnswerError::NotWaiting => write!(f, "no open question for this draft"),
            ReleaseAnswerError::AlreadyAnswered => write!(f, "question already answered"),
            ReleaseAnswerError::HashMismatch => write!(f, "answer is for another version"),
            ReleaseAnswerError::ReasonRequired => write!(f, "a written reason is required"),
            ReleaseAnswerError::ReasonTooLong => write!(f, "the written reason is too long"),
            ReleaseAnswerError::ClockUnavailable => write!(f, "clock not available"),
            ReleaseAnswerError::LedgerUntrusted => write!(f, "ledger chain does not verify"),
            ReleaseAnswerError::Receipt(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ReleaseAnswerError {}

/// What [`ReleaseDesk::raise`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Raised {
    /// The question is now open.
    Opened,
    /// It was already open. Nothing changed.
    AlreadyOpen,
}

#[derive(Debug)]
struct Pending {
    run_id: String,
    hash: String,
    /// The owner already said "keep it blocked". Saying it again is a repeat.
    keeping: bool,
}

/// The open "release this blocked draft?" questions, in memory only (BL-004, one process).
#[derive(Debug, Default)]
pub struct ReleaseDesk {
    open: Vec<Pending>,
}

fn is_hex_hash(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

impl ReleaseDesk {
    pub fn new() -> ReleaseDesk {
        ReleaseDesk::default()
    }

    /// Run ids of the questions waiting for an answer.
    pub fn open_runs(&self) -> Vec<&str> {
        self.open.iter().map(|p| p.run_id.as_str()).collect()
    }

    /// Open the question for one held draft. Refused when the ledger says the draft is not blocked.
    /// Safe to call again after a restart. The text of the draft is never copied.
    pub fn raise<S: Store>(
        &mut self,
        ledger: &Ledger<S>,
        held: &HeldDraft,
    ) -> Result<Raised, ReleaseAnswerError> {
        match is_blocked(ledger, &held.run_id, &held.hash) {
            Ok(true) => {}
            Ok(false) => return Err(ReleaseAnswerError::NotWaiting),
            Err(_) => return Err(ReleaseAnswerError::LedgerUntrusted),
        }
        if self
            .open
            .iter()
            .any(|p| p.run_id == held.run_id && p.hash == held.hash)
        {
            return Ok(Raised::AlreadyOpen);
        }
        self.open.push(Pending {
            run_id: held.run_id.clone(),
            hash: held.hash.clone(),
            keeping: false,
        });
        Ok(Raised::Opened)
    }

    fn close(&mut self, run_id: &str) {
        self.open.retain(|p| p.run_id != run_id);
    }

    /// Write one receipt on a run's draft. Best effort for refusals.
    fn note<S: Store>(
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: u64,
        run_id: &str,
        hash: &str,
        event: OperationEvent,
        r#ref: &str,
    ) -> Result<(), GuardError> {
        let body = Body::Operation(OperationBody {
            at: wib_timestamp(now as i64),
            operation_id: run_id.into(),
            rail: RELEASE_RAIL.into(),
            event,
            tenant: None,
            amount: None,
            r#ref: Some(r#ref.into()),
            channel: None,
            receipt_hash: hash.into(),
            recipe_version_hash: None,
        });
        append_checked(ledger, scanner, &body).map(|_| ())
    }

    fn refuse<S: Store>(
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: u64,
        run_id: &str,
        hash: &str,
        why: &str,
        error: ReleaseAnswerError,
    ) -> ReleaseAnswerError {
        let _ = Self::note(
            ledger,
            scanner,
            now,
            run_id,
            hash,
            OperationEvent::Blocked,
            why,
        );
        error
    }

    /// Nobody answered in time: the draft stays blocked, and a receipt says so. The question stays
    /// open, so Reeve asks again at the next check. Nothing is released.
    pub fn on_silence<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        run_id: &str,
    ) -> Result<(), ReleaseAnswerError> {
        let now = now.ok_or(ReleaseAnswerError::ClockUnavailable)?;
        let hash = self
            .open
            .iter()
            .find(|p| p.run_id == run_id)
            .map(|p| p.hash.clone())
            .ok_or(ReleaseAnswerError::NotWaiting)?;
        Self::note(
            ledger,
            scanner,
            now,
            run_id,
            &hash,
            OperationEvent::Blocked,
            REF_SILENT,
        )
        .map_err(ReleaseAnswerError::Receipt)
    }

    /// Apply the owner's answer. Order of checks: the clock, the role, the chain, whether the
    /// question is open (a repeat or a stale answer), the version, then the answer itself. A
    /// refusal changes nothing but its own receipt.
    pub fn answer<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        reply: ReleaseReply<'_>,
    ) -> Result<ReleaseOutcome, ReleaseAnswerError> {
        let ReleaseReply {
            run_id,
            version_hash,
            role,
            answer,
            reason,
        } = reply;
        let now = now.ok_or(ReleaseAnswerError::ClockUnavailable)?;
        let pending = self
            .open
            .iter()
            .find(|p| p.run_id == run_id)
            .map(|p| (p.hash.clone(), p.keeping));
        if !role.may_decide() {
            if let Some((hash, _)) = &pending {
                return Err(Self::refuse(
                    ledger,
                    scanner,
                    now,
                    run_id,
                    hash,
                    REF_WRONG_ROLE,
                    ReleaseAnswerError::WrongRole,
                ));
            }
            return Err(ReleaseAnswerError::WrongRole);
        }
        let entries = ledger
            .store()
            .entries()
            .map_err(|_| ReleaseAnswerError::LedgerUntrusted)?;
        verify(&entries).map_err(|_| ReleaseAnswerError::LedgerUntrusted)?;

        let Some((hash, keeping)) = pending else {
            // Not open here. A release for this exact version in the ledger makes it a repeat.
            if is_hex_hash(version_hash) && released_before(&entries, run_id, version_hash) {
                return Err(Self::refuse(
                    ledger,
                    scanner,
                    now,
                    run_id,
                    version_hash,
                    REF_REPEAT,
                    ReleaseAnswerError::AlreadyAnswered,
                ));
            }
            return Err(ReleaseAnswerError::NotWaiting);
        };
        if hash != version_hash {
            return Err(Self::refuse(
                ledger,
                scanner,
                now,
                run_id,
                &hash,
                REF_HASH_MISMATCH,
                ReleaseAnswerError::HashMismatch,
            ));
        }
        match is_blocked(ledger, run_id, &hash) {
            Ok(true) => {}
            Ok(false) => {
                self.close(run_id);
                let (why, error) = if released_before(&entries, run_id, &hash) {
                    (REF_REPEAT, ReleaseAnswerError::AlreadyAnswered)
                } else {
                    (REF_NOT_WAITING, ReleaseAnswerError::NotWaiting)
                };
                return Err(Self::refuse(
                    ledger, scanner, now, run_id, &hash, why, error,
                ));
            }
            Err(_) => return Err(ReleaseAnswerError::LedgerUntrusted),
        }
        match answer {
            ReleaseAnswer::KeepBlocked => {
                if keeping {
                    return Err(Self::refuse(
                        ledger,
                        scanner,
                        now,
                        run_id,
                        &hash,
                        REF_REPEAT,
                        ReleaseAnswerError::AlreadyAnswered,
                    ));
                }
                Self::note(
                    ledger,
                    scanner,
                    now,
                    run_id,
                    &hash,
                    OperationEvent::Blocked,
                    REF_KEEP,
                )
                .map_err(ReleaseAnswerError::Receipt)?;
                if let Some(p) = self.open.iter_mut().find(|p| p.run_id == run_id) {
                    p.keeping = true;
                }
                Ok(ReleaseOutcome::StillBlocked)
            }
            ReleaseAnswer::ExplainFirst => {
                Self::note(
                    ledger,
                    scanner,
                    now,
                    run_id,
                    &hash,
                    OperationEvent::Blocked,
                    REF_EXPLAIN,
                )
                .map_err(ReleaseAnswerError::Receipt)?;
                Ok(ReleaseOutcome::Explained)
            }
            ReleaseAnswer::ReleaseThisOne => {
                let reason = reason.map(str::trim).unwrap_or("");
                if reason.is_empty() {
                    return Err(Self::refuse(
                        ledger,
                        scanner,
                        now,
                        run_id,
                        &hash,
                        REF_NO_REASON,
                        ReleaseAnswerError::ReasonRequired,
                    ));
                }
                if reason.chars().count() > MAX_REASON_CHARS {
                    return Err(Self::refuse(
                        ledger,
                        scanner,
                        now,
                        run_id,
                        &hash,
                        REF_NO_REASON,
                        ReleaseAnswerError::ReasonTooLong,
                    ));
                }
                record_owner_release(
                    ledger,
                    scanner,
                    &wib_timestamp(now as i64),
                    run_id,
                    &hash,
                    reason,
                )
                .map_err(|e| match e {
                    ReleaseError::NotBlocked => ReleaseAnswerError::NotWaiting,
                    ReleaseError::LedgerUntrusted => ReleaseAnswerError::LedgerUntrusted,
                    ReleaseError::Guard(g) => ReleaseAnswerError::Receipt(g),
                })?;
                self.close(run_id);
                Ok(ReleaseOutcome::Released)
            }
        }
    }
}

/// True when the ledger holds an owner release receipt for this run and this exact version.
fn released_before(entries: &[reeve_receipts::Entry], run_id: &str, hash: &str) -> bool {
    entries.iter().any(|e| {
        let f = e.fields();
        let text_of = |k: &str| f.get(k).and_then(|v| v.as_str());
        text_of("kind") == Some("operation")
            && text_of("rail") == Some(RELEASE_RAIL)
            && text_of("operation_id") == Some(run_id)
            && text_of("receipt_hash") == Some(hash)
            && text_of("ref").is_some_and(|r| r.starts_with(RELEASE_REF_PREFIX))
    })
}

fn choice(label: &str, recommended: bool) -> Choice {
    Choice {
        label: label.to_string(),
        recommended,
    }
}

/// The P2 card "Let this blocked message be checked again?". Default on silence: stays blocked.
pub fn release_card(lang: Lang) -> P2Template {
    match lang {
        Lang::English => P2Template {
            name: CARD_NAME.to_string(),
            question: "Let this blocked message be checked again?".to_string(),
            choices: vec![
                choice("Keep it blocked", true),
                choice("Release this one", false),
                choice("Explain first", false),
            ],
            reason: "The message broke Reeve's safety checks twice, so keeping it blocked is the safest answer.".to_string(),
            impact: "If you release it, Reeve checks this exact message again, and it can only go out if it passes. If you keep it blocked, nothing goes out.".to_string(),
            risk: "Only this version is released. If you change one word, it is a new message. It can still fail the checks and be blocked again. Your reason is saved and the block history stays.".to_string(),
            cost: format!("{MOCK_COST}. This is practice mode, nothing really goes out."),
            explain_first: "Reeve blocks a message that fails its checks twice, so a wrong amount or promise never reaches a person. Releasing is your call, but you must write why, and Reeve still checks the message again before anything goes out.".to_string(),
            on_silence: OnSilence::Wait,
            silence_after: "It stays blocked, and Reeve asks again at the next check".to_string(),
            undo: Undo::No,
        },
        Lang::Indonesian => P2Template {
            name: CARD_NAME.to_string(),
            question: "Izinkan pesan yang diblokir ini diperiksa lagi?".to_string(),
            choices: vec![
                choice("Tetap blokir", true),
                choice("Lepaskan yang ini", false),
                choice("Jelaskan dulu", false),
            ],
            reason: "Pesan ini dua kali melanggar pemeriksaan keamanan Reeve, jadi tetap memblokirnya adalah pilihan paling aman.".to_string(),
            impact: "Jika dilepas, Reeve memeriksa pesan yang persis sama ini lagi, dan baru bisa terkirim jika lolos. Jika tetap diblokir, tidak ada yang terkirim.".to_string(),
            risk: "Hanya versi ini yang dilepas. Jika Anda mengubah satu kata, itu pesan baru. Pesan masih bisa gagal diperiksa dan diblokir lagi. Alasan Anda disimpan dan riwayat blokirnya tetap ada.".to_string(),
            cost: format!("{MOCK_COST}. Ini mode latihan, tidak ada yang benar-benar terkirim."),
            explain_first: "Reeve memblokir pesan yang dua kali gagal pemeriksaan, supaya jumlah atau janji yang salah tidak sampai ke orang. Melepasnya adalah keputusan Anda, tetapi Anda harus menulis alasannya, dan Reeve tetap memeriksa pesan lagi sebelum ada yang terkirim.".to_string(),
            on_silence: OnSilence::Wait,
            silence_after: "Tetap diblokir, dan Reeve bertanya lagi saat pemeriksaan berikutnya".to_string(),
            undo: Undo::No,
        },
    }
}

/// Words that belong to the machine, not the owner.
const INTERNAL: [&str; 8] = [
    "ledger",
    "receipt",
    "outbox",
    "hash",
    "validator",
    "held_for_owner",
    "run_id",
    "sha",
];

/// Problems with the release card, in plain words. Empty means valid in this language.
pub fn check_release_card(t: &P2Template, lang: Lang) -> Vec<String> {
    let mut bad = check(t);
    let explain = match lang {
        Lang::English => "Explain first",
        Lang::Indonesian => "Jelaskan dulu",
    };
    if !t.choices.iter().any(|c| c.label == explain) {
        bad.push("the card must offer explain first".to_string());
    }
    if t.choices
        .iter()
        .any(|c| c.recommended && c.label == explain)
    {
        bad.push("explain first must never be the recommendation".to_string());
    }
    if t.on_silence != OnSilence::Wait {
        bad.push("silence must keep the draft blocked, never release it".to_string());
    }
    let keep = ReleaseAnswer::KeepBlocked.label(lang);
    if !t.choices.iter().any(|c| c.recommended && c.label == keep) {
        bad.push("the recommendation must be to keep it blocked".to_string());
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
    for w in INTERNAL.iter().chain(JARGON.iter()) {
        if all
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .any(|x| x == *w)
        {
            bad.push(format!("technical word: {w}"));
        }
    }
    bad
}
