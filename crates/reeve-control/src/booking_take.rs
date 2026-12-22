//! T-CN-945: take a booking (BP-4.3.1, BP-4.3.1.1, BP-4.3.1.2, BP-4.3.1.3; F-CN-15, F-CN-03,
//! SEQ-CN-15, BR-003, BR-031).
//!
//! Offer free times, record one booking per slot in the [`BookingBook`] and queue one
//! confirmation. The confirmation goes the same way out as every message: the Validator, the
//! ask-or-countdown gate, the outbox and scoped dispatch.
//!
//! The mock calendar is only read, for the owner's own busy times. Adding an entry is marked
//! ask-first and the calendar cannot release one, so a cancelled time would stay busy.
//!
//! **The fact that makes it safe:** a slot is claimed only by [`BookingBook::book`], which checks
//! and records under one lock, and a confirmation is queued only after that claim.
//!
//! **One confirmation per booking.** The outbox key comes from the request id, so two bookings of
//! one customer on one day each get theirs, and a repeated event adds nothing. Taking the same
//! request again finishes whatever an earlier try could not.
//!
//! **After a restart** the ledger still knows the request's time, that the time is taken, and
//! whether its confirmation was queued or declined. The book itself is memory: taking the same
//! request again loads it.
//!
//! Mock data only. No network, no clock of its own, no model calls.

use crate::autonomy::{clean_runs, MESSAGE_CLEAN_RUNS};
use crate::booking_reminder::{Booking, BookingStatus, Consent};
use crate::booking_slot::{BookingBook, BookingResult, Hold, Slot, TimeZone};
use crate::calendar_boundary::{
    ApprovedHours, CalendarBoundary, CalendarRefusal, MockCalendar, Slot as CalendarSlot,
};
use crate::limits::{ActionClass, Level};
use crate::memory_facts::ReceiptBook;
use crate::order_confirm::MessageFate;
use crate::outbox::{
    asked_in_ledger, record_decline, staged_in_ledger, IdempotencyKey, ItemStatus, KeyParts,
    Outbox, OutboxError, Queued,
};
use crate::outbox_gate::{Answer, AskDesk, Submit, Submitted};
use crate::send_record::{send_trail, SendState};
use reeve_api::requests::wib_timestamp;
use reeve_connectors::FakePermissionStore;
use reeve_receipts::{
    append_checked, canonical_json, sha256_hex, Body, DecisionBody, Ledger, PiiScanner, Store,
};
use reeve_verify::validator::{Facts, AI_LABEL, AI_LABEL_EN};
use reeve_verify::{Gate, Lang};
use serde_json::json;

/// The workflow id of the confirmation. One approved scope and one calendar consent for it.
pub const WORKFLOW: &str = "booking-confirmation";
const AGENT: &str = "booking_take";
const TAKEN: &str = "booking_taken";
const MAX_TEXT: usize = 400;

/// Everything taking a booking touches.
pub struct Desks<'a, S: Store> {
    pub bookings: &'a BookingBook,
    /// The calendar of the one person or room being booked.
    pub calendar: &'a mut MockCalendar,
    pub hours: &'a ApprovedHours,
    pub permissions: &'a FakePermissionStore,
    /// The zone the owner's booking hours and calendar are written in.
    pub business_zone: TimeZone,
    pub outbox: &'a mut Outbox,
    pub ask: &'a mut AskDesk,
    pub ledger: &'a mut Ledger<S>,
    pub scanner: &'a PiiScanner,
    pub now: Option<u64>,
}

/// One customer's request for one time.
#[derive(Debug, Clone)]
pub struct Request<'a> {
    /// Stays the same when the same event is delivered again.
    pub request_id: &'a str,
    /// The customer's pseudonym.
    pub alias: &'a str,
    pub slot: Slot,
    pub consent: Consent,
    pub lang: Lang,
}

/// The run that sends the confirmation.
#[derive(Debug, Clone, Copy)]
pub struct Run<'a> {
    pub run_id: &'a str,
    /// The approved version of the confirmation workflow (64 hex).
    pub version_hash: &'a str,
    /// The level the owner's policy gives messages now.
    pub level: Level,
}

