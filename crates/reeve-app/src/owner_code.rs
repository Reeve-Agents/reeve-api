//! The owner code (T-PL-952): how Reeve knows the owner is there, in a version without a passkey.
//!
//! It is **not a passkey**: anyone who knows the code can approve, and the app says so. Only this
//! module knows how a yes is proven. A passkey replaces it by giving [`OwnerCode::check`] another
//! way to hand out a credential id.
//!
//! - The code is never saved. What is saved is a slow, salted hash (PBKDF2, HMAC SHA-256).
//! - Five wrong codes close it for five minutes. The caller saves after **every** try, so ending
//!   the program does not give new tries.
//! - The time comes from the real clock, also in a workspace with a practice clock: skipping ahead
//!   must not open it.

use hmac::{Hmac, Mac};
use reeve_receipts::short_id;
use serde::{Deserialize, Serialize};
use sha2::Sha256;

/// Slow on purpose: about a third of a second for each try.
pub const ROUNDS: u32 = 600_000;
pub const MIN_DIGITS: usize = 6;
const MAX_DIGITS: usize = 32;
pub const TRIES: u8 = 5;
pub const CLOSED_SECS: u64 = 300;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnerCode {
    /// Written on each approval receipt.
    credential_id: String,
    salt: String,
    rounds: u32,
    hash: String,
    wrong: u8,
    closed_until: Option<u64>,
}

/// Proof that the right code was given just now. Only [`OwnerCode::check`] makes one.
#[derive(Debug, PartialEq, Eq)]
pub struct Present(String);

impl Present {
    pub fn credential_id(&self) -> &str {
        &self.0
    }
}

/// Why the code was not accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeError {
    Wrong { left: u8 },
    Closed { until: u64 },
}

/// Why this code cannot be chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChoiceError {
    /// Not six digits or more.
    Digits,
    /// One digit again and again, or digits in a row.
    TooEasy,
}

fn hash(code: &str, salt: &[u8], rounds: u32) -> String {
    let keyed = Hmac::<Sha256>::new_from_slice(code.as_bytes()).expect("any length is a key");
    let one = |parts: &[&[u8]]| {
        let mut mac = keyed.clone();
        parts.iter().for_each(|p| mac.update(p));
        mac.finalize().into_bytes()
    };
    // PBKDF2 with one block, which is as long as the hash.
    let mut last = one(&[salt, &1u32.to_be_bytes()]);
    let mut sum = last;
    for _ in 1..rounds {
        last = one(&[&last]);
        sum.iter_mut().zip(last).for_each(|(s, l)| *s ^= l);
    }
    hex(&sum)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn easy(digits: &[u8]) -> bool {
    let steps: Vec<i16> = digits
        .windows(2)
        .map(|w| i16::from(w[1]) - i16::from(w[0]))
        .collect();
    [0, 1, -1].iter().any(|s| steps.iter().all(|x| x == s))
}

impl OwnerCode {
    /// Chosen at the first start. `random` is 32 fresh random bytes.
    pub fn choose(code: &str, random: [u8; 32], rounds: u32) -> Result<OwnerCode, ChoiceError> {
        let digits = code.as_bytes();
        if !(MIN_DIGITS..=MAX_DIGITS).contains(&digits.len())
            || !digits.iter().all(u8::is_ascii_digit)
        {
            return Err(ChoiceError::Digits);
        }
        if easy(digits) {
            return Err(ChoiceError::TooEasy);
        }
        let (salt, id) = random.split_at(16);
        Ok(OwnerCode {
            credential_id: format!("owner-code-{}", short_id(&hex(&id[..6]), 12)),
            salt: hex(salt),
            rounds,
            hash: hash(code, hex(salt).as_bytes(), rounds),
            wrong: 0,
            closed_until: None,
        })
    }

    /// The id as it goes into a receipt. A state made before ids were made safe may hold one that
    /// is digits and nothing else: the receipt would be refused each time, and Reeve would stop.
    fn safe_id(&self) -> String {
        match self.credential_id.strip_prefix("owner-code-") {
            Some(rest) => format!("owner-code-{}", short_id(rest, rest.len())),
            None => self.credential_id.clone(),
        }
    }

    /// How many seconds no try is taken, after too many wrong ones.
    pub fn closed_for(&self, now: u64) -> Option<u64> {
        let left = self.closed_until?.saturating_sub(now).min(CLOSED_SECS);
        (left > 0).then_some(left)
    }

    /// One try. `now` is the real time. Save this value before anything else happens, whatever
    /// the answer is.
    pub fn check(&mut self, code: &str, now: u64) -> Result<Present, CodeError> {
        if let Some(until) = self.closed_until {
            // A clock that was set back must not close it for longer than five minutes.
            let until = until.min(now.saturating_add(CLOSED_SECS));
            if now < until {
                self.closed_until = Some(until);
                return Err(CodeError::Closed { until });
            }
            self.closed_until = None;
            self.wrong = 0;
        }
        let right = code.len() <= MAX_DIGITS
            && crate::web::same(&hash(code, self.salt.as_bytes(), self.rounds), &self.hash);
        if right {
            self.wrong = 0;
            return Ok(Present(self.safe_id()));
        }
        self.wrong = self.wrong.saturating_add(1);
        if self.wrong >= TRIES {
            let until = now.saturating_add(CLOSED_SECS);
            self.closed_until = Some(until);
            return Err(CodeError::Closed { until });
        }
        Err(CodeError::Wrong {
            left: TRIES - self.wrong,
        })
    }
}
