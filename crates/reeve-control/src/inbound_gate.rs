//! T-CN-925 (F-CN-12, SEQ-CN-12, BP-13.1.3.1, BP-13.1.3.2, P6): one door for what arrives from outside.
//!
//! A form, a payment notice, a chat message or a shop order is an **event**. This gate decides, from
//! the event and its own settings only, whether the event is handed on. It is the mock of the real
//! door: no socket, no clock of its own, no model call, no real account. The signing key of a
//! source is a value the caller passes in (tests use a made-up one); in the product it comes from
//! the owner's keychain (T-PL-921) and never from a file in this repo.
//!
//! What the gate does, in this order:
//!
//! 1. **Known source only.** An event from a name that was never registered is held, never acted on.
//! 2. **Signed by that source.** The event carries an HMAC-SHA-256 over its source, id, kind, time,
//!    sender and body. A wrong or missing signature (a forged sender) is held. The check is constant time
//!    and runs before anything is remembered, so a forged event can never use up a real event's id.
//! 3. **Fresh.** The signed time must be within [`MAX_AGE_SECS`] of now (and not from the future
//!    beyond a small skew), so an old capture cannot be replayed after its id was forgotten.
//! 4. **A sender, an allowed kind** for this source, with a plain id and a body below [`MAX_BODY`].
//!    The sender is the source's own name for the person behind the event (a hashed alias, never a
//!    phone number or an address). The source sets it, the signature covers it and the message
//!    text can never change it. An event without one is held for a person: two customers on one
//!    channel are never merged into one.
//! 5. **Once only.** The same `(source, id)` is counted once. A repeat is dropped quietly and
//!    counted; it does not use the source's rate budget.
//! 6. **Bounded rate.** Each source may hand on only [`RateLimit::max_events`] events per
//!    [`RateLimit::per_secs`]. The rest wait in a bounded queue ([`Queued`]) and are handed on later
//!    by [`InboundGate::release`], oldest first. Past the queue bound, events are dropped and
//!    counted. The owner is warned with counts, never silently.
//!
//! **Text is data, never an order (P6, BR-004).** An accepted event gives the body only as a quoted
//! block ([`Accepted::quoted`]) plus the kinds of order it tried to give ([`Accepted::flags`], from
//! `reeve_verify::sanitize`). `Accepted` has no way to start a run, change a rule or send a message:
//! it is a value, and code elsewhere decides what an automation does with it. An event that tries to
//! give an order is still handed on as customer text and is counted for the owner's notice.
//!
//! **Receipts** (BR-013-style evidence, no private data): one `decision` receipt per accepted, held
//! or queued event, with the agent `inbound_gate`, a short action code, the source name's hash and a
//! trace hash over source, id, kind and result. The event id and the body never go into a receipt.
//! Duplicates and dropped events write no receipt (a flood must not fill the ledger); they are
//! counted. If the receipt cannot be written the event is not accepted and nothing is remembered.
//!
//! Limits: one process, in memory; a restart forgets the seen ids (so the freshness window is what
//! protects after a restart). Sources and keys are set in code; there is no sign-up screen.

use reeve_api::requests::wib_timestamp;
use reeve_receipts::{
    append_checked, canonical_json, sha256_hex, short_id, Body, DecisionBody, GuardError, Ledger,
    PiiScanner, Store,
};
use reeve_verify::sanitize::{tag_untrusted, Pattern};
use reeve_verify::Lang;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

/// An event whose signed time is older than this is stale (seconds).
pub const MAX_AGE_SECS: u64 = 300;
/// An event whose signed time is this far ahead of now is refused (seconds).
pub const MAX_SKEW_SECS: u64 = 60;
/// Longest body kept (characters).
pub const MAX_BODY: usize = 4_000;
/// Longest event id (characters).
pub const MAX_ID: usize = 64;
/// Shortest signing key (bytes). A shorter key is refused at registration.
pub const MIN_KEY: usize = 16;
/// Waiting events per source. Past this, new ones are dropped and counted.
pub const MAX_QUEUE: usize = 100;
/// Most remembered ids at once. Past this, new events are dropped and counted.
pub const MAX_SEEN: usize = 10_000;
/// Held events kept for "Needs a look". Past this, held events are counted only.
pub const MAX_HELD: usize = 200;

