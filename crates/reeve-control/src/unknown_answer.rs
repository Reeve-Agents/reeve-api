//! T-WF-855: the owner's answer to the "not sure it went out" card.
//!
//! When a send gets no answer, the message is `unknown` and the owner sees one card
//! ([`crate::send_record::unknown_card`]). This module handles the reply:
//!
//! | Answer (EN / ID) | What happens | Receipt (on the unsure send) |
//! |---|---|---|
//! | Hold it / Tahan dulu | The message stays closed. This is also what silence means. | `exception_raised`, ref `owner_hold` (silence: `owner_silent`) |
//! | It was sent / Sudah terkirim | Recorded as sent. **No resend, no connector call.** | `message_sent_by_owner`, ref `owner_said_sent` |
//! | Send it again / Kirim lagi | Exactly **one** new try, under a **new** key. It waits out the usual undo window. | `exception_raised`, ref `resend_as:<new key>`; the new `outbox_staged` receipt says `resend_of:<old key>` |
//! | Explain first / Jelaskan dulu | Nothing changes. The question stays open. | `exception_raised`, ref `owner_asked_why` |
//!
//! Only the owner or a manager may answer ([`Role::may_decide`]). A stale answer (the question was
//! never raised here, or the ledger says it is no longer unsure) and a repeat answer (one that was
//! already settled) are refused with a plain reason, and the refusal is written down too.
//! Every answer writes a receipt. No receipt holds the message text.
//!
//! **Pending answers live in memory only** (BL-004, one process). [`UnknownDesk`] is lost on a
//! restart. After a restart, run [`crate::send_record::recover`] and call [`UnknownDesk::raise`]
//! again for each key in `already_unknown` and for each new card: the ledger remembers every
//! answer, so a question that was settled stays settled and the same answer is still refused.
//!
//! The same steps fit a rent reminder, an invoice, a bill, a subscription notice or a post.
//! Library only: no network, no clock of its own, no model calls.

use crate::dispatch::MOCK_CHANNEL;
use crate::outbox::{IdempotencyKey, ItemStatus, Outbox, OutboxError, Queued};
use crate::role::Role;
use crate::send_record::{operation, send_trail, SendState};
use reeve_receipts::{
    append_checked, verify, GuardError, Ledger, OperationEvent, PiiScanner, Store,
};
use reeve_verify::Lang;

/// Receipt ref: the owner chose to hold the message.
pub const REF_HOLD: &str = "owner_hold";
/// Receipt ref: nobody answered, so the message stays held.
pub const REF_SILENT: &str = "owner_silent";
/// Receipt ref: the owner asked for the explanation.
pub const REF_EXPLAIN: &str = "owner_asked_why";
/// Receipt ref: the owner says the message went out.
pub const REF_SAID_SENT: &str = "owner_said_sent";
/// Start of the receipt ref that links an unsure send to its one new send.
pub const REF_RESEND_PREFIX: &str = "resend_as:";
/// Refusal refs.
pub const REF_WRONG_ROLE: &str = "answer_wrong_role";
pub const REF_NOT_WAITING: &str = "answer_not_waiting";
pub const REF_REPEAT: &str = "answer_repeat";

/// The four buttons of the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnknownAnswer {
    HoldIt,
    ItWasSent,
    SendItAgain,
    ExplainFirst,
}

/// One answer from one person to one open question.
#[derive(Debug, Clone, Copy)]
pub struct Reply<'a> {
    /// The question being answered (the unknown message's key).
    pub key: &'a IdempotencyKey,
    /// Who answered.
    pub role: Role,
    /// What they chose.
    pub answer: UnknownAnswer,
}

impl UnknownAnswer {
    /// The button label, the same words as the card.
    pub fn label(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (UnknownAnswer::HoldIt, Lang::English) => "Hold it",
            (UnknownAnswer::ItWasSent, Lang::English) => "It was sent",
            (UnknownAnswer::SendItAgain, Lang::English) => "Send it again",
            (UnknownAnswer::ExplainFirst, Lang::English) => "Explain first",
            (UnknownAnswer::HoldIt, Lang::Indonesian) => "Tahan dulu",
            (UnknownAnswer::ItWasSent, Lang::Indonesian) => "Sudah terkirim",
            (UnknownAnswer::SendItAgain, Lang::Indonesian) => "Kirim lagi",
            (UnknownAnswer::ExplainFirst, Lang::Indonesian) => "Jelaskan dulu",
        }
    }

    /// Read a button label back (either language). `None` for any other text.
    pub fn from_label(label: &str) -> Option<UnknownAnswer> {
        [
            UnknownAnswer::HoldIt,
            UnknownAnswer::ItWasSent,
            UnknownAnswer::SendItAgain,
            UnknownAnswer::ExplainFirst,
        ]
        .into_iter()
        .find(|a| a.label(Lang::English) == label || a.label(Lang::Indonesian) == label)
    }
}

