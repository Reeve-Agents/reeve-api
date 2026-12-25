//! A workbook (`.xlsx`) read to its real end.
//!
//! What the file says about itself is a claim: the sizes in the list of parts, the range of a sheet
//! and the count of texts are never used to decide how much to read or how much is there. Every part
//! is unpacked through a counter that stops it when the bytes really unpacked pass the limit, and
//! every sheet is read row by row until its xml really ends, which also checks its checksum.
//! Nothing is written anywhere: the parts stay in the stream they came from.

use super::format::{self, Shape};
use super::sheet::{
    parse_reference, Book, Cell, CellKind, Kind, Limits, Refused, Row, Sheet, SheetKind, Shown,
    MAX_CELL_CHARS, MAX_COLUMNS,
};
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use std::cell::Cell as Counter;
use std::collections::BTreeMap;

/// Styles of cells in one workbook: a sheet program allows 64,000.
const MAX_STYLES: usize = 65_536;
/// Own number formats in one workbook.
const MAX_FORMATS: usize = 10_000;
/// Merged ranges in one sheet.
const MAX_MERGES: usize = 100_000;
/// The longest format code that a sheet program writes.
const MAX_FORMAT_CHARS: usize = 255;
use std::io::{BufReader, Cursor, Read};
use zip::result::ZipError;
use zip::ZipArchive;

/// Rows of a sheet program: one more than this is not a sheet.
const LAST_ROW: u32 = 1_048_576;
/// Longest name of a sheet that is believed.
const MAX_SHEET_NAME: usize = 255;
/// A part that has to be read whole (not a sheet and not the texts): smaller than this.
const SMALL_PART: u64 = 4 * 1024 * 1024;

type Archive<'a> = ZipArchive<Cursor<&'a [u8]>>;

/// What was really unpacked, in all parts, and what stopped it.
struct Meter {
    used: Counter<u64>,
    limit: u64,
    ratio: u64,
    tripped: Counter<bool>,
}

/// A part, counted while it is read.
struct Counted<'a, R> {
    inner: R,
    meter: &'a Meter,
    packed: u64,
    mine: u64,
}

impl<R: Read> Read for Counted<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        let m = self.meter;
        self.mine += n as u64;
        m.used.set(m.used.get() + n as u64);
        // A size that grows far beyond what was packed is a bomb, before the limit is reached.
        let packed = self.packed.max(1);
        if m.used.get() > m.limit || (self.mine > 1 << 20 && self.mine / packed > m.ratio) {
            m.tripped.set(true);
            return Err(std::io::Error::other("too much unpacked"));
        }
        Ok(n)
    }
}

/// Where the parts are, by name in lower case, and what is known of them without unpacking.
struct Parts {
    index: BTreeMap<String, usize>,
}

