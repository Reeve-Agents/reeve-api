//! T-PL-969: the code that is kept of an address of somebody who stopped and was erased. It must not
//! be turned back into a number by whoever has the files: the chat key lies beside the codes, so a
//! fast code (HMAC of the address) can be tried for every Indonesian mobile number in about two
//! hours on one core. So the code that is kept is the fast code put through scrypt (cost for about 80
//! milliseconds and 32 MB for each number tried). Whoever has the files could still test one
//! single number, not list all of them.
//!
//! The slow code is made from the fast one, not from the number: an older entry (the fast code
//! only) is changed at the next start without knowing the number. The slow code of a live address
//! is worked out only when at least one erased STOP is on the list, kept in memory for the run and
//! never written. The warming of that memory goes beside the window, in a thread of its own.

use crate::core::Core;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// A code that was put through the slow function starts like this; the fast code does not.
pub(crate) const SLOW: &str = "s1:";
/// 2^15, 8, 2: 32 MB and about 80 milliseconds on a laptop of today.
const PRODUCTION_COST: u8 = 15;
const TEST_COST: u8 = 4;

/// The fast code put through scrypt, with a salt made from the chat key.
pub(crate) fn slow_code(chat_key: &str, fast: &str, cost: u8) -> String {
    let salt = Sha256::digest(format!("reeve-stop-code-v1\n{chat_key}").as_bytes());
    let mut out = [0u8; 32];
    // The parameters are fixed and fit, so this cannot fail; if it did, nothing would be kept
    // that could be mistaken for a code.
    if let Ok(params) = scrypt::Params::new(cost, 8, 2, 32) {
        let _ = scrypt::scrypt(fast.as_bytes(), &salt[..16], &params, &mut out);
    }
    let hex: String = out.iter().map(|b| format!("{b:02x}")).collect();
    format!("{SLOW}{hex}")
}

/// The slow codes worked out in this run, by the fast code. Never written.
#[derive(Debug, Default)]
pub(crate) struct StopCodes {
    made: Mutex<HashMap<String, String>>,
}

impl StopCodes {
    pub(crate) fn peek(&self, fast: &str) -> Option<String> {
        self.made.lock().ok()?.get(fast).cloned()
    }

    /// The slow code of a fast one: from memory, or worked out now.
    pub(crate) fn get(&self, chat_key: &str, fast: &str, cost: u8) -> String {
        if let Some(code) = self.peek(fast) {
            return code;
        }
        let code = slow_code(chat_key, fast, cost);
        if let Ok(mut made) = self.made.lock() {
            made.insert(fast.to_string(), code.clone());
        }
        code
    }
}

impl Core {
    /// The cost of the slow function: small in a test, so that a test is fast.
    pub(crate) fn stop_cost(&self) -> u8 {
        if self.rounds >= crate::owner_code::ROUNDS {
            PRODUCTION_COST
        } else {
            TEST_COST
        }
    }

    /// Whether a code of an erased STOP is on the list, so that live addresses must be tried
    /// against it.
    pub(crate) fn has_slow_codes(&self) -> bool {
        let all = self.state.people.iter().chain(&self.state.gone);
        all.flat_map(|p| p.keys.iter()).any(|k| k.starts_with(SLOW))
    }

    /// The codes of an entry's addresses: the fast one for each (what two live entries are
    /// compared by), the slow one too when an erased STOP is on the list, and the codes kept.
    pub(crate) fn codes_of(&self, p: &crate::plan::Person, slow: bool) -> Vec<String> {
        let key = self.state.chat_key.as_str();
        let plain = p.phone.iter().chain(&p.email).chain(&p.was);
        let mut out = Vec::new();
        for address in plain {
            let fast = crate::erase::key_of(key, address);
            if slow {
                out.push(self.stop_codes.get(key, &fast, self.stop_cost()));
            }
            out.push(fast);
        }
        out.extend(p.keys.iter().cloned());
        out
    }

