//! T-DP-953: BP-3.1.3, BP-3.1.3.1, BP-3.1.3.2, F-DP-05, F-UX-01, SEQ-DP-05.
//! The list of confirmed orders that staff prepare, soonest delivery first.
//!
//! The longest list staff can handle is the owner's number and starts unset. With none set there
//! is no warning. With one set, going past it asks the owner once, "Slow new orders or call extra
//! help?", and again only after the list has dropped back. Reeve changes nothing on that answer.
//!
//! The delivery time comes from the caller's own records; an order without one goes last and says
//! so. A ticked off or cancelled order is written as a code-only receipt, so loading the list again
//! after a restart does not bring it back. The list itself is in memory and nothing is sent.

use crate::order_record::{OrderLine, OrderRecord, OrderStatus};
use crate::p2_defs::Choice;
use crate::role::Role;
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{
    append_checked, sha256_hex, verify, Body, DecisionBody, Ledger, PiiScanner, Store,
};
use reeve_verify::Lang;
use std::collections::BTreeMap;

const WORKSPACE: &str = "orders";
const AGENT: &str = "prepare_list";
const DONE: &str = "prepare_done";
const CANCELLED: &str = "prepare_cancelled";

/// The longest list staff can handle. The owner sets it; there is no default.
#[derive(Debug, Clone, Default)]
pub struct PrepareLimit {
    max: Option<u32>,
}

impl PrepareLimit {
    pub fn new() -> PrepareLimit {
        PrepareLimit::default()
    }

    pub fn set(&mut self, by: Role, max: u32) -> Result<(), PrepareError> {
        if !by.may_decide() {
            return Err(PrepareError::NotAllowed);
        }
        if max == 0 {
            return Err(PrepareError::BadLimit);
        }
        self.max = Some(max);
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrepareError {
    NotAllowed,
    BadLimit,
    /// The order still misses a detail, so it is not prepared yet.
    NotConfirmed,
    /// Already ticked off or cancelled.
    Closed,
    NotListed,
    Clock,
    Receipt,
}

impl PrepareError {
    pub fn owner_message(self, lang: Lang) -> &'static str {
        let (en, id) = match self {
            PrepareError::NotAllowed => (
                "You are not allowed to do that.",
                "Anda tidak diizinkan melakukannya.",
            ),
            PrepareError::BadLimit => (
                "Choose a list length of at least 1.",
                "Pilih panjang daftar minimal 1.",
            ),
            PrepareError::NotConfirmed => (
                "This order is not confirmed yet, so it is not on the list.",
                "Pesanan ini belum dikonfirmasi, jadi belum masuk daftar.",
            ),
            PrepareError::Closed => (
                "This order is already finished or cancelled.",
                "Pesanan ini sudah selesai atau dibatalkan.",
            ),
            PrepareError::NotListed => (
                "That order is not on the list.",
                "Pesanan itu tidak ada di daftar.",
            ),
            PrepareError::Clock => (
                "The time is unavailable. Please try again.",
                "Waktu tidak tersedia. Silakan coba lagi.",
            ),
            PrepareError::Receipt => (
                "The list could not be saved. Please try again.",
                "Daftar tidak bisa disimpan. Silakan coba lagi.",
            ),
        };
        match lang {
            Lang::English => en,
            Lang::Indonesian => id,
        }
    }
}

/// One order to prepare.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrepareEntry {
    /// The order's own reference, the same after a restart.
    pub order_ref: String,
    pub order_id: String,
    pub items: Vec<OrderLine>,
    /// The customer's note, quoted. It is data for staff, never an instruction to Reeve.
    pub quoted_note: Option<String>,
    /// Unix seconds. `None` when the records do not say.
    pub deliver_at: Option<i64>,
    captured_at: u64,
}

/// One line of the list as staff read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Line<'a> {
    pub entry: &'a PrepareEntry,
    /// The delivery time has passed.
    pub late: bool,
}

impl Line<'_> {
    /// The mark staff see beside the order, if it needs one.
    pub fn mark(&self, lang: Lang) -> Option<&'static str> {
        match (self.entry.deliver_at, self.late, lang) {
            (None, _, Lang::English) => Some("Delivery time [AWAITING DATA]"),
            (None, _, Lang::Indonesian) => Some("Waktu antar [AWAITING DATA]"),
            (Some(_), true, Lang::English) => Some("Late"),
            (Some(_), true, Lang::Indonesian) => Some("Terlambat"),
            (Some(_), false, _) => None,
        }
    }
}

/// The list is longer than the owner's number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooLong {
    pub open: usize,
    pub limit: u32,
}

impl TooLong {
    pub fn question(&self, lang: Lang) -> String {
        let (open, limit) = (self.open, self.limit);
        match lang {
            Lang::English => format!(
                "{open} orders are waiting and your limit is {limit}. Slow new orders or call extra help?"
            ),
            Lang::Indonesian => format!(
                "{open} pesanan menunggu dan batas Anda {limit}. Tahan pesanan baru atau panggil bantuan?"
            ),
        }
    }

    /// Slowing orders is recommended: it costs nothing and can be taken back.
    pub fn choices(&self, lang: Lang) -> [Choice; 3] {
        let labels = match lang {
            Lang::English => ["Slow new orders", "Call extra help", "Leave it"],
            Lang::Indonesian => ["Tahan pesanan baru", "Panggil bantuan", "Biarkan"],
        };
        let mut recommended = true;
        labels.map(|label| Choice {
            label: label.to_string(),
            recommended: std::mem::take(&mut recommended),
        })
    }
}