pub(super) fn open(bytes: &[u8], limits: &Limits) -> Result<Book, Refused> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(zip_refusal)?;
    let meter = Meter {
        used: Counter::new(0),
        limit: limits.unpacked,
        ratio: limits.ratio,
        tripped: Counter::new(false),
    };
    let parts = list(&mut archive, bytes, limits)?;
    check_for_programs(&mut archive, &parts, &meter)?;

    // The workbook: found from the root relations, never from a fixed name.
    let root = small(&mut archive, &parts, &meter, "_rels/.rels")?.ok_or(Refused::WrongEnding)?;
    let book_path = relations(&root)?
        .into_iter()
        .find(|r| r.kind.ends_with("/officeDocument"))
        .map(|r| join("", &r.target))
        .ok_or(Refused::WrongEnding)?;
    let workbook = small(&mut archive, &parts, &meter, &book_path)?.ok_or(Refused::Damaged)?;
    let (sheets, calendar_1904) = sheets_of(&workbook, limits)?;
    let (dir, file) = book_path.rsplit_once('/').unwrap_or(("", &book_path));
    let rels_path = format!("{dir}/_rels/{file}.rels");
    let rels_path = rels_path.trim_start_matches('/').to_string();
    let rels = match small(&mut archive, &parts, &meter, &rels_path)? {
        Some(xml) => relations(&xml)?,
        None => Vec::new(),
    };
    let find = |id: &str| rels.iter().find(|r| r.id == id);

    let shared = match rels.iter().find(|r| r.kind.ends_with("/sharedStrings")) {
        Some(r) => {
            let path = join(dir, &r.target);
            let reader = stream(&mut archive, &parts, &meter, &path)?.ok_or(Refused::Damaged)?;
            read_texts(reader, &meter, limits)?
        }
        None => Vec::new(),
    };
    // The styles say which numbers are days and percents. A file with none says nothing, and a
    // style that is not read leaves the number a number, with a mark.
    let styles = match rels.iter().find(|r| r.kind.ends_with("/styles")) {
        Some(r) => {
            let path = join(dir, &r.target);
            match stream(&mut archive, &parts, &meter, &path)? {
                Some(reader) => Styles::read(reader, &meter)?,
                None => Styles::none(),
            }
        }
        None => Styles::none(),
    };

    let mut book = Book {
        kind: Kind::Xlsx,
        sheets: Vec::new(),
        rows: 0,
        bytes: 0,
        calendar_1904,
    };
    let mut cells = 0usize;
    for sheet in sheets {
        let rel = find(&sheet.id).ok_or(Refused::Damaged)?;
        let kind = match rel.kind.rsplit('/').next().unwrap_or("") {
            "worksheet" => SheetKind::Cells,
            "chartsheet" => SheetKind::Chart,
            "dialogsheet" => SheetKind::Other,
            _ => return Err(Refused::Damaged),
        };
        let mut read = SheetRead {
            rows: Vec::new(),
            merged: Vec::new(),
            hidden_columns: Vec::new(),
        };
        // A chart or a dialog has no cells to read; its part must be there all the same.
        let path = join(dir, &rel.target);
        let reader = stream(&mut archive, &parts, &meter, &path)?.ok_or(Refused::Damaged)?;
        if kind == SheetKind::Cells {
            let before = (book.rows, cells);
            read = read_sheet(
                reader,
                &shared,
                &styles,
                calendar_1904,
                &meter,
                limits,
                before,
            )?;
        }
        book.rows += read.rows.len();
        cells += read.rows.iter().map(|r| r.cells.len()).sum::<usize>();
        book.sheets.push(Sheet {
            name: sheet.name,
            kind,
            shown: sheet.shown,
            rows: read.rows,
            merged: read.merged,
            hidden_columns: read.hidden_columns,
        });
    }
    book.bytes = meter.used.get();
    if book.rows == 0 {
        return Err(Refused::Empty);
    }
    Ok(book)
}

// ---- the list of parts ----

fn zip_refusal(e: ZipError) -> Refused {
    match e {
        ZipError::Io(io) => io_refusal(&io),
        ZipError::InvalidPassword => Refused::Password,
        ZipError::UnsupportedArchive(why) if why == ZipError::PASSWORD_REQUIRED => {
            Refused::Password
        }
        // No end of the list of parts: the file stops before its end.
        ZipError::InvalidArchive(_) => Refused::Cut,
        _ => Refused::Damaged,
    }
}

fn io_refusal(e: &std::io::Error) -> Refused {
    if e.kind() == std::io::ErrorKind::UnexpectedEof {
        Refused::Cut
    } else {
        Refused::Damaged
    }
}

/// How many parts the end of the file says there are. `None` when it does not say in a number
/// that fits (a very large list).
fn parts_claimed(bytes: &[u8]) -> Option<usize> {
    let from = bytes.len().saturating_sub(22 + 65_535);
    let at = bytes[from..].windows(4).rposition(|w| w == b"PK\x05\x06")? + from;
    let record = bytes.get(at..at + 22)?;
    let total = u16::from_le_bytes([record[10], record[11]]);
    (total != u16::MAX).then_some(usize::from(total))
}

fn list(archive: &mut Archive<'_>, bytes: &[u8], limits: &Limits) -> Result<Parts, Refused> {
    if archive.len() > limits.parts || parts_claimed(bytes).is_some_and(|n| n > limits.parts) {
        return Err(Refused::TooMuchInside);
    }
    // Two parts with one name are one part to the reader of the list, and the one that is kept is
    // not for the file to choose.
    if parts_claimed(bytes).is_some_and(|n| n != archive.len()) {
        return Err(Refused::Damaged);
    }
    let mut index = BTreeMap::new();
    for at in 0..archive.len() {
        let part = archive.by_index_raw(at).map_err(zip_refusal)?;
        let name = part
            .name()
            .map_err(|_| Refused::Damaged)?
            .to_ascii_lowercase();
        if part.encrypted() {
            return Err(Refused::Password);
        }
        // Two parts with one name: which one a program reads is not for the file to choose.
        if index
            .insert(name.trim_start_matches('/').to_string(), at)
            .is_some()
        {
            return Err(Refused::Damaged);
        }
    }
    if index.is_empty() {
        return Err(Refused::Empty);
    }
    Ok(Parts { index })
}

