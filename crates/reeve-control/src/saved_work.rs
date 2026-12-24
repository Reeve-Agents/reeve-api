//! T-PL-951 (F-PL-02, F-CT-01, BR-003, BR-031): what waits for a person or for its ten minutes,
//! written down and read back after a restart.
//!
//! [`SavedWork::of`] takes the waiting messages, the open cards and the customers' questions of one
//! [`Day`]. [`bring_back`] puts them on the desks again.
//!
//! **The fact that makes it safe:** the saved text decides nothing. A message comes back only when
//! the receipts show that exactly this text was queued at exactly this time, and its state (sent,
//! taken back, unsure) is read from the receipts, never from here. A card comes back only for a
//! text that passed its check. So a changed file can lose work, and Reeve says so, but it cannot
//! make a message leave.
//!
//! What was sent or taken back is not kept: the receipts already hold it. Library only: no file,
//! no clock of its own.

use crate::dispatch::{DispatchError, Held};
use crate::inbound_day::Day;
use crate::inbound_gate::InboundGate;
use crate::limits::{ActionClass, Level};
use crate::outbox::{
    admit, class_name, declined_in_ledger, Approval, IdempotencyKey, ItemStatus, KeyParts, Origin,
    OutboxItem, UNDO_WINDOW_SECS,
};
use crate::outbox_gate::{ApproveCard, AskDesk, PendingApproval};
use crate::owner_question::{Pending as Question, QuestionDesk};
use crate::send_record::{recover, send_trail, SendState};
use crate::stop_question::StopDesk;
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{Ledger, PiiScanner, Store};
use reeve_verify::draft_hash;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Parts {
    workflow_id: String,
    version_hash: String,
    alias: String,
    class: String,
    slot: String,
}

impl Parts {
    fn of(p: &KeyParts) -> Parts {
        Parts {
            workflow_id: p.workflow_id.clone(),
            version_hash: p.version_hash.clone(),
            alias: p.tenant_alias.clone(),
            class: class_name(p.action_class).to_string(),
            slot: p.due_slot.clone(),
        }
    }

