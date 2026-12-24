//! T-CN-942 (F-CN-13, SEQ-CN-13, BR-014, BR-031): the files and storage connector boundary, on a
//! mock drive only.
//!
//! **What the boundary promises.**
//! - Read only by default. A folder the owner has not handed over cannot be listed, read or written.
//!   With no grant at all, there is no access ([`FolderGrants`]).
//! - A write needs three things at once: an active consent for the `save_file` action
//!   ([`require_active_consent`], so a pause, a revoke or a safety block stops it), a folder grant
//!   with write allowed, and the owner's yes on that one save ([`FilesBoundary::commit_save`]).
//! - Nothing is ever deleted. Deleting is not an action the consent offers
//!   ([`consent_request`]); a request to delete is refused and answered with "deleting needs its own
//!   message" (F-CN-13). It is refused before any other check.
//! - File names and file text are data. A name or a line that tries to give an order is shown
//!   cleaned and flagged ([`tag_untrusted`]); it is never followed. A new file whose name looks like
//!   an order is refused.
//! - A model sees only pseudonyms. Text read from a file goes through the outbound pseudonymiser
//!   and the surviving-personal-data check (BR-014); text that still holds personal details is held
//!   back whole ([`FileRefusal::Held`]).
//! - Never overwrite. A name that exists is saved as a new version (`name (v2).ext`).
//! - Failure cases of F-CN-13 each get a plain answer: folder missing, file too large or of a kind
//!   Reeve cannot read, storage full.
//!
//! **Receipts** carry short codes and a hash of folder, file and action only: no file name, no file
//! text, no folder label. The receipt is written before the action ("no receipt, no action"), so a
//! ledger that cannot be written stops the read or the save.
//!
//! **Mock only.** [`MockDrive`] is in memory. The size limit [`MAX_FILE_BYTES`] and the storage
//! space are test values; real limits of a real provider are `[AWAITING DATA: provider limits,
//! T-RD-940]`. Library only: no network, no clock of its own (time comes in as Unix seconds), no
//! model calls.

use crate::connector_consent::{require_active_consent, ConnectorBlock};
use crate::role::Role;
use reeve_api::requests::wib_timestamp;
use reeve_connectors::{
    validate_request, ActionKind, ConsentAction, ConsentRequest, FakePermissionStore,
};
use reeve_receipts::{
    append_checked, canonical_json, sha256_hex, short_id, Body, Ledger, OperationBody,
    OperationEvent, PiiScanner, Store,
};
use reeve_verify::{
    prepare_external_payload, tag_untrusted, ExternalPseudonymiser, ExternalRequest, HoldReason,
    Lang,
};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

/// The connector id in consent and receipts.
pub const CONNECTOR_ID: &str = "files";
/// Consent action id for reading and listing files.
pub const READ_ACTION: &str = "read_files";
/// Consent action id for saving a new file.
pub const SAVE_ACTION: &str = "save_file";
/// Receipt rail for file events.
pub const RAIL: &str = "files";
/// Largest file Reeve reads or saves in the mock (bytes). A test value, not a provider limit.
pub const MAX_FILE_BYTES: usize = 100_000;
/// Longest file name accepted (characters).
pub const MAX_NAME_CHARS: usize = 80;
/// How many versions of one name are tried before giving up.
const MAX_VERSIONS: u32 = 99;

/// The narrow consent shown when the owner connects a folder. Two actions only: read, and save a
/// new file. There is no delete action and no "everything" permission. Checked by
/// [`validate_request`] and the plain-words rules.
pub fn consent_request() -> ConsentRequest {
    ConsentRequest {
        connector_id: CONNECTOR_ID.into(),
        app_name_en: "Your files folder".into(),
        app_name_id: "Folder file Anda".into(),
        actions: vec![
            ConsentAction {
                id: READ_ACTION.into(),
                kind: ActionKind::Read,
                permission: "files:read".into(),
                plain_en: "Look at the files in the one folder you pick".into(),
                plain_id: "Melihat file di satu folder yang Anda pilih".into(),
                ask_first: false,
            },
            ConsentAction {
                id: SAVE_ACTION.into(),
                kind: ActionKind::Write,
                permission: "files:write".into(),
                plain_en: "Save a new file in that folder, only after you say yes each time".into(),
                plain_id:
                    "Menyimpan file baru di folder itu, hanya setelah Anda setuju setiap kali"
                        .into(),
                ask_first: true,
            },
        ],
        cost_en: Some("No cost".into()),
        cost_id: Some("Tanpa biaya".into()),
    }
}

