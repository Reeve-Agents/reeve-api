//! T-UX-755: a file on the window. **Looking at it keeps nothing**: not the file, not its name, not
//! what is in it. It is read on this computer and the answer goes to the screen. Keeping is a second
//! call with the same bytes, on the owner's press, and goes through [`Core::book_add`], which keeps
//! money lines without buyers, all of an import or nothing.

use crate::api::{ErrorCode, FileCard, FileDays, FileKept, FileSeen, FileSheet, FileWhat, Tongue};
use crate::book_store::NewImport;
use crate::core::Core;
use crate::plan::month_word;
use crate::state::No;
use crate::web::{Call, Reply};
use crate::words::{both, day, lang, pick};
use reeve_connectors::cards::Card;
use reeve_connectors::forms::sheet::{self, Book, SheetKind, Shown};
use reeve_control::book::line::{Day, Why};
use reeve_control::book::plain_sheet::columns;
use reeve_control::book::shop_file::{recognise, Reader, Recognised, Refused};
use reeve_receipts::sha256_hex;
use reeve_verify::Lang;

/// The largest file that is taken in.
pub const MAX_FILE: usize = 50 * 1024 * 1024;
/// So many column names of a file that no card knows are shown.
const HEADINGS: usize = 30;

/// The accepted cards that read files (`cards/accepted.json`), with what the owner reads for each.
/// A test fails when an accepted card is missing here.
const CARDS: [(&str, &str, [&str; 2]); 5] = [
    (
        "bri-statement-file",
        include_str!("../../reeve-connectors/cards/bri-statement-file.json"),
        [
            "BRI: the statement of your account",
            "BRI: mutasi rekening Anda",
        ],
    ),
    (
        "mandiri-statement-file",
        include_str!("../../reeve-connectors/cards/mandiri-statement-file.json"),
        [
            "Mandiri: the statement of your account",
            "Mandiri: mutasi rekening Anda",
        ],
    ),
    (
        "shopee-payout-file",
        include_str!("../../reeve-connectors/cards/shopee-payout-file.json"),
        [
            "Shopee: the money paid out to you",
            "Shopee: uang yang dicairkan ke Anda",
        ],
    ),
    (
        "tiktok-order-file",
        include_str!("../../reeve-connectors/cards/tiktok-order-file.json"),
        [
            "TikTok Shop and Tokopedia: your orders",
            "TikTok Shop dan Tokopedia: pesanan Anda",
        ],
    ),
    (
        "tiktok-payout-file",
        include_str!("../../reeve-connectors/cards/tiktok-payout-file.json"),
        [
            "TikTok Shop and Tokopedia: the money paid out to you",
            "TikTok Shop dan Tokopedia: uang yang dicairkan ke Anda",
        ],
    ),
];

/// The accepted card ids, for the test that none is left out.
pub fn card_ids() -> [&'static str; 5] {
    CARDS.map(|(id, _, _)| id)
}

