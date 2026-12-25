//! T-CN-756, first PR: the three crates for opening a sheet file build and work together on this
//! computer without internet, and the shapes are what the design says. The reading is in the
//! second PR. Synthetic content only.

use flate2::read::DeflateDecoder;
use quick_xml::events::Event;
use quick_xml::Reader;
use reeve_connectors::forms::sheet::{
    column_letters, parse_reference, Cell, Refused, MAX_CELL_CHARS, MAX_COLUMNS, MAX_ROWS,
    MAX_UNPACKED_BYTES,
};
use std::io::{Cursor, Read, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// A tiny workbook part, packed the way a workbook is: deflated inside a zip.
fn packed(name: &str, xml: &str) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    zip.start_file(name, options).unwrap();
    zip.write_all(xml.as_bytes()).unwrap();
    zip.finish().unwrap().into_inner()
}

#[test]
fn the_three_crates_work_together_without_internet() {
    let xml = "<sst><si><t>Kopi Tiga</t></si><si><t>Rp1.500.000</t></si></sst>";
    let bytes = packed("xl/sharedStrings.xml", xml);
    let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();
    assert_eq!(archive.len(), 1);
    let mut part = archive.by_index(0).unwrap();
    assert_eq!(part.name().unwrap(), "xl/sharedStrings.xml");
    let mut unpacked = String::new();
    part.read_to_string(&mut unpacked).unwrap();
    assert_eq!(unpacked, xml);
    // The same packed bytes by `flate2` alone: the Rust backend is the one in use.
    let mut raw = Vec::new();
    flate2::write::DeflateEncoder::new(&mut raw, flate2::Compression::default())
        .write_all(xml.as_bytes())
        .unwrap();
    let mut back = String::new();
    DeflateDecoder::new(&raw[..])
        .read_to_string(&mut back)
        .unwrap();
    assert_eq!(back, xml);
    // And `quick-xml` reads the texts.
    let mut reader = Reader::from_str(&unpacked);
    let mut texts = Vec::new();
    loop {
        match reader.read_event().unwrap() {
            Event::Text(t) => texts.push(t.decode().unwrap().into_owned()),
            Event::Eof => break,
            _ => {}
        }
    }
    assert_eq!(texts, ["Kopi Tiga", "Rp1.500.000"]);
}

#[test]
fn cells_have_the_names_the_owner_knows() {
    let names = [
        (1, "A"),
        (26, "Z"),
        (27, "AA"),
        (52, "AZ"),
        (702, "ZZ"),
        (703, "AAA"),
        (16_384, "XFD"),
    ];
    for (column, letters) in names {
        assert_eq!(column_letters(column), letters);
        assert_eq!(parse_reference(&format!("{letters}9")), Some((column, 9)));
    }
    assert_eq!(column_letters(0), "");
    let cell = Cell {
        column: 2,
        text: "x".into(),
    };
    assert_eq!(cell.reference("Sales", 7), "Sales!B7");
    assert_eq!(cell.reference("", 7), "B7");
    // A claim that cannot be a cell is none.
    for bad in [
        "",
        "7",
        "A",
        "A0",
        "a1",
        "A-1",
        "A01",
        "XFE1",
        "AAAA1",
        "A1B",
        "A 1",
        "A99999999",
        "\u{c4}1",
    ] {
        assert_eq!(parse_reference(bad), None, "{bad:?}");
    }
    assert_eq!(MAX_COLUMNS, 16_384);
}

