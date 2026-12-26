//! T-PL-755: keeping the book. Each import is one file, `book/<hash>.jsonl`, that is never changed
//! after it was written; its name is the SHA-256 of what is in it. An import exists when it is on the
//! list in the state, and only then (`docs/06-design/engine/book-and-trials.md`).
//!
//! | Step of reading a file | What a program that ends here leaves |
//! |---|---|
//! | The file is written, synced, renamed, read back | No import. The rest goes at the next start |
//! | The state is saved with the import and "a receipt is owed" | The import, whole. The receipt follows |
//! | The receipt is written, the state is saved without the debt | The import, whole, with one receipt |
//!
//! Taking an import out is the same the other way round: off the list, receipt, and the file goes
//! last, when no state on the disk names it any more.
//!
//! **The fact that makes it safe:** the list is one line of one state file that is replaced in one
//! step, and what counts is read from the listed files alone ([`reeve_control::book::count`]).

use crate::api::ErrorCode;
use crate::backup_write::{self as disk, step};
use crate::core::Core;
use crate::plan::Both;
use crate::state::No;
use crate::words::{both, day};
use reeve_api::requests::wib_timestamp;
use reeve_control::book::buyers::{leave_out, LeftOut};
use reeve_control::book::count::{counted, Counted, Import};
use reeve_control::book::line::{
    check, from_bytes, is_sha256, sums, to_bytes, Head, Line, Sums, Why,
};
use reeve_control::book::once;
use reeve_receipts::{append_checked, sha256_hex, Body, DecisionBody};
use reeve_verify::Lang;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The folder of the files, inside the workspace.
pub const FOLDER: &str = "book";
const END: &str = ".jsonl";
/// What a file is called while it is written ([`disk::put`]).
const PARTIAL: &str = ".jsonl.partial";
/// The workspace of the receipts.
pub const RECEIPTS: &str = "owner-book";

/// What the state keeps of the book.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct BookList {
    /// In the order they were read in.
    pub imports: Vec<Kept>,
    /// How many ids were given, so that none is given twice.
    pub given: u32,
    /// Receipts that are still to be written: the list is saved first, the receipt follows.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub owed: Vec<Owed>,
}

impl BookList {
    pub fn is_empty(&self) -> bool {
        *self == BookList::default()
    }

    /// The listed files as a copy names them: `book/<hash>.jsonl`.
    pub fn paths(&self) -> Vec<String> {
        let path = |k: &Kept| format!("{FOLDER}/{}", file_name(&k.hash));
        self.imports.iter().map(path).collect()
    }
}

/// One import on the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kept {
    /// `F001`.
    pub id: String,
    /// When it was read.
    pub at: u64,
    /// The SHA-256 of the file in `book/`, which is also its name.
    pub hash: String,
    pub bytes: u64,
    pub head: Head,
    pub sums: Sums,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum What {
    Added,
    TakenOut,
}

impl What {
    fn action(self) -> &'static str {
        match self {
            What::Added => "book_added",
            What::TakenOut => "book_taken_out",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Owed {
    pub id: String,
    pub what: What,
    /// The hash of its figures: days, lines, sums, and the hashes of both files.
    pub figures: String,
}

/// What the reader of a form hands over: nothing is kept before [`Core::book_add`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewImport {
    pub head: Head,
    pub lines: Vec<Line>,
    /// The owner's answer when the few order numbers look like phone or identity numbers: they are
    /// order numbers, or they are not. `None`: not asked.
    pub are_orders: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Added {
    pub id: String,
    pub sums: Sums,
    /// How many of its lines the book had already. `None`: another file of the book cannot be read.
    pub already: Option<u32>,
    /// What was about buyers and is not kept: how many names lost a piece, how many order numbers
    /// were none.
    pub left_out: LeftOut,
}

/// The files of the book, read whole.
#[derive(Debug, Clone, Default)]
pub struct Book {
    pub ids: Vec<String>,
    files: Vec<(Head, Vec<Line>)>,
}

impl Book {
    /// The lines that count, each with its import (a place in `ids`) and its row there.
    pub fn counted(&self) -> Vec<Counted<'_>> {
        let all: Vec<Import> = self
            .files
            .iter()
            .map(|(head, lines)| Import { head, lines })
            .collect();
        counted(&all)
    }

    /// The same lines, each in its place: what counts, what does not, and what the owner is asked.
    pub fn book(&self, answers: &once::Answers) -> once::Book<'_> {
        let files = self.files.iter();
        let all: Vec<Import> = files.map(|(head, lines)| Import { head, lines }).collect();
        once::book_with(&all, answers)
    }
}

pub fn file_name(hash: &str) -> String {
    format!("{hash}{END}")
}

/// `book/<64 hex>.jsonl`: the only name a file of the book has in a copy, and nothing else makes a
/// path inside the workspace.
pub fn is_book_path(name: &str) -> bool {
    name.strip_prefix("book/")
        .and_then(|n| n.strip_suffix(END))
        .is_some_and(is_sha256)
}

