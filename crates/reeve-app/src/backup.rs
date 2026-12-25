//! T-PL-964: a copy of the workspace that is locked, in a folder the owner chose. The plan is
//! `docs/06-design/delivery/INC-4R-plan.md`, "Backup and restore".
//!
//! This step holds what the screens read: what is kept in the state, the view, and the words. The
//! file itself, the schedule and the restore come in the steps after it. Until then the calls that
//! change something answer in words that they are not switched on.

use crate::api::Tongue;
use crate::api::{BackupMode, BackupView, CodeRow, CopyKind, CopyRow};
use crate::core::Core;
use crate::words::{moment, pick};
use serde::{Deserialize, Serialize};

/// Three days without a copy that worked, and the day says so.
pub const LATE_AFTER_SECS: u64 = 3 * 86_400;
/// "Later" is asked again after a week.
pub const LATER_SECS: u64 = 7 * 86_400;

/// A public key that locks copies, from the day it was made. Never the code it was made from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Key {
    /// The public half, as `age` writes it.
    pub public: String,
    /// The cost of the slow function that made the key pair from the code (a power of two).
    pub cost: u8,
    pub since: u64,
}

/// One copy that is in the folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Copy {
    pub at: u64,
    pub kind: CopyKind,
    pub kb: u64,
    /// The file name, without the folder.
    pub name: String,
}

/// What the state keeps of the backup. No secret is in it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct BackupBook {
    pub folder: Option<String>,
    /// Oldest first. The last one locks the copies now.
    pub keys: Vec<Key>,
    /// Made and shown once, not typed back yet.
    pub pending: Option<Key>,
    pub last_worked: Option<u64>,
    pub last_try: Option<u64>,
    /// Fixed words of why the last try failed.
    pub reason: Option<String>,
    pub later_until: Option<u64>,
    pub only_reeve_until: Option<u64>,
    pub checked: Option<u64>,
    /// How many copies were made, for the name of the next.
    pub generation: u64,
    pub copies: Vec<Copy>,
    /// Another Reeve took over from a copy: this one writes nothing (T-PL-965).
    pub retired: bool,
    /// When the Reeve that took over wrote its marker.
    pub taken_over: Option<u64>,
    /// Random, made with the first copy: copies of one Reeve are told from another.
    pub lineage: Option<String>,
    /// How many times the lineage was restored (T-PL-965).
    pub epoch: u64,
    /// How many receipts the last copy held: more receipts is something that matters.
    pub copied_receipts: usize,
    /// Wrong tries at typing the new code back, and until when none is taken.
    pub typed_wrong: u8,
    pub typed_closed_until: Option<u64>,
    /// Since when the folder could not be found.
    pub gone_since: Option<u64>,
    /// A copy is made at the next look, whatever the schedule says.
    pub due_now: bool,
}

