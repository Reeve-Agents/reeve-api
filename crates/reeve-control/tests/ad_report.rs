//! T-CN-758, the report of the ads of a place, for the ads of `ads.rs` (T-DP-757): what was spent for
//! which place and period, the period only when the report states it, never a campaign. All rows,
//! names and numbers are invented.

use crate::shop_gen::open_csv;
use reeve_control::book::ad_report::{questions, read, AdChoice};
use reeve_control::book::lines::{DaysAs, Why};
use reeve_control::book::plain_sheet::{columns, Mistake, Question, Stop};
use reeve_control::book::shop_file::Refused;
use reeve_verify::Lang;

fn per_day() -> AdChoice {
    AdChoice {
        from: "Date".into(),
        to: None,
        spent: "Spend".into(),
        thing: None,
        place: "shopee".into(),
        confirmed: false,
        days: None,
        thousands: None,
    }
}

fn per_period() -> AdChoice {
    AdChoice { from: "Start".into(), to: Some("End".into()), ..per_day() }
}

const DAILY: &str = "Date,Campaign,Spend,Clicks,Buyer Note\n\
2026-12-01,Kampanye Rahasia Satu,15000,40,Pembeli Contoh Satu\n\
2026-12-02,Kampanye Rahasia Satu,0,0,\n\
2026-12-03,Kampanye Rahasia Dua,22500,61,081200004477\n";

#[test]
fn one_row_a_day_gives_what_was_spent_and_no_period_nobody_stated() {
    let book = open_csv(DAILY);
    let c = columns(&book).unwrap();
    let got = read(&book, &c, &per_day()).unwrap();
    let spent: Vec<_> = got.spent.iter().map(|s| (s.from.to_string(), s.to.to_string(), s.amount)).collect();
    // A day with Rp0 makes no row, and the report states no period: no day is called Rp0 by it.
    assert_eq!(
        spent,
        vec![("2026-12-01".into(), "2026-12-01".into(), 15_000), ("2026-12-03".into(), "2026-12-03".into(), 22_500)]
    );
    assert_eq!(got.covers, None);
    assert!(got.spent.iter().all(|s| s.place == "shopee" && s.thing.is_none()));
    // Never a campaign, a click or a buyer: those columns are cut before any cell exists.
    assert_eq!(got.cut, 8);
    let all = format!("{got:?}");
    for planted in ["Kampanye", "Rahasia", "Pembeli", "081200004477"] {
        assert!(!all.contains(planted), "{planted}");
    }
}

#[test]
fn a_row_that_is_a_period_states_the_period_and_a_total_over_two_months_stays_one_row() {
    let file = "Start,End,Spend,Campaign\n\
2026-11-01,2026-11-30,300000,Kampanye Rahasia\n\
2026-12-01,2026-12-31,250000,Kampanye Rahasia\n\
2026-11-20,2026-12-10,90000,Kampanye Dua\n";
    let book = open_csv(file);
    let c = columns(&book).unwrap();
    let got = read(&book, &c, &per_period()).unwrap();
    assert_eq!(got.spent.len(), 3);
    let (first, last) = got.covers.unwrap();
    assert_eq!((first.to_string(), last.to_string()), ("2026-11-01".into(), "2026-12-31".into()));
    // Over two months: one row, not split. The ads of `ads.rs` ask the owner.
    let two = got.spent.iter().find(|s| s.amount == 90_000).unwrap();
    assert_eq!((two.from.to_string(), two.to.to_string()), ("2026-11-20".into(), "2026-12-10".into()));
    // A period that ends before it starts is refused with its column.
    let file = "Start,End,Spend\n2026-12-10,2026-12-01,1000\n";
    let book = open_csv(file);
    let c = columns(&book).unwrap();
    assert!(matches!(
        read(&book, &c, &per_period()),
        Err(Stop::Refused(Refused::Form(f))) if f.why == Why::Day && f.column == "End"
    ));
}

