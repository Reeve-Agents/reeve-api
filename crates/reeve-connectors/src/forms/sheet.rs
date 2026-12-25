//! T-CN-756: opening a sheet file (xlsx or csv) safely. This file holds the shapes, frozen in the
//! first PR: what comes out, what is refused and in which words, and how far a file may go. The
//! reading is in the second PR.
//!
//! The rules that matter most (`docs/06-design/engine/book-and-trials.md`):
//!
//! - A file is read to its real end. A size, a count of rows or a range written in the file is a
//!   claim, never a fact: what counts is what was really read.
//! - Every broken or hostile file has its own sentence, in both languages, in words an owner
//!   understands.
//! - Nothing of a file is written anywhere by this part: not to disk, not to a log, not into an
//!   error. A refusal names the kind of fault and never carries a cell, a name or a path.
//! - Memory and time are bounded by the limits below, not by the goodwill of the file.
//!
//! Synthetic names only in tests.

/// Rows in one file. Above it: "take a shorter period". A row is a row that was really read.
pub const MAX_ROWS: usize = 100_000;
/// What a file may unpack to, in bytes, counted while unpacking. A small file can unpack to a very
/// large one.
pub const MAX_UNPACKED_BYTES: u64 = 200 * 1024 * 1024;
/// Parts inside one xlsx file. A real workbook has a few dozen.
pub const MAX_PARTS: usize = 1_000;
/// Sheets of one workbook that are read.
pub const MAX_SHEETS: usize = 50;
/// Columns of a sheet (`XFD`, the last column of a sheet program).
pub const MAX_COLUMNS: u32 = 16_384;
/// Characters in one cell (the limit of a sheet program).
pub const MAX_CELL_CHARS: usize = 32_767;
/// Cells with something in them, in all sheets. Each one costs memory in Reeve, whatever the file
/// says: 3,000,000 cells are about 200 MB. Measured in the second PR of T-CN-756.
pub const MAX_CELLS: usize = 3_000_000;
/// Shared texts of one workbook. A file with 900,000 of them and 2,900,000 cells was read in 0.8
/// seconds with 211 MB (measured 2026-12-26).
pub const MAX_SHARED_TEXTS: usize = 1_000_000;
/// How much of one packed part may be larger than the packed size, as a factor. A part that unpacks
/// to more than this many times its packed size is refused before the size limit is reached.
/// Sheets of orders unpack to 7 to 12 times their packed size (measured 2026-12-26); a part of
/// nothing but spaces to about 1,000 times, which is the most deflate can do.
pub const MAX_RATIO: u64 = 1_000;

/// How far a file may go. The starting values are the constants above; a test may use smaller ones.
#[derive(Debug, Clone)]
pub struct Limits {
    pub rows: usize,
    pub cells: usize,
    pub unpacked: u64,
    pub parts: usize,
    pub sheets: usize,
    pub shared_texts: usize,
    pub ratio: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            rows: MAX_ROWS,
            cells: MAX_CELLS,
            unpacked: MAX_UNPACKED_BYTES,
            parts: MAX_PARTS,
            sheets: MAX_SHEETS,
            shared_texts: MAX_SHARED_TEXTS,
            ratio: MAX_RATIO,
        }
    }
}

/// The kind of a file, found from its first bytes, never from its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A workbook packed as a zip file (`.xlsx`).
    Xlsx,
    /// Plain text with values between commas or semicolons.
    Csv,
}

/// What a cell is. The file says it with the type of the cell and, for a number, with the style
/// of the cell. Nothing is made up from the words of a text: a text that looks like a number or a
/// day stays a text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CellKind {
    /// Words, or digits that are an identifier (a phone number, an order number): text.
    Text,
    /// A number. Its text has the digits of the file.
    Number,
    /// A day, as `2026-12-26`.
    Day(String),
    /// A day with a time, as `2026-12-26 10:20` (seconds only when there are some).
    DayTime(String),
    /// A time of day alone, as `10:20`.
    Time(String),
    /// A percent, as `10%`. The text of the cell is the number of the file, `0.1`.
    Percent(String),
    /// Yes or no.
    YesNo(bool),
    /// An error of the sheet: `#REF!`, `#N/A`, `#DIV/0!`. The text is the error.
    SheetError,
    /// A formula with no result kept in the file: the sum is missing, the cell is not empty. The
    /// text is the formula, when the file has it.
    Formula,
    /// A number with more than 15 digits. A sheet program keeps 15: the last digits are lost in the
    /// file, and nobody can say which. The text has the digits of the file.
    LongNumber,
}

