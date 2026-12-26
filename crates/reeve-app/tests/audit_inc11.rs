//! INC-11, the auditor's check of the files (T-PL-755, T-DP-755, T-CN-755 to T-CN-758): planted
//! buyers in every column, a file with one heading more, and a bank statement that tells of the same
//! money as an order file. All names and numbers are invented.

mod common;

use common::{Program, CODE, MONDAY};
use reeve_app::book_store::NewImport;
use reeve_app::chat::Channel;
use reeve_app::core::{Core, Options};
use reeve_app::tell::Rules;
use reeve_connectors::cards::Card;
use reeve_connectors::forms::sheet;
use reeve_control::book::line::{Day, Head, Once, FORMAT};
use reeve_control::book::plain_sheet::{self, Choice, Money, Recall, Remembered, Status, Stop};
use reeve_control::book::shop_file::{Imported, Keep, Reader};
use reeve_verify::Lang;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

const PLANTS: [(&str, &str, &str); 5] = [
    ("name", "Qorin Tanamera", "tanamera"),
    ("phone", "0812-0000-7741", "000007741"),
    ("email", "qorin@example.com", "qorin@"),
    ("identity", "3174056503907741", "3174056503907741"),
    ("address", "Jalan Qorin 7741", "jalanqorin"),
];

struct Shop {
    core: Core,
    folder: PathBuf,
    files: u64,
}

impl Drop for Shop {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

impl Shop {
    fn new() -> Shop {
        let folder = Program::new_folder();
        let options = Options {
            practice: false,
            clock: Box::new(|| Some(MONDAY)),
            proposer: Box::new(Rules),
            rounds: 2,
            channel: Channel::practice(),
        };
        let mut core = Core::open(&folder, options).unwrap();
        let set_up = json!({"business_name": "Kos Melati", "language": "en", "owner_code": CODE});
        core.set_up(&serde_json::from_value(set_up).unwrap()).unwrap();
        Shop {
            core,
            folder,
            files: 0,
        }
    }

    /// Reads the lines into the book. `Err`: the words of the refusal.
    fn keep(&mut self, got: Imported, source: &str, once: Once, bank: bool) -> Result<String, String> {
        self.files += 1;
        let head = Head {
            format: FORMAT,
            file: format!("{:064x}", self.files),
            source: source.into(),
            version: 1,
            once,
            bank,
            as_of: Day::try_from("2026-12-20".to_string()).unwrap(),
            lines: got.lines.len() as u32,
        };
        let new = NewImport {
            head,
            lines: got.lines,
            are_orders: None,
        };
        let added = self.core.change(|c, now| c.book_add(&new, now));
        added.map(|a| a.id).map_err(|no| format!("{no:?}"))
    }

    /// All that the program has on the disk, small letters, without dashes and spaces.
    fn all(&self) -> String {
        let mut all = String::new();
        let mut folders = vec![self.folder.clone()];
        while let Some(folder) = folders.pop() {
            for e in std::fs::read_dir(folder).unwrap() {
                let path = e.unwrap().path();
                match path.is_dir() {
                    true => folders.push(path),
                    false => all.push_str(&String::from_utf8_lossy(&std::fs::read(path).unwrap())),
                }
            }
        }
        common::without_hashes(&all).to_lowercase().replace(['-', ' '], "")
    }

