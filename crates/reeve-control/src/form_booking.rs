//! T-CN-950: a mock booking form, its customer record and its booking (BP-2.1.1, BP-4.3.1;
//! F-CN-15, SEQ-CN-15, BR-011).
//!
//! A signed form entry comes through the [`InboundGate`], becomes one customer record and one
//! booking. A repeated entry is dropped. The room or person and the length of a booking are the
//! owner's settings: the form picks only a start time.
//!
//! **The fact that makes it safe:** the form's words are only ever stored. The booking uses its
//! typed start time, zone and consent tick, and the message is Reeve's fixed text.
//!
//! Mock data only. No network, no clock of its own, no model calls.

use crate::booking_reminder::Consent;
use crate::booking_slot::{marks, Hold, Slot, TimeZone};
use crate::booking_take::{Desks, Request, Run, TakeError, Taken};
use crate::customer_record::{normalize_email, normalize_phone, MergeSuggestion};
use crate::inbound_day::plain;
use crate::inbound_gate::{Accepted, HoldReason, InboundEvent, InboundGate, Verdict};
use crate::lead_capture::{LeadChannel, LeadFlowError, LeadIngestOutcome, LeadWorkflow};
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{append_checked, sha256_hex, Body, DecisionBody, Store};
use reeve_verify::Lang;
use serde::Deserialize;
use std::collections::BTreeMap;

/// The event kind a booking form source is registered for.
pub const KIND: &str = "booking_form";
const AGENT: &str = "form_booking";
const DONE: &str = "form_done";

/// What the form may say about the booking. Other fields are ignored.
#[derive(Debug, Deserialize)]
struct Fields {
    #[serde(default)]
    phone: Option<String>,
    #[serde(default)]
    email: Option<String>,
    start_utc: i64,
    zone: String,
    /// The customer's own tick. Anything else counts as not agreed.
    #[serde(default)]
    agree_to_messages: bool,
}

/// The owner's settings for what this form books.
#[derive(Debug, Clone)]
pub struct FormSettings {
    /// The room or person being booked.
    pub resource: String,
    pub length_minutes: u32,
    /// The language of the confirmation.
    pub lang: Lang,
}

#[derive(Debug)]
pub enum FormOutcome {
    Booked {
        alias: String,
        /// "Are these two the same person?" questions this entry raised.
        same_person: Vec<MergeSuggestion>,
        taken: Taken,
    },
    /// This entry was already handled. Nothing changed.
    Repeated,
    HeldAtGate(HoldReason),
    /// Waiting for the source's rate limit. [`FormBooking::release`] takes it later.
    Queued,
    Dropped,
}

#[derive(Debug)]
pub enum FormError {
    /// The form is missing a field or is not readable.
    Unreadable,
    Zone,
    Customer(LeadFlowError),
    /// The customer is saved; the booking did not happen.
    Booking(TakeError),
    Record,
}

impl FormError {
    pub fn owner_message(&self, lang: Lang) -> String {
        let (en, id) = match self {
            FormError::Zone => return Hold::Zone.owner_message(lang).to_string(),
            FormError::Booking(error) => return error.owner_message(lang),
            FormError::Unreadable | FormError::Customer(_) => (
                "A form entry is incomplete. Please check it with the customer.",
                "Ada isian formulir yang belum lengkap. Mohon periksa dengan pelanggan.",
            ),
            FormError::Record => (
                "Reeve could not record this form entry. Please try again.",
                "Reeve tidak bisa mencatat isian formulir ini. Silakan coba lagi.",
            ),
        };
        match lang {
            Lang::English => en,
            Lang::Indonesian => id,
        }
        .to_string()
    }
}

/// The form connector: its customer records and the entries it has handled.
#[derive(Debug)]
pub struct FormBooking {
    leads: LeadWorkflow,
    settings: FormSettings,
    /// Who asked for which time: the booking and the customer's pseudonym. Memory only: the
    /// contact must not go into the ledger, not even as a hash.
    asked: BTreeMap<(String, i64), (String, String)>,
}