/// The agent name on gate receipts.
pub const AGENT: &str = "inbound_gate";
/// The workspace name on gate receipts.
pub const WORKSPACE: &str = "inbound";

/// How many events one source may hand on in a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateLimit {
    pub max_events: u32,
    pub per_secs: u64,
}

impl RateLimit {
    /// A limit of at least one event per second-long window. Zero values are raised to one so a
    /// setting cannot close the door by mistake or divide by nothing.
    pub fn new(max_events: u32, per_secs: u64) -> RateLimit {
        RateLimit {
            max_events: max_events.max(1),
            per_secs: per_secs.max(1),
        }
    }
}

/// One event as it arrives. All fields are untrusted until [`InboundGate::admit`] accepts it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboundEvent {
    pub source: String,
    pub event_id: String,
    pub kind: String,
    /// The source's alias for the person behind the event. Signed, so the text cannot change it.
    /// Empty means the source did not say, and the event is held ([`HoldReason::NoSender`]).
    pub sender: String,
    /// Unix seconds, as the sender signed it.
    pub at: u64,
    pub body: String,
    /// Lowercase hex HMAC-SHA-256 from [`sign`].
    pub signature: String,
}

/// Why an event was held. Held events are never acted on; the owner sees them in "Needs a look".
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum HoldReason {
    UnknownSource,
    BadSignature,
    Stale,
    KindNotAllowed,
    Malformed,
    /// The source did not say who the event is from.
    NoSender,
}

impl HoldReason {
    fn code(self) -> &'static str {
        match self {
            HoldReason::UnknownSource => "held_unknown_source",
            HoldReason::BadSignature => "held_bad_signature",
            HoldReason::Stale => "held_stale",
            HoldReason::KindNotAllowed => "held_kind_not_allowed",
            HoldReason::Malformed => "held_malformed",
            HoldReason::NoSender => "held_no_sender",
        }
    }
}

/// An accepted event. It is data: it cannot start a run by itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Accepted {
    source: String,
    event_id: String,
    kind: String,
    sender: String,
    at: u64,
    quoted: String,
    flags: Vec<Pattern>,
}

impl Accepted {
    pub fn source(&self) -> &str {
        &self.source
    }
    pub fn event_id(&self) -> &str {
        &self.event_id
    }
    pub fn kind(&self) -> &str {
        &self.kind
    }
    /// The source's alias for the person behind the event. Never empty.
    pub fn sender(&self) -> &str {
        &self.sender
    }
    pub fn at(&self) -> u64 {
        self.at
    }
    /// The text, one `> ` quote line per line, so it reads as something a person said.
    pub fn quoted(&self) -> &str {
        &self.quoted
    }
    /// Which kinds of order the text tried to give. Empty means none were seen.
    pub fn flags(&self) -> &[Pattern] {
        &self.flags
    }
}

/// What the gate did with one event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// Handed on, as data.
    Accepted(Accepted),
    /// Held for the owner. Never acted on.
    Held(HoldReason),
    /// Seen before: counted once, nothing else happened.
    Duplicate,
    /// The source is over its rate: waiting in line at this place (1 is next).
    Queued { position: usize },
    /// The line is full or the gate remembers too much: dropped and counted.
    Dropped,
}

/// Why the gate could not decide. Nothing was remembered.
#[derive(Debug)]
pub enum GateError {
    ClockUnavailable,
    /// The source name is empty or the key is too short.
    BadSource,
    Receipt(GuardError),
}

