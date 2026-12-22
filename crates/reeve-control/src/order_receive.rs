//! Receive an order from mock form, chat, or table sources (T-DP-951, BP-3.1.1, F-DP-05,
//! F-CN-12, SEQ-CN-12, BR-011).
//!
//! Captures mock orders arriving from [`InboundGate`] (form or chat) or [`MockTableConnector`]
//! (table rows) into [`OrderBook`] once only—even when the same order arrives twice from two
//! different sources—validates items, quantities, and delivery address, and holds at most one
//! customer clarification question for owner approval (`BR-031` scoped dispatch).
//!
//! Library only: no network, no clock of its own, no model calls, synthetic data only.

use crate::inbound_gate::{Accepted, HoldReason, InboundEvent, InboundGate, Verdict};
use crate::limits::ActionClass;
use crate::order_record::{
    CaptureOutcome, ClarificationQuestion, OrderBook, OrderError, OrderInput, OrderLineInput,
    OrderRecord, OrderSource,
};
use crate::outbox::{Approval, KeyParts, Origin, Outbox, OutboxError, StageRequest};
use crate::role::Role;
use crate::table_connector::{MockTableConnector, TableError, TableValue};
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{canonical_json, sha256_hex, Ledger, PiiScanner, Store};
use reeve_verify::{Gate, GateError, Lang};
use serde::Deserialize;
use serde_json::json;
use std::collections::BTreeMap;
use std::fmt;

#[derive(Debug, Deserialize)]
struct OrderEventPayload {
    #[serde(default)]
    external_order_ref: Option<String>,
    customer_alias: String,
    items: Vec<OrderLineInput>,
    #[serde(default)]
    delivery_address: Option<String>,
    #[serde(default)]
    note: Option<String>,
}

/// Outcome of receiving an order from a mock form, chat, or table source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReceiveOutcome {
    Captured {
        order: Box<OrderRecord>,
        held_question: Option<Box<ClarificationQuestion>>,
    },
    DuplicateSameSource {
        existing_order_id: String,
    },
    DuplicateCrossSource {
        existing_order_id: String,
    },
    HeldAtGate(HoldReason),
    QueuedAtGate,
    DroppedAtGate,
}

/// Errors from the order receive flow.
#[derive(Debug)]
pub enum OrderReceiveError {
    MalformedPayload,
    Order(OrderError),
    Table(TableError),
    Gate(String),
    Validator(GateError),
    Stage(OutboxError),
}

