//! T-DP-947: prepare and send a quote (BP-2.2.2, BP-2.2.2.2, BP-2.2.2.3; F-DP-09, F-CT-03,
//! SEQ-DP-09, BR-003, BR-012, BR-031).
//!
//! A quote from [`crate::quote`] is shown as "Approve this quote?". It always asks. After the
//! owner's yes it goes once through the outbox, waits out the 10 minute undo and leaves only by
//! scoped dispatch.
//!
//! **The fact that makes it safe:** the yes is for one version of the quote. Any change to the
//! items, prices, discount, date, customer or language is a new version with its own outbox key,
//! which takes back the earlier one if it has not left.
//!
//! A quote can wait longer than the undo time (a pause, a sender that is down), so it is looked
//! at once more just before it goes: [`QuoteDesk::check_due`] before every sweep. The sweep holds
//! a quote that was not.
//!
//! The ledger keeps the versions, so a restart does not send one twice or forget a "no". Cards
//! and queued messages are memory only. Mock data only. No network, no clock of its own, no
//! model calls.

use crate::contact_stop::{end_message, may_contact, unsure_since};
use crate::cost_card::rupiah;
use crate::limits::ActionClass;
use crate::message_stop::stop_queued;
use crate::order_confirm::MessageFate;
use crate::outbox::{
    declined_in_ledger, record_decline, staged_in_ledger, undo_run_id, Approval, IdempotencyKey,
    ItemStatus, KeyParts, Origin, Outbox, OutboxError, OutboxItem, Queued, StageRequest,
    UNDO_WINDOW_SECS,
};
use crate::p2_defs::{Choice, OnSilence, P2Template, Undo};
use crate::quote::{quote, QuoteHold, QuoteLine, QuoteResult};
use crate::quote_followup::quote_closed;
use crate::role::Role;
use crate::send_record::{send_trail, SendState};
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{
    append_checked, canonical_json, sha256_hex, Body, DecisionBody, Ledger, LifecycleBody,
    LifecycleEvent, PiiScanner, Store,
};
use reeve_verify::validator::{Facts, AI_LABEL, AI_LABEL_EN};
use reeve_verify::{Gate, Lang};
use serde_json::json;
use std::collections::BTreeMap;

/// The workflow id of a quote. One approved scope for it.
pub const WORKFLOW: &str = "quote-send";
const AGENT: &str = "quote_send";
const VERSION_MARK: &str = "quote_version";
const DISCOUNT_MARK: &str = "quote_discount_approved";
/// A version that was stopped just before it left. The same wording needs a new yes.
const NOT_SENT_MARK: &str = "quote_not_sent";
const MAX_TEXT: usize = 1_000;

/// The quote as the owner has it now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    /// Stays the same while the quote is edited. Letters, numbers, `-` and `_`.
    pub quote_id: String,
    /// The customer's pseudonym.
    pub alias: String,
    pub lines: Vec<QuoteLine>,
    pub discount: u64,
    pub valid_until: u64,
    pub lang: Lang,
}

/// The owner's price list and discount limit, as they are now.
#[derive(Debug, Clone, Copy)]
pub struct Rules<'a> {
    pub prices: &'a BTreeMap<String, u64>,
    /// Owner-set, with no built-in number `[AWAITING DATA: owner-set discount limit]`.
    pub discount_limit: Option<u64>,
}

/// The run that sends the quote.
#[derive(Debug, Clone, Copy)]
pub struct Run<'a> {
    pub run_id: &'a str,
    /// The approved version of the quote workflow (64 hex).
    pub version_hash: &'a str,
}

/// What a quote touches.
pub struct Desks<'a, S: Store> {
    pub outbox: &'a mut Outbox,
    pub ledger: &'a mut Ledger<S>,
    pub scanner: &'a PiiScanner,
    pub now: Option<u64>,
}

