//! Putting a copy into the folder, and looking at what is there (T-PL-964). Only this file touches
//! the backup folder.
//!
//! A copy is written under a temporary name, synced, renamed, and the folder is synced; then it is
//! read back and compared with what was written. Only then is it a copy. A program that is killed at
//! any of these steps leaves either no new file, or a temporary one that the next pass removes: the
//! name of a copy is never a half-written file.

use crate::api::CopyKind;
use crate::backup::Copy;
use reeve_control::schedule::{wib_day, Date};
use std::cell::RefCell;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

const START: &str = "reeve-backup-";
const END: &str = ".age";
const PARTIAL: &str = ".partial";

/// What a test makes happen at one step of the writing, to see what is left behind.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// The step fails like a full disk, a missing folder, or no right.
    Error(io::ErrorKind),
    /// The program ends here: nothing after this step runs, not even a clean up.
    Crash,
    /// A disk that says yes and keeps something else: the write of this step keeps a changed byte.
    Lie,
}

#[derive(Default)]
struct Seam {
    steps: usize,
    fault: Option<(usize, Fault)>,
}

thread_local! {
    static SEAM: RefCell<Seam> = RefCell::new(Seam::default());
}

/// Test seam: the `at`th step of writing (counted from 1, from now on) fails as `fault` says.
/// `None` puts it out and starts counting again.
#[doc(hidden)]
pub fn fail_at(at_step: Option<(usize, Fault)>) {
    SEAM.with(|s| {
        *s.borrow_mut() = Seam {
            steps: 0,
            fault: at_step,
        }
    });
}

/// Test seam: how many steps of writing there were since [`fail_at`].
#[doc(hidden)]
pub fn steps_so_far() -> usize {
    SEAM.with(|s| s.borrow().steps)
}

/// `true` when this step is the one that lies.
pub(crate) fn step() -> io::Result<bool> {
    let fault = SEAM.with(|s| {
        let mut s = s.borrow_mut();
        s.steps += 1;
        s.fault.filter(|(at, _)| *at == s.steps).map(|(_, f)| f)
    });
    match fault {
        None => Ok(false),
        Some(Fault::Lie) => Ok(true),
        Some(Fault::Error(kind)) => Err(io::Error::from(kind)),
        Some(Fault::Crash) => panic!("the program ended here (test)"),
    }
}

/// Fixed words for why a copy was not made. The text of an error is never shown or kept.
pub fn reason_of(e: &io::Error) -> &'static str {
    use io::ErrorKind::*;
    match e.kind() {
        NotFound | NotADirectory => "folder_gone",
        StorageFull | QuotaExceeded => "disk_full",
        PermissionDenied | ReadOnlyFilesystem => "no_right",
        _ => "other",
    }
}

#[cfg(unix)]
pub(crate) fn owner_only(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
}

#[cfg(not(unix))]
pub(crate) fn owner_only(_path: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(unix)]
pub(crate) fn sync_dir(folder: &Path) -> io::Result<()> {
    File::open(folder)?.sync_all()
}

#[cfg(not(unix))]
pub(crate) fn sync_dir(_folder: &Path) -> io::Result<()> {
    Ok(())
}

/// The name of a copy: the minute it was made (Jakarta time), its count, and the start of its
/// lineage, so that two Reeves that write into one folder never meet.
pub fn name_of(at: u64, generation: u64, epoch: u64, lineage: &str) -> String {
    let (d, seconds) = wib_day(at);
    // A lineage that was put back writes under names of its own: the old Reeve, which may still be
    // running in the same minute, never meets it.
    let epoch = if epoch == 0 {
        String::new()
    } else {
        format!("-e{epoch}")
    };
    format!(
        "{START}{:04}-{:02}-{:02}-{:02}{:02}-g{generation}{epoch}-{}{END}",
        d.year,
        d.month,
        d.day,
        seconds / 3_600,
        seconds % 3_600 / 60,
        &lineage[..8.min(lineage.len())]
    )
}

