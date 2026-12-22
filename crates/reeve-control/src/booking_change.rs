//! T-CN-946: BP-4.3.2, BP-4.3.2.1, BP-4.3.2.2, BP-4.3.2.3, F-CN-15, F-CT-05, SEQ-CN-15,
//! BR-020, KEP-21. Change or cancel a booking.
//!
//! A cancel frees the slot and a move takes the new one before it lets the old one go. The free
//! cancel time is the owner's and starts unset. A paid deposit always raises "Refund this
//! deposit?": in time, late and no rule set only change which answer is recommended. **No money
//! moves here.** The answer is recorded once; paying it back is another step.
//!
//! A reminder still waiting for the old date is taken back, and so is a confirmation from
//! [`crate::booking_take`] that has not left. Every change is written as a
//! receipt of codes, hashes and times, so a cancel, a move and a deposit answer hold after a
//! restart. The book itself is in memory: load a booking again before changing it. The mock
//! calendar is not changed here.

use crate::booking_reminder::{withdraw, Booking, REMINDER_WORKFLOW};
use crate::booking_slot::{
    digest, marks, write_mark, BookingBook, Hold, Mark, Rescheduled, Slot, CANCELLED_IN_TIME,
    CANCELLED_LATE, CANCELLED_NO_RULE,
};
use crate::booking_take::{queued_for, stop_confirmation};
use crate::cost_card::rupiah;
use crate::global_pause::{credential_ok, PasskeyRecord};
use crate::order_confirm::MessageFate;
use crate::outbox::{ItemStatus, Outbox};
use crate::outbox_gate::AskDesk;
use crate::p2_defs::Choice;
use crate::role::Role;
use reeve_receipts::{Ledger, PiiScanner, Store};
use reeve_verify::Lang;
use serde_json::json;

const REFUND_APPROVED: &str = "deposit_refund_approved";
const DEPOSIT_KEPT: &str = "deposit_kept";

/// How long before the start a customer may cancel for free. The owner sets it; there is no
/// default.
#[derive(Debug, Clone, Default)]
pub struct CancelRule {
    notice_hours: Option<u32>,
}

impl CancelRule {
    pub fn new() -> CancelRule {
        CancelRule::default()
    }

    pub fn set(&mut self, by: Role, notice_hours: u32) -> Result<(), ChangeError> {
        if !by.may_decide() {
            return Err(ChangeError::NotAllowed);
        }
        self.notice_hours = Some(notice_hours);
        Ok(())
    }

    /// `None` when no rule is set. Exactly at the limit is still in time.
    fn in_time(&self, now: i64, start: i64) -> Option<bool> {
        self.notice_hours
            .map(|h| start.saturating_sub(now) >= i64::from(h) * 3600)
    }
}

/// Where a cancel fell against the rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timing {
    InTime,
    Late,
    NoRule,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DepositAnswer {
    Refund,
    Keep,
    /// Decide later. Nothing is recorded.
    NotYet,
}

/// "Refund this deposit?" for one cancelled booking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DepositAsk {
    pub rupiah: u64,
    pub timing: Timing,
}

impl DepositAsk {
    pub fn question(&self, lang: Lang) -> String {
        let amount = rupiah(self.rupiah, lang);
        let why = match (self.timing, lang) {
            (Timing::InTime, Lang::English) => "The customer cancelled in time.",
            (Timing::InTime, Lang::Indonesian) => "Pelanggan membatalkan tepat waktu.",
            (Timing::Late, Lang::English) => "The customer cancelled late.",
            (Timing::Late, Lang::Indonesian) => "Pelanggan membatalkan terlambat.",
            (Timing::NoRule, Lang::English) => "You have not set a free cancel time.",
            (Timing::NoRule, Lang::Indonesian) => "Anda belum mengatur batas waktu batal gratis.",
        };
        match lang {
            Lang::English => format!("Refund this deposit of {amount}? {why}"),
            Lang::Indonesian => format!("Kembalikan uang muka {amount}? {why}"),
        }
    }