    fn back(&self) -> Option<KeyParts> {
        let action_class = [
            ActionClass::OutboundMessage,
            ActionClass::MoneyChange,
            ActionClass::AlwaysAsk,
            ActionClass::Deletion,
            ActionClass::Other,
        ]
        .into_iter()
        .find(|c| class_name(*c) == self.class)?;
        Some(KeyParts {
            workflow_id: self.workflow_id.clone(),
            version_hash: self.version_hash.clone(),
            tenant_alias: self.alias.clone(),
            action_class,
            due_slot: self.slot.clone(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedMessage {
    key: String,
    parts: Parts,
    text: String,
    queued_at: u64,
    /// The level it ran at by itself. `None`: the owner said yes to this message.
    alone_at: Option<Level>,
    resend_of: Option<String>,
    order_ref: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedCard {
    key: String,
    run_id: String,
    parts: Parts,
    text: String,
    asked_at: u64,
    card: ApproveCard,
    order_ref: Option<String>,
    earlier: Option<(String, String)>,
}

/// Everything on one day's desks that a restart would lose.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedWork {
    messages: Vec<SavedMessage>,
    cards: Vec<SavedCard>,
    questions: Vec<Question>,
    origins: BTreeMap<String, String>,
    /// The words of the open "did they ask us to stop?" questions.
    #[serde(default)]
    stop_words: BTreeMap<String, (String, String)>,
}

/// The desks after a restart, and what the owner should hear about.
#[derive(Debug)]
pub struct Back {
    pub day: Day,
    /// Sends that were cut off, now or earlier: nobody knows if they arrived. Open a card for each
    /// with [`crate::unknown_answer::UnknownDesk::raise`].
    pub unsure: Vec<IdempotencyKey>,
    /// Saved work the receipts do not back. It is gone from the desks and nothing of it leaves.
    pub left_out: Vec<(IdempotencyKey, Held)>,
}

impl SavedWork {
    /// The cards that were open: the key, the run, who it is for and the text.
    pub fn open_cards(
        &self,
    ) -> impl Iterator<Item = (IdempotencyKey, &str, Option<KeyParts>, &str)> {
        let cards = self.cards.iter();
        cards.map(|c| {
            let key = IdempotencyKey(c.key.clone());
            (key, c.run_id.as_str(), c.parts.back(), c.text.as_str())
        })
    }

    pub fn of(day: &Day) -> SavedWork {
        let text = |k: &IdempotencyKey| k.as_str().to_string();
        SavedWork {
            messages: day
                .outbox
                .items()
                .iter()
                .filter(|i| !matches!(i.status, ItemStatus::Sent | ItemStatus::Undone))
                .map(|i| SavedMessage {
                    key: text(&i.key),
                    parts: Parts::of(&i.parts),
                    text: i.text.clone(),
                    queued_at: i.staged_at,
                    alone_at: match i.origin {
                        Origin::Auto(level) => Some(level),
                        Origin::OwnerApproved(_) => None,
                    },
                    resend_of: i.resend_of.as_ref().map(text),
                    order_ref: i.order_ref.clone(),
                })
                .collect(),
            cards: day
                .approvals
                .pending()
                .iter()
                .map(|p| SavedCard {
                    key: text(&p.key),
                    run_id: p.run_id.clone(),
                    parts: Parts::of(&p.parts),
                    text: p.text.clone(),
                    asked_at: p.asked_at,
                    card: p.card.clone(),
                    order_ref: p.order_ref.clone(),
                    earlier: p.earlier.as_ref().map(|(k, note)| (text(k), note.clone())),
                })
                .collect(),
            questions: day.questions.items().to_vec(),
            origins: day.origins.clone(),
            stop_words: day.stops.saved(),
        }
    }
}

/// When and with which text a message was queued, from its receipt.
fn queued<S: Store>(ledger: &Ledger<S>, key: &str) -> Option<(String, String)> {
    let entries = ledger.store().entries().ok()?;
    entries.iter().find_map(|e| {
        let f = e.fields();
        let text = |k: &str| f.get(k).and_then(|v| v.as_str());
        (text("kind") == Some("lifecycle")
            && text("event") == Some("outbox_staged")
            && text("operation_id") == Some(key))
        .then(|| Some((text("at")?.to_string(), text("receipt_hash")?.to_string())))
        .flatten()
    })
}

/// The Unix seconds of a time as receipts write it, found by asking the one function that writes
/// it, so the two can never read a day differently.
fn seconds(at: &str) -> Option<u64> {
    let (mut low, mut high) = (0i64, 253_402_275_599i64); // the year 9999
    while low < high {
        let mid = low + (high - low) / 2;
        // One fixed shape and one time zone, so later is also later as text.
        if wib_timestamp(mid).as_str() < at {
            low = mid + 1;
        } else {
            high = mid;
        }
    }
    (wib_timestamp(low) == at)
        .then(|| u64::try_from(low).ok())
        .flatten()
}

impl SavedMessage {
    fn back<S: Store>(&self, ledger: &Ledger<S>) -> Result<OutboxItem, Held> {
        let (at, hash) = queued(ledger, &self.key).ok_or(Held::LedgerUntrusted)?;
        let text_hash = draft_hash(&self.text);
        if text_hash != hash {
            return Err(Held::TextChanged);
        }
        // Another time would shorten the ten minutes the owner has.
        let time = i64::try_from(self.queued_at).ok().map(wib_timestamp);
        if time.as_deref() != Some(at.as_str()) {
            return Err(Held::LedgerUntrusted);
        }
        let parts = self.parts.back().ok_or(Held::KeyNotDeclared)?;
        Ok(OutboxItem {
            key: IdempotencyKey(self.key.clone()),
            parts,
            text: self.text.clone(),
            text_hash,
            staged_at: self.queued_at,
            due_at: self.queued_at.saturating_add(UNDO_WINDOW_SECS),
            // Settled from the receipts by `recover`.
            status: ItemStatus::Staged,
            origin: match self.alone_at {
                Some(level) => Origin::Auto(level),
                None => Origin::OwnerApproved(Approval::new()),
            },
            resend_of: self.resend_of.clone().map(IdempotencyKey),
            order_ref: self.order_ref.clone(),
            checked_at: None,
        })
    }
}

/// What one saved card becomes.
enum Card {
    Open(Box<PendingApproval>),
    /// The owner had said yes, and the program ended before that was saved here.
    Queued(Box<SavedMessage>),
    Settled,
}

impl SavedCard {
    fn back<S: Store>(&self, ledger: &Ledger<S>) -> Result<Card, Held> {
        let parts = self.parts.back().ok_or(Held::KeyNotDeclared)?;
        // The same door as for a new message: this run, this exact text, a key from its own parts.
        let key = admit(
            ledger,
            &self.run_id,
            &parts,
            self.order_ref.as_deref(),
            &self.text,
            Some(&self.key),
        )
        .map_err(|_| Held::TextChanged)?;
        if let Some((at, _)) = queued(ledger, &self.key) {
            return Ok(match send_trail(ledger, &key).map(|t| t.state) {
                Some(SendState::Undone | SendState::Sent) => Card::Settled,
                _ => Card::Queued(Box::new(SavedMessage {
                    key: self.key.clone(),
                    parts: self.parts.clone(),
                    text: self.text.clone(),
                    queued_at: seconds(&at).ok_or(Held::LedgerUntrusted)?,
                    alone_at: None,
                    resend_of: None,
                    order_ref: self.order_ref.clone(),
                })),
            });
        }
        if self.order_ref.is_some()
            && declined_in_ledger(ledger, &key).map_err(|_| Held::LedgerUntrusted)?
        {
            return Ok(Card::Settled);
        }
        Ok(Card::Open(Box::new(PendingApproval {
            key,
            run_id: self.run_id.clone(),
            parts,
            text: self.text.clone(),
            asked_at: self.asked_at,
            card: self.card.clone(),
            order_ref: self.order_ref.clone(),
            earlier: self
                .earlier
                .clone()
                .map(|(k, note)| (IdempotencyKey(k), note)),
        })))
    }
}

/// Put the saved work back on the desks. No message leaves here. A send that was cut off is closed
/// as unsure, with its receipt.
pub fn bring_back<S: Store>(
    saved: &SavedWork,
    gate: InboundGate,
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
) -> Result<Back, DispatchError> {
    let (mut items, mut open, mut left_out) = (Vec::new(), Vec::new(), Vec::new());
    let mut keep =
        |message: &SavedMessage, left_out: &mut Vec<(IdempotencyKey, Held)>, ledger: &Ledger<S>| {
            match message.back(ledger) {
                Ok(item) if items.iter().any(|i: &OutboxItem| i.key == item.key) => {}
                Ok(item) => items.push(item),
                Err(why) => left_out.push((IdempotencyKey(message.key.clone()), why)),
            }
        };
    for message in &saved.messages {
        keep(message, &mut left_out, ledger);
    }
    for card in &saved.cards {
        match card.back(ledger) {
            Ok(Card::Open(card)) => open.push(*card),
            Ok(Card::Queued(message)) => keep(&message, &mut left_out, ledger),
            Ok(Card::Settled) => {}
            Err(why) => left_out.push((IdempotencyKey(card.key.clone()), why)),
        }
    }
    let recovered = recover(items, ledger, scanner, now)?;
    left_out.extend(recovered.held);
    let mut unsure = recovered.already_unknown;
    unsure.extend(recovered.cards.into_iter().map(|c| c.key));
    let mut day = Day::new(gate);
    day.outbox = recovered.outbox;
    day.approvals = AskDesk::from_pending(open);
    day.questions = QuestionDesk::from_items(saved.questions.clone());
    day.origins = saved.origins.clone();
    day.stops = StopDesk::from_saved(saved.stop_words.clone());
    Ok(Back {
        day,
        unsure,
        left_out,
    })
}