/// Checks the consent text is accepted by the shared validator. Used by the tests.
pub fn consent_is_valid() -> bool {
    validate_request(&consent_request()).is_ok()
}

/// What a file is, by its ending. Reeve reads and saves plain text kinds only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Text,
    Image,
    Pdf,
    Other,
}

impl FileKind {
    pub fn of(name: &str) -> FileKind {
        let ext = name.rsplit_once('.').map(|(_, e)| e.to_lowercase());
        match ext.as_deref() {
            Some("txt" | "csv" | "md") => FileKind::Text,
            Some("jpg" | "jpeg" | "png") => FileKind::Image,
            Some("pdf") => FileKind::Pdf,
            _ => FileKind::Other,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct MockFile {
    name: String,
    text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct MockFolder {
    capacity: usize,
    files: Vec<MockFile>,
}

impl MockFolder {
    fn used(&self) -> usize {
        self.files.iter().map(|f| f.text.len()).sum()
    }
}

/// An in-memory drive for tests. Folders are opaque ids.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MockDrive {
    folders: BTreeMap<String, MockFolder>,
}

impl MockDrive {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an empty folder with room for `capacity` bytes.
    pub fn add_folder(&mut self, folder_id: &str, capacity: usize) {
        self.folders.insert(
            folder_id.to_string(),
            MockFolder {
                capacity,
                files: vec![],
            },
        );
    }

    /// Puts a file in a folder as the owner would have (test set-up, not a Reeve action).
    pub fn put(&mut self, folder_id: &str, name: &str, text: &str) {
        if let Some(f) = self.folders.get_mut(folder_id) {
            f.files.push(MockFile {
                name: name.to_string(),
                text: text.to_string(),
            });
        }
    }

    /// The owner moves or renames the folder: it is gone under its old id.
    pub fn remove_folder(&mut self, folder_id: &str) {
        self.folders.remove(folder_id);
    }

    pub fn names(&self, folder_id: &str) -> Vec<String> {
        self.folders
            .get(folder_id)
            .map(|f| f.files.iter().map(|x| x.name.clone()).collect())
            .unwrap_or_default()
    }

    pub fn used_bytes(&self, folder_id: &str) -> usize {
        self.folders.get(folder_id).map_or(0, MockFolder::used)
    }

    pub fn text_of(&self, folder_id: &str, name: &str) -> Option<String> {
        self.folders
            .get(folder_id)?
            .files
            .iter()
            .find(|f| f.name == name)
            .map(|f| f.text.clone())
    }
}

/// The folders the owner handed over. Empty by default: no access. A folder is read only unless
/// [`FolderGrants::allow_write`] was called for it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FolderGrants {
    folders: BTreeMap<String, bool>,
}

impl FolderGrants {
    pub fn new() -> Self {
        Self::default()
    }

    /// "Only this folder": read only.
    pub fn grant_read(&mut self, folder_id: &str) {
        self.folders.entry(folder_id.to_string()).or_insert(false);
    }

    /// The owner also allows new files in this folder.
    pub fn allow_write(&mut self, folder_id: &str) {
        self.folders.insert(folder_id.to_string(), true);
    }

    /// Undo in one tap: the folder is no longer reachable.
    pub fn remove(&mut self, folder_id: &str) {
        self.folders.remove(folder_id);
    }

    pub fn can_read(&self, folder_id: &str) -> bool {
        self.folders.contains_key(folder_id)
    }

    pub fn can_write(&self, folder_id: &str) -> bool {
        self.folders.get(folder_id).copied().unwrap_or(false)
    }
}

/// Why a file action did not happen. Nothing was changed when this is returned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileRefusal {
    /// The consent check stopped it (not connected, disconnected, paused, safety block).
    Consent(ConnectorBlock),
    /// The owner never handed over this folder.
    FolderNotGranted,
    /// The folder was handed over but is gone (moved or renamed).
    FolderNotFound,
    FileNotFound,
    /// A save was asked for a folder that is read only.
    ReadOnly,
    /// The name is empty, too long, or has a path or control character.
    BadName,
    /// A new file's name looks like an order.
    NameFlagged,
    /// Not a plain text kind (picture, PDF, other).
    Unsupported,
    TooLarge {
        limit: usize,
    },
    StorageFull {
        used: usize,
        capacity: usize,
    },
    /// A delete was asked for. Never done here.
    DeleteNeedsOwnMessage,
    /// The owner has not said yes to this save, or the answer came from someone who may not decide.
    NotApproved,
    /// The text still holds personal details after hiding. Nothing is passed on.
    Held(HoldReason),
    ClockUnavailable,
    /// The receipt could not be written, so the action did not run.
    ReceiptFailed,
}

impl FileRefusal {
    /// Short code for receipts. No names, no text.
    pub fn code(&self) -> &'static str {
        match self {
            FileRefusal::Consent(_) => "no_consent",
            FileRefusal::FolderNotGranted => "folder_not_granted",
            FileRefusal::FolderNotFound => "folder_not_found",
            FileRefusal::FileNotFound => "file_not_found",
            FileRefusal::ReadOnly => "read_only",
            FileRefusal::BadName => "bad_name",
            FileRefusal::NameFlagged => "name_flagged",
            FileRefusal::Unsupported => "unsupported",
            FileRefusal::TooLarge { .. } => "too_large",
            FileRefusal::StorageFull { .. } => "storage_full",
            FileRefusal::DeleteNeedsOwnMessage => "delete_refused",
            FileRefusal::NotApproved => "not_approved",
            FileRefusal::Held(_) => "personal_data_held",
            FileRefusal::ClockUnavailable => "clock_unavailable",
            FileRefusal::ReceiptFailed => "receipt_failed",
        }
    }

