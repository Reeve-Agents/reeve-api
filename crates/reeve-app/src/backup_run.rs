//! When a copy is made, how long it is kept, and what the owner can ask for (T-PL-964).
//!
//! - A copy is made each day after 02:00 (Jakarta), and again after an hour when something that
//!   matters was written to the receipts. After a failure it is tried again after an hour.
//! - A copy that fails never stops Reeve. It says why in fixed words, and the day tells of it after
//!   three days.
//! - Kept: every copy of the last 24 hours, one for each of the last 14 days, one for each of the
//!   last 8 weeks. Never the newest less, never fewer than three. Only files of this lineage.
//! - A folder that is not there for more than a day means that Reeve cannot know if another one took
//!   over from a copy. Then nothing leaves until the owner says that this is the only Reeve.

use crate::api::{BackupCall, BackupDone, Choice, CopyKind, ErrorCode, Question, Recover, Tongue};
use crate::backup::{Copy, Key, LATER_SECS};
use crate::backup_file::{self, Manifest, PRODUCTION_COST, TEST_COST};
use crate::backup_write as disk;
use crate::core::Core;
use crate::owner_code::{CLOSED_SECS, ROUNDS, TRIES};
use crate::plan::Both;
use crate::state::No;
use crate::words::pick;
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{append_checked, sha256_hex, Body, DecisionBody};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const DAY: u64 = 86_400;
/// The first look of the day is after this many seconds past midnight, Jakarta time.
const AFTER_SECS: u32 = 2 * 3_600;
const HOUR: u64 = 3_600;
const KEEP_HOURS: u64 = DAY;
const KEEP_DAYS: u64 = 14 * DAY;
const KEEP_WEEKS: u64 = 56 * DAY;
const AT_LEAST: usize = 3;
/// More than this without the folder, and nothing leaves before the owner answers.
const GONE_SECS: u64 = DAY;

/// Which copies stay and which go, by their age. Oldest first in, oldest first out.
pub fn retention(copies: &[Copy], now: u64) -> (Vec<Copy>, Vec<Copy>) {
    let by_age = |c: &Copy| match now.saturating_sub(c.at) {
        a if a < KEEP_HOURS => CopyKind::Hour,
        a if a < KEEP_DAYS => CopyKind::Day,
        _ => CopyKind::Week,
    };
    let mut keep: Vec<Option<CopyKind>> = vec![None; copies.len()];
    let (mut days, mut weeks) = (BTreeSet::new(), BTreeSet::new());
    for i in (0..copies.len()).rev() {
        let c = &copies[i];
        let age = now.saturating_sub(c.at);
        // Days since 1 January 1970 in Jakarta; the week starts on Monday (that day was a Thursday).
        let day = (c.at + 7 * HOUR) / DAY;
        if age < KEEP_HOURS {
            keep[i] = Some(CopyKind::Hour);
        } else if age < KEEP_DAYS {
            if days.insert(day) {
                keep[i] = Some(CopyKind::Day);
            }
        } else if age < KEEP_WEEKS && weeks.insert((day + 3) / 7) {
            keep[i] = Some(CopyKind::Week);
        }
    }
    // The newest stays, and there are always three while there are three.
    for (done, i) in (0..copies.len()).rev().enumerate() {
        if keep[i].is_none() && done < AT_LEAST.max(1) {
            keep[i] = Some(by_age(&copies[i]));
        }
    }
    let (mut kept, mut dropped) = (Vec::new(), Vec::new());
    for (c, kind) in copies.iter().zip(keep) {
        match kind {
            Some(kind) => kept.push(Copy { kind, ..c.clone() }),
            None => dropped.push(c.clone()),
        }
    }
    (kept, dropped)
}