    fn take_out(&mut self, id: &str) {
        self.core.change(|c, now| c.book_take_out(id, now)).unwrap();
    }
}

fn card(id: &str) -> (Reader, Once, bool) {
    let path = format!("{}/../reeve-connectors/cards/{id}.json", env!("CARGO_MANIFEST_DIR"));
    let parsed: Card = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let read = Reader::from_card(&parsed, &parsed.read[0].thing.clone()).unwrap();
    let once = serde_json::from_value(serde_json::to_value(parsed.count.by).unwrap()).unwrap();
    (read, once, id.contains("statement"))
}

const CARDS: [&str; 5] = [
    "shopee-payout-file",
    "tiktok-order-file",
    "tiktok-payout-file",
    "mandiri-statement-file",
    "bri-statement-file",
];

fn good(id: &str) -> Vec<Vec<String>> {
    let path = format!("{}/../reeve-connectors/cards/{id}/good-1.csv", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(path).unwrap();
    assert!(!text.contains('"'), "the recorded file has no quotes");
    text.lines().map(|l| l.split(',').map(String::from).collect()).collect()
}

fn csv(rows: &[Vec<String>]) -> String {
    rows.iter().map(|r| r.join(",") + "\n").collect()
}

fn read(reader: &Reader, text: &str) -> Result<Imported, String> {
    let book = sheet::open(text.as_bytes(), "file.csv").map_err(|e| format!("{e:?}"))?;
    reader
        .read(&book, None)
        .map_err(|e| format!("{} {}", e.words(Lang::English), e.words(Lang::Indonesian)))
}

fn holds(text: &str, mark: &str) -> bool {
    text.to_lowercase().replace(['-', ' '], "").contains(mark)
}

/// One run for each column of each card and each kind of planted thing: every row of the column
/// holds it.
#[test]
fn a_buyer_planted_in_any_column_of_a_card_stays_out() {
    let mut s = Shop::new();
    let (mut runs, mut refused) = (0, 0);
    let mut stays: BTreeMap<(String, String), Vec<&str>> = BTreeMap::new();
    for id in CARDS {
        let (reader, once, bank) = card(id);
        let rows = good(id);
        for column in 0..rows[0].len() {
            for (kind, plant, mark) in PLANTS {
                let mut with = rows.clone();
                for row in &mut with[1..] {
                    row[column] = plant.into();
                }
                runs += 1;
                let no = match read(&reader, &csv(&with)) {
                    Ok(got) => s.keep(got, id, once, bank),
                    Err(no) => Err(no),
                };
                match no {
                    Err(no) => {
                        refused += 1;
                        assert!(!holds(&no, mark), "{id} {}: {no}", rows[0][column]);
                        assert!(!s.all().contains(mark), "refused and kept: {id} {}", rows[0][column]);
                    }
                    Ok(kept) => {
                        if s.all().contains(mark) {
                            stays.entry((id.into(), rows[0][column].clone())).or_default().push(kind);
                        }
                        s.take_out(&kept);
                    }
                }
            }
        }
    }
    println!("{runs} runs, {refused} refused");
    println!("stays: {stays:?}");
    // The name of a thing is kept as the file says it: a name or a street that somebody writes into
    // it cannot be told from a product. A phone, a mail address or an identity number never stays.
    let named = ["Product Name", "Variation"].map(|c| ("tiktok-order-file".to_string(), c.to_string()));
    assert!(stays.keys().all(|at| named.contains(at)), "{stays:?}");
    for kinds in stays.values() {
        assert_eq!(kinds, &["name", "address"]);
    }
}

#[test]
fn a_file_with_one_heading_more_is_refused_by_that_name_and_nothing_is_kept() {
    let s = Shop::new();
    let before = s.all();
    for id in CARDS {
        let (reader, _, _) = card(id);
        for first in [true, false] {
            let mut with = good(id);
            for (n, row) in with.iter_mut().enumerate() {
                let cell = if n == 0 { "Nama Pembeli" } else { "Qorin Tanamera" };
                match first {
                    true => row.insert(0, cell.into()),
                    false => row.push(cell.into()),
                }
            }
            let no = read(&reader, &csv(&with)).map(|_| ()).unwrap_err();
            assert!(no.contains("Nama Pembeli"), "{id}: {no}");
            assert!(!holds(&no, "tanamera"), "{id}: {no}");
        }
    }
    assert_eq!(s.all(), before);
}

const SHEET: [&str; 8] = ["Tanggal", "Barang", "Jumlah", "Nomor", "Qty", "Status", "Biaya", "Pembeli"];

fn choice() -> Choice {
    Choice {
        day: "Tanggal".into(),
        money: Money::In("Jumlah".into()),
        order: Some("Nomor".into()),
        thing: Some("Barang".into()),
        pieces: Some("Qty".into()),
        fee: Some("Biaya".into()),
        status: Some(Status {
            column: "Status".into(),
            counts: BTreeSet::from(["Selesai".to_string()]),
            called_off: BTreeSet::from(["Batal".to_string()]),
        }),
        place: "toko".into(),
        days: None,
        thousands: None,
        bank: None,
    }
}

fn sheet_rows() -> Vec<Vec<String>> {
    let mut rows = vec![SHEET.map(String::from).to_vec()];
    for n in 1..=3 {
        let row = format!("2026-12-1{n},Kaos hitam,150000,INV-{n},2,Selesai,1500,Pembeli Contoh");
        rows.push(row.split(',').map(String::from).collect());
    }
    rows
}

fn read_sheet(text: &str, choice: &Choice) -> Result<Imported, String> {
    let book = sheet::open(text.as_bytes(), "file.csv").map_err(|e| format!("{e:?}"))?;
    let columns = plain_sheet::columns(&book).map_err(|e| format!("{e:?}"))?;
    plain_sheet::read(&book, &columns, choice).map_err(|stop| match stop {
        Stop::Refused(r) => format!("{} {}", r.words(Lang::English), r.words(Lang::Indonesian)),
        other => format!("{other:?}"),
    })
}

/// The owner's own choice of columns: planted in each of them, and in one that was not chosen.
#[test]
fn a_buyer_planted_in_a_chosen_column_of_a_plain_sheet_stays_out() {
    let mut s = Shop::new();
    let mut stays: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut said: Vec<String> = Vec::new();
    for (column, head) in SHEET.iter().enumerate() {
        for (kind, plant, mark) in PLANTS {
            let mut with = sheet_rows();
            for row in &mut with[1..] {
                row[column] = plant.into();
            }
            let no = match read_sheet(&csv(&with), &choice()) {
                Ok(got) => s.keep(got, "w6-plain", Once::Rows, false),
                Err(no) => Err(no),
            };
            match no {
                Err(no) => {
                    if holds(&no, mark) {
                        said.push(format!("{head} {kind}: {no}"));
                    }
                    assert!(!s.all().contains(mark), "refused and kept: {head} {kind}");
                }
                Ok(kept) => {
                    if s.all().contains(mark) {
                        stays.entry(head).or_default().push(kind);
                    }
                    s.take_out(&kept);
                }
            }
        }
    }
    println!("stays: {stays:?}");
    println!("refusals that repeat the cell: {said:#?}");
    // An address is refused in a column that the owner chose.
    assert_eq!(stays, BTreeMap::from([("Barang", vec!["name"])]));
    // One heading more: the choice is not taken over, the owner is asked and the column is named.
    let book = sheet::open(csv(&sheet_rows()).as_bytes(), "file.csv").unwrap();
    let before = plain_sheet::columns(&book).unwrap();
    let saved = [Remembered::of(&before, choice())];
    let mut with = sheet_rows();
    for (n, row) in with.iter_mut().enumerate() {
        row.push(if n == 0 { "Telepon" } else { "0812-0000-7741" }.into());
    }
    let book = sheet::open(csv(&with).as_bytes(), "file.csv").unwrap();
    let now = plain_sheet::columns(&book).unwrap();
    let want = Recall::Changed {
        more: vec!["Telepon".into()],
        less: Vec::new(),
    };
    assert_eq!(plain_sheet::recall(&saved, &now), want);
}

/// A statement of an account adds no money: with it the figures are those of the order file alone.
#[test]
fn a_bank_statement_of_the_same_money_adds_nothing() {
    let mut s = Shop::new();
    let (orders, once, _) = card("tiktok-order-file");
    let rows = good("tiktok-order-file");
    let got = read(&orders, &csv(&rows)).unwrap();
    s.keep(got, "tiktok-order-file", once, false).unwrap();
    let figures = |s: &mut Shop| {
        let book = s.core.money_book().unwrap();
        let book = book.book(&Default::default());
        let show = |c: &reeve_control::book::count::Counted| {
            format!("{} {:?} {}", c.line.day, c.line.kind, c.line.amount)
        };
        (
            book.counts.iter().map(show).collect::<Vec<_>>(),
            book.beside.iter().map(show).collect::<Vec<_>>(),
        )
    };
    let before = figures(&mut s);
    assert!(!before.0.is_empty());
    let sales: u64 = s.core.money_book().unwrap().counted().iter().map(|c| c.line.amount).sum();
    let (bank, once, is_bank) = card("mandiri-statement-file");
    let text = format!(
        "PostDate,Remarks,Debit,Credit,Balance\n2026-12-05,TRSF CR TIKTOK,0,{sales},62000000\n\
         2026-12-06,TRSF CR TIKTOK,0,{sales},62000000\n"
    );
    let got = read(&bank.with_keep(Keep::First(3)), &text).unwrap();
    assert_eq!((got.lines.len(), got.left_out.orders), (2, 0));
    s.keep(got, "mandiri-statement-file", once, is_bank).unwrap();
    assert_eq!(figures(&mut s), before);
}
