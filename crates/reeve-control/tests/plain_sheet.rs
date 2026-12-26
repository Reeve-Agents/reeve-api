//! T-CN-758, the plain sheet: a file that fits no card is read by the owner's choice of columns and
//! by nothing else. All rows, names and numbers are invented.

use crate::shop_gen::{card, open_csv, PLANTED};
use reeve_control::book::line::Kind;
use reeve_control::book::lines::{DaysAs, Why};
use reeve_control::book::plain_sheet::{
    columns, near, questions, read, recall, roles, status_words, Choice, Columns, Mistake, Money,
    NoColumns, Question, Recall, Remembered, Status, Stop,
};
use reeve_control::book::shop_file::{Reader, Refused};
use reeve_verify::Lang;
use std::collections::BTreeSet;

const HEAD: &str = "Tanggal,Barang,Masuk,Keluar,Pembeli,Telepon,Alamat,Catatan,Nomor";

fn sheet(rows: &[&str]) -> String {
    format!("{HEAD}\n{}\n", rows.join("\n"))
}

fn choice() -> Choice {
    Choice {
        day: "Tanggal".into(),
        money: Money::In("Masuk".into()),
        order: Some("Nomor".into()),
        thing: Some("Barang".into()),
        pieces: None,
        fee: None,
        status: None,
        place: "toko".into(),
        days: None,
        thousands: None,
        bank: None,
    }
}

fn open(text: &str) -> (reeve_connectors::forms::sheet::Book, Columns) {
    let book = open_csv(text);
    let columns = columns(&book).unwrap();
    (book, columns)
}

const ROW: &str = "2026-12-03,Kaos hitam,150000,0,Pembeli Contoh Satu,081200004477,Jalan Rahasia 99,titip ke satpam,INV-1";

#[test]
fn the_headings_are_names_only_and_found_under_a_title() {
    let (_, c) = open(&format!("Laporan Desember\n\n{HEAD}\n{ROW}\n"));
    assert_eq!(c.names.len(), 9);
    assert_eq!(c.names[0], "Tanggal");
    // The title is not the headings, the row of the headings is where the names are.
    assert_eq!((c.sheet.as_str(), c.row), ("", 3));
    // Nothing of a cell below the headings is in what comes back.
    assert!(!format!("{c:?}").contains("Pembeli Contoh"));
    // A name twice: the owner cannot choose between them. A file of numbers has no headings.
    let twice = open_csv("Tanggal,Masuk,Masuk\n2026-12-03,1,2\n");
    assert_eq!(columns(&twice), Err(NoColumns::Twice("Masuk".into())));
    let numbers = open_csv("1,2,3\n4,5,6\n");
    assert_eq!(columns(&numbers), Err(NoColumns::NoHeading));
}

#[test]
fn a_choice_that_does_not_fit_the_file_is_refused_by_name() {
    let (book, c) = open(&sheet(&[ROW]));
    let mut bad = choice();
    bad.day = "Waktu".into();
    assert_eq!(read(&book, &c, &bad).unwrap_err(), Stop::Choice(Mistake::NoSuchColumn("Waktu".into())));
    // One column for two things.
    let mut bad = choice();
    bad.thing = Some("Masuk".into());
    assert_eq!(read(&book, &c, &bad).unwrap_err(), Stop::Choice(Mistake::Twice("Masuk".into())));
    for place in ["", "Toko Saya", "a_b", &"x".repeat(31)] {
        let mut bad = choice();
        bad.place = place.into();
        assert_eq!(questions(&book, &c, &bad), Err(Stop::Choice(Mistake::Place)), "{place}");
    }
    let mut bad = choice();
    bad.status = Some(Status { column: "Catatan".into(), counts: BTreeSet::new(), called_off: BTreeSet::new() });
    assert!(matches!(questions(&book, &c, &bad), Err(Stop::Choice(Mistake::Words(_)))));
}

