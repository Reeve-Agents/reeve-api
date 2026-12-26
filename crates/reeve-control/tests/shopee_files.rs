//! T-CN-757, Shopee: the card `shopee-payout-file` reads the income file of a seller. Its headings come
//! from a public page of a third party (BigSeller) and none has been seen in a real file, so the card
//! reads and shows and changes nothing. There is no card of the order file of Shopee: no public page
//! lists its headings. All rows, names and numbers are invented.

use crate::shop_gen::{
    card, card_text, csv_line, open_csv, payouts, seen, wanted, Dice, Money, Plan, Template,
    PLANTED,
};
use reeve_connectors::cards::check::{judge_with, parse_day};
use reeve_control::book::line::Kind;
use reeve_control::book::lines::Why;
use reeve_control::book::shop_file::{check_form, recognise, Reader, Recognised, Refused};
use reeve_verify::Lang;

const CARD: &str = "shopee-payout-file";

fn template() -> Template {
    Template::of(&card(CARD), &[])
}

fn reader() -> Reader {
    Reader::from_card(&card(CARD), "payout").unwrap()
}

fn folder() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../reeve-connectors/cards")
}

/// Plain numbers: the card does not say what a point is, so the owner would be asked.
fn plan(i: u64, template: &Template, dice: &mut Dice) -> Plan {
    let mut plan = Plan::of(i, template, dice);
    plan.money = Money::Plain;
    plan.with_buyers = false;
    plan
}

#[test]
fn the_card_is_good_reads_and_shows_and_changes_nothing_and_names_where_it_came_from() {
    let today = parse_day("2026-12-26").unwrap();
    let verdict = judge_with(&card_text(CARD), Some(&folder()), today, &check_form);
    assert!(verdict.accepted(), "{:?}", verdict.refusals);
    assert!(verdict.reading && !verdict.changing);
    // Every heading is one that no real file has shown.
    assert_eq!(verdict.unseen.len(), 13);
    let read = &card(CARD).read[0];
    let file = read.file.as_ref().unwrap();
    assert_eq!(file.sources.len(), 1);
    assert!(file.sources[0]
        .link
        .starts_with("https://help.bigseller.pro/"));
    assert_eq!(file.sources[0].read_on, "2026-12-26");
    // No person is in the card: the buyer's own columns are not known, so a file that has one is
    // refused by its name (below).
    assert!(read.drop.is_empty());
}

#[test]
fn fifty_invented_files_give_the_lines_of_their_model_and_the_payout_judges_none() {
    let template = template();
    let mut dice = Dice(7571);
    for i in 0..50u64 {
        let plan = plan(i, &template, &mut dice);
        let made = payouts(&template, &plan, &mut dice, 0);
        let got = reader()
            .read(&open_csv(&made.text), None)
            .unwrap_or_else(|why| panic!("file {i}: {}\n{}", why.words(Lang::English), made.text));
        assert_eq!(seen(&got.lines), wanted(&made), "file {i}\n{}", made.text);
        assert_eq!((got.rows, got.differences), (made.rows, 0), "file {i}");
    }
}

#[test]
fn what_the_file_says_was_paid_out_judges_the_lines_to_the_rupiah() {
    let template = template();
    let mut dice = Dice(7572);
    for (i, off) in [-1, 1, -5_000, 5_000, -123_456, 77].into_iter().enumerate() {
        let plan = plan(i as u64, &template, &mut dice);
        let made = payouts(&template, &plan, &mut dice, off);
        let got = reader().read(&open_csv(&made.text), None).unwrap();
        assert_eq!(got.differences, 1, "{off}");
        assert_eq!(seen(&got.lines), wanted(&made), "{off}\n{}", made.text);
        let line = got
            .lines
            .iter()
            .find(|l| matches!(l.kind, Kind::Difference | Kind::DifferenceMore))
            .unwrap();
        // Less was paid out than the lines say, or more; the line says by how much.
        let kind = if off < 0 {
            Kind::Difference
        } else {
            Kind::DifferenceMore
        };
        assert_eq!((line.kind, line.amount), (kind, off.unsigned_abs()));
    }
}

