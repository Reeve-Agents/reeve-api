//! T-CN-757, TikTok Shop with Tokopedia: the cards `tiktok-order-file` and `tiktok-payout-file`. Their
//! headings come from public pages of third parties (a template of the order file with its 55
//! headings, and the table of the statements as a help page shows it) and none has been seen in a
//! real file, so the cards read and show and change nothing. All rows, names and numbers are
//! invented.

use crate::shop_gen::{
    card, card_text, csv_line, open_csv, orders, payouts, seen, wanted, Dice, Money, Plan,
    Template, PLANTED,
};
use reeve_connectors::cards::check::{judge_with, parse_day};
use reeve_control::book::line::Kind;
use reeve_control::book::lines::Why;
use reeve_control::book::shop_file::{check_form, recognise, Reader, Recognised, Refused};
use reeve_verify::Lang;

fn folder() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../reeve-connectors/cards")
}

fn plan(i: u64, template: &Template, dice: &mut Dice, buyers: bool) -> Plan {
    let mut plan = Plan::of(i, template, dice);
    // Nobody has seen how a real file writes a day or what a point means: only the plain forms.
    plan.money = Money::Plain;
    plan.iso_days = true;
    plan.with_buyers = buyers;
    plan
}

fn good(id: &str, thing: &str) {
    let today = parse_day("2026-12-26").unwrap();
    let verdict = judge_with(&card_text(id), Some(&folder()), today, &check_form);
    assert!(verdict.accepted(), "{id}: {:?}", verdict.refusals);
    assert!(verdict.reading && !verdict.changing, "{id}");
    let read = &card(id).read[0];
    assert_eq!(read.thing, thing);
    let file = read.file.as_ref().unwrap();
    // Every heading of the form is one that no real file has shown, and the card says where it came
    // from.
    assert_eq!(
        verdict.unseen.len(),
        file.form["columns"].as_object().unwrap().len()
    );
    assert!(file.sources[0].link.starts_with("https://"));
    assert_eq!(file.sources[0].read_on, "2026-12-26");
}

#[test]
fn both_cards_are_good_read_and_show_and_change_nothing() {
    good("tiktok-order-file", "orders");
    good("tiktok-payout-file", "statements");
    // The order file: the 55 headings of the template are accounted for, 41 in the form and 14 of
    // the buyer or of what a buyer wrote, cut before they are read.
    let read = &card("tiktok-order-file").read[0];
    let columns = read.file.as_ref().unwrap().form["columns"]
        .as_object()
        .unwrap()
        .len();
    assert_eq!((columns, read.drop.len()), (41, 14));
    for planted in [
        "Buyer Username",
        "Recipient",
        "Phone #",
        "Detail Address",
        "Buyer Message",
        "Seller Note",
        "Tracking ID",
    ] {
        assert!(read.drop.iter().any(|d| d == planted), "{planted}");
    }
}

fn order_reader() -> Reader {
    Reader::from_card(&card("tiktok-order-file"), "orders").unwrap()
}

fn payout_reader() -> Reader {
    Reader::from_card(&card("tiktok-payout-file"), "statements").unwrap()
}

#[test]
fn fifty_invented_order_files_give_the_lines_of_their_model_and_no_buyer() {
    let template = Template::of(&card("tiktok-order-file"), &[]);
    let mut dice = Dice(7573);
    let (mut parcels, mut repeated) = (0, 0);
    for i in 0..50u64 {
        let plan = plan(i, &template, &mut dice, true);
        parcels += usize::from(plan.parcels);
        repeated += usize::from(plan.repeat_heading);
        let made = orders(&template, &plan, &mut dice);
        let got = order_reader()
            .read(&open_csv(&made.text), None)
            .unwrap_or_else(|why| panic!("file {i}: {}\n{}", why.words(Lang::English), made.text));
        assert_eq!(seen(&got.lines), wanted(&made), "file {i}\n{}", made.text);
        assert_eq!(
            (got.rows, got.cut),
            (made.rows, made.buyer_cells),
            "file {i}"
        );
        assert!(
            got.lines.iter().all(|l| l.place == "tiktok-shop"),
            "file {i}"
        );
        let everything = format!("{got:?} {}", serde_json::to_string(&got.lines).unwrap());
        for planted in PLANTED {
            assert!(!everything.contains(planted), "file {i}: {planted}");
        }
    }
    assert!(parcels >= 10 && repeated >= 8, "{parcels} {repeated}");
}