/// What an accepted answer did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answered {
    /// The message stays closed. Nothing more goes out.
    Held,
    /// Recorded as sent, on the owner's word. Nothing was sent.
    RecordedSent,
    /// One new send is queued under this new key (it waits out the undo window first).
    /// `already_queued` is true when an earlier try of this same answer had queued it.
    SendAgain {
        new_key: IdempotencyKey,
        already_queued: bool,
    },
    /// Nothing changed. Show the card's "explain first" text. The question stays open.
    Explained,
}

/// Why an answer was refused. Nothing was sent, and nothing was changed except the refusal receipt.
#[derive(Debug)]
pub enum AnswerError {
    /// Only the owner or a manager may answer.
    WrongRole,
    /// The question is not open here: never raised, lost in a restart, or no longer unsure.
    NotWaiting,
    /// This question was already settled ("it was sent" or "send it again").
    AlreadyAnswered,
    /// The message is already on hold. Holding it twice changes nothing.
    AlreadyHolding,
    /// The clock is not available.
    ClockUnavailable,
    /// The ledger chain does not verify.
    LedgerUntrusted,
    /// The receipt could not be written, so nothing changed.
    Receipt(GuardError),
    /// The new send could not be queued (the draft is no longer cleared). Nothing was sent.
    CouldNotQueue(OutboxError),
}

impl AnswerError {
    /// The plain words for the owner. No keys, hashes or field names.
    pub fn owner_message(&self, lang: Lang) -> &'static str {
        match (self, lang) {
            (AnswerError::WrongRole, _) => Role::Viewer.refusal(lang),
            (AnswerError::NotWaiting, Lang::English) => {
                "This question is no longer open, so Reeve ignored the answer. Nothing was sent."
            }
            (AnswerError::NotWaiting, Lang::Indonesian) => {
                "Pertanyaan ini sudah tidak terbuka, jadi Reeve mengabaikan jawabannya. Tidak ada yang dikirim."
            }
            (AnswerError::AlreadyAnswered, Lang::English) => {
                "This question was already answered. Reeve kept the first answer and did nothing new."
            }
            (AnswerError::AlreadyAnswered, Lang::Indonesian) => {
                "Pertanyaan ini sudah dijawab. Reeve memakai jawaban pertama dan tidak melakukan apa pun lagi."
            }
            (AnswerError::AlreadyHolding, Lang::English) => {
                "The message is already on hold. Nothing changed."
            }
            (AnswerError::AlreadyHolding, Lang::Indonesian) => {
                "Pesan sudah ditahan. Tidak ada yang berubah."
            }
            (AnswerError::ClockUnavailable, Lang::English) => {
                "Reeve could not read the time, so it did nothing. Nothing was sent."
            }
            (AnswerError::ClockUnavailable, Lang::Indonesian) => {
                "Reeve tidak bisa membaca waktu, jadi tidak melakukan apa pun. Tidak ada yang dikirim."
            }
            (AnswerError::LedgerUntrusted, Lang::English) => {
                "Reeve could not trust its own records, so it did nothing. Nothing was sent."
            }
            (AnswerError::LedgerUntrusted, Lang::Indonesian) => {
                "Reeve tidak bisa memercayai catatannya sendiri, jadi tidak melakukan apa pun. Tidak ada yang dikirim."
            }
            (AnswerError::Receipt(_), Lang::English) => {
                "Reeve could not write this down, so nothing changed. Please try again."
            }
            (AnswerError::Receipt(_), Lang::Indonesian) => {
                "Reeve tidak bisa mencatat ini, jadi tidak ada yang berubah. Coba lagi."
            }
            (AnswerError::CouldNotQueue(_), Lang::English) => {
                "Reeve did not send it again because the message no longer passes its check. Nothing was sent."
            }
            (AnswerError::CouldNotQueue(_), Lang::Indonesian) => {
                "Reeve tidak mengirim ulang karena pesan itu tidak lagi lolos pemeriksaan. Tidak ada yang dikirim."
            }
        }
    }
}

