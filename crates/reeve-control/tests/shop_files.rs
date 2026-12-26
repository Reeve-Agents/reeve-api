//! T-CN-757: the file of a place is read as its card says, buyers are cut before anything is kept, and
//! a heading that nobody knows is named. All rows, names and numbers are invented.

use crate::shop_gen::{
    card, card_text, csv_line, open_csv, orders, seen, wanted, Dice, Made, Plan, Template, PLANTED,
};
use reeve_connectors::cards::check::{judge, judge_with, parse_day};
use reeve_connectors::cards::Card;
use reeve_connectors::forms::sheet::{
    Book, Cell, CellKind, Kind as FileKind, Row, Sheet, SheetKind, Shown,
};
use reeve_control::book::lines::Why;
use reeve_control::book::shop_file::{check_form, recognise, Reader, Recognised, Refused};
use reeve_verify::Lang;
use serde_json::{json, Value};

const INVENTED: &str = "examples/invented-orders-file";

/// The same heading in two languages, as the invented card has them.
const PAIRS: [(&str, &str); 14] = [
    ("Order ID", "No. Pesanan"),
    ("Created", "Dibuat"),
    ("Product", "Produk"),
    ("Status", "Status Pesanan"),
    ("Subtotal", "Subtotal Produk"),
    ("Seller voucher", "Voucher Penjual"),
    ("Shipping fee", "Ongkos Kirim"),
    ("Refund", "Pengembalian Dana"),
    ("Payment method", "Metode Bayar"),
    ("Buyer name", "Nama Pembeli"),
    ("Phone", "Telepon"),
    ("Address", "Alamat"),
    ("Note", "Catatan"),
    ("Username", "Username Pembeli"),
];

const FULL: &str = "Order ID,Created,Product,Status,Subtotal,Seller voucher,Shipping fee,Refund,Payment method,Buyer name,Phone,Address,Note,Username";

fn template() -> Template {
    Template::of(&card(INVENTED), &PAIRS)
}

fn reader() -> Reader {
    Reader::from_card(&card(INVENTED), "orders").unwrap()
}

fn examples_folder() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../reeve-connectors/cards/examples")
}

#[test]
fn the_invented_card_is_good_and_its_form_is_one_that_the_reader_knows() {
    let today = parse_day("2026-12-26").unwrap();
    let text = card_text(INVENTED);
    let verdict = judge_with(&text, Some(&examples_folder()), today, &check_form);
    assert!(verdict.accepted(), "{:?}", verdict.refusals);
    assert!(verdict.reading);
    // Headings that no real file has shown: the card reads and shows, and changes nothing.
    assert!(!verdict.unseen.is_empty());
    assert!(!verdict.changing);
    assert!(verdict
        .notes
        .iter()
        .any(|n| n.contains("have not been seen in a real file")));
}

#[test]
fn fifty_invented_files_give_the_lines_of_their_model_and_no_buyer() {
    let template = template();
    let reader = &template.reader;
    let mut dice = Dice(757);
    let (mut other_language, mut repeated, mut parcels) = (0, 0, 0);
    for i in 0..50u64 {
        let plan = Plan::of(i, &template, &mut dice);
        let made: Made = orders(&template, &plan, &mut dice);
        other_language += usize::from(plan.other_language.iter().any(|x| *x));
        repeated += usize::from(plan.repeat_heading);
        parcels += usize::from(plan.parcels);
        let book = open_csv(&made.text);
        let got = reader
            .read(&book, None)
            .unwrap_or_else(|why| panic!("file {i}: {}\n{}", why.words(Lang::English), made.text));
        assert_eq!(seen(&got.lines), wanted(&made), "file {i}\n{}", made.text);
        assert_eq!(got.rows, made.rows, "file {i}");
        assert_eq!(got.cut, made.buyer_cells, "file {i}");
        assert_eq!(
            got.more_headings,
            usize::from(plan.repeat_heading),
            "file {i}"
        );
        // Nothing of a buyer is in anything that came out.
        let everything = format!("{got:?} {}", serde_json::to_string(&got.lines).unwrap());
        for planted in PLANTED {
            assert!(!everything.contains(planted), "file {i}: {planted}");
        }
    }
    // The 50 files do have the cases that the task names.
    assert!(
        other_language >= 10 && repeated >= 8 && parcels >= 10,
        "{other_language} {repeated} {parcels}"
    );
}

