//! T-DP-955: keep many sales places in step (BP-3.2.3, BP-3.2.3.1, BP-3.2.3.2; F-DP-05, F-WF-06,
//! SEQ-DP-05, BR-019).
//!
//! The stock book (`stock_rules`) is the one truth. This module shows its number on each sales
//! place and:
//! - pushes a change to each place once (a place that already shows it is skipped; a retry only
//!   reaches the places that are still behind);
//! - marks an item sold out on every place when the number is zero;
//! - lets one failing place fail alone: the others still get the change, and a place that fails 3
//!   times in a row is paused until the owner or a manager resumes it (BR-019);
//! - counts a sale from any place once per event, so the last item cannot be sold twice.
//!
//! A new place starts with consent inactive: nothing is pushed until the owner or a manager
//! connects it. The places here are mocks (the [`Place`] trait). No network, no clock of its own,
//! no model calls, no messages to people. Every push writes its receipt first.

use crate::memory_facts::{ReceiptBook, ReceiptError};
use crate::p2_defs::Choice;
use crate::role::Role;
use crate::stock_rules::{Counted, StockBook, StockRefusal};
use reeve_receipts::{verify, Store};
use reeve_verify::Lang;
use serde_json::json;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

pub const WORKSPACE: &str = "places";
/// BR-019: this many failures in a row pause a place.
pub const MAX_FAILURES: u32 = 3;

/// A place refused the change or could not be reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaceFailure;

/// One sales place. `push_id` is the same on a retry of the same change, so a place that keeps
/// keys can ignore the repeat.
pub trait Place {
    fn show(
        &mut self,
        item: &str,
        shown: u32,
        sold_out: bool,
        push_id: &str,
    ) -> Result<(), PlaceFailure>;
}

#[derive(Debug, Default)]
struct MockInner {
    shown: BTreeMap<String, (u32, bool)>,
    keys: BTreeSet<String>,
    fail_next: u32,
    calls: u32,
}

/// A mock place for tests and demos. It remembers what it shows and ignores a repeated key.
/// Clones share one state, so a test can keep a handle after the place is added.
#[derive(Debug, Clone, Default)]
pub struct MockPlace(Rc<RefCell<MockInner>>);

impl MockPlace {
    pub fn new() -> Self {
        Self::default()
    }

    /// What the place shows: the number and whether it says sold out.
    pub fn shows(&self, item: &str) -> Option<(u32, bool)> {
        self.0.borrow().shown.get(item).copied()
    }

    /// The next `n` calls fail.
    pub fn fail_next(&self, n: u32) {
        self.0.borrow_mut().fail_next = n;
    }

    /// Every call that reached the place, failed or not.
    pub fn calls(&self) -> u32 {
        self.0.borrow().calls
    }
}