impl std::fmt::Display for AnswerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AnswerError::WrongRole => write!(f, "role may not decide"),
            AnswerError::NotWaiting => write!(f, "no open question for this key"),
            AnswerError::AlreadyAnswered => write!(f, "question already settled"),
            AnswerError::AlreadyHolding => write!(f, "already on hold"),
            AnswerError::ClockUnavailable => write!(f, "clock not available"),
            AnswerError::LedgerUntrusted => write!(f, "ledger chain does not verify"),
            AnswerError::Receipt(e) => write!(f, "{e}"),
            AnswerError::CouldNotQueue(e) => write!(f, "could not queue: {e}"),
        }
    }
}

impl std::error::Error for AnswerError {}

/// What the ledger says about answers already given for one unsure send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnswerTrail {
    /// No answer yet.
    None,
    /// The owner chose to hold it. Not final: the question stays open.
    Held,
    /// The owner said it went out. Final.
    SaidSent,
    /// The owner asked to send again, and this is the new key. Final.
    Resent(String),
}

/// Read the ledger for the answers on one key. `None` means the ledger could not be read.
pub fn answer_trail<S: Store>(ledger: &Ledger<S>, key: &IdempotencyKey) -> Option<AnswerTrail> {
    let entries = ledger.store().entries().ok()?;
    let mut trail = AnswerTrail::None;
    for e in &entries {
        let f = e.fields();
        let text_of = |k: &str| f.get(k).and_then(|v| v.as_str());
        if text_of("operation_id") != Some(key.as_str()) || text_of("kind") != Some("operation") {
            continue;
        }
        match (text_of("event"), text_of("ref")) {
            (Some("message_sent_by_owner"), Some(REF_SAID_SENT)) => trail = AnswerTrail::SaidSent,
            (Some("exception_raised"), Some(r)) if r.starts_with(REF_RESEND_PREFIX) => {
                trail = AnswerTrail::Resent(r[REF_RESEND_PREFIX.len()..].to_string());
            }
            (Some("exception_raised"), Some(REF_HOLD)) if trail == AnswerTrail::None => {
                trail = AnswerTrail::Held;
            }
            _ => {}
        }
    }
    Some(trail)
}

/// What [`UnknownDesk::raise`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Raised {
    /// The question is now open.
    Opened,
    /// It was already open. Nothing changed.
    AlreadyOpen,
}

#[derive(Debug)]
struct Pending {
    key: IdempotencyKey,
    holding: bool,
}

/// The open "not sure it went out" questions, in memory only (BL-004, one process).
#[derive(Debug, Default)]
pub struct UnknownDesk {
    open: Vec<Pending>,
}

impl UnknownDesk {
    pub fn new() -> UnknownDesk {
        UnknownDesk::default()
    }

    /// Keys of the questions waiting for an answer.
    pub fn open_keys(&self) -> Vec<&IdempotencyKey> {
        self.open.iter().map(|p| &p.key).collect()
    }

    /// Open the question for one unsure message. Refused when the ledger says the message is not
    /// unsure, or when the question was already settled. Safe to call again after a restart.
    pub fn raise<S: Store>(
        &mut self,
        outbox: &Outbox,
        ledger: &Ledger<S>,
        key: &IdempotencyKey,
    ) -> Result<Raised, AnswerError> {
        if outbox.get(key).is_none() {
            return Err(AnswerError::NotWaiting);
        }
        let trail = answer_trail(ledger, key).ok_or(AnswerError::LedgerUntrusted)?;
        if matches!(trail, AnswerTrail::SaidSent | AnswerTrail::Resent(_)) {
            return Err(AnswerError::AlreadyAnswered);
        }
        let state = send_trail(ledger, key)
            .ok_or(AnswerError::LedgerUntrusted)?
            .state;
        if state != SendState::Unknown {
            return Err(AnswerError::NotWaiting);
        }
        if self.open.iter().any(|p| &p.key == key) {
            return Ok(Raised::AlreadyOpen);
        }
        self.open.push(Pending {
            key: key.clone(),
            holding: trail == AnswerTrail::Held,
        });
        Ok(Raised::Opened)
    }

    fn close(&mut self, key: &IdempotencyKey) {
        self.open.retain(|p| &p.key != key);
    }

    /// Write one refusal receipt when the message is known. Best effort: the refusal is returned
    /// either way. A key nobody knows has nothing to attach a receipt to.
    fn refuse<S: Store>(
        outbox: &Outbox,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: u64,
        key: &IdempotencyKey,
        why: &str,
        error: AnswerError,
    ) -> AnswerError {
        if let Some(item) = outbox.get(key) {
            let body = operation(item, now, OperationEvent::Blocked, Some(why), MOCK_CHANNEL);
            let _ = append_checked(ledger, scanner, &body);
        }
        error
    }

