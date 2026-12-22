//! T-DP-954: BP-3.2.1, BP-3.2.1.2, BP-3.2.1.3, BP-3.2.2, BP-3.2.2.1, BP-3.2.2.2, F-DP-05,
//! SEQ-DP-05. Count stock, and watch for items running low or close to their date.
//!
//! Sales and deliveries are counted once by [`StockBook`]. This module adds the rest: a physical
//! count is compared and changes nothing until the owner or a manager accepts it, a large gap
//! comes with likely reasons (never theft), and an expiry discount is only a proposal.
//!
//! The reorder levels, what counts as a large gap, how close to its date an item is "near" and the
//! discount are the owner's and start unset. A discount is never below cost, and with no known
//! price or cost there is no proposal. Plain code does the sums. Nothing changes a price, orders
//! goods or sends.

use crate::booking_reminder::day_number;
use crate::cost_card::rupiah;
use crate::memory_facts::ReceiptBook;
use crate::p2_defs::Choice;
use crate::role::Role;
use crate::stock_rules::{Counted, StockBook, StockRefusal};
use reeve_receipts::Store;
use reeve_verify::Lang;
use std::collections::BTreeMap;

/// The owner's numbers. None has a default.
#[derive(Debug, Clone, Default)]
pub struct WatchRules {
    reorder: BTreeMap<String, u32>,
    large_gap: Option<u32>,
    discount: Option<(u32, u8)>,
}

impl WatchRules {
    pub fn new() -> WatchRules {
        WatchRules::default()
    }

    /// Flag the item when fewer than `level` units are free.
    pub fn set_reorder_level(
        &mut self,
        by: Role,
        item: &str,
        level: u32,
    ) -> Result<(), StockRefusal> {
        may(by)?;
        self.reorder.insert(item.to_string(), level);
        Ok(())
    }

    /// A count that is off by more than `units` is a large gap.
    pub fn set_large_gap(&mut self, by: Role, units: u32) -> Result<(), StockRefusal> {
        may(by)?;
        self.large_gap = Some(units);
        Ok(())
    }

    /// Propose `percent` off for items within `days` of their date.
    pub fn set_discount(&mut self, by: Role, days: u32, percent: u8) -> Result<(), StockRefusal> {
        may(by)?;
        if !(1..100).contains(&percent) {
            return Err(StockRefusal::BadPercent);
        }
        self.discount = Some((days, percent));
        Ok(())
    }
}

fn may(by: Role) -> Result<(), StockRefusal> {
    if by.may_decide() {
        Ok(())
    } else {
        Err(StockRefusal::NotAllowed)
    }
}

/// One item where the shelf and the book disagree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Difference {
    pub item: String,
    pub expected: u32,
    pub counted: u32,
    pub large: bool,
    /// The count in the book this was compared with.
    compared_at: Option<i64>,
}

impl Difference {
    /// Likely reasons for a large gap, to look into. Theft is never assumed.
    pub fn likely_reasons(&self, lang: Lang) -> Vec<&'static str> {
        if !self.large {
            return Vec::new();
        }
        let short = self.counted < self.expected;
        match (short, lang) {
            (true, Lang::English) => vec![
                "A sale was not recorded.",
                "Items were damaged or thrown away.",
                "Some are kept somewhere else.",
                "The count has a mistake.",
            ],
            (true, Lang::Indonesian) => vec![
                "Ada penjualan yang belum dicatat.",
                "Ada barang rusak atau dibuang.",
                "Sebagian disimpan di tempat lain.",
                "Hitungannya keliru.",
            ],
            (false, Lang::English) => vec![
                "A delivery was not recorded.",
                "A sale was recorded twice.",
                "The count has a mistake.",
            ],
            (false, Lang::Indonesian) => vec![
                "Ada kiriman yang belum dicatat.",
                "Ada penjualan yang dicatat dua kali.",
                "Hitungannya keliru.",
            ],
        }
    }
}

/// One physical count compared with the book. Nothing has changed yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CountReport {
    /// The caller's name for this counting, different for each one.
    pub count_id: String,
    pub differences: Vec<Difference>,
}

impl CountReport {
    pub fn question(&self, lang: Lang) -> Option<&'static str> {
        (!self.differences.is_empty()).then_some(match lang {
            Lang::English => "Accept these stock corrections?",
            Lang::Indonesian => "Terima koreksi stok ini?",
        })
    }

    /// With a large gap, counting again is recommended; otherwise accepting.
    pub fn choices(&self, lang: Lang) -> [Choice; 3] {
        let labels = match lang {
            Lang::English => ["Accept", "Count again", "Leave it"],
            Lang::Indonesian => ["Terima", "Hitung ulang", "Biarkan"],
        };
        let advised = usize::from(self.differences.iter().any(|d| d.large));
        std::array::from_fn(|i| Choice {
            label: labels[i].to_string(),
            recommended: i == advised,
        })
    }
}