#[test]
fn only_the_chosen_columns_are_read_and_every_other_one_is_cut_before_any_cell_exists() {
    let rows = [
        "2026-12-03,Kaos hitam,150000,0,Pembeli Contoh Satu,081200004477,Jalan Rahasia 99,titip ke satpam,INV-1",
        "2026-12-04,Topi rajut,95000,0,bu Wati Contoh,0812-0000-4488,Gang Mawar 12,pembeliunik77,INV-2",
    ];
    let (book, c) = open(&sheet(&rows));
    let got = read(&book, &c, &choice()).unwrap();
    assert_eq!((got.rows, got.lines.len()), (2, 2));
    assert!(got.lines.iter().all(|l| l.kind == Kind::Sale && l.place == "toko"));
    assert_eq!(got.lines[0].thing.as_deref(), Some("Kaos hitam"));
    assert_eq!(got.lines[0].order.as_deref(), Some("INV-1"));
    // The other columns: Keluar, Pembeli, Telepon, Alamat, Catatan, two rows each.
    assert_eq!(got.cut, 10);
    let everything = format!("{got:?} {}", serde_json::to_string(&got.lines).unwrap());
    for planted in PLANTED {
        assert!(!everything.contains(planted), "{planted}");
    }
    // The roles, as a screen shows them.
    let r = roles(&choice());
    assert_eq!((r["Tanggal"], r["Masuk"], r["Nomor"], r["Barang"]), ("day", "money_in", "order", "thing"));
}

#[test]
fn money_in_money_out_both_or_in_one_column_with_a_minus() {
    let kinds = |choice: &Choice, text: &str| {
        let (book, c) = open(text);
        read(&book, &c, choice).map(|g| g.lines.iter().map(|l| (l.kind, l.amount)).collect::<Vec<_>>())
    };
    let mut out = choice();
    out.money = Money::Out("Keluar".into());
    let file = sheet(&["2026-12-03,Tepung,0,40000,x,x,x,x,P-1"]);
    assert_eq!(kinds(&out, &file).unwrap(), vec![(Kind::Cost, 40_000)]);
    let mut both = choice();
    both.money = Money::Both { came_in: "Masuk".into(), went_out: "Keluar".into() };
    let file = sheet(&["2026-12-03,Kaos,150000,0,x,x,x,x,P-1", "2026-12-04,Tepung,0,40000,x,x,x,x,P-2"]);
    assert_eq!(kinds(&both, &file).unwrap(), vec![(Kind::Sale, 150_000), (Kind::Cost, 40_000)]);
    // One column: a minus, brackets or "Rp -" is out; the lines say how much, never below zero.
    let mut signed = choice();
    signed.money = Money::Signed("Masuk".into());
    let file = sheet(&[
        "2026-12-03,a,150000,0,x,x,x,x,P-1",
        "2026-12-04,b,-40000,0,x,x,x,x,P-2",
        "2026-12-05,c,\"(25000)\",0,x,x,x,x,P-3",
        "2026-12-06,d,Rp -12000,0,x,x,x,x,P-4",
    ]);
    assert_eq!(
        kinds(&signed, &file).unwrap(),
        vec![(Kind::Sale, 150_000), (Kind::Cost, 40_000), (Kind::Cost, 25_000), (Kind::Cost, 12_000)]
    );
    // A fee that the place kept.
    let mut fee = choice();
    fee.fee = Some("Keluar".into());
    let file = sheet(&["2026-12-03,Kaos,150000,4500,x,x,x,x,P-1"]);
    assert_eq!(kinds(&fee, &file).unwrap(), vec![(Kind::Sale, 150_000), (Kind::PlatformFee, 4_500)]);
}