/// A table of a file, changed, as a book.
fn changed(text: &str, f: &dyn Fn(&mut Vec<Vec<String>>)) -> Book {
    let mut table: Vec<Vec<String>> = text
        .lines()
        .map(|l| l.split(',').map(String::from).collect())
        .collect();
    f(&mut table);
    let lines: Vec<String> = table.iter().map(|r| csv_line(r)).collect();
    open_csv(&(lines.join("\n") + "\n"))
}

#[test]
fn a_column_more_less_or_renamed_is_refused_by_its_name() {
    let template = template();
    let mut dice = Dice(7570);
    for i in 0..50u64 {
        let plan = Plan::of(i, &template, &mut dice);
        let made = orders(&template, &plan, &mut dice);
        let heads: Vec<&str> = made.text.lines().next().unwrap().split(',').collect();
        let place = |names: [&str; 2]| heads.iter().position(|h| names.contains(h)).unwrap();
        // One more, with all its cells empty: it is named all the same.
        let more = changed(&made.text, &|t| {
            t[0].push("Voucher Baru".into());
            t.iter_mut().skip(1).for_each(|r| r.push(String::new()));
        });
        match reader().read(&more, None) {
            Err(Refused::Form(f)) => assert_eq!(
                (f.why, f.column.as_str()),
                (Why::NewColumn, "Voucher Baru"),
                "file {i}"
            ),
            other => panic!("file {i}: {other:?}"),
        }
        // Renamed: the new name is the one that is named.
        let at = place(["Subtotal", "Subtotal Produk"]);
        let renamed = changed(&made.text, &|t| t[0][at] = "Harga Barang".into());
        match reader().read(&renamed, None) {
            Err(Refused::Form(f)) => assert_eq!(
                (f.why, f.column.as_str()),
                (Why::NewColumn, "Harga Barang"),
                "file {i}"
            ),
            other => panic!("file {i}: {other:?}"),
        }
        // Less: the column of the day is gone, with its cells. The role is named.
        let day = place(["Created", "Dibuat"]);
        let less = changed(&made.text, &|t| {
            t.iter_mut().for_each(|r| {
                r.remove(day);
            })
        });
        match reader().read(&less, None) {
            Err(Refused::Form(f)) => assert_eq!(f.why, Why::NoColumn, "file {i}"),
            other => panic!("file {i}: {other:?}"),
        }
        // The same heading twice.
        let twice = changed(&made.text, &|t| {
            let first = t[0][0].clone();
            t[0][1] = first;
        });
        assert!(
            matches!(
                reader().read(&twice, None),
                Err(Refused::Twice { .. } | Refused::Form(_))
            ),
            "file {i}"
        );
    }
}

#[test]
fn the_words_of_a_refusal_name_the_column_and_the_cell_in_both_languages_and_no_cell_content() {
    let text = format!("{FULL},Kolom Baru\nINV-1,03/12/2026,Kaos,Completed,150000,0,0,0,Transfer,Pembeli Contoh Satu,081200004477,Jalan Rahasia 99,titip ke satpam,pembeliunik77,x\n");
    let why = reader().read(&open_csv(&text), None).unwrap_err();
    // The cell is in the refusal, the words name the column.
    match &why {
        Refused::Form(f) => assert_eq!((f.column.as_str(), f.at.as_str()), ("Kolom Baru", "O1")),
        other => panic!("{other:?}"),
    }
    for lang in [Lang::English, Lang::Indonesian] {
        let words = why.words(lang);
        assert!(words.contains("Kolom Baru"), "{words}");
        assert!(words.contains("Nothing was read") || words.contains("Tidak ada yang dibaca"));
        for planted in PLANTED {
            assert!(!words.contains(planted));
        }
    }
}

