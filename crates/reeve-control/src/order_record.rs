//! Order record and one-time capture (T-DP-941, BP-3.1.1, F-DP-05, F-CN-12, SEQ-CN-12, SEQ-DP-05, BR-011).
//!
//! Starts empty (`KEP-17`), captures each source event once even if announced twice, checks items,
//! quantities, and delivery address in plain code (`BR-004`), rejects negative or zero quantities,
//! and creates one held clarification question for any missing detail (never auto-sent).
//!
//! Library only: no network, no clock of its own, no model calls, synthetic data only.

use crate::p2_defs::Choice;
use crate::role::Role;
use reeve_api::requests::wib_timestamp;
use reeve_connectors::mock_build::looks_secret;
use reeve_receipts::{
    append_checked, canonical_json, sha256_hex, Body, DecisionBody, GuardError, Ledger, PiiScanner,
    Store,
};
use reeve_verify::sanitize::tag_untrusted;
use reeve_verify::Lang;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;
use std::fmt;

/// Receipt workspace / agent names for order capture.
pub const WORKSPACE: &str = "orders";
pub const AGENT: &str = "order_record";

const MAX_ITEM_CHARS: usize = 120;
const MAX_ADDRESS_CHARS: usize = 240;
const MAX_NOTE_CHARS: usize = 500;
const MAX_SOURCE_CHARS: usize = 64;
const MAX_EVENT_ID_CHARS: usize = 128;

fn pick<'a>(lang: Lang, en: &'a str, id: &'a str) -> &'a str {
    match lang {
        Lang::English => en,
        Lang::Indonesian => id,
    }
}

/// Where an order arrived from (`BP-3.1.1.1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrderSource {
    Marketplace,
    Chat,
    Form,
    Table,
    Manual,
}

impl OrderSource {
    pub fn code(self) -> &'static str {
        match self {
            OrderSource::Marketplace => "marketplace",
            OrderSource::Chat => "chat",
            OrderSource::Form => "form",
            OrderSource::Table => "table",
            OrderSource::Manual => "manual",
        }
    }
}

/// One line item in an incoming order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderLineInput {
    pub item_name: String,
    pub quantity: i64,
    pub unit_price_rupiah: i64,
}

/// Validated order line item with plain-code subtotal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderLine {
    pub item_name: String,
    pub quantity: u32,
    pub unit_price_rupiah: i64,
    pub line_total_rupiah: i64,
}

/// Incoming order payload before capture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderInput {
    pub source: OrderSource,
    pub source_name: String,
    pub source_event_id: String,
    pub customer_alias: String,
    pub items: Vec<OrderLineInput>,
    pub delivery_address: Option<String>,
    pub note: Option<String>,
}

/// Which detail is missing from an order (`BP-3.1.1.2`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MissingDetail {
    DeliveryAddress,
}

/// Lifecycle status of a captured order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrderStatus {
    Captured,
    NeedsDetail,
}

/// Status of the single customer question generated for a missing detail (`BP-3.1.1.3`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuestionStatus {
    HeldForApproval,
    Approved,
    Cancelled,
}

/// One customer clarification question, held for owner approval before sending.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClarificationQuestion {
    pub question_id: String,
    pub order_id: String,
    pub customer_alias: String,
    pub missing: Vec<MissingDetail>,
    pub prompt_en: String,
    pub prompt_id: String,
    pub draft_to_customer_en: String,
    pub draft_to_customer_id: String,
    pub choices_en: Vec<Choice>,
    pub choices_id: Vec<Choice>,
    pub status: QuestionStatus,
    pub created_at: u64,
}

impl ClarificationQuestion {
    pub fn draft_to_customer(&self, lang: Lang) -> &str {
        match lang {
            Lang::English => &self.draft_to_customer_en,
            Lang::Indonesian => &self.draft_to_customer_id,
        }
    }
}

/// One captured order record (`BP-3.1.1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderRecord {
    pub order_id: String,
    pub source: OrderSource,
    pub source_name: String,
    pub source_event_id: String,
    pub customer_alias: String,
    pub items: Vec<OrderLine>,
    pub total_rupiah: i64,
    pub quoted_delivery_address: Option<String>,
    pub quoted_note: Option<String>,
    pub missing_details: Vec<MissingDetail>,
    pub status: OrderStatus,
    pub captured_at: u64,
}