/// A workbook with a program inside is not opened. It is said by what is in it, not by its name.
fn check_for_programs(
    archive: &mut Archive<'_>,
    parts: &Parts,
    meter: &Meter,
) -> Result<(), Refused> {
    for name in parts.index.keys() {
        let program = name.ends_with("vbaproject.bin")
            || name.contains("vbaprojectsignature")
            || name.starts_with("xl/macrosheets/")
            || name.starts_with("xl/activex/")
            || name.starts_with("xl/embeddings/");
        if program {
            return Err(Refused::ProgramInside);
        }
    }
    if let Some(types) = small(archive, parts, meter, "[content_types].xml")? {
        let text = String::from_utf8_lossy(&types).to_ascii_lowercase();
        if text.contains("macroenabled") || text.contains("vbaproject") {
            return Err(Refused::ProgramInside);
        }
    }
    Ok(())
}

// ---- reading a part ----

/// A part, unpacked and counted as it is read.
type Stream<'a> = BufReader<Counted<'a, Box<dyn Read + 'a>>>;

/// A part as a stream, counted. `None`: there is no such part.
fn stream<'a>(
    archive: &'a mut Archive<'_>,
    parts: &Parts,
    meter: &'a Meter,
    path: &str,
) -> Result<Option<Stream<'a>>, Refused> {
    let Some(&at) = parts
        .index
        .get(&path.trim_start_matches('/').to_ascii_lowercase())
    else {
        return Ok(None);
    };
    let file = archive.by_index(at).map_err(zip_refusal)?;
    let packed = file.compressed_size();
    let inner: Box<dyn Read + 'a> = Box::new(file);
    Ok(Some(BufReader::new(Counted {
        inner,
        meter,
        packed,
        mine: 0,
    })))
}

/// A small part, whole. Larger than a few megabytes is not a small part.
fn small(
    archive: &mut Archive<'_>,
    parts: &Parts,
    meter: &Meter,
    path: &str,
) -> Result<Option<Vec<u8>>, Refused> {
    let Some(mut reader) = stream(archive, parts, meter, &path.to_ascii_lowercase())? else {
        return Ok(None);
    };
    let mut out = Vec::new();
    (&mut reader)
        .take(SMALL_PART + 1)
        .read_to_end(&mut out)
        .map_err(|e| failed(meter, &e))?;
    if out.len() as u64 > SMALL_PART {
        return Err(Refused::TooMuchInside);
    }
    // Until the real end, so that the checksum of the part is checked.
    let mut rest = [0u8; 1];
    if reader.read(&mut rest).map_err(|e| failed(meter, &e))? != 0 {
        return Err(Refused::TooMuchInside);
    }
    Ok(Some(out))
}

/// What a failed read means: the counter stopped it, the file ended, or it does not add up.
fn failed(meter: &Meter, e: &std::io::Error) -> Refused {
    if meter.tripped.get() {
        Refused::TooLargeUnpacked
    } else {
        io_refusal(e)
    }
}

/// What a failed read of xml means.
fn xml_failed(meter: &Meter, e: quick_xml::Error) -> Refused {
    if meter.tripped.get() {
        return Refused::TooLargeUnpacked;
    }
    match &e {
        quick_xml::Error::Io(io) => io_refusal(io),
        _ => Refused::Damaged,
    }
}

// ---- relations and the workbook ----

struct Relation {
    id: String,
    kind: String,
    target: String,
}

fn attr(e: &BytesStart<'_>, name: &str) -> Result<Option<String>, Refused> {
    for a in e.attributes() {
        let a = a.map_err(|_| Refused::Damaged)?;
        let key = a.key.as_ref();
        let local = key.rsplit(|&b| b == b':').next().unwrap_or(key);
        // `Id` and `id` of a relation, `r:id` of a sheet: the local name, in any prefix.
        if local.eq_ignore_ascii_case(name.as_bytes()) {
            let value = a
                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .map_err(|_| Refused::Damaged)?;
            return Ok(Some(value.into_owned()));
        }
    }
    Ok(None)
}