/// "Approve this quote?"
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuoteCard {
    /// Which version the owner is looking at. The answer names it.
    pub version: String,
    /// The exact message.
    pub text: String,
    pub total_rupiah: u64,
    /// An earlier version of this quote left, or may have.
    pub earlier_may_be_out: bool,
    pub template: P2Template,
}

/// What was done before with exactly this version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handled {
    /// Queued, sent or undone. Nothing is added.
    Already,
    Declined,
    /// Queued before a restart, and the ledger cannot show that it left.
    MayNotHaveArrived,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Prepared {
    Ask(Box<QuoteCard>),
    Handled(Handled),
    /// Not offered to anyone. [`QuoteHold::choices`] gives the owner's options, if any.
    Held(QuoteHold),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Approved {
    /// It goes out after the undo window.
    Queued(IdempotencyKey),
    /// This version was already queued. Nothing was added.
    Already,
}

#[derive(Debug)]
pub enum QuoteSendError {
    NotAllowed,
    /// The card is gone: the quote changed, it was declined, or Reeve restarted.
    NotWaiting,
    /// The quote cannot be offered now.
    Held(QuoteHold),
    /// A price changed since the card was shown.
    PriceChanged,
    Message(OutboxError),
    Record,
}

impl QuoteSendError {
    pub fn owner_message(&self, lang: Lang) -> &'static str {
        let (en, id) = match self {
            QuoteSendError::Held(hold) => return hold.owner_message(lang),
            QuoteSendError::NotAllowed => (
                "Only the owner or a manager can do that.",
                "Hanya pemilik atau manajer yang bisa melakukannya.",
            ),
            QuoteSendError::NotWaiting => (
                "That question is no longer open. Nothing was sent.",
                "Pertanyaan itu sudah ditutup. Tidak ada yang dikirim.",
            ),
            QuoteSendError::PriceChanged => (
                "A price changed. Please look at the quote again.",
                "Ada harga yang berubah. Mohon periksa lagi penawarannya.",
            ),
            QuoteSendError::Message(_) | QuoteSendError::Record => (
                "Reeve could not record this, so nothing was sent. Please try again.",
                "Reeve tidak bisa mencatatnya, jadi tidak ada yang dikirim. Silakan coba lagi.",
            ),
        };
        match lang {
            Lang::English => en,
            Lang::Indonesian => id,
        }
    }
}

/// Why a queued quote did not go after all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotSent {
    /// Its last day is over.
    Expired,
    /// A price on the list is another one now, or the item is gone.
    PriceChanged,
    CustomerStopped,
    /// The owner marked it as won or lost.
    Closed,
    /// Reeve restarted, and no longer has what the quote was made from.
    CannotCheck,
}

