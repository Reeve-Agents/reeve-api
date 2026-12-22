//! T-CN-940: BP-4.3.1, BP-4.3.1.1, BP-4.3.1.2, F-CN-15, F-CN-03,
//! SEQ-CN-15, SEQ-CN-03. Synthetic, in-memory scheduling; no network or database.
//! A booking is cancelled or moved only through [`crate::booking_change`] (T-CN-946).
use crate::booking_reminder::{Booking, BookingStatus};
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{
    append_checked, canonical_json, sha256_hex, verify, Body, DecisionBody, Ledger, PiiScanner,
    Store,
};
use reeve_verify::Lang;
use serde_json::json;
use std::collections::BTreeMap;
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeZone {
    Wib,
    Wita,
    Wit,
}
impl TimeZone {
    fn hours(self) -> i64 {
        match self {
            Self::Wib => 7,
            Self::Wita => 8,
            Self::Wit => 9,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Wib => "WIB",
            Self::Wita => "WITA",
            Self::Wit => "WIT",
        }
    }
    pub fn parse(value: &str) -> Result<Self, Hold> {
        match value {
            "WIB" => Ok(Self::Wib),
            "WITA" => Ok(Self::Wita),
            "WIT" => Ok(Self::Wit),
            _ => Err(Hold::Zone),
        }
    }
}
/// A time and resource for the existing reminder booking, not a second booking record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    pub owner: String,
    pub start_utc: i64,
    pub length_minutes: u32,
    pub timezone: TimeZone,
}
impl Slot {
    fn end(&self) -> Option<i64> {
        self.start_utc
            .checked_add(i64::from(self.length_minutes).checked_mul(60)?)
    }
    pub fn display(&self) -> Option<String> {
        let shifted = self
            .start_utc
            .checked_add((self.timezone.hours() - 7) * 3600)?;
        shifted.checked_add(25_200)?;
        let stamp = wib_timestamp(shifted);
        if stamp.len() != 25 {
            return None;
        }
        Some(format!("{} {}", &stamp[..19], self.timezone.label()))
    }
    fn valid(&self) -> bool {
        !self.owner.trim().is_empty()
            && self.length_minutes > 0
            && self.end().is_some()
            && self.display().is_some()
    }
    fn overlaps(&self, other: &Self) -> bool {
        self.owner == other.owner
            && self.start_utc < other.end().unwrap_or(i64::MIN)
            && other.start_utc < self.end().unwrap_or(i64::MIN)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hold {
    Clock,
    Zone,
    Invalid,
    Past,
    Taken,
    Store,
    Receipt,
    NotFound,
    Cancelled,
    Moved,
}
impl Hold {
    fn code(self) -> &'static str {
        match self {
            Self::Clock => "clock_unavailable",
            Self::Zone => "zone_unknown",
            Self::Invalid => "invalid_slot",
            Self::Past => "slot_past",
            Self::Taken => "slot_taken",
            Self::Store => "book_unavailable",
            Self::Receipt => "receipt_failed",
            Self::NotFound => "booking_not_found",
            Self::Cancelled => "booking_is_cancelled",
            Self::Moved => "booking_was_moved",
        }
    }
    pub fn owner_message(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Self::Clock, Lang::English) => "The time is unavailable. Please try again.",
            (Self::Clock, Lang::Indonesian) => "Waktu tidak tersedia. Silakan coba lagi.",
            (Self::Zone, Lang::English) => "Please choose WIB, WITA or WIT.",
            (Self::Zone, Lang::Indonesian) => "Silakan pilih WIB, WITA, atau WIT.",
            (Self::Invalid, Lang::English) => "Please check the booking time and date.",
            (Self::Invalid, Lang::Indonesian) => "Silakan periksa waktu dan tanggal pemesanan.",
            (Self::Past, Lang::English) => "That time has passed. Please choose another.",
            (Self::Past, Lang::Indonesian) => "Waktu itu sudah lewat. Silakan pilih waktu lain.",
            (Self::Taken, Lang::English) => "That time is already booked. Please choose another.",
            (Self::Taken, Lang::Indonesian) => "Waktu itu sudah dipesan. Silakan pilih waktu lain.",
            (Self::Store, Lang::English) => "Bookings are unavailable. Please try again.",
            (Self::Store, Lang::Indonesian) => {
                "Daftar pemesanan tidak tersedia. Silakan coba lagi."
            }
            (Self::Receipt, Lang::English) => {
                "The booking could not be recorded. Please try again."
            }
            (Self::Receipt, Lang::Indonesian) => {
                "Pemesanan tidak dapat dicatat. Silakan coba lagi."
            }
            (Self::NotFound, Lang::English) => "I cannot find that booking.",
            (Self::NotFound, Lang::Indonesian) => "Saya tidak menemukan pemesanan itu.",
            (Self::Cancelled, Lang::English) => "That booking was cancelled.",
            (Self::Cancelled, Lang::Indonesian) => "Pemesanan itu sudah dibatalkan.",
            (Self::Moved, Lang::English) => "That booking was moved. Use its new time.",
            (Self::Moved, Lang::Indonesian) => {
                "Pemesanan itu sudah dipindahkan. Gunakan waktu barunya."
            }
        }
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum BookingResult {
    Booked,
    AlreadyBooked,
    Held(Hold),
    Unavailable(Vec<Slot>),
}
#[derive(Clone, Debug)]
struct Scheduled {
    booking: Booking,
    slot: Slot,
}
#[derive(Default)]
pub struct BookingBook {
    slots: Mutex<BTreeMap<String, Scheduled>>,
}

// Receipts that say where a booking stands. A restart empties the book, and these keep a
// cancelled or moved booking from coming back.
const MARK_AGENT: &str = "booking_change";
pub(crate) const CANCELLED_IN_TIME: &str = "booking_cancelled_in_time";
pub(crate) const CANCELLED_LATE: &str = "booking_cancelled_late";
pub(crate) const CANCELLED_NO_RULE: &str = "booking_cancelled_no_rule";
pub(crate) const MOVED: &str = "booking_moved";
pub(crate) const MOVED_LATE: &str = "booking_moved_late";

/// One receipt about one booking: what happened, and a hash of the facts it happened to.
pub(crate) struct Mark {
    pub action: String,
    pub detail: String,
}

impl Mark {
    pub(crate) fn is_cancel(&self) -> bool {
        [CANCELLED_IN_TIME, CANCELLED_LATE, CANCELLED_NO_RULE].contains(&self.action.as_str())
    }
}

pub(crate) fn digest(facts: &serde_json::Value) -> Result<String, Hold> {
    Ok(sha256_hex(
        canonical_json(facts).map_err(|_| Hold::Receipt)?.as_bytes(),
    ))
}

fn slot_digest(id: &str, slot: &Slot) -> Result<String, Hold> {
    digest(&json!([
        id,
        slot.owner,
        slot.start_utc.to_string(),
        slot.length_minutes.to_string(),
        slot.timezone.label(),
    ]))
}

/// The marks for one booking, oldest first. An unreadable or broken ledger is a hold.
pub(crate) fn marks<S: Store>(ledger: &Ledger<S>, id: &str) -> Result<Vec<Mark>, Hold> {
    let entries = ledger.store().entries().map_err(|_| Hold::Receipt)?;
    verify(&entries).map_err(|_| Hold::Receipt)?;
    let about = digest(&json!(["booking", id]))?;
    Ok(entries
        .iter()
        .filter_map(|e| {
            let f = e.fields();
            let text = |k: &str| f.get(k).and_then(|v| v.as_str());
            (text("agent") == Some(MARK_AGENT) && text("conversation_id") == Some(&about)).then(
                || Mark {
                    action: text("action").unwrap_or_default().to_string(),
                    detail: text("trace_hash").unwrap_or_default().to_string(),
                },
            )
        })
        .collect())
}

pub(crate) fn write_mark<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: i64,
    id: &str,
    action: &str,
    detail: &str,
) -> Result<(), Hold> {
    append_checked(
        ledger,
        scanner,
        &Body::Decision(DecisionBody {
            at: wib_timestamp(now),
            workspace: "bookings".into(),
            run_id: detail.into(),
            agent: MARK_AGENT.into(),
            conversation_id: digest(&json!(["booking", id]))?,
            trace_hash: detail.into(),
            action: Some(action.into()),
            action_class: None,
            subject: None,
        }),
    )
    .map(|_| ())
    .map_err(|_| Hold::Receipt)
}