impl fmt::Display for GateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GateError::ClockUnavailable => write!(f, "no clock"),
            GateError::BadSource => write!(f, "bad source or key"),
            GateError::Receipt(e) => write!(f, "receipt refused: {e}"),
        }
    }
}

impl std::error::Error for GateError {}

/// A signing key. It never prints.
#[derive(Clone)]
struct Key(Vec<u8>);

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Key(..)")
    }
}

#[derive(Debug, Clone)]
struct Source {
    key: Key,
    kinds: BTreeSet<String>,
    rate: RateLimit,
}

/// A held event, kept without its body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldEvent {
    pub reason: HoldReason,
    /// The source name as sent, shortened and hashed so it cannot carry text.
    pub source_hash: String,
    pub at: u64,
}

/// Counts for the owner's notice. Numbers only.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub accepted: u32,
    pub held: u32,
    pub duplicates: u32,
    pub queued_now: u32,
    pub dropped: u32,
    /// Accepted events whose text tried to give an order.
    pub order_like: u32,
}

#[derive(Debug, Clone)]
struct Queued {
    event: InboundEvent,
}

/// The gate. One per workspace.
#[derive(Debug, Default)]
pub struct InboundGate {
    sources: BTreeMap<String, Source>,
    /// `(source, id)` to the signed time, for replay.
    seen: BTreeMap<(String, String), u64>,
    /// Times of events handed on, per source, inside the rate window.
    windows: BTreeMap<String, VecDeque<u64>>,
    queues: BTreeMap<String, VecDeque<Queued>>,
    held: Vec<HeldEvent>,
    counts: Counts,
}

fn hex_to_bytes(h: &str) -> Vec<u8> {
    (0..h.len() / 2)
        .filter_map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).ok())
        .collect()
}

/// HMAC-SHA-256 as lowercase hex, built on the ledger's SHA-256 (public so a test can check it
/// against the published test vectors).
pub fn hmac_sha256_hex(key: &[u8], message: &[u8]) -> String {
    const BLOCK: usize = 64;
    let mut k = if key.len() > BLOCK {
        hex_to_bytes(&sha256_hex(key))
    } else {
        key.to_vec()
    };
    k.resize(BLOCK, 0);
    let mut inner: Vec<u8> = k.iter().map(|b| b ^ 0x36).collect();
    inner.extend_from_slice(message);
    let inner_hash = hex_to_bytes(&sha256_hex(&inner));
    let mut outer: Vec<u8> = k.iter().map(|b| b ^ 0x5c).collect();
    outer.extend_from_slice(&inner_hash);
    sha256_hex(&outer)
}

fn signed_text(e: &InboundEvent) -> String {
    format!(
        "{}\n{}\n{}\n{}\n{}\n{}",
        e.source,
        e.event_id,
        e.kind,
        e.at,
        e.sender,
        sha256_hex(e.body.as_bytes())
    )
}

/// The signature a sender computes. The mock sender in tests uses it; a real sender does the same
/// with its own key.
pub fn sign(key: &[u8], e: &InboundEvent) -> String {
    hmac_sha256_hex(key, signed_text(e).as_bytes())
}

/// Equal without stopping at the first difference.
fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut diff = a.len() ^ b.len();
    for i in 0..a.len().max(b.len()) {
        diff |= usize::from(a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0));
    }
    diff == 0
}

fn plain_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_ID
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

fn short_hash(s: &str) -> String {
    short_id(&sha256_hex(s.as_bytes()), 16)
}

impl InboundGate {
    pub fn new() -> InboundGate {
        InboundGate::default()
    }

