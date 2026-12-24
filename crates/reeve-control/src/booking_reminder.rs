//! T-CN-947 (BP-4.3.3, BP-4.3.3.1, BP-4.3.3.2, F-CN-15, F-CN-03, SEQ-CN-15, BR-031, T-CT-921):
//! remind a customer of a booking one day before, and offer a new time after a no-show.
//!
//! **Reminder.** The owner approves the reminder text once ("Approve this reminder text"): the
//! approval is a signed decision tied to the hash of that exact text for one language
//! ([`ReminderDesk::approve_text`]). A reminder is planned only when the booking is still booked,
//! the contact has given consent, the slot is exactly one day after today (WIB), and the text now
//! on the desk is the text the owner approved. Change one letter after approval and nothing is
//! planned until the owner approves again. A declined text, or a decline after an approval, stops
//! every reminder in that language. The text carries the date, the confirm-or-cancel reply option
//! and the AI label (BR-012), and must pass the Validator.
//!
//! **New time.** After a no-show, a gentle message offers to book again. It never scolds and has no
//! approval card (BP-4.3.3.2): the wording is fixed here and checked by tests. It is planned for
//! up to [`NEW_TIME_DAYS`] days after the slot, only with consent.
//!
//! **Sending.** Both go through the outbox and wait out the undo window, and leave only through
//! `dispatch_due_in_scope` with an approved scope (BR-031). They use two workflow ids, so each has
//! its own scope and the owner approves each. Each message has one key per booking, so a second run
//! on the same day sends nothing new. [`withdraw`] takes a staged message back when the booking is
//! cancelled before the window closes, and a booking made after that gets its own reminder. The
//! owner's own undo stays final. Receipts carry codes and hashes only, never text, names or
//! contacts.
//!
//! Mock data only, in memory. Library only: no network, no clock of its own (the caller passes
//! `now`), no model calls.

use crate::autonomy::class_code;
use crate::global_pause::{credential_ok, PasskeyRecord};
use crate::limits::{ActionClass, Level};
use crate::outbox::{
    IdempotencyKey, ItemStatus, KeyParts, Origin, Outbox, OutboxError, Queued, StageRequest,
    UndoRefused, UNDO_WINDOW_SECS,
};
use crate::role::Role;
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{
    append_checked, canonical_json, sha256_hex, short_id, Body, DecisionBody, GuardError, Ledger,
    PiiScanner, Store,
};
use reeve_verify::ledger_bridge::{append_decision, decisions_for, BridgeError, DecisionRecord};
use reeve_verify::validator::Facts;
use reeve_verify::{draft_hash, Gate, GateError, Lang, OwnerDecision};
use serde_json::json;

/// The agent name on receipts.
pub const AGENT: &str = "booking_reminder";
/// The workspace name on receipts.
pub const WORKSPACE: &str = "bookings";
/// The workflow id of the reminder. One scope for it.
pub const REMINDER_WORKFLOW: &str = "booking-reminder";
/// The workflow id of the new-time offer. One scope for it.
pub const NEW_TIME_WORKFLOW: &str = "booking-new-time";
/// The rulebook name on the owner's decision about a text.
pub const TEXT_RULEBOOK: &str = "booking_reminder_text";
/// How many days after a missed slot the offer may still go out.
pub const NEW_TIME_DAYS: i64 = 3;
/// Longest message the Validator accepts here, in characters.
pub const MAX_TEXT: usize = 400;
/// The mark on a message taken back for a change to its booking, not by the owner's choice.
const PULLED: &str = "reminder_pulled";
/// The place of the date in a template.
pub const DATE_MARK: &str = "{date}";

const LABEL_EN: &str = "Made with AI assistance.";
const LABEL_ID: &str = "Dibuat dengan bantuan AI.";

/// Where a booking stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BookingStatus {
    Booked,
    Cancelled,
    NoShow,
}

/// The customer's consent to be written to (F-CN-15). Missing consent counts as none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Consent {
    Given,
    Withdrawn,
    Unknown,
}

/// One booking, from the owner's own records. The alias is a pseudonym, never a name or contact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Booking {
    pub alias: String,
    /// `YYYY-MM-DD`.
    pub date: String,
    pub status: BookingStatus,
    pub consent: Consent,
    pub lang: Lang,
}

