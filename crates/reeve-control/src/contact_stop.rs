//! A customer's "STOP" (F-CN-02, F-CN-03, BR-031), kept in the receipt ledger so it holds after a
//! restart.
//!
//! - **Written first.** A connector records the word here before the message counts as handled. If
//!   the receipt cannot be written, the provider is told to deliver the message again, and this
//!   process sends nothing to that person meanwhile.
//! - **Read before every send.** The one way out ([`crate::dispatch::dispatch_due_in_scope`]) asks
//!   [`may_contact`] for each message, on every channel. A record that cannot be read means no.
//! - **A message that was already waiting stays here for good**, also when the customer writes
//!   START later: it was written before they said stop.
//! - **Only the customer can open contact again**, with one of the [`START_WORDS`] in a later
//!   message of their own. Nothing in this module takes the owner's word or a count of clean runs.
//!
//! The receipt holds a code, the customer's alias and the time of the message. Never the text, a
//! phone number, an email address or a hash of one. Times come from the provider's signed message,
//! for STOP and START alike, so an old START that is delivered again does not beat a newer STOP,
//! also when our clock is behind. In the same second STOP wins.

use crate::memory_facts::{ReceiptBook, ReceiptError};
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{append_checked, sha256_hex, verify, Body, DecisionBody, Ledger, Store};

const AGENT: &str = "contact_stop";
const STOPPED: &str = "contact_stopped";
const REOPENED: &str = "contact_reopened";
/// The whole message must be one of these, in any case, with or without a full stop.
pub const STOP_WORDS: [&str; 3] = ["stop", "berhenti", "unsubscribe"];
/// The customer's own words to hear from the business again.
pub const START_WORDS: [&str; 2] = ["start", "mulai"];
/// How far ahead of our clock a provider's time may be.
const MAX_SKEW_SECS: u64 = 300;

/// What a customer's message says about contact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Word {
    Stop,
    Start,
}

/// Reads a whole message as a contact word, or `None` for any other text.
pub fn word_in(text: &str) -> Option<Word> {
    let word = text
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase();
    if STOP_WORDS.contains(&word.as_str()) {
        Some(Word::Stop)
    } else if START_WORDS.contains(&word.as_str()) {
        Some(Word::Start)
    } else {
        None
    }
}

/// The last STOP and START of one customer, as written on the receipts. The time format is fixed,
/// so later times also sort later as text.
fn last_words<S: Store>(
    ledger: &Ledger<S>,
    alias: &str,
) -> Result<(Option<String>, Option<String>), ReceiptError> {
    let entries = ledger.store().entries().map_err(|_| ReceiptError::Failed)?;
    verify(&entries).map_err(|_| ReceiptError::Failed)?;
    let (mut stop, mut start) = (None, None);
    for entry in &entries {
        let f = entry.fields();
        let text = |k: &str| f.get(k).and_then(|v| v.as_str());
        if text("kind") != Some("decision")
            || text("agent") != Some(AGENT)
            || text("conversation_id") != Some(alias)
        {
            continue;
        }
        let at = text("at").map(str::to_string);
        match text("action") {
            Some(STOPPED) => stop = stop.max(at),
            Some(REOPENED) => start = start.max(at),
            _ => {}
        }
    }
    Ok((stop, start))
}

/// May a message written at `written_at` (Unix seconds) go to this customer? `Err` means the
/// record cannot be read, and then the answer is no.
pub fn may_contact<S: Store>(
    ledger: &Ledger<S>,
    alias: &str,
    written_at: u64,
) -> Result<bool, ReceiptError> {
    let (stop, start) = last_words(ledger, alias)?;
    let written = i64::try_from(written_at)
        .map(wib_timestamp)
        .map_err(|_| ReceiptError::Failed)?;
    Ok(match stop {
        None => true,
        // Open again, and this message was written after the customer said stop.
        Some(stop) => start.is_some_and(|start| start > stop) && written > stop,
    })
}

/// Writes down a customer's STOP or START. `said_at` is the time on the provider's signed message.
/// Returns whether the customer may be contacted now. A repeat writes nothing.
pub(crate) fn record<S: Store>(
    book: &mut ReceiptBook<'_, S>,
    alias: &str,
    word: Word,
    said_at: u64,
) -> Result<bool, ReceiptError> {
    // The provider's time, unless it is further ahead of our clock than a clock can be wrong.
    // Both words are kept on that one clock.
    let said = (said_at > 0).then_some(said_at).filter(|said| {
        book.now
            .is_none_or(|now| *said <= now.saturating_add(MAX_SKEW_SECS))
    });
    let at = match word {
        // A STOP counts even when one of the two clocks is missing.
        Word::Stop => said.or(book.now).ok_or(ReceiptError::ClockUnavailable)?,
        Word::Start => match (said, book.now) {
            (Some(said), Some(_)) => said,
            // Without a time we can trust, a START opens nothing.
            _ => return open(book.ledger, alias),
        },
    };
    let at = i64::try_from(at)
        .map(wib_timestamp)
        .map_err(|_| ReceiptError::ClockUnavailable)?;
    let (stop, start) = last_words(book.ledger, alias)?;
    let news = match word {
        Word::Stop => stop.as_ref().is_none_or(|stop| at > *stop),
        // Nothing to open when they never said stop, or said it later than this.
        Word::Start => stop.is_some_and(|stop| at > stop) && start.is_none_or(|start| at > start),
    };
    if news {
        let code = match word {
            Word::Stop => STOPPED,
            Word::Start => REOPENED,
        };
        let body = Body::Decision(DecisionBody {
            trace_hash: sha256_hex(format!("{code}\n{alias}\n{at}").as_bytes()),
            at,
            workspace: AGENT.to_string(),
            run_id: format!("{AGENT}-{alias}"),
            agent: AGENT.to_string(),
            conversation_id: alias.to_string(),
            action: Some(code.to_string()),
            action_class: None,
            subject: None,
        });
        append_checked(book.ledger, book.scanner, &body).map_err(|_| ReceiptError::Failed)?;
    }
    open(book.ledger, alias)
}

fn open<S: Store>(ledger: &Ledger<S>, alias: &str) -> Result<bool, ReceiptError> {
    let (stop, start) = last_words(ledger, alias)?;
    Ok(stop.is_none() || start > stop)
}