impl Place for MockPlace {
    fn show(
        &mut self,
        item: &str,
        shown: u32,
        sold_out: bool,
        push_id: &str,
    ) -> Result<(), PlaceFailure> {
        let mut inner = self.0.borrow_mut();
        inner.calls += 1;
        if inner.fail_next > 0 {
            inner.fail_next -= 1;
            return Err(PlaceFailure);
        }
        if inner.keys.insert(push_id.to_string()) {
            inner.shown.insert(item.to_string(), (shown, sold_out));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncRefusal {
    /// Only the owner or a manager connects or resumes a place.
    NotAllowed,
    UnknownPlace,
    DuplicatePlace,
    BadName,
    /// The item has no stock count, so there is nothing to show.
    UnknownItem(String),
    /// The last unit was already sold. The sale was not counted.
    SoldOut(String),
    /// The stock book refused the change.
    Stock(StockRefusal),
    NoReceipt(ReceiptError),
    /// The record could not be read, so a safe change number could not be made. Nothing was
    /// pushed.
    RecordUnreadable,
}

impl From<ReceiptError> for SyncRefusal {
    fn from(e: ReceiptError) -> Self {
        SyncRefusal::NoReceipt(e)
    }
}

impl SyncRefusal {
    pub fn owner_message(&self, lang: Lang) -> String {
        let en = matches!(lang, Lang::English);
        let (a, b) = match self {
            SyncRefusal::NotAllowed => (
                "Only the owner or a manager can connect or resume a sales place.",
                "Hanya pemilik atau manajer yang bisa menyambung atau melanjutkan tempat jualan.",
            ),
            SyncRefusal::UnknownPlace => (
                "I cannot find that sales place.",
                "Tempat jualan itu tidak ada.",
            ),
            SyncRefusal::DuplicatePlace => (
                "That sales place is already added.",
                "Tempat jualan itu sudah ditambahkan.",
            ),
            SyncRefusal::BadName => (
                "A sales place needs a name.",
                "Tempat jualan perlu nama.",
            ),
            SyncRefusal::UnknownItem(_) => (
                "There is no stock count for that item yet. Enter it first.",
                "Barang itu belum punya jumlah stok. Isi dulu.",
            ),
            SyncRefusal::SoldOut(_) => (
                "That item just sold out, so this sale was not counted. Offer the customer a wait.",
                "Barang itu baru saja habis, jadi penjualan ini tidak dihitung. Tawarkan pelanggan menunggu.",
            ),
            SyncRefusal::Stock(s) => return s.owner_message(lang),
            SyncRefusal::RecordUnreadable => (
                "Reeve could not read its own record, so nothing was pushed.",
                "Reeve tidak bisa membaca catatannya sendiri, jadi tidak ada yang dikirim.",
            ),
            SyncRefusal::NoReceipt(_) => (
                "Reeve could not record this, so nothing was pushed.",
                "Reeve tidak bisa mencatatnya, jadi tidak ada yang dikirim.",
            ),
        };
        if en { a } else { b }.to_string()
    }
}

impl From<StockRefusal> for SyncRefusal {
    fn from(e: StockRefusal) -> Self {
        SyncRefusal::Stock(e)
    }
}

/// The one question after an item reaches zero.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HideQuestion {
    pub item: String,
}

impl HideQuestion {
    pub fn question(&self, lang: Lang) -> String {
        match lang {
            Lang::English => format!(
                "{} is sold out and marked so on every place. Hide it until restocked?",
                self.item
            ),
            Lang::Indonesian => format!(
                "{} habis dan ditandai habis di semua tempat. Sembunyikan sampai ada stok lagi?",
                self.item
            ),
        }
    }

    /// Two answers, one recommended. Marking sold out is the smaller step.
    pub fn choices(&self, lang: Lang) -> [Choice; 2] {
        let labels = match lang {
            Lang::English => ["Keep it marked sold out", "Hide it until restocked"],
            Lang::Indonesian => ["Biarkan ditandai habis", "Sembunyikan sampai ada stok"],
        };
        let mut recommended = true;
        labels.map(|label| Choice {
            label: label.to_string(),
            recommended: std::mem::take(&mut recommended),
        })
    }
}

/// A place that stopped after repeated failures, with the one question for the owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PausedPlace {
    pub place: String,
}

impl PausedPlace {
    pub fn question(&self, lang: Lang) -> String {
        match lang {
            Lang::English => format!(
                "{} did not take the stock update {MAX_FAILURES} times in a row, so Reeve stopped sending to it. Try it again?",
                self.place
            ),
            Lang::Indonesian => format!(
                "{} gagal menerima pembaruan stok {MAX_FAILURES} kali berturut-turut, jadi Reeve berhenti mengirim ke sana. Coba lagi?",
                self.place
            ),
        }
    }

    pub fn choices(&self, lang: Lang) -> [Choice; 2] {
        let labels = match lang {
            Lang::English => ["Try it again", "Leave it paused"],
            Lang::Indonesian => ["Coba lagi", "Biarkan berhenti"],
        };
        let mut recommended = true;
        labels.map(|label| Choice {
            label: label.to_string(),
            recommended: std::mem::take(&mut recommended),
        })
    }
}

/// What one push did, place by place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PushReport {
    pub item: String,
    /// The number every place should show.
    pub shown: u32,
    pub sold_out: bool,
    /// Places that took this change now.
    pub pushed: Vec<String>,
    /// Places that already showed it. Not touched.
    pub already: Vec<String>,
    /// Places that failed this time.
    pub failed: Vec<String>,
    /// Places not reached because they are paused or not connected yet.
    pub not_reached: Vec<String>,
    /// Places that just reached the failure limit.
    pub newly_paused: Vec<PausedPlace>,
    /// Set when the number is zero.
    pub hide_question: Option<HideQuestion>,
}