/// Why nothing was planned. The owner reads these in plain words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skip {
    /// The booking date is not a real date.
    BadDate,
    /// The slot is not one day away.
    NotTheDayBefore,
    /// The booking was cancelled.
    Cancelled,
    /// The customer did not miss this slot, or it is too long ago.
    NotANoShow,
    /// The customer has not agreed to be written to, or took it back.
    NoConsent,
    /// The text on the desk is not the text the owner approved.
    TextNotApproved,
}

impl Skip {
    pub fn code(self) -> &'static str {
        match self {
            Skip::BadDate => "booking_skipped_bad_date",
            Skip::NotTheDayBefore => "booking_skipped_not_day_before",
            Skip::Cancelled => "booking_skipped_cancelled",
            Skip::NotANoShow => "booking_skipped_not_no_show",
            Skip::NoConsent => "booking_skipped_no_consent",
            Skip::TextNotApproved => "booking_skipped_text_not_approved",
        }
    }

    pub fn owner_message(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Skip::BadDate, Lang::English) => "This booking has no usable date, so nothing was sent.",
            (Skip::BadDate, Lang::Indonesian) => "Booking ini tidak punya tanggal yang bisa dipakai, jadi tidak ada yang dikirim.",
            (Skip::NotTheDayBefore, Lang::English) => "The booking is not one day away, so no reminder was sent.",
            (Skip::NotTheDayBefore, Lang::Indonesian) => "Booking ini bukan besok, jadi pengingat belum dikirim.",
            (Skip::Cancelled, Lang::English) => "The booking was cancelled, so nothing was sent.",
            (Skip::Cancelled, Lang::Indonesian) => "Booking ini dibatalkan, jadi tidak ada yang dikirim.",
            (Skip::NotANoShow, Lang::English) => "This customer did not miss a recent booking, so no new time was offered.",
            (Skip::NotANoShow, Lang::Indonesian) => "Pelanggan ini tidak melewatkan booking baru-baru ini, jadi waktu baru tidak ditawarkan.",
            (Skip::NoConsent, Lang::English) => "This customer has not agreed to messages, so nothing was sent.",
            (Skip::NoConsent, Lang::Indonesian) => "Pelanggan ini belum setuju menerima pesan, jadi tidak ada yang dikirim.",
            (Skip::TextNotApproved, Lang::English) => "The reminder text is not approved yet. Please approve this reminder text first.",
            (Skip::TextNotApproved, Lang::Indonesian) => "Teks pengingat belum disetujui. Mohon setujui teks pengingat ini dulu.",
        }
    }
}

/// Why a step failed.
#[derive(Debug)]
pub enum BookingError {
    ClockUnavailable,
    /// The template is missing the date, the AI label, the confirm-or-cancel option, or is too
    /// long. The text names the missing piece.
    BadTemplate(&'static str),
    /// Only the owner decides.
    WrongRole,
    /// A passkey is needed.
    NoPasskey,
    /// There is no template for this language on the desk.
    NoTemplate,
    /// The text did not pass the Validator.
    NotValidated,
    Skipped(Skip),
    Gate(GateError),
    Outbox(OutboxError),
    Decision(BridgeError),
    Receipt(GuardError),
}

impl std::fmt::Display for BookingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BookingError::ClockUnavailable => write!(f, "the clock is not available"),
            BookingError::BadTemplate(w) => write!(f, "template problem: {w}"),
            BookingError::WrongRole => write!(f, "only the owner may decide"),
            BookingError::NoPasskey => write!(f, "a passkey is needed"),
            BookingError::NoTemplate => write!(f, "no text for this language"),
            BookingError::NotValidated => write!(f, "the text did not pass the check"),
            BookingError::Skipped(s) => write!(f, "{}", s.code()),
            BookingError::Gate(e) => write!(f, "check failed: {e}"),
            BookingError::Outbox(e) => write!(f, "not queued: {e}"),
            BookingError::Decision(e) => write!(f, "decision not stored: {e:?}"),
            BookingError::Receipt(e) => write!(f, "receipt not written: {e}"),
        }
    }
}

impl std::error::Error for BookingError {}

