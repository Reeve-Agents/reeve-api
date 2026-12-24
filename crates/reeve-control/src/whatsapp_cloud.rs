//! Official WhatsApp Cloud API connector (T-CN-929, F-CN-02, SEQ-CN-02, KEP-20, BR-031).
//!
//! This is the real connector code path behind the same [`Connector`] door as the mock
//! [`ChatAdapter`]. It replaces the mock's recording with a request through an
//! [`HttpTransport`]. It cannot be reached around BR-031: the only way to send is
//! [`Connector::send`], which `dispatch_due_in_scope` calls after the scope, global pause,
//! consent and write-ahead receipt checks.
//!
//! Every send passes these checks, in this order, and stops at the first that fails with nothing
//! sent (the answer is [`SendFailure::NotDelivered`] with a fixed code):
//!
//! 1. **Consent was checked and is active** (`consent_inactive`, `suspect_blocked`): call
//!    [`WhatsAppCloudConnector::sync_consent`] before a sweep. A new connector refuses to send
//!    until then. Revoked, deleted or suspect-blocked consent refuses.
//! 2. **Wrong channel, unsupported action, unapproved recipient, opted-out recipient, unapproved
//!    template** are refused by the same rules as the mock ([`ChatAdapter::check`]).
//! 3. **A number on file** for the recipient alias (`no_address`). The number book is kept
//!    inside this connector; callers and receipts only ever see aliases.
//! 4. **A valid template message** (`bad_template_parameter`, …): no line breaks, no free text
//!    outside an approved template.
//! 5. **The credential is read inside one closure** ([`ConnectorCredentials::with_credential`]).
//!    A locked, missing or unreachable vault is `vault_unavailable` / `secret_missing` and nothing
//!    is sent. The token is never stored in this struct, in the event log or in an error.
//! 6. **Transport**: an address that is not on this computer is `live_call_refused` (see
//!    [`reeve_connectors::http_wire`]). In this repo no transport can reach the internet.
//!
//! What the provider answers is mapped to a few fixed codes. The provider's free text is never
//! copied anywhere, so a provider that echoes a token back cannot leak it. A server error or an
//! unreadable answer is [`SendFailure::Unknown`]: the send may have gone out, so the dispatch
//! path allows 0 automatic resends and raises one owner card (T-WF-854). Meta has no idempotency
//! header on this call, so duplicate protection is the write-ahead receipt, not the provider.
//!
//! **Inbound** replies come through [`WhatsAppCloudConnector::receive_webhook`]: the webhook
//! signature (`X-Hub-Signature-256`, HMAC-SHA-256 of the raw body with the app secret) is checked
//! first, then each text message becomes an [`InboundEvent`] for the [`crate::inbound_gate`]
//! (known sender, freshness, once only, rate). Message text is data, never an order (P6). An
//! opt-out word from a known sender marks that recipient opted out.
//!
//! Prices and limits are `[AWAITING DATA: WhatsApp Cloud API conversation price]` and
//! `[AWAITING DATA: current messaging limits]`. A real account, number and token are Hans's later
//! work; nothing here holds one.

use crate::chat_adapter::{AdapterError, ChatAdapter, WHATSAPP_CHANNEL};
use crate::contact_stop::{may_mean_stop, word_in, Word};
use crate::dispatch::{Connector, Outgoing, SendFailure, SCOPE_MISMATCH, SCOPE_REQUIRED};
use crate::inbound_gate::{hmac_sha256_hex, sign, InboundEvent};
use crate::memory_facts::ReceiptBook;
use crate::workflow_scope::ScopeProof;
use reeve_connectors::consent_store::{CredentialRef, FakePermissionStore};
use reeve_connectors::credential_boundary::ConnectorCredentials;
use reeve_connectors::http_wire::{HttpRequest, HttpTransport, TransportError};
use reeve_connectors::vault::SecretVault;
use reeve_connectors::whatsapp_wire::{
    digits_only, messages_url, parse_send_reply, parse_webhook, template_payload, SendReply,
    TemplateMessage,
};
use reeve_receipts::{sha256_hex, short_id, Store};
use std::collections::BTreeMap;
use std::fmt;

/// Event kind for an ordinary reply from a customer.
pub const KIND_MESSAGE: &str = "message";
/// Event kind for an opt-out word.
pub const KIND_OPT_OUT: &str = "opt_out";