/// Why a booked customer gets no new message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Silent {
    /// The customer has not agreed to be written to.
    NoConsent,
    /// The owner said not to send it.
    Declined,
    /// It was queued before, and the ledger cannot show that it left.
    MayNotHaveArrived,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Taken {
    /// Booked. The confirmation waits for the owner, or runs out its undo window.
    Confirming(Submitted),
    /// Booked, and the confirmation was already queued or sent. Nothing was added.
    AlreadyHandled,
    NotTold(Silent),
    /// Refused: the time is not free. These of the offered times still are.
    Unavailable(Vec<Slot>),
}

impl Taken {
    pub fn owner_message(&self, lang: Lang) -> &'static str {
        let (en, id) = match self {
            Taken::Confirming(_) => (
                "The time is booked. The customer's confirmation is waiting.",
                "Jadwal sudah dipesan. Konfirmasi untuk pelanggan sedang menunggu.",
            ),
            Taken::AlreadyHandled => (
                "This booking was already handled. No second message.",
                "Jadwal ini sudah diproses. Tidak ada pesan kedua.",
            ),
            Taken::NotTold(Silent::NoConsent) => (
                "The time is booked. No message: this customer has not agreed to messages.",
                "Jadwal sudah dipesan. Tidak ada pesan: pelanggan belum setuju dikirimi pesan.",
            ),
            Taken::NotTold(Silent::Declined) => (
                "The time is booked. You chose not to send the confirmation.",
                "Jadwal sudah dipesan. Anda memilih tidak mengirim konfirmasi.",
            ),
            Taken::NotTold(Silent::MayNotHaveArrived) => (
                "The customer may not have received the confirmation. Please tell them.",
                "Pelanggan mungkin belum menerima konfirmasi. Tolong beri tahu mereka.",
            ),
            Taken::Unavailable(_) => (
                "That time is not free. Please choose another.",
                "Waktu itu tidak tersedia. Silakan pilih waktu lain.",
            ),
        };
        match lang {
            Lang::English => en,
            Lang::Indonesian => id,
        }
    }
}

#[derive(Debug)]
pub enum TakeError {
    /// Nothing changed.
    Held(Hold),
    /// Nothing was booked.
    Calendar(CalendarRefusal),
    /// The same request came back with another time or customer.
    Changed,
    /// Taken before a restart, and another booking has the time now.
    TimeLost,
    /// The time is held but its record was not written. Taking it again finishes it.
    Unfinished,
    /// Booked, but the confirmation could not be queued. Taking it again retries.
    Message(OutboxError),
}

impl TakeError {
    pub fn owner_message(&self, lang: Lang) -> String {
        let (en, id) = match self {
            TakeError::Held(hold) => return hold.owner_message(lang).to_string(),
            TakeError::Calendar(refusal) => return refusal.owner_message(lang),
            TakeError::Changed => (
                "This booking request came again with different details. Please check it.",
                "Permintaan jadwal ini datang lagi dengan rincian berbeda. Mohon periksa.",
            ),
            TakeError::TimeLost => (
                "Another booking now has this customer's time. Please contact one of them.",
                "Jadwal pelanggan ini sekarang dipakai pesanan lain. Hubungi salah satunya.",
            ),
            TakeError::Unfinished => (
                "The time is held, but the booking is not finished. Please try again.",
                "Waktu sudah ditahan, tetapi pemesanan belum selesai. Silakan coba lagi.",
            ),
            TakeError::Message(_) => (
                "The time is booked, but no message was queued. Please try again.",
                "Jadwal sudah dipesan, tetapi pesan belum disiapkan. Silakan coba lagi.",
            ),
        };
        match lang {
            Lang::English => en,
            Lang::Indonesian => id,
        }
        .to_string()
    }
}

fn short_hash(text: &str) -> String {
    sha256_hex(text.as_bytes())[..32].to_string()
}

/// The name of one booking in the outbox and the ledger.
fn reference(request_id: &str) -> String {
    format!("bk-{}", short_hash(request_id))
}

fn fingerprint(alias: &str, slot: &Slot) -> Result<String, TakeError> {
    let about = json!([
        alias,
        slot.owner,
        slot.start_utc.to_string(),
        slot.length_minutes.to_string(),
    ]);
    let text = canonical_json(&about).map_err(|_| TakeError::Held(Hold::Invalid))?;
    Ok(sha256_hex(text.as_bytes()))
}