impl NotSent {
    fn code(self) -> &'static str {
        match self {
            NotSent::Expired => "expired",
            NotSent::PriceChanged => "price_changed",
            NotSent::CustomerStopped => "customer_stopped",
            NotSent::Closed => "closed",
            NotSent::CannotCheck => "cannot_check",
        }
    }

    pub fn owner_message(self, lang: Lang) -> &'static str {
        let (en, id) = match self {
            NotSent::Expired => (
                "The quote was not sent: its last day is over.",
                "Penawaran tidak dikirim: masa berlakunya sudah lewat.",
            ),
            NotSent::PriceChanged => (
                "The quote was not sent: a price on your list is different now.",
                "Penawaran tidak dikirim: ada harga di daftar Anda yang sudah berubah.",
            ),
            NotSent::CustomerStopped => (
                "The quote was not sent: the customer asked for no more messages.",
                "Penawaran tidak dikirim: pelanggan meminta tidak dikirimi pesan lagi.",
            ),
            NotSent::Closed => (
                "The quote was not sent: you marked it as won or lost.",
                "Penawaran tidak dikirim: Anda sudah menandainya berhasil atau batal.",
            ),
            NotSent::CannotCheck => (
                "The quote was not sent: Reeve restarted and could not check it again.",
                "Penawaran tidak dikirim: Reeve sempat mati dan tidak bisa memeriksanya lagi.",
            ),
        };
        match lang {
            Lang::English => en,
            Lang::Indonesian => id,
        }
    }

    /// The question for the owner. A new draft is recommended, except where it could not be sent
    /// or is not wanted: after a STOP or a closed quote.
    pub fn card(self, lang: Lang, alias: &str) -> P2Template {
        let en = matches!(lang, Lang::English);
        let pick = |a: &str, b: &str| if en { a.to_string() } else { b.to_string() };
        let draft = pick("Make a new draft", "Buat draf baru");
        let leave = pick("Leave it unsent", "Biarkan tidak terkirim");
        let labels = match self {
            NotSent::CustomerStopped | NotSent::Closed => [leave, draft],
            _ => [draft, leave],
        };
        P2Template {
            name: "quote_not_sent".into(),
            question: pick(
                "Make a new draft of this quote?",
                "Buat draf baru untuk penawaran ini?",
            ),
            choices: labels
                .into_iter()
                .chain([pick("Explain first", "Jelaskan dulu")])
                .enumerate()
                .map(|(i, label)| Choice {
                    label,
                    recommended: i == 0,
                })
                .collect(),
            reason: self.owner_message(lang).into(),
            impact: if en {
                format!("{alias} has not received it.")
            } else {
                format!("{alias} belum menerimanya.")
            },
            risk: pick(
                "A new draft goes only after you say yes to it.",
                "Draf baru hanya dikirim setelah Anda setuju.",
            ),
            cost: pick("Rp0.", "Rp0."),
            explain_first: pick(
                "Just before a quote goes, Reeve checks its date, your price list, whether the customer asked you to stop and whether the quote is closed.",
                "Tepat sebelum penawaran dikirim, Reeve memeriksa tanggalnya, daftar harga Anda, apakah pelanggan minta berhenti, dan apakah penawarannya sudah ditutup.",
            ),
            on_silence: OnSilence::Wait,
            silence_after: pick("Nothing is sent", "Tidak ada yang terkirim"),
            undo: Undo::No,
        }
    }
}

/// One quote that was stopped, to show to the owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unsent {
    /// The version the owner had said yes to.
    pub version: String,
    pub alias: String,
    pub why: NotSent,
}

#[derive(Debug, Clone)]
struct Pending {
    draft: Draft,
    content: String,
    parts: KeyParts,
    run_id: String,
    card: QuoteCard,
    queued: bool,
}

/// Quote cards waiting for the owner, one per quote.
#[derive(Debug, Default)]
pub struct QuoteDesk {
    pending: BTreeMap<String, Pending>,
}

fn digest(value: &serde_json::Value) -> Result<String, QuoteSendError> {
    canonical_json(value)
        .map(|text| sha256_hex(text.as_bytes()))
        .map_err(|_| QuoteSendError::Record)
}

fn quote_ref(quote_id: &str) -> String {
    format!("qt-{}", &sha256_hex(quote_id.as_bytes())[..24])
}

/// Everything the customer would be told, with the price of each line as it is now.
fn content(draft: &Draft, rules: &Rules<'_>) -> Result<String, QuoteSendError> {
    let lines: Vec<_> = draft
        .lines
        .iter()
        .map(|l| {
            let price = rules.prices.get(&l.item).map(u64::to_string);
            json!([l.item, l.quantity.to_string(), price])
        })
        .collect();
    digest(&json!([
        draft.quote_id,
        draft.alias,
        lines,
        draft.discount.to_string(),
        draft.valid_until.to_string(),
        matches!(draft.lang, Lang::English),
    ]))
}

fn key_parts(alias: &str, version_hash: &str, now: u64) -> KeyParts {
    KeyParts {
        workflow_id: WORKFLOW.to_string(),
        version_hash: version_hash.to_string(),
        tenant_alias: alias.to_string(),
        action_class: ActionClass::OutboundMessage,
        due_slot: wib_timestamp(now as i64).chars().take(10).collect(),
    }
}

