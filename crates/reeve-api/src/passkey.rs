//! Passkey approval of an exact version (T-CT-805, BP-12.2.2.2, SEQ-CT-01).
//!
//! The owner approves one frozen version with a passkey (Face ID or a fingerprint). This module
//! checks that the passkey answer is about that exact version and nothing else:
//!
//! 1. The challenge the phone signs is `SHA-256(version hash bytes || nonce)`. A version that
//!    differs by one byte gives a different challenge, so an answer for one version never approves
//!    another.
//! 2. A challenge lives 5 minutes (same as the TypeScript API, `apps/api/src/app.ts:64`). After
//!    that it is refused and the owner is asked again.
//! 3. The answer must come from the right site (relying party ID and origin), be a sign-in
//!    ceremony, show the owner was present and verified (user presence and user verification
//!    flags), carry a counter that moved forward, and have a valid ECDSA P-256 signature over
//!    `authenticatorData || SHA-256(clientDataJSON)` from the registered key.
//!
//! Library only: no network, no clock, no random numbers. The caller passes the time and the nonce
//! in. Registering a passkey (turning its COSE key into the raw point kept here) stays in the
//! TypeScript API for now. Ceremonies are Hans's: the tests use a software authenticator with a
//! synthetic key, never a real device.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use p256::ecdsa::signature::Verifier;
use p256::ecdsa::{Signature, VerifyingKey};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fmt;

/// How long a challenge stays valid, in milliseconds.
pub const CHALLENGE_TTL_MS: u64 = 5 * 60_000;

const FLAG_USER_PRESENT: u8 = 0x01;
const FLAG_USER_VERIFIED: u8 = 0x04;

/// One approval question: "approve this exact version?". Issued when the owner is shown the card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Challenge {
    version_hash: String,
    nonce: [u8; 32],
    issued_at_ms: u64,
}

impl Challenge {
    /// `version_hash` is the SHA-256 of the frozen version as 64 lowercase hex characters. The
    /// caller supplies a fresh random `nonce` and the time.
    pub fn issue(
        version_hash: &str,
        nonce: [u8; 32],
        now_ms: u64,
    ) -> Result<Challenge, PasskeyError> {
        decode_hash(version_hash)?;
        Ok(Challenge {
            version_hash: version_hash.to_string(),
            nonce,
            issued_at_ms: now_ms,
        })
    }

    pub fn version_hash(&self) -> &str {
        &self.version_hash
    }

    pub fn expires_at_ms(&self) -> u64 {
        self.issued_at_ms.saturating_add(CHALLENGE_TTL_MS)
    }

    /// The 32 bytes the passkey signs over.
    pub fn bytes(&self) -> [u8; 32] {
        challenge_bytes(&self.version_hash, &self.nonce).expect("checked when issued")
    }

    /// The same bytes in the form a browser expects in the options (base64url, no padding).
    pub fn encoded(&self) -> String {
        URL_SAFE_NO_PAD.encode(self.bytes())
    }
}

fn decode_hash(hash: &str) -> Result<[u8; 32], PasskeyError> {
    if hash.len() != 64 || !hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return Err(PasskeyError::BadVersionHash);
    }
    let mut out = [0u8; 32];
    for (i, pair) in hash.as_bytes().chunks(2).enumerate() {
        let hex = std::str::from_utf8(pair).map_err(|_| PasskeyError::BadVersionHash)?;
        out[i] = u8::from_str_radix(hex, 16).map_err(|_| PasskeyError::BadVersionHash)?;
    }
    Ok(out)
}

fn challenge_bytes(version_hash: &str, nonce: &[u8; 32]) -> Result<[u8; 32], PasskeyError> {
    let hash = decode_hash(version_hash)?;
    let mut h = Sha256::new();
    h.update(hash);
    h.update(nonce);
    Ok(h.finalize().into())
}

/// The site the passkey belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelyingParty {
    /// For example `reeve.example.test`.
    pub id: String,
    /// For example `https://reeve.example.test`.
    pub origin: String,
}

/// A registered passkey: the raw public key, not the whole COSE record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passkey {
    pub credential_id: String,
    /// SEC1 uncompressed P-256 point: 65 bytes starting with 0x04.
    pub public_key: Vec<u8>,
    /// The last counter seen. The next answer must be higher, unless both are 0.
    pub counter: u32,
}

/// What the phone sends back (already decoded from base64url).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assertion {
    pub credential_id: String,
    pub client_data_json: Vec<u8>,
    pub authenticator_data: Vec<u8>,
    /// ASN.1 DER ECDSA signature.
    pub signature: Vec<u8>,
}

