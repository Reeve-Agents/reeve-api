//! T-CN-758, the statement of a bank account: only a part of the text of a line stays, two statements
//! that overlap count each line once, and the statement confirms money and adds none (BR-034). The
//! headings of the cards come from public pages of third parties and no real file has shown them.
//! All rows, names and numbers are invented.

use crate::shop_gen::{card, card_text, open_csv, PLANTED};
use reeve_connectors::cards::check::{judge_with, parse_day};
use reeve_control::book::count::{counted, Import};
use reeve_control::book::line::{self, Head, Kind, Line, Once, FORMAT};
use reeve_control::book::once::book;
use reeve_control::book::plain_sheet::{columns, common_words, read, Choice, Mistake, Money, Stop};
use reeve_control::book::shop_file::{check_form, Keep, Reader};
use reeve_verify::Lang;
use std::collections::BTreeSet;

fn folder() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../reeve-connectors/cards")
}

fn mandiri() -> Reader {
    Reader::from_card(&card("mandiri-statement-file"), "lines").unwrap()
}

fn bri() -> Reader {
    Reader::from_card(&card("bri-statement-file"), "lines").unwrap()
}

const MANDIRI: &str = "PostDate,Remarks,Debit,Credit,Balance\n";

/// A statement of three days. The names, accounts and mail are planted on purpose.
fn statement() -> String {
    format!(
        "{MANDIRI}\
2026-12-01,TRSF CR QRIS SHOPEE Pembeli Contoh Satu 1234567890,0,500000,1500000\n\
2026-12-02,BIAYA ADM,6500,0,1493500\n\
2026-12-03,TRSF DB TOKO GROSIR bu Wati Contoh pembeliunik77@example.invalid,200000,0,1293500\n"
    )
}

fn texts(lines: &[Line]) -> Vec<Option<&str>> {
    lines.iter().map(|l| l.name.as_deref()).collect()
}

#[test]
fn both_cards_are_good_read_and_show_and_change_nothing() {
    let today = parse_day("2026-12-26").unwrap();
    for id in ["mandiri-statement-file", "bri-statement-file"] {
        let verdict = judge_with(&card_text(id), Some(&folder()), today, &check_form);
        assert!(verdict.accepted(), "{id}: {:?}", verdict.refusals);
        assert!(verdict.reading && !verdict.changing, "{id}");
        let file = card(id).read[0].file.clone().unwrap();
        assert_eq!(verdict.unseen.len(), 5, "{id}");
        assert!(file.sources[0].link.starts_with("https://"), "{id}");
        assert_eq!(file.sources[0].read_on, "2026-12-26", "{id}");
        assert_eq!(file.form["bank"], true, "{id}");
    }
}

#[test]
fn the_text_of_a_line_is_cut_to_the_part_the_owner_chose() {
    let book = open_csv(&statement());
    // Nothing chosen: no text at all, and the money is there.
    let got = mandiri().read(&book, None).unwrap();
    assert_eq!(got.lines.len(), 3);
    assert_eq!(texts(&got.lines), vec![None, None, None]);
    let ways: Vec<_> = got.lines.iter().map(|l| (l.kind, l.amount)).collect();
    assert_eq!(ways, vec![(Kind::OtherIn, 500_000), (Kind::OtherOut, 6_500), (Kind::OtherOut, 200_000)]);
    // The first three words: the kind of transfer, whoever stands there is the owner's choice.
    let got = mandiri().with_keep(Keep::First(3)).read(&book, None).unwrap();
    assert_eq!(texts(&got.lines), vec![Some("TRSF CR QRIS"), Some("BIAYA ADM"), Some("TRSF DB TOKO")]);
    // Only the words that the owner picked, in any case, wherever they stand.
    let words: BTreeSet<String> = ["trsf", "qris", "BIAYA"].map(String::from).into();
    let got = mandiri().with_keep(Keep::Words(words)).read(&book, None).unwrap();
    assert_eq!(texts(&got.lines), vec![Some("TRSF QRIS"), Some("BIAYA"), Some("TRSF")]);
    // Even when the owner keeps everything there is: an account, a phone and a mail never stay.
    let got = mandiri().with_keep(Keep::First(8)).read(&book, None).unwrap();
    let all = format!("{got:?}");
    assert!(!all.contains("1234567890") && !all.contains("example.invalid"), "{all}");
    // What was cut is counted, never kept.
    assert_eq!(got.cut, 2);
    // A line that is kept is one that the book accepts.
    let head = Head { format: FORMAT, file: "ab".repeat(32), source: "mandiri-statement-file".into(), version: 1, once: Once::Rows, bank: true, as_of: got.lines[0].day, lines: got.lines.len() as u32 };
    assert_eq!(line::check(&head, &got.lines), Ok(()));
    // The text that the choice does not keep is in no line, whatever the choice.
    for keep in [Keep::Nothing, Keep::First(2), Keep::Words(["TRSF".to_string()].into())] {
        let got = mandiri().with_keep(keep).read(&book, None).unwrap();
        let everything = format!("{got:?} {}", serde_json::to_string(&got.lines).unwrap());
        for planted in PLANTED.iter().chain(&["Pembeli Contoh", "Wati"]) {
            assert!(!everything.contains(planted), "{planted}");
        }
    }
}