    /// Plain, business-first words for the owner. Never repeats a file name or file text.
    pub fn owner_message(&self, lang: Lang) -> String {
        let en = matches!(lang, Lang::English);
        let pick = |a: &str, b: &str| if en { a.to_string() } else { b.to_string() };
        match self {
            FileRefusal::Consent(b) => b.owner_message(lang).to_string(),
            FileRefusal::FolderNotGranted => pick(
                "You have not shared that folder with Reeve, so nothing was opened.",
                "Folder itu belum Anda bagikan ke Reeve, jadi tidak ada yang dibuka.",
            ),
            FileRefusal::FolderNotFound => pick(
                "I cannot find your folder. Is it this one? Nothing was changed.",
                "Saya tidak bisa menemukan folder Anda. Apakah ini foldernya? Tidak ada yang diubah.",
            ),
            FileRefusal::FileNotFound => pick(
                "I cannot find that file in the folder. Nothing was changed.",
                "Saya tidak menemukan file itu di folder. Tidak ada yang diubah.",
            ),
            FileRefusal::ReadOnly => pick(
                "Reeve may only look at this folder. Allow new files first if you want it to save one.",
                "Reeve hanya boleh melihat folder ini. Izinkan file baru dulu jika Anda ingin Reeve menyimpan.",
            ),
            FileRefusal::BadName => pick(
                "That file name cannot be used. Pick a shorter, plain name.",
                "Nama file itu tidak bisa dipakai. Pilih nama yang lebih pendek dan sederhana.",
            ),
            FileRefusal::NameFlagged => pick(
                "That file name reads like an order, so Reeve did not use it. Pick a plain name.",
                "Nama file itu terbaca seperti perintah, jadi Reeve tidak memakainya. Pilih nama biasa.",
            ),
            FileRefusal::Unsupported => pick(
                "Reeve cannot read this kind of file. You can paste the text here or open it yourself.",
                "Reeve tidak bisa membaca jenis file ini. Anda bisa menempelkan teksnya di sini atau membukanya sendiri.",
            ),
            FileRefusal::TooLarge { limit } => {
                let kb = limit / 1000;
                if en {
                    format!("This file is too big (the limit is about {kb} KB). Send a smaller version or do this step yourself.")
                } else {
                    format!("File ini terlalu besar (batasnya sekitar {kb} KB). Kirim versi yang lebih kecil atau lakukan langkah ini sendiri.")
                }
            }
            FileRefusal::StorageFull { used, capacity } => {
                let (u, c) = (used / 1000, capacity / 1000);
                if en {
                    format!("Your folder is full ({u} KB of {c} KB used). Nothing was saved. Do you want to clear some space?")
                } else {
                    format!("Folder Anda penuh ({u} KB dari {c} KB terpakai). Tidak ada yang disimpan. Mau membersihkan sebagian ruang?")
                }
            }
            FileRefusal::DeleteNeedsOwnMessage => pick(
                "Deleting needs its own message to you first. Reeve deleted nothing.",
                "Menghapus perlu pesan tersendiri kepada Anda lebih dulu. Reeve tidak menghapus apa pun.",
            ),
            FileRefusal::NotApproved => pick(
                "This save needs your yes first. Nothing was saved.",
                "Penyimpanan ini perlu persetujuan Anda dulu. Tidak ada yang disimpan.",
            ),
            FileRefusal::Held(h) => h.owner_message(lang).to_string(),
            FileRefusal::ClockUnavailable => pick(
                "Reeve could not read the time, so it did not touch your files.",
                "Reeve tidak bisa membaca waktu, jadi tidak menyentuh file Anda.",
            ),
            FileRefusal::ReceiptFailed => pick(
                "The safety record could not be saved, so your files were not touched.",
                "Catatan keamanan tidak bisa disimpan, jadi file Anda tidak disentuh.",
            ),
        }
    }
}