#[test]
fn a_heading_that_is_not_in_the_card_is_named_also_in_the_language_of_the_owner_and_never_guessed()
{
    let template = template();
    let mut dice = Dice(7573);
    let made = payouts(&template, &plan(1, &template, &mut dice), &mut dice, 0);
    let first = made.headings[0].clone();
    for (heading, new) in [
        ("Product Price", "Harga Produk"),
        ("Final Amount", "Jumlah Akhir"),
        ("Commission Fee", "Biaya Komisi"),
        ("Order Creation Date", "Tanggal Pesanan Dibuat"),
    ] {
        let text = made.text.replacen(heading, new, 1);
        match reader().read(&open_csv(&text), None) {
            Err(Refused::Form(f)) => assert_eq!((f.why, f.column.as_str()), (Why::NewColumn, new)),
            other => panic!("{heading}: {other:?} {first}"),
        }
    }
    // A column that is a buyer's, whatever its name: it is not known, so it is named.
    let text = made.text.replacen('\n', ",Buyer Username\n", 1);
    let text: String = text
        .lines()
        .enumerate()
        .map(|(n, l)| {
            if n == 0 {
                format!("{l}\n")
            } else {
                format!("{l},{}\n", PLANTED[0])
            }
        })
        .collect();
    match reader().read(&open_csv(&text), None) {
        Err(Refused::Form(f)) => assert_eq!(f.column, "Buyer Username"),
        other => panic!("{other:?}"),
    }
    // And the cell content is nowhere in the words.
    let why = reader().read(&open_csv(&text), None).unwrap_err();
    assert!(!why.words(Lang::Indonesian).contains(PLANTED[0]));
}

#[test]
fn a_column_more_less_or_twice_is_refused_by_its_name() {
    let template = template();
    let mut dice = Dice(7574);
    for i in 0..10u64 {
        let made = payouts(&template, &plan(i, &template, &mut dice), &mut dice, 0);
        let table = |f: &dyn Fn(&mut Vec<Vec<String>>)| {
            let mut t: Vec<Vec<String>> = made
                .text
                .lines()
                .map(|l| l.split(',').map(String::from).collect())
                .collect();
            f(&mut t);
            open_csv(&(t.iter().map(|r| csv_line(r)).collect::<Vec<_>>().join("\n") + "\n"))
        };
        let more = table(&|t| {
            t[0].push("Premium Fee".into());
            t.iter_mut().skip(1).for_each(|r| r.push(String::new()));
        });
        assert!(
            matches!(reader().read(&more, None), Err(Refused::Form(f)) if f.column == "Premium Fee"),
            "{i}"
        );
        let day = made
            .headings
            .iter()
            .position(|h| h == "Order Creation Date")
            .unwrap();
        let less = table(&|t| {
            t.iter_mut().for_each(|r| {
                r.remove(day);
            })
        });
        assert!(
            matches!(reader().read(&less, None), Err(Refused::Form(f)) if f.why == Why::NoColumn),
            "{i}"
        );
        let twice = table(&|t| {
            let first = t[0][0].clone();
            t[0][1] = first;
        });
        assert!(
            matches!(reader().read(&twice, None), Err(Refused::Twice { .. })),
            "{i}"
        );
    }
}