impl Core {
    pub fn backup_view(&self, t: Tongue) -> BackupView {
        let now = self.now().unwrap_or_default();
        let book = &self.state.backup;
        let mode = if book.retired {
            BackupMode::Retired
        } else if book.pending.is_some() {
            BackupMode::NeedsTypedBack
        } else if book.keys.is_empty() && book.folder.is_some() {
            BackupMode::NeedsCode
        } else if book.keys.is_empty() {
            BackupMode::Off
        } else if book
            .last_worked
            .is_some_and(|at| now.saturating_sub(at) <= LATE_AFTER_SECS)
        {
            BackupMode::Working
        } else {
            BackupMode::Late
        };
        let one_approved = self.state.automations.iter().any(|a| a.approved.is_some());
        let asks = matches!(mode, BackupMode::Off)
            && one_approved
            && book.later_until.is_none_or(|until| now >= until)
            || matches!(mode, BackupMode::Late);
        let late = if matches!(mode, BackupMode::Late) {
            let never = book.last_worked.is_none();
            let how = match (never, book.reason.as_deref()) {
                (_, Some("folder_gone")) => (
                    "the folder is not there. Choose the folder again, or plug the disk in.",
                    "foldernya tidak ada. Pilih folder lagi, atau sambungkan disknya.",
                ),
                (_, Some("disk_full")) => (
                    "the disk is full. Make room, or choose another folder.",
                    "disknya penuh. Kosongkan ruang, atau pilih folder lain.",
                ),
                (_, Some("no_right")) => (
                    "Reeve may not write in the folder. Choose another folder.",
                    "Reeve tidak boleh menulis di folder itu. Pilih folder lain.",
                ),
                _ => ("choose the folder again.", "pilih folder lagi."),
            };
            let (en, id) = if never {
                ("No copy has worked yet", "Belum ada salinan yang berhasil")
            } else {
                (
                    "No copy has worked for 3 days",
                    "Sudah 3 hari tidak ada salinan yang berhasil",
                )
            };
            format!("{}: {}", pick(t, en, id), pick(t, how.0, how.1))
                .replace(": choose", ". Choose")
                .replace(": pilih", ". Pilih")
        } else {
            String::new()
        };
        let taken_over = match book.taken_over {
            Some(at) => pick(
                t,
                "Another Reeve took over on {when}. This one sends nothing and writes no copies.",
                "Reeve lain mengambil alih pada {when}. Yang ini tidak mengirim apa pun dan tidak menulis salinan.",
            )
            .replace("{when}", &moment(at, t).text),
            None => pick(
                t,
                "Another Reeve took over from a copy. This one writes no copies and sends nothing.",
                "Reeve lain mengambil alih dari sebuah salinan. Yang ini tidak menulis salinan dan tidak mengirim apa pun.",
            )
            .to_string(),
        };
        let message = match mode {
            BackupMode::Off => pick(
                t,
                "Reeve can keep a locked copy of your records in a folder you choose, so that a lost or broken computer is not the end of it. Nothing is copied yet.",
                "Reeve bisa menyimpan salinan terkunci dari catatan Anda di folder pilihan Anda, supaya komputer yang hilang atau rusak bukan akhir segalanya. Belum ada yang disalin.",
            ),
            BackupMode::NeedsCode => pick(
                t,
                "The folder is chosen. Next Reeve makes a recovery code. You will see it once.",
                "Foldernya sudah dipilih. Berikutnya Reeve membuat kode pemulihan. Anda hanya melihatnya sekali.",
            ),
            BackupMode::NeedsTypedBack => pick(
                t,
                "Type the recovery code back, to be sure that you wrote it down right. No copy is made before that.",
                "Ketik kembali kode pemulihan, untuk memastikan Anda menuliskannya dengan benar. Belum ada salinan yang dibuat sebelum itu.",
            ),
            BackupMode::Working => pick(
                t,
                "Your records are copied each day, and again within the hour after something that matters.",
                "Catatan Anda disalin tiap hari, dan lagi dalam satu jam setelah sesuatu yang penting.",
            ),
            BackupMode::Late => late.as_str(),
            BackupMode::Retired => taken_over.as_str(),
        }
        .to_string();
        let day = |at: u64| moment(at, t);
        let key_words = |from: u64, to: Option<u64>| match to {
            Some(to) => pick(
                t,
                "Copies from {a} to {b} need this code.",
                "Salinan dari {a} sampai {b} memakai kode ini.",
            )
            .replace("{a}", &day(from).text)
            .replace("{b}", &day(to).text),
            None => pick(
                t,
                "All copies since {a} need this code.",
                "Semua salinan sejak {a} memakai kode ini.",
            )
            .replace("{a}", &day(from).text),
        };
        let codes: Vec<CodeRow> = book
            .keys
            .iter()
            .enumerate()
            .rev()
            .map(|(i, key)| CodeRow {
                since: day(key.since),
                current: i + 1 == book.keys.len(),
                words: key_words(key.since, book.keys.get(i + 1).map(|k| k.since)),
            })
            .collect();
        let copies: Vec<CopyRow> = book
            .copies
            .iter()
            .rev()
            .map(|c| CopyRow {
                at: day(c.at),
                kind: c.kind,
                kb: c.kb,
            })
            .collect();
        BackupView {
            revision: self.state.revision,
            mode,
            message,
            asks,
            folder: book.folder.clone(),
            warning: self.backup_warning(t),
            last_worked: book.last_worked.map(day),
            last_try: book.last_try.map(day),
            reason: book.reason.clone(),
            next_copy: self.next_copy_at(now).map(day),
            copies,
            codes,
            checked: book.checked.map(day),
            check_due: !book.keys.is_empty()
                && book
                    .checked
                    .is_none_or(|at| now.saturating_sub(at) > 30 * 86_400),
            question: self.backup_question(now, t),
            lost_code: lost_code(t).into(),
        }
    }

    /// The folder is on the disk that Reeve lives on: a lost disk takes the copies with it.
    fn backup_warning(&self, t: Tongue) -> Option<String> {
        let folder = self.state.backup.folder.as_deref()?;
        let same =
            crate::backup_write::same_disk(std::path::Path::new(folder), self.workspace.folder())?;
        same.then(|| {
            pick(
                t,
                "This folder is on the same disk as Reeve. If that disk is lost or broken, the copies are lost with it. A folder that a cloud service already syncs is safer.",
                "Folder ini ada di disk yang sama dengan Reeve. Jika disk itu hilang atau rusak, salinannya ikut hilang. Folder yang sudah disinkronkan layanan cloud lebih aman.",
            )
            .to_string()
        })
    }
}

/// What happens when the recovery code is lost. Shown before the code and after it.
pub fn lost_code(t: Tongue) -> &'static str {
    pick(
        t,
        "If you lose the recovery code and this computer, nobody can open your copies, also not the makers of Reeve. Write it down and keep it away from this computer.",
        "Jika Anda kehilangan kode pemulihan dan komputer ini, tidak ada yang bisa membuka salinan Anda, juga bukan pembuat Reeve. Tulis dan simpan jauh dari komputer ini.",
    )
}
