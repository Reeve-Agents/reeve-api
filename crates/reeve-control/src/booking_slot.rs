//! T-CN-940: BP-4.3.1, BP-4.3.1.1, BP-4.3.1.2, F-CN-15, F-CN-03,
//! SEQ-CN-15, SEQ-CN-03. Synthetic scheduling; no network or database.
//!
//! The book is memory. Which times are taken is also in the receipts, as times and hashes only, so
//! a restart frees nothing. A record that cannot be read offers and books nothing.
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
        // "room " and "room" must not be two rooms.
        !self.owner.is_empty()
            && self.owner.trim() == self.owner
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

// Receipts that say where a booking stands. A restart empties the book, and these keep a time
// taken and a cancelled or moved booking from coming back.
const SLOT_AGENT: &str = "booking_slot";
const BOOKED: &str = "slot_booked";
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
    pub(crate) fn is_move(&self) -> bool {
        [MOVED, MOVED_LATE].contains(&self.action.as_str())
    }

    pub(crate) fn is_cancel(&self) -> bool {
        [CANCELLED_IN_TIME, CANCELLED_LATE, CANCELLED_NO_RULE].contains(&self.action.as_str())
    }
}

pub(crate) fn digest(facts: &serde_json::Value) -> Result<String, Hold> {
    Ok(sha256_hex(
        canonical_json(facts).map_err(|_| Hold::Receipt)?.as_bytes(),
    ))
}

fn booking_key(id: &str) -> Result<String, Hold> {
    digest(&json!(["booking", id]))
}

/// Ties a taken time to one request and one customer, without naming either.
fn holder(id: &str, alias: &str) -> Result<String, Hold> {
    digest(&json!(["holder", id, alias]))
}

/// The slot as receipts hold it: the person or room booked is only a hash.
fn sealed(slot: &Slot) -> Result<Slot, Hold> {
    Ok(Slot {
        owner: digest(&json!(["owner", slot.owner]))?,
        ..slot.clone()
    })
}

/// Where the receipts say one booking stands.
struct Stored {
    holder: String,
    /// Sealed. `None` once cancelled.
    slot: Option<Slot>,
    moved: bool,
}

/// Every booking the receipts know, by [`booking_key`]. One that cannot be read is a hold.
fn stored<S: Store>(ledger: &Ledger<S>) -> Result<BTreeMap<String, Stored>, Hold> {
    let entries = ledger.store().entries().map_err(|_| Hold::Receipt)?;
    verify(&entries).map_err(|_| Hold::Receipt)?;
    let mut all = BTreeMap::new();
    for entry in &entries {
        let f = entry.fields();
        let text = |k: &str| f.get(k).and_then(|v| v.as_str());
        let (Some("decision"), Some(agent), Some(action)) =
            (text("kind"), text("agent"), text("action"))
        else {
            continue;
        };
        let moved = agent == MARK_AGENT && (action == MOVED || action == MOVED_LATE);
        let cancelled = agent == MARK_AGENT
            && [CANCELLED_IN_TIME, CANCELLED_LATE, CANCELLED_NO_RULE].contains(&action);
        if !(moved || cancelled || (agent == SLOT_AGENT && action == BOOKED)) {
            continue;
        }
        let key = text("conversation_id").ok_or(Hold::Receipt)?.to_string();
        let slot = if cancelled {
            None
        } else {
            let read = read_slot(text("trace_hash"), text("subject")).ok_or(Hold::Receipt)?;
            Some(read)
        };
        let holder = text("run_id").ok_or(Hold::Receipt)?.to_string();
        all.insert(
            key,
            Stored {
                holder,
                slot,
                moved,
            },
        );
    }
    Ok(all)
}

/// The reverse of [`write_slot`].
fn read_slot(owner: Option<&str>, times: Option<&str>) -> Option<Slot> {
    let mut parts = times?.split(':');
    let slot = Slot {
        owner: owner?.to_string(),
        start_utc: parts.next()?.parse().ok()?,
        length_minutes: parts.next()?.parse().ok()?,
        timezone: TimeZone::parse(parts.next()?).ok()?,
    };
    (slot.valid() && parts.next().is_none()).then_some(slot)
}

/// One receipt that takes a time: the hashes of who holds it, and the time itself.
#[allow(clippy::too_many_arguments)]
fn write_slot<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: i64,
    id: &str,
    alias: &str,
    agent: &str,
    action: &str,
    slot: &Slot,
) -> Result<(), Hold> {
    let sealed = sealed(slot)?;
    let times = format!(
        "{}:{}:{}",
        sealed.start_utc,
        sealed.length_minutes,
        sealed.timezone.label()
    );
    append_checked(
        ledger,
        scanner,
        &Body::Decision(DecisionBody {
            at: wib_timestamp(now),
            workspace: "bookings".into(),
            run_id: holder(id, alias)?,
            agent: agent.into(),
            conversation_id: booking_key(id)?,
            trace_hash: sealed.owner,
            action: Some(action.into()),
            action_class: None,
            subject: Some(times),
        }),
    )
    .map(|_| ())
    .map_err(|_| Hold::Receipt)
}