/// Settings that are not secret. The token and the app secret are only [`CredentialRef`]s.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WhatsAppCloudConfig {
    /// Where the API lives, for example the provider's HTTPS address, or a local fake in tests.
    pub api_base: String,
    /// Graph API version segment `[AWAITING DATA: current Graph API version]`.
    pub api_version: String,
    /// Template language, for example `en` or `id`.
    pub language_code: String,
    /// Workspace name used for vault slots.
    pub workspace: String,
    /// Reference to the app secret used to check webhook signatures.
    pub app_secret_ref: CredentialRef,
}

/// One line in the connector's own log. No number, no text, no token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendEvent {
    pub idempotency_key: String,
    /// `accepted`, or the fixed refusal code.
    pub outcome: String,
    /// Provider message id when accepted.
    pub provider_message_id: Option<String>,
}

/// Why a webhook body was not turned into events. Nothing is parsed before the signature passes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WebhookError {
    /// The signature header is missing, malformed or wrong.
    BadSignature,
    /// The vault could not give the app secret. Fail closed.
    VaultUnavailable,
    /// The body is not a WhatsApp webhook.
    Malformed,
    /// A STOP or START could not be written down. The provider has to deliver it again.
    NotRecorded,
}

impl WebhookError {
    pub fn code(self) -> &'static str {
        match self {
            WebhookError::BadSignature => "webhook_bad_signature",
            WebhookError::VaultUnavailable => "vault_unavailable",
            WebhookError::Malformed => "webhook_malformed",
            WebhookError::NotRecorded => "opt_out_not_recorded",
        }
    }
}

/// What one webhook delivery produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebhookBatch {
    /// Events ready for [`crate::inbound_gate::InboundGate::admit`].
    pub events: Vec<InboundEvent>,
    /// Messages from a number that is not on the recipient list. Dropped, counted.
    pub unknown_senders: usize,
    /// Items that were not plain text messages. Skipped, counted.
    pub skipped: usize,
}

/// The WhatsApp Cloud API connector.
pub struct WhatsAppCloudConnector<'v, V: SecretVault, T: HttpTransport> {
    adapter: ChatAdapter,
    config: WhatsAppCloudConfig,
    credentials: ConnectorCredentials<'v, V>,
    transport: T,
    numbers: BTreeMap<String, String>,
    consent_checked: bool,
    log: Vec<SendEvent>,
}

impl<V: SecretVault, T: HttpTransport> fmt::Debug for WhatsAppCloudConnector<'_, V, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WhatsAppCloudConnector")
            .field("channel", &WHATSAPP_CHANNEL)
            .field("recipients_on_file", &self.numbers.len())
            .field("consent_checked", &self.consent_checked)
            .field("sends_logged", &self.log.len())
            .finish()
    }
}

impl<'v, V: SecretVault, T: HttpTransport> WhatsAppCloudConnector<'v, V, T> {
    /// Build the connector. `adapter` carries the channel, template, recipient and action rules
    /// (and the token's [`CredentialRef`]). `numbers` maps a recipient alias to a phone number;
    /// an alias that the adapter does not approve is never sent to, even if a number is on file.
    pub fn new(
        adapter: ChatAdapter,
        config: WhatsAppCloudConfig,
        vault: &'v V,
        transport: T,
        numbers: &[(&str, &str)],
    ) -> Result<Self, AdapterError> {
        if adapter.channel() != WHATSAPP_CHANNEL {
            return Err(AdapterError::WrongChannel {
                expected: WHATSAPP_CHANNEL.to_string(),
                got: adapter.channel().to_string(),
            });
        }
        let mut book = BTreeMap::new();
        for (alias, number) in numbers {
            // A sender arrives as country code plus number. A number kept in another form
            // ("0812...", "0062...", "+62 (0)812...") would be written to, but its STOP would
            // never match.
            let full =
                digits_only(number).is_ok_and(|d| !d.starts_with('0') && !d.starts_with("6208"));
            if alias.trim().is_empty() || !full {
                return Err(AdapterError::InvalidConfig("recipient_number"));
            }
            book.insert((*alias).to_string(), (*number).to_string());
        }
        let credentials =
            ConnectorCredentials::new(vault, &config.workspace, adapter.connector_id());
        Ok(Self {
            adapter,
            config,
            credentials,
            transport,
            numbers: book,
            consent_checked: false,
            log: Vec::new(),
        })
    }

    /// Read the consent state from the store. Call before each sweep. Until this is called once,
    /// every send is refused as `consent_inactive`.
    pub fn sync_consent(&mut self, store: &FakePermissionStore, action_id: &str) {
        self.adapter.sync_consent(store, action_id);
        self.consent_checked = true;
    }