/// A reminder text with a place for the date. The owner approves this exact text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReminderTemplate {
    lang: Lang,
    text: String,
}

impl ReminderTemplate {
    /// The wording Reeve proposes.
    pub fn proposed(lang: Lang) -> ReminderTemplate {
        let text = match lang {
            Lang::English => "Reminder: you have a booking on {date}. Reply CONFIRM to keep it or CANCEL to cancel it. Made with AI assistance.",
            Lang::Indonesian => "Pengingat: Anda punya booking pada {date}. Balas KONFIRMASI untuk memastikan atau BATAL untuk membatalkan. Dibuat dengan bantuan AI.",
        };
        ReminderTemplate {
            lang,
            text: text.to_string(),
        }
    }

    /// The owner's own wording. It must hold the date place, the AI label and both reply options.
    pub fn custom(lang: Lang, text: &str) -> Result<ReminderTemplate, BookingError> {
        let lower = text.to_lowercase();
        let (confirm, cancel, label) = match lang {
            Lang::English => ("confirm", "cancel", LABEL_EN),
            Lang::Indonesian => ("konfirmasi", "batal", LABEL_ID),
        };
        if text.matches(DATE_MARK).count() != 1 {
            return Err(BookingError::BadTemplate("the date place"));
        }
        if !lower.contains(&label.to_lowercase()) {
            return Err(BookingError::BadTemplate("the AI label"));
        }
        if !lower.contains(confirm) || !lower.contains(cancel) {
            return Err(BookingError::BadTemplate("the confirm or cancel option"));
        }
        if text.chars().count() > MAX_TEXT {
            return Err(BookingError::BadTemplate("the length"));
        }
        Ok(ReminderTemplate {
            lang,
            text: text.to_string(),
        })
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// The hash the owner's approval is tied to.
    pub fn hash(&self) -> String {
        draft_hash(&self.text)
    }

    fn render(&self, date: &str) -> String {
        self.text.replace(DATE_MARK, date)
    }
}

/// The gentle offer after a no-show. Fixed wording: no scolding, no pressure, one way to answer.
fn new_time_text(lang: Lang, date: &str) -> String {
    match lang {
        Lang::English => format!("We missed you on {date}. If you would still like to come, reply to this message and we will gladly offer you a new time. Made with AI assistance."),
        Lang::Indonesian => format!("Kami tidak bertemu Anda pada {date}. Jika Anda masih ingin datang, balas pesan ini dan kami dengan senang hati menawarkan waktu baru. Dibuat dengan bantuan AI."),
    }
}

/// One message ready to go through the gate and the outbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planned {
    pub kind: Kind,
    pub parts: KeyParts,
    pub text: String,
}

/// Which message it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Reminder,
    NewTime,
}

impl Kind {
    fn code(self) -> &'static str {
        match self {
            Kind::Reminder => "reminder",
            Kind::NewTime => "new_time",
        }
    }
}

/// The reminder texts, one per language.
#[derive(Debug, Default)]
pub struct ReminderDesk {
    templates: Vec<ReminderTemplate>,
}

impl ReminderDesk {
    pub fn new() -> ReminderDesk {
        ReminderDesk::default()
    }

    /// Put a text on the desk, replacing the one for its language. An approval belongs to the old
    /// text, so the new one waits for its own.
    pub fn set(&mut self, template: ReminderTemplate) {
        self.templates.retain(|t| t.lang != template.lang);
        self.templates.push(template);
    }

    pub fn template(&self, lang: Lang) -> Option<&ReminderTemplate> {
        self.templates.iter().find(|t| t.lang == lang)
    }

    /// "Approve this reminder text": the owner signs the exact text on the desk for one language.
    pub fn approve_text<S: Store>(
        &self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        role: Role,
        passkey: Option<PasskeyRecord<'_>>,
        lang: Lang,
    ) -> Result<(), BookingError> {
        self.decide(
            ledger,
            scanner,
            now,
            role,
            passkey,
            lang,
            OwnerDecision::Approved,
        )
    }

