//! A minimal approval notice for the mock chat (T-DC-803, F-DC-02, SEQ-DC-02).
//!
//! When a change waits for the owner, the chat gets one short message: a secure link and nothing
//! else. No tenant name, phone number or rent amount ever goes into the chat, because someone else
//! may be looking at the phone. The owner sees the full text and the customer only after opening
//! the link, where identity and expiry are checked first.
//!
//! Plain code: no network, no clock, no model. The caller passes the time (Unix seconds) and a
//! random seed. The seed is what makes a link impossible to guess, so the caller must draw it from
//! a real random source (at least 16 bytes). A missing clock refuses everything: doubt means the
//! change stays held.
//!
//! - [`LinkBook`] issues links and checks them. It stores only a hash of each link, so a leaked
//!   book cannot open anything.
//! - [`notice`] builds the chat message and the payload for the one approved write tool,
//!   `mock_chat.send_reminder` ([`crate::WRITE_TOOL`]).
//!
//! The link host is a placeholder until the real app address is chosen
//! `[AWAITING DECISION: public app address for secure links]`.

use std::collections::HashMap;

use reeve_receipts::sha256_hex;
use reeve_workflow::copy::Locale;
use serde_json::{json, Value};

/// A link works for at most 24 hours, the same as the approval deadline.
pub const LINK_TTL_SECS: u64 = 86_400;
/// The shortest accepted seed, in bytes.
pub const MIN_SEED_LEN: usize = 16;
/// Placeholder host for secure links. Fixture only.
pub const LINK_BASE: &str = "https://app.reeve.example/open/";

/// Why a link was not issued or not opened. Every case keeps the change held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkError {
    /// No clock: nothing is issued or opened.
    NoClock,
    /// The seed is too short to be unguessable.
    WeakSeed,
    /// The change, the person or the chat alias is empty.
    Incomplete,
    /// The link was never issued here.
    Unknown,
    /// The link was issued to someone else.
    WrongPerson,
    /// The change was answered or replaced, so the link was withdrawn.
    Withdrawn,
    /// The time is up.
    Expired,
}

impl LinkError {
    /// What the owner sees. Plain words, no private details.
    pub fn owner_message(self) -> &'static str {
        match self {
            LinkError::NoClock | LinkError::Incomplete | LinkError::WeakSeed => {
                "We could not prepare this link, so the change stays held."
            }
            LinkError::Unknown | LinkError::WrongPerson => {
                "This link does not belong to you, so nothing was opened."
            }
            LinkError::Withdrawn => "This link is no longer needed.",
            LinkError::Expired => {
                "This link has expired. The change stays held until you ask again."
            }
        }
    }
}

/// A freshly issued link. The token is shown once; the book keeps only its hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issued {
    pub token: String,
    pub url: String,
    pub expires_at: u64,
    pub ttl_secs: u64,
}

#[derive(Debug, Clone)]
struct Link {
    version_hash: String,
    owner_hash: String,
    expires_at: u64,
    withdrawn: bool,
}

/// The links issued so far, keyed by a hash of the token.
#[derive(Debug, Default)]
pub struct LinkBook {
    links: HashMap<String, Link>,
}

impl LinkBook {
    /// Issue one link for one version of one change, for one person.
    /// `ttl_secs` is capped at [`LINK_TTL_SECS`] and is at least one second.
    pub fn issue(
        &mut self,
        seed: &[u8],
        version_hash: &str,
        owner_ref: &str,
        now: Option<u64>,
        ttl_secs: u64,
    ) -> Result<Issued, LinkError> {
        let now = now.ok_or(LinkError::NoClock)?;
        if seed.len() < MIN_SEED_LEN {
            return Err(LinkError::WeakSeed);
        }
        if version_hash.is_empty() || owner_ref.is_empty() {
            return Err(LinkError::Incomplete);
        }
        let ttl_secs = ttl_secs.clamp(1, LINK_TTL_SECS);
        let expires_at = now.saturating_add(ttl_secs);
        let mut material = seed.to_vec();
        material.extend_from_slice(format!("|{version_hash}|{owner_ref}|{expires_at}").as_bytes());
        let token = base32(&sha256_hex(&material));
        self.links.insert(
            sha256_hex(token.as_bytes()),
            Link {
                version_hash: version_hash.to_string(),
                owner_hash: sha256_hex(owner_ref.as_bytes()),
                expires_at,
                withdrawn: false,
            },
        );
        Ok(Issued {
            url: format!("{LINK_BASE}{token}"),
            token,
            expires_at,
            ttl_secs,
        })
    }

