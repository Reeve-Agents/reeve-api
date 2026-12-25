//! Putting a copy back into an empty folder (T-PL-965). Plan: "Restore" in
//! `docs/06-design/delivery/INC-4R-plan.md`.
//!
//! The file is opened with the recovery code and looked at before anything is written. The folder is
//! made beside the one asked for, under a hidden name, started once as a Reeve to see that its
//! receipts hold together, given the card and the hold of a restored Reeve ([`crate::restore`]), and
//! only then does it take the name. A failure, or a program that ends, at any step leaves no folder
//! with the name that was asked for: either all of it is there or none.

use crate::backup_file::{self, Manifest, OpenError, MOST_BYTES};
use crate::backup_write::{self as disk, step};
use crate::book_store::{self, is_book_path};
use crate::core::{Core, Options};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// The files of a copy that a folder may hold, besides the files of the book. Nothing else is
/// written, whatever the file says.
const FILES: [&str; 3] = ["state.json", "receipts.jsonl", crate::chat::FILE];

/// Why a copy was not put back. Fixed words: the text of an error is never shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestoreError {
    /// The folder is there and not empty, or is not a folder.
    NotEmpty,
    /// There is no such file.
    Missing,
    WrongCode,
    /// Cut, changed, or not a copy of Reeve.
    Damaged,
    /// Made by a newer program than this one.
    TooNew,
    /// The folder or the file cannot be used: `folder_gone`, `disk_full`, `no_right`, `other`.
    Disk(&'static str),
}

impl RestoreError {
    pub fn code(self) -> &'static str {
        match self {
            RestoreError::NotEmpty => "not_empty",
            RestoreError::Missing => "missing",
            RestoreError::WrongCode => "wrong_code",
            RestoreError::Damaged => "damaged",
            RestoreError::TooNew => "too_new",
            RestoreError::Disk(reason) => reason,
        }
    }

    pub fn words(self) -> [&'static str; 2] {
        match self {
            RestoreError::NotEmpty => [
                "That folder is not empty. A copy is put back only into an empty folder.",
                "Folder itu tidak kosong. Salinan hanya dipulihkan ke folder yang kosong.",
            ],
            RestoreError::Missing => [
                "That file is not there.",
                "File itu tidak ada.",
            ],
            RestoreError::WrongCode => [
                "That is not the recovery code of this copy. Nothing was written.",
                "Itu bukan kode pemulihan salinan ini. Tidak ada yang ditulis.",
            ],
            RestoreError::Damaged => [
                "This copy is damaged or is not a copy of Reeve. Nothing was written.",
                "Salinan ini rusak atau bukan salinan Reeve. Tidak ada yang ditulis.",
            ],
            RestoreError::TooNew => [
                "This copy was made by a newer Reeve. Use that version. Nothing was written.",
                "Salinan ini dibuat Reeve yang lebih baru. Pakai versi itu. Tidak ada yang ditulis.",
            ],
            RestoreError::Disk(reason) => crate::backup_run::why_words(reason),
        }
    }
}

fn disk_error(e: &io::Error) -> RestoreError {
    RestoreError::Disk(disk::reason_of(e))
}

/// The folder may be made: it is not there, or it is an empty folder. Its parent is there.
fn check_target(into: &Path) -> Result<PathBuf, RestoreError> {
    match fs::read_dir(into) {
        Ok(mut all) => {
            if all.next().is_some() {
                return Err(RestoreError::NotEmpty);
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(_) => return Err(RestoreError::NotEmpty),
    }
    let parent = into
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::canonicalize(parent).map_err(|e| disk_error(&e))
}

/// Puts the copy `file` back into `into`, with the recovery code and the cost of the slow function
/// it was made with. `options` start the folder once, to look at it and to mark it as restored.
pub fn restore(
    file: &Path,
    code: &str,
    cost: u8,
    into: &Path,
    options: Options,
) -> Result<Manifest, RestoreError> {
    let bytes = fs::read(file).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => RestoreError::Missing,
        _ => disk_error(&e),
    })?;
    if bytes.len() > MOST_BYTES {
        return Err(RestoreError::Damaged);
    }
    let parent = check_target(into)?;
    let plain = backup_file::open(&bytes, code, cost).map_err(|e| match e {
        OpenError::WrongCode => RestoreError::WrongCode,
        OpenError::TooNew => RestoreError::TooNew,
        OpenError::Damaged => RestoreError::Damaged,
    })?;
    let manifest = plain.manifest.clone();
    let name = into.file_name().ok_or(RestoreError::NotEmpty)?;
    let partial = parent.join(format!(".{}.restoring", name.to_string_lossy()));
    // What an earlier try left behind has this name and nothing else does.
    let _ = fs::remove_dir_all(&partial);
    let done = build(&partial, &plain.files, &manifest, options, file.parent())
        .and_then(|()| take_the_name(&partial, &parent.join(name)));
    if done.is_err() {
        // A crash never gets here: the hidden folder is removed by the next try.
        let _ = fs::remove_dir_all(&partial);
    }
    done.map(|()| manifest)
}