#[test]
fn a_chosen_column_that_holds_phones_emails_or_addresses_is_refused_with_its_heading() {
    for (thing, why) in [
        ("081200004477", "a phone"),
        ("+62 812 0000 4488", "a phone"),
        ("pembeli@example.test", "an email"),
        ("Jl. Merdeka No. 12", "an address"),
        ("Gang Mawar 12 RT 03", "an address"),
        ("Jalan Raya, Kelurahan Contoh", "an address with two words"),
    ] {
        let file = sheet(&[&format!("2026-12-03,\"{thing}\",150000,0,x,x,x,x,INV-1")]);
        let (book, c) = open(&file);
        match read(&book, &c, &choice()) {
            Err(Stop::Refused(Refused::Person { column, at })) => {
                assert_eq!(column, "Barang", "{why}");
                assert_eq!(at, "B2", "{why}");
            }
            other => panic!("{why}: {other:?}"),
        }
    }
    // The words of the refusal name the heading and never the cell.
    let file = sheet(&["2026-12-03,081200004477,150000,0,x,x,x,x,INV-1"]);
    let (book, c) = open(&file);
    let why = match read(&book, &c, &choice()).unwrap_err() {
        Stop::Refused(why) => why,
        other => panic!("{other:?}"),
    };
    for lang in [Lang::English, Lang::Indonesian] {
        let words = why.words(lang);
        assert!(words.contains("\"Barang\"") && !words.contains("081200004477"), "{words}");
    }
    // A product that only looks like one of them is read: a word of the street alone is no address.
    let file = sheet(&["2026-12-03,Kaos Gang Motor,150000,0,x,x,x,x,INV-1", "2026-12-04,Kopi Jalan Pagi,95000,0,x,x,x,x,INV-2"]);
    let (book, c) = open(&file);
    assert_eq!(read(&book, &c, &choice()).unwrap().lines.len(), 2);
    // The same for the order number: a phone number there is not an order.
    let file = sheet(&["2026-12-03,Kaos,150000,0,x,x,x,x,081200004477"]);
    let (book, c) = open(&file);
    assert!(matches!(read(&book, &c, &choice()), Err(Stop::Refused(Refused::Person { column, .. })) if column == "Nomor"));
}

#[test]
fn the_order_of_day_and_month_is_asked_once_with_two_examples_and_never_guessed() {
    let file = sheet(&["03/04/2026,Kaos,150000,0,x,x,x,x,INV-1", "05/06/2026,Topi,95000,0,x,x,x,x,INV-2", "07/08/2026,Mug,45000,0,x,x,x,x,INV-3"]);
    let (book, c) = open(&file);
    let asked = questions(&book, &c, &choice()).unwrap();
    assert_eq!(asked.len(), 1);
    let Question::DayOrder { column, examples } = &asked[0] else {
        panic!("{asked:?}");
    };
    assert_eq!((column.as_str(), examples.clone()), ("Tanggal", vec!["03/04/2026".to_string(), "05/06/2026".to_string()]));
    assert!(asked[0].words(Lang::English).contains("03/04/2026: 3 April or 4 March?"), "{}", asked[0].words(Lang::English));
    assert!(asked[0].words(Lang::Indonesian).contains("03/04/2026: 3 April atau 4 Maret?"));
    // Not read until it is answered.
    assert_eq!(read(&book, &c, &choice()).unwrap_err(), Stop::Ask(asked));
    // The answer is the owner's, and it is what is read.
    let mut first = choice();
    first.days = Some(DaysAs::DayFirst);
    let got = read(&book, &c, &first).unwrap();
    assert_eq!(got.lines[0].day.to_string(), "2026-04-03");
    let mut month = choice();
    month.days = Some(DaysAs::MonthFirst);
    assert_eq!(read(&book, &c, &month).unwrap().lines[0].day.to_string(), "2026-03-04");
    // One example only: one is shown.
    let (book, c) = open(&sheet(&["03/04/2026,Kaos,150000,0,x,x,x,x,INV-1"]));
    let Question::DayOrder { examples, .. } = &questions(&book, &c, &choice()).unwrap()[0] else {
        panic!();
    };
    assert_eq!(examples.len(), 1);
}