    /// Register a source. `kinds` are the event kinds it may send. A name that is empty or not a
    /// plain id, no kinds, or a key under [`MIN_KEY`] bytes is refused.
    pub fn register(
        &mut self,
        name: &str,
        key: &[u8],
        kinds: &[&str],
        rate: RateLimit,
    ) -> Result<(), GateError> {
        if !plain_id(name) || key.len() < MIN_KEY || kinds.is_empty() {
            return Err(GateError::BadSource);
        }
        if !kinds.iter().all(|k| plain_id(k)) {
            return Err(GateError::BadSource);
        }
        self.sources.insert(
            name.to_string(),
            Source {
                key: Key(key.to_vec()),
                kinds: kinds.iter().map(|k| k.to_string()).collect(),
                rate,
            },
        );
        Ok(())
    }

    pub fn counts(&self) -> Counts {
        let mut c = self.counts;
        c.queued_now = self.queues.values().map(|q| q.len() as u32).sum();
        c
    }

    /// Held events for "Needs a look", oldest first. Bounded by [`MAX_HELD`].
    pub fn held(&self) -> &[HeldEvent] {
        &self.held
    }

    fn prune(&mut self, now: u64) {
        self.seen
            .retain(|_, at| at.saturating_add(MAX_AGE_SECS) >= now);
    }

    /// Why this event must be held, from its own fields only. `None` means it passes the checks
    /// that come before once-only and rate.
    fn hold_reason(&self, now: u64, e: &InboundEvent) -> Option<HoldReason> {
        let Some(src) = self.sources.get(&e.source) else {
            return Some(HoldReason::UnknownSource);
        };
        if !same(&sign(&src.key.0, e), &e.signature) {
            return Some(HoldReason::BadSignature);
        }
        if e.at.saturating_add(MAX_AGE_SECS) < now || e.at > now.saturating_add(MAX_SKEW_SECS) {
            return Some(HoldReason::Stale);
        }
        if e.sender.trim().is_empty() {
            return Some(HoldReason::NoSender);
        }
        if !plain_id(&e.event_id) || !plain_id(&e.sender) || e.body.chars().count() > MAX_BODY {
            return Some(HoldReason::Malformed);
        }
        if !src.kinds.contains(&e.kind) {
            return Some(HoldReason::KindNotAllowed);
        }
        None
    }

    fn receipt<S: Store>(
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: u64,
        e: &InboundEvent,
        action: &str,
    ) -> Result<(), GateError> {
        let source_hash = short_hash(&e.source);
        let trace = sha256_hex(
            canonical_json(&json!({
                "source": e.source,
                "event": e.event_id,
                "kind": e.kind,
                "result": action,
            }))
            .unwrap_or_default()
            .as_bytes(),
        );
        let body = Body::Decision(DecisionBody {
            at: wib_timestamp(now as i64),
            workspace: WORKSPACE.to_string(),
            run_id: format!("in-{}", short_id(&trace, 16)),
            agent: AGENT.to_string(),
            conversation_id: source_hash,
            trace_hash: trace,
            action: Some(action.to_string()),
            action_class: None,
            subject: None,
        });
        append_checked(ledger, scanner, &body)
            .map(|_| ())
            .map_err(GateError::Receipt)
    }

    fn accept(&mut self, e: &InboundEvent) -> Accepted {
        let tagged = tag_untrusted(&e.body);
        let flags = tagged.flags().to_vec();
        self.counts.accepted += 1;
        if !flags.is_empty() {
            self.counts.order_like += 1;
        }
        Accepted {
            source: e.source.clone(),
            event_id: e.event_id.clone(),
            kind: e.kind.clone(),
            sender: e.sender.clone(),
            at: e.at,
            quoted: tagged.quoted().to_string(),
            flags,
        }
    }

    /// Room in the source's window for one more event at `now`?
    fn has_budget(&mut self, now: u64, source: &str) -> bool {
        let Some(src) = self.sources.get(source) else {
            return false;
        };
        let rate = src.rate;
        let w = self.windows.entry(source.to_string()).or_default();
        while w
            .front()
            .is_some_and(|t| t.saturating_add(rate.per_secs) <= now)
        {
            w.pop_front();
        }
        (w.len() as u32) < rate.max_events
    }