#[test]
fn every_refusal_has_its_own_sentence_in_both_languages_in_plain_words() {
    let mut seen = std::collections::BTreeSet::new();
    for why in Refused::ALL {
        let words = why.words();
        assert!(words.en.len() > 30 && words.id.len() > 30, "{why:?}");
        assert!(
            words.en.ends_with('.') && words.id.ends_with('.'),
            "{why:?}"
        );
        assert!(
            seen.insert(words.en) && seen.insert(words.id),
            "{why:?} shares its words"
        );
        for text in [words.en, words.id] {
            assert!(
                !text.contains('\u{2014}') && !text.contains('\u{2013}'),
                "{why:?}: dash"
            );
            for technical in [
                "zip", "xml", "macro", "vba", "entity", "byte", "utf", "http", "error", "bug",
            ] {
                assert!(
                    !text.to_lowercase().contains(technical),
                    "{why:?}: {technical}"
                );
            }
        }
        // Nothing of a file is in a sentence: the words are fixed.
        assert!(!words.en.contains('{') && !words.id.contains('{'));
    }
    assert_eq!(seen.len(), Refused::ALL.len() * 2);
    // The numbers in the sentences are the limits of the code.
    assert_eq!(MAX_ROWS, 100_000);
    assert!(Refused::TooManyRows.words().en.contains("100,000"));
    assert!(Refused::TooManyRows.words().id.contains("100.000"));
    assert_eq!(MAX_UNPACKED_BYTES, 209_715_200);
    assert_eq!(MAX_CELL_CHARS, 32_767);
}

// ---- reading (second PR) ----

use reeve_connectors::forms::sheet::{open, open_with, Book, Kind, Limits};
use std::time::Instant;

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/></Types>"#;
const ROOT_RELS: &str = r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#;

/// The parts of a workbook, to be packed.
struct Parts {
    sheets: Vec<(String, String)>,
    shared: Option<String>,
    extra: Vec<(String, Vec<u8>)>,
    content_types: String,
    method: CompressionMethod,
}

impl Parts {
    fn new() -> Self {
        Parts {
            sheets: Vec::new(),
            shared: None,
            extra: Vec::new(),
            content_types: CONTENT_TYPES.into(),
            method: CompressionMethod::Deflated,
        }
    }

    fn sheet(mut self, name: &str, xml: String) -> Self {
        self.sheets.push((name.into(), xml));
        self
    }