impl PushReport {
    /// True only when every place shows the change. A place not reached is never counted as done.
    pub fn all_in_step(&self) -> bool {
        self.failed.is_empty() && self.not_reached.is_empty()
    }

    /// Zero everywhere: the number is zero and every place says sold out.
    pub fn sold_out_everywhere(&self) -> bool {
        self.sold_out && self.all_in_step()
    }

    pub fn summary(&self, lang: Lang) -> String {
        let n = self.pushed.len() + self.already.len();
        let rest = self.failed.len() + self.not_reached.len();
        match lang {
            Lang::English => {
                if rest == 0 {
                    format!("{} is up to date on all {n} places.", self.item)
                } else {
                    format!(
                        "{} is up to date on {n} places. {rest} still need it: {}.",
                        self.item,
                        self.failed
                            .iter()
                            .chain(self.not_reached.iter())
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                }
            }
            Lang::Indonesian => {
                if rest == 0 {
                    format!("{} sudah terbaru di semua {n} tempat.", self.item)
                } else {
                    format!(
                        "{} sudah terbaru di {n} tempat. {rest} belum: {}.",
                        self.item,
                        self.failed
                            .iter()
                            .chain(self.not_reached.iter())
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                }
            }
        }
    }
}

/// A counted sale and the push that followed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaleReport {
    pub counted: Counted,
    pub push: PushReport,
}

struct Slot {
    place: Box<dyn Place>,
    /// Connected by the owner or a manager. A new place is not.
    connected: bool,
    failures: u32,
    paused: bool,
    /// The change number each item last reached this place.
    done: BTreeMap<String, u64>,
}

/// The places and what each one shows.
#[derive(Default)]
pub struct PlaceSync {
    places: BTreeMap<String, Slot>,
    /// Per item: the number to show and its change number.
    target: BTreeMap<String, (u32, u64)>,
}

impl PlaceSync {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a place with consent inactive.
    pub fn add_place(&mut self, name: &str, place: Box<dyn Place>) -> Result<(), SyncRefusal> {
        if name.trim().is_empty() {
            return Err(SyncRefusal::BadName);
        }
        if self.places.contains_key(name) {
            return Err(SyncRefusal::DuplicatePlace);
        }
        self.places.insert(
            name.to_string(),
            Slot {
                place,
                connected: false,
                failures: 0,
                paused: false,
                done: BTreeMap::new(),
            },
        );
        Ok(())
    }

    pub fn names(&self) -> Vec<String> {
        self.places.keys().cloned().collect()
    }

    pub fn is_connected(&self, name: &str) -> bool {
        self.places.get(name).is_some_and(|s| s.connected)
    }

    pub fn is_paused(&self, name: &str) -> bool {
        self.places.get(name).is_some_and(|s| s.paused)
    }

    pub fn failures(&self, name: &str) -> Option<u32> {
        self.places.get(name).map(|s| s.failures)
    }

    /// The owner or a manager turns a place on.
    pub fn connect<S: Store>(
        &mut self,
        book: &mut ReceiptBook<'_, S>,
        by: Role,
        name: &str,
    ) -> Result<(), SyncRefusal> {
        if !by.may_decide() {
            return Err(SyncRefusal::NotAllowed);
        }
        let slot = self.places.get_mut(name).ok_or(SyncRefusal::UnknownPlace)?;
        book.write(WORKSPACE, "place_connected", &json!({"place": name}))?;
        slot.connected = true;
        Ok(())
    }

    /// The owner or a manager lets a paused place try again. The failure count starts over.
    pub fn resume<S: Store>(
        &mut self,
        book: &mut ReceiptBook<'_, S>,
        by: Role,
        name: &str,
    ) -> Result<(), SyncRefusal> {
        if !by.may_decide() {
            return Err(SyncRefusal::NotAllowed);
        }
        let slot = self.places.get_mut(name).ok_or(SyncRefusal::UnknownPlace)?;
        book.write(WORKSPACE, "place_resumed", &json!({"place": name}))?;
        slot.paused = false;
        slot.failures = 0;
        Ok(())
    }