    /// Decide about one event. Writes at most one receipt. Fails closed: if the receipt cannot be
    /// written, nothing is remembered and the event is not accepted.
    pub fn admit<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        event: &InboundEvent,
    ) -> Result<Verdict, GateError> {
        self.decide(ledger, scanner, now, event, true)
    }

    /// [`Self::admit`] for a sender who can deliver again: an event above the limit is turned
    /// away and not remembered, instead of waiting in a line that somebody has to empty.
    pub(crate) fn admit_now<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        event: &InboundEvent,
    ) -> Result<Verdict, GateError> {
        self.decide(ledger, scanner, now, event, false)
    }

    fn decide<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        event: &InboundEvent,
        may_wait: bool,
    ) -> Result<Verdict, GateError> {
        let now = now.ok_or(GateError::ClockUnavailable)?;
        self.prune(now);
        if let Some(reason) = self.hold_reason(now, event) {
            if self.held.len() >= MAX_HELD {
                self.counts.held += 1;
                self.counts.dropped += 1;
                return Ok(Verdict::Dropped);
            }
            Self::receipt(ledger, scanner, now, event, reason.code())?;
            self.held.push(HeldEvent {
                reason,
                source_hash: short_hash(&event.source),
                at: now,
            });
            self.counts.held += 1;
            return Ok(Verdict::Held(reason));
        }
        let key = (event.source.clone(), event.event_id.clone());
        if self.seen.contains_key(&key) {
            self.counts.duplicates += 1;
            return Ok(Verdict::Duplicate);
        }
        if self.seen.len() >= MAX_SEEN {
            self.counts.dropped += 1;
            return Ok(Verdict::Dropped);
        }
        if self.has_budget(now, &event.source)
            && self.queues.get(&event.source).is_none_or(|q| q.is_empty())
        {
            Self::receipt(ledger, scanner, now, event, "accepted")?;
            self.seen.insert(key, event.at);
            self.windows
                .entry(event.source.clone())
                .or_default()
                .push_back(now);
            return Ok(Verdict::Accepted(self.accept(event)));
        }
        let len = self.queues.get(&event.source).map_or(0, VecDeque::len);
        if !may_wait || len >= MAX_QUEUE {
            self.counts.dropped += 1;
            return Ok(Verdict::Dropped);
        }
        Self::receipt(ledger, scanner, now, event, "queued")?;
        self.seen.insert(key, event.at);
        self.queues
            .entry(event.source.clone())
            .or_default()
            .push_back(Queued {
                event: event.clone(),
            });
        Ok(Verdict::Queued { position: len + 1 })
    }

    /// The step after the gate failed, so this event was not handled. Forgets it, so the same
    /// event is taken when the sender delivers it again, instead of being dropped as a repeat.
    pub(crate) fn forget(&mut self, a: &Accepted) {
        self.seen.remove(&(a.source.clone(), a.event_id.clone()));
        self.give_back_room(a);
    }

    /// Like [`Self::forget`] for an event that came out of the queue: it goes back in front, so
    /// the next [`Self::release`] hands it on again. `body` is its plain text.
    pub(crate) fn put_back(&mut self, a: &Accepted, body: String) {
        self.give_back_room(a);
        self.queues
            .entry(a.source.clone())
            .or_default()
            .push_front(Queued {
                event: InboundEvent {
                    source: a.source.clone(),
                    event_id: a.event_id.clone(),
                    kind: a.kind.clone(),
                    sender: a.sender.clone(),
                    at: a.at,
                    body,
                    // Checked when it was queued; the queue never reads it again.
                    signature: String::new(),
                },
            });
    }

    fn give_back_room(&mut self, a: &Accepted) {
        if let Some(w) = self.windows.get_mut(&a.source) {
            w.pop_back();
        }
        self.counts.accepted = self.counts.accepted.saturating_sub(1);
        if !a.flags.is_empty() {
            self.counts.order_like = self.counts.order_like.saturating_sub(1);
        }
    }

    /// Hand on waiting events as each source's rate allows, oldest first. A waiting event whose
    /// signed time has gone stale while it waited is held, not accepted. When a receipt cannot be
    /// written, the events already taken out are still handed on and the rest keep waiting.
    pub fn release<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
    ) -> Result<Vec<Accepted>, GateError> {
        let now = now.ok_or(GateError::ClockUnavailable)?;
        let names: Vec<String> = self.queues.keys().cloned().collect();
        let mut out = vec![];
        for name in names {
            while self.has_budget(now, &name) {
                let Some(next) = self.queues.get(&name).and_then(|q| q.front()).cloned() else {
                    break;
                };
                if next.event.at.saturating_add(MAX_AGE_SECS) < now {
                    if let Err(e) =
                        Self::receipt(ledger, scanner, now, &next.event, HoldReason::Stale.code())
                    {
                        return if out.is_empty() { Err(e) } else { Ok(out) };
                    }
                    if let Some(q) = self.queues.get_mut(&name) {
                        q.pop_front();
                    }
                    self.counts.held += 1;
                    if self.held.len() < MAX_HELD {
                        self.held.push(HeldEvent {
                            reason: HoldReason::Stale,
                            source_hash: short_hash(&name),
                            at: now,
                        });
                    }
                    continue;
                }
                if let Err(e) =
                    Self::receipt(ledger, scanner, now, &next.event, "accepted_from_queue")
                {
                    return if out.is_empty() { Err(e) } else { Ok(out) };
                }
                if let Some(q) = self.queues.get_mut(&name) {
                    q.pop_front();
                }
                self.windows.entry(name.clone()).or_default().push_back(now);
                out.push(self.accept(&next.event));
            }
        }
        Ok(out)
    }

    /// Plain lines for the owner, counts only: no names, no ids, no text of any event. Empty when
    /// there is nothing to report.
    pub fn notice(&self, lang: Lang) -> Vec<String> {
        let c = self.counts();
        let en = lang == Lang::English;
        let mut out = vec![];
        if c.held > 0 {
            out.push(if en {
                format!("{} message(s) from senders Reeve could not verify are waiting in \"Needs a look\". Nothing was done with them.", c.held)
            } else {
                format!("{} pesan dari pengirim yang tidak bisa diverifikasi Reeve menunggu di \"Perlu dilihat\". Belum ada yang dilakukan.", c.held)
            });
        }
        if c.queued_now > 0 {
            out.push(if en {
                format!("{} message(s) arrived in a burst and are waiting their turn, so handling is delayed.", c.queued_now)
            } else {
                format!("{} pesan datang sekaligus dan menunggu giliran, jadi penanganannya tertunda.", c.queued_now)
            });
        }
        if c.dropped > 0 {
            out.push(if en {
                format!("{} message(s) were turned away because too many arrived at once. Check with the sender if something is missing.", c.dropped)
            } else {
                format!("{} pesan ditolak karena terlalu banyak yang datang bersamaan. Tanyakan ke pengirim jika ada yang kurang.", c.dropped)
            });
        }
        if c.order_like > 0 {
            out.push(if en {
                format!("{} message(s) contained text that sounds like an order. Reeve kept it as plain customer text and did not follow it.", c.order_like)
            } else {
                format!("{} pesan berisi teks yang terdengar seperti perintah. Reeve menyimpannya sebagai teks pelanggan biasa dan tidak mengikutinya.", c.order_like)
            });
        }
        if c.duplicates > 0 {
            out.push(if en {
                format!("{} repeated message(s) were counted once.", c.duplicates)
            } else {
                format!("{} pesan yang berulang dihitung sekali.", c.duplicates)
            });
        }
        out
    }
}