#[test]
fn a_second_description_column_is_cut_before_it_is_read() {
    let file = "TGL_TRAN,DESK_TRAN,REMARK_CUSTOM,MUTASI_DEBET,MUTASI_KREDIT,SALDO_AKHIR_MUTASI\n\
2026-12-01,TRSF CR QRIS,Pembeli Contoh Satu,0,500000,1500000\n\
2026-12-02,BIAYA ADM,Gang Mawar 12,6500,0,1493500\n";
    let got = bri().with_keep(Keep::First(2)).read(&open_csv(file), None).unwrap();
    assert_eq!(texts(&got.lines), vec![Some("TRSF CR"), Some("BIAYA ADM")]);
    // Two cells of REMARK_CUSTOM, and the words after the second word of the text of each line.
    assert!(got.cut >= 2);
    let all = format!("{got:?}");
    assert!(!all.contains("Pembeli") && !all.contains("Mawar"), "{all}");
    assert_eq!(got.lines[0].kind, Kind::OtherIn);
    assert_eq!(got.lines[1].kind, Kind::OtherOut);
}

fn import<'a>(head: &'a Head, lines: &'a [Line]) -> Import<'a> {
    Import { head, lines }
}

fn head_of(lines: &[Line], bank: bool, source: &str) -> Head {
    Head {
        format: FORMAT,
        file: "cd".repeat(32),
        source: source.into(),
        version: 1,
        once: Once::Rows,
        bank,
        as_of: lines.last().unwrap().day,
        lines: lines.len() as u32,
    }
}

#[test]
fn two_statements_that_overlap_count_each_line_once() {
    // The first statement has the first three days, the second the last two of them and one more.
    let first = format!(
        "{MANDIRI}2026-12-01,TRSF CR,0,500000,1500000\n2026-12-02,BIAYA ADM,6500,0,1493500\n2026-12-03,TRSF DB,200000,0,1293500\n"
    );
    let second = format!(
        "{MANDIRI}2026-12-02,BIAYA ADM,6500,0,1493500\n2026-12-03,TRSF DB,200000,0,1293500\n2026-12-04,TRSF CR,0,100000,1393500\n"
    );
    let reader = || mandiri().with_keep(Keep::First(2));
    let a = reader().read(&open_csv(&first), None).unwrap().lines;
    let b = reader().read(&open_csv(&second), None).unwrap().lines;
    let (ha, hb) = (head_of(&a, true, "mandiri-statement-file"), head_of(&b, true, "mandiri-statement-file"));
    let all = counted(&[import(&ha, &a), import(&hb, &b)]);
    assert_eq!(all.len(), 4, "{all:?}");
    // The order of the files does not matter.
    assert_eq!(counted(&[import(&hb, &b), import(&ha, &a)]).len(), 4);
    // The same file twice adds nothing.
    assert_eq!(counted(&[import(&ha, &a), import(&ha, &a)]).len(), 3);
    // Two equal transfers of one day stay two when the balance after each tells them apart: one in
    // each file is not one and the same.
    let same_day = format!("{MANDIRI}2026-12-05,TRSF CR,0,50000,1000000\n2026-12-05,TRSF CR,0,50000,1050000\n");
    let a = reader().read(&open_csv(&same_day), None).unwrap().lines;
    let later = format!("{MANDIRI}2026-12-05,TRSF CR,0,50000,1050000\n2026-12-06,TRSF CR,0,70000,1120000\n");
    let b = reader().read(&open_csv(&later), None).unwrap().lines;
    let (ha, hb) = (head_of(&a, true, "mandiri-statement-file"), head_of(&b, true, "mandiri-statement-file"));
    assert_eq!(counted(&[import(&ha, &a), import(&hb, &b)]).len(), 3);
    // Without that, the second transfer would be taken for the first.
    assert_ne!(a[0].order, a[1].order);
}