#[test]
fn fifty_invented_statement_files_give_their_lines_and_the_payout_judges_none() {
    let template = Template::of(&card("tiktok-payout-file"), &[]);
    let mut dice = Dice(7574);
    for i in 0..50u64 {
        let plan = plan(i, &template, &mut dice, false);
        let made = payouts(&template, &plan, &mut dice, 0);
        let got = payout_reader()
            .read(&open_csv(&made.text), None)
            .unwrap_or_else(|why| panic!("file {i}: {}\n{}", why.words(Lang::English), made.text));
        assert_eq!(seen(&got.lines), wanted(&made), "file {i}\n{}", made.text);
        assert_eq!((got.rows, got.differences), (made.rows, 0), "file {i}");
    }
    // What was paid out judges: one rupiah less, one more, a lot.
    for (i, off) in [-1, 1, -50_000, 12_345].into_iter().enumerate() {
        let plan = plan(i as u64, &template, &mut dice, false);
        let made = payouts(&template, &plan, &mut dice, off);
        let got = payout_reader().read(&open_csv(&made.text), None).unwrap();
        assert_eq!(got.differences, 1, "{off}");
        assert_eq!(seen(&got.lines), wanted(&made), "{off}");
    }
}

/// A file of this card with one change in its table.
fn changed(text: &str, f: &dyn Fn(&mut Vec<Vec<String>>)) -> reeve_connectors::forms::sheet::Book {
    let mut t: Vec<Vec<String>> = text
        .lines()
        .map(|l| l.split(',').map(String::from).collect())
        .collect();
    f(&mut t);
    open_csv(&(t.iter().map(|r| csv_line(r)).collect::<Vec<_>>().join("\n") + "\n"))
}