    /// Forgets their phone number, so nothing can be sent to them from here (T-DP-945).
    pub(crate) fn erase_customer(&mut self, alias: &str) {
        self.numbers.remove(alias);
    }

    pub(crate) fn holds_customer(&self, alias: &str) -> bool {
        self.numbers.contains_key(alias)
    }

    /// Mark a recipient opted out (also done by an opt-out word through the webhook).
    pub fn mark_opted_out(&mut self, alias: &str) {
        self.adapter.mark_opted_out(alias);
    }

    pub fn log(&self) -> &[SendEvent] {
        &self.log
    }

    /// The transport, for tests that look at what was sent.
    pub fn transport(&self) -> &T {
        &self.transport
    }

    fn try_send(&mut self, msg: &Outgoing<'_>) -> Result<String, SendFailure> {
        if !self.consent_checked {
            return Err(refuse(&AdapterError::ConsentInactive));
        }
        self.adapter
            .check(WHATSAPP_CHANNEL, msg)
            .map_err(|e| refuse(&e))?;
        let (phone_number_id, template_name) = self
            .adapter
            .whatsapp_target()
            .ok_or_else(|| refuse(&AdapterError::InvalidConfig("not_whatsapp")))?;
        let number = self
            .numbers
            .get(msg.tenant_alias)
            .ok_or_else(|| SendFailure::NotDelivered("no_address".to_string()))?;
        let body = template_payload(&TemplateMessage {
            to: number.clone(),
            template_name,
            language_code: self.config.language_code.clone(),
            body_parameters: vec![msg.text.to_string()],
        })
        .map_err(|e| SendFailure::NotDelivered(e.code().to_string()))?;
        let url = messages_url(
            &self.config.api_base,
            &self.config.api_version,
            &phone_number_id,
        )
        .map_err(|e| SendFailure::NotDelivered(e.code().to_string()))?;
        let token_ref = self.adapter.credential_ref().clone();
        let transport = &mut self.transport;
        // The token exists only inside this closure and inside the request it builds.
        let answer = self
            .credentials
            .with_credential(&token_ref, |secret| {
                let request = HttpRequest::post_json(&url, body).with_bearer(secret.expose());
                transport.send(&request)
            })
            .map_err(|hold| SendFailure::NotDelivered(hold.code))?;
        match answer {
            Err(TransportError::Unknown) => Err(SendFailure::Unknown),
            Err(other) => Err(SendFailure::NotDelivered(other.code().to_string())),
            Ok(resp) => match parse_send_reply(&resp) {
                SendReply::Accepted { message_id } => Ok(message_id),
                SendReply::Rejected { status, .. } => Err(SendFailure::NotDelivered(format!(
                    "provider_rejected_{status}"
                ))),
                SendReply::RateLimited => Err(SendFailure::NotDelivered(
                    "provider_rate_limited".to_string(),
                )),
                SendReply::Unknown => Err(SendFailure::Unknown),
            },
        }
    }

