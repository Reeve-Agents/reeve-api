//! T-WF-854: what happened to each send, written down, and safe after a crash.
//!
//! After the connector answers (T-CN-850), the answer is stored as a receipt:
//!
//! | Answer | Receipt | Item | Next |
//! |---|---|---|---|
//! | accepted | `message_sent` (1 send receipt) | `Sent` | nothing |
//! | not delivered | `exception_raised`, ref `send_failed` | `Failed` | may be tried again, up to [`MAX_ATTEMPTS`] |
//! | no answer after the send started | `exception_raised`, ref `send_unknown` | `Unknown` | **0 automatic resends**, 1 owner card, default hold |
//!
//! The ledger is the memory, not the process. [`send_trail`] reads it back, so a message that was
//! finished is never sent again, even by a restarted program that was handed the item again.
//! [`recover`] is the restart step: a send that started but has no outcome (the program stopped
//! mid-sweep) becomes `Unknown` and raises the same single owner card. Nothing is ever resent
//! because of a restart.
//!
//! Acting on the owner's answer to the card (hold, "it was sent", "send it again") lives in
//! [`crate::unknown_answer`] (T-WF-855). The cards are defined in English and Indonesian, in plain
//! business words, and checked by [`check_unknown_card`].
//!
//! The same steps fit a rent reminder, an invoice, a bill, a subscription notice or a post.
//! Library only: no network, no clock of its own, no model calls.

use crate::dispatch::{DispatchError, Held};
use crate::outbox::{undo_run_id, IdempotencyKey, ItemStatus, Outbox, OutboxItem};
use crate::p2_defs::{check, Choice, OnSilence, P2Template, Undo, JARGON};
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{
    append_checked, Body, GuardError, Ledger, OperationBody, OperationEvent, PiiScanner, Store,
};
use reeve_verify::Lang;

/// Receipt ref for a send the connector refused. Safe to try again.
pub const REF_FAILED: &str = "send_failed";
/// Receipt ref for a send with no answer. Never tried again by itself.
pub const REF_UNKNOWN: &str = "send_unknown";
/// Most sends for one message, counting the first. `[AWAITING DECISION]`: 3 until Hans says.
pub const MAX_ATTEMPTS: usize = 3;
/// Name of the owner card for a send nobody can vouch for.
pub const UNKNOWN_CARD_NAME: &str = "send_unsure";
/// The cost line of the card in practice mode.
const MOCK_COST: &str = "Rp0";

/// Where one message stands, as the ledger tells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendState {
    /// Staged, or not seen yet. No send has started.
    NotStarted,
    /// The owner undid it, or the customer said STOP before it left.
    Undone,
    /// A send started and no outcome was stored (the program may have stopped mid-send).
    InFlight,
    /// The connector accepted it.
    Sent,
    /// The connector refused it.
    Failed,
    /// It may or may not have gone out.
    Unknown,
}

/// The state of one message and how many sends were started for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SendTrail {
    pub state: SendState,
    pub attempts: usize,
}

/// Read the ledger for one key. The last receipt about it decides the state. `None` means the
/// ledger could not be read, so nothing may be sent.
pub fn send_trail<S: Store>(ledger: &Ledger<S>, key: &IdempotencyKey) -> Option<SendTrail> {
    let entries = ledger.store().entries().ok()?;
    let mut trail = SendTrail {
        state: SendState::NotStarted,
        attempts: 0,
    };
    for e in &entries {
        let f = e.fields();
        let text_of = |k: &str| f.get(k).and_then(|v| v.as_str());
        if text_of("operation_id") != Some(key.as_str()) {
            continue;
        }
        match (text_of("kind"), text_of("event"), text_of("ref")) {
            (Some("lifecycle"), Some("outbox_undone"), _) => trail.state = SendState::Undone,
            (Some("operation"), Some("send_started"), _) => {
                trail.state = SendState::InFlight;
                trail.attempts += 1;
            }
            (Some("operation"), Some("message_sent"), _) => trail.state = SendState::Sent,
            // The owner checked and says it went out (T-WF-855). Counts as sent: no resend.
            (Some("operation"), Some("message_sent_by_owner"), _) => trail.state = SendState::Sent,
            (Some("operation"), Some("exception_raised"), Some(REF_FAILED)) => {
                trail.state = SendState::Failed
            }
            (Some("operation"), Some("exception_raised"), Some(REF_UNKNOWN)) => {
                trail.state = SendState::Unknown
            }
            _ => {}
        }
    }
    Some(trail)
}