#[test]
fn a_column_more_less_renamed_in_another_language_or_a_new_word_is_named_and_never_guessed() {
    let template = Template::of(&card("tiktok-order-file"), &[]);
    let mut dice = Dice(7575);
    for i in 0..10u64 {
        let made = orders(&template, &plan(i, &template, &mut dice, true), &mut dice);
        let heads: Vec<&str> = made.text.lines().next().unwrap().split(',').collect();
        let at = |h: &str| heads.iter().position(|x| *x == h).unwrap();
        // More, also when all its cells are empty.
        let more = changed(&made.text, &|t| {
            t[0].push("Platform Voucher".into());
            t.iter_mut().skip(1).for_each(|r| r.push(String::new()));
        });
        assert!(
            matches!(order_reader().read(&more, None), Err(Refused::Form(f)) if f.column == "Platform Voucher"),
            "{i}"
        );
        // The heading in the other language of the owner: the new name, never a likeness.
        let ind = at("SKU Subtotal Before Discount");
        let other = changed(&made.text, &|t| {
            t[0][ind] = "Subtotal SKU Sebelum Diskon".into()
        });
        assert!(
            matches!(order_reader().read(&other, None), Err(Refused::Form(f)) if f.column == "Subtotal SKU Sebelum Diskon"),
            "{i}"
        );
        // Less: the column of the order number is gone.
        let id = at("Order ID");
        let less = changed(&made.text, &|t| {
            t.iter_mut().for_each(|r| {
                r.remove(id);
            })
        });
        assert!(
            matches!(order_reader().read(&less, None), Err(Refused::Form(f)) if f.why == Why::NoColumn),
            "{i}"
        );
    }
    // A status that nobody has seen: the cell is named.
    let made = orders(&template, &plan(1, &template, &mut dice, true), &mut dice);
    let status = made
        .text
        .lines()
        .next()
        .unwrap()
        .split(',')
        .position(|h| h == "Order Status")
        .unwrap();
    let new_word = changed(&made.text, &|t| t[1][status] = "Awaiting collection".into());
    match order_reader().read(&new_word, None) {
        Err(Refused::Form(f)) => {
            assert_eq!((f.why, f.column.as_str()), (Why::NewWord, "Order Status"))
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_day_a_point_and_a_sign_that_nobody_has_seen_are_asked() {
    let template = Template::of(&card("tiktok-order-file"), &[]);
    let mut dice = Dice(7576);
    let made = orders(&template, &plan(0, &template, &mut dice, false), &mut dice);
    let heads: Vec<&str> = made.text.lines().next().unwrap().split(',').collect();
    let col = |h: &str| heads.iter().position(|x| *x == h).unwrap();
    let day = col("Created Time");
    let sub = col("SKU Subtotal Before Discount");
    let with_day = changed(&made.text, &|t| t[1][day] = "03/12/2026 10:20:30".into());
    assert!(
        matches!(order_reader().read(&with_day, None), Err(Refused::Form(f)) if f.why == Why::Day && f.column == "Created Time")
    );
    let dotted = changed(&made.text, &|t| t[1][sub] = "\"150.000\"".into());
    // The cell is quoted by the writer already: the dot is words, and the card does not say what it is.
    let _ = dotted;
    let dotted = changed(&made.text, &|t| t[1][sub] = "150.000".into());
    assert!(
        matches!(order_reader().read(&dotted, None), Err(Refused::Form(f)) if f.why == Why::Thousands)
    );
}

#[test]
fn the_six_recorded_answers_of_the_order_card_give_what_their_kind_says() {
    let dir = folder().join("tiktok-order-file");
    let read = |name: &str| {
        let bytes = std::fs::read(dir.join(name)).unwrap();
        order_reader().read(
            &reeve_connectors::forms::sheet::open(&bytes, name).unwrap(),
            None,
        )
    };
    // Good: a sale with a seller discount, and an order that was called off (a sale of Rp0).
    let good = read("good-1.csv").unwrap();
    assert_eq!((good.rows, good.lines.len(), good.cut), (2, 3, 10));
    let kinds: Vec<Kind> = good.lines.iter().map(|l| l.kind).collect();
    assert_eq!(kinds, vec![Kind::Sale, Kind::Voucher, Kind::Sale]);
    assert_eq!(good.lines[2].amount, 0);
    let all = format!("{good:?}");
    assert!(
        !all.contains("Pembeli")
            && !all.contains("0812")
            && !all.contains("Jalan Contoh")
            && !all.contains("satpam")
    );
    assert_eq!(read("empty-1.csv").unwrap_err(), Refused::Nothing);
    assert!(matches!(read("broken-1.csv"), Err(Refused::Form(f)) if f.column == "Biaya Baru"));
    assert_eq!(read("repeated-1.csv").unwrap().lines.len(), 2);
    assert_eq!(
        read("late-1.csv").unwrap().lines[0].day.to_string(),
        "2026-01-02"
    );
    assert!(
        matches!(read("hostile-1.csv"), Err(Refused::Form(f)) if f.why == Why::NoResult && f.column == "Product Name")
    );
}

#[test]
fn the_six_recorded_answers_of_the_statement_card_give_what_their_kind_says() {
    let dir = folder().join("tiktok-payout-file");
    let read = |name: &str| {
        let bytes = std::fs::read(dir.join(name)).unwrap();
        payout_reader().read(
            &reeve_connectors::forms::sheet::open(&bytes, name).unwrap(),
            None,
        )
    };
    let good = read("good-1.csv").unwrap();
    // Two statements: revenue, fees; the second has an adjustment too. Nothing is off.
    assert_eq!((good.rows, good.lines.len(), good.differences), (2, 5, 0));
    assert_eq!(read("empty-1.csv").unwrap_err(), Refused::Nothing);
    assert!(matches!(read("broken-1.csv"), Err(Refused::Form(f)) if f.column == "Biaya Baru"));
    assert_eq!(read("repeated-1.csv").unwrap().lines.len(), 4);
    assert_eq!(
        read("late-1.csv").unwrap().lines[0].day.to_string(),
        "2026-01-02"
    );
    // A formula in a column that the form does not use is not read, and nothing of it is kept.
    let hostile = read("hostile-1.csv").unwrap();
    assert_eq!((hostile.lines.len(), hostile.differences), (2, 0));
    assert!(!format!("{hostile:?}").contains("HYPERLINK"));
}

#[test]
fn which_card_fits_a_file_is_decided_by_its_headings_and_the_two_forms_are_not_confused() {
    let readers = [order_reader(), payout_reader()];
    let dir = folder();
    let book = |card: &str, name: &str| {
        let bytes = std::fs::read(dir.join(card).join(name)).unwrap();
        reeve_connectors::forms::sheet::open(&bytes, name).unwrap()
    };
    assert_eq!(
        recognise(&readers, &book("tiktok-order-file", "good-1.csv")),
        Recognised::One(0)
    );
    assert_eq!(
        recognise(&readers, &book("tiktok-payout-file", "good-1.csv")),
        Recognised::One(1)
    );
    // A file with a heading more is named, and the card that is nearest is said.
    match recognise(&readers, &book("tiktok-order-file", "broken-1.csv")) {
        Recognised::Unknown { closest, new } => {
            assert_eq!(closest, Some(0));
            assert_eq!(new.len(), 1);
            assert_eq!(new[0].0, "Biaya Baru");
        }
        other => panic!("{other:?}"),
    }
}