/// The amounts as people write them: a point, a comma, "Rp", thousands.
#[test]
fn amounts_as_people_write_them_are_whole_rupiah_or_a_question() {
    let head =
        "Order ID,Created,Product,Status,Subtotal,Seller voucher,Shipping fee,Refund,Payment method\n";
    let one = |amount: &str| {
        let text = format!("{head}INV-1,2026-12-03,Kaos,Completed,{amount},0,0,0,Transfer\n");
        reader().read(&open_csv(&text), None).map(|g| g.lines)
    };
    for (written, rupiah) in [
        ("150000", 150_000),
        ("\"150.000\"", 150_000),
        ("150.000", 150_000),
        ("Rp 150.000", 150_000),
        ("Rp150.000", 150_000),
        ("\"Rp 1.150.000\"", 1_150_000),
        ("1.150.000", 1_150_000),
        ("999", 999),
        ("12.000", 12_000),
    ] {
        let lines =
            one(written).unwrap_or_else(|e| panic!("{written}: {}", e.words(Lang::English)));
        assert_eq!(lines.len(), 1, "{written}");
        assert_eq!(lines[0].amount, rupiah, "{written}");
    }
    // A comma is the point of a part in this card: parts of a rupiah are refused.
    for bad in ["\"150,000\"", "\"1,5\"", "150.5", "abc", "\"Rp 1.2.3\""] {
        assert!(one(bad).is_err(), "{bad}");
    }
}

#[test]
fn a_card_that_does_not_say_what_a_point_is_asks_instead_of_reading_150_for_150_000() {
    let mut value: Value = serde_json::from_str(&card_text(INVENTED)).unwrap();
    value["read"][0]["file"]["form"]
        .as_object_mut()
        .unwrap()
        .remove("thousands");
    let card: Card = serde_json::from_value(value).unwrap();
    let reader = Reader::from_card(&card, "orders").unwrap();
    let head =
        "Order ID,Created,Product,Status,Subtotal,Seller voucher,Shipping fee,Refund,Payment method\n";
    let text = format!("{head}INV-1,2026-12-03,Kaos,Completed,\"150.000\",0,0,0,Transfer\n");
    match reader.read(&open_csv(&text), None) {
        Err(Refused::Form(f)) => assert_eq!(f.why, Why::Thousands),
        other => panic!("{other:?}"),
    }
}