/// The times from `alternatives` that could really be taken instead of `wanted`.
fn free_of(
    records: &BTreeMap<String, Scheduled>,
    wanted: &Slot,
    alternatives: &[Slot],
    now: i64,
) -> Vec<Slot> {
    alternatives
        .iter()
        .filter(|s| {
            s.valid()
                && s.owner == wanted.owner
                && s.start_utc >= now
                && !s.overlaps(wanted)
                && !records.values().any(|booked| booked.holds(s))
        })
        .cloned()
        .collect()
}

impl Scheduled {
    /// A cancelled booking stays on record and holds no time.
    fn holds(&self, slot: &Slot) -> bool {
        self.booking.status != BookingStatus::Cancelled && self.slot.overlaps(slot)
    }
}

/// True when another live booking of the same customer is on the same date, so a reminder for
/// that date still has a reason to go.
fn shared_day(records: &BTreeMap<String, Scheduled>, id: &str, booking: &Booking) -> bool {
    records.iter().any(|(other, r)| {
        other != id
            && r.booking.status == BookingStatus::Booked
            && r.booking.alias == booking.alias
            && r.booking.date == booking.date
    })
}

pub(crate) struct Released {
    /// It was cancelled before this call.
    pub already: bool,
    /// The cancel mark, which says whether it was in time.
    pub code: String,
}