impl OrderRecord {
    /// An opaque id for this order that survives a restart: a hash of the source and its event
    /// id. `order_id` is a running number that starts again with a new [`OrderBook`], so it
    /// must not be used to tell whether a message about this order already went out.
    pub fn stable_ref(&self) -> String {
        let text = format!(
            "{}:{}{}",
            self.source_name.len(),
            self.source_name,
            self.source_event_id
        );
        format!("ord-{}", &sha256_hex(text.as_bytes())[..32])
    }
}

/// Result of announcing an order from a source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureOutcome {
    Captured {
        order: Box<OrderRecord>,
        held_question: Option<Box<ClarificationQuestion>>,
    },
    Duplicate {
        existing_order_id: String,
    },
}

/// Specific validation problem with an order payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrderValidationIssue {
    EmptyItems,
    InvalidItemName(usize),
    InvalidQuantity { index: usize, quantity: i64 },
    InvalidPrice { index: usize, price: i64 },
    TotalOverflow,
    UnsafeText,
}

/// Errors from order capture or approval.
#[derive(Debug)]
pub enum OrderError {
    WrongOwner,
    WrongRole,
    ClockUnavailable,
    InvalidSource,
    InvalidCustomerAlias,
    ValidationFailed(Vec<OrderValidationIssue>),
    NotFound(String),
    QuestionNotHeld(String),
    Receipt(GuardError),
}

impl OrderError {
    pub fn owner_message(&self, lang: Lang) -> String {
        match self {
            OrderError::WrongOwner => pick(
                lang,
                "This order list belongs to another business.",
                "Daftar pesanan ini milik usaha lain.",
            )
            .to_string(),
            OrderError::WrongRole => Role::Staff.refusal(lang).to_string(),
            OrderError::ClockUnavailable => pick(
                lang,
                "Reeve could not read the time, so no order was saved.",
                "Reeve tidak bisa membaca waktu, jadi tidak ada pesanan yang disimpan.",
            )
            .to_string(),
            OrderError::InvalidSource | OrderError::InvalidCustomerAlias => pick(
                lang,
                "The incoming order source or customer reference is missing.",
                "Sumber pesanan atau kode pelanggan tidak lengkap.",
            )
            .to_string(),
            OrderError::ValidationFailed(issues) => {
                if issues
                    .iter()
                    .any(|i| matches!(i, OrderValidationIssue::InvalidQuantity { .. }))
                {
                    pick(
                        lang,
                        "Order rejected: item quantity must be at least 1.",
                        "Pesanan ditolak: jumlah barang harus minimal 1.",
                    )
                    .to_string()
                } else {
                    pick(
                        lang,
                        "Order rejected: items or prices are invalid.",
                        "Pesanan ditolak: daftar barang atau harga tidak valid.",
                    )
                    .to_string()
                }
            }
            OrderError::NotFound(_) => pick(
                lang,
                "That order or question was not found.",
                "Pesanan atau pertanyaan itu tidak ditemukan.",
            )
            .to_string(),
            OrderError::QuestionNotHeld(_) => pick(
                lang,
                "That customer question was already answered.",
                "Pertanyaan pelanggan itu sudah dijawab.",
            )
            .to_string(),
            OrderError::Receipt(_) => pick(
                lang,
                "Reeve could not save the order safely, so nothing was recorded.",
                "Reeve tidak bisa menyimpan pesanan dengan aman, jadi tidak ada yang dicatat.",
            )
            .to_string(),
        }
    }
}