    /// The owner says no to the text on the desk. It stops reminders in that language, also if it
    /// was approved before.
    pub fn decline_text<S: Store>(
        &self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        role: Role,
        passkey: Option<PasskeyRecord<'_>>,
        lang: Lang,
    ) -> Result<(), BookingError> {
        self.decide(
            ledger,
            scanner,
            now,
            role,
            passkey,
            lang,
            OwnerDecision::Declined,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn decide<S: Store>(
        &self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        role: Role,
        passkey: Option<PasskeyRecord<'_>>,
        lang: Lang,
        decision: OwnerDecision,
    ) -> Result<(), BookingError> {
        if !role.may_decide() {
            return Err(BookingError::WrongRole);
        }
        let now = now.ok_or(BookingError::ClockUnavailable)?;
        let record = passkey
            .filter(|p| credential_ok(p.credential_id))
            .ok_or(BookingError::NoPasskey)?;
        let template = self.template(lang).ok_or(BookingError::NoTemplate)?;
        let at = wib_timestamp(now as i64);
        append_decision(
            ledger,
            scanner,
            &DecisionRecord {
                at: &at,
                rulebook_id: TEXT_RULEBOOK,
                version_hash: &template.hash(),
                credential_id: record.credential_id,
                decision,
            },
        )
        .map(|_| ())
        .map_err(BookingError::Decision)
    }

    /// True when the owner's latest decision on the text now on the desk is a yes.
    pub fn is_approved<S: Store>(&self, ledger: &Ledger<S>, lang: Lang) -> bool {
        let Some(template) = self.template(lang) else {
            return false;
        };
        let Ok(entries) = ledger.store().entries() else {
            return false;
        };
        decisions_for(&entries, &template.hash())
            .last()
            .is_some_and(|(_, d)| *d == OwnerDecision::Approved)
    }

    /// Plan the reminder for one booking, or say why not. `version_hash` is the approved version of
    /// the reminder workflow (64 hex).
    pub fn plan_reminder<S: Store>(
        &self,
        ledger: &Ledger<S>,
        now: u64,
        version_hash: &str,
        booking: &Booking,
    ) -> Result<Planned, Skip> {
        let (today, slot) = days_of(now, &booking.date).ok_or(Skip::BadDate)?;
        match booking.status {
            BookingStatus::Cancelled => return Err(Skip::Cancelled),
            BookingStatus::NoShow => return Err(Skip::NotTheDayBefore),
            BookingStatus::Booked => {}
        }
        if booking.consent != Consent::Given {
            return Err(Skip::NoConsent);
        }
        if slot - today != 1 {
            return Err(Skip::NotTheDayBefore);
        }
        if !self.is_approved(ledger, booking.lang) {
            return Err(Skip::TextNotApproved);
        }
        let template = self.template(booking.lang).ok_or(Skip::TextNotApproved)?;
        Ok(Planned {
            kind: Kind::Reminder,
            parts: parts_for(REMINDER_WORKFLOW, version_hash, booking),
            text: template.render(&booking.date),
        })
    }
}

/// Plan the new-time offer for one booking, or say why not.
pub fn plan_new_time(now: u64, version_hash: &str, booking: &Booking) -> Result<Planned, Skip> {
    let (today, slot) = days_of(now, &booking.date).ok_or(Skip::BadDate)?;
    match booking.status {
        BookingStatus::Cancelled => return Err(Skip::Cancelled),
        BookingStatus::Booked => return Err(Skip::NotANoShow),
        BookingStatus::NoShow => {}
    }
    if booking.consent != Consent::Given {
        return Err(Skip::NoConsent);
    }
    if !(0..=NEW_TIME_DAYS).contains(&(today - slot)) {
        return Err(Skip::NotANoShow);
    }
    Ok(Planned {
        kind: Kind::NewTime,
        parts: parts_for(NEW_TIME_WORKFLOW, version_hash, booking),
        text: new_time_text(booking.lang, &booking.date),
    })
}

fn parts_for(workflow: &str, version_hash: &str, booking: &Booking) -> KeyParts {
    KeyParts {
        workflow_id: workflow.to_string(),
        version_hash: version_hash.to_string(),
        tenant_alias: booking.alias.clone(),
        action_class: ActionClass::OutboundMessage,
        due_slot: booking.date.clone(),
    }
}

/// Check the text with the Validator and the gate, then put it in the outbox. It waits out the
/// undo window and leaves only through scoped dispatch. A second call for the same booking and
/// kind adds nothing.
pub fn stage<S: Store>(
    outbox: &mut Outbox,
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    run_id: &str,
    planned: &Planned,
) -> Result<Queued, BookingError> {
    let at = now.ok_or(BookingError::ClockUnavailable)?;
    let facts = Facts {
        max_length: MAX_TEXT,
        ..Facts::default()
    };
    Gate::new(&facts)
        .check(
            ledger,
            scanner,
            &wib_timestamp(at as i64),
            run_id,
            &planned.text,
        )
        .map_err(BookingError::Gate)?;
    let request = StageRequest {
        run_id,
        parts: planned.parts.clone(),
        text: &planned.text,
        supplied_key: None,
        origin: Origin::Auto(Level::Do),
    };
    let mut queued = outbox
        .stage(ledger, scanner, Some(at), &request)
        .map_err(BookingError::Outbox)?;
    // A key whose message was taken back for a cancel or move does not count: use the next one.
    let mut round = 0u32;
    while let Queued::Duplicate(key) = &queued {
        if !pulled(ledger, key).map_err(BookingError::Outbox)? {
            break;
        }
        round += 1;
        let again = format!("{}.again-{round}", planned.parts.due_slot);
        queued = outbox
            .stage_for_order(ledger, scanner, Some(at), &request, &again)
            .map_err(BookingError::Outbox)?;
    }
    if matches!(queued, Queued::New(_)) {
        note(
            ledger,
            scanner,
            at,
            run_id,
            &planned.parts,
            planned.kind.code(),
        )?;
    }
    Ok(queued)
}

/// Plan and stage the reminder for one booking, and write a code receipt when it is skipped.
#[allow(clippy::too_many_arguments)]
pub fn remind<S: Store>(
    desk: &ReminderDesk,
    outbox: &mut Outbox,
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    run_id: &str,
    version_hash: &str,
    booking: &Booking,
) -> Result<Queued, BookingError> {
    let at = now.ok_or(BookingError::ClockUnavailable)?;
    match desk.plan_reminder(ledger, at, version_hash, booking) {
        Ok(planned) => stage(outbox, ledger, scanner, now, run_id, &planned),
        Err(skip) => skipped(
            ledger,
            scanner,
            at,
            run_id,
            REMINDER_WORKFLOW,
            booking,
            skip,
        ),
    }
}

/// Plan and stage the new-time offer for one booking, and write a code receipt when it is skipped.
pub fn offer_new_time<S: Store>(
    outbox: &mut Outbox,
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    run_id: &str,
    version_hash: &str,
    booking: &Booking,
) -> Result<Queued, BookingError> {
    let at = now.ok_or(BookingError::ClockUnavailable)?;
    match plan_new_time(at, version_hash, booking) {
        Ok(planned) => stage(outbox, ledger, scanner, now, run_id, &planned),
        Err(skip) => skipped(
            ledger,
            scanner,
            at,
            run_id,
            NEW_TIME_WORKFLOW,
            booking,
            skip,
        ),
    }
}

/// The booking was cancelled after the message was staged: take it back while the undo window is
/// still open. After the window it cannot be taken back, and the error says so.
pub fn withdraw<S: Store>(
    outbox: &mut Outbox,
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    key: &IdempotencyKey,
) -> Result<(), UndoRefused> {
    // Written before the undo and counted only together with it, so a failure leaves no gap.
    let waiting = now.filter(|at| {
        outbox
            .get(key)
            .is_some_and(|i| i.status == ItemStatus::Staged && i.due_at > *at)
    });
    if let Some(at) = waiting {
        let body = Body::Decision(DecisionBody {
            at: wib_timestamp(at as i64),
            workspace: WORKSPACE.to_string(),
            run_id: key.as_str().to_string(),
            agent: AGENT.to_string(),
            conversation_id: key.as_str().to_string(),
            trace_hash: sha256_hex(format!("{PULLED}\n{}", key.as_str()).as_bytes()),
            action: Some(PULLED.to_string()),
            action_class: None,
            subject: None,
        });
        append_checked(ledger, scanner, &body).map_err(UndoRefused::Receipt)?;
    }
    outbox
        .undo(ledger, scanner, now, key, Level::Do)
        .map(|_| ())
}

/// True when the message under `key` was taken back for a change to its booking.
fn pulled<S: Store>(ledger: &Ledger<S>, key: &IdempotencyKey) -> Result<bool, OutboxError> {
    let entries = ledger
        .store()
        .entries()
        .map_err(|_| OutboxError::LedgerUntrusted)?;
    let (mut marked, mut undone) = (false, false);
    for entry in &entries {
        let f = entry.fields();
        let is = |k: &str, want: &str| f.get(k).and_then(|v| v.as_str()) == Some(want);
        marked |= is("agent", AGENT) && is("action", PULLED) && is("conversation_id", key.as_str());
        undone |= is("event", "outbox_undone") && is("operation_id", key.as_str());
    }
    Ok(marked && undone)
}

fn skipped<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    at: u64,
    run_id: &str,
    workflow: &str,
    booking: &Booking,
    skip: Skip,
) -> Result<Queued, BookingError> {
    let parts = KeyParts {
        workflow_id: workflow.to_string(),
        version_hash: String::new(),
        tenant_alias: booking.alias.clone(),
        action_class: ActionClass::OutboundMessage,
        due_slot: booking.date.clone(),
    };
    note(ledger, scanner, at, run_id, &parts, skip.code())?;
    Err(BookingError::Skipped(skip))
}

/// One receipt: a code and a hash of the workflow, alias and slot. No text, name or contact.
fn note<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: u64,
    run_id: &str,
    parts: &KeyParts,
    action: &str,
) -> Result<(), BookingError> {
    let trace = sha256_hex(
        canonical_json(&json!({
            "workflow": parts.workflow_id,
            "alias": parts.tenant_alias,
            "slot": parts.due_slot,
            "action": action,
        }))
        .unwrap_or_default()
        .as_bytes(),
    );
    let body = Body::Decision(DecisionBody {
        at: wib_timestamp(now as i64),
        workspace: WORKSPACE.to_string(),
        run_id: run_id.to_string(),
        agent: AGENT.to_string(),
        conversation_id: short_id(&sha256_hex(parts.tenant_alias.as_bytes()), 16),
        trace_hash: trace,
        action: Some(action.to_string()),
        action_class: Some(class_code(ActionClass::OutboundMessage).to_string()),
        subject: None,
    });
    append_checked(ledger, scanner, &body)
        .map(|_| ())
        .map_err(BookingError::Receipt)
}

