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
//! - **The owner sees why.** A message that was waiting at the STOP ends when its time comes,
//!   with a receipt, and [`stopped_messages`] lists it in plain words, also after a
//!   restart.
//! - **Unclear words hold, and the owner is asked** (KEP-26, [`may_mean_stop`]). Until the owner
//!   answers ([`crate::stop_question`]) nothing goes to that customer. Such words are never
//!   written down as a STOP by themselves.
//!
//! The receipt holds a code, the customer's alias and the time of the message. Never the text, a
//! phone number, an email address or a hash of one. Times come from the provider's signed message,
//! for STOP and START alike, so an old START that is delivered again does not beat a newer STOP,
//! also when our clock is behind. In the same second STOP wins.

use crate::memory_facts::{ReceiptBook, ReceiptError};
use crate::outbox::{undo_run_id, OutboxItem};
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{
    append_checked, sha256_hex, verify, Body, DecisionBody, Ledger, LifecycleBody, LifecycleEvent,
    PiiScanner, Store,
};
use reeve_verify::Lang;
use std::collections::BTreeMap;

const AGENT: &str = "contact_stop";
const STOPPED: &str = "contact_stopped";
/// The start of the reason on the receipt that ends a queued message. The alias follows it.
const STOP_REASON: &str = "customer_stop:";
const REOPENED: &str = "contact_reopened";
const UNSURE: &str = "contact_unsure";
const CLEARED: &str = "contact_unsure_cleared";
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

/// Words that stop or end something, also inside longer words ("berhentikan").
const HALT_STEMS: [&str; 5] = ["stop", "setop", "berhenti", "brenti", "unsub"];
/// Words that turn a following "send" or "chat" into a request to leave them alone.
const REFUSALS: [&str; 5] = ["jangan", "jgn", "dont", "gausah", "nggausah"];
const CONTACT_STEMS: [&str; 10] = [
    "kirim", "chat", "hubungi", "contact", "message", "text", "send", "spam", "ganggu", "telp",
];
const CONTACT_WORDS: [&str; 5] = ["wa", "whatsapp", "sms", "email", "mail"];

/// True for words that may ask us to stop but are not a plain STOP, such as "stop please",
/// "tolong berhenti kirim" or "udah ya jangan chat" (KEP-26). It asks too often rather than too
/// seldom: a sentence about something else only costs the owner one question.
pub fn may_mean_stop(text: &str) -> bool {
    if word_in(text).is_some() {
        return false;
    }
    let lower = text.to_lowercase().replace(['\'', '\u{2019}'], "");
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let before = |i: usize, any: &[&str]| i > 0 && any.contains(&words[i - 1]);
    words.iter().enumerate().any(|(i, word)| {
        let next = &words[i + 1..words.len().min(i + 4)];
        let halt = *word != "stopkontak" && HALT_STEMS.iter().any(|s| word.contains(s));
        let refusal = REFUSALS.contains(word)
            || (*word == "usah" && before(i, &["ga", "gak", "nggak", "ngga", "tidak", "tak"]))
            || (*word == "not" && before(i, &["do"]))
            || (*word == "more" && before(i, &["no"]));
        // "jangan lupa kirim" asks for the message.
        let forget = matches!(next.first(), Some(&"lupa" | &"forget"));
        let contact = next
            .iter()
            .any(|w| CONTACT_WORDS.contains(w) || CONTACT_STEMS.iter().any(|s| w.contains(s)));
        let remove = matches!(*word, "hapus" | "delete" | "remove")
            && next
                .iter()
                .any(|w| matches!(*w, "nomor" | "nomer" | "number" | "me"));
        halt || (refusal && !forget && contact) || remove
    })
}

/// What the receipts hold about one customer. The time format is fixed, so later times also sort
/// later as text.
#[derive(Default)]
struct Last {
    stop: Option<String>,
    start: Option<String>,
    unsure: Option<String>,
    cleared: Option<String>,
}