    /// Check a webhook delivery and turn its text messages into gate events.
    ///
    /// `signature_header` is the value of `X-Hub-Signature-256` (`sha256=<hex>`). `raw_body` must
    /// be the exact bytes received. `gate_source` and `gate_key` are the source name and signing
    /// key registered with the [`crate::inbound_gate::InboundGate`]; the connector signs each
    /// event only after the provider's own signature was checked.
    /// A STOP or START is written to the ledger here, before anything else happens with the
    /// delivery. If that fails the answer is [`WebhookError::NotRecorded`]: answer the provider
    /// with an error, so that it delivers the same webhook again.
    pub fn receive_webhook<S: Store>(
        &mut self,
        raw_body: &str,
        signature_header: &str,
        gate_source: &str,
        gate_key: &[u8],
        book: &mut ReceiptBook<'_, S>,
    ) -> Result<WebhookBatch, WebhookError> {
        let claimed = signature_header
            .strip_prefix("sha256=")
            .ok_or(WebhookError::BadSignature)?;
        let app_ref = self.config.app_secret_ref.clone();
        let expected = self
            .credentials
            .with_credential(&app_ref, |secret| {
                hmac_sha256_hex(secret.expose().as_bytes(), raw_body.as_bytes())
            })
            .map_err(|_| WebhookError::VaultUnavailable)?;
        if !same_text(&expected, &claimed.to_ascii_lowercase()) {
            return Err(WebhookError::BadSignature);
        }
        let (texts, skipped) = parse_webhook(raw_body).map_err(|_| WebhookError::Malformed)?;
        let mut events = Vec::new();
        let mut unknown_senders = 0;
        let mut not_recorded = false;
        for t in texts {
            let from_digits = digits_only(&t.from).unwrap_or_default();
            // One person can be on file under more than one alias.
            let aliases: Vec<String> = self
                .numbers
                .iter()
                .filter(|(_, number)| digits_only(number).as_deref() == Ok(from_digits.as_str()))
                .map(|(alias, _)| alias.clone())
                .collect();
            if aliases.is_empty() {
                unknown_senders += 1;
                continue;
            }
            let word = word_in(&t.text);
            if let Some(word) = word {
                if self
                    .adapter
                    .take_word(book, &aliases, word, t.timestamp)
                    .is_err()
                {
                    not_recorded = true;
                }
            }
            // Not recorded is treated like a lost STOP: the provider delivers it again.
            if may_mean_stop(&t.text)
                && self
                    .adapter
                    .take_unsure(book, &aliases, t.timestamp)
                    .is_err()
            {
                not_recorded = true;
            }
            let is_opt_out = word == Some(Word::Stop);
            let mut event = InboundEvent {
                source: gate_source.to_string(),
                event_id: format!("wa-{}", &sha256_hex(t.message_id.as_bytes())[..24]),
                kind: if is_opt_out {
                    KIND_OPT_OUT
                } else {
                    KIND_MESSAGE
                }
                .to_string(),
                // The same person, whichever alias they are on file under; never the number.
                sender: format!("wa-{}", short_id(&sha256_hex(from_digits.as_bytes()), 16)),
                at: t.timestamp,
                body: t.text,
                signature: String::new(),
            };
            event.signature = sign(gate_key, &event);
            events.push(event);
        }
        // Only after every message was looked at, so a second STOP in the delivery holds too.
        if not_recorded {
            return Err(WebhookError::NotRecorded);
        }
        Ok(WebhookBatch {
            events,
            unknown_senders,
            skipped,
        })
    }
}

fn refuse(e: &AdapterError) -> SendFailure {
    SendFailure::NotDelivered(e.code().to_string())
}

fn same_text(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut diff = a.len() ^ b.len();
    for i in 0..a.len().max(b.len()) {
        diff |= usize::from(a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0));
    }
    diff == 0
}

impl<V: SecretVault, T: HttpTransport> Connector for WhatsAppCloudConnector<'_, V, T> {
    fn channel(&self) -> &str {
        WHATSAPP_CHANNEL
    }

    /// A direct call has no scope proof, so it refuses and never reaches the transport (BR-031).
    fn send(&mut self, msg: &Outgoing<'_>) -> Result<(), SendFailure> {
        self.log.push(SendEvent {
            idempotency_key: msg.idempotency_key.to_string(),
            outcome: SCOPE_REQUIRED.to_string(),
            provider_message_id: None,
        });
        Err(SendFailure::NotDelivered(SCOPE_REQUIRED.to_string()))
    }

    fn same_person(&self, alias: &str) -> Vec<String> {
        let digits = |number: &String| digits_only(number).ok();
        let Some(mine) = self.numbers.get(alias).and_then(digits) else {
            return Vec::new();
        };
        self.numbers
            .iter()
            .filter(|(other, number)| *other != alias && digits(number).as_ref() == Some(&mine))
            .map(|(other, _)| other.clone())
            .collect()
    }

    /// The only way out. The proof must cover this very message (channel, key, recipient, step).
    fn send_scoped(&mut self, msg: &Outgoing<'_>, proof: &ScopeProof) -> Result<(), SendFailure> {
        if !proof.covers(
            WHATSAPP_CHANNEL,
            msg.idempotency_key,
            msg.tenant_alias,
            msg.action_class,
        ) {
            self.log.push(SendEvent {
                idempotency_key: msg.idempotency_key.to_string(),
                outcome: SCOPE_MISMATCH.to_string(),
                provider_message_id: None,
            });
            return Err(SendFailure::NotDelivered(SCOPE_MISMATCH.to_string()));
        }
        let result = self.try_send(msg);
        self.log.push(SendEvent {
            idempotency_key: msg.idempotency_key.to_string(),
            outcome: match &result {
                Ok(_) => "accepted".to_string(),
                Err(SendFailure::NotDelivered(code)) => code.clone(),
                Err(SendFailure::Unknown) => "unknown".to_string(),
            },
            provider_message_id: result.as_ref().ok().cloned(),
        });
        result.map(|_| ())
    }
}