/// Compares what was counted on the shelf with the book. An item with no count yet is refused:
/// its first count is entered with [`StockBook::set_count`].
pub fn compare(
    stock: &StockBook,
    rules: &WatchRules,
    count_id: &str,
    counted: &[(&str, u32)],
) -> Result<CountReport, StockRefusal> {
    let mut shelf = BTreeMap::new();
    for (item, units) in counted {
        if shelf.insert(*item, *units).is_some() {
            return Err(StockRefusal::CheckShelf(item.to_string()));
        }
    }
    let mut differences = Vec::new();
    for (item, counted) in shelf {
        let expected = stock
            .on_hand(item)
            .ok_or_else(|| StockRefusal::UnknownItem(item.to_string()))?;
        if counted != expected {
            differences.push(Difference {
                item: item.to_string(),
                expected,
                counted,
                large: rules
                    .large_gap
                    .is_some_and(|limit| expected.abs_diff(counted) > limit),
                compared_at: stock.counted_at(item),
            });
        }
    }
    Ok(CountReport {
        count_id: count_id.to_string(),
        differences,
    })
}

/// The owner's yes. Returns how many items changed; accepting again changes none. An item that was
/// counted again since is refused, so an old answer never takes the same units off twice.
pub fn accept<S: Store>(
    report: &CountReport,
    by: Role,
    stock: &mut StockBook,
    book: &mut ReceiptBook<'_, S>,
) -> Result<usize, StockRefusal> {
    may(by)?;
    let mut changed = 0;
    for d in &report.differences {
        let by_units = i64::from(d.counted) - i64::from(d.expected);
        if stock.correct(book, &report.count_id, &d.item, by_units, d.compared_at)?
            == Counted::Changed
        {
            changed += 1;
        }
    }
    Ok(changed)
}

/// An item with fewer free units than the owner's reorder level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LowStock {
    pub item: String,
    /// `None` when the item has no count, so it cannot be told.
    pub free: Option<u32>,
    pub level: u32,
}

/// Items to look at. Only items with a reorder level are judged.
pub fn low_stock(stock: &StockBook, rules: &WatchRules) -> Vec<LowStock> {
    rules
        .reorder
        .iter()
        .map(|(item, level)| LowStock {
            item: item.clone(),
            free: stock.available(item),
            level: *level,
        })
        .filter(|l| l.free.is_none_or(|free| free < l.level))
        .collect()
}

/// An item with a date on it, from the owner's records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dated<'a> {
    pub item: &'a str,
    /// `YYYY-MM-DD`.
    pub expires: &'a str,
    pub price_rupiah: Option<u64>,
    pub cost_rupiah: Option<u64>,
}

/// What Reeve says about an item's date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expiry {
    /// Not near its date.
    Fine,
    /// Past its date: check the shelf. No discount is proposed.
    Past,
    /// The owner has not set when and how much to discount.
    NoRule,
    /// The date, price or cost is missing or unreadable.
    Unknown,
    /// Selling at or below cost already, so there is no room for a discount.
    NoRoom,
    Propose(Discount),
}

/// A proposed price. It changes nothing by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Discount {
    pub price_rupiah: u64,
    pub was_rupiah: u64,
    pub days_left: u32,
    /// The owner's percent would have gone below cost, so the price stops at cost.
    pub at_cost: bool,
}

impl Discount {
    pub fn question(&self, item: &str, lang: Lang) -> String {
        let (now, was) = (
            rupiah(self.price_rupiah, lang),
            rupiah(self.was_rupiah, lang),
        );
        let days = self.days_left;
        match lang {
            Lang::English => format!(
                "Discount {item} from {was} to {now} before they expire? Days left: {days}."
            ),
            Lang::Indonesian => {
                format!("Diskon {item} dari {was} ke {now} sebelum kedaluwarsa? Sisa hari: {days}.")
            }
        }
    }

    pub fn choices(&self, lang: Lang) -> [Choice; 2] {
        let labels = match lang {
            Lang::English => ["Use this price", "Not now"],
            Lang::Indonesian => ["Pakai harga ini", "Nanti saja"],
        };
        let mut recommended = true;
        labels.map(|label| Choice {
            label: label.to_string(),
            recommended: std::mem::take(&mut recommended),
        })
    }
}

/// Looks at one item's date. `today` is `YYYY-MM-DD`.
pub fn check_expiry(rules: &WatchRules, today: &str, item: &Dated<'_>) -> Expiry {
    let (Some(today), Some(expires)) = (day_number(today), day_number(item.expires)) else {
        return Expiry::Unknown;
    };
    let Ok(days_left) = u32::try_from(expires - today) else {
        return Expiry::Past;
    };
    let Some((near, percent)) = rules.discount else {
        return Expiry::NoRule;
    };
    if days_left > near {
        return Expiry::Fine;
    }
    let (Some(price), Some(cost)) = (item.price_rupiah, item.cost_rupiah) else {
        return Expiry::Unknown;
    };
    if price <= cost {
        return Expiry::NoRoom;
    }
    let off = u128::from(price) * u128::from(100 - percent) / 100;
    let off = u64::try_from(off).unwrap_or(price);
    Expiry::Propose(Discount {
        price_rupiah: off.max(cost),
        was_rupiah: price,
        days_left,
        at_cost: off < cost,
    })
}