/// A good approval. The caller stores `counter` on the passkey and records the receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approved {
    pub version_hash: String,
    pub credential_id: String,
    pub counter: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PasskeyError {
    /// The version hash is not 64 lowercase hex characters.
    BadVersionHash,
    /// The challenge is older than [`CHALLENGE_TTL_MS`].
    Expired,
    /// The version to activate is not the one the owner was asked about.
    VersionChanged,
    /// The signed challenge is not the one issued for this version.
    ChallengeMismatch,
    /// The answer is not a sign-in answer (`webauthn.get`) or came from another page's frame.
    WrongCeremony,
    WrongOrigin,
    WrongRelyingParty,
    UserNotPresent,
    UserNotVerified,
    UnknownCredential,
    /// The counter did not move forward, so the answer may be a copy.
    CounterReplay,
    BadSignature,
    /// A field is missing or cut short. The text names it.
    Malformed(&'static str),
}

impl PasskeyError {
    /// Plain words for the owner. No codes, no hashes.
    pub fn owner_message(&self) -> &'static str {
        match self {
            PasskeyError::Expired => "This approval took too long. Ask again to get a fresh one.",
            PasskeyError::VersionChanged | PasskeyError::ChallengeMismatch => {
                "This version changed after you were asked. Nothing was started. You will get a new summary to approve."
            }
            _ => "Your approval could not be checked, so nothing was started. Try again.",
        }
    }
}

impl fmt::Display for PasskeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PasskeyError::Malformed(what) => write!(f, "malformed answer: {what}"),
            other => write!(f, "{other:?}"),
        }
    }
}

impl std::error::Error for PasskeyError {}

#[derive(Deserialize)]
struct ClientData {
    r#type: String,
    challenge: String,
    origin: String,
    #[serde(rename = "crossOrigin", default)]
    cross_origin: bool,
}

/// Check that `assertion` approves exactly `activating_hash` for the question in `pending`.
///
/// `activating_hash` is the hash of the version about to go live, read fresh by the caller. Any
/// refusal means nothing starts.
pub fn verify_approval(
    pending: &Challenge,
    activating_hash: &str,
    assertion: &Assertion,
    passkey: &Passkey,
    rp: &RelyingParty,
    now_ms: u64,
) -> Result<Approved, PasskeyError> {
    decode_hash(activating_hash)?;
    if now_ms > pending.expires_at_ms() {
        return Err(PasskeyError::Expired);
    }
    if activating_hash != pending.version_hash {
        return Err(PasskeyError::VersionChanged);
    }
    if assertion.credential_id != passkey.credential_id {
        return Err(PasskeyError::UnknownCredential);
    }

    let client: ClientData = serde_json::from_slice(&assertion.client_data_json)
        .map_err(|_| PasskeyError::Malformed("clientDataJSON"))?;
    if client.r#type != "webauthn.get" || client.cross_origin {
        return Err(PasskeyError::WrongCeremony);
    }
    let signed = URL_SAFE_NO_PAD
        .decode(client.challenge.as_bytes())
        .map_err(|_| PasskeyError::Malformed("challenge"))?;
    let expected = challenge_bytes(activating_hash, &pending.nonce)?;
    if signed != expected {
        return Err(PasskeyError::ChallengeMismatch);
    }
    if client.origin != rp.origin {
        return Err(PasskeyError::WrongOrigin);
    }

    let auth = &assertion.authenticator_data;
    if auth.len() < 37 {
        return Err(PasskeyError::Malformed("authenticatorData"));
    }
    let rp_hash: [u8; 32] = Sha256::digest(rp.id.as_bytes()).into();
    if auth[..32] != rp_hash {
        return Err(PasskeyError::WrongRelyingParty);
    }
    let flags = auth[32];
    if flags & FLAG_USER_PRESENT == 0 {
        return Err(PasskeyError::UserNotPresent);
    }
    if flags & FLAG_USER_VERIFIED == 0 {
        return Err(PasskeyError::UserNotVerified);
    }
    let counter = u32::from_be_bytes([auth[33], auth[34], auth[35], auth[36]]);

    let key = VerifyingKey::from_sec1_bytes(&passkey.public_key)
        .map_err(|_| PasskeyError::Malformed("public key"))?;
    let sig = Signature::from_der(&assertion.signature)
        .map_err(|_| PasskeyError::Malformed("signature"))?;
    let mut signed_bytes = auth.clone();
    signed_bytes.extend_from_slice(&Sha256::digest(&assertion.client_data_json));
    key.verify(&signed_bytes, &sig)
        .map_err(|_| PasskeyError::BadSignature)?;

    // Last, so a forged answer never learns anything about the counter.
    if !(counter == 0 && passkey.counter == 0) && counter <= passkey.counter {
        return Err(PasskeyError::CounterReplay);
    }
    Ok(Approved {
        version_hash: activating_hash.to_string(),
        credential_id: passkey.credential_id.clone(),
        counter,
    })
}
