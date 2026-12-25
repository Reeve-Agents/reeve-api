//! A csv file read to its real end: quoted values with commas and line breaks, the three kinds of
//! line ending, and the delimiter found from the first line. A value that is not closed at the end
//! of the file means the file was cut.

use super::format;
use super::sheet::{
    Book, Cell, Kind, Limits, Refused, Row, Sheet, SheetKind, Shown, MAX_CELL_CHARS, MAX_COLUMNS,
};
use std::borrow::Cow;

/// The row being read, and the rows that are done.
struct Lines<'a> {
    limits: &'a Limits,
    rows: Vec<Row>,
    count: usize,
    counted: usize,
    cells: Vec<Cell>,
    field: String,
    chars: usize,
    column: u32,
    number: u32,
}

impl Lines<'_> {
    /// The end of a value: it is a cell when it has something in it.
    fn end_field(&mut self) -> Result<(), Refused> {
        if !self.field.is_empty() {
            if self.column > MAX_COLUMNS {
                return Err(Refused::OutOfRange);
            }
            let text = std::mem::take(&mut self.field);
            // What a value is comes from its form only: a day stays a text, because which part of
            // it is the month is asked later, and a number with dots or commas stays a text too.
            self.cells.push(Cell {
                column: self.column,
                kind: format::csv_kind(&text),
                text,
                unsure: false,
            });
        }
        self.chars = 0;
        self.column = self.column.saturating_add(1);
        Ok(())
    }

    /// The end of a line: it is a row when it has a cell.
    fn end_row(&mut self) -> Result<(), Refused> {
        self.number = self.number.checked_add(1).ok_or(Refused::OutOfRange)?;
        if !self.cells.is_empty() {
            self.count += 1;
            if self.count > self.limits.rows {
                return Err(Refused::TooManyRows);
            }
            self.counted += self.cells.len();
            if self.counted > self.limits.cells {
                return Err(Refused::TooMuchInside);
            }
            self.rows.push(Row {
                number: self.number,
                hidden: false,
                cells: std::mem::take(&mut self.cells),
            });
        }
        self.column = 1;
        Ok(())
    }

    fn push(&mut self, c: char) -> Result<(), Refused> {
        self.field.push(c);
        self.chars += 1;
        if self.chars > MAX_CELL_CHARS {
            return Err(Refused::OutOfRange);
        }
        Ok(())
    }
}

pub(super) fn open(bytes: &[u8], limits: &Limits) -> Result<Book, Refused> {
    let text = decode(bytes)?;
    let delimiter = delimiter_of(&text);
    let mut lines = Lines {
        limits,
        rows: Vec::new(),
        count: 0,
        counted: 0,
        cells: Vec::new(),
        field: String::new(),
        chars: 0,
        column: 1,
        number: 0,
    };
    let (mut in_quotes, mut quoted, mut started) = (false, false, false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        started = true;
        if in_quotes {
            if c != '"' {
                lines.push(c)?;
            } else if chars.peek() == Some(&'"') {
                chars.next();
                lines.push('"')?;
            } else {
                in_quotes = false;
            }
        } else if c == '"' && lines.field.is_empty() && !quoted {
            in_quotes = true;
            quoted = true;
        } else if c == delimiter {
            lines.end_field()?;
            quoted = false;
        } else if c == '\n' || c == '\r' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            lines.end_field()?;
            lines.end_row()?;
            quoted = false;
        } else {
            lines.push(c)?;
        }
    }
    // The file ends inside a quoted value: it was cut.
    if in_quotes {
        return Err(Refused::Cut);
    }
    if started && (!lines.field.is_empty() || !lines.cells.is_empty() || quoted) {
        lines.end_field()?;
        lines.end_row()?;
    }
    if lines.rows.is_empty() {
        return Err(Refused::Empty);
    }
    Ok(Book {
        kind: Kind::Csv,
        sheets: vec![Sheet {
            name: String::new(),
            kind: SheetKind::Cells,
            shown: Shown::Visible,
            rows: lines.rows,
            merged: Vec::new(),
            hidden_columns: Vec::new(),
        }],
        rows: lines.count,
        bytes: bytes.len() as u64,
        calendar_1904: false,
    })
}

/// The text of the file: with a byte order mark of UTF-8 or UTF-16 it is read as that; without
/// one, as UTF-8, or else as the old Western form, where every byte is one letter. Bytes that are
/// not text at all are refused.
fn decode(bytes: &[u8]) -> Result<Cow<'_, str>, Refused> {
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return utf16(rest, u16::from_le_bytes);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return utf16(rest, u16::from_be_bytes);
    }
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let control =
        |&b: &u8| b == 0 || (b < 0x20 && !matches!(b, b'\t' | b'\n' | b'\r')) || b == 0x7F;
    if bytes.iter().any(control) {
        return Err(Refused::NotText);
    }
    Ok(match std::str::from_utf8(bytes) {
        Ok(text) => Cow::Borrowed(text),
        Err(_) => Cow::Owned(bytes.iter().map(|&b| char::from(b)).collect()),
    })
}

fn utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> Result<Cow<'static, str>, Refused> {
    if !bytes.len().is_multiple_of(2) {
        return Err(Refused::Cut);
    }
    let units = bytes.as_chunks::<2>().0.iter().map(|&p| unit(p));
    let text: Result<String, _> = char::decode_utf16(units).collect();
    let text = text.map_err(|_| Refused::NotText)?;
    if text.chars().any(|c| c == '\0') {
        return Err(Refused::NotText);
    }
    Ok(Cow::Owned(text))
}

/// The delimiter that stands most often in the first line, outside quotes.
fn delimiter_of(text: &str) -> char {
    let options = [',', ';', '\t', '|'];
    let mut counts = [0usize; 4];
    let mut in_quotes = false;
    for c in text.chars().take(8_192) {
        if c == '"' {
            in_quotes = !in_quotes;
        } else if !in_quotes {
            if c == '\n' || c == '\r' {
                if counts.iter().any(|&n| n > 0) {
                    break;
                }
                continue;
            }
            if let Some(at) = options.iter().position(|&o| o == c) {
                counts[at] += 1;
            }
        }
    }
    let mut best = 0;
    for at in 1..options.len() {
        if counts[at] > counts[best] {
            best = at;
        }
    }
    options[best]
}
