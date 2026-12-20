//! T-CT-803: the cost and monthly cap lines of the approval card (BR-020).
//!
//! Every value here is invented. Nothing calls a model.

use reeve_control::cost_card::{build, check_card, rupiah, CostBlock, CostInput, Estimate, Source};
use reeve_verify::Lang;

const LANGS: [Lang; 2] = [Lang::English, Lang::Indonesian];

fn measured(rupiah: u64, source: Source, cap: u64) -> CostInput {
    CostInput {
        estimate: Some(Estimate::Measured { rupiah, source }),
        monthly_cap: Some(cap),
    }
}

#[test]
fn inc1_card_reads_rp0_of_rp0_monthly_cap() {
    let en = build(CostInput::free_code(), Lang::English).unwrap();
    assert_eq!(en.cap_line, "Rp0 of Rp0 monthly cap");
    assert_eq!(en.cost_line, "Estimated cost this month: Rp0");
    let id = build(CostInput::free_code(), Lang::Indonesian).unwrap();
    assert_eq!(id.cap_line, "Rp0 dari batas bulanan Rp0");
    assert_eq!(id.cost_line, "Perkiraan biaya bulan ini: Rp0");
    for card in [&en, &id] {
        assert!(card.may_approve());
        assert!(check_card(card).is_empty(), "{:?}", check_card(card));
    }
}

#[test]
fn a_missing_cost_field_blocks_the_card() {
    let input = CostInput {
        estimate: None,
        monthly_cap: Some(0),
    };
    for lang in LANGS {
        assert_eq!(build(input, lang), Err(CostBlock::MissingEstimate));
    }
}

#[test]
fn an_unmeasured_cost_blocks_the_card_even_when_it_looks_like_zero() {
    let input = CostInput {
        estimate: Some(Estimate::Unmeasured),
        monthly_cap: Some(0),
    };
    for lang in LANGS {
        assert_eq!(build(input, lang), Err(CostBlock::Unmeasured));
    }
}

#[test]
fn a_missing_cap_blocks_the_card_and_is_not_read_as_rp0() {
    let input = CostInput {
        estimate: Some(Estimate::Measured {
            rupiah: 0,
            source: Source::Code,
        }),
        monthly_cap: None,
    };
    assert_eq!(build(input, Lang::English), Err(CostBlock::MissingCap));
    // A real cap of Rp0 is different from no cap.
    assert!(build(measured(0, Source::Code, 0), Lang::English).is_ok());
}

#[test]
fn a_code_or_mock_step_that_claims_a_cost_is_blocked() {
    for source in [Source::Code, Source::Mock] {
        assert_eq!(
            build(measured(5_000, source, 100_000), Lang::English),
            Err(CostBlock::CodeOrMockNotFree)
        );
    }
}

#[test]
fn a_block_has_a_plain_message_in_both_languages() {
    let all = [
        CostBlock::MissingEstimate,
        CostBlock::Unmeasured,
        CostBlock::MissingCap,
        CostBlock::CodeOrMockNotFree,
    ];
    for block in all {
        for lang in LANGS {
            let msg = block.owner_message(lang);
            assert!(!msg.is_empty());
            assert!(
                reeve_workflow::copy::contains_jargon(msg).is_none(),
                "{msg}"
            );
        }
    }
    assert_ne!(
        CostBlock::MissingCap.owner_message(Lang::English),
        CostBlock::MissingCap.owner_message(Lang::Indonesian)
    );
}

#[test]
fn the_card_shows_the_numbers_it_was_given_never_fixed_text() {
    let en = build(measured(25_000, Source::Model, 100_000), Lang::English).unwrap();
    assert_eq!(en.cap_line, "Rp25,000 of Rp100,000 monthly cap");
    assert!(en.may_approve());
    let id = build(measured(25_000, Source::Model, 100_000), Lang::Indonesian).unwrap();
    assert_eq!(id.cap_line, "Rp25.000 dari batas bulanan Rp100.000");
    assert_eq!(id.cost_line, "Perkiraan biaya bulan ini: Rp25.000");
}

#[test]
fn a_cost_above_the_cap_is_shown_and_cannot_be_approved() {
    for lang in LANGS {
        let card = build(measured(30_000, Source::Model, 0), lang).unwrap();
        assert!(!card.within_cap());
        assert!(!card.may_approve());
        assert!(check_card(&card).is_empty(), "{:?}", check_card(&card));
    }
    let en = build(measured(30_000, Source::Model, 0), Lang::English).unwrap();
    assert_eq!(en.cap_line, "Rp30,000 of Rp0 monthly cap");
    assert!(en.note.contains("above your monthly cap"));
}

#[test]
fn a_cost_exactly_at_the_cap_is_still_inside_it() {
    let card = build(measured(50_000, Source::Model, 50_000), Lang::English).unwrap();
    assert!(card.within_cap());
    assert!(card.may_approve());
}

#[test]
fn rupiah_is_grouped_the_way_each_language_reads_it() {
    assert_eq!(rupiah(0, Lang::English), "Rp0");
    assert_eq!(rupiah(999, Lang::Indonesian), "Rp999");
    assert_eq!(rupiah(1_000, Lang::Indonesian), "Rp1.000");
    assert_eq!(rupiah(1_500_000, Lang::English), "Rp1,500,000");
    assert_eq!(rupiah(12_345_678, Lang::Indonesian), "Rp12.345.678");
}

#[test]
fn planted_card_defects_are_caught() {
    let good = build(measured(25_000, Source::Model, 100_000), Lang::English).unwrap();
    assert!(check_card(&good).is_empty());

    // Hardcoded text: the cap line no longer matches the numbers.
    let mut hardcoded = good.clone();
    hardcoded.cap_line = "Rp0 of Rp0 monthly cap".to_string();
    assert!(check_card(&hardcoded)
        .iter()
        .any(|p| p.contains("cap line")));

    // Cost line without the amount.
    let mut no_cost = good.clone();
    no_cost.cost_line = "Estimated cost this month".to_string();
    assert!(check_card(&no_cost).iter().any(|p| p.contains("cost line")));

    // Over the cap but the note stays calm.
    let mut calm = build(measured(30_000, Source::Model, 0), Lang::English).unwrap();
    calm.note = "Nothing here costs money.".to_string();
    assert!(check_card(&calm)
        .iter()
        .any(|p| p.contains("above the cap")));

    // Empty heading.
    let mut empty = good.clone();
    empty.heading.clear();
    assert!(check_card(&empty).iter().any(|p| p.contains("heading")));

    // Technical or internal words.
    let mut jargon = good.clone();
    jargon.note = "The ledger holds the receipt and the payload.".to_string();
    let found = check_card(&jargon);
    assert!(found.iter().any(|p| p.contains("ledger")));
    assert!(found.iter().any(|p| p.contains("receipt")));
    assert!(found.iter().any(|p| p.contains("payload")));
}

#[test]
fn both_languages_read_differently_and_stay_plain() {
    let en = build(CostInput::free_code(), Lang::English).unwrap();
    let id = build(CostInput::free_code(), Lang::Indonesian).unwrap();
    assert_ne!(en.text(), id.text());
    for card in [en, id] {
        assert!(reeve_workflow::copy::contains_jargon(&card.text()).is_none());
    }
}