/// One receipt about one quote: `(run_id, trace_hash)` of every `action` so far, oldest first.
fn marks<S: Store>(
    ledger: &Ledger<S>,
    quote: &str,
    action: &str,
) -> Result<Vec<(String, String)>, QuoteSendError> {
    let entries = ledger
        .store()
        .entries()
        .map_err(|_| QuoteSendError::Record)?;
    Ok(entries
        .iter()
        .filter_map(|e| {
            let f = e.fields();
            let text = |k: &str| f.get(k).and_then(|v| v.as_str());
            (text("agent") == Some(AGENT)
                && text("action") == Some(action)
                && text("conversation_id") == Some(quote))
            .then(|| {
                (
                    text("run_id").unwrap_or_default().to_string(),
                    text("trace_hash").unwrap_or_default().to_string(),
                )
            })
        })
        .collect())
}

fn mark<S: Store>(
    desks: &mut Desks<'_, S>,
    now: u64,
    quote: &str,
    action: &str,
    run_id: &str,
    content: &str,
) -> Result<(), QuoteSendError> {
    let body = Body::Decision(DecisionBody {
        at: wib_timestamp(now as i64),
        workspace: "quotes".into(),
        run_id: run_id.into(),
        agent: AGENT.into(),
        conversation_id: quote.into(),
        trace_hash: content.into(),
        action: Some(action.into()),
        action_class: None,
        subject: None,
    });
    append_checked(desks.ledger, desks.scanner, &body)
        .map(|_| ())
        .map_err(|_| QuoteSendError::Record)
}

/// Price, discount and date as [`quote`] sees them, with its receipt.
fn price<S: Store>(
    desks: &mut Desks<'_, S>,
    draft: &Draft,
    rules: &Rules<'_>,
    content: &str,
) -> Result<QuoteResult, QuoteSendError> {
    // The message waits out the undo window first, so the quote must still be good after that.
    if desks
        .now
        .is_some_and(|now| now.saturating_add(UNDO_WINDOW_SECS) >= draft.valid_until)
    {
        return Ok(QuoteResult::Held(QuoteHold::Expired));
    }
    let allowed = marks(desks.ledger, &quote_ref(&draft.quote_id), DISCOUNT_MARK)?
        .iter()
        .any(|(_, approved)| approved == content);
    let limit = if allowed {
        Some(draft.discount)
    } else {
        rules.discount_limit
    };
    Ok(quote(
        &draft.lines,
        rules.prices,
        draft.discount,
        limit,
        desks.now,
        draft.valid_until,
        desks.ledger,
        desks.scanner,
    ))
}

/// The message and every amount in it, so the Validator can hold any other figure.
fn message(draft: &Draft, rules: &Rules<'_>, total: u64) -> Option<(String, Facts)> {
    let lang = draft.lang;
    let en = matches!(lang, Lang::English);
    let mut amounts = vec![total];
    let mut lines = Vec::new();
    for line in &draft.lines {
        let price = *rules.prices.get(&line.item)?;
        amounts.push(price);
        lines.push(format!(
            "{} x {} @ {}",
            line.quantity,
            line.item,
            rupiah(price, lang)
        ));
    }
    let gross = total.checked_add(draft.discount)?;
    let discount = if draft.discount == 0 {
        String::new()
    } else {
        amounts.extend([draft.discount, gross]);
        let amount = rupiah(draft.discount, lang);
        let before = rupiah(gross, lang);
        if en {
            format!(" Price before discount {before}, discount {amount}.")
        } else {
            format!(" Harga sebelum diskon {before}, diskon {amount}.")
        }
    };
    let until: String = wib_timestamp(i64::try_from(draft.valid_until).ok()?)
        .chars()
        .take(10)
        .collect();
    let (id, list, sum) = (&draft.quote_id, lines.join("; "), rupiah(total, lang));
    let text = if en {
        format!("Quote {id}: {list}.{discount} Total {sum}. Valid until {until}. {AI_LABEL_EN}")
    } else {
        format!("Penawaran {id}: {list}.{discount} Total {sum}. Berlaku sampai {until}. {AI_LABEL}")
    };
    let figures = |values: &[u64]| {
        values
            .iter()
            .map(|v| i64::try_from(*v).ok())
            .collect::<Option<Vec<_>>>()
    };
    let facts = Facts {
        prices: figures(&amounts)?,
        original_prices: if draft.discount == 0 {
            Vec::new()
        } else {
            figures(&[gross])?
        },
        max_length: MAX_TEXT,
        ..Facts::default()
    };
    Some((text, facts))
}

