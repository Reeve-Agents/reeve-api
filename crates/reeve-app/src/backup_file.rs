//! The file of a copy (T-PL-964): how it is locked, and how it is opened. Plan: "Backup and restore"
//! in `docs/06-design/delivery/INC-4R-plan.md`.
//!
//! **Write with a public key, read with the code.** Reeve never keeps the recovery code. The code is
//! 24 characters of an alphabet without look-alikes (120 bits, from the system's random source). A slow
//! function (scrypt, 2^17, r 8, p 1, with a fixed name of its own as salt: the code is random, so a
//! salt of its own adds nothing) turns it into 32 bytes, and those are an X25519 key of `age`. Only the
//! public half is kept. Every copy is an `age` file locked to it, so the computer can write all
//! day and cannot read one. We write no cipher and no mode: `age` (age-encryption.org/v1) does the
//! locking, and a copy opens with the `age` tool and the key from the code even if Reeve is gone.
//!
//! Inside the lock is a small container of ours, `format: 1`: the manifest, then the files.
//! A cut file fails its last chunk, a changed byte fails its chunk, and a wrong code is told from
//! damage because the header of the file holds nothing for that key.

use age::x25519::{Identity, Recipient};
use serde::{Deserialize, Serialize};
use std::str::FromStr;

/// The format of the container inside the lock.
pub const FORMAT: u32 = 1;
/// The cost of the slow function, as a power of two. Every file of a program that is not a test uses it.
pub const PRODUCTION_COST: u8 = 17;
/// What a program that is started by a test uses. Fast, and not safe for a real code.
pub const TEST_COST: u8 = 4;
const SALT: &[u8] = b"reeve-backup-v1";
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// 24 characters of 5 bits.
const CODE_LEN: usize = 24;
const MAGIC: &[u8; 4] = b"RVBK";
/// A copy is read into memory: more than this is not one of ours.
pub const MOST_BYTES: usize = 512 * 1024 * 1024;

/// The recovery code as the owner writes it: `K7M2-9QXD-4RTA-BN6H-ZP3W-V8YC`.
pub fn new_code() -> Result<String, getrandom::Error> {
    let mut bytes = [0u8; CODE_LEN];
    getrandom::getrandom(&mut bytes)?;
    // 256 is a multiple of 32: every character is as likely as every other.
    let chars: Vec<char> = bytes
        .iter()
        .map(|b| char::from(ALPHABET[usize::from(b & 31)]))
        .collect();
    Ok(chars
        .chunks(4)
        .map(|c| c.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("-"))
}

/// The code as typed: capitals or not, with or without dashes and spaces, "O" for zero and "I" or
/// "L" for one. `None` when it is not 24 characters of the alphabet.
pub fn clean_code(typed: &str) -> Option<String> {
    let mut out = String::new();
    for c in typed.chars().filter(|c| !matches!(c, '-' | ' ' | '\t')) {
        let c = match c.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        };
        if !ALPHABET.contains(&(c as u8)) || !c.is_ascii() {
            return None;
        }
        out.push(c);
    }
    (out.len() == CODE_LEN).then_some(out)
}

/// The key pair of a code. The slow part: about a second at the production cost.
pub fn identity_of(typed: &str, cost: u8) -> Option<Identity> {
    let code = clean_code(typed)?;
    let params = scrypt::Params::new(cost, 8, 1, 32).ok()?;
    let mut seed = [0u8; 32];
    scrypt::scrypt(code.as_bytes(), SALT, &params, &mut seed).ok()?;
    let hrp = bech32::Hrp::parse("age-secret-key-").ok()?;
    let text = bech32::encode_upper::<bech32::Bech32>(hrp, &seed).ok()?;
    Identity::from_str(&text).ok()
}

/// The public half, as `age` writes it (`age1...`). Safe to keep.
pub fn public_of(typed: &str, cost: u8) -> Option<String> {
    identity_of(typed, cost).map(|id| id.to_public().to_string())
}

/// What is in a copy, besides the files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub format: u32,
    /// The version of the program that made it.
    pub program: String,
    /// Random, made at the first start: copies of one Reeve are told from another.
    pub lineage: String,
    /// How many times the lineage was restored (T-PL-965).
    pub epoch: u64,
    /// The count of this copy in its lineage.
    pub generation: u64,
    pub taken_at: u64,
    /// How many receipts, and the last one, so that a copy that lost its end is seen.
    pub receipts: usize,
    pub last_receipt: Option<String>,
    /// Name, length and SHA-256 of each file, for a check after the lock is opened.
    pub files: Vec<FileLine>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileLine {
    pub name: String,
    pub len: u64,
    pub sha256: String,
}