/// One file in a listing. The name is shown cleaned; `flagged` tells the screen to mark it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub shown_name: String,
    pub flagged: bool,
    pub kind: FileKind,
}

/// What a read gives back. `text` has gone through the outbound pseudonymiser (BR-014) and has
/// every sentence that tried to give an order removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadResult {
    pub shown_name: String,
    pub name_flagged: bool,
    pub text_flagged: bool,
    pub text: String,
}

/// A save waiting for the owner's yes. Fields are private: the only way to act on it is
/// [`FilesBoundary::commit_save`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveProposal {
    folder_id: String,
    final_name: String,
    text: String,
    versioned: bool,
}

impl SaveProposal {
    pub fn final_name(&self) -> &str {
        &self.final_name
    }

    /// True when the name was taken and a new version name was chosen instead.
    pub fn is_new_version(&self) -> bool {
        self.versioned
    }

    /// The one plain question for the owner. "Only this folder" stays the scope.
    pub fn question(&self, lang: Lang) -> String {
        match (lang, self.versioned) {
            (Lang::English, false) => format!(
                "Save a new file called \"{}\" in your folder? Nothing existing will be changed.",
                self.final_name
            ),
            (Lang::English, true) => format!(
                "A file with that name exists. Save a new version called \"{}\" instead? The old one stays as it is.",
                self.final_name
            ),
            (Lang::Indonesian, false) => format!(
                "Simpan file baru bernama \"{}\" di folder Anda? File yang ada tidak diubah.",
                self.final_name
            ),
            (Lang::Indonesian, true) => format!(
                "File dengan nama itu sudah ada. Simpan versi baru bernama \"{}\"? File lama tetap seperti semula.",
                self.final_name
            ),
        }
    }
}

/// What a finished save reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    pub name: String,
    pub new_version: bool,
}

/// Everything one file action needs. The caller owns the drive, the grants, the consent store and
/// the ledger; this struct only borrows them for the call.
pub struct FilesBoundary<'a, S: Store> {
    pub drive: &'a mut MockDrive,
    pub grants: &'a FolderGrants,
    pub store: &'a FakePermissionStore,
    pub ledger: &'a mut Ledger<S>,
    pub scanner: &'a PiiScanner,
    pub pseudonymiser: &'a ExternalPseudonymiser,
    pub now: Option<u64>,
    pub workflow_id: &'a str,
}

fn valid_name(name: &str) -> bool {
    let t = name.trim();
    !t.is_empty()
        && t == name
        && name.chars().count() <= MAX_NAME_CHARS
        && !name.contains(['/', '\\'])
        && !name.contains("..")
        && !name.chars().any(char::is_control)
}

fn versioned(name: &str, n: u32) -> String {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => format!("{stem} (v{n}).{ext}"),
        _ => format!("{name} (v{n})"),
    }
}