fn random_hex(n: usize) -> Result<String, getrandom::Error> {
    let mut bytes = vec![0u8; n];
    getrandom::getrandom(&mut bytes)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Words for why a copy could not be put into a folder.
pub fn why_words(reason: &str) -> [&'static str; 2] {
    match reason {
        "folder_gone" => ["The folder is not there.", "Foldernya tidak ada."],
        "disk_full" => ["The disk of that folder is full.", "Disk folder itu penuh."],
        "no_right" => [
            "Reeve may not write in that folder.",
            "Reeve tidak boleh menulis di folder itu.",
        ],
        _ => [
            "Reeve could not write in that folder.",
            "Reeve tidak bisa menulis di folder itu.",
        ],
    }
}

fn refuse(words: [&str; 2]) -> No {
    No::not_accepted(words)
}

impl Core {
    /// The cost of the slow function: the full one, or a small one in the tests.
    pub(crate) fn backup_cost(&self) -> u8 {
        if self.rounds >= ROUNDS {
            PRODUCTION_COST
        } else {
            TEST_COST
        }
    }

    fn receipts_so_far(&self) -> usize {
        self.ledger.as_ref().map_or(0, |l| l.store().known().len())
    }

    fn backup_on(&self) -> bool {
        let book = &self.state.backup;
        !book.retired && !book.keys.is_empty() && book.folder.is_some()
    }

    /// A copy is due now.
    pub(crate) fn copy_due(&self, now: u64) -> bool {
        let book = &self.state.backup;
        if !self.backup_on() {
            return false;
        }
        if book.due_now {
            return true;
        }
        if book.reason.is_some() {
            return book.last_try.is_none_or(|at| now >= at + HOUR);
        }
        let Some(worked) = book.last_worked else {
            return true;
        };
        let new_day = (now + 7 * HOUR) / DAY > (worked + 7 * HOUR) / DAY;
        let past_two = reeve_control::schedule::wib_day(now).1 >= AFTER_SECS;
        (new_day && past_two)
            || (now >= worked + HOUR && self.receipts_so_far() > book.copied_receipts)
    }

    /// When the next copy is made, as far as it can be told now.
    pub(crate) fn next_copy_at(&self, now: u64) -> Option<u64> {
        let book = &self.state.backup;
        if !self.backup_on() {
            return None;
        }
        if book.due_now {
            return Some(now);
        }
        if book.reason.is_some() {
            return Some(book.last_try.map_or(now, |at| (at + HOUR).max(now)));
        }
        let worked = book.last_worked?;
        let tomorrow = ((worked + 7 * HOUR) / DAY + 1) * DAY + u64::from(AFTER_SECS) - 7 * HOUR;
        let soon =
            (self.receipts_so_far() > book.copied_receipts).then_some((worked + HOUR).max(now));
        Some(soon.map_or(tomorrow, |s| s.min(tomorrow)).max(now))
    }

    /// What is looked at each second: a copy, when one is due. It never fails Reeve.
    pub(crate) fn backup_pass(&mut self, now: u64) {
        // Another Reeve may have taken over from a copy: this one then writes nothing.
        self.look_for_marker(now);
        if self.copy_due(now) {
            // A Reeve that was put back says so in the folder before it writes a copy.
            self.write_marker(now);
            let _ = self.copy_now(now);
        }
    }

    /// Makes a copy, and writes down how it went. `Err` is the fixed reason.
    pub(crate) fn copy_now(&mut self, now: u64) -> Result<(), &'static str> {
        let done = self.make_copy(now);
        let book = &mut self.state.backup;
        book.last_try = Some(now);
        book.due_now = false;
        match done {
            Ok(()) => Ok(()),
            Err(reason) => {
                book.reason = Some(reason.to_string());
                // A folder that is there but full or closed is a folder that can be read.
                book.gone_since = match reason {
                    "folder_gone" => book.gone_since.or(Some(now)),
                    _ => None,
                };
                Err(reason)
            }
        }
    }

    fn make_copy(&mut self, now: u64) -> Result<(), &'static str> {
        // What the copy holds is the state as it is now: a change that is not saved yet (the code
        // that was just typed back) would be missing from the first copy.
        self.save().map_err(|_| "other")?;
        let book = &self.state.backup;
        let (Some(folder), Some(key)) = (book.folder.clone(), book.keys.last().cloned()) else {
            return Err("other");
        };
        let folder = PathBuf::from(folder);
        let lineage = match &book.lineage {
            Some(l) => l.clone(),
            None => random_hex(16).map_err(|_| "other")?,
        };
        let (found, highest) =
            disk::list_ours(&folder, &lineage).map_err(|e| disk::reason_of(&e))?;
        let generation = book.generation.max(highest) + 1;
        let known = self.ledger.as_ref().map(|l| l.store());
        let receipts = known.map_or(0, |k| k.known().len());
        let manifest = Manifest {
            format: backup_file::FORMAT,
            program: env!("CARGO_PKG_VERSION").to_string(),
            lineage: lineage.clone(),
            epoch: book.epoch,
            generation,
            taken_at: now,
            receipts,
            last_receipt: known
                .and_then(|k| k.known().last())
                .and_then(|e| e.entry_hash())
                .map(String::from),
            files: Vec::new(),
        };
        let files = self
            .workspace
            .copy_files(known.map_or(0, |k| k.length()))
            .map_err(|_| "other")?;
        let sealed = backup_file::seal(manifest, files, &key.public).map_err(|_| "other")?;
        let name = disk::name_of(now, generation, book.epoch, &lineage);
        disk::put(&folder, &name, &sealed).map_err(|e| disk::reason_of(&e))?;
        // It is there, and it is the file that was written. Only now is it a copy.
        let mut all = found;
        all.retain(|c| c.name != name);
        all.push(Copy {
            at: now,
            kind: CopyKind::Hour,
            kb: (sealed.len() as u64).div_ceil(1024),
            name,
        });
        // What is already known keeps its own minute and second.
        for c in &mut all {
            if let Some(old) = self.state.backup.copies.iter().find(|o| o.name == c.name) {
                c.at = old.at;
            }
        }
        let (kept, dropped) = retention(&all, now);
        let mut left = kept;
        for gone in dropped {
            // A copy that cannot be taken away stays in the list, and is tried again next time.
            if disk::remove(&folder, &gone.name).is_err() {
                left.push(gone);
            }
        }
        left.sort_by_key(|c| c.at);
        let book = &mut self.state.backup;
        book.copies = left;
        book.generation = generation;
        book.lineage = Some(lineage);
        book.last_worked = Some(now);
        book.copied_receipts = receipts;
        book.reason = None;
        book.gone_since = None;
        book.only_reeve_until = None;
        Ok(())
    }

    /// The folder cannot be seen for more than a day, and the owner has not said that this is the
    /// only Reeve: nothing leaves.
    pub(crate) fn backup_holds_sending(&self, now: u64) -> bool {
        let book = &self.state.backup;
        self.backup_on()
            && book
                .gone_since
                .is_some_and(|at| now.saturating_sub(at) > GONE_SECS)
            && book.only_reeve_until.is_none_or(|until| now >= until)
    }

    pub(crate) fn backup_question(&self, now: u64, t: Tongue) -> Option<Question> {
        if !self.backup_holds_sending(now) {
            return None;
        }
        Some(Question {
            question: pick(
                t,
                "The folder with your copies has not been there for more than a day, so Reeve cannot see if another Reeve took over from a copy. Is this your only Reeve?",
                "Folder salinan Anda sudah lebih dari sehari tidak ada, jadi Reeve tidak bisa melihat apakah Reeve lain mengambil alih dari sebuah salinan. Apakah ini satu-satunya Reeve Anda?",
            )
            .to_string(),
            options: vec![
                Choice {
                    answer: "yes".into(),
                    label: pick(t, "Yes, this is my only Reeve", "Ya, ini satu-satunya Reeve saya")
                        .to_string(),
                    recommended: true,
                },
                Choice {
                    answer: "no".into(),
                    label: pick(t, "No, there is another one", "Tidak, ada yang lain").to_string(),
                    recommended: false,
                },
            ],
            can_write: false,
        })
    }

    // ---- what the owner asks for ----

    pub(crate) fn backup_call(&mut self, said: &BackupCall, now: u64) -> Result<BackupDone, No> {
        self.must_be_set_up()?;
        let asked = [
            said.folder.is_some(),
            said.make_code,
            said.typed_back.is_some(),
            said.now,
            said.later,
            said.only_reeve.is_some(),
            said.check_code.is_some(),
            said.new_code,
        ];
        if asked.iter().filter(|a| **a).count() != 1 {
            return Err(refuse([
                "Ask for one thing at a time.",
                "Minta satu hal dalam satu waktu.",
            ]));
        }
        if self.state.backup.retired {
            return Err(refuse([
                "Another Reeve took over from a copy. This one writes no copies.",
                "Reeve lain mengambil alih dari sebuah salinan. Yang ini tidak menulis salinan.",
            ]));
        }
        let done = |core: &Core, en: &str, id: &str, code: Option<String>| BackupDone {
            revision: core.state.revision,
            message: pick(core.language(), en, id).to_string(),
            code,
        };
        if let Some(folder) = &said.folder {
            self.choose_folder(folder, now)?;
            return Ok(done(
                self,
                "That folder works. Copies go there.",
                "Folder itu bisa dipakai. Salinan disimpan di sana.",
                None,
            ));
        }
        if said.make_code {
            let code = self.make_code(now, false)?;
            return Ok(done(
                self,
                "Write this recovery code down now. It is shown only once. Then type it back.",
                "Tulis kode pemulihan ini sekarang. Kode ini hanya ditampilkan sekali. Lalu ketik kembali.",
                Some(code),
            ));
        }
        if let Some(typed) = &said.typed_back {
            self.typed_back(typed, now)?;
            return Ok(match self.state.backup.reason.as_deref() {
                None => done(
                    self,
                    "The code is right. The first copy is made.",
                    "Kodenya benar. Salinan pertama sudah dibuat.",
                    None,
                ),
                Some(_) => done(
                    self,
                    "The code is right. The first copy could not be made yet: see why on this screen.",
                    "Kodenya benar. Salinan pertama belum bisa dibuat: lihat alasannya di layar ini.",
                    None,
                ),
            });
        }
        if said.now {
            if !self.backup_on() {
                return Err(refuse([
                    "Copies are not set up yet.",
                    "Salinan belum disiapkan.",
                ]));
            }
            return match self.copy_now(now) {
                Ok(()) => Ok(done(self, "A copy is made.", "Salinan sudah dibuat.", None)),
                Err(reason) => Err(refuse(why_words(reason))),
            };
        }
        if said.later {
            let book = &mut self.state.backup;
            book.later_until = Some(now + LATER_SECS);
            return Ok(done(
                self,
                "Reeve asks again in a week.",
                "Reeve bertanya lagi seminggu lagi.",
                None,
            ));
        }
        if let Some(only) = said.only_reeve {
            if !self.backup_holds_sending(now) {
                return Err(refuse([
                    "Nothing to answer now.",
                    "Tidak ada yang perlu dijawab sekarang.",
                ]));
            }
            return if only {
                self.state.backup.only_reeve_until = Some(now + LATER_SECS);
                Ok(done(
                    self,
                    "Reeve goes on. It asks again in 7 days if the folder is still not there.",
                    "Reeve melanjutkan. Reeve bertanya lagi dalam 7 hari jika foldernya masih belum ada.",
                    None,
                ))
            } else {
                Ok(done(
                    self,
                    "Then nothing leaves from this Reeve until the folder is back.",
                    "Kalau begitu tidak ada yang keluar dari Reeve ini sampai foldernya kembali.",
                    None,
                ))
            };
        }
        if let Some(typed) = &said.check_code {
            let message = self.check_copy_code(typed, now)?;
            return Ok(BackupDone {
                revision: self.state.revision,
                message,
                code: None,
            });
        }
        // `new_code`: only the owner may change the way the copies are locked.
        self.check_code(said.owner_code.as_deref())?;
        let code = self.make_code(now, true)?;
        Ok(done(
            self,
            "Write this new recovery code down now. It is shown only once. Then type it back. Copies from then on need it; the old copies still need the old code.",
            "Tulis kode pemulihan baru ini sekarang. Kode ini hanya ditampilkan sekali. Lalu ketik kembali. Salinan berikutnya memakai kode ini; salinan lama tetap memakai kode lama.",
            Some(code),
        ))
    }

    fn choose_folder(&mut self, text: &str, now: u64) -> Result<(), No> {
        let path = Path::new(text.trim());
        if !path.is_absolute() {
            return Err(refuse([
                "Give the whole path of the folder.",
                "Tulis alamat lengkap foldernya.",
            ]));
        }
        let found = std::fs::metadata(path).map_err(|e| refuse(why_words(disk::reason_of(&e))))?;
        if !found.is_dir() {
            return Err(refuse(why_words("folder_gone")));
        }
        let real =
            std::fs::canonicalize(path).map_err(|e| refuse(why_words(disk::reason_of(&e))))?;
        let own = std::fs::canonicalize(self.workspace.folder()).map_err(|_| No::stopped())?;
        if real.starts_with(&own) {
            return Err(refuse([
                "That folder is inside Reeve's own folder. Choose another one, outside it.",
                "Folder itu ada di dalam folder Reeve sendiri. Pilih folder lain di luar itu.",
            ]));
        }
        disk::try_folder(&real).map_err(|e| refuse(why_words(disk::reason_of(&e))))?;
        let book = &mut self.state.backup;
        book.folder = Some(real.to_string_lossy().into_owned());
        book.gone_since = None;
        book.due_now = !book.keys.is_empty();
        self.write_marker(now);
        Ok(())
    }

    fn make_code(&mut self, now: u64, again: bool) -> Result<String, No> {
        let book = &self.state.backup;
        if book.folder.is_none() {
            return Err(refuse([
                "Choose the folder for the copies first.",
                "Pilih dulu folder untuk salinan.",
            ]));
        }
        if !book.keys.is_empty() && !again {
            return Err(refuse([
                "There is a recovery code already.",
                "Sudah ada kode pemulihan.",
            ]));
        }
        if book.keys.is_empty() && again {
            return Err(refuse([
                "There is no recovery code yet. Make the first one.",
                "Belum ada kode pemulihan. Buat yang pertama.",
            ]));
        }
        let code = backup_file::new_code().map_err(|e| No::stopped_by(&e))?;
        let cost = self.backup_cost();
        let public = backup_file::public_of(&code, cost).ok_or_else(No::stopped)?;
        let book = &mut self.state.backup;
        book.pending = Some(Key {
            public,
            cost,
            since: now,
        });
        book.typed_wrong = 0;
        book.typed_closed_until = None;
        Ok(code)
    }

    /// One try at a recovery code against these keys. Five wrong ones close it for five minutes, as
    /// the owner code does, and the time is the real one. The caller saves after every try, so
    /// ending the program gives no new tries. Returns the key that the code made.
    fn try_recovery(&mut self, typed: &str, keys: &[Key]) -> Result<Key, No> {
        let real = self.real_now().ok_or_else(No::stopped)?;
        let book = &mut self.state.backup;
        if let Some(until) = book.typed_closed_until {
            let until = until.min(real + CLOSED_SECS);
            if real < until {
                book.typed_closed_until = Some(until);
                return Err(locked_words(until - real));
            }
            book.typed_closed_until = None;
            book.typed_wrong = 0;
        }
        let mut made: Vec<(u8, Option<String>)> = Vec::new();
        let mut right = None;
        for key in keys {
            let public = match made.iter().find(|(cost, _)| *cost == key.cost) {
                Some((_, public)) => public.clone(),
                None => {
                    let public = backup_file::public_of(typed, key.cost);
                    made.push((key.cost, public.clone()));
                    public
                }
            };
            if public.as_deref() == Some(key.public.as_str()) {
                right = Some(key.clone());
            }
        }
        if let Some(key) = right {
            book.typed_wrong = 0;
            return Ok(key);
        }
        book.typed_wrong += 1;
        if book.typed_wrong >= TRIES {
            book.typed_wrong = 0;
            book.typed_closed_until = Some(real + CLOSED_SECS);
            return Err(locked_words(CLOSED_SECS));
        }
        let left = TRIES - book.typed_wrong;
        Err(No {
            code: ErrorCode::CodeWrong,
            message: Both::new(
                "That is not the recovery code. Nothing was changed.",
                "Itu bukan kode pemulihannya. Tidak ada yang diubah.",
            ),
            next: Both {
                en: format!("Look at what you wrote down. Tries left: {left}."),
                id: format!("Lihat lagi yang Anda tulis. Sisa percobaan: {left}."),
            },
            why: None,
        })
    }

    /// The code typed back: from now on copies are locked with it.
    fn typed_back(&mut self, typed: &str, now: u64) -> Result<(), No> {
        let Some(pending) = self.state.backup.pending.clone() else {
            return Err(refuse([
                "There is no new code to type back. Make one first.",
                "Belum ada kode baru untuk diketik kembali. Buat dulu.",
            ]));
        };
        self.try_recovery(typed, std::slice::from_ref(&pending))?;
        let first = self.state.backup.keys.is_empty();
        self.state.backup.pending = None;
        self.state.backup.keys.push(pending);
        // Typing it back is the first check that it was written down right.
        self.state.backup.checked = Some(now);
        self.backup_receipt(
            if first {
                "backup_started"
            } else {
                "backup_code_changed"
            },
            now,
        )?;
        // The copy comes with it, and a failure of it is told, not hidden.
        let _ = self.copy_now(now);
        Ok(())
    }

    /// The code typed, to see that it still opens the newest copy. Nothing is changed but the day.
    fn check_copy_code(&mut self, typed: &str, now: u64) -> Result<String, No> {
        let Some(key) = self.state.backup.keys.last().cloned() else {
            return Err(refuse([
                "Copies are not set up yet.",
                "Salinan belum disiapkan.",
            ]));
        };
        self.try_recovery(typed, std::slice::from_ref(&key))?;
        let book = &self.state.backup;
        let (Some(newest), Some(folder)) = (book.copies.last(), book.folder.as_deref()) else {
            return Err(refuse([
                "There is no copy to look at yet.",
                "Belum ada salinan untuk dilihat.",
            ]));
        };
        let bytes = std::fs::read(Path::new(folder).join(&newest.name))
            .map_err(|e| refuse(why_words(disk::reason_of(&e))))?;
        let identity = backup_file::identity_of(typed, key.cost).ok_or_else(No::stopped)?;
        match backup_file::open_with(&bytes, &identity) {
            Ok(_) => {
                self.state.backup.checked = Some(now);
                let t = self.language();
                Ok(pick(
                    t,
                    "It opens: the newest copy can be read with this code.",
                    "Bisa dibuka: salinan terbaru bisa dibaca dengan kode ini.",
                )
                .to_string())
            }
            Err(backup_file::OpenError::WrongCode) => Err(refuse([
                "The newest copy was locked with an older code.",
                "Salinan terbaru dikunci dengan kode yang lebih lama.",
            ])),
            Err(_) => Err(refuse([
                "The newest copy does not open: it is damaged. Make a copy now.",
                "Salinan terbaru tidak bisa dibuka: rusak. Buat salinan sekarang.",
            ])),
        }
    }

    /// The owner code is forgotten: the recovery code makes a new one. Everything that ran by itself
    /// asks again, and Reeve stays locked. Five wrong recovery codes close it for five minutes.
    pub(crate) fn recover_call(&mut self, said: &Recover, now: u64) -> Result<Both, No> {
        self.must_be_set_up()?;
        if self.state.backup.keys.is_empty() {
            return Err(refuse([
                "No recovery code was made, so there is nothing to make a new owner code with.",
                "Belum ada kode pemulihan, jadi tidak ada yang bisa membuat kode pemilik baru.",
            ]));
        }
        let keys = self.state.backup.keys.clone();
        self.try_recovery(&said.recovery_code, &keys)?;
        let new = self.choose_owner_code(&said.new_owner_code)?;
        self.state
            .setup
            .as_mut()
            .ok_or_else(No::not_here)?
            .owner_code = new;
        self.backup_receipt("owner_code_recovered", now)?;
        self.everything_asks_again(now)?;
        Ok(Both::new(
            "You have a new owner code. Everything that ran by itself asks you again. Open Reeve with the new code.",
            "Kode pemilik baru sudah dibuat. Semua yang tadinya jalan sendiri bertanya lagi. Buka Reeve dengan kode baru.",
        ))
    }

    /// The receipt of a step of the copies: what, and when. Nothing of the code.
    pub(crate) fn backup_receipt(&mut self, action: &str, now: u64) -> Result<(), No> {
        let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
        let body = Body::Decision(DecisionBody {
            at: wib_timestamp(now as i64),
            workspace: "backup".into(),
            run_id: format!("backup-{action}-{now}"),
            agent: "backup".into(),
            conversation_id: "owner".into(),
            trace_hash: sha256_hex(action.as_bytes()),
            action: Some(action.into()),
            action_class: None,
            subject: None,
        });
        append_checked(ledger, &self.scanner, &body)
            .map(|_| ())
            .map_err(|e| No::stopped_by(&e))
    }
}

fn locked_words(secs: u64) -> No {
    let minutes = secs.div_ceil(60);
    No {
        code: ErrorCode::CodeLocked,
        message: Both::new(
            "Too many wrong codes. Nothing was changed.",
            "Terlalu banyak kode salah. Tidak ada yang diubah.",
        ),
        next: Both {
            en: format!("Try again after {minutes} minutes."),
            id: format!("Coba lagi setelah {minutes} menit."),
        },
        why: None,
    }
}
