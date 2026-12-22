//! T-DP-943: BP-2.2.2, BP-2.2.2.1, BP-2.2.2.2, F-DP-09, SEQ-DP-09, BR-012, BR-020.
//! Amounts are whole rupiah, including odd amounts. Percentage discounts are not offered.
//! The discount limit is owner-set [AWAITING DATA: owner-set discount limit].
use crate::p2_defs::Choice;
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{
    append_checked, canonical_json, sha256_hex, Body, DecisionBody, Ledger, PiiScanner, Store,
};
use reeve_verify::Lang;
use serde_json::json;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuoteLine {
    pub item: String,
    pub quantity: u64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuoteHold {
    Clock,
    Expired,
    MissingPrice,
    ZeroQuantity,
    Overflow,
    LimitMissing,
    LimitExceeded,
    ExcessDiscount,
    Empty,
    Receipt,
}
impl QuoteHold {
    fn code(self) -> &'static str {
        match self {
            Self::Clock => "clock_unavailable",
            Self::Expired => "price_expired",
            Self::MissingPrice => "price_missing",
            Self::ZeroQuantity => "zero_quantity",
            Self::Overflow => "total_overflow",
            Self::LimitMissing => "limit_missing",
            Self::LimitExceeded => "limit_exceeded",
            Self::ExcessDiscount => "excess_discount",
            Self::Empty => "empty_quote",
            Self::Receipt => "receipt_failed",
        }
    }
    pub fn owner_message(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Self::Clock, Lang::English) => "The time is unavailable. Please try again.",
            (Self::Clock, Lang::Indonesian) => "Waktu tidak tersedia. Silakan coba lagi.",
            (Self::Expired, Lang::English) => "The price list has expired. Please update it.",
            (Self::Expired, Lang::Indonesian) => {
                "Daftar harga sudah kedaluwarsa. Silakan perbarui."
            }
            (Self::MissingPrice, Lang::English) => "An item has no listed price. Please add it.",
            (Self::MissingPrice, Lang::Indonesian) => "Ada barang tanpa harga. Silakan tambahkan.",
            (Self::ZeroQuantity, Lang::English) => "An item has no quantity. Please add one.",
            (Self::ZeroQuantity, Lang::Indonesian) => {
                "Jumlah barang belum diisi. Silakan isi jumlahnya."
            }
            (Self::Overflow, Lang::English) => {
                "The total is too large to calculate. Please check the items."
            }
            (Self::Overflow, Lang::Indonesian) => {
                "Total terlalu besar untuk dihitung. Silakan periksa barangnya."
            }
            (Self::LimitMissing, Lang::English) => "Please set the discount limit first.",
            (Self::LimitMissing, Lang::Indonesian) => "Silakan tentukan batas diskon dulu.",
            (Self::LimitExceeded, Lang::English) => {
                "This discount is above your limit. What would you like to do?"
            }
            (Self::LimitExceeded, Lang::Indonesian) => {
                "Diskon ini melebihi batas Anda. Apa yang ingin Anda lakukan?"
            }
            (Self::ExcessDiscount, Lang::English) => {
                "The discount is larger than the total. Please lower it."
            }
            (Self::ExcessDiscount, Lang::Indonesian) => {
                "Diskon lebih besar dari total. Silakan kurangi diskonnya."
            }
            (Self::Empty, Lang::English) => "There are no items in this quote. Please add an item.",
            (Self::Empty, Lang::Indonesian) => {
                "Penawaran ini belum berisi barang. Silakan tambahkan barang."
            }
            (Self::Receipt, Lang::English) => "The quote could not be recorded. Please try again.",
            (Self::Receipt, Lang::Indonesian) => {
                "Penawaran tidak dapat dicatat. Silakan coba lagi."
            }
        }
    }
    pub fn choices(self, lang: Lang) -> Vec<Choice> {
        if self != Self::LimitExceeded {
            return Vec::new();
        }
        let labels = match lang {
            Lang::English => [
                "Approve this discount",
                "Lower it to my limit",
                "Explain first",
            ],
            Lang::Indonesian => [
                "Setujui diskon ini",
                "Turunkan ke batas saya",
                "Jelaskan dulu",
            ],
        };
        labels
            .into_iter()
            .enumerate()
            .map(|(i, label)| Choice {
                label: label.to_string(),
                recommended: i == 1,
            })
            .collect()
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum QuoteResult {
    Ready { total_rupiah: u64 },
    Held(QuoteHold),
}

fn calculate(
    lines: &[QuoteLine],
    prices: &BTreeMap<String, u64>,
    discount: u64,
    limit: Option<u64>,
    now: Option<u64>,
    valid_until: u64,
) -> QuoteResult {
    let Some(now) = now.filter(|n| *n <= (i64::MAX as u64 - 25_200)) else {
        return QuoteResult::Held(QuoteHold::Clock);
    };
    if now >= valid_until {
        return QuoteResult::Held(QuoteHold::Expired);
    }
    if lines.is_empty() {
        return QuoteResult::Held(QuoteHold::Empty);
    }
    let mut total = 0u64;
    for line in lines {
        if line.quantity == 0 {
            return QuoteResult::Held(QuoteHold::ZeroQuantity);
        }
        let Some(price) = prices.get(&line.item) else {
            return QuoteResult::Held(QuoteHold::MissingPrice);
        };
        let Some(next) = price
            .checked_mul(line.quantity)
            .and_then(|value| total.checked_add(value))
        else {
            return QuoteResult::Held(QuoteHold::Overflow);
        };
        total = next;
    }
    if discount > 0 {
        let Some(limit) = limit else {
            return QuoteResult::Held(QuoteHold::LimitMissing);
        };
        if discount > limit {
            return QuoteResult::Held(QuoteHold::LimitExceeded);
        }
    }
    let Some(total_rupiah) = total.checked_sub(discount) else {
        return QuoteResult::Held(QuoteHold::ExcessDiscount);
    };
    QuoteResult::Ready { total_rupiah }
}

/// Records every decision before returning a usable quote. A failed receipt holds the quote.
#[allow(clippy::too_many_arguments)]
pub fn quote<S: Store>(
    lines: &[QuoteLine],
    prices: &BTreeMap<String, u64>,
    discount: u64,
    limit: Option<u64>,
    now: Option<u64>,
    valid_until: u64,
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
) -> QuoteResult {
    let result = calculate(lines, prices, discount, limit, now, valid_until);
    let code = match result {
        QuoteResult::Ready { .. } => "quote_ready",
        QuoteResult::Held(reason) => reason.code(),
    };
    let input: Vec<_> = lines
        .iter()
        .map(|line| json!([line.item, line.quantity.to_string()]))
        .collect();
    let price_strings: BTreeMap<_, _> = prices
        .iter()
        .map(|(item, price)| (item, price.to_string()))
        .collect();
    let digest = sha256_hex(canonical_json(&json!({"lines": input, "prices": price_strings, "discount": discount.to_string(), "limit": limit.map(|n| n.to_string()), "valid_until": valid_until.to_string(), "result": code})).expect("serializable quote").as_bytes());
    let at = now
        .and_then(|n| i64::try_from(n).ok())
        .filter(|n| *n <= i64::MAX - 25_200)
        .map(wib_timestamp)
        .unwrap_or_else(|| "unknown".to_string());
    let body = Body::Decision(DecisionBody {
        at,
        workspace: "quotes".into(),
        run_id: digest.clone(),
        agent: "quote".into(),
        conversation_id: "quote".into(),
        trace_hash: digest,
        action: Some(code.into()),
        action_class: None,
        subject: None,
    });
    if append_checked(ledger, scanner, &body).is_err() {
        return QuoteResult::Held(QuoteHold::Receipt);
    }
    result
}