#[test]
fn what_the_file_proves_is_not_asked_and_a_contradiction_is_refused() {
    // 13/04: only the day can be first. No question, and the answer is the file's.
    let file = sheet(&["03/04/2026,Kaos,150000,0,x,x,x,x,INV-1", "13/04/2026,Topi,95000,0,x,x,x,x,INV-2"]);
    let (book, c) = open(&file);
    assert_eq!(questions(&book, &c, &choice()).unwrap(), Vec::new());
    let got = read(&book, &c, &choice()).unwrap();
    assert_eq!(got.lines[0].day.to_string(), "2026-04-03");
    // 04/13: the month is first.
    let file = sheet(&["03/04/2026,Kaos,150000,0,x,x,x,x,INV-1", "04/13/2026,Topi,95000,0,x,x,x,x,INV-2"]);
    let (book, c) = open(&file);
    assert_eq!(read(&book, &c, &choice()).unwrap().lines[0].day.to_string(), "2026-03-04");
    // Both in one file: not a day of any one form.
    let file = sheet(&["13/04/2026,Kaos,150000,0,x,x,x,x,INV-1", "04/13/2026,Topi,95000,0,x,x,x,x,INV-2"]);
    let (book, c) = open(&file);
    assert_eq!(read(&book, &c, &choice()).unwrap_err(), Stop::Mixed("Tanggal".into()));
    // An answer against what the file proves.
    let file = sheet(&["13/04/2026,Kaos,150000,0,x,x,x,x,INV-1"]);
    let (book, c) = open(&file);
    let mut against = choice();
    against.days = Some(DaysAs::MonthFirst);
    assert_eq!(read(&book, &c, &against).unwrap_err(), Stop::Mixed("Tanggal".into()));
    // A day as `2026-12-03` is no question, and 05/05 is the same either way.
    let file = sheet(&["2026-12-03,Kaos,150000,0,x,x,x,x,INV-1", "05/05/2026,Topi,95000,0,x,x,x,x,INV-2"]);
    let (book, c) = open(&file);
    assert_eq!(questions(&book, &c, &choice()).unwrap(), Vec::new());
}

#[test]
fn the_point_in_an_amount_is_asked_once_with_two_examples_and_never_guessed() {
    let file = sheet(&["2026-12-03,Kaos,\"1.500\",0,x,x,x,x,INV-1", "2026-12-04,Topi,\"2.500\",0,x,x,x,x,INV-2"]);
    let (book, c) = open(&file);
    let asked = questions(&book, &c, &choice()).unwrap();
    let Question::Thousands { column, examples } = &asked[0] else {
        panic!("{asked:?}");
    };
    assert_eq!((column.as_str(), examples.clone()), ("Masuk", vec!["1.500".to_string(), "2.500".to_string()]));
    assert!(asked[0].words(Lang::English).contains("1.500: one thousand five hundred, or one and a half?"));
    assert!(asked[0].words(Lang::Indonesian).contains("1.500: seribu lima ratus, atau satu setengah?"));
    assert_eq!(read(&book, &c, &choice()).unwrap_err(), Stop::Ask(asked));
    // Answered: a point is thousands, so it is Rp1.500. A comma for thousands makes "1.500" no amount
    // at all, and the form refuses it.
    let mut dot = choice();
    dot.thousands = Some('.');
    assert_eq!(read(&book, &c, &dot).unwrap().lines[0].amount, 1_500);
    let mut comma = choice();
    comma.thousands = Some(',');
    assert!(matches!(read(&book, &c, &comma), Err(Stop::Refused(Refused::Form(f))) if f.why == Why::Amount));
    // The file proves it: two points, or a point and a comma, or three digits that are not.
    for (cell, rupiah) in [("1.250.000", 1_250_000), ("1,250,000", 1_250_000), ("1.250,00", 1_250), ("1,250.00", 1_250)] {
        let file = sheet(&[&format!("2026-12-03,Kaos,\"{cell}\",0,x,x,x,x,INV-1")]);
        let (book, c) = open(&file);
        assert_eq!(questions(&book, &c, &choice()).unwrap(), Vec::new(), "{cell}");
        let got = read(&book, &c, &choice()).unwrap_or_else(|e| panic!("{cell}: {e:?}"));
        assert_eq!(got.lines[0].amount, rupiah, "{cell}");
    }
    // The answer against what the file proves.
    let file = sheet(&["2026-12-03,Kaos,\"1.250.000\",0,x,x,x,x,INV-1"]);
    let (book, c) = open(&file);
    assert_eq!(read(&book, &c, &comma).unwrap_err(), Stop::Mixed("Masuk".into()));
    // Plain digits are no question.
    let file = sheet(&["2026-12-03,Kaos,150000,0,x,x,x,x,INV-1"]);
    let (book, c) = open(&file);
    assert_eq!(questions(&book, &c, &choice()).unwrap(), Vec::new());
}