fn card(lang: Lang, alias: &str, total: u64, earlier: bool) -> P2Template {
    let en = matches!(lang, Lang::English);
    let pick = |a: String, b: String| if en { a } else { b };
    let sum = rupiah(total, lang);
    let minutes = UNDO_WINDOW_SECS / 60;
    let labels = if en {
        ["Send it", "Don't send", "Explain first"]
    } else {
        ["Kirim", "Jangan kirim", "Jelaskan dulu"]
    };
    let mut risk = pick(
        "A wrong item or price would reach the customer. If you do not answer, nothing is sent."
            .into(),
        "Barang atau harga yang salah akan sampai ke pelanggan. Jika Anda tidak menjawab, tidak ada yang terkirim."
            .into(),
    );
    if earlier {
        risk = pick(
            format!("They may already have an earlier version of this quote. {risk}"),
            format!("Pelanggan mungkin sudah menerima versi sebelumnya. {risk}"),
        );
    }
    P2Template {
        name: "approve_quote".into(),
        question: pick("Approve this quote?".into(), "Setujui penawaran ini?".into()),
        choices: labels
            .iter()
            .enumerate()
            .map(|(i, label)| Choice {
                label: (*label).into(),
                recommended: i == 0,
            })
            .collect(),
        reason: pick(
            "The prices match your price list, and nothing goes out before you say yes.".into(),
            "Harganya sesuai daftar harga Anda, dan tidak ada yang terkirim sebelum Anda setuju."
                .into(),
        ),
        impact: pick(
            format!("{alias} gets the quote for {sum} after a {minutes} minute pause in which you can still undo it."),
            format!("{alias} menerima penawaran senilai {sum} setelah jeda {minutes} menit, dan Anda masih bisa membatalkannya."),
        ),
        risk,
        cost: pick(
            "Rp0. This is practice mode, nothing really goes out.".into(),
            "Rp0. Ini mode latihan, tidak ada yang benar-benar terkirim.".into(),
        ),
        explain_first: pick(
            "Reeve worked out the total from your price list. It sends the quote only after your yes.".into(),
            "Reeve menghitung total dari daftar harga Anda. Penawaran hanya dikirim setelah Anda setuju.".into(),
        ),
        on_silence: OnSilence::Wait,
        silence_after: pick("Nothing is sent".into(), "Tidak ada yang terkirim".into()),
        undo: Undo::Minutes(minutes as u32),
    }
}

/// Ends a queued quote unsent, with the reason in the ledger.
fn end<S: Store>(
    desks: &mut Desks<'_, S>,
    now: u64,
    item: &OutboxItem,
    why: NotSent,
) -> Result<(), QuoteSendError> {
    if why == NotSent::CustomerStopped {
        // The same words as for any message a STOP ends.
        return end_message(desks.ledger, desks.scanner, now, item)
            .map_err(|_| QuoteSendError::Record);
    }
    let body = Body::Lifecycle(LifecycleBody {
        at: wib_timestamp(now as i64),
        run_id: undo_run_id(desks.ledger, &item.key).ok_or(QuoteSendError::Record)?,
        event: LifecycleEvent::OutboxUndone,
        operation_id: Some(item.key.as_str().to_string()),
        reason: Some(format!("quote_held:{}", why.code())),
        receipt_hash: Some(item.text_hash.clone()),
    });
    append_checked(desks.ledger, desks.scanner, &body)
        .map(|_| ())
        .map_err(|_| QuoteSendError::Record)
}

