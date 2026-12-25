//! Measures opening a sheet file (T-CN-756): time and, with `/usr/bin/time -l` (macOS) or
//! `/usr/bin/time -v` (Linux), the largest memory.
//!
//! ```text
//! cargo run --release -p reeve-connectors --example sheet_measure -- make 13000 /tmp/orders.xlsx
//! ... make 100000 /tmp/heavy.xlsx 1000000 20   # a million texts, 26 cells in a row
//! /usr/bin/time -l target/release/examples/sheet_measure read /tmp/orders.xlsx
//! ```
//!
//! `make` writes a workbook of invented orders (a synthetic file for this measure only); `read`
//! reads one and writes nothing. Invented content only.

use reeve_connectors::forms::sheet::open;
use std::io::{Cursor, Write};
use std::time::Instant;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

/// `texts` different shared texts of 16 letters and `columns` cells of them in each row, besides the
/// six cells of an order: the heaviest file that the limits allow is what is measured with them.
fn make(rows: u32, texts: u32, columns: u32) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut put = |name: &str, bytes: &[u8]| {
        zip.start_file(name, options).unwrap();
        zip.write_all(bytes).unwrap();
    };
    put("[Content_Types].xml", b"<Types/>");
    put("_rels/.rels", br#"<Relationships><Relationship Id="r" Type="http://x/officeDocument" Target="xl/workbook.xml"/></Relationships>"#);
    put("xl/workbook.xml", br#"<workbook xmlns:r="x"><sheets><sheet name="Orders" sheetId="1" r:id="s"/></sheets></workbook>"#);
    put("xl/_rels/workbook.xml.rels", br#"<Relationships><Relationship Id="s" Type="http://x/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="t" Type="http://x/sharedStrings" Target="sharedStrings.xml"/></Relationships>"#);
    // 97 different item names, shared; every order has its number, item, amount, state, day, city.
    let mut shared = String::from("<sst>");
    for n in 0..97 {
        shared.push_str(&format!("<si><t>Item {n}</t></si>"));
    }
    shared.push_str("<si><t>Selesai</t></si><si><t>Jakarta</t></si>");
    for n in 0..texts {
        shared.push_str(&format!("<si><t>text-{n:011}</t></si>"));
    }
    shared.push_str("</sst>");
    put("xl/sharedStrings.xml", shared.as_bytes());
    let mut sheet = String::from("<worksheet><sheetData>");
    for n in 1..=rows {
        sheet.push_str(&format!(
            r#"<row r="{n}"><c r="A{n}" t="inlineStr"><is><t>Order {n}</t></is></c><c r="B{n}" t="s"><v>{}</v></c><c r="C{n}"><v>{}</v></c><c r="D{n}" t="s"><v>97</v></c><c r="E{n}"><v>{}</v></c><c r="F{n}" t="s"><v>98</v></c></row>"#,
            n % 97,
            u64::from(n) * 1_000,
            46_000 + n % 28
        ));
        // More cells in the row, before its end.
        if columns > 0 {
            let end = sheet.len() - "</row>".len();
            sheet.truncate(end);
            for c in 0..columns {
                let column = reeve_connectors::forms::sheet::column_letters(7 + c);
                let text = 99 + (n.wrapping_mul(31).wrapping_add(c)) % texts.max(1);
                sheet.push_str(&format!(r#"<c r="{column}{n}" t="s"><v>{text}</v></c>"#));
            }
            sheet.push_str("</row>");
        }
    }
    sheet.push_str("</sheetData></worksheet>");
    put("xl/worksheets/sheet1.xml", sheet.as_bytes());
    zip.finish().unwrap().into_inner()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("make") => {
            let rows: u32 = args[2].parse().unwrap();
            let number = |at: usize| args.get(at).map_or(0, |a| a.parse().unwrap());
            let bytes = make(rows, number(4), number(5));
            std::fs::write(&args[3], &bytes).unwrap();
            println!("{rows} rows, {} bytes packed", bytes.len());
        }
        Some("read") => {
            let bytes = std::fs::read(&args[2]).unwrap();
            let started = Instant::now();
            let book = open(&bytes, &args[2]).unwrap();
            println!(
                "{} rows, {} bytes packed, {} bytes unpacked, read in {:?}",
                book.rows,
                bytes.len(),
                book.bytes,
                started.elapsed()
            );
        }
        // What each cell is, for an invented file: sheet, cell, kind, text. Never for a real file.
        Some("kinds") => {
            let bytes = std::fs::read(&args[2]).unwrap();
            let book = open(&bytes, &args[2]).unwrap();
            println!("calendar 1904: {}", book.calendar_1904);
            for sheet in &book.sheets {
                println!(
                    "sheet {:?} {:?} {:?} merged {:?} hidden columns {:?}",
                    sheet.name, sheet.kind, sheet.shown, sheet.merged, sheet.hidden_columns
                );
                for row in &sheet.rows {
                    for cell in &row.cells {
                        println!(
                            "  {}{} {:?}{} {:?}",
                            if row.hidden { "(hidden row) " } else { "" },
                            cell.reference(&sheet.name, row.number),
                            cell.kind,
                            if cell.unsure { " (not sure)" } else { "" },
                            cell.text
                        );
                    }
                }
            }
        }
        _ => eprintln!("make <rows> <path> [<texts> <more cells>] | read <path> | kinds <path>"),
    }
}
