//! T-DP-921: finance examples as synthetic data. Rounding, limits and no real transactions.

use reeve_packs::boarding_house::Day;
use reeve_packs::finance::*;
use reeve_packs::format::{parse, validate, Registry, ValidPack};

fn pack() -> ValidPack {
    validate(example_pack("owner-example"), "owner-example").expect("example pack is valid")
}
fn day(d: u32) -> Day {
    Day::new(2027, 1, d).unwrap()
}
fn bill(id: &str) -> Bill {
    fixture_bills().into_iter().find(|b| b.id == id).unwrap()
}

#[test]
fn the_example_pack_is_valid_and_installs_nothing_by_itself() {
    let json = example_pack_json("owner-example");
    assert!(parse(&json).is_ok());
    let p = pack();
    assert_eq!(p.id(), PACK_ID);
    assert!(
        p.has_card_type("late_fee") && p.has_card_type("instalment") && p.has_card_type("refund")
    );
    assert!(
        Registry::new().is_empty(),
        "a new registry starts empty (KEP-17)"
    );
    assert!(example_pack_json("x")["apps"]
        .as_array()
        .unwrap()
        .is_empty());
    assert!(example_pack_json("x")["hosts"]
        .as_array()
        .unwrap()
        .is_empty());
}

#[test]
fn late_fee_rounds_half_up_in_whole_rupiah() {
    assert_eq!(percent_bp(1_500_000, LATE_FEE_BP), Some(75_000));
    assert_eq!(percent_bp(1_333_333, LATE_FEE_BP), Some(66_667)); // 66,666.65
    assert_eq!(percent_bp(10, LATE_FEE_BP), Some(1)); // 0.5 rounds up
    assert_eq!(percent_bp(9, LATE_FEE_BP), Some(0)); // 0.45 rounds down
    assert_eq!(percent_bp(-1, LATE_FEE_BP), None);
    assert_eq!(
        percent_bp(i64::MAX, LATE_FEE_BP),
        None,
        "overflow is refused, not wrapped"
    );
    let p = pack();
    let fee = propose_late_fee(&p, &bill("B-K03"), day(8)).unwrap();
    assert_eq!(fee.amount, 66_667);
}

#[test]
fn instalments_always_add_up_exactly() {
    for total in [
        1_i64, 2, 3, 999, 1_333_333, 1_500_001, 49_999_999, 50_000_000,
    ] {
        for parts in 1..=MAX_INSTALMENTS {
            if total < parts as i64 {
                continue;
            }
            let v = split_exact(total, parts).unwrap();
            assert_eq!(v.iter().sum::<i64>(), total);
            assert!(v.iter().all(|x| *x > 0));
        }
    }
    assert_eq!(split_exact(0, 2), None);
    assert_eq!(split_exact(100, 0), None);
    assert_eq!(split_exact(1_333_333, 2).unwrap(), vec![666_666, 666_667]);
}

#[test]
fn amounts_read_well_in_both_languages() {
    assert_eq!(rupiah(1_500_000, ','), "Rp1,500,000");
    assert_eq!(rupiah(1_500_000, '.'), "Rp1.500.000");
    assert_eq!(rupiah(750, '.'), "Rp750");
    let f = propose_late_fee(&pack(), &bill("B-K01"), day(8)).unwrap();
    let t = f.owner_text();
    assert!(t.en.contains("Rp75,000") && t.id.contains("Rp75.000"));
}

#[test]
fn late_fee_waits_7_days_or_10_for_a_long_stay_and_is_charged_once() {
    let p = pack();
    let b = bill("B-K01"); // 3 months
    assert_eq!(
        propose_late_fee(&p, &b, day(7)),
        Err(Hold::TooEarly { days_left: 1 })
    );
    assert!(propose_late_fee(&p, &b, day(8)).is_ok());
    let long = bill("B-K04"); // 14 months
    assert!(matches!(
        propose_late_fee(&p, &long, day(10)),
        Err(Hold::TooEarly { days_left: 1 })
    ));
    assert!(propose_late_fee(&p, &long, day(11)).is_ok());
    let mut done = b.clone();
    done.fee_charged = true;
    assert_eq!(
        propose_late_fee(&p, &done, day(20)),
        Err(Hold::AlreadyCharged)
    );
    assert_eq!(
        propose_late_fee(&p, &bill("B-K02"), day(20)),
        Err(Hold::Paid)
    );
}

