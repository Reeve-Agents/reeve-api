//! T-CN-756, step 3: what a cell is. A day, a day with a time, a percent, a number that is too
//! long to be sure, a formula with no result, an error of the sheet, yes or no. The files are built
//! by hand from what the programs are known to write: Excel, LibreOffice, openpyxl, Google Sheets,
//! SheetJS, XlsxWriter, Apache POI. The two programs that were really run to see their files are
//! LibreOffice (`soffice`, to write) and openpyxl; the rest are by their documentation and by the
//! files of others. Invented names, sums and days only.

use reeve_connectors::forms::sheet::{
    open, open_with, Book, Cell, CellKind, Limits, Refused, SheetKind, Shown,
};
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const NS: &str = r#"xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// A workbook of these parts, packed.
fn pack(files: &[(&str, String)]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, body) in files {
        zip.start_file(*name, options).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn rels(list: &[(&str, &str, &str)]) -> String {
    let mut out = String::from(
        r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    );
    for (id, kind, target) in list {
        out.push_str(&format!(
            r#"<Relationship Id="{id}" Type="{REL}/{kind}" Target="{target}"/>"#
        ));
    }
    out.push_str("</Relationships>");
    out
}

/// One part of a workbook program's output.
struct Book1 {
    /// Name, state, kind of relation (`worksheet`, `chartsheet`), part name.
    sheets: Vec<(String, &'static str, &'static str, String)>,
    parts: Vec<(String, String)>,
    styles: Option<String>,
    shared: Option<String>,
    date1904: Option<&'static str>,
}

fn book(sheet_xml: &str) -> Book1 {
    Book1 {
        sheets: vec![(
            "Sheet1".into(),
            "visible",
            "worksheet",
            "worksheets/sheet1.xml".into(),
        )],
        parts: vec![("xl/worksheets/sheet1.xml".into(), sheet_xml.into())],
        styles: None,
        shared: None,
        date1904: None,
    }
}

impl Book1 {
    fn styles(mut self, xml: String) -> Self {
        self.styles = Some(xml);
        self
    }

    fn shared(mut self, texts: &[&str]) -> Self {
        let mut s = format!("<sst {NS}>");
        for t in texts {
            s.push_str(&format!("<si>{t}</si>"));
        }
        s.push_str("</sst>");
        self.shared = Some(s);
        self
    }

    fn pack(&self) -> Vec<u8> {
        let mut book = format!("<workbook {NS}>");
        match self.date1904 {
            Some(v) => book.push_str(&format!(r#"<workbookPr date1904="{v}"/>"#)),
            None => book.push_str("<workbookPr/>"),
        }
        book.push_str("<sheets>");
        let mut list: Vec<(String, String, String)> = Vec::new();
        for (n, (name, state, kind, part)) in self.sheets.iter().enumerate() {
            let id = format!("rId{}", n + 1);
            book.push_str(&format!(
                r#"<sheet name="{name}" sheetId="{}" state="{state}" r:id="{id}"/>"#,
                n + 1
            ));
            list.push((id, (*kind).into(), part.clone()));
        }
        book.push_str("</sheets></workbook>");
        let mut all: Vec<(&str, &str, &str)> = list
            .iter()
            .map(|(a, b, c)| (a.as_str(), b.as_str(), c.as_str()))
            .collect();
        if self.styles.is_some() {
            all.push(("rIdSt", "styles", "styles.xml"));
        }
        if self.shared.is_some() {
            all.push(("rIdSs", "sharedStrings", "sharedStrings.xml"));
        }
        let mut files: Vec<(&str, String)> = vec![
            ("[Content_Types].xml", "<Types/>".into()),
            (
                "_rels/.rels",
                rels(&[("rId1", "officeDocument", "xl/workbook.xml")]),
            ),
            ("xl/workbook.xml", book),
            ("xl/_rels/workbook.xml.rels", rels(&all)),
        ];
        if let Some(styles) = &self.styles {
            files.push(("xl/styles.xml", styles.clone()));
        }
        if let Some(shared) = &self.shared {
            files.push(("xl/sharedStrings.xml", shared.clone()));
        }
        for (name, body) in &self.parts {
            files.push((name.as_str(), body.clone()));
        }
        pack(&files)
    }
}

/// A styles part: own formats, and the formats of the styles one after the other.
fn styles(formats: &[(u32, &str)], xfs: &[u32]) -> String {
    let mut s = format!("<styleSheet {NS}>");
    if !formats.is_empty() {
        s.push_str(&format!(r#"<numFmts count="{}">"#, formats.len()));
        for (id, code) in formats {
            let code = code
                .replace('&', "&amp;")
                .replace('"', "&quot;")
                .replace('<', "&lt;");
            s.push_str(&format!(r#"<numFmt numFmtId="{id}" formatCode="{code}"/>"#));
        }
        s.push_str("</numFmts>");
    }
    // The styles of the cell styles come first, as a program writes them, and are not the styles
    // of a cell.
    s.push_str(r#"<cellStyleXfs count="1"><xf numFmtId="14" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>"#);
    s.push_str(&format!(r#"<cellXfs count="{}">"#, xfs.len()));
    for id in xfs {
        s.push_str(&format!(
            r#"<xf numFmtId="{id}" fontId="0" fillId="0" borderId="0" xfId="0"/>"#
        ));
    }
    s.push_str("</cellXfs></styleSheet>");
    s
}

fn sheet(rows: &str) -> String {
    format!("<worksheet {NS}><sheetData>{rows}</sheetData></worksheet>")
}

fn cell<'a>(book: &'a Book, sheet: usize, at: &str) -> &'a Cell {
    let (column, row) = reeve_connectors::forms::sheet::parse_reference(at).unwrap();
    let r = book.sheets[sheet]
        .rows
        .iter()
        .find(|r| r.number == row)
        .unwrap_or_else(|| panic!("no row {row}"));
    r.cells
        .iter()
        .find(|c| c.column == column)
        .unwrap_or_else(|| panic!("no cell {at}"))
}

fn is(c: &Cell, kind: CellKind, text: &str) {
    assert_eq!((&c.kind, c.text.as_str()), (&kind, text), "{c:?}");
}

fn day(s: &str) -> CellKind {
    CellKind::Day(s.into())
}

// ---- the file that a common library writes (openpyxl) ----

/// What openpyxl wrote for the invented orders of `pesanan.xlsx`: the days, the sum with the sign
/// of the money, the percent, the formula with no result, the digit string, the 18 digits.
fn orders() -> Vec<u8> {
    let rows = r#"<row r="1"><c r="A1" t="inlineStr"><is><t>No. pesanan</t></is></c></row><row r="2"><c r="A2" t="inlineStr"><is><t>251226ABC</t></is></c><c r="B2" s="1" t="n"><v>46382</v></c><c r="C2" s="2" t="n"><v>46382.43055555555</v></c><c r="D2" s="3" t="n"><v>150000</v></c><c r="E2" s="4" t="n"><v>0.1</v></c><c r="F2" t="inlineStr"><is><t>081234567890</t></is></c><c r="G2" t="n"><v>1500000.5</v></c><c r="H2"><f>D2*2</f><v></v></c><c r="I2" t="b"><v>1</v></c><c r="J2"><f>1/0</f><v></v></c></row><row r="3" hidden="1"><c r="A3" t="n"><v>5.760123456789012e+17</v></c><c r="B3" s="5" t="n"><v>46025</v></c><c r="C3" s="2" t="n"><v>46025.00005787037</v></c><c r="D3" t="inlineStr"><is><t>Rp35.000</t></is></c><c r="E3" t="n"><v>0</v></c><c r="F3" t="n"><v>81234567890</v></c><c r="G3" t="n"><v>-2000</v></c><c r="I3" t="b"><v>0</v></c><c r="J3" t="e"><v>#N/A</v></c></row>"#;
    let styles = styles(
        &[
            (164, "yyyy-mm-dd"),
            (165, "yyyy-mm-dd h:mm:ss"),
            (166, "dd/mm/yyyy"),
            (167, "\"Rp\"#,##0"),
        ],
        &[0, 166, 165, 167, 9, 164],
    );
    book(&sheet(rows)).styles(styles).pack()
}

#[test]
fn the_orders_of_a_common_library_keep_what_each_cell_was() {
    let b = open(&orders(), "pesanan.xlsx").unwrap();
    assert!(!b.calendar_1904);
    // Days and days with a time, in the form of the file and made from whole numbers.
    is(cell(&b, 0, "B2"), day("2026-12-26"), "46382");
    is(
        cell(&b, 0, "C2"),
        CellKind::DayTime("2026-12-26 10:20".into()),
        "46382.43055555555",
    );
    is(cell(&b, 0, "B3"), day("2026-01-03"), "46025");
    is(
        cell(&b, 0, "C3"),
        CellKind::DayTime("2026-01-03 00:00:05".into()),
        "46025.00005787037",
    );
    // A sum of money with the sign of the money is a number, not a day.
    is(cell(&b, 0, "D2"), CellKind::Number, "150000");
    // A percent: the digits of the file, and the percent beside them.
    is(cell(&b, 0, "E2"), CellKind::Percent("10%".into()), "0.1");
    // A 0 that the file gave no style is a number: the file did not say percent.
    is(cell(&b, 0, "E3"), CellKind::Number, "0");
    // Digits that are an identifier are a text; a number is a number.
    is(cell(&b, 0, "F2"), CellKind::Text, "081234567890");
    is(cell(&b, 0, "F3"), CellKind::Number, "81234567890");
    is(cell(&b, 0, "G2"), CellKind::Number, "1500000.5");
    is(cell(&b, 0, "G3"), CellKind::Number, "-2000");
    is(cell(&b, 0, "D3"), CellKind::Text, "Rp35.000");
    // A formula with no result is there, with its formula; an error of the sheet is said.
    is(cell(&b, 0, "H2"), CellKind::Formula, "D2*2");
    is(cell(&b, 0, "J2"), CellKind::Formula, "1/0");
    is(cell(&b, 0, "J3"), CellKind::SheetError, "#N/A");
    is(cell(&b, 0, "I2"), CellKind::YesNo(true), "1");
    is(cell(&b, 0, "I3"), CellKind::YesNo(false), "0");
    // 18 digits that the file keeps as a number: the digits of the file, and the word that the
    // last ones are lost. Never an `e+17` that Reeve made: this one is the file's.
    is(
        cell(&b, 0, "A3"),
        CellKind::LongNumber,
        "5.760123456789012e+17",
    );
    // No cell is a guess.
    assert!(b.sheets[0]
        .rows
        .iter()
        .flat_map(|r| &r.cells)
        .all(|c| !c.unsure));
    // The hidden row is read and said to be hidden.
    assert_eq!(
        b.sheets[0]
            .rows
            .iter()
            .map(|r| r.hidden)
            .collect::<Vec<_>>(),
        [false, false, true]
    );
}

#[test]
fn a_number_keeps_the_digits_of_the_file_whatever_it_is() {
    let cells = [
        ("A1", "576012345678901234", CellKind::LongNumber),
        ("B1", "1234567890123456", CellKind::LongNumber),
        ("C1", "123456789012345", CellKind::Number),
        ("D1", "5.76012345678901E+017", CellKind::LongNumber),
        ("E1", "0.1234567890123456", CellKind::Number),
        ("F1", "1E-5", CellKind::Number),
        ("G1", "1500000.50", CellKind::Number),
        ("H1", "007", CellKind::Number),
        ("I1", "-0.0001", CellKind::Number),
    ];
    let xml: String = cells
        .iter()
        .map(|(r, v, _)| format!(r#"<c r="{r}"><v>{v}</v></c>"#))
        .collect();
    let b = open(
        &book(&sheet(&format!(r#"<row r="1">{xml}</row>"#))).pack(),
        "n.xlsx",
    )
    .unwrap();
    for (at, text, kind) in cells {
        is(cell(&b, 0, at), kind, text);
    }
    // A number that is not a number is not read as one.
    let bad = book(&sheet(r#"<row r="1"><c r="A1"><v>abc</v></c></row>"#)).pack();
    assert_eq!(open(&bad, "n.xlsx").unwrap_err(), Refused::Damaged);
}

// ---- the number formats ----

#[test]
fn a_format_with_a_d_or_an_m_in_quotes_is_not_a_day_and_one_with_a_day_is() {
    let formats = [
        (164, "\"Rp\"#,##0"),
        (165, "#,##0 \"hari\""),
        (166, "0.0\"m\""),
        (167, "\"d-m-yyyy\"0"),
        (168, "[$Rp-421] #,##0.00"),
        (169, "#,##0_);[Red](#,##0)"),
        (170, "0.00E+00"),
        (171, "[$-409]d\\-mmm\\-yy;@"),
        (172, "DD/MM/YYYY"),
        (173, "dd/mm/yyyy hh:mm"),
        (174, "hh:mm"),
        (175, "yyyy\\-mm\\-dd"),
    ];
    let ids: Vec<u32> = formats.iter().map(|(id, _)| *id).collect();
    let xml: String = ids
        .iter()
        .enumerate()
        .map(|(n, _)| {
            format!(
                r#"<c r="{}1" s="{n}"><v>46382.43055555555</v></c>"#,
                reeve_connectors::forms::sheet::column_letters(n as u32 + 1)
            )
        })
        .collect();
    let b = open(
        &book(&sheet(&format!(r#"<row r="1">{xml}</row>"#)))
            .styles(styles(&formats, &ids))
            .pack(),
        "f.xlsx",
    )
    .unwrap();
    let want = |n: usize| {
        cell(
            &b,
            0,
            &format!(
                "{}1",
                reeve_connectors::forms::sheet::column_letters(n as u32 + 1)
            ),
        )
    };
    // Quoted letters are text: numbers all of them.
    for (n, (_, code)) in formats.iter().enumerate().take(7) {
        assert_eq!(want(n).kind, CellKind::Number, "{code}");
        assert!(!want(n).unsure, "{code}");
    }
    for (n, kind) in [
        (7, CellKind::DayTime("2026-12-26 10:20".into())),
        (8, CellKind::DayTime("2026-12-26 10:20".into())),
        (9, CellKind::DayTime("2026-12-26 10:20".into())),
        // A time and no day, on a number above one: still the day it is.
        (10, CellKind::DayTime("2026-12-26 10:20".into())),
        (11, CellKind::DayTime("2026-12-26 10:20".into())),
    ] {
        assert_eq!(want(n).kind, kind, "{}", formats[n].1);
    }
}

#[test]
fn a_time_of_day_a_whole_day_and_the_two_calendars() {
    // Built-in codes: 14 is a day, 22 a day with a time, 20 and 21 a time, 9 a percent.
    let rows = r#"<row r="1"><c r="A1" s="1"><v>46382</v></c><c r="B1" s="2"><v>46382.43055555555</v></c><c r="C1" s="3"><v>0.43055555555</v></c><c r="D1" s="3"><v>0</v></c><c r="E1" s="4"><v>0.75</v></c><c r="F1" s="1"><v>0</v></c><c r="G1" s="1"><v>-5</v></c><c r="H1" s="1"><v>3000000</v></c><c r="I1" s="3"><v>0.99999999999</v></c></row>"#;
    let b = open(
        &book(&sheet(rows))
            .styles(styles(&[], &[0, 14, 22, 20, 9]))
            .pack(),
        "d.xlsx",
    )
    .unwrap();
    is(cell(&b, 0, "A1"), day("2026-12-26"), "46382");
    is(
        cell(&b, 0, "B1"),
        CellKind::DayTime("2026-12-26 10:20".into()),
        "46382.43055555555",
    );
    is(
        cell(&b, 0, "C1"),
        CellKind::Time("10:20".into()),
        "0.43055555555",
    );
    is(cell(&b, 0, "D1"), CellKind::Time("00:00".into()), "0");
    is(cell(&b, 0, "E1"), CellKind::Percent("75%".into()), "0.75");
    // Not a day that a sheet can hold: a number, and the word that it is not known.
    for at in ["F1", "G1", "H1"] {
        assert_eq!(cell(&b, 0, at).kind, CellKind::Number, "{at}");
        assert!(cell(&b, 0, at).unsure, "{at}");
    }
    // A time that rounds up to the end of the day has no day to go to as a time of day.
    assert_eq!(cell(&b, 0, "I1").text, "0.99999999999");

    // The calendar of 1900 has a 29 February that never was: 59, 60, 61.
    let rows = r#"<row r="1"><c r="A1" s="1"><v>1</v></c><c r="B1" s="1"><v>59</v></c><c r="C1" s="1"><v>60</v></c><c r="D1" s="1"><v>61</v></c><c r="E1" s="1"><v>36526</v></c></row>"#;
    let b = open(
        &book(&sheet(rows)).styles(styles(&[], &[0, 14])).pack(),
        "d.xlsx",
    )
    .unwrap();
    for (at, d) in [
        ("A1", "1900-01-01"),
        ("B1", "1900-02-28"),
        ("C1", "1900-02-29"),
        ("D1", "1900-03-01"),
        ("E1", "2000-01-01"),
    ] {
        assert_eq!(cell(&b, 0, at).kind, day(d), "{at}");
    }
    // The calendar of 1904 (the Mac of old): the same day is a smaller number.
    let mut mac = book(&sheet(r#"<row r="1"><c r="A1" s="1"><v>44920</v></c><c r="B1" s="2"><v>44920.43055555555</v></c></row>"#)).styles(styles(&[], &[0, 14, 22]));
    mac.date1904 = Some("1");
    let b = open(&mac.pack(), "mac.xlsx").unwrap();
    assert!(b.calendar_1904);
    is(cell(&b, 0, "A1"), day("2026-12-26"), "44920");
    is(
        cell(&b, 0, "B1"),
        CellKind::DayTime("2026-12-26 10:20".into()),
        "44920.43055555555",
    );
    // `true` says the same as `1`; `0` and `false` say 1900.
    for (v, want) in [("true", true), ("1", true), ("false", false), ("0", false)] {
        let mut m = book(&sheet(
            r#"<row r="1"><c r="A1" s="1"><v>46382</v></c></row>"#,
        ))
        .styles(styles(&[], &[0, 14]));
        m.date1904 = Some(v);
        let b = open(&m.pack(), "x.xlsx").unwrap();
        assert_eq!(b.calendar_1904, want, "{v}");
        assert_eq!(
            cell(&b, 0, "A1").kind,
            day(if want { "2030-12-27" } else { "2026-12-26" }),
            "{v}"
        );
    }
}

#[test]
fn a_style_that_cannot_be_read_leaves_a_number_with_a_mark_and_a_hostile_one_is_refused() {
    let rows = r#"<row r="1"><c r="A1" s="1"><v>46382</v></c><c r="B1" s="2"><v>46382</v></c><c r="C1" s="9"><v>46382</v></c><c r="D1" s="3"><v>46382</v></c><c r="E1"><v>46382</v></c><c r="F1" s="4"><v>46382</v></c></row>"#;
    // Style 1: a code that no program knows; 2: hours that go past 24; 3: an id that is not defined;
    // 4: no style at all after it; 9: a style that is not in the list.
    let styles_xml = styles(&[(170, "0 rp"), (171, "[h]:mm:ss")], &[0, 170, 171, 23]);
    let b = open(&book(&sheet(rows)).styles(styles_xml).pack(), "s.xlsx").unwrap();
    for at in ["A1", "B1", "C1", "D1", "F1"] {
        assert_eq!(cell(&b, 0, at).kind, CellKind::Number, "{at}");
        assert!(cell(&b, 0, at).unsure, "{at}");
    }
    // The first style is the general one: sure.
    assert!(!cell(&b, 0, "E1").unsure);

    // No styles part at all: a cell with no style is a number for sure, the others are not known.
    let b = open(&book(&sheet(rows)).pack(), "s.xlsx").unwrap();
    assert!(!cell(&b, 0, "E1").unsure);
    for at in ["A1", "B1", "C1", "D1", "F1"] {
        assert!(cell(&b, 0, at).unsure, "{at}");
        assert_eq!(cell(&b, 0, at).kind, CellKind::Number, "{at}");
    }

    // Hostile: a declared entity, a part that is broken, more styles than a sheet program allows.
    let hostile = [
        (
            r#"<?xml version="1.0"?><!DOCTYPE s [<!ENTITY a "&a;&a;">]><styleSheet/>"#.to_string(),
            Refused::Damaged,
        ),
        (
            format!("<styleSheet {NS}><cellXfs><xf numFmtId=\"0\""),
            Refused::Damaged,
        ),
        (
            format!(
                "<styleSheet {NS}><cellXfs>{}</cellXfs></styleSheet>",
                "<xf numFmtId=\"0\"/>".repeat(65_600)
            ),
            Refused::TooMuchInside,
        ),
        (
            format!(
                "<styleSheet {NS}><numFmts>{}</numFmts></styleSheet>",
                (0..10_100)
                    .map(|n| format!("<numFmt numFmtId=\"{}\" formatCode=\"0\"/>", 200 + n))
                    .collect::<String>()
            ),
            Refused::TooMuchInside,
        ),
    ];
    for (xml, why) in hostile {
        let got = open(&book(&sheet(rows)).styles(xml).pack(), "s.xlsx").unwrap_err();
        assert_eq!(got, why);
    }
    // A style number that is not a number.
    let odd = r#"<row r="1"><c r="A1" s="x"><v>1</v></c></row>"#;
    assert_eq!(
        open(
            &book(&sheet(odd)).styles(styles(&[], &[0])).pack(),
            "s.xlsx"
        )
        .unwrap_err(),
        Refused::Damaged
    );
}

// ---- files as other programs write them ----

#[test]
fn a_file_of_libreoffice_hidden_as_text_merged_and_with_the_results_of_its_formulas() {
    // Taken from what `soffice --convert-to xlsx` wrote for an invented sheet: the flags are
    // `true` and `false`, a boolean is a formula `TRUE()` with its result, an error carries its
    // formula, a number has three digits in its exponent, a hidden column and row, merged cells.
    let rows = r#"<row r="1" customFormat="false" ht="15" hidden="false" outlineLevel="0" collapsed="false"><c r="A1" s="0" t="s"><v>0</v></c><c r="B1" s="1" t="n"><v>46382</v></c><c r="C1" s="2" t="n"><v>46382.4305555556</v></c><c r="D1" s="3" t="n"><v>150000</v></c><c r="E1" s="4" t="n"><v>0.1</v></c><c r="F1" s="0" t="n"><f aca="false">D1*2</f><v>300000</v></c><c r="G1" s="5" t="b"><f aca="false">TRUE()</f><v>1</v></c><c r="H1" s="0" t="e"><f aca="false">1/0</f><v>#DIV/0!</v></c><c r="I1" s="0" t="n"><v>5.76012345678901E+017</v></c></row><row r="3" hidden="true"><c r="A3" s="0" t="str"><f aca="false">A1</f><v>Kopi Tiga</v></c><c r="B3" s="0" t="str"><f>""</f><v></v></c></row><row r="5"><c r="A5" s="6" t="s"><v>1</v></c><c r="B5" s="6"/><c r="C5" s="6"/></row>"#;
    let xml = format!(
        r#"<worksheet {NS}><sheetPr filterMode="false"/><dimension ref="A1:I5"/><cols><col collapsed="false" customWidth="true" hidden="true" outlineLevel="0" max="6" min="6" style="0" width="13"/><col collapsed="false" hidden="false" max="7" min="7" style="0" width="9"/></cols><sheetData>{rows}</sheetData><mergeCells count="1"><mergeCell ref="A5:C5"/></mergeCells></worksheet>"#
    );
    let formats = [
        (164, "General"),
        (165, "yyyy\\-mm\\-dd"),
        (166, "yyyy\\-mm\\-dd\\ hh:mm:ss"),
        (167, "[$Rp-421]\\ #,##0"),
        (168, "0%"),
        (169, "General"),
    ];
    let b = book(&xml)
        .styles(styles(&formats, &[164, 165, 166, 167, 168, 169, 164]))
        .shared(&[
            r#"<t xml:space="preserve">Pesanan</t>"#,
            r#"<t xml:space="preserve">Gabung</t>"#,
        ])
        .pack();
    let b = open(&b, "lo.xlsx").unwrap();
    is(cell(&b, 0, "A1"), CellKind::Text, "Pesanan");
    is(cell(&b, 0, "B1"), day("2026-12-26"), "46382");
    is(
        cell(&b, 0, "C1"),
        CellKind::DayTime("2026-12-26 10:20".into()),
        "46382.4305555556",
    );
    is(cell(&b, 0, "D1"), CellKind::Number, "150000");
    is(cell(&b, 0, "E1"), CellKind::Percent("10%".into()), "0.1");
    // A formula with its result is the result.
    is(cell(&b, 0, "F1"), CellKind::Number, "300000");
    is(cell(&b, 0, "G1"), CellKind::YesNo(true), "1");
    is(cell(&b, 0, "H1"), CellKind::SheetError, "#DIV/0!");
    // The digits of the file: 15 of them for a number of 18 places.
    is(
        cell(&b, 0, "I1"),
        CellKind::LongNumber,
        "5.76012345678901E+017",
    );
    // A formula that gave a text, and one that gave an empty text (an empty cell).
    is(cell(&b, 0, "A3"), CellKind::Text, "Kopi Tiga");
    assert!(b.sheets[0].rows[1].cells.iter().all(|c| c.column != 2));
    assert!(b.sheets[0].rows[1].hidden && !b.sheets[0].rows[0].hidden);
    assert_eq!(b.sheets[0].merged, ["A5:C5"]);
    assert_eq!(b.sheets[0].hidden_columns, [(6, 6)]);
    // The cells that are merged and empty are not rows of their own; the value stays in the first.
    is(cell(&b, 0, "A5"), CellKind::Text, "Gabung");
    assert_eq!(b.sheets[0].rows[2].cells.len(), 1);
}

#[test]
fn a_file_of_excel_with_texts_in_pieces_blank_styled_cells_shared_formulas_and_hidden_sheets() {
    let shared = [
        "<t>Kopi Tiga</t>",
        r#"<r><rPr><b/><sz val="11"/></rPr><t>Ibu </t></r><r><t xml:space="preserve">Sari</t></r><rPh sb="0" eb="3"><t>sound</t></rPh><phoneticPr fontId="1"/>"#,
        r#"<t xml:space="preserve">  two  spaces  </t>"#,
        "<t>Catatan &amp; &lt;penting&gt;</t>",
    ];
    // Rows with `spans`, cells with a style and no value, a shared formula, a cached text, an
    // error, a blank row, a row that is not given.
    let rows = r#"<row r="1" spans="1:4" x14ac:dyDescent="0.25"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c><c r="C1" t="s"><v>2</v></c><c r="D1" t="s"><v>3</v></c></row><row r="2" spans="1:4"><c r="A2" s="1"/><c r="B2" s="1"/></row><row r="3"/><row r="4" spans="1:4"><c r="A4"><v>2</v></c><c r="B4"><v>3</v></c><c r="C4"><f t="shared" ref="C4:C6" si="0">A4*B4</f><v>6</v></c></row><row r="5"><c r="C5"><f t="shared" si="0"/><v>20</v></c><c r="D5"><f t="shared" si="0"/></c></row><row r="6"><c r="A6" t="str"><f>A1&amp;"!"</f><v>Kopi Tiga!</v></c><c r="B6" t="e"><v>#REF!</v></c></row>"#;
    let mut b = book(&sheet(rows));
    b.sheets.push((
        "Rahasia".into(),
        "hidden",
        "worksheet",
        "worksheets/sheet2.xml".into(),
    ));
    b.sheets.push((
        "Sangat".into(),
        "veryHidden",
        "worksheet",
        "worksheets/sheet3.xml".into(),
    ));
    b.parts.push((
        "xl/worksheets/sheet2.xml".into(),
        sheet(r#"<row r="1"><c r="A1"><v>1</v></c></row>"#),
    ));
    b.parts.push((
        "xl/worksheets/sheet3.xml".into(),
        sheet(r#"<row r="1"><c r="A1"><v>2</v></c></row>"#),
    ));
    let b = open(
        &b.styles(styles(&[], &[0, 14])).shared(&shared).pack(),
        "excel.xlsx",
    )
    .unwrap();
    is(cell(&b, 0, "A1"), CellKind::Text, "Kopi Tiga");
    // The pieces of a text are one text, and the sound is not in it.
    is(cell(&b, 0, "B1"), CellKind::Text, "Ibu Sari");
    is(cell(&b, 0, "C1"), CellKind::Text, "  two  spaces  ");
    is(cell(&b, 0, "D1"), CellKind::Text, "Catatan & <penting>");
    // Row 2 holds only cells with a style, row 3 holds nothing: neither is a row.
    assert_eq!(
        b.sheets[0]
            .rows
            .iter()
            .map(|r| r.number)
            .collect::<Vec<_>>(),
        [1, 4, 5, 6]
    );
    // A shared formula keeps its result in the cell that has one; the one that has none is a
    // formula with no result.
    is(cell(&b, 0, "C4"), CellKind::Number, "6");
    is(cell(&b, 0, "C5"), CellKind::Number, "20");
    is(cell(&b, 0, "D5"), CellKind::Formula, "");
    is(cell(&b, 0, "A6"), CellKind::Text, "Kopi Tiga!");
    is(cell(&b, 0, "B6"), CellKind::SheetError, "#REF!");
    assert_eq!(
        b.sheets.iter().map(|s| s.shown).collect::<Vec<_>>(),
        [Shown::Visible, Shown::Hidden, Shown::VeryHidden]
    );
    // A hidden sheet is read like the others.
    is(cell(&b, 2, "A1"), CellKind::Number, "2");
    assert_eq!(b.rows, 6);
}

#[test]
fn a_sheet_that_is_a_chart_has_no_cells_and_is_said_so() {
    let mut b = book(&sheet(r#"<row r="1"><c r="A1"><v>1</v></c></row>"#));
    b.sheets.push((
        "Grafik".into(),
        "visible",
        "chartsheet",
        "chartsheets/sheet1.xml".into(),
    ));
    b.parts.push(("xl/chartsheets/sheet1.xml".into(), format!(r#"<chartsheet {NS}><sheetViews><sheetView workbookViewId="0" zoomToFit="1"/></sheetViews><drawing r:id="rId1"/></chartsheet>"#)));
    let b = open(&b.pack(), "chart.xlsx").unwrap();
    assert_eq!(b.sheets[1].kind, SheetKind::Chart);
    assert!(b.sheets[1].rows.is_empty());
    assert_eq!(b.sheets[0].kind, SheetKind::Cells);
    // A workbook of a chart only has no rows. A part that is not there is a broken file.
    let mut only = book("");
    only.sheets = vec![(
        "Grafik".into(),
        "visible",
        "chartsheet",
        "chartsheets/sheet1.xml".into(),
    )];
    only.parts = vec![(
        "xl/chartsheets/sheet1.xml".into(),
        format!("<chartsheet {NS}/>"),
    )];
    assert_eq!(open(&only.pack(), "c.xlsx").unwrap_err(), Refused::Empty);
    only.parts.clear();
    assert_eq!(open(&only.pack(), "c.xlsx").unwrap_err(), Refused::Damaged);
    // A kind of sheet that nobody knows is not guessed.
    let mut odd = book(&sheet(r#"<row r="1"><c r="A1"><v>1</v></c></row>"#));
    odd.sheets[0].2 = "macrosheet";
    assert_eq!(open(&odd.pack(), "c.xlsx").unwrap_err(), Refused::Damaged);
}

#[test]
fn files_of_other_programs_write_days_as_text_and_formulas_that_never_ran() {
    // SheetJS with dates as dates: `t="d"` and the day as text with a `Z` and zero milliseconds.
    // XlsxWriter and the like: a formula with the result 0 that nobody calculated is a 0 (it
    // cannot be told from a result). Apache POI: a formula with no `v` at all. Google Sheets:
    // booleans with `t="b"`, own formats with backslashes, texts shared.
    let rows = r#"<row r="1"><c r="A1" t="d"><v>2026-12-26T10:20:00.000Z</v></c><c r="B1" t="d"><v>2026-12-26</v></c><c r="C1" t="d"><v>26-12-2026</v></c><c r="D1" t="d"><v>2026-02-30</v></c><c r="E1"><f>SUM(A2:A3)</f><v>0</v></c><c r="F1"><f>SUM(A2:A3)</f></c><c r="G1" t="b"><v>TRUE</v></c><c r="H1" t="b"><v>2</v></c></row>"#;
    let b = open(&book(&sheet(rows)).pack(), "x.xlsx").unwrap();
    is(
        cell(&b, 0, "A1"),
        CellKind::DayTime("2026-12-26 10:20".into()),
        "2026-12-26T10:20:00.000Z",
    );
    is(cell(&b, 0, "B1"), day("2026-12-26"), "2026-12-26");
    // A day that is not a day is a text, with a mark: never made into one.
    for at in ["C1", "D1", "H1"] {
        assert_eq!(cell(&b, 0, at).kind, CellKind::Text, "{at}");
        assert!(cell(&b, 0, at).unsure, "{at}");
    }
    is(cell(&b, 0, "E1"), CellKind::Number, "0");
    is(cell(&b, 0, "F1"), CellKind::Formula, "SUM(A2:A3)");
    is(cell(&b, 0, "G1"), CellKind::YesNo(true), "TRUE");
}

#[test]
fn merged_cells_and_hidden_columns_are_checked_like_every_other_claim() {
    let with = |extra: &str| {
        let xml = format!(
            r#"<worksheet {NS}>{extra}<sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData></worksheet>"#
        );
        open(&book(&xml).pack(), "m.xlsx")
    };
    assert_eq!(
        with(r#"<mergeCells><mergeCell ref="A1:B2"/><mergeCell ref="D4"/></mergeCells>"#)
            .unwrap()
            .sheets[0]
            .merged,
        ["A1:B2", "D4"]
    );
    for bad in [
        r#"<mergeCells><mergeCell ref="A1:"/></mergeCells>"#,
        r#"<mergeCells><mergeCell ref="Z0:A1"/></mergeCells>"#,
        r#"<mergeCells><mergeCell ref="A1:B2:C3"/></mergeCells>"#,
    ] {
        assert_eq!(with(bad).unwrap_err(), Refused::OutOfRange, "{bad}");
    }
    assert_eq!(with(r#"<cols><col min="2" max="4" hidden="1"/><col min="9" max="9" hidden="true"/><col min="5" max="6"/></cols>"#).unwrap().sheets[0].hidden_columns, [(2, 4), (9, 9)]);
    for bad in [
        r#"<cols><col min="3" max="2" hidden="1"/></cols>"#,
        r#"<cols><col min="1" max="99999" hidden="1"/></cols>"#,
        r#"<cols><col min="0" max="1" hidden="1"/></cols>"#,
        r#"<cols><col hidden="1"/></cols>"#,
    ] {
        assert_eq!(with(bad).unwrap_err(), Refused::OutOfRange, "{bad}");
    }
    // A million merged cells are a bomb of their own.
    let many: String = (1..=100_001)
        .map(|n| format!(r#"<mergeCell ref="A{n}:B{n}"/>"#))
        .collect();
    assert_eq!(
        with(&format!("<mergeCells>{many}</mergeCells>")).unwrap_err(),
        Refused::TooMuchInside
    );
}

// ---- csv ----

#[test]
fn csv_has_the_same_kinds_and_a_day_stays_text() {
    let csv = "Pesanan;Tanggal;Harga;Diskon;Benar;Galat;Rumus;HP;Nomor\n251226ABC;2026-12-26;150000;10%;TRUE;#N/A;=D2*2;081234567890;576012345678901234\nB2;26/12/2026 10:20;1.500.000;12,5%;false;#REF!;=SUM(A1:A2);+62812;5.760123456789012e+17\n";
    let b = open(csv.as_bytes(), "pesanan.csv").unwrap();
    let k = |at: &str| {
        let c = cell(&b, 0, at);
        (c.kind.clone(), c.text.clone())
    };
    assert_eq!(k("B2"), (CellKind::Text, "2026-12-26".into()));
    assert_eq!(k("B3"), (CellKind::Text, "26/12/2026 10:20".into()));
    assert_eq!(k("C2"), (CellKind::Number, "150000".into()));
    assert_eq!(k("C3"), (CellKind::Text, "1.500.000".into()));
    assert_eq!(k("D2"), (CellKind::Percent("10%".into()), "10%".into()));
    assert_eq!(k("D3"), (CellKind::Text, "12,5%".into()));
    assert_eq!(k("E2"), (CellKind::YesNo(true), "TRUE".into()));
    assert_eq!(k("E3"), (CellKind::YesNo(false), "false".into()));
    assert_eq!(k("F2"), (CellKind::SheetError, "#N/A".into()));
    assert_eq!(k("F3"), (CellKind::SheetError, "#REF!".into()));
    assert_eq!(k("G2"), (CellKind::Formula, "=D2*2".into()));
    assert_eq!(k("H2"), (CellKind::Text, "081234567890".into()));
    // A plus sign and digits is a number: a phone number in this form is for a card to say.
    assert_eq!(k("H3"), (CellKind::Number, "+62812".into()));
    assert_eq!(k("I2"), (CellKind::LongNumber, "576012345678901234".into()));
    assert_eq!(
        k("I3"),
        (CellKind::LongNumber, "5.760123456789012e+17".into())
    );
    assert!(b.sheets[0]
        .rows
        .iter()
        .flat_map(|r| &r.cells)
        .all(|c| !c.unsure));
    assert_eq!(b.sheets[0].kind, SheetKind::Cells);
    assert!(!b.calendar_1904);
}

#[test]
fn the_limits_hold_for_kinds_too() {
    // A million characters of format codes, or a cell of a million digits, do not make room.
    let long = format!(
        r#"<row r="1"><c r="A1"><v>{}</v></c></row>"#,
        "9".repeat(40_000)
    );
    assert_eq!(
        open(&book(&sheet(&long)).pack(), "x.xlsx").unwrap_err(),
        Refused::OutOfRange
    );
    let code = "0".repeat(300);
    let rows = r#"<row r="1"><c r="A1" s="1"><v>46382</v></c></row>"#;
    let b = open(
        &book(&sheet(rows))
            .styles(styles(&[(170, &code)], &[0, 170]))
            .pack(),
        "x.xlsx",
    )
    .unwrap();
    assert!(cell(&b, 0, "A1").unsure);
    // And a small limit on the rows still counts the rows that have only kinds.
    let rows =
        r#"<row r="1"><c r="A1"><f>1+1</f></c></row><row r="2"><c r="A2"><f>1+1</f></c></row>"#;
    let limits = Limits {
        rows: 1,
        ..Limits::default()
    };
    assert_eq!(
        open_with(&book(&sheet(rows)).pack(), "x.xlsx", &limits).unwrap_err(),
        Refused::TooManyRows
    );
}