impl fmt::Display for OrderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OrderError::WrongOwner => write!(f, "wrong owner scope"),
            OrderError::WrongRole => write!(f, "role may not approve customer question"),
            OrderError::ClockUnavailable => write!(f, "clock unavailable"),
            OrderError::InvalidSource => write!(f, "invalid order source"),
            OrderError::InvalidCustomerAlias => write!(f, "invalid customer alias"),
            OrderError::ValidationFailed(issues) => {
                write!(f, "order validation failed: {issues:?}")
            }
            OrderError::NotFound(id) => write!(f, "not found: {id}"),
            OrderError::QuestionNotHeld(id) => write!(f, "question not held: {id}"),
            OrderError::Receipt(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for OrderError {}

fn build_clarification_question(
    question_id: String,
    order_id: &str,
    customer_alias: &str,
    now: u64,
) -> ClarificationQuestion {
    ClarificationQuestion {
        question_id,
        order_id: order_id.to_string(),
        customer_alias: customer_alias.to_string(),
        missing: vec![MissingDetail::DeliveryAddress],
        prompt_en: "Send this question to the customer".to_string(),
        prompt_id: "Kirim pertanyaan ini ke pelanggan".to_string(),
        draft_to_customer_en: format!(
            "Hi {customer_alias}, thanks for your order {order_id}. Could you share your delivery address so we can confirm it?"
        ),
        draft_to_customer_id: format!(
            "Halo {customer_alias}, terima kasih untuk pesanan {order_id}. Boleh kirim alamat pengantaran agar kami bisa mengonfirmasinya?"
        ),
        choices_en: vec![
            Choice {
                label: "Send question".to_string(),
                recommended: true,
            },
            Choice {
                label: "Hold order".to_string(),
                recommended: false,
            },
            Choice {
                label: "Explain first".to_string(),
                recommended: false,
            },
        ],
        choices_id: vec![
            Choice {
                label: "Kirim pertanyaan".to_string(),
                recommended: true,
            },
            Choice {
                label: "Tahan pesanan".to_string(),
                recommended: false,
            },
            Choice {
                label: "Jelaskan dulu".to_string(),
                recommended: false,
            },
        ],
        status: QuestionStatus::HeldForApproval,
        created_at: now,
    }
}

/// Owner-scoped order book (`KEP-17`: always starts empty).
#[derive(Debug, Clone)]
pub struct OrderBook {
    owner: String,
    orders: BTreeMap<String, OrderRecord>,
    order_ids: Vec<String>,
    seen_events: BTreeMap<(String, String), String>,
    questions: BTreeMap<String, ClarificationQuestion>,
    next_order: u64,
    next_question: u64,
}

impl OrderBook {
    /// Start an empty order book for one owner (`KEP-17`).
    pub fn new(owner: &str) -> Result<Self, OrderError> {
        if owner.trim().is_empty() {
            return Err(OrderError::WrongOwner);
        }
        Ok(Self {
            owner: owner.trim().to_string(),
            orders: BTreeMap::new(),
            order_ids: Vec::new(),
            seen_events: BTreeMap::new(),
            questions: BTreeMap::new(),
            next_order: 1,
            next_question: 1,
        })
    }

    pub fn owner(&self) -> &str {
        &self.owner
    }

    pub(crate) fn order_ids_of(&self, alias: &str) -> Vec<String> {
        self.orders
            .values()
            .filter(|o| o.customer_alias == alias)
            .map(|o| o.order_id.clone())
            .collect()
    }

    /// Removes the address, note and drafted questions. Items and totals stay (T-DP-945).
    pub(crate) fn erase_customer(&mut self, alias: &str) {
        for order in self.orders.values_mut() {
            if order.customer_alias == alias {
                order.quoted_delivery_address = None;
                order.quoted_note = None;
            }
        }
        self.questions.retain(|_, q| q.customer_alias != alias);
    }

    pub(crate) fn holds_customer(&self, alias: &str) -> bool {
        self.orders.values().any(|o| {
            o.customer_alias == alias
                && (o.quoted_delivery_address.is_some() || o.quoted_note.is_some())
        }) || self.questions.values().any(|q| q.customer_alias == alias)
    }

    pub fn is_empty(&self) -> bool {
        self.orders.is_empty()
    }

    pub fn len(&self) -> usize {
        self.orders.len()
    }

    pub fn list(&self, owner: &str) -> Result<Vec<&OrderRecord>, OrderError> {
        self.check_owner(owner)?;
        Ok(self
            .order_ids
            .iter()
            .filter_map(|id| self.orders.get(id))
            .collect())
    }

    pub fn held_questions(&self, owner: &str) -> Result<Vec<&ClarificationQuestion>, OrderError> {
        self.check_owner(owner)?;
        Ok(self
            .questions
            .values()
            .filter(|q| q.status == QuestionStatus::HeldForApproval)
            .collect())
    }

    pub fn get(&self, owner: &str, order_id: &str) -> Result<&OrderRecord, OrderError> {
        self.check_owner(owner)?;
        self.orders
            .get(order_id)
            .ok_or_else(|| OrderError::NotFound(order_id.to_string()))
    }

    fn check_owner(&self, owner: &str) -> Result<(), OrderError> {
        if owner.trim().is_empty() || owner.trim() != self.owner {
            return Err(OrderError::WrongOwner);
        }
        Ok(())
    }

    /// Capture one order from an external source (`BP-3.1.1`).
    /// Replays of `(source_name, source_event_id)` return [`CaptureOutcome::Duplicate`].
    /// Invalid items or non-positive quantities fail closed without saving an order.
    /// A missing delivery address saves the order as `NeedsDetail` with one held question.
    pub fn capture_order<S: Store>(
        &mut self,
        owner: &str,
        input: OrderInput,
        now: Option<u64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<CaptureOutcome, OrderError> {
        self.check_owner(owner)?;
        let now = now.ok_or(OrderError::ClockUnavailable)?;
        let now_i64 = i64::try_from(now).map_err(|_| OrderError::ClockUnavailable)?;
        let at = wib_timestamp(now_i64);

        let source_name = input.source_name.trim().to_string();
        let source_event_id = input.source_event_id.trim().to_string();
        if source_name.is_empty()
            || source_name.chars().count() > MAX_SOURCE_CHARS
            || looks_secret(&source_name)
            || source_event_id.is_empty()
            || source_event_id.chars().count() > MAX_EVENT_ID_CHARS
            || looks_secret(&source_event_id)
        {
            return Err(OrderError::InvalidSource);
        }

        let customer_alias = input.customer_alias.trim().to_string();
        if customer_alias.is_empty() || looks_secret(&customer_alias) {
            return Err(OrderError::InvalidCustomerAlias);
        }

        if let Some(existing_order_id) = self
            .seen_events
            .get(&(source_name.clone(), source_event_id.clone()))
        {
            return Ok(CaptureOutcome::Duplicate {
                existing_order_id: existing_order_id.clone(),
            });
        }

        let mut issues = Vec::new();
        if input.items.is_empty() {
            issues.push(OrderValidationIssue::EmptyItems);
        }

        let mut lines = Vec::with_capacity(input.items.len());
        let mut total_rupiah: i64 = 0;

        for (index, item) in input.items.iter().enumerate() {
            let name = item.item_name.trim();
            if name.is_empty() || name.chars().count() > MAX_ITEM_CHARS || looks_secret(name) {
                issues.push(OrderValidationIssue::InvalidItemName(index));
                continue;
            }
            if item.quantity <= 0 {
                issues.push(OrderValidationIssue::InvalidQuantity {
                    index,
                    quantity: item.quantity,
                });
                continue;
            }
            if item.unit_price_rupiah < 0 {
                issues.push(OrderValidationIssue::InvalidPrice {
                    index,
                    price: item.unit_price_rupiah,
                });
                continue;
            }
            let qty_u32 = match u32::try_from(item.quantity) {
                Ok(q) => q,
                Err(_) => {
                    issues.push(OrderValidationIssue::InvalidQuantity {
                        index,
                        quantity: item.quantity,
                    });
                    continue;
                }
            };
            let line_total = match item.unit_price_rupiah.checked_mul(item.quantity) {
                Some(t) => t,
                None => {
                    issues.push(OrderValidationIssue::TotalOverflow);
                    continue;
                }
            };
            match total_rupiah.checked_add(line_total) {
                Some(sum) => total_rupiah = sum,
                None => {
                    issues.push(OrderValidationIssue::TotalOverflow);
                    continue;
                }
            }
            lines.push(OrderLine {
                item_name: tag_untrusted(name).quoted().to_string(),
                quantity: qty_u32,
                unit_price_rupiah: item.unit_price_rupiah,
                line_total_rupiah: line_total,
            });
        }

        let quoted_delivery_address = match input
            .delivery_address
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(addr) => {
                if addr.chars().count() > MAX_ADDRESS_CHARS || looks_secret(addr) {
                    issues.push(OrderValidationIssue::UnsafeText);
                    None
                } else {
                    Some(tag_untrusted(addr).quoted().to_string())
                }
            }
            None => None,
        };

        let quoted_note = match input
            .note
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(note) => {
                if note.chars().count() > MAX_NOTE_CHARS || looks_secret(note) {
                    issues.push(OrderValidationIssue::UnsafeText);
                    None
                } else {
                    Some(tag_untrusted(note).quoted().to_string())
                }
            }
            None => None,
        };

        if !issues.is_empty() {
            return Err(OrderError::ValidationFailed(issues));
        }

        // Ids are only used up after the receipt is written, so a failed save leaves no gap.
        let order_id = format!("ORD-{:04}", self.next_order);

        let mut missing_details = Vec::new();
        let mut held_question = None;
        let status = if quoted_delivery_address.is_none() {
            missing_details.push(MissingDetail::DeliveryAddress);
            let qid = format!("oq-{:04}", self.next_question);
            let q = build_clarification_question(qid, &order_id, &customer_alias, now);
            held_question = Some(q.clone());
            OrderStatus::NeedsDetail
        } else {
            OrderStatus::Captured
        };

        let trace_hash = sha256_hex(
            canonical_json(&json!({
                "order_id": order_id,
                "source": input.source.code(),
                "total_rupiah": total_rupiah,
                "missing_count": missing_details.len(),
            }))
            .expect("canonical")
            .as_bytes(),
        );

        append_checked(
            ledger,
            scanner,
            &Body::Decision(DecisionBody {
                at,
                workspace: WORKSPACE.to_string(),
                run_id: order_id.clone(),
                agent: AGENT.to_string(),
                conversation_id: format!("source-{}", input.source.code()),
                trace_hash,
                action: Some(if status == OrderStatus::NeedsDetail {
                    "order_needs_detail".to_string()
                } else {
                    "order_captured".to_string()
                }),
                action_class: None,
                subject: Some(customer_alias.clone()),
            }),
        )
        .map_err(OrderError::Receipt)?;

        let record = OrderRecord {
            order_id: order_id.clone(),
            source: input.source,
            source_name: source_name.clone(),
            source_event_id: source_event_id.clone(),
            customer_alias,
            items: lines,
            total_rupiah,
            quoted_delivery_address,
            quoted_note,
            missing_details,
            status,
            captured_at: now,
        };

        self.next_order += 1;
        if held_question.is_some() {
            self.next_question += 1;
        }
        self.orders.insert(order_id.clone(), record.clone());
        self.order_ids.push(order_id.clone());
        self.seen_events
            .insert((source_name, source_event_id), order_id);
        if let Some(q) = &held_question {
            self.questions.insert(q.question_id.clone(), q.clone());
        }

        Ok(CaptureOutcome::Captured {
            order: Box::new(record),
            held_question: held_question.map(Box::new),
        })
    }

    /// Approve or cancel a held clarification question (`Owner` or `Manager` only).
    #[allow(clippy::too_many_arguments)]
    pub fn decide_question<S: Store>(
        &mut self,
        owner: &str,
        role: Role,
        question_id: &str,
        approve: bool,
        now: Option<u64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<ClarificationQuestion, OrderError> {
        self.check_owner(owner)?;
        if !role.may_decide() {
            return Err(OrderError::WrongRole);
        }
        let now = now.ok_or(OrderError::ClockUnavailable)?;
        let now_i64 = i64::try_from(now).map_err(|_| OrderError::ClockUnavailable)?;
        let at = wib_timestamp(now_i64);

        let q = self
            .questions
            .get(question_id)
            .cloned()
            .ok_or_else(|| OrderError::NotFound(question_id.to_string()))?;
        if q.status != QuestionStatus::HeldForApproval {
            return Err(OrderError::QuestionNotHeld(question_id.to_string()));
        }

        let new_status = if approve {
            QuestionStatus::Approved
        } else {
            QuestionStatus::Cancelled
        };

        let trace_hash = sha256_hex(question_id.as_bytes());
        append_checked(
            ledger,
            scanner,
            &Body::Decision(DecisionBody {
                at,
                workspace: WORKSPACE.to_string(),
                run_id: q.order_id.clone(),
                agent: AGENT.to_string(),
                conversation_id: "clarify".to_string(),
                trace_hash,
                action: Some(if approve {
                    "approve_order_question".to_string()
                } else {
                    "cancel_order_question".to_string()
                }),
                action_class: None,
                subject: Some(q.customer_alias.clone()),
            }),
        )
        .map_err(OrderError::Receipt)?;

        let slot = self.questions.get_mut(question_id).expect("verified above");
        slot.status = new_status;
        Ok(slot.clone())
    }
}