#[test]
fn only_a_product_column_gives_a_thing_and_a_buyer_in_it_is_refused() {
    let file = "Date,Product,Spend,Campaign\n2026-12-01,Totebag,15000,Kampanye Rahasia\n2026-12-02,Topi,5000,Kampanye Rahasia\n";
    let book = open_csv(file);
    let c = columns(&book).unwrap();
    let mut choice = per_day();
    choice.thing = Some("Product".into());
    let got = read(&book, &c, &choice).unwrap();
    assert_eq!(got.spent.iter().map(|s| s.thing.as_deref()).collect::<Vec<_>>(), vec![Some("Totebag"), Some("Topi")]);
    assert!(!format!("{got:?}").contains("Kampanye"));
    let file = "Date,Product,Spend\n2026-12-01,081200004477,15000\n";
    let book = open_csv(file);
    let c = columns(&book).unwrap();
    assert!(matches!(
        read(&book, &c, &choice),
        Err(Stop::Refused(Refused::Person { column, .. })) if column == "Product"
    ));
}

#[test]
fn spend_with_and_without_tax_is_asked_until_the_owner_says_which_was_paid() {
    let file = "Date,Spend Excl. Tax,Spend Incl. Tax\n2026-12-01,15000,16650\n";
    let book = open_csv(file);
    let c = columns(&book).unwrap();
    let mut choice = per_day();
    choice.spent = "Spend Incl. Tax".into();
    let asked = questions(&book, &c, &choice).unwrap();
    assert_eq!(asked, vec![Question::Tax { column: "Spend Incl. Tax".into(), other: "Spend Excl. Tax".into() }]);
    assert!(asked[0].words(Lang::English).contains("which of them is what was really paid"));
    assert!(asked[0].words(Lang::Indonesian).contains("mana yang benar-benar dibayar"));
    assert_eq!(read(&book, &c, &choice).unwrap_err(), Stop::Ask(asked));
    choice.confirmed = true;
    assert_eq!(read(&book, &c, &choice).unwrap().spent[0].amount, 16_650);
    // A report with one spend column is not asked.
    let book = open_csv(DAILY);
    let c = columns(&book).unwrap();
    assert!(questions(&book, &c, &per_day()).unwrap().is_empty());
}

#[test]
fn days_and_amounts_are_asked_once_with_two_examples_in_both_ways() {
    let file = "Date,Spend\n03/04/2026,\"1.500\"\n05/06/2026,\"2.500\"\n";
    let book = open_csv(file);
    let c = columns(&book).unwrap();
    let asked = questions(&book, &c, &per_day()).unwrap();
    assert_eq!(asked.len(), 2);
    assert!(matches!(&asked[0], Question::DayOrder { examples, .. } if examples == &["03/04/2026", "05/06/2026"]));
    assert!(matches!(&asked[1], Question::Thousands { examples, .. } if examples == &["1.500", "2.500"]));
    let mut dots = per_day();
    dots.days = Some(DaysAs::DayFirst);
    dots.thousands = Some('.');
    let got = read(&book, &c, &dots).unwrap();
    assert_eq!((got.spent[0].from.to_string(), got.spent[0].amount), ("2026-04-03".into(), 1_500));
    dots.days = Some(DaysAs::MonthFirst);
    assert_eq!(read(&book, &c, &dots).unwrap().spent[0].from.to_string(), "2026-03-04");
    // Commas: "1,250,000" is proved by the file, nobody is asked.
    let file = "Date,Spend\n2026-12-01,\"1,250,000\"\n";
    let book = open_csv(file);
    let c = columns(&book).unwrap();
    assert!(questions(&book, &c, &per_day()).unwrap().is_empty());
    assert_eq!(read(&book, &c, &per_day()).unwrap().spent[0].amount, 1_250_000);
}

#[test]
fn a_choice_that_does_not_fit_the_file_is_refused_by_name() {
    let book = open_csv(DAILY);
    let c = columns(&book).unwrap();
    let mut bad = per_day();
    bad.spent = "Cost".into();
    assert_eq!(read(&book, &c, &bad).unwrap_err(), Stop::Choice(Mistake::NoSuchColumn("Cost".into())));
    let mut bad = per_day();
    bad.thing = Some("Spend".into());
    assert_eq!(read(&book, &c, &bad).unwrap_err(), Stop::Choice(Mistake::Twice("Spend".into())));
    let mut bad = per_day();
    bad.place = "Toko Saya".into();
    assert_eq!(read(&book, &c, &bad).unwrap_err(), Stop::Choice(Mistake::Place));
    // The choice is plain data.
    let text = serde_json::to_string(&per_period()).unwrap();
    assert_eq!(serde_json::from_str::<AdChoice>(&text).unwrap(), per_period());
    assert!(serde_json::from_str::<AdChoice>(r#"{"from":"a","spent":"b","place":"c","campaign":"x"}"#).is_err());
}