    /// Three answers, one recommended.
    pub fn choices(&self, lang: Lang) -> [(DepositAnswer, Choice); 3] {
        let advised = match self.timing {
            Timing::InTime => DepositAnswer::Refund,
            Timing::Late => DepositAnswer::Keep,
            Timing::NoRule => DepositAnswer::NotYet,
        };
        [
            (DepositAnswer::Refund, "Refund", "Kembalikan uang"),
            (DepositAnswer::Keep, "Keep it", "Simpan uang muka"),
            (DepositAnswer::NotYet, "Not yet", "Belum"),
        ]
        .map(|(answer, en, id)| {
            let label = match lang {
                Lang::English => en,
                Lang::Indonesian => id,
            };
            let choice = Choice {
                label: label.to_string(),
                recommended: answer == advised,
            };
            (answer, choice)
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cancelled {
    /// It was cancelled before this call.
    pub already: bool,
    pub timing: Timing,
    /// The question that still waits for the owner.
    pub ask: Option<DepositAsk>,
    /// A reminder for this booking has left, or could not be taken back.
    pub reminder_may_go: bool,
    pub confirmation: MessageFate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Moved {
    Moved {
        reminder_may_go: bool,
        /// No new confirmation is queued for the new time.
        confirmation: MessageFate,
    },
    AlreadyThere,
    /// The new time is taken. The old one is still booked.
    Unavailable(Vec<Slot>),
}

/// What an answer to the deposit question did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answered {
    Recorded,
    /// The same answer was already recorded. Do not act on it again.
    AlreadyRecorded,
    StillOpen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeError {
    Held(Hold),
    NotAllowed,
    NoPasskey,
    /// The deposit already has the other answer.
    AlreadyDecided,
}

impl From<Hold> for ChangeError {
    fn from(why: Hold) -> Self {
        ChangeError::Held(why)
    }
}

impl ChangeError {
    pub fn owner_message(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (ChangeError::Held(why), _) => why.owner_message(lang),
            (ChangeError::NotAllowed, Lang::English) => "Only the owner or a manager can do that.",
            (ChangeError::NotAllowed, Lang::Indonesian) => {
                "Hanya pemilik atau manajer yang bisa melakukannya."
            }
            (ChangeError::NoPasskey, Lang::English) => "Please confirm with your passkey.",
            (ChangeError::NoPasskey, Lang::Indonesian) => "Mohon konfirmasi dengan passkey Anda.",
            (ChangeError::AlreadyDecided, Lang::English) => {
                "This deposit already has an answer. Nothing was changed."
            }
            (ChangeError::AlreadyDecided, Lang::Indonesian) => {
                "Uang muka ini sudah punya keputusan. Tidak ada yang diubah."
            }
        }
    }
}

/// What a change borrows.
pub struct Changes<'a, S: Store> {
    pub book: &'a BookingBook,
    pub rule: &'a CancelRule,
    pub outbox: &'a mut Outbox,
    pub ask: &'a mut AskDesk,
    pub ledger: &'a mut Ledger<S>,
    pub scanner: &'a PiiScanner,
    /// Unix seconds.
    pub now: Option<i64>,
}

impl<S: Store> Changes<'_, S> {
    /// Cancels a booking. `deposit` is the deposit the owner's records show as paid, in rupiah;
    /// `None` when none was taken. Calling again changes nothing and returns the question while it
    /// is open.
    pub fn cancel(&mut self, id: &str, deposit: Option<u64>) -> Result<Cancelled, ChangeError> {
        let paid = deposit.unwrap_or(0);
        let detail = digest(&json!([id, paid.to_string()]))?;
        let (now, rule, scanner) = (self.now, self.rule, self.scanner);
        let outbox = &mut *self.outbox;
        let mut reminder_may_go = false;
        let done = self.book.release(
            id,
            &detail,
            now,
            self.ledger,
            scanner,
            |start, moved_late| match rule.in_time(now.unwrap_or(i64::MAX), start) {
                // A late move does not buy an in-time cancel.
                Some(true) if !moved_late => CANCELLED_IN_TIME,
                Some(_) => CANCELLED_LATE,
                None => CANCELLED_NO_RULE,
            },
            |ledger, booking| {
                reminder_may_go = pull_reminder(outbox, ledger, scanner, now, booking);
            },
        )?;
        let timing = match done.code.as_str() {
            CANCELLED_IN_TIME => Timing::InTime,
            CANCELLED_LATE => Timing::Late,
            _ => Timing::NoRule,
        };
        let confirmation = self.pull_confirmation(id)?;
        let open = paid > 0 && self.decided(id)?.is_none();
        Ok(Cancelled {
            already: done.already,
            timing,
            ask: open.then_some(DepositAsk {
                rupiah: paid,
                timing,
            }),
            reminder_may_go,
            confirmation,
        })
    }

    fn pull_confirmation(&mut self, id: &str) -> Result<MessageFate, ChangeError> {
        let alias = match self.book.get(id)? {
            Some((booking, _)) => booking.alias,
            // Not in the book means a restart. An open card is gone, a queued message is not.
            None => match queued_for(self.outbox, id) {
                Some(alias) => alias,
                None => return Ok(MessageFate::NoneWaiting),
            },
        };
        Ok(stop_confirmation(
            self.outbox,
            self.ask,
            self.ledger,
            self.scanner,
            self.now.and_then(|n| u64::try_from(n).ok()),
            id,
            &alias,
        ))
    }

    /// Moves a booking. A deposit stays with it. Moving again to the same time takes back a
    /// confirmation the first try left waiting, and says so if it may have left.
    pub fn move_to(
        &mut self,
        id: &str,
        to: Slot,
        alternatives: &[Slot],
    ) -> Result<Moved, ChangeError> {
        let (now, rule, scanner) = (self.now, self.rule, self.scanner);
        let outbox = &mut *self.outbox;
        let mut reminder_may_go = false;
        let done = self.book.reschedule(
            id,
            to,
            alternatives,
            now,
            self.ledger,
            scanner,
            |start| rule.in_time(now.unwrap_or(i64::MAX), start) == Some(false),
            |ledger, booking| {
                reminder_may_go = pull_reminder(outbox, ledger, scanner, now, booking);
            },
        )?;
        Ok(match done {
            Rescheduled::Moved => Moved::Moved {
                reminder_may_go,
                confirmation: self.pull_confirmation(id)?,
            },
            // A move that was cut off left the confirmation of the old time behind. Its text names
            // the first time only, so a booking that never moved keeps it.
            Rescheduled::AlreadyThere if marks(self.ledger, id)?.iter().any(Mark::is_move) => {
                match self.pull_confirmation(id)? {
                    MessageFate::NoneWaiting => Moved::AlreadyThere,
                    confirmation => Moved::Moved {
                        reminder_may_go,
                        confirmation,
                    },
                }
            }
            Rescheduled::AlreadyThere => Moved::AlreadyThere,
            Rescheduled::Unavailable(free) => Moved::Unavailable(free),
        })
    }

    /// The owner's answer to "Refund this deposit?". Money needs a passkey.
    pub fn answer_deposit(
        &mut self,
        id: &str,
        deposit: u64,
        answer: DepositAnswer,
        role: Role,
        passkey: Option<PasskeyRecord<'_>>,
    ) -> Result<Answered, ChangeError> {
        if !role.may_decide() {
            return Err(ChangeError::NotAllowed);
        }
        if !passkey.is_some_and(|p| credential_ok(p.credential_id)) {
            return Err(ChangeError::NoPasskey);
        }
        let detail = digest(&json!([id, deposit.to_string()]))?;
        let cancelled = marks(self.ledger, id)?
            .into_iter()
            .find(|m| m.is_cancel())
            .ok_or(Hold::NotFound)?;
        if deposit == 0 || cancelled.detail != detail {
            return Err(Hold::Invalid.into());
        }
        let action = match answer {
            DepositAnswer::Refund => Some(REFUND_APPROVED),
            DepositAnswer::Keep => Some(DEPOSIT_KEPT),
            DepositAnswer::NotYet => None,
        };
        if let Some(done) = self.decided(id)? {
            return if action == Some(done.as_str()) {
                Ok(Answered::AlreadyRecorded)
            } else {
                Err(ChangeError::AlreadyDecided)
            };
        }
        let Some(action) = action else {
            return Ok(Answered::StillOpen);
        };
        let now = self.now.ok_or(Hold::Clock)?;
        write_mark(self.ledger, self.scanner, now, id, action, &detail)?;
        Ok(Answered::Recorded)
    }

    fn decided(&self, id: &str) -> Result<Option<String>, ChangeError> {
        Ok(marks(self.ledger, id)?
            .into_iter()
            .map(|m| m.action)
            .find(|a| a == REFUND_APPROVED || a == DEPOSIT_KEPT))
    }
}

/// Takes back a reminder that waits for this booking's date. True when one has left already or
/// could not be taken back.
fn pull_reminder<S: Store>(
    outbox: &mut Outbox,
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<i64>,
    booking: &Booking,
) -> bool {
    let now = now.and_then(|n| u64::try_from(n).ok());
    let found: Vec<_> = outbox
        .items()
        .iter()
        .filter(|i| {
            i.parts.workflow_id == REMINDER_WORKFLOW
                && i.parts.tenant_alias == booking.alias
                && i.parts.due_slot == booking.date
        })
        .map(|i| (i.key.clone(), i.status))
        .collect();
    let mut may_go = false;
    for (key, status) in found {
        may_go |= match status {
            ItemStatus::Undone => false,
            ItemStatus::Staged => withdraw(outbox, ledger, scanner, now, &key).is_err(),
            _ => true,
        };
    }
    may_go
}