impl fmt::Display for OrderReceiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OrderReceiveError::MalformedPayload => write!(f, "malformed order payload"),
            OrderReceiveError::Order(e) => write!(f, "{e}"),
            OrderReceiveError::Table(e) => write!(f, "{e}"),
            OrderReceiveError::Gate(e) => write!(f, "inbound gate error: {e}"),
            OrderReceiveError::Validator(e) => write!(f, "{e}"),
            OrderReceiveError::Stage(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for OrderReceiveError {}

impl From<OrderError> for OrderReceiveError {
    fn from(err: OrderError) -> Self {
        OrderReceiveError::Order(err)
    }
}

impl From<TableError> for OrderReceiveError {
    fn from(err: TableError) -> Self {
        OrderReceiveError::Table(err)
    }
}

fn order_fingerprint(input: &OrderInput, external_ref: Option<&str>) -> String {
    if let Some(ext) = external_ref.map(str::trim).filter(|s| !s.is_empty()) {
        return sha256_hex(
            canonical_json(&json!({
                "kind": "external_ref",
                "customer": input.customer_alias.trim(),
                "ref": ext,
            }))
            .expect("canonical")
            .as_bytes(),
        );
    }
    let mut items: Vec<_> = input
        .items
        .iter()
        .map(|i| {
            json!({
                "name": i.item_name.trim().to_ascii_lowercase(),
                "qty": i.quantity,
                "price": i.unit_price_rupiah,
            })
        })
        .collect();
    items.sort_by_key(|v| v.to_string());
    sha256_hex(
        canonical_json(&json!({
            "kind": "content",
            "customer": input.customer_alias.trim(),
            "items": items,
        }))
        .expect("canonical")
        .as_bytes(),
    )
}

/// End-to-end mock order receiver across form, chat, and table sources (`T-DP-951`).
#[derive(Debug)]
pub struct OrderReceiver {
    orders: OrderBook,
    seen_fingerprints: BTreeMap<String, (String, String)>,
}

impl OrderReceiver {
    /// Start empty (`KEP-17`).
    pub fn new(owner: &str) -> Result<Self, OrderReceiveError> {
        Ok(Self {
            orders: OrderBook::new(owner)?,
            seen_fingerprints: BTreeMap::new(),
        })
    }

    pub fn orders(&self) -> &OrderBook {
        &self.orders
    }

    fn capture_once<S: Store>(
        &mut self,
        owner: &str,
        input: OrderInput,
        external_ref: Option<&str>,
        now: Option<u64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<ReceiveOutcome, OrderReceiveError> {
        let fp = order_fingerprint(&input, external_ref);
        let has_ref = external_ref.map(str::trim).is_some_and(|s| !s.is_empty());
        if let Some((existing_order_id, existing_source)) = self.seen_fingerprints.get(&fp) {
            // An outside order reference identifies the same order from any source. Without one,
            // identical content only counts as the same order when it arrives from a different
            // source: a repeat customer sending the same basket twice through one source is a new
            // order, never silently merged.
            if has_ref || *existing_source != input.source_name {
                return Ok(ReceiveOutcome::DuplicateCrossSource {
                    existing_order_id: existing_order_id.clone(),
                });
            }
        }
        let source_name = input.source_name.clone();

        match self
            .orders
            .capture_order(owner, input, now, ledger, scanner)?
        {
            CaptureOutcome::Captured {
                order,
                held_question,
            } => {
                self.seen_fingerprints
                    .insert(fp, (order.order_id.clone(), source_name));
                Ok(ReceiveOutcome::Captured {
                    order,
                    held_question,
                })
            }
            CaptureOutcome::Duplicate { existing_order_id } => {
                Ok(ReceiveOutcome::DuplicateSameSource { existing_order_id })
            }
        }
    }

    /// Receive an order from a signed form or chat [`InboundEvent`] (`F-CN-12`, `BR-011`).
    #[allow(clippy::too_many_arguments)]
    pub fn receive_inbound<S: Store>(
        &mut self,
        owner: &str,
        source: OrderSource,
        gate: &mut InboundGate,
        event: &InboundEvent,
        now: Option<u64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<ReceiveOutcome, OrderReceiveError> {
        let admitted = gate
            .admit(ledger, scanner, now, event)
            .map_err(|e| OrderReceiveError::Gate(e.to_string()))?;

        let accepted = match admitted {
            Verdict::Accepted(a) => a,
            Verdict::Duplicate => {
                return Ok(ReceiveOutcome::DuplicateSameSource {
                    existing_order_id: String::new(),
                });
            }
            Verdict::Held(reason) => return Ok(ReceiveOutcome::HeldAtGate(reason)),
            Verdict::Queued { .. } => return Ok(ReceiveOutcome::QueuedAtGate),
            Verdict::Dropped => return Ok(ReceiveOutcome::DroppedAtGate),
        };

        let done =
            self.receive_admitted(owner, source, &accepted, &event.body, now, ledger, scanner);
        if matches!(&done, Err(e) if !matches!(e, OrderReceiveError::MalformedPayload)) {
            gate.forget(&accepted);
        }
        done
    }

    /// Capture an order the gate already accepted. The event hub (`T-WF-940`) comes in here after
    /// it admitted the event itself, so there is one gate and no second way in.
    #[allow(clippy::too_many_arguments)]
    pub fn receive_admitted<S: Store>(
        &mut self,
        owner: &str,
        source: OrderSource,
        accepted: &Accepted,
        body: &str,
        now: Option<u64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<ReceiveOutcome, OrderReceiveError> {
        let payload: OrderEventPayload =
            serde_json::from_str(body).map_err(|_| OrderReceiveError::MalformedPayload)?;

        let input = OrderInput {
            source,
            source_name: accepted.source().to_string(),
            source_event_id: accepted.event_id().to_string(),
            customer_alias: payload.customer_alias,
            items: payload.items,
            delivery_address: payload.delivery_address,
            note: payload.note,
        };
        self.capture_once(
            owner,
            input,
            payload.external_order_ref.as_deref(),
            now,
            ledger,
            scanner,
        )
    }

    /// Pull and capture orders from [`MockTableConnector::list_shared_rows`] (`T-CN-943`, `T-DP-951`).
    /// Expects columns `customer_alias` (Text), `item_name` (Text), `quantity` (Integer),
    /// `unit_price_rupiah` (Integer), and optional `delivery_address` (Text) / `external_order_ref` (Text).
    #[allow(clippy::too_many_arguments)]
    pub fn receive_from_table<S: Store>(
        &mut self,
        owner: &str,
        role: Role,
        connector: &mut MockTableConnector,
        table_name: &str,
        now: Option<u64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<Vec<ReceiveOutcome>, OrderReceiveError> {
        let rows = connector.list_shared_rows(owner, role, table_name, now, ledger, scanner)?;
        let mut outcomes = Vec::with_capacity(rows.len());

        for row in rows {
            let customer_alias = match row.cells.get("customer_alias").map(|c| &c.value) {
                Some(TableValue::Text(s)) => s.clone(),
                _ => return Err(OrderReceiveError::MalformedPayload),
            };
            let item_name = match row.cells.get("item_name").map(|c| &c.value) {
                Some(TableValue::Text(s)) => s.clone(),
                _ => return Err(OrderReceiveError::MalformedPayload),
            };
            let quantity = match row.cells.get("quantity").map(|c| &c.value) {
                Some(TableValue::Integer(q)) => *q,
                _ => return Err(OrderReceiveError::MalformedPayload),
            };
            let unit_price_rupiah = match row.cells.get("unit_price_rupiah").map(|c| &c.value) {
                Some(TableValue::Integer(p)) => *p,
                _ => return Err(OrderReceiveError::MalformedPayload),
            };
            let delivery_address = match row.cells.get("delivery_address").map(|c| &c.value) {
                Some(TableValue::Text(s)) if !s.trim().is_empty() => Some(s.clone()),
                _ => None,
            };
            let external_ref = match row.cells.get("external_order_ref").map(|c| &c.value) {
                Some(TableValue::Text(s)) if !s.trim().is_empty() => Some(s.clone()),
                _ => None,
            };

            let input = OrderInput {
                source: OrderSource::Table,
                source_name: format!("table:{table_name}"),
                source_event_id: row.row_id.clone(),
                customer_alias,
                items: vec![OrderLineInput {
                    item_name,
                    quantity,
                    unit_price_rupiah,
                }],
                delivery_address,
                note: None,
            };

            outcomes.push(self.capture_once(
                owner,
                input,
                external_ref.as_deref(),
                now,
                ledger,
                scanner,
            )?);
        }
        Ok(outcomes)
    }

    /// Approve a held clarification question (`Owner` or `Manager` only), validate it with [`Gate`],
    /// and stage it into [`Outbox`] for `BR-031` scoped dispatch (`BR-011`).
    #[allow(clippy::too_many_arguments)]
    pub fn approve_and_stage_question<S: Store>(
        &mut self,
        owner: &str,
        role: Role,
        question_id: &str,
        lang: Lang,
        workflow_id: &str,
        version_hash: &str,
        due_slot: &str,
        now: Option<u64>,
        gate: &Gate<'_>,
        outbox: &mut Outbox,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<(), OrderReceiveError> {
        let approved =
            self.orders
                .decide_question(owner, role, question_id, true, now, ledger, scanner)?;
        let now_u64 = now.ok_or(OrderError::ClockUnavailable)?;
        let now_i64 = i64::try_from(now_u64).map_err(|_| OrderError::ClockUnavailable)?;
        let at = wib_timestamp(now_i64);

        let ai_suffix = match lang {
            Lang::English => " (made with AI assistance)",
            Lang::Indonesian => " (dibuat dengan bantuan AI)",
        };
        let draft = format!("{}{ai_suffix}", approved.draft_to_customer(lang));
        let run_id = format!("clarify-{}", approved.order_id);

        gate.check(ledger, scanner, &at, &run_id, &draft)
            .map_err(OrderReceiveError::Validator)?;
        let order_ref = self.orders.get(owner, &approved.order_id)?.stable_ref();
        outbox
            .stage_for_order(
                ledger,
                scanner,
                now,
                &StageRequest {
                    run_id: &run_id,
                    parts: KeyParts {
                        workflow_id: workflow_id.to_string(),
                        version_hash: version_hash.to_string(),
                        tenant_alias: approved.customer_alias,
                        action_class: ActionClass::OutboundMessage,
                        due_slot: due_slot.to_string(),
                    },
                    text: &draft,
                    supplied_key: None,
                    origin: Origin::OwnerApproved(Approval::new()),
                },
                &order_ref,
            )
            .map_err(OrderReceiveError::Stage)?;
        Ok(())
    }
}