#[test]
fn pieces_are_a_whole_number_and_a_word_there_is_a_question() {
    let mut with = choice();
    with.pieces = Some("Catatan".into());
    let file = sheet(&["2026-12-03,Kaos,150000,0,x,x,x,3,INV-1"]);
    let (book, c) = open(&file);
    let got = read(&book, &c, &with).unwrap();
    assert_eq!(got.lines[0].pieces, Some(3));
    assert_eq!(roles(&with)["Catatan"], "pieces");
    let file = sheet(&["2026-12-03,Kaos,150000,0,x,x,x,tiga,INV-1"]);
    let (book, c) = open(&file);
    assert!(matches!(read(&book, &c, &with), Err(Stop::Refused(Refused::Form(f))) if f.why == Why::Pieces && f.column == "Catatan"));
    // Without the column the number is not known, and nothing is guessed.
    let file = sheet(&["2026-12-03,Kaos,150000,0,x,x,x,3,INV-1"]);
    let (book, c) = open(&file);
    assert_eq!(read(&book, &c, &choice()).unwrap().lines[0].pieces, None);
}

#[test]
fn a_status_column_has_its_words_and_a_word_nobody_said_is_asked() {
    let file = sheet(&[
        "2026-12-03,Kaos,150000,0,Selesai,x,x,x,INV-1",
        "2026-12-04,Topi,95000,0,Batal,x,x,x,INV-2",
    ]);
    let (book, c) = open(&file);
    let words = status_words(&book, &c, "Pembeli").unwrap();
    assert_eq!(words.into_iter().collect::<Vec<_>>(), vec!["Batal", "Selesai"]);
    let mut with = choice();
    with.status = Some(Status {
        column: "Pembeli".into(),
        counts: ["Selesai".to_string()].into(),
        called_off: ["Batal".to_string()].into(),
    });
    let got = read(&book, &c, &with).unwrap();
    // The one that counts is a sale; the one that was called off makes no money at all.
    assert_eq!(got.lines.iter().map(|l| l.amount).collect::<Vec<_>>(), vec![150_000]);
    assert_eq!(got.rows, 2);
    let file = sheet(&["2026-12-03,Kaos,150000,0,Retur,x,x,x,INV-1"]);
    let (book, c) = open(&file);
    assert!(matches!(read(&book, &c, &with), Err(Stop::Refused(Refused::Form(f))) if f.why == Why::NewWord && f.column == "Pembeli"));
    // A column with a word for each row is no status.
    let many: Vec<String> = (0..13).map(|i| format!("2026-12-03,Kaos,1,0,Kata{i},x,x,x,I-{i}")).collect();
    let rows: Vec<&str> = many.iter().map(String::as_str).collect();
    let (book, c) = open(&sheet(&rows));
    assert!(status_words(&book, &c, "Pembeli").is_none());
}