impl Last {
    /// The time of unclear words the owner has not answered. A STOP of their own, or a later
    /// START, settles them. In the same second they stay open.
    fn open_unsure(&self) -> Option<&String> {
        self.unsure.as_ref().filter(|u| {
            self.cleared.as_ref().is_none_or(|c| c < *u)
                && self.stop.as_ref().is_none_or(|s| s < *u)
                && self.start.as_ref().is_none_or(|s| s <= *u)
        })
    }

    fn open(&self) -> bool {
        (self.stop.is_none() || self.start > self.stop) && self.open_unsure().is_none()
    }
}

fn last<S: Store>(ledger: &Ledger<S>, alias: &str) -> Result<Last, ReceiptError> {
    let entries = ledger.store().entries().map_err(|_| ReceiptError::Failed)?;
    verify(&entries).map_err(|_| ReceiptError::Failed)?;
    let mut last = Last::default();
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
        let slot = match text("action") {
            Some(STOPPED) => &mut last.stop,
            Some(REOPENED) => &mut last.start,
            Some(UNSURE) => &mut last.unsure,
            Some(CLEARED) => &mut last.cleared,
            _ => continue,
        };
        *slot = slot.take().max(at);
    }
    Ok(last)
}

/// When this customer wrote words that still wait for the owner's answer. `None`: nothing waits.
pub fn unsure_since<S: Store>(
    ledger: &Ledger<S>,
    alias: &str,
) -> Result<Option<String>, ReceiptError> {
    Ok(last(ledger, alias)?.open_unsure().cloned())
}

/// One person whose unclear words wait for the owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waiting {
    pub aliases: Vec<String>,
    /// The time of the latest of those words.
    pub at: String,
}

/// Everyone with unclear words that wait for an answer.
pub fn waiting<S: Store>(ledger: &Ledger<S>) -> Result<Vec<Waiting>, ReceiptError> {
    let entries = ledger.store().entries().map_err(|_| ReceiptError::Failed)?;
    let mut groups = BTreeMap::new();
    for entry in &entries {
        let f = entry.fields();
        let text = |k: &str| f.get(k).and_then(|v| v.as_str());
        if text("agent") == Some(AGENT) && text("action") == Some(UNSURE) {
            if let (Some(alias), Some(group)) = (text("conversation_id"), text("run_id")) {
                groups.insert(alias.to_string(), group.to_string());
            }
        }
    }
    let mut waiting: BTreeMap<String, Waiting> = BTreeMap::new();
    for (alias, group) in groups {
        if let Some(at) = last(ledger, &alias)?.open_unsure() {
            let w = waiting.entry(group).or_insert(Waiting {
                aliases: Vec::new(),
                at: at.clone(),
            });
            w.aliases.push(alias);
            w.at = w.at.clone().max(at.clone());
        }
    }
    Ok(waiting.into_values().collect())
}

/// A queued message that never left because its customer said STOP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoppedMessage {
    pub customer_alias: String,
    /// When it ended, in WIB.
    pub at: String,
}

impl StoppedMessage {
    pub fn owner_message(&self, lang: Lang) -> String {
        let who = &self.customer_alias;
        match lang {
            Lang::English => format!("{who}: not sent, the customer asked us to stop."),
            Lang::Indonesian => {
                format!("{who}: tidak dikirim, pelanggan meminta kami berhenti mengirim pesan.")
            }
        }
    }
}

/// Writes down that this message ends unsent. The same event as an undo, so everything that reads
/// the ledger knows it can never leave; the reason says whose word it was.
pub(crate) fn end_message<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: u64,
    item: &OutboxItem,
) -> Result<(), ReceiptError> {
    let run_id = undo_run_id(ledger, &item.key).ok_or(ReceiptError::Failed)?;
    let body = Body::Lifecycle(LifecycleBody {
        at: stamp(now)?,
        run_id,
        event: LifecycleEvent::OutboxUndone,
        operation_id: Some(item.key.as_str().to_string()),
        reason: Some(format!("{STOP_REASON}{}", item.parts.tenant_alias)),
        receipt_hash: Some(item.text_hash.clone()),
    });
    append_checked(ledger, scanner, &body)
        .map(|_| ())
        .map_err(|_| ReceiptError::Failed)
}