impl QuoteDesk {
    pub fn new() -> Self {
        Self::default()
    }

    /// Checks the quote and opens its card. Safe to call again: the same version gives the same
    /// answer, and a changed one first takes back the earlier versions.
    pub fn prepare<S: Store>(
        &mut self,
        desks: &mut Desks<'_, S>,
        draft: &Draft,
        rules: &Rules<'_>,
        run: &Run<'_>,
    ) -> Result<Prepared, QuoteSendError> {
        let now = desks.now.ok_or(QuoteSendError::Held(QuoteHold::Clock))?;
        let quote_name = quote_ref(&draft.quote_id);
        let parts = key_parts(&draft.alias, run.version_hash, now);
        // A customer name or version that could never be queued is refused first.
        IdempotencyKey::derive_for_order(&parts, &quote_name).map_err(QuoteSendError::Message)?;
        let content = content(draft, rules)?;

        let mut versions = marks(desks.ledger, &quote_name, VERSION_MARK)?;
        let stopped = marks(desks.ledger, &quote_name, NOT_SENT_MARK)?;
        if versions.last().is_none_or(|(version, last)| {
            *last != content || stopped.iter().any(|(v, _)| v == version)
        }) {
            // Counted, so a quote changed back to an old wording still needs a new yes.
            let version = format!("{quote_name}-{}", versions.len() + 1);
            mark(desks, now, &quote_name, VERSION_MARK, &version, &content)?;
            versions.push((version, content.clone()));
        }
        let (version, earlier) = versions.split_last().ok_or(QuoteSendError::Record)?;
        let version = version.0.clone();
        self.pending
            .retain(|id, p| *id != draft.quote_id || p.card.version == version);
        let mut earlier_may_be_out = false;
        for (old, _) in earlier {
            // An order key ignores the customer's day and version, but not the customer.
            for alias in self.aliases(desks, &draft.quote_id, &draft.alias)? {
                let parts = key_parts(&alias, run.version_hash, now);
                let key = IdempotencyKey::derive_for_order(&parts, old)
                    .map_err(QuoteSendError::Message)?;
                let fate = stop_queued(desks.outbox, desks.ledger, desks.scanner, desks.now, &key);
                earlier_may_be_out |= fate == MessageFate::MayBeOut;
            }
        }

        let key =
            IdempotencyKey::derive_for_order(&parts, &version).map_err(QuoteSendError::Message)?;
        if declined_in_ledger(desks.ledger, &key).map_err(QuoteSendError::Message)? {
            return Ok(Prepared::Handled(Handled::Declined));
        }
        if staged_in_ledger(desks.ledger, &key).map_err(QuoteSendError::Message)? {
            let left = send_trail(desks.ledger, &key)
                .is_some_and(|t| matches!(t.state, SendState::Sent | SendState::Undone));
            return Ok(Prepared::Handled(
                if left || desks.outbox.get(&key).is_some() {
                    Handled::Already
                } else {
                    Handled::MayNotHaveArrived
                },
            ));
        }
        let total = match price(desks, draft, rules, &content)? {
            QuoteResult::Ready { total_rupiah } => total_rupiah,
            QuoteResult::Held(hold) => {
                self.pending.remove(&draft.quote_id);
                return Ok(Prepared::Held(hold));
            }
        };
        let (text, facts) =
            message(draft, rules, total).ok_or(QuoteSendError::Held(QuoteHold::Overflow))?;
        Gate::new(&facts)
            .check(
                desks.ledger,
                desks.scanner,
                &wib_timestamp(now as i64),
                run.run_id,
                &text,
            )
            .map_err(|_| QuoteSendError::Message(OutboxError::NotValidated))?;
        let card = QuoteCard {
            version,
            text,
            total_rupiah: total,
            earlier_may_be_out,
            template: card(draft.lang, &draft.alias, total, earlier_may_be_out),
        };
        self.pending.insert(
            draft.quote_id.clone(),
            Pending {
                draft: draft.clone(),
                content,
                parts,
                run_id: run.run_id.to_string(),
                card: card.clone(),
                queued: false,
            },
        );
        Ok(Prepared::Ask(Box::new(card)))
    }