/// One cell: its column, what it says as text, and what it is. The text is always the text of the
/// file; a day, a time or a percent stands beside it in the kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    /// Column from 1 (`A`) up to [`MAX_COLUMNS`].
    pub column: u32,
    pub text: String,
    pub kind: CellKind,
    /// The style of the cell could not be read (it is not in the file, or it is a format that
    /// this part does not know). A number stays a number, and the cell may be a day or a
    /// percent that nobody can tell.
    pub unsure: bool,
}

/// One row as it stands in the file. Empty cells are not there. `number` is the row number of the
/// file (from 1), not a count: a row 7 after a row 3 means that rows 4 to 6 are empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub number: u32,
    pub cells: Vec<Cell>,
    /// The row is hidden, or filtered out. It is read all the same.
    pub hidden: bool,
}

/// Whether a sheet shows in the workbook.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    Visible,
    /// Hidden by the owner, who can show it again.
    Hidden,
    /// Hidden so that the owner cannot show it again from the program.
    VeryHidden,
}

/// What a sheet of the workbook holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SheetKind {
    /// Cells.
    Cells,
    /// A chart that is a sheet of its own: no cells.
    Chart,
    /// Another kind of sheet with no cells (a dialog).
    Other,
}

/// A sheet by name, with its rows in the order of the file. A csv file has one sheet, named "".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sheet {
    pub name: String,
    pub kind: SheetKind,
    pub shown: Shown,
    pub rows: Vec<Row>,
    /// Merged cells, as the file writes them (`A1:C1`). The value stands in the first cell; the
    /// others are empty.
    pub merged: Vec<String>,
    /// Hidden columns, from the first to the last (both from 1).
    pub hidden_columns: Vec<(u32, u32)>,
}

/// What was really read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Book {
    pub kind: Kind,
    pub sheets: Vec<Sheet>,
    /// Rows really read, in all sheets.
    pub rows: usize,
    /// Bytes really unpacked (an xlsx) or read (a csv): counted, not claimed.
    pub bytes: u64,
    /// The days of the workbook count from 1904 (a program for the Mac of old), not from 1900.
    pub calendar_1904: bool,
}

impl Cell {
    /// A cell of text.
    pub fn text(column: u32, text: impl Into<String>) -> Cell {
        Cell {
            column,
            text: text.into(),
            kind: CellKind::Text,
            unsure: false,
        }
    }

    /// Where the cell is, as the owner knows it: sheet name and cell (`Sales!B7`). A sheet with no
    /// name gives `B7`.
    pub fn reference(&self, sheet: &str, row: u32) -> String {
        let cell = format!("{}{row}", column_letters(self.column));
        if sheet.is_empty() {
            cell
        } else {
            format!("{sheet}!{cell}")
        }
    }
}

/// `1` is `A`, `26` is `Z`, `27` is `AA`. `0` has no letters.
pub fn column_letters(mut column: u32) -> String {
    let mut letters = Vec::new();
    while column > 0 {
        column -= 1;
        letters.push(b'A' + (column % 26) as u8);
        column /= 26;
    }
    letters.reverse();
    String::from_utf8(letters).unwrap_or_default()
}

/// The column and the row of a reference such as `AB12`: both from 1. Anything else (a lower-case
/// letter, a sign, no digits, a row of 0, a column above [`MAX_COLUMNS`]) is `None`.
pub fn parse_reference(reference: &str) -> Option<(u32, u32)> {
    let split = reference.find(|c: char| !c.is_ascii_uppercase())?;
    let (letters, digits) = reference.split_at(split);
    if letters.is_empty() || letters.len() > 3 || digits.is_empty() || digits.len() > 7 {
        return None;
    }
    if !digits.bytes().all(|b| b.is_ascii_digit()) || digits.starts_with('0') {
        return None;
    }
    let column = letters
        .bytes()
        .try_fold(0u32, |sum, b| Some(sum * 26 + u32::from(b - b'A' + 1)))?;
    let row: u32 = digits.parse().ok()?;
    (column <= MAX_COLUMNS).then_some((column, row))
}

