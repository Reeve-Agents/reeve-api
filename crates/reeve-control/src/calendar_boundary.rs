//! T-CN-944: the calendar connector boundary on a mock calendar (BP-2.2.1.1, BP-4.3.1.1; F-CN-03,
//! SEQ-CN-03, BR-011, BR-031).
//!
//! It reads free and busy times and creates an event, nothing else: no invites, no deletes, no
//! sends. Consent starts inactive. An event is created only inside the hours the owner approved
//! (none until the owner sets them, KEP-17) and never on top of another. Event titles are data:
//! [`CalendarBoundary::busy`] does not return them, and [`CalendarBoundary::title`] returns them
//! quoted and flagged. Every change and refusal writes a receipt with a code and a hash only.

use crate::connector_consent::{require_active_consent, ConnectorBlock};
use crate::memory_facts::{ReceiptBook, ReceiptError};
use crate::role::Role;
use crate::schedule::days_in_month;
use reeve_connectors::{
    validate_request, ActionKind, ConsentAction, ConsentRequest, FakePermissionStore,
};
use reeve_receipts::Store;
use reeve_verify::{tag_untrusted, Lang};
use serde_json::json;

pub const CONNECTOR_ID: &str = "calendar";
pub const READ_ACTION: &str = "calendar.read_free_busy";
pub const CREATE_ACTION: &str = "calendar.create_event";
pub const WORKSPACE: &str = "calendar";

pub fn consent_request() -> ConsentRequest {
    ConsentRequest {
        connector_id: CONNECTOR_ID.into(),
        app_name_en: "Your calendar".into(),
        app_name_id: "Kalender Anda".into(),
        actions: vec![
            ConsentAction {
                id: READ_ACTION.into(),
                kind: ActionKind::Read,
                permission: "calendar:read".into(),
                plain_en: "See which times are free or busy".into(),
                plain_id: "Melihat waktu yang kosong atau terisi".into(),
                ask_first: false,
            },
            ConsentAction {
                id: CREATE_ACTION.into(),
                kind: ActionKind::Write,
                permission: "calendar:write".into(),
                plain_en: "Add a booking inside the hours you approve".into(),
                plain_id: "Menambah jadwal di jam yang Anda setujui".into(),
                ask_first: true,
            },
        ],
        cost_en: Some("No cost".into()),
        cost_id: Some("Tanpa biaya".into()),
    }
}

/// Checks the consent text is accepted by the shared validator. Used by the tests.
pub fn consent_is_valid() -> bool {
    validate_request(&consent_request()).is_ok()
}

/// A time on one day, in minutes after midnight, local time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    /// `YYYY-MM-DD`.
    pub date: String,
    pub start: u16,
    pub end: u16,
}

impl Slot {
    fn is_valid(&self) -> bool {
        let date = self.date.as_bytes();
        let shaped = date.len() == 10
            && date.iter().enumerate().all(|(i, c)| match i {
                4 | 7 => *c == b'-',
                _ => c.is_ascii_digit(),
            });
        let number = |at: std::ops::Range<usize>| self.date[at].parse::<u32>().unwrap_or(0);
        shaped
            && (1..=12).contains(&number(5..7))
            && (1..=days_in_month(i64::from(number(0..4)), number(5..7))).contains(&number(8..10))
            && self.start < self.end
            && self.end <= 24 * 60
    }

    fn overlaps(&self, other: &Slot) -> bool {
        self.date == other.date && self.start < other.end && other.start < self.end
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Event {
    id: String,
    slot: Slot,
    title: String,
    /// The booking this event was made for, when Reeve made it.
    booking: Option<String>,
}

/// An in-memory calendar. No network.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MockCalendar {
    events: Vec<Event>,
    issued: u64,
}

impl MockCalendar {
    pub fn new() -> Self {
        Self::default()
    }

    /// An event that was already in the calendar, with whatever title someone gave it.
    pub fn seed(&mut self, slot: Slot, title: &str) -> String {
        self.push(slot, title, None)
    }