fn relations(xml: &[u8]) -> Result<Vec<Relation>, Refused> {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut found = Vec::new();
    loop {
        match reader
            .read_event_into(&mut buf)
            .map_err(|_| Refused::Damaged)?
        {
            Event::Empty(e) | Event::Start(e) if e.local_name().as_ref() == b"Relationship" => {
                if attr(&e, "TargetMode")?.is_some_and(|m| m.eq_ignore_ascii_case("external")) {
                    continue;
                }
                found.push(Relation {
                    id: attr(&e, "Id")?.unwrap_or_default(),
                    kind: attr(&e, "Type")?.unwrap_or_default(),
                    target: attr(&e, "Target")?.unwrap_or_default(),
                });
            }
            Event::DocType(_) => return Err(Refused::Damaged),
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    Ok(found)
}

/// `dir` and a target of a relation, as the name of a part: no `..`, no leading `/`.
fn join(dir: &str, target: &str) -> String {
    let full = match target.strip_prefix('/') {
        Some(absolute) => absolute.to_string(),
        None if dir.is_empty() => target.to_string(),
        None => format!("{dir}/{target}"),
    };
    let mut out: Vec<&str> = Vec::new();
    for piece in full.split('/') {
        match piece {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            p => out.push(p),
        }
    }
    out.join("/")
}

/// A sheet of the workbook as the workbook lists it.
struct Listed {
    name: String,
    id: String,
    shown: Shown,
}

/// The value of a flag in an attribute: `1` and `true`, as programs write them.
fn flag(e: &BytesStart<'_>, name: &str) -> Result<bool, Refused> {
    Ok(attr(e, name)?.is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true")))
}

/// The sheets of the workbook, in their order, and whether its days count from 1904.
fn sheets_of(xml: &[u8], limits: &Limits) -> Result<(Vec<Listed>, bool), Refused> {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut seen_root = false;
    let mut calendar_1904 = false;
    let mut found: Vec<Listed> = Vec::new();
    loop {
        match reader
            .read_event_into(&mut buf)
            .map_err(|_| Refused::Damaged)?
        {
            Event::Start(e) | Event::Empty(e) => {
                if !seen_root {
                    // A zip of the office kind that is not a workbook (a document, a slide show).
                    if e.local_name().as_ref() != b"workbook" {
                        return Err(Refused::WrongEnding);
                    }
                    seen_root = true;
                } else if e.local_name().as_ref() == b"workbookPr" {
                    calendar_1904 = flag(&e, "date1904")?;
                } else if e.local_name().as_ref() == b"sheet" {
                    let name = attr(&e, "name")?.unwrap_or_default();
                    if name.chars().count() > MAX_SHEET_NAME {
                        return Err(Refused::OutOfRange);
                    }
                    let id = attr(&e, "id")?.ok_or(Refused::Damaged)?;
                    let shown = match attr(&e, "state")?.as_deref() {
                        None | Some("visible") => Shown::Visible,
                        Some("hidden") => Shown::Hidden,
                        Some("veryHidden") => Shown::VeryHidden,
                        Some(_) => return Err(Refused::Damaged),
                    };
                    found.push(Listed { name, id, shown });
                    if found.len() > limits.sheets {
                        return Err(Refused::TooMuchInside);
                    }
                }
            }
            Event::DocType(_) => return Err(Refused::Damaged),
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    if !seen_root {
        return Err(Refused::Damaged);
    }
    if found.is_empty() {
        return Err(Refused::Empty);
    }
    Ok((found, calendar_1904))
}

// ---- the styles ----

/// What the number format of each style makes of a number. A style that is not known is `None`.
struct Styles {
    /// The part is there. Without it a number with a style other than the first is not known.
    present: bool,
    shapes: Vec<Option<Shape>>,
}

impl Styles {
    fn none() -> Styles {
        Styles {
            present: false,
            shapes: Vec::new(),
        }
    }

    /// What a number with this style is, and whether that is not sure.
    fn of(&self, style: Option<&str>) -> Result<(Shape, bool), Refused> {
        let at = match style {
            None => 0,
            Some(s) => s.parse::<usize>().map_err(|_| Refused::Damaged)?,
        };
        if !self.present {
            return Ok((Shape::Plain, at != 0));
        }
        Ok(match self.shapes.get(at) {
            Some(Some(Shape::Unsure)) | Some(None) | None => (Shape::Plain, true),
            Some(Some(shape)) => (*shape, false),
        })
    }

    fn read<R: Read>(source: BufReader<R>, meter: &Meter) -> Result<Styles, Refused> {
        let mut reader = Reader::from_reader(source);
        let mut buf = Vec::new();
        let mut formats: BTreeMap<u32, Shape> = BTreeMap::new();
        let mut shapes: Vec<Option<Shape>> = Vec::new();
        let mut in_xfs = false;
        loop {
            let event = reader
                .read_event_into(&mut buf)
                .map_err(|e| xml_failed(meter, e))?;
            match event {
                Event::Start(ref e) | Event::Empty(ref e) => match e.local_name().as_ref() {
                    b"numFmt" => {
                        let id = attr(e, "numFmtId")?.and_then(|v| v.parse::<u32>().ok());
                        let code = attr(e, "formatCode")?;
                        if let (Some(id), Some(code)) = (id, code) {
                            let shape = if code.chars().count() > MAX_FORMAT_CHARS {
                                Shape::Unsure
                            } else {
                                format::classify(&code)
                            };
                            formats.insert(id, shape);
                            if formats.len() > MAX_FORMATS {
                                return Err(Refused::TooMuchInside);
                            }
                        }
                    }
                    b"cellXfs" if matches!(event, Event::Start(_)) => in_xfs = true,
                    b"xf" if in_xfs => {
                        let id = attr(e, "numFmtId")?.map_or(Some(0), |v| v.parse::<u32>().ok());
                        shapes.push(id.and_then(|id| {
                            formats.get(&id).copied().or_else(|| format::builtin(id))
                        }));
                        if shapes.len() > MAX_STYLES {
                            return Err(Refused::TooMuchInside);
                        }
                    }
                    _ => {}
                },
                Event::End(e) if e.local_name().as_ref() == b"cellXfs" => in_xfs = false,
                Event::DocType(_) => return Err(Refused::Damaged),
                Event::Eof => break,
                _ => {}
            }
            buf.clear();
        }
        Ok(Styles {
            present: true,
            shapes,
        })
    }
}

// ---- the shared texts ----

/// A reference in text, `&amp;` or `&#65;`. Anything else is an entity that the file made up: it
/// may point to other entities and so to a text that grows without end, so it is never followed.
fn reference(name: &[u8], r: &quick_xml::events::BytesRef<'_>) -> Result<char, Refused> {
    match name {
        b"lt" => Ok('<'),
        b"gt" => Ok('>'),
        b"amp" => Ok('&'),
        b"apos" => Ok('\''),
        b"quot" => Ok('"'),
        _ => match r.resolve_char_ref() {
            Ok(Some(c)) => Ok(c),
            _ => Err(Refused::SharedTextsLoop),
        },
    }
}

fn read_texts<R: Read>(
    source: BufReader<R>,
    meter: &Meter,
    limits: &Limits,
) -> Result<Vec<String>, Refused> {
    let mut reader = Reader::from_reader(source);
    let mut buf = Vec::new();
    let mut texts: Vec<String> = Vec::new();
    let mut current = String::new();
    // Inside `si`: the text of `t` counts, the sound of the words (`rPh`) does not.
    let (mut in_si, mut in_t, mut skip) = (false, false, 0usize);
    loop {
        let event = reader
            .read_event_into(&mut buf)
            .map_err(|e| xml_failed(meter, e))?;
        match event {
            Event::Start(e) => match e.local_name().as_ref() {
                b"si" => {
                    in_si = true;
                    current.clear();
                }
                b"rPh" if in_si => skip += 1,
                b"t" if in_si && skip == 0 => in_t = true,
                _ => {}
            },
            Event::Empty(e) if e.local_name().as_ref() == b"si" => {
                texts.push(String::new());
            }
            Event::End(e) => match e.local_name().as_ref() {
                b"t" => in_t = false,
                b"rPh" if skip > 0 => skip -= 1,
                b"si" => {
                    in_si = false;
                    in_t = false;
                    if current.chars().count() > MAX_CELL_CHARS {
                        return Err(Refused::OutOfRange);
                    }
                    texts.push(std::mem::take(&mut current));
                    if texts.len() > limits.shared_texts {
                        return Err(Refused::TooMuchInside);
                    }
                }
                _ => {}
            },
            Event::Text(t) if in_t => {
                current.push_str(&t.decode().map_err(|_| Refused::Damaged)?);
            }
            Event::CData(t) if in_t => {
                current.push_str(&t.decode().map_err(|_| Refused::Damaged)?);
            }
            Event::GeneralRef(r) if in_t => {
                let name = r.decode().map_err(|_| Refused::Damaged)?.into_owned();
                current.push(reference(name.as_bytes(), &r)?);
            }
            // A made-up entity, or a document that declares them.
            Event::DocType(_) => return Err(Refused::SharedTextsLoop),
            Event::Eof => break,
            _ => {}
        }
        if current.len() > MAX_CELL_CHARS * 4 {
            return Err(Refused::OutOfRange);
        }
        buf.clear();
    }
    Ok(texts)
}

// ---- a sheet ----

/// Which text is being read: the value of a cell, an inline text, a formula, or none.
#[derive(PartialEq, Clone, Copy)]
enum Where {
    Nothing,
    Value,
    Inline,
    Formula,
}

fn push_text(
    at: Where,
    value: &mut String,
    inline: &mut String,
    cell: &mut Option<Pending>,
    text: &str,
) {
    match at {
        Where::Value => value.push_str(text),
        Where::Inline => inline.push_str(text),
        Where::Formula => {
            if let Some(c) = cell.as_mut() {
                c.formula.get_or_insert_with(String::new).push_str(text);
            }
        }
        Where::Nothing => {}
    }
}

/// The end of a cell: what it is, if it is not empty.
fn end_cell(
    cell: &mut Option<Pending>,
    value: &str,
    inline: &str,
    shared: &[String],
    styles: &Styles,
    calendar_1904: bool,
    cells: &mut Vec<Cell>,
) -> Result<(), Refused> {
    if let Some(c) = cell.take() {
        if let Some(made) = make_cell(&c, value, inline, shared, styles, calendar_1904)? {
            cells.push(made);
        }
    }
    Ok(())
}

struct Pending {
    column: u32,
    /// The type of the cell as the file writes it: `s`, `str`, `inlineStr`, `b`, `e`, `d`, `n`.
    kind: String,
    /// The index of the style of the cell.
    style: Option<String>,
    /// The formula, when the cell has one. Shared formulas of other cells are empty.
    formula: Option<String>,
}

/// What was read of one sheet.
struct SheetRead {
    rows: Vec<Row>,
    merged: Vec<String>,
    hidden_columns: Vec<(u32, u32)>,
}

/// What a cell is, from its type, its value and its style. `None`: it is empty.
fn make_cell(
    c: &Pending,
    value: &str,
    inline: &str,
    shared: &[String],
    styles: &Styles,
    calendar_1904: bool,
) -> Result<Option<Cell>, Refused> {
    let text_of = |text: String, kind: CellKind, unsure: bool| -> Result<Option<Cell>, Refused> {
        if text.chars().count() > MAX_CELL_CHARS {
            return Err(Refused::OutOfRange);
        }
        Ok(Some(Cell {
            column: c.column,
            text,
            kind,
            unsure,
        }))
    };
    let formula = |c: &Pending| {
        c.formula.as_ref().map(|f| Cell {
            column: c.column,
            text: f.clone(),
            kind: CellKind::Formula,
            unsure: false,
        })
    };
    let value = value.trim();
    match c.kind.as_str() {
        "s" => {
            let index: usize = value.parse().map_err(|_| Refused::SharedTextsLoop)?;
            let text = shared.get(index).ok_or(Refused::SharedTextsLoop)?;
            if text.is_empty() {
                return Ok(None);
            }
            text_of(text.clone(), CellKind::Text, false)
        }
        "inlineStr" => {
            if inline.is_empty() {
                return Ok(None);
            }
            text_of(inline.to_string(), CellKind::Text, false)
        }
        // The text that a formula gave. An empty text is a result: the cell is empty.
        "str" => {
            if value.is_empty() {
                return Ok(None);
            }
            text_of(value.to_string(), CellKind::Text, false)
        }
        "e" if !value.is_empty() => text_of(value.to_string(), CellKind::SheetError, false),
        "b" if !value.is_empty() => match value.to_ascii_lowercase().as_str() {
            "1" | "true" => text_of(value.to_string(), CellKind::YesNo(true), false),
            "0" | "false" => text_of(value.to_string(), CellKind::YesNo(false), false),
            _ => text_of(value.to_string(), CellKind::Text, true),
        },
        "d" if !value.is_empty() => match format::iso(value) {
            Some((day, None)) => text_of(value.to_string(), CellKind::Day(day), false),
            Some((day, Some(time))) => text_of(
                value.to_string(),
                CellKind::DayTime(format!("{day} {time}")),
                false,
            ),
            None => text_of(value.to_string(), CellKind::Text, true),
        },
        "" | "n" | "e" | "b" | "d" => {
            if value.is_empty() {
                // A formula with no result in the file is not an empty cell.
                return Ok(formula(c));
            }
            let digits = format::digits(value).ok_or(Refused::Damaged)?;
            let (shape, mut unsure) = styles.of(c.style.as_deref())?;
            let plain = if digits.too_long() {
                CellKind::LongNumber
            } else {
                CellKind::Number
            };
            let kind = match shape {
                Shape::Percent => match format::percent_of(value) {
                    Some(p) => CellKind::Percent(p),
                    None => {
                        unsure = true;
                        plain
                    }
                },
                Shape::Moment { date, time: _ } => {
                    match moment_kind(&digits, date, calendar_1904) {
                        Some(kind) => kind,
                        None => {
                            unsure = true;
                            plain
                        }
                    }
                }
                Shape::Plain | Shape::Unsure => plain,
            };
            text_of(value.to_string(), kind, unsure)
        }
        _ => Err(Refused::Damaged),
    }
}

/// A day, a day with a time, or a time of day, from a number and what its format shows.
fn moment_kind(number: &format::Digits<'_>, date: bool, calendar_1904: bool) -> Option<CellKind> {
    let (whole, seconds) = format::parts(number)?;
    // A format with a time and no day, on a number below one: a time of day.
    if !date && whole == 0 {
        return Some(CellKind::Time(format::clock(seconds)));
    }
    let day = format::day(whole, calendar_1904)?;
    Some(if seconds == 0 {
        CellKind::Day(day)
    } else {
        CellKind::DayTime(format!("{day} {}", format::clock(seconds)))
    })
}

fn read_sheet<R: Read>(
    source: BufReader<R>,
    shared: &[String],
    styles: &Styles,
    calendar_1904: bool,
    meter: &Meter,
    limits: &Limits,
    (before, before_cells): (usize, usize),
) -> Result<SheetRead, Refused> {
    let mut reader = Reader::from_reader(source);
    let mut buf = Vec::new();
    let mut out = SheetRead {
        rows: Vec::new(),
        merged: Vec::new(),
        hidden_columns: Vec::new(),
    };
    let mut cells: Vec<Cell> = Vec::new();
    let (mut last_row, mut row_no, mut last_col) = (0u32, 0u32, 0u32);
    let mut row_hidden = false;
    let mut cell: Option<Pending> = None;
    let (mut value, mut inline) = (String::new(), String::new());
    let mut at = Where::Nothing;
    let mut skip = 0usize;
    let mut counted = 0usize;

    loop {
        let event = reader
            .read_event_into(&mut buf)
            .map_err(|e| xml_failed(meter, e))?;
        match event {
            Event::Start(ref e) | Event::Empty(ref e) => {
                let empty = matches!(event, Event::Empty(_));
                match e.local_name().as_ref() {
                    b"row" => {
                        let number = match attr(e, "r")? {
                            Some(r) => r.parse::<u32>().map_err(|_| Refused::OutOfRange)?,
                            None => last_row.checked_add(1).ok_or(Refused::OutOfRange)?,
                        };
                        // A row number that does not go forward, or that no sheet has.
                        if number <= last_row || number > LAST_ROW {
                            return Err(Refused::OutOfRange);
                        }
                        last_row = number;
                        row_no = number;
                        last_col = 0;
                        row_hidden = flag(e, "hidden")?;
                        cells.clear();
                    }
                    b"c" => {
                        let column = match attr(e, "r")? {
                            Some(r) => {
                                let (column, row) =
                                    parse_reference(&r).ok_or(Refused::OutOfRange)?;
                                if row != row_no {
                                    return Err(Refused::OutOfRange);
                                }
                                column
                            }
                            None => last_col + 1,
                        };
                        if column <= last_col || column > MAX_COLUMNS {
                            return Err(Refused::OutOfRange);
                        }
                        last_col = column;
                        cell = Some(Pending {
                            column,
                            kind: attr(e, "t")?.unwrap_or_default(),
                            style: attr(e, "s")?,
                            formula: None,
                        });
                        value.clear();
                        inline.clear();
                        if empty {
                            end_cell(
                                &mut cell,
                                &value,
                                &inline,
                                shared,
                                styles,
                                calendar_1904,
                                &mut cells,
                            )?;
                        }
                    }
                    b"f" if cell.is_some() => {
                        if let Some(c) = cell.as_mut() {
                            c.formula = Some(String::new());
                        }
                        if !empty {
                            at = Where::Formula;
                        }
                    }
                    b"v" if cell.is_some() && !empty => at = Where::Value,
                    b"t" if cell.is_some() && skip == 0 && !empty => at = Where::Inline,
                    b"rPh" if cell.is_some() && !empty => skip += 1,
                    b"col" => {
                        if flag(e, "hidden")? {
                            let from = attr(e, "min")?.and_then(|v| v.parse::<u32>().ok());
                            let to = attr(e, "max")?.and_then(|v| v.parse::<u32>().ok());
                            match (from, to) {
                                (Some(from), Some(to))
                                    if 1 <= from && from <= to && to <= MAX_COLUMNS =>
                                {
                                    out.hidden_columns.push((from, to));
                                }
                                _ => return Err(Refused::OutOfRange),
                            }
                        }
                    }
                    b"mergeCell" => {
                        let range = attr(e, "ref")?.ok_or(Refused::Damaged)?;
                        let good = match range.split_once(':') {
                            Some((first, last)) => {
                                parse_reference(first).is_some() && parse_reference(last).is_some()
                            }
                            None => parse_reference(&range).is_some(),
                        };
                        if !good {
                            return Err(Refused::OutOfRange);
                        }
                        out.merged.push(range);
                        if out.merged.len() > MAX_MERGES {
                            return Err(Refused::TooMuchInside);
                        }
                    }
                    _ => {}
                }
            }
            Event::End(e) => match e.local_name().as_ref() {
                b"v" | b"t" | b"f" => at = Where::Nothing,
                b"rPh" if skip > 0 => skip -= 1,
                b"c" => end_cell(
                    &mut cell,
                    &value,
                    &inline,
                    shared,
                    styles,
                    calendar_1904,
                    &mut cells,
                )?,
                // A row of nothing but empty cells is not a row.
                b"row" if !cells.is_empty() => {
                    if before + out.rows.len() + 1 > limits.rows {
                        return Err(Refused::TooManyRows);
                    }
                    counted += cells.len();
                    if before_cells + counted > limits.cells {
                        return Err(Refused::TooMuchInside);
                    }
                    out.rows.push(Row {
                        number: row_no,
                        cells: std::mem::take(&mut cells),
                        hidden: row_hidden,
                    });
                }
                _ => {}
            },
            Event::Text(t) => {
                let text = t.decode().map_err(|_| Refused::Damaged)?;
                push_text(at, &mut value, &mut inline, &mut cell, &text);
            }
            Event::CData(t) => {
                let text = t.decode().map_err(|_| Refused::Damaged)?;
                push_text(at, &mut value, &mut inline, &mut cell, &text);
            }
            Event::GeneralRef(r) if at != Where::Nothing => {
                let name = r.decode().map_err(|_| Refused::Damaged)?.into_owned();
                let c = reference(name.as_bytes(), &r).map_err(|_| Refused::Damaged)?;
                let mut one = [0u8; 4];
                push_text(
                    at,
                    &mut value,
                    &mut inline,
                    &mut cell,
                    c.encode_utf8(&mut one),
                );
            }
            Event::DocType(_) => return Err(Refused::Damaged),
            Event::Eof => break,
            _ => {}
        }
        if value.len() > MAX_CELL_CHARS * 4 || inline.len() > MAX_CELL_CHARS * 4 {
            return Err(Refused::OutOfRange);
        }
        buf.clear();
    }
    Ok(out)
}