/// What a name says: when, which count. `None` when it is not a name of this lineage.
fn read_name(name: &str, lineage: &str) -> Option<(u64, u64)> {
    let rest = name.strip_prefix(START)?.strip_suffix(END)?;
    let (rest, own) = rest.rsplit_once('-')?;
    if own != &lineage[..8.min(lineage.len())] {
        return None;
    }
    let (rest, generation) = rest.rsplit_once("-g")?;
    // After a restore the count is followed by the epoch.
    let generation = generation.split_once("-e").map_or(generation, |(g, _)| g);
    let mut parts = rest.splitn(4, '-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: u32 = parts.next()?.parse().ok()?;
    let day: u32 = parts.next()?.parse().ok()?;
    let time = parts.next()?;
    if time.len() != 4 || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let (h, m): (u64, u64) = (time[..2].parse().ok()?, time[2..].parse().ok()?);
    if h > 23 || m > 59 {
        return None;
    }
    let at = crate::words::start_of(Date { year, month, day }) + h * 3_600 + m * 60;
    Some((at, generation.parse().ok()?))
}

/// What is in the folder of this lineage, oldest first. A temporary file that an earlier pass left
/// is removed. Nothing of another lineage, and nothing that is not a copy, is looked at further.
pub fn list_ours(folder: &Path, lineage: &str) -> io::Result<(Vec<Copy>, u64)> {
    let mut found = Vec::new();
    let mut highest = 0;
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Some(whole) = name.strip_suffix(PARTIAL) {
            if read_name(whole, lineage).is_some() {
                let _ = fs::remove_file(entry.path());
            }
            continue;
        }
        let Some((at, generation)) = read_name(&name, lineage) else {
            continue;
        };
        if !entry.file_type()?.is_file() {
            continue;
        }
        highest = highest.max(generation);
        found.push(Copy {
            at,
            kind: CopyKind::Day,
            kb: entry.metadata()?.len().div_ceil(1024),
            name,
        });
    }
    found.sort_by(|a, b| a.at.cmp(&b.at).then_with(|| a.name.cmp(&b.name)));
    Ok((found, highest))
}

/// Writes one copy. Either the whole file is there under its name and was read back, or the old
/// copies are as they were.
pub fn put(folder: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    let last = folder.join(name);
    let partial = folder.join(format!("{name}{PARTIAL}"));
    let done = put_steps(folder, &partial, &last, bytes);
    if done.is_err() {
        // A disk that is full gets its room back, and a copy that is not sure of itself does not
        // stay. A crash never gets here: its leftovers are cleaned at the next pass.
        let _ = fs::remove_file(&partial);
        let _ = fs::remove_file(&last);
    }
    done
}

fn put_steps(folder: &Path, partial: &Path, last: &Path, bytes: &[u8]) -> io::Result<()> {
    step()?;
    let mut file = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(partial)?;
    owner_only(partial)?;
    let kept = if step()? {
        let mut changed = bytes.to_vec();
        if let Some(first) = changed.first_mut() {
            *first ^= 1;
        }
        changed
    } else {
        bytes.to_vec()
    };
    file.write_all(&kept)?;
    step()?;
    file.sync_all()?;
    drop(file);
    step()?;
    fs::rename(partial, last)?;
    step()?;
    sync_dir(folder)?;
    step()?;
    let back = fs::read(last)?;
    if back != bytes {
        return Err(io::Error::other(
            "what was read back is not what was written",
        ));
    }
    Ok(())
}

/// Takes a copy away. Not finding it is as good as taking it away.
pub fn remove(folder: &Path, name: &str) -> io::Result<()> {
    step()?;
    match fs::remove_file(folder.join(name)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// A file is written and read back when a folder is chosen, and taken away again.
pub fn try_folder(folder: &Path) -> io::Result<()> {
    let test = folder.join(".reeve-folder-test");
    let bytes = b"reeve folder test";
    let done = (|| {
        let mut file = OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .open(&test)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        if fs::read(&test)? != bytes {
            return Err(io::Error::other(
                "what was read back is not what was written",
            ));
        }
        Ok(())
    })();
    let _ = fs::remove_file(&test);
    done
}

/// A different disk than the workspace's. `None` when this system cannot tell.
#[cfg(unix)]
pub fn same_disk(a: &Path, b: &Path) -> Option<bool> {
    use std::os::unix::fs::MetadataExt;
    Some(fs::metadata(a).ok()?.dev() == fs::metadata(b).ok()?.dev())
}

#[cfg(not(unix))]
pub fn same_disk(_a: &Path, _b: &Path) -> Option<bool> {
    None
}