    fn push(&mut self, slot: Slot, title: &str, booking: Option<String>) -> String {
        self.issued += 1;
        let id = format!("event-{}", self.issued);
        self.events.push(Event {
            id: id.clone(),
            slot,
            title: title.to_string(),
            booking,
        });
        id
    }

    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }
}

/// The hours the owner approved for bookings, in minutes after midnight. Starts unset.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ApprovedHours {
    window: Option<(u16, u16)>,
}

impl ApprovedHours {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&mut self, by: Role, open: u16, close: u16) -> Result<(), CalendarRefusal> {
        if !by.may_decide() {
            return Err(CalendarRefusal::NotAllowed);
        }
        if open >= close || close > 24 * 60 {
            return Err(CalendarRefusal::BadTime);
        }
        self.window = Some((open, close));
        Ok(())
    }

    fn check(&self, slot: &Slot) -> Result<(), CalendarRefusal> {
        let (open, close) = self.window.ok_or(CalendarRefusal::NoApprovedHours)?;
        if slot.start < open || slot.end > close {
            return Err(CalendarRefusal::OutsideHours);
        }
        Ok(())
    }
}

/// Why nothing happened in the calendar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CalendarRefusal {
    /// The consent check stopped it.
    Consent(ConnectorBlock),
    NotAllowed,
    BadTime,
    NoApprovedHours,
    OutsideHours,
    /// Another event already has that time.
    Taken,
    /// This booking already has an event at another time.
    BookedElsewhere,
    NotFound,
    NoReceipt(ReceiptError),
}

impl From<ReceiptError> for CalendarRefusal {
    fn from(e: ReceiptError) -> Self {
        CalendarRefusal::NoReceipt(e)
    }
}

impl CalendarRefusal {
    pub fn code(&self) -> &'static str {
        match self {
            CalendarRefusal::Consent(_) => "no_consent",
            CalendarRefusal::NotAllowed => "not_allowed",
            CalendarRefusal::BadTime => "bad_time",
            CalendarRefusal::NoApprovedHours => "no_approved_hours",
            CalendarRefusal::OutsideHours => "outside_hours",
            CalendarRefusal::Taken => "time_taken",
            CalendarRefusal::BookedElsewhere => "booked_elsewhere",
            CalendarRefusal::NotFound => "not_found",
            CalendarRefusal::NoReceipt(_) => "no_receipt",
        }
    }

    pub fn owner_message(&self, lang: Lang) -> String {
        let en = matches!(lang, Lang::English);
        let (a, b) = match self {
            CalendarRefusal::Consent(block) => return block.owner_message(lang).to_string(),
            CalendarRefusal::NotAllowed => (
                "Only the owner or a manager can set booking hours.",
                "Hanya pemilik atau manajer yang bisa mengatur jam jadwal.",
            ),
            CalendarRefusal::BadTime => (
                "That time does not work. Pick a start before the end.",
                "Waktu itu tidak bisa dipakai. Pilih mulai sebelum selesai.",
            ),
            CalendarRefusal::NoApprovedHours => (
                "Set your booking hours first. Nothing was added.",
                "Atur jam jadwal Anda dulu. Tidak ada yang ditambahkan.",
            ),
            CalendarRefusal::OutsideHours => (
                "That time is outside your booking hours. Nothing was added.",
                "Waktu itu di luar jam jadwal Anda. Tidak ada yang ditambahkan.",
            ),
            CalendarRefusal::Taken => (
                "That time is already taken. Nothing was added.",
                "Waktu itu sudah terisi. Tidak ada yang ditambahkan.",
            ),
            CalendarRefusal::BookedElsewhere => (
                "That booking already has another time. Nothing was added.",
                "Jadwal itu sudah punya waktu lain. Tidak ada yang ditambahkan.",
            ),
            CalendarRefusal::NotFound => (
                "I cannot find that calendar entry.",
                "Saya tidak menemukan jadwal itu.",
            ),
            CalendarRefusal::NoReceipt(_) => (
                "Reeve could not record this, so nothing was added.",
                "Reeve tidak bisa mencatatnya, jadi tidak ada yang ditambahkan.",
            ),
        };
        if en { a } else { b }.to_string()
    }
}