/// One operation receipt for an outbox item. Alias only, never the text.
pub(crate) fn operation(
    item: &OutboxItem,
    now: u64,
    event: OperationEvent,
    r#ref: Option<&str>,
    channel: &str,
) -> Body {
    Body::Operation(OperationBody {
        recipe_version_hash: None,
        at: wib_timestamp(now as i64),
        operation_id: item.key.0.clone(),
        rail: crate::dispatch::MOCK_CHANNEL.into(),
        event,
        tenant: Some(item.parts.tenant_alias.clone()),
        amount: None,
        r#ref: r#ref.map(String::from),
        channel: Some(channel.into()),
        receipt_hash: item.text_hash.clone(),
    })
}

/// Store the outcome receipt for a finished send. Returns the new status, or the reason the
/// receipt could not be written (then the item stays `Sending` and is never resent).
pub(crate) fn record_outcome<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: u64,
    item: &OutboxItem,
    channel: &str,
    status: ItemStatus,
) -> Result<(), GuardError> {
    let (event, r#ref) = match status {
        ItemStatus::Sent => (OperationEvent::MessageSent, None),
        ItemStatus::Failed => (OperationEvent::ExceptionRaised, Some(REF_FAILED)),
        _ => (OperationEvent::ExceptionRaised, Some(REF_UNKNOWN)),
    };
    append_checked(
        ledger,
        scanner,
        &operation(item, now, event, r#ref, channel),
    )
    .map(|_| ())
}

/// The owner card for a send that may or may not have gone out. Raised once per message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownCard {
    /// The message it is about.
    pub key: IdempotencyKey,
    pub tenant_alias: String,
    pub english: P2Template,
    pub indonesian: P2Template,
}

impl UnknownCard {
    pub(crate) fn for_item(item: &OutboxItem) -> UnknownCard {
        UnknownCard {
            key: item.key.clone(),
            tenant_alias: item.parts.tenant_alias.clone(),
            english: unknown_card(Lang::English),
            indonesian: unknown_card(Lang::Indonesian),
        }
    }
}

fn choice(label: &str, recommended: bool) -> Choice {
    Choice {
        label: label.to_string(),
        recommended,
    }
}

/// The P2 card "Not sure the reminder went out. Check before retrying?". Default: hold.
pub fn unknown_card(lang: Lang) -> P2Template {
    match lang {
        Lang::English => P2Template {
            name: UNKNOWN_CARD_NAME.to_string(),
            question: "Not sure the reminder went out. Check before retrying?".to_string(),
            choices: vec![
                choice("Hold it", true),
                choice("It was sent", false),
                choice("Send it again", false),
                choice("Explain first", false),
            ],
            reason: "Reeve lost the answer after sending, so sending again could reach the person twice.".to_string(),
            impact: "If you hold it, nothing more goes out until you check. If you send again, the person may get the message twice.".to_string(),
            risk: "Holding it only costs a short delay. A message that already went out cannot be taken back.".to_string(),
            cost: format!("{MOCK_COST}. This is practice mode, nothing really goes out."),
            explain_first: "Reeve started the send but never heard back, so it cannot tell if the message arrived. Check your sent messages, then tell Reeve what you found.".to_string(),
            on_silence: OnSilence::Wait,
            silence_after: "Nothing is sent again, and Reeve asks again at the next check".to_string(),
            undo: Undo::No,
        },
        Lang::Indonesian => P2Template {
            name: UNKNOWN_CARD_NAME.to_string(),
            question: "Belum pasti pengingat terkirim. Cek dulu sebelum coba lagi?".to_string(),
            choices: vec![
                choice("Tahan dulu", true),
                choice("Sudah terkirim", false),
                choice("Kirim lagi", false),
                choice("Jelaskan dulu", false),
            ],
            reason: "Reeve tidak menerima jawaban setelah mengirim, jadi mengirim lagi bisa sampai dua kali ke orangnya.".to_string(),
            impact: "Jika ditahan, tidak ada yang terkirim sampai Anda cek. Jika dikirim lagi, orangnya mungkin menerima pesan dua kali.".to_string(),
            risk: "Menahan hanya menunda sebentar. Pesan yang sudah terkirim tidak bisa ditarik kembali.".to_string(),
            cost: format!("{MOCK_COST}. Ini mode latihan, tidak ada yang benar-benar terkirim."),
            explain_first: "Reeve sudah mulai mengirim tetapi tidak mendapat kabar, jadi tidak tahu apakah pesan sampai. Cek pesan terkirim Anda, lalu beri tahu Reeve hasilnya.".to_string(),
            on_silence: OnSilence::Wait,
            silence_after: "Tidak ada yang dikirim ulang, dan Reeve bertanya lagi saat pemeriksaan berikutnya".to_string(),
            undo: Undo::No,
        },
    }
}