fn reference(event: &Accepted) -> String {
    let text = format!("{}\n{}", event.source(), event.event_id());
    format!("form-{}", &sha256_hex(text.as_bytes())[..24])
}

/// The phone or email, in the same shape the customer book keeps it.
fn contact(fields: &Fields) -> Option<String> {
    let phone = fields
        .phone
        .as_deref()
        .and_then(|p| normalize_phone(p).ok());
    phone.or_else(|| {
        fields
            .email
            .as_deref()
            .and_then(|e| normalize_email(e).ok())
    })
}

impl FormBooking {
    /// Starts with no customers (`KEP-17`).
    pub fn new(owner: &str, settings: FormSettings) -> Result<Self, FormError> {
        Ok(Self {
            leads: LeadWorkflow::new(owner).map_err(FormError::Customer)?,
            settings,
            asked: BTreeMap::new(),
        })
    }

    pub fn leads(&self) -> &LeadWorkflow {
        &self.leads
    }

    /// Removes this customer's record and contact (T-DP-945).
    pub(crate) fn merged_with(&self, alias: &str) -> std::collections::BTreeSet<String> {
        self.leads.customers().merged_with(alias)
    }

    pub(crate) fn erase_customer(&mut self, alias: &str) {
        self.asked.retain(|_, (_, who)| who != alias);
        self.leads.customers_mut().erase_customer(alias);
    }

    pub(crate) fn holds_customer(&self, alias: &str) -> bool {
        self.asked.values().any(|(_, who)| who == alias)
            || self.leads.customers().holds_customer(alias)
    }

    fn done<S: Store>(desks: &Desks<'_, S>, reference: &str) -> Result<bool, FormError> {
        let entries = desks
            .ledger
            .store()
            .entries()
            .map_err(|_| FormError::Record)?;
        Ok(entries.iter().any(|e| {
            let f = e.fields();
            let text = |k: &str| f.get(k).and_then(|v| v.as_str());
            text("agent") == Some(AGENT)
                && text("action") == Some(DONE)
                && text("run_id") == Some(reference)
        }))
    }

    /// True when this customer already asked for this time and still has it: that booking was not
    /// cancelled and not moved to another time.
    fn asked_before<S: Store>(
        &self,
        desks: &Desks<'_, S>,
        who: &(String, i64),
        reference: &str,
    ) -> Result<bool, FormError> {
        let Some((first, _)) = self.asked.get(who).filter(|(first, _)| first != reference) else {
            return Ok(false);
        };
        let cancelled = marks(desks.ledger, first)
            .map_err(|_| FormError::Record)?
            .iter()
            .any(|m| m.is_cancel());
        let moved = desks
            .bookings
            .get(first)
            .map_err(|_| FormError::Record)?
            .is_some_and(|(_, slot)| slot.start_utc != who.1);
        Ok(!cancelled && !moved)
    }

    /// Takes one signed form entry. Delivering it again finishes what an earlier try could not.
    pub fn submit<S: Store>(
        &mut self,
        desks: &mut Desks<'_, S>,
        gate: &mut InboundGate,
        event: &InboundEvent,
        offered: &[Slot],
        run: &Run<'_>,
    ) -> Result<FormOutcome, FormError> {
        let accepted = match gate
            .admit(desks.ledger, desks.scanner, desks.now, event)
            .map_err(|_| FormError::Record)?
        {
            Verdict::Accepted(accepted) => accepted,
            Verdict::Duplicate => return Ok(FormOutcome::Repeated),
            Verdict::Held(reason) => return Ok(FormOutcome::HeldAtGate(reason)),
            Verdict::Queued { .. } => return Ok(FormOutcome::Queued),
            Verdict::Dropped => return Ok(FormOutcome::Dropped),
        };
        let outcome = self.handle(desks, &accepted, &event.body, offered, run);
        if outcome.is_err() {
            // Not handled: the same entry delivered again is looked at again, never dropped as
            // a repeat.
            gate.forget(&accepted);
        }
        outcome
    }