/// From when a queued reminder or new-time offer is over (T-PL-955): the reminder once the day of
/// the booking has begun, the offer once its days are past. A message queued just before midnight
/// still gets its ten minutes. `None` for any other message.
pub(crate) fn over_from(parts: &KeyParts) -> Option<u64> {
    let after = match parts.workflow_id.as_str() {
        REMINDER_WORKFLOW => 0,
        NEW_TIME_WORKFLOW => NEW_TIME_DAYS + 1,
        _ => return None,
    };
    let midnight = (day_number(&parts.due_slot)? + after) * 86_400 - WIB_OFFSET_SECS;
    Some(
        u64::try_from(midnight)
            .ok()?
            .saturating_add(UNDO_WINDOW_SECS),
    )
}

// --- dates (WIB, no clock of our own) ---

const WIB_OFFSET_SECS: i64 = 7 * 3600;

/// Days since 1970-01-01 for a calendar date (proleptic Gregorian).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The day number of a `YYYY-MM-DD` date, or `None` if it is not a real date.
pub(crate) fn day_number(date: &str) -> Option<i64> {
    let b = date.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let num = |r: std::ops::Range<usize>| -> Option<i64> {
        let s = &date[r];
        s.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| s.parse().ok())?
    };
    let (y, m, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    if !(1..=12).contains(&m) || d < 1 {
        return None;
    }
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let last = match m {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    (d <= last).then(|| days_from_civil(y, m, d))
}

/// Today in WIB and the booking day, as day numbers.
fn days_of(now: u64, date: &str) -> Option<(i64, i64)> {
    let today = (now as i64 + WIB_OFFSET_SECS).div_euclid(86_400);
    Some((today, day_number(date)?))
}