    /// Looks at every queued quote that is due, just before the sweep. One that is still right
    /// may leave in the sweep made at the same `now`. One that is not is ended and reported, so
    /// the owner can be asked about it with [`NotSent::card`].
    pub fn check_due<S: Store>(
        &mut self,
        desks: &mut Desks<'_, S>,
        rules: &Rules<'_>,
    ) -> Result<Vec<Unsent>, QuoteSendError> {
        let now = desks.now.ok_or(QuoteSendError::Held(QuoteHold::Clock))?;
        let due: Vec<OutboxItem> = desks
            .outbox
            .due(now)
            .into_iter()
            .chain(desks.outbox.failed())
            .filter(|i| i.parts.workflow_id == WORKFLOW)
            .cloned()
            .collect();
        let mut unsent = Vec::new();
        for item in due {
            let version = item.order_ref.clone().unwrap_or_default();
            let Some(why) = self.why_not(desks, rules, &item, &version, now)? else {
                desks.outbox.mark_checked(&item.key, now);
                continue;
            };
            // Written down first. When that fails the quote stays held, and the next look tries
            // again.
            let (quote_name, _) = version.rsplit_once('-').unwrap_or((&version, ""));
            mark(
                desks,
                now,
                quote_name,
                NOT_SENT_MARK,
                &version,
                &item.text_hash,
            )?;
            end(desks, now, &item, why)?;
            desks.outbox.mark(&item.key, ItemStatus::Undone);
            unsent.push(Unsent {
                version,
                alias: item.parts.tenant_alias.clone(),
                why,
            });
        }
        Ok(unsent)
    }

    fn why_not<S: Store>(
        &self,
        desks: &Desks<'_, S>,
        rules: &Rules<'_>,
        item: &OutboxItem,
        version: &str,
        now: u64,
    ) -> Result<Option<NotSent>, QuoteSendError> {
        let alias = &item.parts.tenant_alias;
        let unreadable = |_| QuoteSendError::Record;
        let open = may_contact(desks.ledger, alias, item.staged_at).map_err(unreadable)?;
        // Words that may mean stop are the owner's to judge: the sweep holds those.
        if !open
            && unsure_since(desks.ledger, alias)
                .map_err(unreadable)?
                .is_none()
        {
            return Ok(Some(NotSent::CustomerStopped));
        }
        let Ok(pending) = self.open(version) else {
            return Ok(Some(NotSent::CannotCheck));
        };
        let draft = &pending.draft;
        if quote_closed(desks.ledger, &draft.quote_id).map_err(|_| QuoteSendError::Record)? {
            return Ok(Some(NotSent::Closed));
        }
        if now >= draft.valid_until {
            return Ok(Some(NotSent::Expired));
        }
        if content(draft, rules)? != pending.content {
            return Ok(Some(NotSent::PriceChanged));
        }
        Ok(None)
    }

    /// Customers this quote was made out to: an earlier version may name another one.
    fn aliases<S: Store>(
        &self,
        desks: &Desks<'_, S>,
        quote_id: &str,
        current: &str,
    ) -> Result<Vec<String>, QuoteSendError> {
        let mut aliases = vec![current.to_string()];
        let quote = quote_ref(quote_id);
        let queued = desks.outbox.items().iter().filter(|i| {
            i.parts.workflow_id == WORKFLOW
                && i.order_ref.as_ref().is_some_and(|r| r.starts_with(&quote))
        });
        for item in queued {
            if !aliases.contains(&item.parts.tenant_alias) {
                aliases.push(item.parts.tenant_alias.clone());
            }
        }
        Ok(aliases)
    }

