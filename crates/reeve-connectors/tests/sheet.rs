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