#[test]
fn the_statement_confirms_and_adds_nothing() {
    let text = format!("{MANDIRI}2026-12-01,TRSF CR,0,500000,1500000\n2026-12-02,BIAYA ADM,6500,0,1493500\n");
    let bank_lines = mandiri().with_keep(Keep::First(2)).read(&open_csv(&text), None).unwrap().lines;
    let bank_head = head_of(&bank_lines, true, "mandiri-statement-file");
    // A sale of an order file, with money of the same size.
    let mut sale = bank_lines[0].clone();
    sale.kind = Kind::Sale;
    sale.order = Some("INV-1".into());
    sale.name = None;
    let sale_lines = vec![sale];
    let mut sale_head = head_of(&sale_lines, false, "order-file");
    sale_head.once = Once::Orders;
    let all = book(&[import(&sale_head, &sale_lines), import(&bank_head, &bank_lines)]);
    // The sale counts, the statement is beside it and in no sum.
    assert_eq!(all.counts.len(), 1);
    assert_eq!(all.counts[0].line.kind, Kind::Sale);
    assert_eq!(all.bank.len(), 2);
    // A statement alone adds no money to any sum.
    let alone = book(&[import(&bank_head, &bank_lines)]);
    assert!(alone.counts.is_empty() && alone.beside.is_empty());
    assert_eq!(alone.bank.len(), 2);
}

#[test]
fn a_statement_in_a_plain_sheet_is_read_the_same_way() {
    let file = "Tanggal,Uraian,Debit,Kredit,Saldo\n\
2026-12-01,TRSF CR QRIS SHOPEE Pembeli Contoh Satu 081200004477,0,500000,1500000\n\
2026-12-02,BIAYA ADM,6500,0,1493500\n\
2026-12-03,TRSF CR QRIS Gang Mawar 12,0,90000,1583500\n";
    let book = open_csv(file);
    let c = columns(&book).unwrap();
    let choice = Choice {
        day: "Tanggal".into(),
        money: Money::Both { came_in: "Kredit".into(), went_out: "Debit".into() },
        order: Some("Saldo".into()),
        thing: Some("Uraian".into()),
        pieces: None,
        fee: None,
        status: None,
        place: "bank-1".into(),
        days: None,
        thousands: None,
        bank: Some(Keep::Words(["TRSF".to_string(), "QRIS".into(), "BIAYA".into(), "ADM".into(), "CR".into()].into())),
    };
    // What the owner picks from: the words that come again, never one with a number in it.
    let common = common_words(&book, &c, "Uraian");
    let words: Vec<&str> = common.iter().map(|(w, _)| w.as_str()).collect();
    assert_eq!(words[..3], ["CR", "QRIS", "TRSF"]);
    assert!(!words.contains(&"PEMBELI") && !words.contains(&"081200004477"), "{words:?}");
    let got = read(&book, &c, &choice).unwrap();
    assert_eq!(texts(&got.lines), vec![Some("TRSF CR QRIS"), Some("BIAYA ADM"), Some("TRSF CR QRIS")]);
    assert!(got.lines.iter().all(|l| matches!(l.kind, Kind::OtherIn | Kind::OtherOut) && l.place == "bank-1"));
    let all = format!("{got:?}");
    for planted in ["Pembeli", "Contoh", "081200004477", "Mawar"] {
        assert!(!all.contains(planted), "{planted}");
    }
    // The balance after each line tells the lines apart.
    let orders: Vec<_> = got.lines.iter().map(|l| l.order.clone()).collect();
    assert_eq!(orders[0].as_deref(), Some("1500000"));
    // A fee, a status or pieces of a statement, or a choice of words that is nothing: refused.
    let mut bad = choice.clone();
    bad.fee = Some("Debit".into());
    assert_eq!(read(&book, &c, &bad).unwrap_err(), Stop::Choice(Mistake::Bank("fee".into())));
    let mut bad = choice.clone();
    bad.bank = Some(Keep::First(0));
    assert_eq!(read(&book, &c, &bad).unwrap_err(), Stop::Choice(Mistake::Bank("keep".into())));
    // The choice is plain data, so it is remembered with the headings.
    let saved = serde_json::to_string(&choice).unwrap();
    assert_eq!(serde_json::from_str::<Choice>(&saved).unwrap(), choice);
    // A reference column that holds a mail is refused with its heading.
    let file = "Tanggal,Uraian,Debit,Kredit,Saldo\n2026-12-01,TRSF,0,500000,pembeli@example.invalid\n";
    let book = open_csv(file);
    let c = columns(&book).unwrap();
    assert!(matches!(read(&book, &c, &choice), Err(Stop::Refused(_))));
    let _ = Lang::English;
}