#[test]
fn a_day_in_a_form_nobody_has_seen_is_asked_and_so_is_a_dot_in_an_amount() {
    let head = "Order Creation Date,Product Price,Shipping Fee Paid by Buyer,Shipping Fee Rebate From Shopee,Reverse Shipping Fee,Commission Fee,Transaction Fee,Service Fee,Refund Amount to Buyer,Seller Voucher,Voucher & Subsidy Shopee,Lost Package Compensation,Final Amount\n";
    let one = |day: &str, price: &str, paid: &str| {
        let text = format!("{head}{day},{price},0,0,0,0,0,0,0,0,0,0,{paid}\n");
        reader().read(&open_csv(&text), None)
    };
    assert_eq!(
        one("2026-12-03", "150000", "150000").unwrap().lines.len(),
        1
    );
    // The day as people write it is not guessed: nobody has seen how a real file writes it.
    match one("03/12/2026", "150000", "150000") {
        Err(Refused::Form(f)) => assert_eq!(
            (f.why, f.column.as_str(), f.at.as_str()),
            (Why::Day, "Order Creation Date", "A2")
        ),
        other => panic!("{other:?}"),
    }
    // 150.000 is not 150: the card does not say what a point is, so the owner is asked.
    match one("2026-12-03", "\"150.000\"", "150000") {
        Err(Refused::Form(f)) => assert_eq!(
            (f.why, f.column.as_str()),
            (Why::Thousands, "Product Price")
        ),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_fee_written_the_other_way_is_not_silently_a_fee() {
    // The card says that fees are written with a minus. A file that writes one without is not what
    // the card knows: the amount is "other money" under the name of its column, and the payout shows
    // the difference.
    let head = "Order Creation Date,Product Price,Shipping Fee Paid by Buyer,Shipping Fee Rebate From Shopee,Reverse Shipping Fee,Commission Fee,Transaction Fee,Service Fee,Refund Amount to Buyer,Seller Voucher,Voucher & Subsidy Shopee,Lost Package Compensation,Final Amount\n";
    let text = format!("{head}2026-12-03,150000,0,0,0,4500,0,0,0,0,0,0,145500\n");
    let got = reader().read(&open_csv(&text), None).unwrap();
    let kinds: Vec<(Kind, u64)> = got.lines.iter().map(|l| (l.kind, l.amount)).collect();
    assert!(kinds.contains(&(Kind::OtherIn, 4500)), "{kinds:?}");
    assert_eq!(
        got.lines
            .iter()
            .find(|l| l.kind == Kind::OtherIn)
            .unwrap()
            .name
            .as_deref(),
        Some("Commission Fee")
    );
    assert_eq!(got.differences, 1);
}

#[test]
fn the_six_recorded_answers_give_what_their_kind_says() {
    let dir = folder().join(CARD);
    let read = |name: &str| {
        let bytes = std::fs::read(dir.join(name)).unwrap();
        reader().read(
            &reeve_connectors::forms::sheet::open(&bytes, name).unwrap(),
            None,
        )
    };
    let good = read("good-1.csv").unwrap();
    assert_eq!((good.rows, good.lines.len(), good.differences), (2, 9, 0));
    assert_eq!(read("empty-1.csv").unwrap_err(), Refused::Nothing);
    assert!(matches!(read("broken-1.csv"), Err(Refused::Form(f)) if f.column == "Biaya Layanan"));
    assert_eq!(read("repeated-1.csv").unwrap().lines.len(), 4);
    assert_eq!(
        read("late-1.csv").unwrap().lines[0].day.to_string(),
        "2026-01-02"
    );
    // A buyer's column that nobody listed, with a formula in it: named, and nothing is kept.
    assert!(matches!(read("hostile-1.csv"), Err(Refused::Form(f)) if f.column == "Buyer Username"));
}

#[test]
fn the_card_is_recognised_by_its_headings_and_a_file_of_another_form_is_not() {
    let readers = [reader()];
    let head = "Order Creation Date,Product Price,Shipping Fee Paid by Buyer,Shipping Fee Rebate From Shopee,Reverse Shipping Fee,Commission Fee,Transaction Fee,Service Fee,Refund Amount to Buyer,Seller Voucher,Voucher & Subsidy Shopee,Lost Package Compensation,Final Amount\n";
    let book = open_csv(&format!(
        "{head}2026-12-03,150000,0,0,0,-4500,0,0,0,0,0,0,145500\n"
    ));
    assert_eq!(recognise(&readers, &book), Recognised::One(0));
    let other = open_csv("Order ID,Created,Status\nINV-1,2026-12-03,Completed\n");
    assert_eq!(
        recognise(&readers, &other),
        Recognised::Unknown {
            closest: None,
            new: Vec::new()
        }
    );
}