/// Every message a STOP ended, oldest first. For the owner's day, count them by customer as
/// [`crate::daily_view::ProblemKind::CustomerStop`].
pub fn stopped_messages<S: Store>(ledger: &Ledger<S>) -> Result<Vec<StoppedMessage>, ReceiptError> {
    let entries = ledger.store().entries().map_err(|_| ReceiptError::Failed)?;
    verify(&entries).map_err(|_| ReceiptError::Failed)?;
    Ok(entries
        .iter()
        .filter_map(|entry| {
            let f = entry.fields();
            let text = |k: &str| f.get(k).and_then(|v| v.as_str());
            let alias = text("reason")?.strip_prefix(STOP_REASON)?;
            (text("kind") == Some("lifecycle") && text("event") == Some("outbox_undone")).then(
                || StoppedMessage {
                    customer_alias: alias.to_string(),
                    at: text("at").unwrap_or_default().to_string(),
                },
            )
        })
        .collect())
}

/// True when this customer said STOP after (or as) a message was written at `written_at`. Such
/// a message never leaves, whatever they say later.
pub(crate) fn stopped_after<S: Store>(
    ledger: &Ledger<S>,
    alias: &str,
    written_at: u64,
) -> Result<bool, ReceiptError> {
    let written = stamp(written_at)?;
    Ok(last(ledger, alias)?
        .stop
        .is_some_and(|stop| written <= stop))
}

/// May a message written at `written_at` (Unix seconds) go to this customer? `Err` means the
/// record cannot be read, and then the answer is no.
pub fn may_contact<S: Store>(
    ledger: &Ledger<S>,
    alias: &str,
    written_at: u64,
) -> Result<bool, ReceiptError> {
    let last = last(ledger, alias)?;
    if last.open_unsure().is_some() {
        return Ok(false);
    }
    let (stop, start) = (last.stop, last.start);
    let written = i64::try_from(written_at)
        .map(wib_timestamp)
        .map_err(|_| ReceiptError::Failed)?;
    Ok(match stop {
        None => true,
        // Open again, and this message was written after the customer said stop.
        Some(stop) => start.is_some_and(|start| start > stop) && written > stop,
    })
}

/// The provider's time, unless it is further ahead of our clock than a clock can be wrong.
fn said_time<S: Store>(book: &ReceiptBook<'_, S>, said_at: u64) -> Option<u64> {
    (said_at > 0).then_some(said_at).filter(|said| {
        book.now
            .is_none_or(|now| *said <= now.saturating_add(MAX_SKEW_SECS))
    })
}

fn stamp(at: u64) -> Result<String, ReceiptError> {
    i64::try_from(at)
        .map(wib_timestamp)
        .map_err(|_| ReceiptError::ClockUnavailable)
}

/// `group` is the first code of the person the message was filed under, so they are asked about
/// once.
fn write<S: Store>(
    book: &mut ReceiptBook<'_, S>,
    group: &str,
    alias: &str,
    code: &str,
    at: String,
) -> Result<(), ReceiptError> {
    let body = Body::Decision(DecisionBody {
        trace_hash: sha256_hex(format!("{code}\n{alias}\n{at}").as_bytes()),
        at,
        workspace: AGENT.to_string(),
        run_id: format!("{AGENT}-{group}"),
        agent: AGENT.to_string(),
        conversation_id: alias.to_string(),
        action: Some(code.to_string()),
        action_class: None,
        subject: None,
    });
    append_checked(book.ledger, book.scanner, &body)
        .map(|_| ())
        .map_err(|_| ReceiptError::Failed)
}

