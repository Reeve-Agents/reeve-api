//! The marker that tells an old Reeve that it is not the one any more (T-PL-965).
//!
//! A Reeve that was put back from a copy writes `reeve-current` into the folder of the copies: the
//! lineage, the epoch (how many times the lineage was put back), when, and a code made with the
//! chat key, which both Reeves have and nobody who only has the folder has. Every Reeve with copies
//! looks at it about once a minute. One that finds the same lineage with a higher epoch, and a code
//! that is right, is **retired**: it sends nothing and writes no copy, and says so in words.
//!
//! What it cannot do: an old Reeve that cannot read the folder (a laptop in a drawer, started later
//! without it) learns nothing. For that the folder that is not there for a day is a question
//! before anything leaves (`backup_run.rs`).

use crate::core::Core;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::fs;
use std::path::Path;

const FILE: &str = "reeve-current";
/// Looked at once a minute at most.
const LOOK_SECS: u64 = 60;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Marker {
    lineage: String,
    epoch: u64,
    at: u64,
    mac: String,
}

fn mac_of(key: &str, lineage: &str, epoch: u64, at: u64) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).expect("any length is a key");
    mac.update(format!("{FILE}\n{lineage}\n{epoch}\n{at}").as_bytes());
    mac.finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

impl Core {
    /// Writes the marker of this Reeve into the folder of the copies, when it was put back from a
    /// copy. Best effort: a folder that cannot be written is told by the copy that follows.
    pub(crate) fn write_marker(&mut self, now: u64) {
        let book = &self.state.backup;
        let (Some(folder), Some(lineage)) = (book.folder.as_deref(), book.lineage.as_deref())
        else {
            return;
        };
        if book.epoch == 0 || book.retired {
            return;
        }
        let marker = Marker {
            lineage: lineage.to_string(),
            epoch: book.epoch,
            at: now,
            mac: mac_of(&self.state.chat_key, lineage, book.epoch, now),
        };
        let Ok(text) = serde_json::to_vec(&marker) else {
            return;
        };
        let folder = Path::new(folder);
        let partial = folder.join(format!("{FILE}.partial"));
        // A marker that is already there for this epoch stays: its time is when it was first told.
        if read(folder).is_some_and(|m| m.lineage == marker.lineage && m.epoch == marker.epoch) {
            return;
        }
        if fs::write(&partial, text).is_ok() && fs::rename(&partial, folder.join(FILE)).is_err() {
            let _ = fs::remove_file(&partial);
        }
    }

    /// Looks at the marker. One from a later epoch of this lineage, with a right code, retires this
    /// Reeve for good.
    pub(crate) fn look_for_marker(&mut self, now: u64) {
        let real = self.real_now().unwrap_or(now);
        if real < self.marker_looked.saturating_add(LOOK_SECS) && self.marker_looked <= real {
            return;
        }
        self.marker_looked = real;
        let book = &self.state.backup;
        let (Some(folder), Some(lineage)) = (book.folder.as_deref(), book.lineage.as_deref())
        else {
            return;
        };
        if book.retired {
            return;
        }
        let Some(marker) = read(Path::new(folder)) else {
            return;
        };
        let right = marker.lineage == lineage
            && marker.epoch > book.epoch
            && marker.mac == mac_of(&self.state.chat_key, lineage, marker.epoch, marker.at);
        if right {
            self.state.backup.retired = true;
            self.state.backup.taken_over = Some(marker.at);
            let _ = self.backup_receipt("retired_by_marker", now);
        }
    }
}

/// The marker in the folder, when there is one that can be read.
fn read(folder: &Path) -> Option<Marker> {
    let bytes = fs::read(folder.join(FILE)).ok()?;
    if bytes.len() > 4096 {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}
