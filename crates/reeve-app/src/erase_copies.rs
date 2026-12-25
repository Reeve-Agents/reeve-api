//! T-PL-969, the copies: a locked copy cannot be changed, so it holds a person that was erased
//! after it was made. Two things make the erase real anyway (plan: "Erase one customer", "The
//! copies"): copies leave by age (at most 56 days), and a file `reeve-erased` in the folder of the
//! copies tells a restore who was erased since, so that they are erased again before the card.
//!
//! The file holds only codes (`K07`), when, and the keyed codes of the addresses of somebody who had
//! stopped, with a code made with the chat key (as the marker `reeve-current`): a file that somebody
//! else wrote erases nobody. It never holds a name, a number or an address.

use crate::core::Core;
use crate::plan::Both;
use crate::state::No;
use hmac::{Hmac, Mac};
use reeve_control::contact_stop::{mark_maybe_stopped, settle_maybe_stopped};
use reeve_control::memory_facts::ReceiptBook;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::Path;

pub const FILE: &str = "reeve-erased";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    alias: String,
    at: u64,
    keys: Vec<String>,
    mac: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Erased {
    entries: Vec<Entry>,
}

fn mac_of(key: &str, alias: &str, at: u64, keys: &[String]) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).expect("any length is a key");
    mac.update(format!("{FILE}\n{alias}\n{at}\n{}", keys.join(",")).as_bytes());
    mac.finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// What the file in `dir` says, without what was not written by this Reeve.
fn read(dir: &Path, chat_key: &str) -> Vec<Entry> {
    let Ok(text) = fs::read_to_string(dir.join(FILE)) else {
        return Vec::new();
    };
    let Ok(file) = serde_json::from_str::<Erased>(&text) else {
        return Vec::new();
    };
    let right = |e: &Entry| e.mac == mac_of(chat_key, &e.alias, e.at, &e.keys);
    file.entries.into_iter().filter(right).collect()
}

impl Core {
    /// Writes down in the folder of the copies that this person was erased. Best effort: when the
    /// folder cannot be written the owner is told, because an old copy would bring them back.
    pub(crate) fn write_erased(&mut self, alias: &str, at: u64, now: u64) -> bool {
        let Some(dir) = self.state.backup.folder.clone() else {
            return true;
        };
        let keys: Vec<String> = self
            .state
            .gone
            .iter()
            .find(|p| p.alias == alias)
            .map(|p| p.keys.iter().cloned().collect())
            .unwrap_or_default();
        let key = self.state.chat_key.clone();
        let mut entries = read(Path::new(&dir), &key);
        entries.retain(|e| e.alias != alias);
        let mac = mac_of(&key, alias, at, &keys);
        entries.push(Entry {
            alias: alias.to_string(),
            at,
            keys,
            mac,
        });
        if write(Path::new(&dir), &Erased { entries }).is_err() {
            self.tell_once(
                now,
                format!("erased-file:{alias}"),
                Both {
                    en: format!("{alias} is erased, but the folder of your copies could not be written. If you put an old copy back, erase them again."),
                    id: format!("{alias} sudah dihapus, tetapi folder salinan Anda tidak bisa ditulis. Jika Anda memulihkan salinan lama, hapus mereka lagi."),
                },
            );
            // Kept on the desk until the folder was there once and the note was written.
            let id = format!("note-erase-copies-{alias}");
            if !self.state.notes.iter().any(|n| n.id == id) {
                let text = format!("The note that {alias} was erased is not in the folder of your copies yet. Put the folder back; Reeve writes it then.");
                self.state.notes.push(crate::state::Note {
                    id,
                    automation: crate::erase::NOTE.into(),
                    name: Both::new("Erase", "Hapus"),
                    draft: false,
                    text,
                    shortages: BTreeSet::new(),
                    at: now,
                    open: true,
                    unanswered: 0,
                });
            }
            return false;
        }
        let id = format!("note-erase-copies-{alias}");
        if let Some(n) = self.state.notes.iter().position(|n| n.id == id) {
            let done = Both::new("Written", "Sudah ditulis");
            let _ = self.close_note(n, "note_closed", done, now);
        }
        true
    }

    /// The codes of this person in the note are the ones in the state now (after the older fast
    /// ones were made slow). The time of the erase stays what it was.
    pub(crate) fn rewrite_erased_keys(&mut self, alias: &str, now: u64) {
        let Some(dir) = self.state.backup.folder.clone() else {
            return;
        };
        let at = read(Path::new(&dir), &self.state.chat_key)
            .into_iter()
            .find(|e| e.alias == alias)
            .map_or(now, |e| e.at);
        if self.state.erased_note.contains_key(alias) {
            return;
        }
        if !self.write_erased(alias, at, now) {
            self.state.erased_note.insert(alias.to_string(), at);
        }
    }

    /// The note of somebody who was erased while the folder of the copies was away is written as
    /// soon as the folder is there again. Looked at every tick; it costs one look at the folder.
    pub(crate) fn write_pending_erased(&mut self, now: u64) -> Result<(), No> {
        let Some(dir) = self.state.backup.folder.clone() else {
            return Ok(());
        };
        if self.state.erased_note.is_empty() || !Path::new(&dir).is_dir() {
            return Ok(());
        }
        for (alias, at) in self.state.erased_note.clone() {
            if self.write_erased(&alias, at, now) {
                self.state.erased_note.remove(&alias);
                self.save()?;
            }
        }
        Ok(())
    }

    /// Of a copy that was put back: erases again everybody whom the file next to the copy names and
    /// who was erased after the copy was made. Returns how many.
    pub(crate) fn erase_again(&mut self, dir: &Path, taken: u64, now: u64) -> Result<u32, No> {
        let mut done = Vec::new();
        for entry in read(dir, &self.state.chat_key) {
            let here = self.state.people.iter().chain(&self.state.gone);
            let person = here.into_iter().find(|p| p.alias == entry.alias);
            let Some(person) = person.filter(|p| !p.erased && entry.at >= taken) else {
                continue;
            };
            let person = person.clone();
            let keys: BTreeSet<String> = entry.keys.iter().cloned().collect();
            // They had stopped: this copy has no receipt of it, so it is written here.
            if !keys.is_empty() {
                let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
                let mut book = ReceiptBook {
                    ledger,
                    scanner: &self.scanner,
                    now: Some(now),
                };
                mark_maybe_stopped(&mut book, &entry.alias, now).map_err(|e| No::stopped_by(&e))?;
                settle_maybe_stopped(&mut book, &entry.alias, true, now)
                    .map_err(|e| No::stopped_by(&e))?;
            }
            let erased = self.erase_now(&entry.alias, person, now, &keys)?;
            done.push((entry.alias.clone(), erased));
        }
        self.finish_erasing_with(false)?;
        let count = u32::try_from(done.len()).unwrap_or(u32::MAX);
        for (alias, erased) in done {
            self.verify_erased(&alias, erased, now)?;
        }
        Ok(count)
    }
}

/// The file is written beside the old one and takes its name when whole.
fn write(dir: &Path, file: &Erased) -> std::io::Result<()> {
    let text = serde_json::to_string(file)?;
    let next = dir.join(format!("{FILE}.next"));
    let _ = fs::remove_file(&next);
    let mut out = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&next)?;
    out.write_all(text.as_bytes())?;
    out.sync_all()?;
    fs::rename(&next, dir.join(FILE))?;
    fs::File::open(dir)?.sync_all()
}