/// A copy, opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plain {
    pub manifest: Manifest,
    pub files: Vec<(String, Vec<u8>)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SealError {
    /// Not a public key of ours.
    Key,
    /// Too many bytes.
    TooBig,
    Lock,
}

/// Why a copy did not open. Nothing of it is used then.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenError {
    /// The code is not the one that locked this copy (or is not a code).
    WrongCode,
    /// Cut, changed, or not a file of ours.
    Damaged,
    /// Made by a newer program than this one.
    TooNew,
}

fn hash(bytes: &[u8]) -> String {
    reeve_receipts::sha256_hex(bytes)
}

/// The files in the container, and its manifest filled in from them.
pub fn seal(
    mut manifest: Manifest,
    files: Vec<(String, Vec<u8>)>,
    public: &str,
) -> Result<Vec<u8>, SealError> {
    let recipient = Recipient::from_str(public).map_err(|_| SealError::Key)?;
    manifest.format = FORMAT;
    manifest.files = files
        .iter()
        .map(|(name, bytes)| FileLine {
            name: name.clone(),
            len: bytes.len() as u64,
            sha256: hash(bytes),
        })
        .collect();
    let head = serde_json::to_vec(&manifest).map_err(|_| SealError::Lock)?;
    let mut plain = Vec::with_capacity(files.iter().map(|(_, b)| b.len()).sum::<usize>() + 4096);
    plain.extend_from_slice(MAGIC);
    plain.extend_from_slice(&(head.len() as u32).to_be_bytes());
    plain.extend_from_slice(&head);
    for (name, bytes) in &files {
        plain.extend_from_slice(&(name.len() as u32).to_be_bytes());
        plain.extend_from_slice(name.as_bytes());
        plain.extend_from_slice(&(bytes.len() as u64).to_be_bytes());
        plain.extend_from_slice(bytes);
    }
    if plain.len() > MOST_BYTES {
        return Err(SealError::TooBig);
    }
    age::encrypt(&recipient, &plain).map_err(|_| SealError::Lock)
}

/// Opens a copy with the code. The slow function runs here.
pub fn open(bytes: &[u8], typed: &str, cost: u8) -> Result<Plain, OpenError> {
    let identity = identity_of(typed, cost).ok_or(OpenError::WrongCode)?;
    open_with(bytes, &identity)
}

/// Opens a copy with a key that is already made (the monthly look, a restore that asks twice).
pub fn open_with(bytes: &[u8], identity: &Identity) -> Result<Plain, OpenError> {
    if bytes.len() > MOST_BYTES {
        return Err(OpenError::Damaged);
    }
    let plain = age::decrypt(identity, bytes).map_err(|e| match e {
        age::DecryptError::NoMatchingKeys => OpenError::WrongCode,
        _ => OpenError::Damaged,
    })?;
    unpack(&plain)
}

fn unpack(plain: &[u8]) -> Result<Plain, OpenError> {
    let mut at = 0usize;
    let mut take = |n: usize| -> Result<&[u8], OpenError> {
        let end = at.checked_add(n).filter(|e| *e <= plain.len());
        let end = end.ok_or(OpenError::Damaged)?;
        let got = &plain[at..end];
        at = end;
        Ok(got)
    };
    if take(4)? != MAGIC {
        return Err(OpenError::Damaged);
    }
    let n = u32::from_be_bytes(take(4)?.try_into().map_err(|_| OpenError::Damaged)?) as usize;
    let manifest: Manifest = serde_json::from_slice(take(n)?).map_err(|_| OpenError::Damaged)?;
    if manifest.format > FORMAT {
        return Err(OpenError::TooNew);
    }
    let mut files = Vec::new();
    for line in &manifest.files {
        let n = u32::from_be_bytes(take(4)?.try_into().map_err(|_| OpenError::Damaged)?) as usize;
        let name = std::str::from_utf8(take(n)?).map_err(|_| OpenError::Damaged)?;
        let len = u64::from_be_bytes(take(8)?.try_into().map_err(|_| OpenError::Damaged)?);
        let bytes = take(usize::try_from(len).map_err(|_| OpenError::Damaged)?)?;
        if name != line.name || len != line.len || hash(bytes) != line.sha256 {
            return Err(OpenError::Damaged);
        }
        files.push((name.to_string(), bytes.to_vec()));
    }
    if at != plain.len() {
        return Err(OpenError::Damaged);
    }
    Ok(Plain { manifest, files })
}
