//! T-CN-940: BP-4.3.1, BP-4.3.1.1, BP-4.3.1.2, F-CN-15, F-CN-03,
//! SEQ-CN-15, SEQ-CN-03. Synthetic, in-memory scheduling; no network or database.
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
impl BookingBook {
    /// Read the same booking record used by reminders, together with its slot.
    pub fn get(&self, request_id: &str) -> Result<Option<(Booking, Slot)>, Hold> {
        let records = self.slots.lock().map_err(|_| Hold::Store)?;
        Ok(records
            .get(request_id)
            .map(|r| (r.booking.clone(), r.slot.clone())))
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
        let result = if let Some(issue) = issue {
            BookingResult::Held(issue)
        } else if let Some(existing) = records.get(request_id) {
            if existing.slot == slot && existing.booking == booking {
                BookingResult::AlreadyBooked
            } else {
                BookingResult::Held(Hold::Invalid)
            }
        } else if records.values().any(|s| s.slot.overlaps(&slot)) {
            BookingResult::Unavailable(
                alternatives
                    .iter()
                    .filter(|s| {
                        s.valid()
                            && s.owner == slot.owner
                            && s.start_utc >= now.unwrap_or(i64::MAX)
                            && !s.overlaps(&slot)
                            && !records.values().any(|booked| booked.slot.overlaps(s))
                    })
                    .cloned()
                    .collect(),
            )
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
}
