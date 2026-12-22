//! T-DP-943 independent price, whole-rupiah and discount boundary checks.
use reeve_control::quote::{quote, QuoteHold, QuoteLine, QuoteResult};
use reeve_receipts::{Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::Lang;
use std::collections::BTreeMap;

fn line(item: &str, quantity: u64) -> QuoteLine {
    QuoteLine {
        item: item.into(),
        quantity,
    }
}
fn run(
    lines: &[QuoteLine],
    prices: &BTreeMap<String, u64>,
    discount: u64,
    limit: Option<u64>,
    now: Option<u64>,
    until: u64,
) -> QuoteResult {
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let result = quote(
        lines,
        prices,
        discount,
        limit,
        now,
        until,
        &mut ledger,
        &PiiScanner::new([] as [&str; 0]),
    );
    assert_eq!(ledger.store().entries().unwrap().len(), 1);
    result
}
#[test]
fn expired_price_list_and_item_specific_prices_are_held() {
    let prices = [("a".to_owned(), 101)].into_iter().collect();
    assert_eq!(
        run(&[line("a", 1)], &prices, 0, None, Some(10), 10),
        QuoteResult::Held(QuoteHold::Expired)
    );
    assert_eq!(
        run(&[line("b", 1)], &prices, 0, None, Some(9), 10),
        QuoteResult::Held(QuoteHold::MissingPrice)
    );
    assert_eq!(
        run(&[line("a", 1), line("b", 1)], &prices, 0, None, Some(9), 10),
        QuoteResult::Held(QuoteHold::MissingPrice)
    );
}
#[test]
fn odd_whole_rupiah_and_discount_boundaries() {
    let prices = [("a".to_owned(), 101)].into_iter().collect();
    let lines = [line("a", 3)];
    assert_eq!(
        run(&lines, &prices, 0, None, Some(9), 10),
        QuoteResult::Ready { total_rupiah: 303 }
    );
    assert_eq!(
        run(&lines, &prices, 1, Some(1), Some(9), 10),
        QuoteResult::Ready { total_rupiah: 302 }
    );
    assert_eq!(
        run(&lines, &prices, 2, Some(1), Some(9), 10),
        QuoteResult::Held(QuoteHold::LimitExceeded)
    );
    assert_eq!(
        run(&lines, &prices, 1, None, Some(9), 10),
        QuoteResult::Held(QuoteHold::LimitMissing)
    );
    for lang in [Lang::English, Lang::Indonesian] {
        assert!(QuoteHold::LimitExceeded.owner_message(lang).ends_with('?'));
        let choices = QuoteHold::LimitExceeded.choices(lang);
        assert_eq!(choices.len(), 3);
        assert_eq!(choices.iter().filter(|c| c.recommended).count(), 1);
        assert!(choices[1].recommended);
    }
}
#[test]
fn invalid_quantity_empty_discount_and_overflow_are_held() {
    let prices = [("a".to_owned(), u64::MAX)].into_iter().collect();
    assert_eq!(
        run(&[], &prices, 0, None, Some(9), 10),
        QuoteResult::Held(QuoteHold::Empty)
    );
    assert_eq!(
        run(&[line("a", 0)], &prices, 0, None, Some(9), 10),
        QuoteResult::Held(QuoteHold::ZeroQuantity)
    );
    assert_eq!(
        run(&[line("a", 2)], &prices, 0, None, Some(9), 10),
        QuoteResult::Held(QuoteHold::Overflow)
    );
    let small = [("a".to_owned(), 1)].into_iter().collect();
    assert_eq!(
        run(&[line("a", 1)], &small, 2, Some(2), Some(9), 10),
        QuoteResult::Held(QuoteHold::ExcessDiscount)
    );
    assert_eq!(
        run(&[line("a", 1)], &small, 0, None, None, 10),
        QuoteResult::Held(QuoteHold::Clock)
    );
}
#[test]
fn receipts_are_written_without_quote_text_and_failure_holds() {
    let prices = [("private item".to_owned(), 101)].into_iter().collect();
    let scanner = PiiScanner::new([] as [&str; 0]);
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    assert_eq!(
        quote(
            &[line("private item", 1)],
            &prices,
            0,
            None,
            Some(9),
            10,
            &mut ledger,
            &scanner
        ),
        QuoteResult::Ready { total_rupiah: 101 }
    );
    let stored = format!("{:?}", ledger.store().entries().unwrap());
    assert!(!stored.contains("private item"));
    let mut failed = Ledger::open(MemoryStore {
        fail_writes: true,
        ..MemoryStore::default()
    })
    .unwrap();
    assert_eq!(
        quote(
            &[line("private item", 1)],
            &prices,
            0,
            None,
            Some(9),
            10,
            &mut failed,
            &scanner
        ),
        QuoteResult::Held(QuoteHold::Receipt)
    );
    assert!(failed.store().entries().unwrap().is_empty());
}