/// One sentence in two languages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Words {
    pub en: &'static str,
    pub id: &'static str,
}

/// Why a file was not opened. Each has its own sentence. None carries anything of the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Refused {
    /// Nothing in it.
    Empty,
    /// It ends before it should: the zip's list of parts is missing, or a part stops in the middle.
    Cut,
    /// It needs a password.
    Password,
    /// A program is inside (macros, or something that runs on opening).
    ProgramInside,
    /// It unpacks to more than [`MAX_UNPACKED_BYTES`], or to far more than its packed size.
    TooLargeUnpacked,
    /// More than [`MAX_ROWS`] rows really read.
    TooManyRows,
    /// The shared texts point to each other, or to themselves, or to texts that are not there.
    SharedTextsLoop,
    /// The ending says one thing and the bytes another (a name `.xlsx` that is not a workbook, or
    /// the reverse), or an old binary form (`.xls`) or another form (`.ods`).
    WrongEnding,
    /// A part is not the form it says (a broken or unexpected xml part, an entity that would grow).
    Damaged,
    /// A cell or a row outside what a sheet may hold (a column past `XFD`, a text over
    /// [`MAX_CELL_CHARS`], a row number that goes back).
    OutOfRange,
    /// Far more parts, sheets, shared texts or cells than a real workbook has.
    TooMuchInside,
    /// A csv file that is not text (bytes that no text form explains).
    NotText,
}

impl Refused {
    /// Every kind, so that a test can check that each has words of its own.
    pub const ALL: [Refused; 12] = [
        Refused::Empty,
        Refused::Cut,
        Refused::Password,
        Refused::ProgramInside,
        Refused::TooLargeUnpacked,
        Refused::TooManyRows,
        Refused::SharedTextsLoop,
        Refused::WrongEnding,
        Refused::Damaged,
        Refused::OutOfRange,
        Refused::TooMuchInside,
        Refused::NotText,
    ];

    /// What the owner reads. Plain words, no technical name, and a way forward.
    pub fn words(self) -> Words {
        match self {
            Refused::Empty => Words {
                en: "This file has nothing in it. Open the right file, or export it again.",
                id: "File ini kosong. Buka file yang benar, atau ekspor lagi.",
            },
            Refused::Cut => Words {
                en: "This file ends too early, as if it was cut off while it was saved or sent. Export it again and try once more.",
                id: "File ini berakhir terlalu cepat, seperti terpotong saat disimpan atau dikirim. Ekspor lagi lalu coba sekali lagi.",
            },
            Refused::Password => Words {
                en: "This file is locked with a password, and Reeve does not ask for passwords. Save a copy without the password and try again.",
                id: "File ini dikunci dengan kata sandi, dan Reeve tidak meminta kata sandi. Simpan salinan tanpa kata sandi lalu coba lagi.",
            },
            Refused::ProgramInside => Words {
                en: "This file has a program inside that runs when it is opened. Reeve does not open it. Save a copy without programs and try again.",
                id: "File ini berisi program yang jalan saat dibuka. Reeve tidak membukanya. Simpan salinan tanpa program lalu coba lagi.",
            },
            Refused::TooLargeUnpacked => Words {
                en: "This file is small, but it holds far more than it looks. Reeve does not open it. Take a shorter period and export it again.",
                id: "File ini kecil, tetapi isinya jauh lebih banyak daripada kelihatannya. Reeve tidak membukanya. Ambil periode yang lebih pendek lalu ekspor lagi.",
            },
            Refused::TooManyRows => Words {
                en: "This file has more than 100,000 rows. Take a shorter period and export it again.",
                id: "File ini punya lebih dari 100.000 baris. Ambil periode yang lebih pendek lalu ekspor lagi.",
            },
            Refused::SharedTextsLoop => Words {
                en: "The texts in this file point to each other in a circle, so Reeve cannot tell what they say. Export it again from the place it came from.",
                id: "Teks di file ini saling menunjuk dalam lingkaran, jadi Reeve tidak bisa tahu isinya. Ekspor lagi dari tempat asalnya.",
            },
            Refused::WrongEnding => Words {
                en: "This file is not what its name says, or it is an old or other kind of sheet file. Save it as .xlsx or .csv and try again.",
                id: "File ini bukan seperti yang tertulis pada namanya, atau jenis file lembar yang lama atau lain. Simpan sebagai .xlsx atau .csv lalu coba lagi.",
            },
            Refused::Damaged => Words {
                en: "Part of this file is broken, so Reeve cannot read it safely. Export it again and try once more.",
                id: "Sebagian file ini rusak, jadi Reeve tidak bisa membacanya dengan aman. Ekspor lagi lalu coba sekali lagi.",
            },
            Refused::OutOfRange => Words {
                en: "This file has a cell or a row in a place a sheet cannot have, so Reeve does not trust it. Export it again from the place it came from.",
                id: "File ini punya sel atau baris di tempat yang tidak mungkin ada di lembar, jadi Reeve tidak memercayainya. Ekspor lagi dari tempat asalnya.",
            },
            Refused::TooMuchInside => Words {
                en: "This file has far more parts, sheets, texts or cells than a real one. Reeve does not open it. Take a shorter period, or export it again from the place it came from.",
                id: "File ini punya jauh lebih banyak bagian, lembar, teks, atau sel daripada file biasa. Reeve tidak membukanya. Ambil periode yang lebih pendek, atau ekspor lagi dari tempat asalnya.",
            },
            Refused::NotText => Words {
                en: "This file is not plain text, so it is not a .csv file. Save it as .csv or .xlsx and try again.",
                id: "File ini bukan teks biasa, jadi bukan file .csv. Simpan sebagai .csv atau .xlsx lalu coba lagi.",
            },
        }
    }
}