/// True when the receipts give the time of `wanted` to a booking other than `except`.
fn taken(all: &BTreeMap<String, Stored>, except: &str, wanted: &Slot) -> Result<bool, Hold> {
    let wanted = sealed(wanted)?;
    Ok(all.iter().any(|(key, s)| {
        key != except && s.slot.as_ref().is_some_and(|held| held.overlaps(&wanted))
    }))
}

/// The marks for one booking, oldest first. An unreadable or broken ledger is a hold.
pub(crate) fn marks<S: Store>(ledger: &Ledger<S>, id: &str) -> Result<Vec<Mark>, Hold> {
    let entries = ledger.store().entries().map_err(|_| Hold::Receipt)?;
    verify(&entries).map_err(|_| Hold::Receipt)?;
    let about = booking_key(id)?;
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
            conversation_id: booking_key(id)?,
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
    all: &BTreeMap<String, Stored>,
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
                && taken(all, "", s) == Ok(false)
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
    pub fn open<S: Store>(
        &self,
        offered: &[Slot],
        now: i64,
        ledger: &Ledger<S>,
    ) -> Result<Vec<Slot>, Hold> {
        let records = self.slots.lock().map_err(|_| Hold::Store)?;
        let all = stored(ledger)?;
        Ok(offered
            .iter()
            .filter(|s| s.valid() && s.start_utc >= now)
            .filter(|s| !records.values().any(|booked| booked.holds(s)))
            .filter(|s| taken(&all, "", s) == Ok(false))
            .cloned()
            .collect())
    }
    /// A live booking of this customer that has not ended yet. A book that cannot be read says
    /// yes, so nothing is erased on a guess (T-DP-945).
    pub(crate) fn has_upcoming(&self, alias: &str, now: u64) -> bool {
        let Ok(records) = self.slots.lock() else {
            return true;
        };
        let now = i64::try_from(now).unwrap_or(i64::MAX);
        records.values().any(|r| {
            r.booking.alias == alias
                && r.booking.status == BookingStatus::Booked
                && r.slot.end().is_none_or(|end| end > now)
        })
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
        // The receipts decide what a restart forgot: a cancelled booking does not come back, a
        // recorded one only as it was, and its time stays taken.
        let known = booking_key(request_id).and_then(|key| {
            let all = stored(ledger)?;
            let mine = match all.get(&key) {
                None => false,
                Some(Stored { slot: None, .. }) => return Err(Hold::Cancelled),
                Some(m) if m.slot != Some(sealed(&slot)?) => {
                    return Err(if m.moved { Hold::Moved } else { Hold::Invalid })
                }
                Some(m) if m.holder != holder(request_id, &booking.alias)? => {
                    return Err(Hold::Invalid)
                }
                Some(_) => true,
            };
            let elsewhere = taken(&all, &key, &slot)?;
            Ok((all, mine, elsewhere))
        });
        let result = if let Some(issue) = issue {
            BookingResult::Held(issue)
        } else {
            match &known {
                Err(why) => BookingResult::Held(*why),
                Ok((all, mine, elsewhere)) => {
                    if let Some(existing) = records.get(request_id) {
                        if existing.slot == slot && existing.booking == booking {
                            BookingResult::AlreadyBooked
                        } else {
                            BookingResult::Held(Hold::Invalid)
                        }
                    } else if *mine {
                        BookingResult::AlreadyBooked
                    } else if *elsewhere || records.values().any(|s| s.holds(&slot)) {
                        BookingResult::Unavailable(free_of(
                            &records,
                            all,
                            &slot,
                            alternatives,
                            now.unwrap_or(i64::MAX),
                        ))
                    } else {
                        BookingResult::Booked
                    }
                }
            }
        };
        let code = match &result {
            BookingResult::Booked => BOOKED,
            BookingResult::AlreadyBooked => "already_booked",
            BookingResult::Held(issue) => issue.code(),
            BookingResult::Unavailable(_) => Hold::Taken.code(),
        };
        let written = if result == BookingResult::Booked {
            write_slot(
                ledger,
                scanner,
                now.unwrap_or_default(),
                request_id,
                &booking.alias,
                SLOT_AGENT,
                BOOKED,
                &slot,
            )
        } else {
            record(ledger, scanner, now, request_id, &slot, &booking, code)
        };
        if written.is_err() {
            return BookingResult::Held(Hold::Receipt);
        }
        // Loading a recorded booking again after a restart puts it back in the book.
        if matches!(result, BookingResult::Booked | BookingResult::AlreadyBooked) {
            records
                .entry(request_id.into())
                .or_insert(Scheduled { booking, slot });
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
        let all = stored(ledger)?;
        if taken(&all, &booking_key(id)?, &to)?
            || records.iter().any(|(other, r)| other != id && r.holds(&to))
        {
            record_taken(ledger, scanner, now, id, &to, &record.booking)?;
            return Ok(Rescheduled::Unavailable(free_of(
                &records,
                &all,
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
        if date != record.booking.date && !shared_day(&records, id, &record.booking) {
            pull(ledger, &record.booking);
        }
        let alias = &record.booking.alias;
        write_slot(ledger, scanner, now, id, alias, MARK_AGENT, code, &to)?;
        if let Some(record) = records.get_mut(id) {
            record.slot = to;
            record.booking.date = date;
        }
        Ok(Rescheduled::Moved)
    }
}