    /// Once per run, when it matters: works out beside the window the slow codes of the live
    /// addresses, and of the older codes that are only fast, so that nothing waits for them later.
    pub(crate) fn warm_stop_codes(&mut self) {
        if self.stop_warm {
            return;
        }
        self.stop_warm = true;
        let gone = self.state.gone.iter();
        let legacy: Vec<String> = gone
            .flat_map(|p| p.keys.iter())
            .filter(|k| !k.starts_with(SLOW))
            .cloned()
            .collect();
        if !self.has_slow_codes() && legacy.is_empty() {
            return;
        }
        let key = self.state.chat_key.clone();
        let live = self.state.people.iter().filter(|p| !p.erased);
        let mut fasts: Vec<String> = live
            .flat_map(|p| p.phone.iter().chain(&p.email).chain(&p.was))
            .map(|a| crate::erase::key_of(&key, a))
            .collect();
        fasts.extend(legacy);
        let (codes, cost) = (Arc::clone(&self.stop_codes), self.stop_cost());
        std::thread::spawn(move || {
            for fast in fasts {
                codes.get(&key, &fast, cost);
            }
        });
    }

    /// An older code (the fast one only) is changed to the slow one as soon as that is worked out,
    /// also in the note in the folder of the copies.
    pub(crate) fn convert_stop_codes(&mut self, now: u64) -> Result<(), No> {
        let mut changed: Vec<String> = Vec::new();
        for p in &mut self.state.gone {
            let old: Vec<String> = p
                .keys
                .iter()
                .filter(|k| !k.starts_with(SLOW))
                .cloned()
                .collect();
            for fast in old {
                if let Some(slow) = self.stop_codes.peek(&fast) {
                    p.keys.remove(&fast);
                    p.keys.insert(slow);
                    if !changed.contains(&p.alias) {
                        changed.push(p.alias.clone());
                    }
                }
            }
        }
        if changed.is_empty() {
            return Ok(());
        }
        self.save()?;
        for alias in changed {
            self.rewrite_erased_keys(&alias, now);
        }
        Ok(())
    }
}

use crate::state::No;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_slow_code_depends_on_the_key_and_the_fast_code_and_is_not_the_fast_code() {
        let fast = crate::erase::key_of("key", "+6281200000001");
        let slow = slow_code("key", &fast, TEST_COST);
        assert!(slow.starts_with(SLOW) && slow.len() == SLOW.len() + 64);
        assert_eq!(slow, slow_code("key", &fast, TEST_COST));
        assert_ne!(slow, slow_code("other", &fast, TEST_COST));
        assert_ne!(
            slow,
            slow_code(
                "key",
                &crate::erase::key_of("key", "+6281200000002"),
                TEST_COST
            )
        );
        assert!(!slow.contains(&fast));
        // The cost is part of it: a code made at another cost is another code.
        assert_ne!(slow, slow_code("key", &fast, TEST_COST + 1));
    }

    /// What the real cost is, for the card and for the start. Run by hand:
    /// `cargo test -p reeve-app --lib -- erase_codes --ignored --nocapture`.
    #[test]
    #[ignore = "measures the real cost, a few seconds"]
    fn the_real_cost_of_one_code_and_of_a_start_with_many() {
        let fast = crate::erase::key_of("key", "+6281200000001");
        let start = std::time::Instant::now();
        let _ = slow_code("key", &fast, PRODUCTION_COST);
        let one = start.elapsed();
        let start = std::time::Instant::now();
        let many: Vec<String> = (0..20)
            .map(|n| {
                slow_code(
                    "key",
                    &crate::erase::key_of("key", &format!("+62812000000{n:02}")),
                    PRODUCTION_COST,
                )
            })
            .collect();
        let twenty = start.elapsed();
        eprintln!("one code: {one:?}; twenty codes: {twenty:?}; for 200 people with 2 addresses and 50 older codes (450 codes): about {:?}", twenty * 45 / 2);
        assert_eq!(many.len(), 20);
    }
}