#[test]
fn instalments_follow_the_limits() {
    let p = pack();
    let b = bill("B-K01");
    let ok = propose_instalments(&p, &b, &[10, 20]).unwrap();
    assert_eq!(
        ok.iter().map(|x| x.amount).collect::<Vec<_>>(),
        vec![750_000, 750_000]
    );
    assert!(
        propose_instalments(&p, &b, &[25]).is_ok(),
        "day 25 is the last allowed day"
    );
    for bad in [&[5, 10, 15][..], &[10, 26], &[20, 10], &[0], &[]] {
        assert_eq!(
            propose_instalments(&p, &b, bad),
            Err(Hold::OwnerDecides),
            "{bad:?}"
        );
    }
    assert_eq!(
        propose_instalments(&p, &bill("B-K02"), &[10]),
        Err(Hold::Paid)
    );
    let mut huge = b.clone();
    huge.amount = MAX_BILL_RUPIAH + 1;
    assert_eq!(
        propose_instalments(&p, &huge, &[10]),
        Err(Hold::OutOfBounds)
    );
    let odd = propose_instalments(&p, &bill("B-K03"), &[10, 20]).unwrap();
    assert_eq!(odd.iter().map(|x| x.amount).sum::<i64>(), 1_333_333);
}

#[test]
fn refunds_are_capped_by_what_was_paid_and_the_pack() {
    let p = pack();
    let paid = bill("B-K02");
    assert!(propose_refund(&p, &paid, 1_500_000).is_ok());
    assert_eq!(
        propose_refund(&p, &paid, 1_500_001),
        Err(Hold::MoreThanPaid)
    );
    assert_eq!(propose_refund(&p, &paid, 0), Err(Hold::OutOfBounds));
    assert_eq!(propose_refund(&p, &paid, -5), Err(Hold::OutOfBounds));
    assert_eq!(
        propose_refund(&p, &bill("B-K01"), 1),
        Err(Hold::MoreThanPaid)
    );
}

#[test]
fn reminders_follow_br_005_and_skip_paid_bills() {
    let b = bill("B-K01");
    assert_eq!(
        reminder_for(&b, Day::new(2026, 12, 29).unwrap()),
        Some(Reminder::BeforeDue)
    );
    assert_eq!(reminder_for(&b, day(4)), Some(Reminder::Late3));
    assert_eq!(reminder_for(&b, day(11)), Some(Reminder::Late10));
    assert_eq!(reminder_for(&b, day(5)), None);
    assert_eq!(reminder_for(&bill("B-K02"), day(4)), None);
}

#[test]
fn every_money_proposal_asks_the_owner_and_nothing_executes() {
    let p = pack();
    let mut all = vec![propose_late_fee(&p, &bill("B-K01"), day(9)).unwrap()];
    all.push(propose_refund(&p, &bill("B-K02"), 100_000).unwrap());
    all.extend(propose_instalments(&p, &bill("B-K01"), &[10, 20]).unwrap());
    assert_eq!(all.len(), 4);
    for x in &all {
        assert_eq!(x.approval, Approval::Ask);
        assert!(!x.executes());
        let t = x.owner_text();
        assert!(t.en.contains("approval") && t.id.contains("persetujuan"));
    }
    assert!(
        !std::hint::black_box(LIVE_MONEY_ALLOWED),
        "payments are test mode only (BR-009)"
    );
}

#[test]
fn fees_and_refunds_never_rise_above_ask_and_the_rest_at_most_ask_if_unusual() {
    assert_eq!(MoneyKind::LateFee.highest(), Highest::Ask);
    assert_eq!(MoneyKind::Refund.highest(), Highest::Ask);
    assert_eq!(MoneyKind::Instalment.highest(), Highest::AskIfUnusual);
    assert!(MoneyKind::ALL
        .iter()
        .all(|k| k.highest() <= Highest::AskIfUnusual));
}

#[test]
fn the_crate_has_no_way_to_reach_a_network_or_a_payment_rail() {
    let manifest =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")).unwrap();
    let deps = manifest.split("[dependencies]").nth(1).unwrap();
    for word in [
        "reqwest", "hyper", "ureq", "stripe", "tokio", "http", "reeve",
    ] {
        assert!(!deps.contains(word), "unexpected dependency: {word}");
    }
}