/// The endings of names that Reeve reads. A name with no ending is read by what is inside.
const READ_ENDINGS: [&str; 5] = ["xlsx", "xlsm", "csv", "tsv", "txt"];
/// What stands in the first bytes of a file that is not a sheet file.
const OTHER_FILES: [&[u8]; 9] = [
    b"%PDF",
    b"\x1f\x8b",
    b"MZ",
    b"\x7fELF",
    b"\x89PNG",
    b"GIF8",
    b"\xff\xd8\xff",
    b"Rar!",
    b"7z\xbc\xaf",
];

/// Opens a sheet file: what it is comes from its bytes, and a name that says another thing is
/// refused. Reads to the real end, within the limits of [`Limits::default`].
pub fn open(bytes: &[u8], file_name: &str) -> Result<Book, Refused> {
    open_with(bytes, file_name, &Limits::default())
}

/// [`open`] with other limits.
pub fn open_with(bytes: &[u8], file_name: &str, limits: &Limits) -> Result<Book, Refused> {
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Err(Refused::Empty);
    }
    let ending = match file_name.rsplit_once('.') {
        Some((_, ending)) => ending.to_ascii_lowercase(),
        None => String::new(),
    };
    // An old form, or another one: said by the name, and the bytes are not asked.
    if !ending.is_empty() && !READ_ENDINGS.contains(&ending.as_str()) {
        return Err(Refused::WrongEnding);
    }
    if bytes.len() as u64 > limits.unpacked {
        return Err(Refused::TooLargeUnpacked);
    }
    let zip = bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06");
    // The old container of the sheet programs: a workbook with a password is packed in it.
    if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]) {
        let name = "EncryptedPackage"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<u8>>();
        let locked = bytes.windows(name.len()).any(|w| w == name.as_slice());
        return Err(if locked {
            Refused::Password
        } else {
            Refused::WrongEnding
        });
    }
    if OTHER_FILES.iter().any(|magic| bytes.starts_with(magic)) {
        return Err(Refused::WrongEnding);
    }
    let sheet_ending = matches!(ending.as_str(), "xlsx" | "xlsm");
    let text_ending = matches!(ending.as_str(), "csv" | "tsv" | "txt");
    match (zip, sheet_ending, text_ending) {
        (true, _, true) | (false, true, _) => Err(Refused::WrongEnding),
        (true, _, _) => super::xlsx::open(bytes, limits),
        (false, _, _) => super::csv::open(bytes, limits),
    }
}