/// Words that belong to the machine, not the owner.
const INTERNAL: [&str; 7] = [
    "idem_",
    "ledger",
    "receipt",
    "connector",
    "outbox",
    "hash",
    "send_unknown",
];

/// Problems with the unknown-send card, in plain words. Empty means valid in this language.
pub fn check_unknown_card(t: &P2Template, lang: Lang) -> Vec<String> {
    let mut bad = check(t);
    let explain = match lang {
        Lang::English => "Explain first",
        Lang::Indonesian => "Jelaskan dulu",
    };
    if !t.choices.iter().any(|c| c.label == explain) {
        bad.push("the card must offer explain first".to_string());
    }
    if t.choices
        .iter()
        .any(|c| c.recommended && c.label == explain)
    {
        bad.push("explain first must never be the recommendation".to_string());
    }
    if t.on_silence != OnSilence::Wait {
        bad.push("silence must hold the message, never send it again".to_string());
    }
    let all = [
        &t.question,
        &t.reason,
        &t.impact,
        &t.risk,
        &t.cost,
        &t.explain_first,
        &t.silence_after,
    ]
    .iter()
    .map(|s| s.to_lowercase())
    .collect::<Vec<_>>()
    .join(" ");
    let words: Vec<&str> = all
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .collect();
    for w in INTERNAL.iter().chain(JARGON.iter()) {
        let found = if w.ends_with('_') {
            words.iter().any(|x| x.starts_with(w))
        } else {
            words.iter().any(|x| x == w)
        };
        if found {
            bad.push(format!("internal or technical word: {w}"));
        }
    }
    bad
}

/// What a restart found.
#[derive(Debug)]
pub struct Recovery {
    /// The rebuilt outbox. Every item has the status the ledger gives it.
    pub outbox: Outbox,
    /// One card for each send that was in flight when the program stopped.
    pub cards: Vec<UnknownCard>,
    /// Messages already marked unknown before the restart. Their card was raised then.
    pub already_unknown: Vec<IdempotencyKey>,
    /// Items left out or left in flight, with the reason. Nothing from here is sent.
    pub held: Vec<(IdempotencyKey, Held)>,
}

/// Rebuild the outbox after a restart from the items the caller kept and the ledger.
///
/// Each item is checked like in a sweep. A send that started but has no outcome is closed as
/// `Unknown` (receipt first) and raises one card. **No send happens here, and none will later
/// without the owner:** `Sent`, `Unknown`, `Undone` and in-flight items never show as due.
pub fn recover<S: Store>(
    items: Vec<OutboxItem>,
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
) -> Result<Recovery, DispatchError> {
    let now = now.ok_or(DispatchError::ClockUnavailable)?;
    let mut kept = Vec::new();
    let mut cards = Vec::new();
    let mut already_unknown = Vec::new();
    let mut held = Vec::new();
    for mut item in items {
        if let Err(why) = crate::dispatch::check_item(&item) {
            held.push((item.key.clone(), why));
            continue;
        }
        if undo_run_id(ledger, &item.key).is_none() {
            held.push((item.key.clone(), Held::LedgerUntrusted));
            continue;
        }
        let Some(trail) = send_trail(ledger, &item.key) else {
            held.push((item.key.clone(), Held::LedgerUntrusted));
            continue;
        };
        item.status = match trail.state {
            SendState::NotStarted => ItemStatus::Staged,
            SendState::Undone => ItemStatus::Undone,
            SendState::Sent => ItemStatus::Sent,
            SendState::Failed => ItemStatus::Failed,
            SendState::Unknown => {
                already_unknown.push(item.key.clone());
                ItemStatus::Unknown
            }
            SendState::InFlight => {
                let channel = crate::dispatch::MOCK_CHANNEL;
                match record_outcome(ledger, scanner, now, &item, channel, ItemStatus::Unknown) {
                    Ok(()) => {
                        cards.push(UnknownCard::for_item(&item));
                        ItemStatus::Unknown
                    }
                    Err(e) => {
                        held.push((item.key.clone(), Held::Receipt(e)));
                        ItemStatus::Sending
                    }
                }
            }
        };
        kept.push(item);
    }
    Ok(Recovery {
        outbox: Outbox::from_items(kept),
        cards,
        already_unknown,
        held,
    })
}