pub(crate) enum Rescheduled {
    Moved,
    AlreadyThere,
    Unavailable(Vec<Slot>),
}
fn record<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<i64>,
    id: &str,
    slot: &Slot,
    booking: &Booking,
    code: &str,
) -> Result<(), Hold> {
    let entries = ledger.store().entries().map_err(|_| Hold::Receipt)?;
    verify(&entries).map_err(|_| Hold::Receipt)?;
    let hash = sha256_hex(
        canonical_json(&json!([
            id,
            slot.owner,
            slot.start_utc.to_string(),
            slot.length_minutes.to_string(),
            slot.timezone.label(),
            booking.alias,
            booking.date,
            format!("{:?}", booking.status),
            format!("{:?}", booking.consent),
            format!("{:?}", booking.lang),
            code
        ]))
        .map_err(|_| Hold::Receipt)?
        .as_bytes(),
    );
    let at = now
        .filter(|n| n.checked_add(25_200).is_some())
        .map(wib_timestamp)
        .unwrap_or_else(|| "unknown".into());
    append_checked(
        ledger,
        scanner,
        &Body::Decision(DecisionBody {
            at,
            workspace: "bookings".into(),
            run_id: hash.clone(),
            agent: "booking_slot".into(),
            conversation_id: "booking".into(),
            trace_hash: hash,
            action: Some(code.into()),
            action_class: None,
            subject: None,
        }),
    )
    .map_err(|_| Hold::Receipt)?;
    Ok(())
}
fn record_taken<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: i64,
    id: &str,
    slot: &Slot,
    booking: &Booking,
) -> Result<(), Hold> {
    record(
        ledger,
        scanner,
        Some(now),
        id,
        slot,
        booking,
        Hold::Taken.code(),
    )
}
impl BookingBook {
    /// Read the same booking record used by reminders, together with its slot.
    pub fn get(&self, request_id: &str) -> Result<Option<(Booking, Slot)>, Hold> {
        let records = self.slots.lock().map_err(|_| Hold::Store)?;
        Ok(records
            .get(request_id)
            .map(|r| (r.booking.clone(), r.slot.clone())))
    }
    /// The offered times that are still to come and held by no live booking. Read only:
    /// [`BookingBook::book`] stays the authority.
    pub fn open(&self, offered: &[Slot], now: i64) -> Result<Vec<Slot>, Hold> {
        let records = self.slots.lock().map_err(|_| Hold::Store)?;
        Ok(offered
            .iter()
            .filter(|s| s.valid() && s.start_utc >= now)
            .filter(|s| !records.values().any(|booked| booked.holds(s)))
            .cloned()
            .collect())
    }
    /// Writes a receipt under the same lock before creating the booking.
    #[allow(clippy::too_many_arguments)]
    pub fn book<S: Store>(
        &self,
        request_id: &str,
        booking: Booking,
        slot: Slot,
        alternatives: &[Slot],
        now: Option<i64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> BookingResult {
        let Ok(mut records) = self.slots.lock() else {
            return if record(
                ledger,
                scanner,
                now,
                request_id,
                &slot,
                &booking,
                Hold::Store.code(),
            )
            .is_ok()
            {
                BookingResult::Held(Hold::Store)
            } else {
                BookingResult::Held(Hold::Receipt)
            };
        };
        let issue = if now.is_none_or(|n| n.checked_add(25_200).is_none()) {
            Some(Hold::Clock)
        } else if request_id.trim().is_empty()
            || !slot.valid()
            || booking.alias.trim().is_empty()
            || booking.status != BookingStatus::Booked
            || slot
                .display()
                .is_none_or(|s| s.get(..10) != Some(booking.date.as_str()))
        {
            Some(Hold::Invalid)
        } else if slot.start_utc < now.unwrap_or(i64::MAX) {
            Some(Hold::Past)
        } else {
            None
        };
        // A cancelled booking does not come back, and a moved one only at its new time.
        let issue = issue.or_else(|| match marks(ledger, request_id) {
            Err(why) => Some(why),
            Ok(marks) => match marks
                .iter()
                .rev()
                .find(|m| m.is_cancel() || m.action.starts_with(MOVED))
            {
                Some(m) if m.is_cancel() => Some(Hold::Cancelled),
                Some(m) if slot_digest(request_id, &slot).as_ref() != Ok(&m.detail) => {
                    Some(Hold::Moved)
                }
                _ => None,
            },
        });
        let result = if let Some(issue) = issue {
            BookingResult::Held(issue)
        } else if let Some(existing) = records.get(request_id) {
            if existing.slot == slot && existing.booking == booking {
                BookingResult::AlreadyBooked
            } else {
                BookingResult::Held(Hold::Invalid)
            }
        } else if records.values().any(|s| s.holds(&slot)) {
            BookingResult::Unavailable(free_of(
                &records,
                &slot,
                alternatives,
                now.unwrap_or(i64::MAX),
            ))
        } else {
            BookingResult::Booked
        };
        let code = match &result {
            BookingResult::Booked => "slot_booked",
            BookingResult::AlreadyBooked => "already_booked",
            BookingResult::Held(issue) => issue.code(),
            BookingResult::Unavailable(_) => Hold::Taken.code(),
        };
        if record(ledger, scanner, now, request_id, &slot, &booking, code).is_err() {
            return BookingResult::Held(Hold::Receipt);
        }
        if result == BookingResult::Booked {
            records.insert(request_id.into(), Scheduled { booking, slot });
        }
        result
    }

    /// Frees the slot and keeps the record, marked cancelled. `pull` takes back what was queued
    /// for the old date and runs first: if it cannot be recorded, the cancel is not either.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn release<S: Store>(
        &self,
        id: &str,
        detail: &str,
        now: Option<i64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        code: impl FnOnce(i64, bool) -> &'static str,
        pull: impl FnOnce(&mut Ledger<S>, &Booking),
    ) -> Result<Released, Hold> {
        let mut records = self.slots.lock().map_err(|_| Hold::Store)?;
        let marks = marks(ledger, id)?;
        if let Some(done) = marks.iter().find(|m| m.is_cancel()) {
            // A second cancel must be about the same money.
            if done.detail != detail {
                return Err(Hold::Invalid);
            }
            // Says again whether a reminder is still on its way.
            if let Some(r) = records.get(id) {
                if !shared_day(&records, id, &r.booking) {
                    pull(ledger, &r.booking);
                }
            }
            return Ok(Released {
                already: true,
                code: done.action.clone(),
            });
        }
        let record = records.get(id).ok_or(Hold::NotFound)?;
        let now = now.ok_or(Hold::Clock)?;
        if record.slot.start_utc <= now {
            return Err(Hold::Past);
        }
        let moved_late = marks.iter().any(|m| m.action == MOVED_LATE);
        let code = code(record.slot.start_utc, moved_late);
        if !shared_day(&records, id, &record.booking) {
            pull(ledger, &record.booking);
        }
        write_mark(ledger, scanner, now, id, code, detail)?;
        if let Some(record) = records.get_mut(id) {
            record.booking.status = BookingStatus::Cancelled;
        }
        Ok(Released {
            already: false,
            code: code.into(),
        })
    }

