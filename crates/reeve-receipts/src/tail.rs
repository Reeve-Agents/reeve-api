//! T-VF-853: see a cut-off ledger tail.
//!
//! `verify` only checks that each entry links to the one before it. A ledger that lost its last
//! entries still links from start to end, so `verify` passes (README notes 5 and 9). The tail can
//! only be seen against something that was kept somewhere else:
//!
//! - a **published anchor**: a Merkle root and a count of the receipts and decisions it covered, or
//! - an **off-box copy**: a full copy of the ledger kept on another machine.
//!
//! With neither, nothing can be said, and [`TailVerdict::NoEvidence`] says so in plain words.
//! Library only: no network, no clock, nothing is published or fetched here. The caller hands in
//! the anchor values and the copy it already holds.

use crate::body::AnchorBody;
use crate::ledger::{verify, Break, Entry};
use crate::merkle::merkle_root;

/// What the owner is told when there is nothing to compare against.
pub const NO_EVIDENCE_EN: &str = "The ledger looks complete, but this cannot be proven. A ledger that lost its last entries still looks fine. Keep a published fingerprint of the ledger or a copy of the ledger on another machine to be able to see it.";
pub const NO_EVIDENCE_ID: &str = "Buku catatan tampak lengkap, tetapi ini tidak bisa dibuktikan. Buku yang kehilangan entri terakhirnya tetap tampak baik. Simpan sidik jari buku yang sudah diterbitkan atau salinan buku di mesin lain agar hal ini bisa terlihat.";

/// Something kept outside this ledger that the ledger can be compared with.
#[derive(Debug, Clone, Copy)]
pub enum Evidence<'a> {
    /// A published anchor. It counts receipts and decisions only (lifecycle entries are not leaves),
    /// so it cannot see a cut that removed nothing but lifecycle entries.
    Anchor(&'a AnchorBody),
    /// A full copy of the ledger from another machine. It sees every kind of entry.
    OffBoxCopy(&'a [Entry]),
}

/// What kind of evidence found the problem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Anchor,
    OffBoxCopy,
}

/// What was counted as missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    /// Entries of any kind (off-box copy).
    Entries,
    /// Receipts and decisions covered by the anchor.
    AnchoredLeaves,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TailVerdict {
    /// Nothing was kept elsewhere, so a cut-off tail cannot be seen.
    NoEvidence,
    /// The ledger itself is broken before the tail question even starts.
    ChainBroken(Break),
    /// The evidence does not match what the ledger holds. This is not only a short tail:
    /// something that was written was changed or replaced.
    Diverged { source: Source, reason: String },
    /// The ledger is shorter than the evidence says it was. `missing` of `expected` are gone.
    Cut {
        source: Source,
        unit: Unit,
        missing: usize,
        /// How many the evidence says existed.
        expected: usize,
        /// How many the ledger still holds.
        found: usize,
    },
    /// Every piece of evidence agrees with the ledger as far as it reaches.
    Intact,
}

impl TailVerdict {
    /// Plain words for the owner, in English.
    pub fn owner_text_en(&self) -> String {
        match self {
            TailVerdict::NoEvidence => NO_EVIDENCE_EN.to_string(),
            TailVerdict::ChainBroken(b) => format!(
                "The ledger is damaged at entry {}. Do not rely on it until it is checked.",
                b.index
            ),
            TailVerdict::Diverged { .. } => "The ledger and the copy you kept elsewhere disagree about something already written. Do not rely on either until it is checked.".to_string(),
            TailVerdict::Cut { unit, missing, expected, .. } => format!(
                "The ledger is missing its last {missing} of {expected} {}. They were removed after they were kept elsewhere.",
                match unit {
                    Unit::Entries => "entries",
                    Unit::AnchoredLeaves => "receipts and decisions",
                }
            ),
            TailVerdict::Intact => "The ledger matches everything that was kept elsewhere.".to_string(),
        }
    }

    /// Plain words for the owner, in Indonesian.
    pub fn owner_text_id(&self) -> String {
        match self {
            TailVerdict::NoEvidence => NO_EVIDENCE_ID.to_string(),
            TailVerdict::ChainBroken(b) => format!(
                "Buku catatan rusak di entri {}. Jangan dipakai sebelum diperiksa.",
                b.index
            ),
            TailVerdict::Diverged { .. } => "Buku catatan dan salinan yang Anda simpan di tempat lain berbeda pada hal yang sudah tertulis. Jangan andalkan keduanya sebelum diperiksa.".to_string(),
            TailVerdict::Cut { unit, missing, expected, .. } => format!(
                "Buku catatan kehilangan {missing} dari {expected} {} terakhirnya. Semuanya dihapus setelah disimpan di tempat lain.",
                match unit {
                    Unit::Entries => "entri",
                    Unit::AnchoredLeaves => "tanda terima dan keputusan",
                }
            ),
            TailVerdict::Intact => "Buku catatan sama dengan semua yang disimpan di tempat lain.".to_string(),
        }
    }