/// One reader for each thing that a card reads from a file.
fn readers() -> Vec<(Reader, [&'static str; 2])> {
    let mut out = Vec::new();
    for (_, text, words) in CARDS {
        let Ok(card) = serde_json::from_str::<Card>(text) else {
            continue;
        };
        for read in card.read.iter().filter(|r| r.file.is_some()) {
            if let Ok(reader) = Reader::from_card(&card, &read.thing) {
                out.push((reader, words));
            }
        }
    }
    out
}

fn too_large() -> No {
    No::new(
        ErrorCode::NotAccepted,
        [
            "This file is larger than 50 MB. Take a shorter period and export it again.",
            "File ini lebih besar dari 50 MB. Ambil periode yang lebih pendek lalu ekspor lagi.",
        ],
        ["", ""],
    )
}

fn open(bytes: &[u8], name: &str) -> Result<Book, No> {
    if bytes.len() > MAX_FILE {
        return Err(too_large());
    }
    sheet::open(bytes, name).map_err(|refused| {
        let words = refused.words();
        No::new(ErrorCode::NotAccepted, [words.en, words.id], ["", ""])
    })
}

/// The name as the screen sent it: `%20` and the like are turned back.
fn plain_name(sent: &str) -> String {
    let bytes = sent.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut n = 0;
    while n < bytes.len() {
        let hex = |b: u8| char::from(b).to_digit(16);
        match (bytes[n], bytes.get(n + 1), bytes.get(n + 2)) {
            (b'%', Some(&a), Some(&b)) if hex(a).is_some() && hex(b).is_some() => {
                out.push((hex(a).unwrap_or(0) * 16 + hex(b).unwrap_or(0)) as u8);
                n += 3;
            }
            (b, ..) => {
                out.push(b);
                n += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).chars().take(200).collect()
}

fn in_words(d: Day, t: Tongue) -> String {
    let date = d.date();
    format!(
        "{} {} {}",
        date.day,
        month_word(date.month, lang(t)),
        date.year
    )
}

fn days(first: Day, last: Day, t: Tongue) -> FileDays {
    let words = match (first == last, t) {
        (true, _) => in_words(first, t),
        (false, Tongue::En) => format!("{} to {}", in_words(first, t), in_words(last, t)),
        (false, Tongue::Id) => format!("{} sampai {}", in_words(first, t), in_words(last, t)),
    };
    FileDays {
        first: first.to_string(),
        last: last.to_string(),
        words,
    }
}

fn why_not(refused: &Refused, t: Tongue) -> String {
    refused.words(match t {
        Tongue::En => Lang::English,
        Tongue::Id => Lang::Indonesian,
    })
}

/// One card that fits, with what it reads in this file.
fn card(reader: &Reader, words: [&str; 2], book: &Book, t: Tongue) -> FileCard {
    let mut out = FileCard {
        id: reader.id.clone(),
        thing: reader.thing.clone(),
        words: pick(t, words[0], words[1]).into(),
        days: None,
        lines: 0,
        why_not: None,
        orders_question: None,
    };
    match reader.read(book, None) {
        Ok(read) => {
            out.lines = read.lines.len() as u64;
            let all = read.lines.iter().map(|l| l.day);
            if let (Some(first), Some(last)) = (all.clone().min(), all.max()) {
                out.days = Some(days(first, last, t));
            }
        }
        // The one question that the file cannot answer itself.
        Err(Refused::Buyer(fault)) if fault.why == Why::Ask => {
            out.orders_question = Some(why_not(&Refused::Buyer(fault), t));
        }
        Err(refused) => out.why_not = Some(why_not(&refused, t)),
    }
    out
}

/// What a file is. Nothing is kept.
pub fn look(core: &Core, name: &str, bytes: &[u8], t: Tongue) -> Result<FileSeen, No> {
    let name = plain_name(name);
    let book = open(bytes, &name)?;
    let readers = readers();
    let only: Vec<Reader> = readers.iter().map(|(r, _)| r.clone()).collect();
    let found = |n: usize| card(&readers[n].0, readers[n].1, &book, t);
    let mut headings = Vec::new();
    let (what, words, cards) = match recognise(&only, &book) {
        Recognised::One(n) => {
            let one = found(n);
            (FileWhat::Card, one.words.clone(), vec![one])
        }
        Recognised::Several(all) => (
            FileWhat::Several,
            pick(
                t,
                "More than one kind fits this file. Which one is it?",
                "Lebih dari satu jenis cocok dengan file ini. Yang mana?",
            )
            .into(),
            all.into_iter().map(found).collect(),
        ),
        Recognised::Unknown { .. } => {
            // Names of columns only, never a cell under them.
            if let Ok(seen) = columns(&book) {
                headings = seen
                    .names
                    .iter()
                    .filter(|h| h.chars().count() <= 60)
                    .take(HEADINGS)
                    .cloned()
                    .collect();
            }
            (
                FileWhat::Unknown,
                pick(
                    t,
                    "Reeve does not know this file yet.",
                    "Reeve belum mengenal file ini.",
                )
                .into(),
                Vec::new(),
            )
        }
    };
    let hash = sha256_hex(bytes);
    let already = core
        .state
        .book
        .imports
        .iter()
        .find(|k| k.head.file == hash)
        .map(|same| {
            let when = day(same.at, t).text;
            pick(
                t,
                &format!("You already read this file, on {when}."),
                &format!("File ini sudah pernah dibaca, pada {when}."),
            )
            .to_string()
        });
    let sheets = book.sheets.iter().filter(|s| s.kind == SheetKind::Cells);
    Ok(FileSeen {
        revision: core.status(None).revision,
        name,
        sheets: sheets
            .map(|s| FileSheet {
                name: s.name.clone(),
                rows: s.rows.len() as u64,
                hidden: s.shown != Shown::Visible,
            })
            .collect(),
        what,
        words,
        cards,
        headings,
        already,
    })
}

/// Keeps what a card reads from the file, on the owner's press.
pub fn keep(
    core: &mut Core,
    (card, thing, orders): (&str, &str, &str),
    name: &str,
    bytes: &[u8],
    t: Tongue,
) -> Result<FileKept, No> {
    let book = open(bytes, &plain_name(name))?;
    let readers = readers();
    let (reader, _) = readers
        .iter()
        .find(|(r, _)| r.id == card && r.thing == thing)
        .ok_or_else(No::not_here)?;
    let are_orders = match orders {
        "ask" => None,
        "yes" => Some(true),
        "no" => Some(false),
        _ => return Err(No::not_here()),
    };
    let read = reader.read(&book, are_orders).map_err(|refused| {
        let words = [
            refused.words(Lang::English),
            refused.words(Lang::Indonesian),
        ];
        No::new(ErrorCode::NotAccepted, [&words[0], &words[1]], ["", ""])
    })?;
    let Some(last) = read.lines.iter().map(|l| l.day).max() else {
        return Err(No::not_accepted([
            "There is no money in this file.",
            "Tidak ada uang di file ini.",
        ]));
    };
    let head = reader.form.head(&sha256_hex(bytes), last, read.lines.len());
    let new = NewImport {
        head,
        lines: read.lines,
        are_orders,
    };
    let now = core.now().unwrap_or_default();
    let added = core.book_add(&new, now)?;
    let message = both(|t| {
        let lines = added.sums.lines;
        let mut said = match t {
            Tongue::En => format!("Saved in the book: {lines} lines of money."),
            Tongue::Id => format!("Disimpan di buku: {lines} baris uang."),
        };
        if let Some(already) = added.already.filter(|n| *n > 0) {
            said.push_str(&match t {
                Tongue::En => format!(" {already} of them the book had already; they count once."),
                Tongue::Id => {
                    format!(" {already} di antaranya sudah ada di buku; dihitung sekali.")
                }
            });
        }
        said
    });
    Ok(FileKept {
        revision: core.status(None).revision,
        message: message.get(lang(t)).into(),
        id: added.id,
    })
}

/// `POST /file/look/{name}` and `POST /file/keep/{card}/{thing}/{orders}/{name}`.
pub(crate) fn answer(core: &mut Core, call: &Call, rest: &str) -> Result<Reply, No> {
    let t = call.lang;
    let mut parts = rest.split('/');
    match (
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
    ) {
        (Some("look"), Some(name), None, ..) => {
            Ok(Reply::json(200, &look(core, name, &call.body, t)?))
        }
        (Some("keep"), Some(card), Some(thing), Some(orders), Some(name), None) => Ok(Reply::json(
            200,
            &keep(core, (card, thing, orders), name, &call.body, t)?,
        )),
        _ => Err(No::not_here()),
    }
}