    fn open(&self, version: &str) -> Result<&Pending, QuoteSendError> {
        self.pending
            .values()
            .find(|p| p.card.version == version)
            .ok_or(QuoteSendError::NotWaiting)
    }

    /// The owner's yes to the version on the card. A second yes adds nothing.
    pub fn approve<S: Store>(
        &mut self,
        desks: &mut Desks<'_, S>,
        version: &str,
        rules: &Rules<'_>,
        role: Role,
    ) -> Result<Approved, QuoteSendError> {
        if !role.may_decide() {
            return Err(QuoteSendError::NotAllowed);
        }
        let pending = self.open(version)?.clone();
        if pending.queued {
            return Ok(Approved::Already);
        }
        if content(&pending.draft, rules)? != pending.content {
            return Err(QuoteSendError::PriceChanged);
        }
        // The date and the discount limit are checked again at the moment of the yes.
        match price(desks, &pending.draft, rules, &pending.content)? {
            QuoteResult::Ready { total_rupiah } if total_rupiah == pending.card.total_rupiah => {}
            QuoteResult::Ready { .. } => return Err(QuoteSendError::PriceChanged),
            QuoteResult::Held(hold) => return Err(QuoteSendError::Held(hold)),
        }
        let stage = StageRequest {
            run_id: &pending.run_id,
            parts: pending.parts.clone(),
            text: &pending.card.text,
            supplied_key: None,
            origin: Origin::OwnerApproved(Approval::new()),
        };
        let queued = desks
            .outbox
            .stage_keyed(
                desks.ledger,
                desks.scanner,
                desks.now,
                &stage,
                Some(version),
            )
            .map_err(QuoteSendError::Message)?;
        if let Some(p) = self.pending.get_mut(&pending.draft.quote_id) {
            p.queued = true;
        }
        Ok(match queued {
            Queued::New(key) => Approved::Queued(key),
            Queued::Duplicate(_) => Approved::Already,
        })
    }

    /// "Don't send": this version is never sent, also after a restart.
    pub fn decline<S: Store>(
        &mut self,
        desks: &mut Desks<'_, S>,
        version: &str,
        role: Role,
    ) -> Result<(), QuoteSendError> {
        if !role.may_decide() {
            return Err(QuoteSendError::NotAllowed);
        }
        let pending = self.open(version)?.clone();
        if pending.queued {
            return Err(QuoteSendError::NotWaiting);
        }
        let key = IdempotencyKey::derive_for_order(&pending.parts, version)
            .map_err(QuoteSendError::Message)?;
        record_decline(desks.ledger, desks.scanner, desks.now, &key)
            .map_err(QuoteSendError::Message)?;
        self.pending.remove(&pending.draft.quote_id);
        Ok(())
    }

    /// The owner's "Approve this discount" for one exact version of a quote above the limit.
    /// [`QuoteDesk::prepare`] then shows the card.
    pub fn approve_discount<S: Store>(
        &mut self,
        desks: &mut Desks<'_, S>,
        draft: &Draft,
        rules: &Rules<'_>,
        role: Role,
    ) -> Result<(), QuoteSendError> {
        if !role.may_decide() {
            return Err(QuoteSendError::NotAllowed);
        }
        let now = desks.now.ok_or(QuoteSendError::Held(QuoteHold::Clock))?;
        let quote_name = quote_ref(&draft.quote_id);
        let content = content(draft, rules)?;
        mark(
            desks,
            now,
            &quote_name,
            DISCOUNT_MARK,
            &quote_name,
            &content,
        )
    }
}