/// The key of a booking's confirmation. The version and day are not part of an order key.
fn key_parts(alias: &str, version_hash: &str, day: String) -> KeyParts {
    KeyParts {
        workflow_id: WORKFLOW.to_string(),
        version_hash: version_hash.to_string(),
        tenant_alias: alias.to_string(),
        action_class: ActionClass::OutboundMessage,
        due_slot: day,
    }
}

fn upcoming(slot: &Slot, now: u64) -> bool {
    u64::try_from(slot.start_utc).is_ok_and(|start| start >= now)
}

/// The slot as the calendar sees it: a day and minutes in the business zone.
fn on_calendar(slot: &Slot, zone: TimeZone) -> Option<CalendarSlot> {
    let local = Slot {
        timezone: zone,
        ..slot.clone()
    }
    .display()?;
    if local.get(17..19)? != "00" {
        return None;
    }
    let hour: u16 = local.get(11..13)?.parse().ok()?;
    let minute: u16 = local.get(14..16)?.parse().ok()?;
    let start = hour * 60 + minute;
    let end = start.checked_add(u16::try_from(slot.length_minutes).ok()?)?;
    Some(CalendarSlot {
        date: local.get(..10)?.to_string(),
        start,
        end,
    })
}

impl<S: Store> Desks<'_, S> {
    fn calendar(&mut self) -> CalendarBoundary<'_, S> {
        CalendarBoundary {
            calendar: self.calendar,
            hours: self.hours,
            store: self.permissions,
            book: ReceiptBook {
                ledger: self.ledger,
                scanner: self.scanner,
                now: self.now,
            },
            workflow_id: WORKFLOW,
        }
    }

    /// The offered times that are still to come, not booked, inside the booking hours and free
    /// in the owner's calendar.
    pub fn free_times(&mut self, offered: &[Slot]) -> Result<Vec<Slot>, TakeError> {
        let now = self.now.ok_or(TakeError::Held(Hold::Clock))?;
        let open = self
            .bookings
            .open(offered, now as i64, self.ledger)
            .map_err(TakeError::Held)?;
        let zone = self.business_zone;
        let calendar = self.calendar();
        let mut free = Vec::new();
        for slot in open {
            let Some(time) = on_calendar(&slot, zone) else {
                continue;
            };
            match calendar.is_free(&time) {
                Ok(true) => free.push(slot),
                Ok(false) | Err(CalendarRefusal::BadTime) => {}
                Err(refusal) => return Err(TakeError::Calendar(refusal)),
            }
        }
        Ok(free)
    }

    /// Why the calendar does not offer this time: the owner's own entry, or the booking hours.
    fn not_free(&mut self, time: &CalendarSlot) -> Result<(), TakeError> {
        if *self.hours == ApprovedHours::new() {
            return Err(TakeError::Calendar(CalendarRefusal::NoApprovedHours));
        }
        let busy = self
            .calendar()
            .busy(&time.date)
            .map_err(TakeError::Calendar)?;
        if busy
            .iter()
            .any(|b| b.start < time.end && time.start < b.end)
        {
            return Ok(());
        }
        Err(TakeError::Calendar(CalendarRefusal::OutsideHours))
    }

    /// The time first recorded for this request, also before a restart.
    fn recorded(&self, reference: &str) -> Result<Option<String>, TakeError> {
        let entries = self
            .ledger
            .store()
            .entries()
            .map_err(|_| TakeError::Held(Hold::Receipt))?;
        Ok(entries.iter().find_map(|e| {
            let f = e.fields();
            let text_of = |k: &str| f.get(k).and_then(|v| v.as_str());
            (text_of("kind") == Some("decision")
                && text_of("agent") == Some(AGENT)
                && text_of("action") == Some(TAKEN)
                && text_of("run_id") == Some(reference))
            .then(|| text_of("trace_hash").map(String::from))
            .flatten()
        }))
    }

    fn record(&mut self, reference: &str, fingerprint: String, now: u64) -> Result<(), TakeError> {
        let body = Body::Decision(DecisionBody {
            at: wib_timestamp(now as i64),
            workspace: "bookings".into(),
            run_id: reference.into(),
            agent: AGENT.into(),
            conversation_id: reference.into(),
            trace_hash: fingerprint,
            action: Some(TAKEN.into()),
            action_class: None,
            subject: None,
        });
        append_checked(self.ledger, self.scanner, &body)
            .map(|_| ())
            .map_err(|_| TakeError::Unfinished)
    }

    /// Books the time and queues the confirmation. `offered` are the
    /// owner's other times, given back when this one is not free.
    pub fn take(
        &mut self,
        request: &Request<'_>,
        offered: &[Slot],
        run: &Run<'_>,
    ) -> Result<Taken, TakeError> {
        let now = self.now.ok_or(TakeError::Held(Hold::Clock))?;
        if !upcoming(&request.slot, now) {
            return Err(TakeError::Held(Hold::Past));
        }
        let (Some(shown), Some(time)) = (
            request.slot.display(),
            on_calendar(&request.slot, self.business_zone),
        ) else {
            return Err(TakeError::Held(Hold::Invalid));
        };
        // A name or version that could never be queued is refused before anything is booked.
        let reference = reference(request.request_id);
        let day = wib_timestamp(now as i64).chars().take(10).collect();
        let parts = key_parts(request.alias, run.version_hash, day);
        let key =
            IdempotencyKey::derive_for_order(&parts, &reference).map_err(TakeError::Message)?;
        let fingerprint = fingerprint(request.alias, &request.slot)?;
        let recorded = self.recorded(&reference)?;
        if recorded.as_ref().is_some_and(|r| *r != fingerprint) {
            return Err(TakeError::Changed);
        }

        match self
            .bookings
            .get(request.request_id)
            .map_err(TakeError::Held)?
        {
            Some((held, slot)) => {
                if held.status != BookingStatus::Booked {
                    return Err(TakeError::Held(Hold::Cancelled));
                }
                if held.alias != request.alias || (slot != request.slot && recorded.is_none()) {
                    return Err(TakeError::Changed);
                }
                // The request is the one first recorded, so the booking was moved since.
                if slot != request.slot {
                    return Err(TakeError::Held(Hold::Moved));
                }
            }
            None => {
                if !self
                    .calendar()
                    .is_free(&time)
                    .map_err(TakeError::Calendar)?
                {
                    self.not_free(&time)?;
                    return self.refused(recorded.is_some(), offered);
                }
                let booking = Booking {
                    alias: request.alias.into(),
                    date: shown.chars().take(10).collect(),
                    status: BookingStatus::Booked,
                    consent: request.consent,
                    lang: request.lang,
                };
                match self.bookings.book(
                    request.request_id,
                    booking,
                    request.slot.clone(),
                    offered,
                    Some(now as i64),
                    self.ledger,
                    self.scanner,
                ) {
                    BookingResult::Booked | BookingResult::AlreadyBooked => {}
                    BookingResult::Held(hold) => return Err(TakeError::Held(hold)),
                    BookingResult::Unavailable(others) => {
                        return self.refused(recorded.is_some(), &others)
                    }
                }
            }
        }
        if recorded.is_none() {
            self.record(&reference, fingerprint, now)?;
        }
        if request.consent != Consent::Given {
            return Ok(Taken::NotTold(Silent::NoConsent));
        }
        self.confirm(request, run, parts, &reference, &key, &shown)
    }

    fn refused(&mut self, was_taken: bool, offered: &[Slot]) -> Result<Taken, TakeError> {
        if was_taken {
            return Err(TakeError::TimeLost);
        }
        self.free_times(offered).map(Taken::Unavailable)
    }

    fn confirm(
        &mut self,
        request: &Request<'_>,
        run: &Run<'_>,
        parts: KeyParts,
        reference: &str,
        key: &IdempotencyKey,
        shown: &str,
    ) -> Result<Taken, TakeError> {
        let now = self.now.ok_or(TakeError::Held(Hold::Clock))?;
        let when = shown.replacen('T', " ", 1).replacen(":00 ", " ", 1);
        let text = match request.lang {
            Lang::English => format!("Your booking is confirmed for {when}. {AI_LABEL_EN}"),
            Lang::Indonesian => format!("Jadwal Anda sudah dikonfirmasi: {when}. {AI_LABEL}"),
        };
        let facts = Facts {
            max_length: MAX_TEXT,
            ..Facts::default()
        };
        let unchecked = |_| TakeError::Message(OutboxError::NotValidated);
        Gate::new(&facts)
            .check(
                self.ledger,
                self.scanner,
                &wib_timestamp(now as i64),
                run.run_id,
                &text,
            )
            .map_err(unchecked)?;
        let entries = self
            .ledger
            .store()
            .entries()
            .map_err(|_| TakeError::Message(OutboxError::LedgerUntrusted))?;
        let earned = clean_runs(&entries, run.version_hash, ActionClass::OutboundMessage)
            >= MESSAGE_CLEAN_RUNS;
        let submitted = self.ask.submit_for_order(
            self.outbox,
            self.ledger,
            self.scanner,
            Some(now),
            &Submit {
                run_id: run.run_id,
                parts,
                text: &text,
                supplied_key: None,
                level: if earned { run.level } else { Level::Ask },
                unusual: false,
                lang: request.lang,
                subject: match request.lang {
                    Lang::English => "the booking confirmation",
                    Lang::Indonesian => "konfirmasi jadwal",
                },
                recipient: request.alias,
            },
            reference,
        );
        match submitted {
            Ok(Submitted::Countdown(Queued::Duplicate(_))) => {
                let waiting = self.outbox.get(key).is_some();
                let sent = send_trail(self.ledger, key).is_some_and(|t| t.state == SendState::Sent);
                Ok(if waiting || sent {
                    Taken::AlreadyHandled
                } else {
                    Taken::NotTold(Silent::MayNotHaveArrived)
                })
            }
            Ok(submitted) => Ok(Taken::Confirming(submitted)),
            Err(OutboxError::Declined) => Ok(Taken::NotTold(Silent::Declined)),
            Err(error) => Err(TakeError::Message(error)),
        }
    }
}