    /// `reported/removed` for a test that removed a known count: `3/3` means all three removed
    /// entries were reported. `None` when the verdict is not a cut.
    pub fn reported_of(&self, removed: usize) -> Option<String> {
        match self {
            TailVerdict::Cut { missing, .. } => Some(format!("{missing}/{removed}")),
            _ => None,
        }
    }

    /// Higher is worse, so the worst piece of evidence decides the answer.
    fn rank(&self) -> u8 {
        match self {
            TailVerdict::NoEvidence => 0,
            TailVerdict::Intact => 1,
            TailVerdict::Cut { .. } => 2,
            TailVerdict::Diverged { .. } => 3,
            TailVerdict::ChainBroken(_) => 4,
        }
    }
}

/// Compare the ledger with whatever was kept elsewhere. The chain is verified first.
/// With several pieces of evidence the worst answer wins; with none the answer is `NoEvidence`.
pub fn check_tail(entries: &[Entry], evidence: &[Evidence]) -> TailVerdict {
    if evidence.is_empty() {
        return TailVerdict::NoEvidence;
    }
    if let Err(b) = verify(entries) {
        return TailVerdict::ChainBroken(b);
    }
    let mut worst = TailVerdict::Intact;
    for item in evidence {
        let verdict = match item {
            Evidence::Anchor(anchor) => against_anchor(entries, anchor),
            Evidence::OffBoxCopy(copy) => against_copy(entries, copy),
        };
        let bigger_cut = matches!(
            (&verdict, &worst),
            (TailVerdict::Cut { missing: a, .. }, TailVerdict::Cut { missing: b, .. }) if a > b
        );
        if verdict.rank() > worst.rank() || bigger_cut {
            worst = verdict;
        }
    }
    worst
}

fn diverged(source: Source, reason: impl Into<String>) -> TailVerdict {
    TailVerdict::Diverged {
        source,
        reason: reason.into(),
    }
}

fn against_copy(entries: &[Entry], copy: &[Entry]) -> TailVerdict {
    if let Err(b) = verify(copy) {
        return diverged(
            Source::OffBoxCopy,
            format!("the off-box copy does not verify at entry {}", b.index),
        );
    }
    // Everything the ledger holds must be what the copy holds, up to the shorter of the two.
    for (i, (mine, theirs)) in entries.iter().zip(copy).enumerate() {
        if mine.entry_hash() != theirs.entry_hash() {
            return diverged(
                Source::OffBoxCopy,
                format!("entry {i} differs from the off-box copy"),
            );
        }
    }
    if entries.len() < copy.len() {
        return TailVerdict::Cut {
            source: Source::OffBoxCopy,
            unit: Unit::Entries,
            missing: copy.len() - entries.len(),
            expected: copy.len(),
            found: entries.len(),
        };
    }
    // The ledger is as long as the copy or longer: the copy is simply older. That is normal.
    TailVerdict::Intact
}

/// The leaves an anchor commits to, in order: the receipt hash of each receipt and the entry hash
/// of each decision. Same rule as TypeScript `anchorLeaves` (`packages/receipts/src/index.ts:236`).
/// `None` when a leaf is not a 64-character hex string.
fn leaves_of(entries: &[Entry]) -> Option<Vec<[u8; 32]>> {
    let mut out = Vec::new();
    for e in entries {
        let key = match e.fields().get("kind").and_then(|k| k.as_str()) {
            Some("receipt") => "receipt_hash",
            Some("decision") => "entry_hash",
            _ => continue,
        };
        out.push(from_hex(e.fields().get(key)?.as_str()?)?);
    }
    Some(out)
}

fn from_hex(text: &str) -> Option<[u8; 32]> {
    if text.len() != 64 || !text.is_ascii() {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

fn to_hex(bytes: [u8; 32]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn against_anchor(entries: &[Entry], anchor: &AnchorBody) -> TailVerdict {
    let Ok(expected) = usize::try_from(anchor.leaves) else {
        return diverged(Source::Anchor, "the anchor has a negative count");
    };
    let Some(leaves) = leaves_of(entries) else {
        return diverged(Source::Anchor, "a receipt or decision has no readable hash");
    };
    if leaves.len() < expected {
        return TailVerdict::Cut {
            source: Source::Anchor,
            unit: Unit::AnchoredLeaves,
            missing: expected - leaves.len(),
            expected,
            found: leaves.len(),
        };
    }
    // At least as many leaves as the anchor covered: the first ones must give the anchored root.
    if to_hex(merkle_root(&leaves[..expected])) != anchor.merkle_root.to_ascii_lowercase() {
        return diverged(
            Source::Anchor,
            "the first receipts and decisions do not give the anchored root",
        );
    }
    TailVerdict::Intact
}