    fn pack(&self) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(self.method);
        let mut put = |name: &str, bytes: &[u8]| {
            zip.start_file(name, options).unwrap();
            zip.write_all(bytes).unwrap();
        };
        put("[Content_Types].xml", self.content_types.as_bytes());
        put("_rels/.rels", ROOT_RELS.as_bytes());
        let mut book = String::from(
            r#"<?xml version="1.0"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets>"#,
        );
        let mut rels = String::from(
            r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        );
        for (n, (name, xml)) in self.sheets.iter().enumerate() {
            let n = n + 1;
            book.push_str(&format!(
                r#"<sheet name="{name}" sheetId="{n}" r:id="rId{n}"/>"#
            ));
            rels.push_str(&format!(r#"<Relationship Id="rId{n}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet{n}.xml"/>"#));
            put(&format!("xl/worksheets/sheet{n}.xml"), xml.as_bytes());
        }
        book.push_str("</sheets></workbook>");
        if let Some(shared) = &self.shared {
            rels.push_str(r#"<Relationship Id="rIdS" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/>"#);
            put("xl/sharedStrings.xml", shared.as_bytes());
        }
        rels.push_str("</Relationships>");
        put("xl/workbook.xml", book.as_bytes());
        put("xl/_rels/workbook.xml.rels", rels.as_bytes());
        for (name, bytes) in &self.extra {
            put(name, bytes);
        }
        zip.finish().unwrap().into_inner()
    }
}

/// A sheet of text values; the texts are shared, a number stays a number, an empty text is empty.
fn grid(rows: &[Vec<&str>], dimension: &str) -> (String, String) {
    let mut shared: Vec<String> = Vec::new();
    let mut xml = format!(
        r#"<?xml version="1.0"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><dimension ref="{dimension}"/><sheetData>"#
    );
    for (r, row) in rows.iter().enumerate() {
        xml.push_str(&format!(r#"<row r="{}">"#, r + 1));
        for (c, value) in row.iter().enumerate() {
            let at = format!("{}{}", column_letters(c as u32 + 1), r + 1);
            if value.is_empty() {
                xml.push_str(&format!(r#"<c r="{at}" s="1"/>"#));
            } else if value.chars().all(|ch| ch.is_ascii_digit()) {
                xml.push_str(&format!(r#"<c r="{at}"><v>{value}</v></c>"#));
            } else {
                shared.push(value.to_string());
                xml.push_str(&format!(
                    r#"<c r="{at}" t="s"><v>{}</v></c>"#,
                    shared.len() - 1
                ));
            }
        }
        xml.push_str("</row>");
    }
    xml.push_str("</sheetData></worksheet>");
    let mut sst = String::from(
        r#"<?xml version="1.0"?><sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
    );
    for text in &shared {
        sst.push_str(&format!(
            "<si><t>{}</t></si>",
            text.replace('&', "&amp;").replace('<', "&lt;")
        ));
    }
    sst.push_str("</sst>");
    (xml, sst)
}

fn workbook(rows: &[Vec<&str>], dimension: &str) -> Parts {
    let (xml, sst) = grid(rows, dimension);
    let mut parts = Parts::new().sheet("Sales", xml);
    parts.shared = Some(sst);
    parts
}

fn texts(book: &Book, sheet: usize) -> Vec<Vec<(u32, String)>> {
    book.sheets[sheet]
        .rows
        .iter()
        .map(|r| r.cells.iter().map(|c| (c.column, c.text.clone())).collect())
        .collect()
}

fn refused(bytes: &[u8], name: &str) -> Refused {
    open(bytes, name).expect_err("this file must be refused")
}

#[test]
fn a_workbook_gives_its_rows_as_text_with_sheet_and_cell_and_leaves_out_what_is_empty() {
    let mut parts = workbook(
        &[
            vec!["Kopi Tiga", "", "1500000"],
            vec![],
            vec!["Rina & Budi", "<b>", "7"],
        ],
        "A1:C3",
    );
    // A second sheet of inline texts, a text that is a formula result, and rich text with sound.
    parts.sheets.push((
        "Notes".into(),
        r#"<worksheet><sheetData><row r="4"><c r="B4" t="inlineStr"><is><r><t>Ibu </t></r><r><t>Sari</t></r><rPh><t>sound</t></rPh></is></c><c r="D4" t="str"><f>A1</f><v>Kopi Tiga</v></c><c r="E4" t="b"><v>1</v></c></row></sheetData></worksheet>"#.into(),
    ));
    let book = open(&parts.pack(), "sales.xlsx").unwrap();
    assert_eq!(book.kind, Kind::Xlsx);
    assert_eq!(
        book.sheets
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>(),
        ["Sales", "Notes"]
    );
    assert_eq!(
        texts(&book, 0),
        [
            vec![(1, "Kopi Tiga".to_string()), (3, "1500000".to_string())],
            vec![
                (1, "Rina & Budi".to_string()),
                (2, "<b>".to_string()),
                (3, "7".to_string())
            ],
        ]
    );
    // Row 3 stays row 3: a row of nothing in between is not a row.
    assert_eq!(
        book.sheets[0]
            .rows
            .iter()
            .map(|r| r.number)
            .collect::<Vec<_>>(),
        [1, 3]
    );
    assert_eq!(
        book.sheets[0].rows[1].cells[2].reference("Sales", 3),
        "Sales!C3"
    );
    assert_eq!(
        texts(&book, 1),
        [vec![
            (2, "Ibu Sari".to_string()),
            (4, "Kopi Tiga".to_string()),
            (5, "1".to_string())
        ]]
    );
    assert_eq!(book.rows, 3);
    assert!(book.bytes > 0);
}

#[test]
fn a_file_that_claims_18_rows_and_holds_5000_gives_5000() {
    let rows: Vec<Vec<String>> = (1..=5_000)
        .map(|n| vec![format!("Item {n}"), n.to_string()])
        .collect();
    let view: Vec<Vec<&str>> = rows
        .iter()
        .map(|r| r.iter().map(String::as_str).collect())
        .collect();
    let bytes = workbook(&view, "A1:B18").pack();
    let book = open(&bytes, "big.xlsx").unwrap();
    assert_eq!(book.rows, 5_000);
    assert_eq!(book.sheets[0].rows[4_999].cells[0].text, "Item 5000");
    assert_eq!(book.sheets[0].rows[4_999].number, 5_000);
}

/// Puts a size into every list of parts of a zip file that holds one part: what the file claims.
fn claim_sizes(bytes: &mut [u8], part: &str, size: u32) {
    let name = part.as_bytes();
    let mut at = 0;
    while at + 46 < bytes.len() {
        if &bytes[at..at + 4] == b"PK\x01\x02" {
            let len = u16::from_le_bytes([bytes[at + 28], bytes[at + 29]]) as usize;
            if &bytes[at + 46..at + 46 + len] == name {
                bytes[at + 24..at + 28].copy_from_slice(&size.to_le_bytes());
                let local =
                    u32::from_le_bytes(bytes[at + 42..at + 46].try_into().unwrap()) as usize;
                bytes[local + 22..local + 26].copy_from_slice(&size.to_le_bytes());
            }
        }
        at += 1;
    }
}

#[test]
fn a_size_that_the_file_claims_is_never_what_decides_how_much_is_read() {
    let rows: Vec<Vec<String>> = (1..=2_000)
        .map(|n| vec![format!("Item {n}"), n.to_string()])
        .collect();
    let view: Vec<Vec<&str>> = rows
        .iter()
        .map(|r| r.iter().map(String::as_str).collect())
        .collect();
    for method in [CompressionMethod::Deflated, CompressionMethod::Stored] {
        let mut parts = workbook(&view, "A1:B2");
        parts.method = method;
        let mut bytes = parts.pack();
        claim_sizes(&mut bytes, "xl/worksheets/sheet1.xml", 10);
        // Either all 2,000 rows, or a refusal in words. Never fewer rows and never a guess.
        match open(&bytes, "claim.xlsx") {
            Ok(book) => assert_eq!(book.rows, 2_000, "{method:?}"),
            Err(why) => assert!(
                matches!(why, Refused::Damaged | Refused::Cut),
                "{method:?}: {why:?}"
            ),
        }
        // A claim of a huge size does not make Reeve make room for it.
        let mut bytes = parts.pack();
        claim_sizes(&mut bytes, "xl/worksheets/sheet1.xml", u32::MAX);
        match open(&bytes, "claim.xlsx") {
            Ok(book) => assert_eq!(book.rows, 2_000, "{method:?}"),
            Err(why) => assert!(
                matches!(why, Refused::Damaged | Refused::Cut),
                "{method:?}: {why:?}"
            ),
        }
    }
}

#[test]
fn csv_is_read_with_quotes_line_breaks_other_delimiters_and_other_forms_of_text() {
    let book = open(
        b"Name,Amount,Note\r\n\"Rina, Contoh\",1500000,\"two\nlines \"\"quoted\"\"\"\n\n,,x\n",
        "a.csv",
    )
    .unwrap();
    assert_eq!(book.kind, Kind::Csv);
    assert_eq!(
        texts(&book, 0),
        [
            vec![
                (1, "Name".to_string()),
                (2, "Amount".to_string()),
                (3, "Note".to_string())
            ],
            vec![
                (1, "Rina, Contoh".to_string()),
                (2, "1500000".to_string()),
                (3, "two\nlines \"quoted\"".to_string())
            ],
            vec![(3, "x".to_string())],
        ]
    );
    // The row number is the line of the file where the record starts, counting a break in a value.
    assert_eq!(
        book.sheets[0]
            .rows
            .iter()
            .map(|r| r.number)
            .collect::<Vec<_>>(),
        [1, 2, 4]
    );
    assert_eq!(book.sheets[0].name, "");
    // Semicolons, tabs and a byte order mark; no ending needed in the name.
    assert_eq!(
        texts(&open(b"\xEF\xBB\xBFa;b;c\n1;2;3", "x").unwrap(), 0)[1],
        [
            (1, "1".to_string()),
            (2, "2".to_string()),
            (3, "3".to_string())
        ]
    );
    assert_eq!(
        texts(&open(b"a\tb\n1\t2\r3\t4", "x.tsv").unwrap(), 0).len(),
        3
    );
    // Unicode text with a mark, from a sheet program.
    let utf16: Vec<u8> = [0xFEFFu16]
        .iter()
        .chain(&"a,b\nKopi,Rp1\n".encode_utf16().collect::<Vec<_>>())
        .flat_map(|u| u.to_le_bytes())
        .collect();
    assert_eq!(texts(&open(&utf16, "u.csv").unwrap(), 0)[1][0].1, "Kopi");
    // The old Western form: one byte is one letter.
    assert_eq!(
        texts(&open(b"Caf\xE9,1\n", "old.csv").unwrap(), 0)[0][0].1,
        "Caf\u{e9}"
    );
    // A value of nothing but the quotes is nothing, and a last line with no break is read.
    assert_eq!(
        texts(&open(b"a,\"\"\nb,c", "q.csv").unwrap(), 0),
        [
            vec![(1, "a".to_string())],
            vec![(1, "b".to_string()), (2, "c".to_string())]
        ]
    );
}

/// Sets the bit of a password in the list of parts and in the head of each part.
fn password_flag(bytes: &mut [u8]) {
    for at in 0..bytes.len().saturating_sub(10) {
        if &bytes[at..at + 4] == b"PK\x03\x04" {
            bytes[at + 6] |= 1;
        } else if &bytes[at..at + 4] == b"PK\x01\x02" {
            bytes[at + 8] |= 1;
        }
    }
}

/// A file with a password, as a sheet program makes it: an old container with a packed stream.
fn locked_container() -> Vec<u8> {
    let mut bytes = vec![0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
    bytes.resize(512, 0);
    for name in ["EncryptionInfo", "EncryptedPackage"] {
        bytes.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
        bytes.resize(bytes.len() + 64, 0);
    }
    bytes
}

fn many_parts() -> Vec<u8> {
    let mut parts = workbook(&[vec!["a"]], "A1");
    for n in 0..30 {
        parts
            .extra
            .push((format!("docProps/p{n}.xml"), b"<x/>".to_vec()));
    }
    parts.pack()
}

#[test]
fn twelve_broken_or_hostile_files_each_have_their_own_sentence() {
    let good = workbook(&[vec!["Kopi Tiga", "7"], vec!["Dewi", "8"]], "A1:B2").pack();
    assert_eq!(open(&good, "good.xlsx").unwrap().rows, 2);
    let limits = Limits {
        rows: 3,
        cells: 5,
        parts: 20,
        unpacked: 1_000_000,
        ..Limits::default()
    };

    // cut: a file that ends before its list of parts, and a value that is not closed
    let cut = good[..good.len() * 6 / 10].to_vec();
    // password: of the whole workbook, and of a part
    let mut part_locked = Parts::new().sheet("S", "<worksheet/>".into());
    part_locked.method = CompressionMethod::Stored;
    let mut part_locked = part_locked.pack();
    password_flag(&mut part_locked);
    // a program inside, and the form that a program makes: macros in the types
    let mut with_program = workbook(&[vec!["a"]], "A1");
    with_program
        .extra
        .push(("xl/vbaProject.bin".into(), vec![0xD0, 0xCF, 0x11, 0xE0]));
    let mut macro_types = workbook(&[vec!["a"]], "A1");
    macro_types.content_types =
        CONTENT_TYPES.replace("sheet.main+xml", "sheet.macroEnabled.main+xml");
    // more than the limit really unpacks, from a small file
    let mut big = Parts::new();
    big.sheets.push((
        "S".into(),
        format!(
            "<worksheet><sheetData>{}</sheetData></worksheet>",
            " ".repeat(2_000_000)
        ),
    ));
    let big = big.pack();
    assert!(big.len() < 50_000, "{}", big.len());
    // the shared texts: entities that point to each other and to themselves
    let mut looping = workbook(&[vec!["a"]], "A1");
    looping.shared = Some(r#"<?xml version="1.0"?><!DOCTYPE sst [<!ENTITY a "&b;&b;"><!ENTITY b "&a;&a;">]><sst><si><t>&a;</t></si></sst>"#.into());
    // a text that is not there
    let mut missing_text = workbook(&[vec!["a"]], "A1");
    missing_text.shared = Some(r#"<sst><si><t>only one</t></si></sst>"#.into());
    missing_text.sheets[0].1 = missing_text.sheets[0].1.replace("<v>0</v>", "<v>7</v>");
    // broken xml, and a part that appears twice
    let mut damaged = workbook(&[vec!["a"]], "A1");
    damaged.sheets[0].1 = "<worksheet><sheetData><row r=\"1\"><c r=\"A1\"".into();
    let mut twice = workbook(&[vec!["a"]], "A1");
    // The writer refuses two parts with one name, so one is written as `sheet9` and renamed.
    twice
        .extra
        .push(("xl/worksheets/sheet9.xml".into(), b"<worksheet/>".to_vec()));
    let twice = {
        let mut bytes = twice.pack();
        let from = b"sheet9.xml";
        for at in 0..bytes.len() - from.len() {
            if &bytes[at..at + from.len()] == from {
                bytes[at..at + from.len()].copy_from_slice(b"sheet1.xml");
            }
        }
        bytes
    };
    // a cell where no sheet has one, a row that goes back, a cell on another row
    let out_of_range = |xml: &str| {
        let mut p = workbook(&[vec!["a"]], "A1");
        p.sheets[0].1 = format!("<worksheet><sheetData>{xml}</sheetData></worksheet>");
        p.pack()
    };
    // more rows than the limit, and more parts than a workbook has
    let rows_view: Vec<Vec<&str>> = (0..4).map(|_| vec!["a"]).collect();
    let too_many_rows = workbook(&rows_view, "A1:A4").pack();

    let cases: Vec<(&str, Vec<u8>, &str, Refused)> = vec![
        ("cut", cut, "x.xlsx", Refused::Cut),
        (
            "cut value",
            b"a,b\n\"never closed,1\n".to_vec(),
            "x.csv",
            Refused::Cut,
        ),
        ("locked", locked_container(), "x.xlsx", Refused::Password),
        ("locked part", part_locked, "x.xlsx", Refused::Password),
        (
            "program",
            with_program.pack(),
            "x.xlsm",
            Refused::ProgramInside,
        ),
        (
            "macro types",
            macro_types.pack(),
            "x.xlsx",
            Refused::ProgramInside,
        ),
        ("bomb", big, "x.xlsx", Refused::TooLargeUnpacked),
        ("loop", looping.pack(), "x.xlsx", Refused::SharedTextsLoop),
        (
            "text not there",
            missing_text.pack(),
            "x.xlsx",
            Refused::SharedTextsLoop,
        ),
        (
            "ending",
            b"a,b\n1,2\n".to_vec(),
            "x.xlsx",
            Refused::WrongEnding,
        ),
        (
            "ending csv of zip",
            good.clone(),
            "x.csv",
            Refused::WrongEnding,
        ),
        (
            "old form",
            vec![0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1, 0, 0],
            "x.xls",
            Refused::WrongEnding,
        ),
        (
            "pdf",
            b"%PDF-1.7 ...".to_vec(),
            "x.csv",
            Refused::WrongEnding,
        ),
        ("damaged", damaged.pack(), "x.xlsx", Refused::Damaged),
        ("twice", twice, "x.xlsx", Refused::Damaged),
        (
            "column",
            out_of_range(r#"<row r="1"><c r="XFE1"><v>1</v></c></row>"#),
            "x.xlsx",
            Refused::OutOfRange,
        ),
        (
            "row back",
            out_of_range(
                r#"<row r="5"><c r="A5"><v>1</v></c></row><row r="4"><c r="A4"><v>1</v></c></row>"#,
            ),
            "x.xlsx",
            Refused::OutOfRange,
        ),
        (
            "other row",
            out_of_range(r#"<row r="2"><c r="A3"><v>1</v></c></row>"#),
            "x.xlsx",
            Refused::OutOfRange,
        ),
        (
            "column back",
            out_of_range(r#"<row r="1"><c r="C1"><v>1</v></c><c r="B1"><v>1</v></c></row>"#),
            "x.xlsx",
            Refused::OutOfRange,
        ),
        (
            "too many rows",
            too_many_rows,
            "x.xlsx",
            Refused::TooManyRows,
        ),
        (
            "too many parts",
            many_parts(),
            "x.xlsx",
            Refused::TooMuchInside,
        ),
        (
            "not text",
            vec![0x00, 0x01, 0x02, 0xFF, 0x00],
            "x.csv",
            Refused::NotText,
        ),
        ("empty", b"  \n".to_vec(), "x.csv", Refused::Empty),
        (
            "no rows",
            workbook(&[vec![""]], "A1").pack(),
            "x.xlsx",
            Refused::Empty,
        ),
    ];
    let mut kinds = std::collections::BTreeSet::new();
    for (name, bytes, file, expected) in cases {
        let got = open_with(&bytes, file, &limits).expect_err(name);
        assert_eq!(got, expected, "{name}");
        kinds.insert(format!("{got:?}"));
    }
    // Twelve kinds of file, twelve sentences: each of them was met.
    assert_eq!(kinds.len(), Refused::ALL.len(), "{kinds:?}");
}

#[test]
fn a_zip_that_is_not_a_workbook_is_refused_by_what_it_is() {
    // The root relations lead to a part that is a document, not a workbook.
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default();
    for (name, body) in [
        ("[Content_Types].xml", CONTENT_TYPES),
        (
            "_rels/.rels",
            &ROOT_RELS.replace("xl/workbook.xml", "word/document.xml"),
        ),
        ("word/document.xml", "<document><body/></document>"),
    ] {
        zip.start_file(name, options).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    assert_eq!(
        refused(&zip.finish().unwrap().into_inner(), "x.xlsx"),
        Refused::WrongEnding
    );
    // A zip with nothing of an office file in it.
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file("hello.txt", SimpleFileOptions::default())
        .unwrap();
    zip.write_all(b"hello").unwrap();
    assert_eq!(
        refused(&zip.finish().unwrap().into_inner(), "x.xlsx"),
        Refused::WrongEnding
    );
}

#[test]
fn a_part_with_a_wrong_checksum_is_damaged_and_never_half_read() {
    let mut parts = workbook(&[vec!["Kopi Tiga", "7"]], "A1:B1");
    parts.method = CompressionMethod::Stored;
    let mut bytes = parts.pack();
    // One letter of the text of the sheet is changed: the checksum of the part says no.
    let at = bytes.windows(10).position(|w| w == b"<worksheet").unwrap();
    bytes[at + 1] = b'W';
    assert!(matches!(open(&bytes, "x.xlsx"), Err(Refused::Damaged)));
}

#[test]
fn deep_and_wide_xml_is_refused_or_read_without_running_out_of_stack() {
    let mut p = workbook(&[vec!["a"]], "A1");
    p.sheets[0].1 = format!(
        "<worksheet>{}{}</worksheet>",
        "<a>".repeat(200_000),
        "</a>".repeat(200_000)
    );
    let got = open(&p.pack(), "deep.xlsx");
    assert!(
        matches!(
            got,
            Err(Refused::Empty | Refused::Damaged | Refused::TooLargeUnpacked)
        ),
        "{got:?}"
    );
    let mut p = workbook(&[vec!["a"]], "A1");
    p.sheets[0].1 = format!(
        "<worksheet><sheetData><row r=\"1\"><c r=\"A1\" {} /></row></sheetData></worksheet>",
        (0..20_000)
            .map(|n| format!("a{n}=\"1\" "))
            .collect::<String>()
    );
    // Many attributes: read or refused, in a moment.
    let started = Instant::now();
    let _ = open(&p.pack(), "wide.xlsx");
    assert!(started.elapsed().as_secs() < 5);
}

#[test]
fn a_refusal_holds_nothing_of_the_file() {
    // A refusal is one word of a fixed list: it cannot carry a name, a cell or a path.
    fn is_plain<T: Copy + Eq + std::hash::Hash>() {}
    is_plain::<Refused>();
    // And what is opened is bytes: there is no path to write to, and no function that writes.
    let _: fn(&[u8], &str) -> Result<Book, Refused> = open;
}

#[test]
fn thirteen_thousand_rows_open_in_a_few_seconds() {
    let rows: Vec<Vec<String>> = (1..=13_000)
        .map(|n| {
            vec![
                format!("Order {n}"),
                format!("Item {}", n % 97),
                (n * 1_000).to_string(),
                "Selesai".into(),
                format!("2027-03-{:02}", n % 28 + 1),
                "Jakarta".into(),
            ]
        })
        .collect();
    let view: Vec<Vec<&str>> = rows
        .iter()
        .map(|r| r.iter().map(String::as_str).collect())
        .collect();
    let bytes = workbook(&view, "A1:F13000").pack();
    let started = Instant::now();
    let book = open(&bytes, "orders.xlsx").unwrap();
    let took = started.elapsed();
    println!(
        "13,000 rows: {} bytes packed, {} unpacked, read in {took:?}",
        bytes.len(),
        book.bytes
    );
    assert_eq!(book.rows, 13_000);
    assert_eq!(book.sheets[0].rows[12_999].cells[0].text, "Order 13000");
    assert!(took.as_secs_f32() < 5.0, "{took:?}");
}

/// The big ones are for GitHub (`CI` is set there): a file of 100,001 rows, and one that unpacks
/// to 300 MB from a few hundred kilobytes.
#[test]
fn the_real_limits_hold_on_big_files() {
    if std::env::var_os("CI").is_none() {
        eprintln!("skipped here: set CI=1 to run the files of 100,001 rows and 300 MB");
        return;
    }
    let mut sheet = String::from("<worksheet><sheetData>");
    for n in 1..=100_001u32 {
        sheet.push_str(&format!(
            "<row r=\"{n}\"><c r=\"A{n}\"><v>{n}</v></c></row>"
        ));
    }
    sheet.push_str("</sheetData></worksheet>");
    let rows = Parts::new().sheet("S", sheet).pack();
    assert_eq!(refused(&rows, "rows.xlsx"), Refused::TooManyRows);

    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let packed = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .compression_level(Some(1));
    zip.start_file("[Content_Types].xml", packed).unwrap();
    zip.write_all(CONTENT_TYPES.as_bytes()).unwrap();
    zip.start_file("_rels/.rels", packed).unwrap();
    zip.write_all(ROOT_RELS.as_bytes()).unwrap();
    zip.start_file("xl/workbook.xml", packed).unwrap();
    zip.write_all(br#"<workbook xmlns:r="x"><sheets><sheet name="S" sheetId="1" r:id="r1"/></sheets></workbook>"#).unwrap();
    zip.start_file("xl/_rels/workbook.xml.rels", packed)
        .unwrap();
    zip.write_all(br#"<Relationships><Relationship Id="r1" Type="http://x/worksheet" Target="s.xml"/></Relationships>"#).unwrap();
    zip.start_file("xl/s.xml", packed).unwrap();
    zip.write_all(b"<worksheet><sheetData>").unwrap();
    let chunk = vec![b' '; 1 << 20];
    for _ in 0..300 {
        zip.write_all(&chunk).unwrap();
    }
    zip.write_all(b"</sheetData></worksheet>").unwrap();
    let bomb = zip.finish().unwrap().into_inner();
    assert!(bomb.len() < 1_000_000, "{}", bomb.len());
    assert_eq!(refused(&bomb, "bomb.xlsx"), Refused::TooLargeUnpacked);
}