/// The customer a queued confirmation is for, found by its request id. After a restart the book is
/// empty while the queue is not.
pub(crate) fn queued_for(outbox: &Outbox, request_id: &str) -> Option<String> {
    let reference = reference(request_id);
    outbox
        .items()
        .iter()
        .find(|i| {
            i.parts.workflow_id == WORKFLOW
                && IdempotencyKey::derive_for_order(&i.parts, &reference)
                    .is_ok_and(|key| key == i.key)
        })
        .map(|i| i.parts.tenant_alias.clone())
}

/// Takes back a booking's confirmation that has not left, for a change or a cancel (T-CN-946).
/// A waiting card is closed, and the request cannot queue its confirmation again.
pub fn stop_confirmation<S: Store>(
    outbox: &mut Outbox,
    ask: &mut AskDesk,
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    request_id: &str,
    alias: &str,
) -> MessageFate {
    // An order key ignores the version and day, so any well-formed ones give the same key.
    let parts = key_parts(alias, &"0".repeat(64), "2000-01-01".into());
    let Ok(key) = IdempotencyKey::derive_for_order(&parts, &reference(request_id)) else {
        return MessageFate::NoneWaiting;
    };
    if ask.is_open(&key) {
        return match ask.answer(outbox, ledger, scanner, now, &key, Answer::DontSend) {
            Ok(_) => MessageFate::Stopped,
            Err(_) => MessageFate::MayBeOut,
        };
    }
    // The owner may have asked to send an unsure one again: that one must not leave either.
    let mut sends = vec![key.clone()];
    let mut again = Vec::new();
    for item in outbox.items() {
        if item.resend_of.as_ref().is_some_and(|k| sends.contains(k)) {
            sends.push(item.key.clone());
            if item.status == ItemStatus::Staged {
                again.push(item.key.clone());
            }
        }
    }
    for resend in &again {
        // One that cannot be taken back leaves the first send unsure, which is reported below.
        if outbox
            .undo(ledger, scanner, now, resend, Level::Do)
            .is_err()
        {
            return MessageFate::MayBeOut;
        }
    }
    match outbox.get(&key).map(|i| i.status) {
        Some(ItemStatus::Undone) => MessageFate::NoneWaiting,
        Some(ItemStatus::Staged) => match outbox.undo(ledger, scanner, now, &key, Level::Do) {
            Ok(_) => MessageFate::Stopped,
            Err(_) => MessageFate::MayBeOut,
        },
        Some(_) => MessageFate::MayBeOut,
        // Not in this outbox: staged once, asked once before a restart, or never.
        None => match (
            staged_in_ledger(ledger, &key),
            asked_in_ledger(ledger, &key),
        ) {
            (Ok(false), Ok(false)) => MessageFate::NoneWaiting,
            (Ok(false), Ok(true)) => match record_decline(ledger, scanner, now, &key) {
                Ok(()) => MessageFate::Stopped,
                Err(_) => MessageFate::MayBeOut,
            },
            _ => MessageFate::MayBeOut,
        },
    }
}