/// An event title, as data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventTitle {
    pub quoted: String,
    /// The title reads like an instruction. It is shown with a mark and never followed.
    pub flagged: bool,
}

/// What one calendar action borrows.
pub struct CalendarBoundary<'a, S: Store> {
    pub calendar: &'a mut MockCalendar,
    pub hours: &'a ApprovedHours,
    pub store: &'a FakePermissionStore,
    pub book: ReceiptBook<'a, S>,
    pub workflow_id: &'a str,
}

impl<S: Store> CalendarBoundary<'_, S> {
    fn consent(&self, action: &str) -> Result<(), CalendarRefusal> {
        require_active_consent(
            self.store,
            self.book.ledger,
            CONNECTOR_ID,
            action,
            self.workflow_id,
        )
        .map_err(CalendarRefusal::Consent)
    }

    /// The busy times of one day, earliest first. Times only, never titles.
    pub fn busy(&self, date: &str) -> Result<Vec<Slot>, CalendarRefusal> {
        self.consent(READ_ACTION)?;
        let mut slots: Vec<Slot> = self
            .calendar
            .events
            .iter()
            .filter(|e| e.slot.date == date)
            .map(|e| e.slot.clone())
            .collect();
        slots.sort_by_key(|s| (s.start, s.end));
        Ok(slots)
    }

    /// Whether a time could be booked: inside the approved hours and not taken.
    pub fn is_free(&self, slot: &Slot) -> Result<bool, CalendarRefusal> {
        self.consent(READ_ACTION)?;
        if !slot.is_valid() {
            return Err(CalendarRefusal::BadTime);
        }
        Ok(self.hours.check(slot).is_ok()
            && !self.calendar.events.iter().any(|e| e.slot.overlaps(slot)))
    }

    pub fn title(&self, event_id: &str) -> Result<EventTitle, CalendarRefusal> {
        self.consent(READ_ACTION)?;
        let event = self
            .calendar
            .events
            .iter()
            .find(|e| e.id == event_id)
            .ok_or(CalendarRefusal::NotFound)?;
        let tag = tag_untrusted(&event.title);
        Ok(EventTitle {
            quoted: tag.quoted().to_string(),
            flagged: tag.is_flagged(),
        })
    }

    /// Adds one event for a booking. Asking again for the same booking and time returns the same
    /// event, so a retry never books twice.
    pub fn create(
        &mut self,
        booking: &str,
        slot: Slot,
        title: &str,
    ) -> Result<String, CalendarRefusal> {
        let about = json!({
            "booking": booking,
            "date": slot.date,
            "start": slot.start,
            "end": slot.end,
        });
        match self.check_create(booking, &slot) {
            Ok(Some(existing)) => Ok(existing),
            Ok(None) => {
                self.book
                    .write(WORKSPACE, "calendar_event_created", &about)?;
                Ok(self.calendar.push(slot, title, Some(booking.to_string())))
            }
            Err(why) => {
                // Best effort: a refusal already did nothing.
                let code = format!("calendar_refused_{}", why.code());
                let _ = self.book.write(WORKSPACE, &code, &about);
                Err(why)
            }
        }
    }

    fn check_create(&self, booking: &str, slot: &Slot) -> Result<Option<String>, CalendarRefusal> {
        self.consent(CREATE_ACTION)?;
        if !slot.is_valid() || booking.trim().is_empty() {
            return Err(CalendarRefusal::BadTime);
        }
        if let Some(event) = self
            .calendar
            .events
            .iter()
            .find(|e| e.booking.as_deref() == Some(booking))
        {
            return if event.slot == *slot {
                Ok(Some(event.id.clone()))
            } else {
                Err(CalendarRefusal::BookedElsewhere)
            };
        }
        self.hours.check(slot)?;
        if self.calendar.events.iter().any(|e| e.slot.overlaps(slot)) {
            return Err(CalendarRefusal::Taken);
        }
        Ok(None)
    }
}