    /// Nobody answered in time: the message stays held, and a receipt says so. The question stays
    /// open, so Reeve asks again at the next check. Nothing is sent.
    pub fn on_silence<S: Store>(
        &mut self,
        outbox: &Outbox,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        key: &IdempotencyKey,
    ) -> Result<(), AnswerError> {
        let now = now.ok_or(AnswerError::ClockUnavailable)?;
        if !self.open.iter().any(|p| &p.key == key) {
            return Err(AnswerError::NotWaiting);
        }
        let item = outbox.get(key).ok_or(AnswerError::NotWaiting)?;
        let body = operation(
            item,
            now,
            OperationEvent::ExceptionRaised,
            Some(REF_SILENT),
            MOCK_CHANNEL,
        );
        append_checked(ledger, scanner, &body)
            .map(|_| ())
            .map_err(AnswerError::Receipt)
    }

    /// Apply the owner's answer. The caller says who answered ([`Role`]) and which question.
    /// The role is checked first, then that the question is still open, then the answer is applied
    /// receipt first. A refusal changes nothing but its own receipt.
    pub fn answer<S: Store>(
        &mut self,
        outbox: &mut Outbox,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        reply: Reply<'_>,
    ) -> Result<Answered, AnswerError> {
        let Reply { key, role, answer } = reply;
        let now = now.ok_or(AnswerError::ClockUnavailable)?;
        if !role.may_decide() {
            return Err(Self::refuse(
                outbox,
                ledger,
                scanner,
                now,
                key,
                REF_WRONG_ROLE,
                AnswerError::WrongRole,
            ));
        }
        let entries = ledger
            .store()
            .entries()
            .map_err(|_| AnswerError::LedgerUntrusted)?;
        verify(&entries).map_err(|_| AnswerError::LedgerUntrusted)?;
        let trail = answer_trail(ledger, key).ok_or(AnswerError::LedgerUntrusted)?;
        if matches!(trail, AnswerTrail::SaidSent | AnswerTrail::Resent(_)) {
            return Err(Self::refuse(
                outbox,
                ledger,
                scanner,
                now,
                key,
                REF_REPEAT,
                AnswerError::AlreadyAnswered,
            ));
        }
        let state = send_trail(ledger, key)
            .ok_or(AnswerError::LedgerUntrusted)?
            .state;
        let holding = match self.open.iter().find(|p| &p.key == key) {
            Some(p) if state == SendState::Unknown => p.holding,
            _ => {
                return Err(Self::refuse(
                    outbox,
                    ledger,
                    scanner,
                    now,
                    key,
                    REF_NOT_WAITING,
                    AnswerError::NotWaiting,
                ));
            }
        };
        let item = outbox.get(key).cloned().ok_or(AnswerError::NotWaiting)?;
        let write = |ledger: &mut Ledger<S>, event, r#ref: &str| {
            append_checked(
                ledger,
                scanner,
                &operation(&item, now, event, Some(r#ref), MOCK_CHANNEL),
            )
            .map(|_| ())
            .map_err(AnswerError::Receipt)
        };
        match answer {
            UnknownAnswer::HoldIt => {
                if holding {
                    return Err(Self::refuse(
                        outbox,
                        ledger,
                        scanner,
                        now,
                        key,
                        REF_REPEAT,
                        AnswerError::AlreadyHolding,
                    ));
                }
                write(ledger, OperationEvent::ExceptionRaised, REF_HOLD)?;
                if let Some(p) = self.open.iter_mut().find(|p| &p.key == key) {
                    p.holding = true;
                }
                Ok(Answered::Held)
            }
            UnknownAnswer::ExplainFirst => {
                write(ledger, OperationEvent::ExceptionRaised, REF_EXPLAIN)?;
                Ok(Answered::Explained)
            }
            UnknownAnswer::ItWasSent => {
                write(ledger, OperationEvent::MessageSentByOwner, REF_SAID_SENT)?;
                outbox.mark(key, ItemStatus::Sent);
                self.close(key);
                Ok(Answered::RecordedSent)
            }
            UnknownAnswer::SendItAgain => {
                // Queue the one new send first. If the link receipt then fails, the same answer
                // can be given again: staging the same resend twice leaves one item.
                let (new_key, already_queued) = match outbox
                    .stage_resend(ledger, scanner, now, &item)
                    .map_err(AnswerError::CouldNotQueue)?
                {
                    Queued::New(k) => (k, false),
                    Queued::Duplicate(k) => (k, true),
                };
                let link = format!("{REF_RESEND_PREFIX}{}", new_key.as_str());
                write(ledger, OperationEvent::ExceptionRaised, &link)?;
                self.close(key);
                Ok(Answered::SendAgain {
                    new_key,
                    already_queued,
                })
            }
        }
    }
}