fn build(
    partial: &Path,
    files: &[(String, Vec<u8>)],
    manifest: &Manifest,
    options: Options,
    erased_in: Option<&Path>,
) -> Result<(), RestoreError> {
    step().map_err(|e| disk_error(&e))?;
    fs::create_dir(partial).map_err(|e| disk_error(&e))?;
    if !files.iter().any(|(n, _)| n == "state.json") {
        return Err(RestoreError::Damaged);
    }
    for (name, bytes) in files {
        // A name that is not one of ours is not written, and does not make a path.
        let of_the_book = is_book_path(name);
        if !of_the_book && !FILES.contains(&name.as_str()) {
            return Err(RestoreError::Damaged);
        }
        let folder = partial.join(book_store::FOLDER);
        if of_the_book && !folder.is_dir() {
            step().map_err(|e| disk_error(&e))?;
            fs::create_dir(&folder).map_err(|e| disk_error(&e))?;
        }
        step().map_err(|e| disk_error(&e))?;
        let path = partial.join(name);
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)
            .map_err(|e| disk_error(&e))?;
        disk::owner_only(&path).map_err(|e| disk_error(&e))?;
        file.write_all(bytes).map_err(|e| disk_error(&e))?;
        file.sync_all().map_err(|e| disk_error(&e))?;
    }
    let folder = partial.join(book_store::FOLDER);
    if folder.is_dir() {
        disk::sync_dir(&folder).map_err(|e| disk_error(&e))?;
    }
    disk::sync_dir(partial).map_err(|e| disk_error(&e))?;
    step().map_err(|e| disk_error(&e))?;
    // Started once as a Reeve: its receipts hold together, the state is the one that the label
    // says, and the number and the last receipt are those of the manifest.
    let mut core = Core::open(partial, options).map_err(|_| RestoreError::Damaged)?;
    let known = core.receipts_count_and_last();
    if core.is_broken() || known != (manifest.receipts, manifest.last_receipt.clone()) {
        return Err(RestoreError::Damaged);
    }
    let now = core.now().ok_or(RestoreError::Damaged)?;
    // Whom the owner erased after the copy is erased again, before anything is shown.
    let erased = match erased_in {
        Some(dir) => core
            .erase_again(dir, manifest.taken_at, now)
            .map_err(|_| RestoreError::Damaged)?,
        None => 0,
    };
    core.finish_erasing_with(false)
        .map_err(|_| RestoreError::Damaged)?;
    core.mark_restored(manifest, now, erased)
        .map_err(|_| RestoreError::Damaged)?;
    Ok(())
}

fn take_the_name(partial: &Path, into: &Path) -> Result<(), RestoreError> {
    step().map_err(|e| disk_error(&e))?;
    // An empty folder that was asked for is taken away first: it has nothing in it.
    if fs::read_dir(into).is_ok_and(|mut d| d.next().is_none()) {
        fs::remove_dir(into).map_err(|e| disk_error(&e))?;
    }
    fs::rename(partial, into).map_err(|e| disk_error(&e))?;
    if let Some(parent) = into.parent().filter(|p| !p.as_os_str().is_empty()) {
        disk::sync_dir(parent).map_err(|e| disk_error(&e))?;
    }
    Ok(())
}
