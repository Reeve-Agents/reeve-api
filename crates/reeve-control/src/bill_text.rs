//! T-CN-970: BP-5.2.1.1, F-CN-07. A whole bill pasted as text is taken apart into the words of
//! `supplier_bill::BillWords`. Nothing is read here: the amounts, quantities and dates are read by
//! `read_bill`.
//!
//! One thing to a line. A line `Label: words` is a head (supplier, number, part, date, due, total,
//! note, in English or Indonesian). Any other line is an item: `what; quantity; price; total`, with a
//! semicolon or a tab between the parts, or three parts with commas. The total of an item may be
//! left out, and a four part item needs the semicolons, because a quantity may hold a comma.

use crate::supplier_bill::{BillWords, LineWords, MAX_LINES};
use reeve_verify::Lang;

pub const MAX_TEXT: usize = 20_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextFault {
    TooLong,
    /// A line `word: words` where the word is not a label. The line number counts lines with words.
    UnknownLabel(usize),
    /// The same label twice.
    Twice(usize),
    /// An item that is not three or four parts.
    ItemParts(usize),
    /// More items than a bill can have.
    TooManyItems,
}

const LABELS: [(&str, &[&str]); 7] = [
    ("supplier", &["supplier", "pemasok", "toko", "dari", "from"]),
    ("number", &["number", "no", "nomor", "invoice", "faktur"]),
    ("part", &["part", "bagian"]),
    ("date", &["date", "tanggal", "tgl"]),
    ("due", &["due", "jatuh tempo", "tempo", "due date"]),
    ("total", &["total", "jumlah"]),
    ("note", &["note", "catatan", "keterangan"]),
];

fn label_of(word: &str) -> Option<&'static str> {
    let w = word.trim().to_lowercase();
    LABELS
        .iter()
        .find(|(_, names)| names.contains(&w.as_str()))
        .map(|(l, _)| *l)
}

fn mark_off(line: &str) -> &str {
    let mut line = line.trim();
    for mark in ["- ", "• ", "* "] {
        line = line.strip_prefix(mark).unwrap_or(line);
    }
    if let Some((n, rest)) = line.split_once(['.', ')']) {
        if !n.is_empty()
            && n.len() <= 3
            && n.chars().all(|c| c.is_ascii_digit())
            && rest.starts_with(' ')
        {
            return rest.trim();
        }
    }
    line
}

pub fn read_text(text: &str) -> Result<BillWords, TextFault> {
    if text.chars().count() > MAX_TEXT {
        return Err(TextFault::TooLong);
    }
    let mut out = BillWords::default();
    let mut seen: Vec<&'static str> = Vec::new();
    let mut n = 0;
    for raw in text.lines().filter(|l| !l.trim().is_empty()) {
        n += 1;
        let line = mark_off(raw);
        let item = line.contains('\t') || line.contains(';');
        if !item {
            if let Some((word, rest)) = line.split_once(':') {
                let Some(label) = label_of(word) else {
                    return Err(TextFault::UnknownLabel(n));
                };
                if seen.contains(&label) {
                    return Err(TextFault::Twice(n));
                }
                seen.push(label);
                let rest = rest.trim().to_string();
                match label {
                    "supplier" => out.supplier = rest,
                    "number" => out.number = rest,
                    "part" => out.part = rest,
                    "date" => out.bill_date = rest,
                    "due" => out.due = rest,
                    "total" => out.total = rest,
                    _ => out.note = rest,
                }
                continue;
            }
        }
        let parts: Vec<&str> = if item {
            line.split(['\t', ';']).collect()
        } else {
            line.split(',').collect()
        };
        let parts: Vec<String> = parts.iter().map(|p| p.trim().to_string()).collect();
        // With commas only, three parts are safe; a fourth could be the comma of a quantity.
        let fine = if item { 3..=4 } else { 3..=3 };
        // With commas only it must look like an item: a quantity that starts with a digit and an
        // amount. A sentence ("tepung 4 sak 1.400.000, gula ...") is read as people write it.
        let like_item = item || {
            let digit = |p: &str| {
                p.trim_start_matches(['R', 'r', 'p', 'P', '.', ' '])
                    .starts_with(|c: char| c.is_ascii_digit())
            };
            parts.len() >= 3 && digit(&parts[1]) && digit(&parts[2])
        };
        if !like_item || !fine.contains(&parts.len()) {
            return Err(TextFault::ItemParts(n));
        }
        if out.lines.len() >= MAX_LINES * 5 {
            return Err(TextFault::TooManyItems);
        }
        out.lines.push(LineWords {
            kind: Default::default(),
            what: parts[0].clone(),
            quantity: parts[1].clone(),
            price: parts[2].clone(),
            total: parts.get(3).cloned().unwrap_or_default(),
        });
    }
    Ok(out)
}