#[test]
fn the_choice_is_remembered_for_the_same_headings_and_a_change_is_named() {
    let (_, c) = open(&sheet(&[ROW]));
    let saved = vec![Remembered::of(&c, choice())];
    // Through the state: written and read again, as after a restart.
    let text = serde_json::to_string(&saved).unwrap();
    let saved: Vec<Remembered> = serde_json::from_str(&text).unwrap();
    assert_eq!(recall(&saved, &c), Recall::Same(&choice()));
    // The same headings in another order are the same file.
    let mut shuffled = c.clone();
    shuffled.names.reverse();
    assert_eq!(recall(&saved, &shuffled), Recall::Same(&choice()));
    // One more: asked again, and it is named.
    let mut more = c.clone();
    more.names.push("Diskon".into());
    assert_eq!(recall(&saved, &more), Recall::Changed { more: vec!["Diskon".into()], less: vec![] });
    // One less.
    let mut less = c.clone();
    less.names.retain(|n| n != "Catatan");
    assert_eq!(recall(&saved, &less), Recall::Changed { more: vec![], less: vec!["Catatan".into()] });
    // Renamed: one is gone and one is new, both named.
    let mut renamed = c.clone();
    renamed.names[1] = "Nama Barang".into();
    assert_eq!(
        recall(&saved, &renamed),
        Recall::Changed { more: vec!["Nama Barang".into()], less: vec!["Barang".into()] }
    );
    // A file that is nothing like it: new.
    let other = Columns { sheet: "x".into(), row: 1, names: vec!["A".into(), "B".into()] };
    assert_eq!(recall(&saved, &other), Recall::New);
    assert_eq!(recall(&[], &c), Recall::New);
    // A choice with a field that nobody knows is not read back.
    assert!(serde_json::from_str::<Choice>(r#"{"day":"A","money":{"in":"B"},"place":"x","extra":1}"#).is_err());
}

#[test]
fn a_file_close_to_a_card_says_so_and_is_still_read_by_the_choice_only() {
    let readers = [Reader::from_card(&card("shopee-payout-file"), "payout").unwrap()];
    // Ten of the thirteen headings of the Shopee income file, three of them other.
    let heads = "Order Creation Date,Product Price,Commission Fee,Transaction Fee,Service Fee,Refund Amount to Buyer,Seller Voucher,Final Amount,Biaya Lain,Potongan Baru,Catatan";
    let book = open_csv(&format!("{heads}\n2026-12-03,150000,4500,0,0,0,0,145500,1,2,x\n"));
    let c = columns(&book).unwrap();
    let close = near(&readers, &c).unwrap();
    assert_eq!((close.reader, close.shared), (0, 8));
    assert_eq!(close.new, vec!["Biaya Lain".to_string(), "Potongan Baru".to_string(), "Catatan".to_string()]);
    // Read by the owner's choice alone: the card is not used.
    let mut chosen = choice();
    chosen.day = "Order Creation Date".into();
    chosen.money = Money::In("Product Price".into());
    chosen.order = None;
    chosen.thing = None;
    let got = read(&book, &c, &chosen).unwrap();
    assert_eq!((got.lines.len(), got.cut), (1, 9));
    // A file that is nothing like it.
    let book = open_csv("Tanggal,Barang,Masuk\n2026-12-03,Kaos,150000\n");
    assert!(near(&readers, &columns(&book).unwrap()).is_none());
}

#[test]
fn a_cell_under_no_heading_is_cut_and_a_file_with_no_rows_is_refused() {
    let file = format!("{HEAD}\n{ROW},somebody wrote here\n");
    let (book, c) = open(&file);
    let got = read(&book, &c, &choice()).unwrap();
    assert_eq!(got.lines.len(), 1);
    assert_eq!(got.cut, 6);
    let (book, c) = open(&format!("{HEAD}\n"));
    assert_eq!(read(&book, &c, &choice()).unwrap_err(), Stop::Refused(Refused::Nothing));
}