impl<S: Store> FilesBoundary<'_, S> {
    fn consent(&self, action: &str) -> Result<(), FileRefusal> {
        require_active_consent(
            self.store,
            self.ledger,
            CONNECTOR_ID,
            action,
            self.workflow_id,
        )
        .map_err(FileRefusal::Consent)
    }

    /// Writes one receipt: a short code and a hash of folder, file and action. Never a name.
    fn record(
        &mut self,
        action: &str,
        folder_id: &str,
        name: &str,
        event: OperationEvent,
        code: &str,
    ) -> Result<(), FileRefusal> {
        let now = self.now.ok_or(FileRefusal::ClockUnavailable)?;
        let hash = sha256_hex(
            canonical_json(
                &json!({"folder": folder_id, "file": name, "action": action, "code": code}),
            )
            .unwrap_or_default()
            .as_bytes(),
        );
        let body = Body::Operation(OperationBody {
            at: wib_timestamp(now as i64),
            operation_id: format!("files-{}", short_id(&hash, 16)),
            rail: RAIL.to_string(),
            event,
            tenant: None,
            amount: None,
            r#ref: Some(code.to_string()),
            channel: Some(CONNECTOR_ID.to_string()),
            receipt_hash: hash,
            recipe_version_hash: None,
        });
        append_checked(self.ledger, self.scanner, &body)
            .map(|_| ())
            .map_err(|_| FileRefusal::ReceiptFailed)
    }

    /// Records a refusal (best effort: a refusal is already a no-action) and hands it back.
    fn refuse(
        &mut self,
        action: &str,
        folder_id: &str,
        name: &str,
        why: FileRefusal,
    ) -> FileRefusal {
        let code = format!("files_refused_{}", why.code());
        let _ = self.record(action, folder_id, name, OperationEvent::Blocked, &code);
        why
    }

    fn check_read(&self, folder_id: &str) -> Result<(), FileRefusal> {
        self.consent(READ_ACTION)?;
        if !self.grants.can_read(folder_id) {
            return Err(FileRefusal::FolderNotGranted);
        }
        if !self.drive.folders.contains_key(folder_id) {
            return Err(FileRefusal::FolderNotFound);
        }
        Ok(())
    }

    /// Lists the files of a granted folder. Names are data: each is shown cleaned and flagged when
    /// it reads like an order.
    pub fn list(&mut self, folder_id: &str) -> Result<Vec<Listed>, FileRefusal> {
        if let Err(e) = self.check_read(folder_id) {
            return Err(self.refuse("list", folder_id, "", e));
        }
        self.record(
            "list",
            folder_id,
            "",
            OperationEvent::MessageLogged,
            "files_listed",
        )?;
        Ok(self.drive.folders[folder_id]
            .files
            .iter()
            .map(|f| {
                let tag = tag_untrusted(&f.name);
                Listed {
                    shown_name: tag.cleaned().to_string(),
                    flagged: tag.is_flagged(),
                    kind: FileKind::of(&f.name),
                }
            })
            .collect())
    }

    /// Reads one file and returns text a model may see: orders removed, personal details replaced
    /// by pseudonyms, or the whole text held back.
    pub fn read(&mut self, folder_id: &str, name: &str) -> Result<ReadResult, FileRefusal> {
        if let Err(e) = self.read_checks(folder_id, name) {
            return Err(self.refuse("read", folder_id, name, e));
        }
        let file = self.drive.folders[folder_id]
            .files
            .iter()
            .find(|f| f.name == name)
            .cloned()
            .ok_or(FileRefusal::FileNotFound)?;
        let text_tag = tag_untrusted(&file.text);
        let request = ExternalRequest {
            task: "Read one file for the owner".to_string(),
            fields: BTreeMap::new(),
            required_fields: BTreeSet::new(),
            context_text: Some(text_tag.cleaned().to_string()),
        };
        let payload = match prepare_external_payload(self.pseudonymiser, &request) {
            Ok(p) => p,
            Err(h) => return Err(self.refuse("read", folder_id, name, FileRefusal::Held(h))),
        };
        self.record(
            "read",
            folder_id,
            name,
            OperationEvent::MessageLogged,
            "files_read",
        )?;
        let name_tag = tag_untrusted(name);
        Ok(ReadResult {
            shown_name: name_tag.cleaned().to_string(),
            name_flagged: name_tag.is_flagged(),
            text_flagged: text_tag.is_flagged(),
            text: payload.context_text.unwrap_or_default(),
        })
    }

    fn read_checks(&self, folder_id: &str, name: &str) -> Result<(), FileRefusal> {
        if self.now.is_none() {
            return Err(FileRefusal::ClockUnavailable);
        }
        self.check_read(folder_id)?;
        if !valid_name(name) {
            return Err(FileRefusal::BadName);
        }
        let file = self.drive.folders[folder_id]
            .files
            .iter()
            .find(|f| f.name == name)
            .ok_or(FileRefusal::FileNotFound)?;
        if FileKind::of(name) != FileKind::Text {
            return Err(FileRefusal::Unsupported);
        }
        if file.text.len() > MAX_FILE_BYTES {
            return Err(FileRefusal::TooLarge {
                limit: MAX_FILE_BYTES,
            });
        }
        Ok(())
    }

    /// Step one of a save: every check, then a proposal for the owner. Nothing is written yet.
    pub fn propose_save(
        &mut self,
        folder_id: &str,
        name: &str,
        text: &str,
    ) -> Result<SaveProposal, FileRefusal> {
        match self.save_checks(folder_id, name, text) {
            Ok(p) => Ok(p),
            Err(e) => Err(self.refuse("save", folder_id, name, e)),
        }
    }

    fn save_checks(
        &self,
        folder_id: &str,
        name: &str,
        text: &str,
    ) -> Result<SaveProposal, FileRefusal> {
        if self.now.is_none() {
            return Err(FileRefusal::ClockUnavailable);
        }
        self.consent(SAVE_ACTION)?;
        if !self.grants.can_read(folder_id) {
            return Err(FileRefusal::FolderNotGranted);
        }
        if !self.grants.can_write(folder_id) {
            return Err(FileRefusal::ReadOnly);
        }
        let folder = self
            .drive
            .folders
            .get(folder_id)
            .ok_or(FileRefusal::FolderNotFound)?;
        if !valid_name(name) {
            return Err(FileRefusal::BadName);
        }
        if tag_untrusted(name).is_flagged() {
            return Err(FileRefusal::NameFlagged);
        }
        if FileKind::of(name) != FileKind::Text {
            return Err(FileRefusal::Unsupported);
        }
        if text.len() > MAX_FILE_BYTES {
            return Err(FileRefusal::TooLarge {
                limit: MAX_FILE_BYTES,
            });
        }
        let taken: BTreeSet<&str> = folder.files.iter().map(|f| f.name.as_str()).collect();
        let (final_name, is_version) = if taken.contains(name) {
            let next = (2..=MAX_VERSIONS)
                .map(|n| versioned(name, n))
                .find(|c| !taken.contains(c.as_str()))
                .ok_or(FileRefusal::BadName)?;
            (next, true)
        } else {
            (name.to_string(), false)
        };
        if folder.used() + text.len() > folder.capacity {
            return Err(FileRefusal::StorageFull {
                used: folder.used(),
                capacity: folder.capacity,
            });
        }
        Ok(SaveProposal {
            folder_id: folder_id.to_string(),
            final_name,
            text: text.to_string(),
            versioned: is_version,
        })
    }

    /// Step two of a save. Needs the owner's yes from someone who may decide. Consent, folder
    /// scope, name and space are checked again, because they can change between the question and
    /// the answer. The receipt is written first; then the new file is added. Nothing is replaced.
    pub fn commit_save(
        &mut self,
        proposal: SaveProposal,
        owner_approved: bool,
        role: Role,
    ) -> Result<Saved, FileRefusal> {
        let SaveProposal {
            folder_id,
            final_name,
            text,
            ..
        } = proposal;
        if !(owner_approved && role.may_decide()) {
            return Err(self.refuse("save", &folder_id, &final_name, FileRefusal::NotApproved));
        }
        let again = match self.save_checks(&folder_id, &final_name, &text) {
            Ok(p) => p,
            Err(e) => return Err(self.refuse("save", &folder_id, &final_name, e)),
        };
        self.record(
            "save",
            &folder_id,
            &again.final_name,
            OperationEvent::MessageLogged,
            "files_saved",
        )?;
        let name = again.final_name.clone();
        if let Some(folder) = self.drive.folders.get_mut(&folder_id) {
            folder.files.push(MockFile {
                name: name.clone(),
                text: again.text,
            });
        }
        Ok(Saved {
            name,
            new_version: again.versioned,
        })
    }

    /// A request to delete. Always refused: Reeve has no delete action, in any folder. Answered
    /// before any other check and recorded when the clock is there.
    pub fn delete(&mut self, folder_id: &str, name: &str) -> Result<(), FileRefusal> {
        Err(self.refuse(
            "delete",
            folder_id,
            name,
            FileRefusal::DeleteNeedsOwnMessage,
        ))
    }
}