    /// Shows the stock book's number for one item on every place that is behind. Safe to call
    /// again: it is also the retry.
    pub fn push_item<S: Store>(
        &mut self,
        book: &mut ReceiptBook<'_, S>,
        stock: &StockBook,
        item: &str,
    ) -> Result<PushReport, SyncRefusal> {
        let shown = stock
            .available(item)
            .ok_or_else(|| SyncRefusal::UnknownItem(item.to_string()))?;
        // A change number is never reused for a different change, also after a restart: a new
        // change takes the next number of the record, which only grows. A retry of the same
        // change in this run keeps its number, so a place that keeps keys can ignore the repeat.
        let rev = match self.target.get(item) {
            Some((n, rev)) if *n == shown => *rev,
            _ => next_change_number(book)?,
        };
        self.target.insert(item.to_string(), (shown, rev));
        let sold_out = shown == 0;
        let mut report = PushReport {
            item: item.to_string(),
            shown,
            sold_out,
            pushed: Vec::new(),
            already: Vec::new(),
            failed: Vec::new(),
            not_reached: Vec::new(),
            newly_paused: Vec::new(),
            hide_question: sold_out.then(|| HideQuestion {
                item: item.to_string(),
            }),
        };
        for (name, slot) in self.places.iter_mut() {
            if !slot.connected || slot.paused {
                report.not_reached.push(name.clone());
                continue;
            }
            if slot.done.get(item) == Some(&rev) {
                report.already.push(name.clone());
                continue;
            }
            let about = json!({"place": name, "item": item, "shown": shown, "change": rev});
            book.write(WORKSPACE, "place_push", &about)?;
            let push_id = format!("{name}:{item}:{rev}");
            let result = slot.place.show(item, shown, sold_out, &push_id);
            let code = if result.is_ok() {
                slot.done.insert(item.to_string(), rev);
                slot.failures = 0;
                report.pushed.push(name.clone());
                "place_pushed"
            } else {
                slot.failures += 1;
                report.failed.push(name.clone());
                "place_push_failed"
            };
            book.write(WORKSPACE, code, &about)?;
            if slot.failures >= MAX_FAILURES {
                slot.paused = true;
                report.newly_paused.push(PausedPlace {
                    place: name.clone(),
                });
                book.write(WORKSPACE, "place_paused", &json!({"place": name}))?;
            }
        }
        Ok(report)
    }

    /// A sale from one place, counted once per event of that place: two places may number their
    /// sales the same way. The new number goes to every place. When the last unit is already sold,
    /// the sale is refused and not counted.
    #[allow(clippy::too_many_arguments)]
    pub fn sell<S: Store>(
        &mut self,
        book: &mut ReceiptBook<'_, S>,
        stock: &mut StockBook,
        place: &str,
        event_id: &str,
        item: &str,
        quantity: u32,
    ) -> Result<SaleReport, SyncRefusal> {
        if !self.places.contains_key(place) {
            return Err(SyncRefusal::UnknownPlace);
        }
        let event_id = format!("{place}\n{event_id}");
        let counted = match stock.sold(book, &event_id, item, quantity) {
            Ok(c) => c,
            Err(StockRefusal::CheckShelf(i)) => return Err(SyncRefusal::SoldOut(i)),
            Err(e) => return Err(e.into()),
        };
        let push = self.push_item(book, stock, item)?;
        Ok(SaleReport { counted, push })
    }
}

/// The next number of the record. It only grows, and it survives a restart.
fn next_change_number<S: Store>(book: &ReceiptBook<'_, S>) -> Result<u64, SyncRefusal> {
    let entries = book
        .ledger
        .store()
        .entries()
        .map_err(|_| SyncRefusal::RecordUnreadable)?;
    verify(&entries).map_err(|_| SyncRefusal::RecordUnreadable)?;
    let last = entries
        .iter()
        .filter_map(|e| e.seq())
        .max()
        .unwrap_or(0)
        .max(0) as u64;
    Ok(last + 1)
}