    /// Moves a booking to `to`. The old time stays booked unless the new one is free and the move
    /// is recorded.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn reschedule<S: Store>(
        &self,
        id: &str,
        to: Slot,
        alternatives: &[Slot],
        now: Option<i64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        late: impl FnOnce(i64) -> bool,
        pull: impl FnOnce(&mut Ledger<S>, &Booking),
    ) -> Result<Rescheduled, Hold> {
        let mut records = self.slots.lock().map_err(|_| Hold::Store)?;
        if marks(ledger, id)?.iter().any(Mark::is_cancel) {
            return Err(Hold::Cancelled);
        }
        let record = records.get(id).ok_or(Hold::NotFound)?;
        let now = now.ok_or(Hold::Clock)?;
        let date = match to.display() {
            Some(shown) if to.valid() => shown[..10].to_string(),
            _ => return Err(Hold::Invalid),
        };
        if record.slot == to {
            return Ok(Rescheduled::AlreadyThere);
        }
        if record.slot.start_utc <= now || to.start_utc < now {
            return Err(Hold::Past);
        }
        if records.iter().any(|(other, r)| other != id && r.holds(&to)) {
            record_taken(ledger, scanner, now, id, &to, &record.booking)?;
            return Ok(Rescheduled::Unavailable(free_of(
                &records,
                &to,
                alternatives,
                now,
            )));
        }
        let code = if late(record.slot.start_utc) {
            MOVED_LATE
        } else {
            MOVED
        };
        let detail = slot_digest(id, &to)?;
        if date != record.booking.date && !shared_day(&records, id, &record.booking) {
            pull(ledger, &record.booking);
        }
        write_mark(ledger, scanner, now, id, code, &detail)?;
        if let Some(record) = records.get_mut(id) {
            record.slot = to;
            record.booking.date = date;
        }
        Ok(Rescheduled::Moved)
    }
}