/// Writes down a customer's STOP or START. `said_at` is the time on the provider's signed message.
/// Returns whether the customer may be contacted now. A repeat writes nothing.
pub(crate) fn record<S: Store>(
    book: &mut ReceiptBook<'_, S>,
    alias: &str,
    word: Word,
    said_at: u64,
) -> Result<bool, ReceiptError> {
    // Both words are kept on the provider's clock.
    let said = said_time(book, said_at);
    let at = match word {
        // A STOP counts even when one of the two clocks is missing.
        Word::Stop => said.or(book.now).ok_or(ReceiptError::ClockUnavailable)?,
        Word::Start => match (said, book.now) {
            (Some(said), Some(_)) => said,
            // Without a time we can trust, a START opens nothing.
            _ => return Ok(last(book.ledger, alias)?.open()),
        },
    };
    let at = stamp(at)?;
    let last_said = last(book.ledger, alias)?;
    let newest = |a: &Option<String>| a.as_ref().is_none_or(|a| at > *a);
    let news = match word {
        Word::Stop => newest(&last_said.stop),
        // Nothing to open when they never said stop, or said it later than this. Unclear words
        // are settled by their own START too.
        Word::Start => {
            let after_stop = last_said.stop.as_ref().is_some_and(|stop| at > *stop);
            let after_unsure = last_said.open_unsure().is_some_and(|u| at > *u);
            (after_stop || after_unsure) && newest(&last_said.start)
        }
    };
    if news {
        let code = match word {
            Word::Stop => STOPPED,
            Word::Start => REOPENED,
        };
        write(book, alias, alias, code, at)?;
    }
    Ok(last(book.ledger, alias)?.open())
}

/// Writes down that this customer, under each of these codes, used words that may mean stop
/// (KEP-26). Everything to them waits from here on. Words older than a STOP, an answer or a
/// repeat write nothing.
pub(crate) fn record_unsure<S: Store>(
    book: &mut ReceiptBook<'_, S>,
    aliases: &[String],
    said_at: u64,
) -> Result<(), ReceiptError> {
    let at = said_time(book, said_at)
        .or(book.now)
        .ok_or(ReceiptError::ClockUnavailable)?;
    let at = stamp(at)?;
    for alias in aliases {
        let last = last(book.ledger, alias)?;
        let newer = |a: &Option<String>| a.as_ref().is_none_or(|a| at > *a);
        if newer(&last.unsure) && newer(&last.stop) && newer(&last.cleared) {
            write(book, &aliases[0], alias, UNSURE, at.clone())?;
        }
    }
    Ok(())
}

/// A Reeve that was put back from a copy cannot know what customers wrote to the old one since
/// (T-PL-965). This marks one customer like words that may mean stop: nothing goes to them until
/// the owner says if they stopped ([`settle_maybe_stopped`]).
pub fn mark_maybe_stopped<S: Store>(
    book: &mut ReceiptBook<'_, S>,
    alias: &str,
    now: u64,
) -> Result<(), ReceiptError> {
    record_unsure(book, &[alias.to_string()], now)
}

/// The owner's answer for a customer marked by [`mark_maybe_stopped`]: they stopped (a STOP is
/// written), or they did not (contact is open again). `false`: there was nothing to answer.
pub fn settle_maybe_stopped<S: Store>(
    book: &mut ReceiptBook<'_, S>,
    alias: &str,
    stopped: bool,
    now: u64,
) -> Result<bool, ReceiptError> {
    let at = stamp(now)?;
    settle_unsure(book, alias, &at, stopped)
}

/// The owner's answer to unclear words written at `asked_at`. A yes is a STOP from the latest of
/// them. A no covers the words the owner saw: later ones still wait.
pub(crate) fn settle_unsure<S: Store>(
    book: &mut ReceiptBook<'_, S>,
    alias: &str,
    asked_at: &str,
    stop: bool,
) -> Result<bool, ReceiptError> {
    let Some(latest) = last(book.ledger, alias)?.open_unsure().cloned() else {
        return Ok(false);
    };
    if stop {
        write(book, alias, alias, STOPPED, latest)?;
    } else {
        write(book, alias, alias, CLEARED, asked_at.to_string())?;
    }
    Ok(true)
}