    /// Check a link before showing the decision. Returns the version hash of the change it opens,
    /// so the caller can still confirm the change is the one on hold.
    pub fn open(&self, token: &str, owner_ref: &str, now: Option<u64>) -> Result<&str, LinkError> {
        let now = now.ok_or(LinkError::NoClock)?;
        let link = self
            .links
            .get(&sha256_hex(token.as_bytes()))
            .ok_or(LinkError::Unknown)?;
        if link.owner_hash != sha256_hex(owner_ref.as_bytes()) {
            return Err(LinkError::WrongPerson);
        }
        if link.withdrawn {
            return Err(LinkError::Withdrawn);
        }
        if now >= link.expires_at {
            return Err(LinkError::Expired);
        }
        Ok(&link.version_hash)
    }

    /// Withdraw every link for a version, for example once it is answered or replaced.
    /// Returns how many links were withdrawn.
    pub fn withdraw(&mut self, version_hash: &str) -> usize {
        let mut n = 0;
        for link in self.links.values_mut() {
            if link.version_hash == version_hash && !link.withdrawn {
                link.withdrawn = true;
                n += 1;
            }
        }
        n
    }
}

/// The chat message and the arguments for the one approved write tool.
#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
    pub text: String,
    /// Exactly the arguments of `mock_chat.send_reminder`: alias, text and idempotency key.
    pub payload: Value,
}

/// Build the notice for one issued link. `to_alias` is the owner's chat alias, never a phone number.
pub fn notice(issued: &Issued, to_alias: &str, locale: Locale) -> Result<Notice, LinkError> {
    if to_alias.is_empty() {
        return Err(LinkError::Incomplete);
    }
    // The time is said in the largest whole unit and never longer than it is: 3600 seconds read
    // "1 hour", 5400 read "90 minutes", 61 read "1 minute", 30 read "30 seconds".
    let (n, unit_en, unit_id) = if issued.ttl_secs >= 3_600 && issued.ttl_secs.is_multiple_of(3_600)
    {
        (issued.ttl_secs / 3_600, "hour", "jam")
    } else if issued.ttl_secs >= 60 {
        (issued.ttl_secs / 60, "minute", "menit")
    } else {
        (issued.ttl_secs, "second", "detik")
    };
    let unit_en = if n == 1 {
        unit_en.to_string()
    } else {
        format!("{unit_en}s")
    };
    let text = match locale {
        Locale::En => format!(
            "Something is waiting for your answer. Open it here: {} The link works for {n} {unit_en} and only for you. If you do nothing it is declined and nothing goes live. Made with AI assistance.",
            issued.url
        ),
        Locale::Id => format!(
            "Ada yang menunggu jawaban Anda. Buka di sini: {} Tautan berlaku {n} {unit_id} dan hanya untuk Anda. Jika tidak dijawab, perubahan ditolak dan tidak ada yang berjalan. Dibuat dengan bantuan AI.",
            issued.url
        ),
    };
    let key = format!(
        "notice-{}",
        &base32(&sha256_hex(issued.token.as_bytes()))[..16]
    );
    let payload = json!({ "to_alias": to_alias, "text": text, "idempotency_key": key });
    Ok(Notice { text, payload })
}

/// Lowercase base32 of the first 128 bits of a hex digest: 26 characters, letters and 2 to 7.
/// Long runs of digits cannot happen, so a link never looks like a phone number to a scanner.
fn base32(hex: &str) -> String {
    const ALPHABET: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";
    let bytes: Vec<u8> = (0..32)
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0))
        .collect();
    let (mut out, mut acc, mut bits) = (String::new(), 0u32, 0u32);
    for b in bytes {
        acc = (acc << 8) | u32::from(b);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(ALPHABET[((acc >> bits) & 31) as usize] as char);
        }
    }
    if bits > 0 {
        out.push(ALPHABET[((acc << (5 - bits)) & 31) as usize] as char);
    }
    out
}