/// What adding an order did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Added {
    New { warning: Option<TooLong> },
    AlreadyListed,
    TimeChanged,
}

#[derive(Debug, Default)]
pub struct PrepareList {
    entries: BTreeMap<String, PrepareEntry>,
    /// The owner was asked and the list has not dropped back since.
    asked: bool,
}

impl PrepareList {
    pub fn new() -> PrepareList {
        PrepareList::default()
    }

    /// Puts a confirmed order on the list. Adding it again changes only its delivery time.
    pub fn add<S: Store>(
        &mut self,
        order: &OrderRecord,
        deliver_at: Option<i64>,
        limit: &PrepareLimit,
        ledger: &mut Ledger<S>,
    ) -> Result<Added, PrepareError> {
        if order.status != OrderStatus::Captured {
            return Err(PrepareError::NotConfirmed);
        }
        let order_ref = order.stable_ref();
        if closed(ledger, &order_ref)?.is_some() {
            return Err(PrepareError::Closed);
        }
        if let Some(entry) = self.entries.get_mut(&order_ref) {
            if entry.deliver_at == deliver_at {
                return Ok(Added::AlreadyListed);
            }
            entry.deliver_at = deliver_at;
            return Ok(Added::TimeChanged);
        }
        let before = self.entries.len();
        self.entries.insert(
            order_ref.clone(),
            PrepareEntry {
                order_ref,
                order_id: order.order_id.clone(),
                items: order.items.clone(),
                quoted_note: order.quoted_note.clone(),
                deliver_at,
                captured_at: order.captured_at,
            },
        );
        let warning = limit.max.and_then(|max| {
            if before <= max as usize {
                self.asked = false;
            }
            let open = self.entries.len();
            (open > max as usize && !std::mem::replace(&mut self.asked, true))
                .then_some(TooLong { open, limit: max })
        });
        Ok(Added::New { warning })
    }

    /// The list, soonest delivery first. Orders without a time come last.
    pub fn lines(&self, now: Option<i64>) -> Result<Vec<Line<'_>>, PrepareError> {
        let now = now.ok_or(PrepareError::Clock)?;
        let mut entries: Vec<&PrepareEntry> = self.entries.values().collect();
        entries.sort_by_key(|e| {
            (
                e.deliver_at.is_none(),
                e.deliver_at,
                e.captured_at,
                &e.order_id,
            )
        });
        Ok(entries
            .into_iter()
            .map(|entry| Line {
                entry,
                late: entry.deliver_at.is_some_and(|at| at < now),
            })
            .collect())
    }

    /// Staff tick an order off.
    pub fn done<S: Store>(
        &mut self,
        order_ref: &str,
        by: Role,
        now: Option<i64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<(), PrepareError> {
        if by == Role::Viewer {
            return Err(PrepareError::NotAllowed);
        }
        // A second tick is fine. A tick on a cancelled order must say so.
        match closed(ledger, order_ref)?.as_deref() {
            Some(DONE) => return Ok(()),
            Some(_) => return Err(PrepareError::Closed),
            None => {}
        }
        if !self.entries.contains_key(order_ref) {
            return Err(PrepareError::NotListed);
        }
        self.close(order_ref, DONE, now, ledger, scanner)
    }

    /// The order was cancelled. Recorded also when it is not listed, so it never gets on.
    pub fn cancelled<S: Store>(
        &mut self,
        order_ref: &str,
        now: Option<i64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<(), PrepareError> {
        if closed(ledger, order_ref)?.is_some() {
            self.entries.remove(order_ref);
            return Ok(());
        }
        self.close(order_ref, CANCELLED, now, ledger, scanner)
    }

    fn close<S: Store>(
        &mut self,
        order_ref: &str,
        action: &str,
        now: Option<i64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<(), PrepareError> {
        let now = now.ok_or(PrepareError::Clock)?;
        let about = about(order_ref);
        let body = Body::Decision(DecisionBody {
            at: wib_timestamp(now),
            workspace: WORKSPACE.into(),
            run_id: about.clone(),
            agent: AGENT.into(),
            conversation_id: about.clone(),
            trace_hash: about,
            action: Some(action.into()),
            action_class: None,
            subject: None,
        });
        append_checked(ledger, scanner, &body).map_err(|_| PrepareError::Receipt)?;
        self.entries.remove(order_ref);
        Ok(())
    }
}

fn about(order_ref: &str) -> String {
    sha256_hex(format!("{AGENT}\n{order_ref}").as_bytes())
}

/// How the ledger says the order was closed, if it was.
fn closed<S: Store>(ledger: &Ledger<S>, order_ref: &str) -> Result<Option<String>, PrepareError> {
    let entries = ledger
        .store()
        .entries()
        .map_err(|_| PrepareError::Receipt)?;
    verify(&entries).map_err(|_| PrepareError::Receipt)?;
    let about = about(order_ref);
    Ok(entries.iter().find_map(|e| {
        let f = e.fields();
        let text = |k: &str| f.get(k).and_then(|v| v.as_str());
        (text("agent") == Some(AGENT) && text("conversation_id") == Some(&about))
            .then(|| text("action").unwrap_or_default().to_string())
    }))
}