    /// Takes the entries that waited out a burst, oldest first. Call it with every sweep: the
    /// sender was told they arrived, so nobody delivers them again. An entry whose step failed
    /// goes back in line; one that cannot be read does not.
    pub fn release<S: Store>(
        &mut self,
        desks: &mut Desks<'_, S>,
        gate: &mut InboundGate,
        offered: &[Slot],
        run: &Run<'_>,
    ) -> Result<Vec<Result<FormOutcome, FormError>>, FormError> {
        let released = gate
            .release_kind(desks.ledger, desks.scanner, desks.now, Some(KIND))
            .map_err(|_| FormError::Record)?;
        let mut done = Vec::with_capacity(released.len());
        let mut again = Vec::new();
        for accepted in released {
            let body = plain(&accepted);
            let outcome = self.handle(desks, &accepted, &body, offered, run);
            if !matches!(
                outcome,
                Ok(_) | Err(FormError::Unreadable | FormError::Zone)
            ) {
                again.push((accepted, body));
            }
            done.push(outcome);
        }
        for (accepted, body) in again.into_iter().rev() {
            gate.put_back(&accepted, body);
        }
        Ok(done)
    }

    fn handle<S: Store>(
        &mut self,
        desks: &mut Desks<'_, S>,
        accepted: &Accepted,
        body: &str,
        offered: &[Slot],
        run: &Run<'_>,
    ) -> Result<FormOutcome, FormError> {
        if accepted.kind() != KIND {
            return Err(FormError::Unreadable);
        }
        let fields: Fields = serde_json::from_str(body).map_err(|_| FormError::Unreadable)?;
        let zone = TimeZone::parse(&fields.zone).map_err(|_| FormError::Zone)?;
        let reference = reference(accepted);
        if Self::done(desks, &reference)? {
            return Ok(FormOutcome::Repeated);
        }
        let who = (
            contact(&fields).ok_or(FormError::Unreadable)?,
            fields.start_utc,
        );
        if self.asked_before(desks, &who, &reference)? {
            return Ok(FormOutcome::Repeated);
        }
        let owner = self.leads.customers().owner().to_string();
        let captured = self
            .leads
            .ingest_admitted(
                &owner,
                LeadChannel::Form,
                accepted,
                body,
                desks.now,
                desks.ledger,
                desks.scanner,
            )
            .map_err(FormError::Customer)?;
        let (alias, same_person) = match captured {
            LeadIngestOutcome::Created {
                record,
                merge_suggestions,
            } => (record.alias, merge_suggestions),
            // Saved by an earlier try of this same entry.
            LeadIngestOutcome::DuplicateDropped {
                existing_alias: Some(alias),
            } => (alias, Vec::new()),
            _ => return Err(FormError::Unreadable),
        };
        let slot = Slot {
            owner: self.settings.resource.clone(),
            start_utc: fields.start_utc,
            length_minutes: self.settings.length_minutes,
            timezone: zone,
        };
        let request = Request {
            request_id: &reference,
            alias: &alias,
            slot,
            consent: if fields.agree_to_messages {
                Consent::Given
            } else {
                Consent::Unknown
            },
            lang: self.settings.lang,
        };
        let taken = desks
            .take(&request, offered, run)
            .map_err(FormError::Booking)?;
        if !matches!(taken, Taken::Unavailable(_)) {
            self.asked.insert(who, (reference.clone(), alias.clone()));
        }
        let now = desks.now.ok_or(FormError::Record)?;
        let body = Body::Decision(DecisionBody {
            at: wib_timestamp(now as i64),
            workspace: "bookings".into(),
            run_id: reference.clone(),
            agent: AGENT.into(),
            conversation_id: reference.clone(),
            trace_hash: sha256_hex(reference.as_bytes()),
            action: Some(DONE.into()),
            action_class: None,
            subject: None,
        });
        append_checked(desks.ledger, desks.scanner, &body).map_err(|_| FormError::Record)?;
        Ok(FormOutcome::Booked {
            alias,
            same_person,
            taken,
        })
    }
}