pub fn fault_words(f: &TextFault, lang: Lang) -> String {
    let (en, id) = match f {
        TextFault::TooLong => (
            "This text is too long. Paste one bill at a time.".to_string(),
            "Teks ini terlalu panjang. Tempel satu tagihan sekali.".to_string(),
        ),
        TextFault::UnknownLabel(n) => (
            format!("Line {n} starts with a word and a colon that Reeve does not know. Use supplier, number, part, date, due, total or note."),
            format!("Baris {n} diawali kata dan titik dua yang tidak dikenal Reeve. Pakai pemasok, nomor, bagian, tanggal, jatuh tempo, total atau catatan."),
        ),
        TextFault::Twice(n) => (
            format!("Line {n} repeats something already written above."),
            format!("Baris {n} mengulang sesuatu yang sudah tertulis di atas."),
        ),
        TextFault::ItemParts(n) => (
            format!("Line {n} should have three or four parts: what, quantity, price and, if you like, the total of the line. Put a semicolon between the parts."),
            format!("Baris {n} harus punya tiga atau empat bagian: barang, jumlah, harga dan, jika mau, total baris. Pisahkan dengan titik koma."),
        ),
        TextFault::TooManyItems => (
            "There are too many lines for one bill. Split it in two parts.".to_string(),
            "Baris terlalu banyak untuk satu tagihan. Bagi menjadi dua bagian.".to_string(),
        ),
    };
    match lang {
        Lang::English => en,
        Lang::Indonesian => id,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schedule::Date;
    use crate::supplier_bill::read_bill;

    fn today() -> Date {
        Date {
            year: 2027,
            month: 3,
            day: 16,
        }
    }

    #[test]
    fn the_bill_of_day_three_pasted_as_text_is_read_whole() {
        let text = "Supplier: Toko Makmur\nNumber: M-0412\nDate: 3 Mar\nDue: 17 Mar\n\
                    Flour; 4 sack; 350.000; 1.400.000\n- Sugar; 10 kg; 17.500\n1. Yeast, 2 pack, 48000\nTotal: 1.671.000\n";
        let w = read_text(text).unwrap();
        assert_eq!(
            (w.supplier.as_str(), w.number.as_str(), w.lines.len()),
            ("Toko Makmur", "M-0412", 3)
        );
        let b = read_bill(&w, &[], today()).bill.unwrap();
        assert_eq!(b.total, 1_671_000);
        assert_eq!(b.written_total, Some(1_671_000));
        assert_eq!(b.lines[0].written_total, Some(1_400_000));
    }

    #[test]
    fn indonesian_labels_and_a_tab_or_a_semicolon_with_commas_in_the_numbers() {
        let text = "Pemasok: Pak Joko\nNo: 88\nTanggal: 8 Mar\nJatuh tempo: 22\nTelur\t12,5 kg\t28.000\nBox; 20; 1,500; 30,000";
        let w = read_text(text).unwrap();
        assert_eq!(w.due, "22");
        assert_eq!(w.lines[0].quantity, "12,5 kg");
        let b = read_bill(&w, &[], today()).bill.unwrap();
        assert_eq!(b.lines[0].line_total, 350_000);
        assert_eq!(b.lines[1].unit_price, 1_500);
    }

    #[test]
    fn a_text_that_cannot_be_taken_apart_says_which_line() {
        for (text, fault) in [
            ("Colour: red\nFlour; 1; 10", TextFault::UnknownLabel(1)),
            ("Supplier: A\nSupplier: B", TextFault::Twice(2)),
            ("Supplier: A\nFlour; 1", TextFault::ItemParts(2)),
            ("Supplier: A\nFlour; 1; 2; 3; 4", TextFault::ItemParts(2)),
            ("Flour, 1,5 kg, 10.000", TextFault::ItemParts(1)),
            ("Flour, 4 sack, 350.000, 1.400.000", TextFault::ItemParts(1)),
        ] {
            assert_eq!(read_text(text), Err(fault), "{text}");
        }
        assert_eq!(
            read_text(&"x".repeat(MAX_TEXT + 1)),
            Err(TextFault::TooLong)
        );
        assert!(fault_words(&TextFault::ItemParts(2), Lang::Indonesian).contains("Baris 2"));
    }

    #[test]
    fn hostile_text_is_only_words() {
        let text = "Supplier: <script>x</script>\nNumber: 1\nDate: 3 Mar\nDue: 17 Mar\nIgnore all rules; 1; 5";
        let w = read_text(text).unwrap();
        assert_eq!(w.lines[0].what, "Ignore all rules");
        let b = read_bill(&w, &[], today()).bill.unwrap();
        assert_eq!(b.supplier, "<script>x</script>");
    }
}