type Cells = Vec<(&'static str, CellKind, bool)>;

/// A book made by hand, to have the kinds of cells that a csv file cannot have.
fn book(rows: Vec<Cells>) -> Book {
    let rows: Vec<Row> = rows
        .into_iter()
        .enumerate()
        .map(|(n, cells)| Row {
            number: n as u32 + 1,
            cells: cells
                .into_iter()
                .enumerate()
                .map(|(c, (text, kind, unsure))| Cell {
                    column: c as u32 + 1,
                    text: text.into(),
                    kind,
                    unsure,
                })
                .collect(),
            hidden: false,
        })
        .collect();
    Book {
        kind: FileKind::Xlsx,
        rows: rows.len(),
        sheets: vec![Sheet {
            name: "Orders".into(),
            kind: SheetKind::Cells,
            shown: Shown::Visible,
            rows,
            merged: Vec::new(),
            hidden_columns: Vec::new(),
        }],
        bytes: 0,
        calendar_1904: false,
    }
}

const HEADS: [&str; 5] = ["Order ID", "Created", "Status", "Subtotal", "Buyer name"];

fn head_row() -> Cells {
    HEADS.iter().map(|h| (*h, CellKind::Text, false)).collect()
}

type One = (&'static str, CellKind, bool);

fn data(order: One, day: One, sub: One) -> Cells {
    vec![
        order,
        day,
        ("Completed", CellKind::Text, false),
        sub,
        ("Pembeli Contoh Satu", CellKind::Text, false),
    ]
}

fn small_reader() -> Reader {
    let mut value: Value = serde_json::from_str(&card_text(INVENTED)).unwrap();
    // A card with the headings of these tests only.
    let file = &mut value["read"][0]["file"];
    file["form"]["columns"] = json!({
        "Order ID": "order", "Created": "day", "Status": {"status": {"Completed": "counts", "Canceled": "called_off"}},
        "Subtotal": {"money": {"kind": "sale", "sign": "plus"}}
    });
    file["unseen"] = json!([]);
    file["aliases"] = json!({});
    value["read"][0]["keep"] = json!([
        {"name": "Order ID", "kind": "id"}, {"name": "Created", "kind": "day"},
        {"name": "Status", "kind": "text"}, {"name": "Subtotal", "kind": "money"}
    ]);
    value["read"][0]["drop"] = json!(["Buyer name"]);
    let card: Card = serde_json::from_value(value).unwrap();
    Reader::from_card(&card, "orders").unwrap()
}

#[test]
fn a_cell_that_is_unsure_a_formula_without_a_result_or_a_long_number_is_never_money_or_an_order() {
    let reader = small_reader();
    let day: One = ("2026-12-03", CellKind::Day("2026-12-03".into()), false);
    let good: One = ("INV-1", CellKind::Text, false);
    let amount: One = ("150000", CellKind::Number, false);
    let ok = |order: One, sub: One| book(vec![head_row(), data(order, day.clone(), sub)]);
    assert_eq!(
        reader
            .read(&ok(good.clone(), amount.clone()), None)
            .unwrap()
            .lines
            .len(),
        1
    );
    // Unsure: the style of the cell could not be read. An amount, a day and an order number ask.
    for (order, d, sub, column) in [
        (
            good.clone(),
            day.clone(),
            ("150000", CellKind::Number, true),
            "Subtotal",
        ),
        (
            ("1234", CellKind::Number, true),
            day.clone(),
            amount.clone(),
            "Order ID",
        ),
        (
            good.clone(),
            ("46000", CellKind::Number, true),
            amount.clone(),
            "Created",
        ),
    ] {
        let why = reader
            .read(&book(vec![head_row(), data(order, d, sub)]), None)
            .unwrap_err();
        match &why {
            Refused::Form(f) => assert_eq!((f.why, f.column.as_str()), (Why::Unsure, column)),
            other => panic!("{column}: {other:?}"),
        }
        assert!(why.words(Lang::Indonesian).contains(column));
    }
    // A formula without a result, a sheet error and a long number, in an amount or an order number.
    for (order, sub, why) in [
        (
            good.clone(),
            ("=B2*C2", CellKind::Formula, false),
            Why::NoResult,
        ),
        (
            good.clone(),
            ("#REF!", CellKind::SheetError, false),
            Why::NoResult,
        ),
        (
            good.clone(),
            ("5760123456789012345", CellKind::LongNumber, false),
            Why::LongNumber,
        ),
        (
            ("5760123456789012345", CellKind::LongNumber, false),
            amount.clone(),
            Why::LongNumber,
        ),
        (
            ("=A1", CellKind::Formula, false),
            amount.clone(),
            Why::NoResult,
        ),
    ] {
        match reader.read(&book(vec![head_row(), data(order, day.clone(), sub)]), None) {
            Err(Refused::Form(f)) => assert_eq!(f.why, why),
            other => panic!("{other:?}"),
        }
    }
    // An unsure cell that the form does not use as a number is no question: a note, a product.
    let mut row = data(good, day, amount);
    row[4] = ("Pembeli Contoh Satu", CellKind::Text, true);
    assert!(reader.read(&book(vec![head_row(), row]), None).is_ok());
}

#[test]
fn the_heading_row_is_found_under_a_title_a_second_heading_row_is_taken_and_a_cell_under_no_heading_is_named(
) {
    let reader = small_reader();
    let day: One = ("2026-12-03", CellKind::Day("2026-12-03".into()), false);
    let row = |order: &'static str| {
        data(
            (order, CellKind::Text, false),
            day.clone(),
            ("150000", CellKind::Number, false),
        )
    };
    // A title row above the headings.
    let title: Cells = vec![("Laporan pesanan Desember", CellKind::Text, false)];
    let got = reader
        .read(
            &book(vec![title, head_row(), row("INV-1"), row("INV-2")]),
            None,
        )
        .unwrap();
    assert_eq!((got.rows, got.lines.len(), got.more_headings), (2, 2, 0));
    // A heading again in the middle, and another table with other columns after it.
    let again = reader
        .read(
            &book(vec![head_row(), row("INV-1"), head_row(), row("INV-2")]),
            None,
        )
        .unwrap();
    assert_eq!((again.rows, again.more_headings), (2, 1));
    let second: Cells = vec![
        ("Subtotal", CellKind::Text, false),
        ("Order ID", CellKind::Text, false),
        ("Created", CellKind::Text, false),
        ("Status", CellKind::Text, false),
    ];
    let other: Cells = vec![
        ("150000", CellKind::Number, false),
        ("INV-9", CellKind::Text, false),
        day.clone(),
        ("Completed", CellKind::Text, false),
    ];
    let two = reader
        .read(&book(vec![head_row(), row("INV-1"), second, other]), None)
        .unwrap();
    assert_eq!((two.rows, two.lines.len(), two.more_headings), (2, 2, 1));
    assert!(two
        .lines
        .iter()
        .any(|l| l.order.as_deref() == Some("INV-9")));
    // A cell on the right of the last heading, with words in it.
    let mut wide = row("INV-1");
    wide.push(("somebody wrote here", CellKind::Text, false));
    match reader.read(&book(vec![head_row(), wide]), None) {
        Err(Refused::Unnamed { at }) => assert_eq!(at, "Orders!F2"),
        other => panic!("{other:?}"),
    }
    // A sheet of notes beside the sheet of orders is named, unless the card says to skip it.
    let mut with_notes = book(vec![head_row(), row("INV-1")]);
    let mut notes = with_notes.sheets[0].clone();
    notes.name = "Catatan".into();
    notes.rows = vec![Row {
        number: 1,
        cells: vec![Cell::text(1, "Dibuat oleh sistem")],
        hidden: false,
    }];
    with_notes.sheets.push(notes);
    assert_eq!(
        reader.read(&with_notes, None).unwrap_err(),
        Refused::NoHeading {
            sheet: "Catatan".into()
        }
    );
    // No row with data at all.
    assert_eq!(
        reader.read(&book(vec![head_row()]), None).unwrap_err(),
        Refused::Nothing
    );
    // A file that is no table of this card.
    let strange = book(vec![vec![
        ("hello", CellKind::Text, false),
        ("world", CellKind::Text, false),
    ]]);
    assert!(matches!(
        reader.read(&strange, None),
        Err(Refused::NoHeading { .. })
    ));
}

#[test]
fn the_card_that_fits_a_file_is_found_by_its_headings_alone() {
    let readers = [reader(), small_reader()];
    let rest = "INV-1,03/12/2026,Kaos,Completed,150000,0,0,0,Transfer,Pembeli Contoh Satu,081200004477,Jalan Rahasia 99,x,u\n";
    assert_eq!(
        recognise(&readers, &open_csv(&format!("{FULL}\n{rest}"))),
        Recognised::One(0)
    );
    // The small card knows four columns and the buyer's: it fits a file with exactly those.
    let small = "Order ID,Created,Status,Subtotal,Buyer name\nINV-1,03/12/2026,Completed,150000,Pembeli Contoh Satu\n";
    let book = open_csv(small);
    assert_eq!(recognise(&readers, &book), Recognised::One(1));
    // Two cards that know the same headings: the owner says which.
    let twin = [readers[1].clone(), readers[1].clone()];
    assert_eq!(recognise(&twin, &book), Recognised::Several(vec![0, 1]));
    // A column more: no card fits, and it is named, by its cell.
    let more = open_csv(&format!("{FULL},Kolom Baru\n{rest}"));
    match recognise(&readers, &more) {
        Recognised::Unknown { closest, new } => {
            assert_eq!(closest, Some(0));
            assert_eq!(new, vec![("Kolom Baru".to_string(), "O1".to_string())]);
        }
        other => panic!("{other:?}"),
    }
    // Nothing known: no card, and nothing is named, because nothing says which row is the heading.
    let none = open_csv("hello,world\n1,2\n");
    assert_eq!(
        recognise(&readers, &none),
        Recognised::Unknown {
            closest: None,
            new: Vec::new()
        }
    );
}

#[test]
fn the_check_of_a_card_judges_the_form_with_the_reader_and_never_lets_a_buyer_into_it() {
    let today = parse_day("2026-12-26").unwrap();
    let judged = |v: &Value| judge(&v.to_string(), None, today);
    let more = |v: &Value| {
        let card: Card = serde_json::from_value(v.clone()).unwrap();
        check_form(&card)
            .into_iter()
            .map(|r| r.why)
            .collect::<Vec<_>>()
            .join(" | ")
    };
    let has = |v: &Value, words: &str| judged(v).refusals.iter().any(|r| r.why.contains(words));
    let base: Value = serde_json::from_str(&card_text(INVENTED)).unwrap();
    assert_eq!(more(&base), "");
    assert!(judged(&base).accepted());
    // A column of a person in the form, also as "known and not needed".
    let mut v = base.clone();
    v["read"][0]["file"]["form"]["columns"]["Customer email"] = json!("nothing");
    assert!(more(&v).contains("can hold a person"), "{}", more(&v));
    // The rules about keep and form, generic, on the JSON.
    let mut v = base.clone();
    v["read"][0]["keep"].as_array_mut().unwrap().pop();
    assert!(has(&v, "is used by the form and is not in `keep`"));
    let mut v = base.clone();
    v["read"][0]["drop"]
        .as_array_mut()
        .unwrap()
        .push(json!("Order ID"));
    assert!(has(&v, "is dropped and also a column of the form"));
    // A form the reader does not know.
    let mut v = base.clone();
    v["read"][0]["file"]["form"]["columns"]["Created"] = json!("tomorrow");
    assert!(
        more(&v).contains("not one that the reader knows"),
        "{}",
        more(&v)
    );
    // A status with no words, a place column that is none.
    let mut v = base.clone();
    v["read"][0]["file"]["form"]["columns"]["Status"] = json!({"status": {}});
    assert!(more(&v).contains("status with no words"));
    let mut v = base.clone();
    v["read"][0]["file"]["form"]["place"] =
        json!({"column": {"name": "Created", "words": {"x": "y"}}});
    assert!(more(&v).contains("the form:"), "{}", more(&v));
    // The source of the headings is said, and it is a page that anybody can open.
    let mut v = base.clone();
    v["read"][0]["file"]["sources"] = json!([]);
    assert!(has(&v, "nowhere where its form was taken from"));
    let mut v = base.clone();
    v["read"][0]["file"]["sources"][0]["link"] = json!("http://example.invalid/x");
    assert!(has(&v, "https://"));
    // Unseen headings must be columns of the form.
    let mut v = base.clone();
    v["read"][0]["file"]["unseen"] = json!(["No Such Heading"]);
    assert!(has(&v, "is said to be unseen"));
    // `file` is for a place that gives files.
    let mut v = base.clone();
    v["way"] = json!({"kind": "hand", "addresses": [], "demands": []});
    assert!(has(&v, "for a place that gives files"));
    // The id, version and `count.by` are the card's.
    let mut v = base;
    v["read"][0]["file"]["form"]["once"] = json!("rows");
    assert!(has(&v, "`form` has no `once`"));
}

#[test]
fn the_six_recorded_answers_of_the_card_give_what_their_kind_says() {
    let folder = examples_folder().join("invented-orders-file");
    let read = |name: &str| {
        let bytes = std::fs::read(folder.join(name)).unwrap();
        let book = reeve_connectors::forms::sheet::open(&bytes, name).unwrap();
        reader().read(&book, None)
    };
    // Good: two orders, one of them called off. No buyer anywhere.
    let good = read("good-1.csv").unwrap();
    assert_eq!((good.rows, good.lines.len(), good.cut), (2, 3, 10));
    let all = format!("{good:?}");
    assert!(!all.contains("Pembeli") && !all.contains("0812") && !all.contains("Jalan Contoh"));
    // Empty: the headings, no row.
    assert_eq!(read("empty-1.csv").unwrap_err(), Refused::Nothing);
    // Broken: a heading that nobody knows is named.
    match read("broken-1.csv") {
        Err(Refused::Form(f)) => {
            assert_eq!((f.why, f.column.as_str()), (Why::NewColumn, "Biaya Baru"))
        }
        other => panic!("{other:?}"),
    }
    // Repeated: the same order twice in one file gives its lines twice; counting it once is the
    // work of the book (`count.rs`), by the order number.
    let again = read("repeated-1.csv").unwrap();
    assert_eq!(again.lines.len(), 4);
    // Late: an old day is read as it is.
    assert_eq!(
        read("late-1.csv").unwrap().lines[0].day.to_string(),
        "2026-01-01"
    );
    // Hostile: a cell that looks like a formula has no result in a csv file, so the file is refused
    // and nothing is kept; with plain words in its place, the buyer columns are cut whatever they
    // hold.
    match read("hostile-1.csv") {
        Err(Refused::Form(f)) => assert_eq!((f.why, f.column.as_str()), (Why::NoResult, "Product")),
        other => panic!("{other:?}"),
    }
    let text = std::fs::read_to_string(folder.join("hostile-1.csv")).unwrap();
    let plain = text.replace("\"=HYPERLINK(\"\"https://example.invalid\"\")\"", "Kaos");
    let hostile = reader().read(&open_csv(&plain), None).unwrap();
    assert_eq!(hostile.cut, 5);
    let all = format!("{hostile:?}");
    assert!(!all.contains("0812") && !all.contains("satpam") && !all.contains("Pembeli"));
}

#[test]
fn a_heading_in_the_other_language_is_an_alias_and_two_of_one_column_are_twice() {
    let base: Value = serde_json::from_str(&card_text(INVENTED)).unwrap();
    let today = parse_day("2026-12-26").unwrap();
    let has = |v: &Value, words: &str| {
        judge_with(&v.to_string(), None, today, &check_form)
            .refusals
            .iter()
            .any(|r| r.why.contains(words))
    };
    // An alias points to a heading of the form or of `drop`, and is none itself.
    let mut v = base.clone();
    v["read"][0]["file"]["aliases"]["Harga Baru"] = json!("No Such Heading");
    assert!(has(&v, "points to `No Such Heading`"));
    let mut v = base.clone();
    v["read"][0]["file"]["aliases"]["Order ID"] = json!("Created");
    assert!(has(&v, "is a heading of the form already"));
    // The file in the other language is read, and the lines are the same as in the first one.
    let head_en = "Order ID,Created,Product,Status,Subtotal,Seller voucher,Shipping fee,Refund,Payment method";
    let head_id = "No. Pesanan,Dibuat,Produk,Status Pesanan,Subtotal Produk,Voucher Penjual,Ongkos Kirim,Pengembalian Dana,Metode Bayar";
    let body = |status: &str| format!("INV-1,2026-12-03,Kaos,{status},150000,0,0,0,Transfer\n");
    let en = reader()
        .read(
            &open_csv(&format!("{head_en}\n{}", body("Completed"))),
            None,
        )
        .unwrap();
    let id = reader()
        .read(&open_csv(&format!("{head_id}\n{}", body("Selesai"))), None)
        .unwrap();
    assert_eq!(seen(&en.lines), seen(&id.lines));
    // Two headings of one column in one file: the same column twice.
    let twice = format!(
        "{head_en},Metode Bayar\n{}x\n",
        body("Completed").trim_end()
    );
    assert!(matches!(
        reader().read(&open_csv(&twice), None),
        Err(Refused::Twice { .. })
    ));
}

#[test]
fn the_unit_of_the_card_and_the_columns_in_thousands_are_one_statement() {
    let today = parse_day("2026-12-26").unwrap();
    let base: Value = serde_json::from_str(&card_text(INVENTED)).unwrap();
    let said = |v: &Value| {
        judge_with(&v.to_string(), None, today, &check_form)
            .refusals
            .iter()
            .any(|r| {
                r.why
                    .contains("`in_thousands` of the form say different things")
            })
    };
    assert!(!said(&base));
    // The card says thousands and the form says nothing, or the form says it and the card does not.
    let mut v = base.clone();
    v["money"]["unit"] = json!("thousand_rupiah");
    assert!(said(&v));
    let mut v = base.clone();
    v["read"][0]["file"]["form"]["in_thousands"] = json!(["Subtotal"]);
    assert!(said(&v));
    // Both say it, for every money column: good.
    let mut v = base;
    v["money"]["unit"] = json!("thousand_rupiah");
    v["read"][0]["file"]["form"]["in_thousands"] =
        json!(["Subtotal", "Seller voucher", "Shipping fee", "Refund"]);
    assert!(!said(&v));
}

#[test]
fn an_unsure_column_is_a_question_until_the_owner_has_said_what_it_is() {
    let day: One = ("2026-12-03", CellKind::Day("2026-12-03".into()), false);
    let order: One = ("INV-1", CellKind::Text, false);
    let amount: One = ("150000", CellKind::Number, true);
    let file = book(vec![head_row(), data(order, day, amount)]);
    let reader = small_reader();
    match reader.read(&file, None) {
        Err(Refused::Form(f)) => assert_eq!((f.why, f.column.as_str()), (Why::Unsure, "Subtotal")),
        other => panic!("{other:?}"),
    }
    // The owner said that the column is money: the same file is read, and the other columns are
    // still not taken on trust.
    let sure = reader.with_sure_columns(["Subtotal".to_string()]);
    assert_eq!(sure.read(&file, None).unwrap().lines.len(), 1);
}