fn figures(k: &Kept) -> String {
    let s = &k.sums;
    let text = format!(
        "{}|{}|{}|{}|{}|{}|{}|{}",
        k.id, k.head.file, k.hash, s.first, s.last, s.lines, s.money_in, s.money_out
    );
    sha256_hex(text.as_bytes())
}

/// The bytes of a listed file, when it is exactly the one that was written.
fn whole(folder: &Path, k: &Kept) -> Option<Vec<u8>> {
    let bytes = fs::read(folder.join(file_name(&k.hash))).ok()?;
    (sha256_hex(&bytes) == k.hash).then_some(bytes)
}

impl Core {
    /// Saves the list. After this the import is there, or gone, whatever happens next.
    fn save_the_list(&mut self) -> Result<(), No> {
        step().map_err(|e| No::stopped_by(&e))?;
        self.save()?;
        step().map(|_| ()).map_err(|e| No::stopped_by(&e))
    }

    /// Writes the receipt now. When it cannot be written the import is there all the same and the
    /// debt stays on the list: the next look writes it, and says in words when that fails too.
    fn settle_book_soon(&mut self, now: u64) {
        let _ = self.settle_book(now);
        let _ = step();
    }

    /// Into `book/`, under the name of its hash, and read back.
    fn write_book_file(&self, hash: &str, bytes: &[u8]) -> io::Result<()> {
        let folder = self.book_folder();
        if !folder.is_dir() {
            step()?;
            fs::create_dir(&folder)?;
            disk::sync_dir(self.workspace.folder())?;
        }
        disk::put(&folder, &file_name(hash), bytes)
    }

    fn book_folder(&self) -> PathBuf {
        self.workspace.folder().join(FOLDER)
    }

    /// Keeps one import, all of it or nothing.
    pub fn book_add(&mut self, new: &NewImport, now: u64) -> Result<Added, No> {
        self.must_be_set_up()?;
        let mut lines = new.lines.clone();
        let read = leave_out(&mut lines, new.are_orders);
        let read = read.and_then(|left| check(&new.head, &lines).map(|()| left));
        let left_out = read.map_err(|fault| {
            let words = [fault.words(Lang::English), fault.words(Lang::Indonesian)];
            match fault.why {
                Why::Ask => No::new(ErrorCode::Asked, words, ["", ""]),
                _ => No::not_accepted(words),
            }
        })?;
        let mut all = self.state.book.imports.iter();
        if let Some(same) = all.find(|k| k.head.file == new.head.file) {
            let when = both(|t| day(same.at, t).text);
            return Err(No::changed([
                &format!(
                    "You already read this file, on {}. Nothing was added.",
                    when.en
                ),
                &format!(
                    "File ini sudah pernah dibaca, pada {}. Tidak ada yang ditambahkan.",
                    when.id
                ),
            ]));
        }
        let sums = sums(&lines).ok_or_else(|| No::stopped())?;
        let bytes = to_bytes(&new.head, &lines).map_err(|e| No::stopped_by(&e))?;
        let hash = sha256_hex(&bytes);
        let already = self.money_book().ok().map(|mut book| {
            let before = book.counted().len();
            book.files.push((new.head.clone(), lines));
            let more = book.counted().len().saturating_sub(before);
            sums.lines.saturating_sub(more as u32)
        });
        self.write_book_file(&hash, &bytes)
            .map_err(|e| No::stopped_by(&e))?;
        let list = &mut self.state.book;
        list.given += 1;
        let kept = Kept {
            id: format!("F{:03}", list.given),
            at: now,
            hash,
            bytes: bytes.len() as u64,
            head: new.head.clone(),
            sums,
        };
        let id = kept.id.clone();
        list.owed.push(Owed {
            id: id.clone(),
            what: What::Added,
            figures: figures(&kept),
        });
        list.imports.push(kept);
        self.save_the_list()?;
        self.settle_book_soon(now);
        Ok(Added {
            id,
            sums,
            already,
            left_out,
        })
    }

    /// Takes one import out: the book is as if it had never been read.
    pub fn book_take_out(&mut self, id: &str, now: u64) -> Result<Both, No> {
        self.must_be_set_up()?;
        let list = &mut self.state.book;
        let at = list.imports.iter().position(|k| k.id == id);
        let gone = list.imports.remove(at.ok_or_else(No::not_here)?);
        list.owed.push(Owed {
            id: gone.id.clone(),
            what: What::TakenOut,
            figures: figures(&gone),
        });
        self.save_the_list()?;
        self.settle_book_soon(now);
        // The state before this one still names the file. It goes when that one does not either.
        if self.state.book.owed.is_empty() {
            self.save_the_list()?;
            // One that cannot be taken away has no entry, so the next start tries again.
            let _ = disk::remove(&self.book_folder(), &file_name(&gone.hash));
        }
        let when = both(|t| day(gone.at, t).text);
        Ok(Both {
            en: format!("The file you read on {} is out. The book is as if you had never read it.", when.en),
            id: format!("File yang Anda baca pada {} sudah dikeluarkan. Bukunya seperti belum pernah membaca file itu.", when.id),
        })
    }

