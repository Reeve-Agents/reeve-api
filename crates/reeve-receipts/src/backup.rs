//! Local, flat-file synthetic backups. Hashes detect changes, not malicious replacement of a manifest.
//! The caller supplies and protects the manifest independently; no network or database is used.
use crate::{sha256_hex, verify, Entry};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

const LEDGER: &str = "ledger.jsonl";
const MARKER: &str = ".reeve-restore-complete";
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub items: BTreeMap<String, String>,
    pub overall: String,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    InvalidName,
    Missing,
    Extra,
    Changed,
    BadManifest,
    BadLedger,
    TargetBusy,
    Io,
}
impl Refusal {
    pub fn lines(self) -> (&'static str, &'static str) {
        match self {
            Self::InvalidName => (
                "A file name cannot be used.",
                "Nama berkas tidak dapat digunakan.",
            ),
            Self::Missing => (
                "A backup file is missing.",
                "Berkas cadangan tidak ditemukan.",
            ),
            Self::Extra => (
                "The backup has an unexpected file.",
                "Cadangan memiliki berkas yang tidak dikenal.",
            ),
            Self::Changed => (
                "A backup file has changed.",
                "Berkas cadangan telah berubah.",
            ),
            Self::BadManifest => (
                "The backup list could not be verified.",
                "Daftar cadangan tidak dapat diperiksa.",
            ),
            Self::BadLedger => (
                "The record history could not be verified.",
                "Riwayat catatan tidak dapat diperiksa.",
            ),
            Self::TargetBusy => (
                "Choose an empty place for the restore.",
                "Pilih tempat kosong untuk pemulihan.",
            ),
            Self::Io => (
                "The files could not be read or saved.",
                "Berkas tidak dapat dibaca atau disimpan.",
            ),
        }
    }
}
fn overall(items: &BTreeMap<String, String>) -> Result<String, Refusal> {
    serde_json::to_vec(items)
        .map(|v| sha256_hex(&v))
        .map_err(|_| Refusal::BadManifest)
}
fn valid_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && name != MARKER && !name.contains(['/', '\\'])
}
fn read_flat(dir: &Path) -> Result<BTreeMap<String, Vec<u8>>, Refusal> {
    if !fs::symlink_metadata(dir)
        .map_err(|_| Refusal::Io)?
        .file_type()
        .is_dir()
    {
        return Err(Refusal::InvalidName);
    }
    let mut result = BTreeMap::new();
    for entry in fs::read_dir(dir).map_err(|_| Refusal::Io)? {
        let entry = entry.map_err(|_| Refusal::Io)?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| Refusal::InvalidName)?;
        if !valid_name(&name) || !entry.file_type().map_err(|_| Refusal::Io)?.is_file() {
            return Err(Refusal::InvalidName);
        }
        result.insert(name, fs::read(entry.path()).map_err(|_| Refusal::Io)?);
    }
    Ok(result)
}
fn verify_ledger(bytes: &[u8]) -> Result<(), Refusal> {
    let text = std::str::from_utf8(bytes).map_err(|_| Refusal::BadLedger)?;
    let mut entries = Vec::new();
    for line in text.lines().filter(|l| !l.is_empty()) {
        let value = serde_json::from_str(line).map_err(|_| Refusal::BadLedger)?;
        entries.push(Entry::from_value(value).ok_or(Refusal::BadLedger)?);
    }
    if entries.is_empty() {
        return Err(Refusal::BadLedger);
    }
    verify(&entries).map_err(|_| Refusal::BadLedger)
}
/// Snapshot a flat directory and validate its nonempty receipt chain before producing a manifest.
pub fn manifest(dir: &Path) -> Result<Manifest, Refusal> {
    let files = read_flat(dir)?;
    verify_ledger(files.get(LEDGER).ok_or(Refusal::Missing)?)?;
    let items = files
        .into_iter()
        .map(|(name, data)| (name, sha256_hex(&data)))
        .collect();
    Ok(Manifest {
        overall: overall(&items)?,
        items,
    })
}
fn verified_snapshot(
    dir: &Path,
    expected: &Manifest,
) -> Result<BTreeMap<String, Vec<u8>>, Refusal> {
    if expected.items.keys().any(|n| !valid_name(n))
        || overall(&expected.items)? != expected.overall
    {
        return Err(Refusal::BadManifest);
    }
    let files = read_flat(dir)?;
    if expected.items.keys().any(|name| !files.contains_key(name)) {
        return Err(Refusal::Missing);
    }
    if files.keys().any(|name| !expected.items.contains_key(name)) {
        return Err(Refusal::Extra);
    }
    for (name, bytes) in &files {
        if expected.items.get(name) != Some(&sha256_hex(bytes)) {
            return Err(Refusal::Changed);
        }
    }
    verify_ledger(files.get(LEDGER).ok_or(Refusal::Missing)?)?;
    Ok(files)
}
/// Verify both content and receipt chain; a manifest must come from a trusted separate source.
pub fn verify_backup(dir: &Path, expected: &Manifest) -> Result<(), Refusal> {
    verified_snapshot(dir, expected).map(|_| ())
}
/// Restore only to a newly created directory. A prior identical completed restore is a no-op.
pub fn restore(source: &Path, expected: &Manifest, target: &Path) -> Result<(), Refusal> {
    let files = verified_snapshot(source, expected)?;
    match fs::create_dir(target) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            if !fs::symlink_metadata(target)
                .map_err(|_| Refusal::Io)?
                .file_type()
                .is_dir()
            {
                return Err(Refusal::TargetBusy);
            }
            let marker = target.join(MARKER);
            if !fs::symlink_metadata(&marker)
                .map_err(|_| Refusal::TargetBusy)?
                .file_type()
                .is_file()
                || fs::read(&marker).map_err(|_| Refusal::TargetBusy)?
                    != expected.overall.as_bytes()
            {
                return Err(Refusal::TargetBusy);
            }
            let mut count = 0;
            for entry in fs::read_dir(target).map_err(|_| Refusal::TargetBusy)? {
                let entry = entry.map_err(|_| Refusal::TargetBusy)?;
                if entry.file_name() == MARKER {
                    continue;
                }
                let name = entry
                    .file_name()
                    .into_string()
                    .map_err(|_| Refusal::TargetBusy)?;
                if !entry
                    .file_type()
                    .map_err(|_| Refusal::TargetBusy)?
                    .is_file()
                    || files.get(&name)
                        != Some(&fs::read(entry.path()).map_err(|_| Refusal::TargetBusy)?)
                {
                    return Err(Refusal::TargetBusy);
                }
                count += 1;
            }
            return if count == files.len() {
                Ok(())
            } else {
                Err(Refusal::TargetBusy)
            };
        }
        Err(_) => return Err(Refusal::Io),
    }
    for (name, bytes) in files {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(target.join(name))
            .map_err(|_| Refusal::Io)?;
        f.write_all(&bytes)
            .and_then(|_| f.sync_all())
            .map_err(|_| Refusal::Io)?;
    }
    let mut marker = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target.join(MARKER))
        .map_err(|_| Refusal::Io)?;
    marker
        .write_all(expected.overall.as_bytes())
        .and_then(|_| marker.sync_all())
        .map_err(|_| Refusal::Io)?;
    Ok(())
}