    /// Every file of the list, whole. One that is missing or changed gives a refusal that names it: a
    /// sum over the others would look right and be wrong.
    pub fn money_book(&self) -> Result<Book, No> {
        let folder = self.book_folder();
        let mut out = Book::default();
        for k in &self.state.book.imports {
            let read = whole(&folder, k).and_then(|b| from_bytes(&b));
            let file = read.filter(|(head, _)| *head == k.head);
            let Some(file) = file else {
                let words = unreadable(k);
                return Err(No::changed([&words.en, &words.id]));
            };
            out.ids.push(k.id.clone());
            out.files.push(file);
        }
        Ok(out)
    }

    /// The imports in which a thing or an order number holds these words, for the erase of a customer:
    /// the name of a thing can hold a name. A file of the book is never changed, so it can only be
    /// taken out.
    pub fn book_files_with(&self, words: &str) -> Vec<String> {
        let words = words.trim().to_lowercase();
        if words.is_empty() {
            return Vec::new();
        }
        let folder = self.book_folder();
        let holds = |k: &&Kept| {
            let text = fs::read(folder.join(file_name(&k.hash))).unwrap_or_default();
            let lines = String::from_utf8_lossy(&text).into_owned();
            lines.lines().skip(1).any(|l| {
                let line = serde_json::from_str::<Line>(l).ok();
                let texts = line.map(|l| [l.thing, l.name, l.order]);
                let mut texts = texts.into_iter().flatten().flatten();
                texts.any(|x| x.to_lowercase().contains(&words))
            })
        };
        let all = self.state.book.imports.iter();
        all.filter(holds).map(|k| k.id.clone()).collect()
    }

    /// At the start: what a stopped import left goes, and a listed file that is not there is told.
    /// Only names that this part writes are touched, and only when the list can be trusted: with the
    /// state from before the last one, a file without an entry may be a good one.
    pub(crate) fn tidy_book(&mut self, list_is_right: bool) {
        let folder = self.book_folder();
        if list_is_right {
            for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let partial = name.strip_suffix(PARTIAL);
                let hash = partial.or_else(|| name.strip_suffix(END));
                let Some(hash) = hash.filter(|h| is_sha256(h)) else {
                    continue;
                };
                let listed = self.state.book.imports.iter().any(|k| k.hash == hash);
                let file = entry.file_type().is_ok_and(|t| t.is_file());
                if file && (partial.is_some() || !listed) {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
        for k in &self.state.book.imports {
            let there = fs::metadata(folder.join(file_name(&k.hash)));
            if !there.is_ok_and(|m| m.is_file() && m.len() == k.bytes) {
                self.notices.push(unreadable(k));
            }
        }
    }

    /// Writes the receipts that are still owed. One that is there already is not written again: the
    /// program may have ended between the receipt and the state that knows of it.
    pub(crate) fn settle_book(&mut self, now: u64) -> Result<(), No> {
        while let Some(owed) = self.state.book.owed.first().cloned() {
            let run = format!("book-{}", owed.id);
            let there = self.receipts_known().iter().any(|e| {
                let is = |k: &str, v: &str| e.fields().get(k).and_then(|x| x.as_str()) == Some(v);
                is("workspace", RECEIPTS) && is("run_id", &run) && is("action", owed.what.action())
            });
            if !there {
                let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
                let body = Body::Decision(DecisionBody {
                    at: wib_timestamp(now as i64),
                    workspace: RECEIPTS.into(),
                    run_id: run.clone(),
                    agent: RECEIPTS.into(),
                    conversation_id: run,
                    trace_hash: owed.figures.clone(),
                    action: Some(owed.what.action().into()),
                    action_class: Some("money_change".into()),
                    subject: Some(owed.id.clone()),
                });
                append_checked(ledger, &self.scanner, &body).map_err(|e| No::stopped_by(&e))?;
            }
            self.state.book.owed.remove(0);
        }
        Ok(())
    }
}

fn unreadable(k: &Kept) -> Both {
    let when = both(|t| day(k.at, t).text);
    Both {
        en: format!("One file of your book cannot be read any more: the one you read on {}, with {} lines. Take it out and read it again. Until then Reeve gives no figures from the book.", when.en, k.sums.lines),
        id: format!("Satu file di buku Anda tidak bisa dibaca lagi: yang Anda baca pada {}, dengan {} baris. Keluarkan lalu baca lagi. Sampai saat itu Reeve tidak memberi angka dari buku.", when.id, k.sums.lines),
    }
}
