//! Owner email connector (T-CN-930, F-CN-03, SEQ-CN-03, KEP-20, BR-031).
//!
//! This is the real connector code path behind the same [`Connector`] door as the mock
//! [`ChatAdapter`]. It sends plain-text mail through an [`SmtpTransport`], either the owner's own
//! mailbox or the SMTP relay of a free-tier provider (both are just an address, a login and a
//! password; the connector does not care which). It cannot be reached around BR-031: the only way
//! to send is [`Connector::send`], which `dispatch_due_in_scope` calls after the scope, global
//! pause, consent and write-ahead receipt checks.
//!
//! Every send passes these checks, in this order, and stops at the first that fails with nothing
//! sent (the answer is [`SendFailure::NotDelivered`] with a fixed code):
//!
//! 1. **Consent was checked and is active** (`consent_inactive`, `suspect_blocked`): call
//!    [`OwnerEmailConnector::sync_consent`] before a sweep.
//! 2. **Wrong channel, unsupported action, unapproved recipient, opted-out recipient** are refused
//!    by the same rules as the mock ([`ChatAdapter::check`]).
//! 3. **An address on file** for the recipient alias (`no_address`). The address book stays inside
//!    this connector; callers and receipts only ever see aliases.
//! 4. **Draft first**: the exact text for this recipient must have been staged with
//!    [`OwnerEmailConnector::stage_draft`] and approved with [`OwnerEmailConnector::approve_draft`]
//!    (`draft_not_approved`). One approval allows one accepted send. Change one character after
//!    approval and it is a new, unapproved draft.
//! 5. **A safe message** (`bad_email_subject`, `email_too_large`, …). The body is always sent
//!    base64 encoded (see [`reeve_connectors::smtp_wire`]), so a text such as
//!    `"hi\r\nBcc: someone@example.test"` stays inside the body. It cannot add a recipient.
//! 6. **The mailbox password is read inside one closure**
//!    ([`ConnectorCredentials::with_credential`]). A locked, missing or unreachable vault is
//!    `vault_unavailable` / `secret_missing` and nothing is sent.
//! 7. **Transport**: a server that is not on this computer, or any `smtps://` address, is
//!    `live_call_refused`. In this repo no transport can reach the internet.
//!
//! What the server answers is mapped to a few fixed codes. The server's free text is never copied.
//! A refusal before the mail text was sent (login, sender, recipient, or "go ahead") means nothing
//! was queued: `smtp_auth_rejected`, `provider_busy` (4xx, try later) or `provider_rejected_5xx`.
//! A missing answer after the mail text was sent may have gone out, so it is
//! [`SendFailure::Unknown`]: the dispatch path allows 0 automatic resends and raises one owner
//! card (T-WF-854). Duplicate protection is the write-ahead receipt plus a stable `Message-ID`.
//!
//! **Inbound** replies come through [`OwnerEmailConnector::receive_reply`]: the sender must be a
//! known address, the mail provider's own sender check (SPF / DKIM verdict) must have passed
//! `[AWAITING DECISION: how Reeve gets the sender check result for inbound mail, from the
//! provider's headers or its webhook]`, and the body is cut at a fixed size. The text becomes an
//! [`InboundEvent`] for the [`crate::inbound_gate`]. It is quoted data, never an order (P6). An
//! opt-out word from a known sender marks that recipient opted out.
//!
//! Free-tier limits and prices are `[AWAITING DATA: email free-tier limits]`. A real mailbox,
//! password and sender domain are Hans's later work; nothing here holds one. A live TLS client is
//! `[AWAITING DECISION: live SMTP client with TLS and who holds the mailbox password on a server (RQ-056)]`.

use crate::chat_adapter::{AdapterError, ChatAdapter, EMAIL_CHANNEL};
use crate::contact_stop::{may_mean_stop, word_in, Word};
use crate::dispatch::{Connector, Outgoing, SendFailure, SCOPE_MISMATCH, SCOPE_REQUIRED};
use crate::inbound_gate::{sign, InboundEvent};
use crate::memory_facts::ReceiptBook;
use crate::workflow_scope::ScopeProof;
use reeve_connectors::consent_store::FakePermissionStore;
use reeve_connectors::credential_boundary::ConnectorCredentials;
use reeve_connectors::smtp_wire::{
    EmailAddress, EmailMessage, SmtpAnswer, SmtpError, SmtpLogin, SmtpRequest, SmtpTransport,
};
use reeve_connectors::vault::SecretVault;
use reeve_receipts::{sha256_hex, short_id, Store};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Event kind for an ordinary reply from a customer.
pub const KIND_MESSAGE: &str = "message";
/// Event kind for an opt-out word.
pub const KIND_OPT_OUT: &str = "opt_out";
/// An inbound body is cut at this many bytes before it reaches the gate.
pub const MAX_INBOUND_BYTES: usize = 8 * 1024;

/// Settings that are not secret. The mailbox password is only a [`CredentialRef`] inside the
/// adapter.
///
/// [`CredentialRef`]: reeve_connectors::consent_store::CredentialRef
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnerEmailConfig {
    /// `smtp://127.0.0.1:<port>` in tests. Any other server is refused by the transport.
    pub smtp_server: String,
    /// Workspace name used for vault slots.
    pub workspace: String,
    /// The sender address (the owner's own mailbox, or the provider's verified sender).
    pub from_address: String,
    /// The mailbox login name. A user name is not a secret; the password is.
    pub username: String,
}

/// One line in the connector's own log. No address, no text, no password.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendEvent {
    pub idempotency_key: String,
    /// `accepted`, or the fixed refusal code.
    pub outcome: String,
}

/// A draft the owner can read before anything is sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmailDraft {
    /// Stable id for this exact recipient and text.
    pub draft_id: String,
    pub to_alias: String,
    pub subject: String,
    pub text: String,
}

/// Why a draft could not be staged or approved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DraftError {
    /// The message would be refused anyway (consent, recipient, action, opt-out, unsafe input).
    Refused(AdapterError),
    /// No such draft.
    Unknown,
}

/// One inbound mail, as the provider handed it over.
#[derive(Clone, PartialEq, Eq)]
pub struct InboundEmail {
    pub from_address: String,
    /// The `Message-ID` header value, used to make the event id.
    pub message_id: String,
    pub body: String,
    /// Unix seconds.
    pub received_at: u64,
    /// The provider's own sender check (SPF / DKIM) passed.
    pub authentication_passed: bool,
}

impl fmt::Debug for InboundEmail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InboundEmail")
            .field("body_len", &self.body.len())
            .field("received_at", &self.received_at)
            .field("authentication_passed", &self.authentication_passed)
            .finish()
    }
}

/// Why an inbound mail was not turned into an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyError {
    /// The provider's sender check did not pass.
    Unauthenticated,
    /// The sender is not an address on file. Counted, dropped.
    UnknownSender,
    /// The sender address or message id is not valid.
    Malformed,
    /// A STOP or START could not be written down. Take the same mail again.
    NotRecorded,
}

impl ReplyError {
    pub fn code(self) -> &'static str {
        match self {
            ReplyError::Unauthenticated => "email_unauthenticated",
            ReplyError::UnknownSender => "email_unknown_sender",
            ReplyError::Malformed => "email_malformed",
            ReplyError::NotRecorded => "opt_out_not_recorded",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DraftState {
    Staged,
    Approved,
}

/// The owner email connector.
pub struct OwnerEmailConnector<'v, V: SecretVault, T: SmtpTransport> {
    adapter: ChatAdapter,
    config: OwnerEmailConfig,
    from: EmailAddress,
    credentials: ConnectorCredentials<'v, V>,
    transport: T,
    addresses: BTreeMap<String, EmailAddress>,
    drafts: BTreeMap<String, DraftState>,
    consent_checked: bool,
    unknown_senders: usize,
    log: Vec<SendEvent>,
}

impl<V: SecretVault, T: SmtpTransport> fmt::Debug for OwnerEmailConnector<'_, V, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OwnerEmailConnector")
            .field("channel", &EMAIL_CHANNEL)
            .field("recipients_on_file", &self.addresses.len())
            .field("drafts", &self.drafts.len())
            .field("consent_checked", &self.consent_checked)
            .field("sends_logged", &self.log.len())
            .finish()
    }
}

impl<'v, V: SecretVault, T: SmtpTransport> OwnerEmailConnector<'v, V, T> {
    /// Build the connector. `adapter` carries the channel, recipient and action rules and the
    /// mailbox password's `CredentialRef`. `addresses` maps a recipient alias to an email
    /// address; an alias that the adapter does not approve is never sent to, even if an address
    /// is on file.
    pub fn new(
        adapter: ChatAdapter,
        config: OwnerEmailConfig,
        vault: &'v V,
        transport: T,
        addresses: &[(&str, &str)],
    ) -> Result<Self, AdapterError> {
        if adapter.channel() != EMAIL_CHANNEL {
            return Err(AdapterError::WrongChannel {
                expected: EMAIL_CHANNEL.to_string(),
                got: adapter.channel().to_string(),
            });
        }
        let from = EmailAddress::parse(&config.from_address)
            .map_err(|_| AdapterError::InvalidConfig("from_address"))?;
        if config.username.trim().is_empty()
            || config.username.contains(['\r', '\n', '\0'])
            || config.smtp_server.trim().is_empty()
        {
            return Err(AdapterError::InvalidConfig("smtp_settings"));
        }
        let mut book = BTreeMap::new();
        for (alias, address) in addresses {
            let parsed = EmailAddress::parse(address)
                .map_err(|_| AdapterError::InvalidConfig("recipient_address"))?;
            if alias.trim().is_empty() {
                return Err(AdapterError::InvalidConfig("recipient_address"));
            }
            book.insert((*alias).to_string(), parsed);
        }
        let credentials =
            ConnectorCredentials::new(vault, &config.workspace, adapter.connector_id());
        Ok(Self {
            adapter,
            config,
            from,
            credentials,
            transport,
            addresses: book,
            drafts: BTreeMap::new(),
            consent_checked: false,
            unknown_senders: 0,
            log: Vec::new(),
        })
    }

    /// Read the consent state from the store. Call before each sweep. Until this is called once,
    /// every send is refused as `consent_inactive`.
    pub fn sync_consent(&mut self, store: &FakePermissionStore, action_id: &str) {
        self.adapter.sync_consent(store, action_id);
        self.consent_checked = true;
    }

    /// Forgets their email address, so nothing can be sent to them from here (T-DP-945).
    pub(crate) fn erase_customer(&mut self, alias: &str) {
        self.addresses.remove(alias);
    }

    pub(crate) fn holds_customer(&self, alias: &str) -> bool {
        self.addresses.contains_key(alias)
    }

    /// Mark a recipient opted out (also done by an opt-out word through [`Self::receive_reply`]).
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

    /// Inbound mail from addresses that are not on file, since this connector was built.
    pub fn unknown_senders(&self) -> usize {
        self.unknown_senders
    }

    fn subject(&self) -> Result<String, AdapterError> {
        self.adapter
            .email_target()
            .map(|(_, _, prefix)| prefix)
            .ok_or(AdapterError::InvalidConfig("not_email"))
    }

    fn draft_id(alias: &str, text: &str) -> String {
        let digest = sha256_hex(format!("{alias}\u{1f}{text}").as_bytes());
        format!("draft-{}", &digest[..24])
    }

    /// Step 1 of draft-first: show exactly what would go to whom, and send nothing. The draft
    /// is refused when the send itself would be refused (consent, recipient, action, opt-out).
    pub fn stage_draft(&mut self, msg: &Outgoing<'_>) -> Result<EmailDraft, DraftError> {
        if !self.consent_checked {
            return Err(DraftError::Refused(AdapterError::ConsentInactive));
        }
        self.adapter
            .check(EMAIL_CHANNEL, msg)
            .map_err(DraftError::Refused)?;
        let subject = self.subject().map_err(DraftError::Refused)?;
        let draft_id = Self::draft_id(msg.tenant_alias, msg.text);
        self.drafts
            .entry(draft_id.clone())
            .or_insert(DraftState::Staged);
        Ok(EmailDraft {
            draft_id,
            to_alias: msg.tenant_alias.to_string(),
            subject,
            text: msg.text.to_string(),
        })
    }

    /// Step 2 of draft-first: the owner approves one staged draft. Only the owner's approval
    /// path calls this; nothing in the send path does.
    pub fn approve_draft(&mut self, draft_id: &str) -> Result<(), DraftError> {
        match self.drafts.get_mut(draft_id) {
            Some(state) => {
                *state = DraftState::Approved;
                Ok(())
            }
            None => Err(DraftError::Unknown),
        }
    }

    /// Drafts waiting for the owner.
    pub fn pending_drafts(&self) -> BTreeSet<String> {
        self.drafts
            .iter()
            .filter(|(_, s)| **s == DraftState::Staged)
            .map(|(id, _)| id.clone())
            .collect()
    }

    fn try_send(&mut self, msg: &Outgoing<'_>) -> Result<(), SendFailure> {
        if !self.consent_checked {
            return Err(refuse(&AdapterError::ConsentInactive));
        }
        self.adapter
            .check(EMAIL_CHANNEL, msg)
            .map_err(|e| refuse(&e))?;
        let to = self
            .addresses
            .get(msg.tenant_alias)
            .ok_or_else(|| SendFailure::NotDelivered("no_address".to_string()))?
            .clone();
        let draft_id = Self::draft_id(msg.tenant_alias, msg.text);
        if self.drafts.get(&draft_id) != Some(&DraftState::Approved) {
            return Err(SendFailure::NotDelivered("draft_not_approved".to_string()));
        }
        let subject = self.subject().map_err(|e| refuse(&e))?;
        let message = EmailMessage {
            from: self.from.clone(),
            to: to.clone(),
            subject,
            body: msg.text.to_string(),
            message_id: sha256_hex(msg.idempotency_key.as_bytes())[..32].to_string(),
        };
        let data = message
            .to_data()
            .map_err(|e| SendFailure::NotDelivered(e.code().to_string()))?;
        let password_ref = self.adapter.credential_ref().clone();
        let server = self.config.smtp_server.clone();
        let username = self.config.username.clone();
        let from = self.from.clone();
        let transport = &mut self.transport;
        // The password exists only inside this closure and inside the request it builds.
        let answer = self
            .credentials
            .with_credential(&password_ref, |secret| {
                let request = SmtpRequest {
                    server,
                    from,
                    to,
                    data,
                    login: Some(SmtpLogin {
                        username,
                        password: secret.expose().to_string(),
                    }),
                };
                transport.send_mail(&request)
            })
            .map_err(|hold| SendFailure::NotDelivered(hold.code))?;
        match answer {
            Ok(SmtpAnswer::Accepted) => {
                // One approval allows one accepted send.
                self.drafts.remove(&draft_id);
                Ok(())
            }
            Ok(SmtpAnswer::AuthRejected) => {
                Err(SendFailure::NotDelivered("smtp_auth_rejected".to_string()))
            }
            Ok(SmtpAnswer::Refused { permanent: true }) => Err(SendFailure::NotDelivered(
                "provider_rejected_5xx".to_string(),
            )),
            Ok(SmtpAnswer::Refused { permanent: false }) => {
                Err(SendFailure::NotDelivered("provider_busy".to_string()))
            }
            Err(SmtpError::Unknown) => {
                // It may have gone out. The approval is used up so nothing re-sends by itself.
                self.drafts.remove(&draft_id);
                Err(SendFailure::Unknown)
            }
            Err(other) => Err(SendFailure::NotDelivered(other.code().to_string())),
        }
    }

    /// Check one inbound mail and turn it into a gate event.
    ///
    /// `gate_source` and `gate_key` are the source name and signing key registered with the
    /// [`crate::inbound_gate::InboundGate`]; the connector signs the event only after the
    /// sender and the provider's sender check passed.
    /// A STOP or START is written to the ledger here first. If that fails the answer is
    /// [`ReplyError::NotRecorded`] and the same mail has to be taken again.
    pub fn receive_reply<S: Store>(
        &mut self,
        mail: &InboundEmail,
        gate_source: &str,
        gate_key: &[u8],
        book: &mut ReceiptBook<'_, S>,
    ) -> Result<InboundEvent, ReplyError> {
        if !mail.authentication_passed {
            return Err(ReplyError::Unauthenticated);
        }
        let from = EmailAddress::parse(&mail.from_address).map_err(|_| ReplyError::Malformed)?;
        if mail.message_id.trim().is_empty() {
            return Err(ReplyError::Malformed);
        }
        // One person can be on file under more than one alias.
        let aliases: Vec<String> = self
            .addresses
            .iter()
            .filter(|(_, address)| **address == from)
            .map(|(alias, _)| alias.clone())
            .collect();
        if aliases.is_empty() {
            self.unknown_senders += 1;
            return Err(ReplyError::UnknownSender);
        }
        let mut body = mail.body.as_str();
        if body.len() > MAX_INBOUND_BYTES {
            let mut cut = MAX_INBOUND_BYTES;
            while !body.is_char_boundary(cut) {
                cut -= 1;
            }
            body = &body[..cut];
        }
        let word = word_in_mail(body);
        if let Some(word) = word {
            self.adapter
                .take_word(book, &aliases, word, mail.received_at)
                .map_err(|_| ReplyError::NotRecorded)?;
        }
        if word.is_none() && may_mean_stop(&own_lines(body)) {
            self.adapter
                .take_unsure(book, &aliases, mail.received_at)
                .map_err(|_| ReplyError::NotRecorded)?;
        }
        let is_opt_out = word == Some(Word::Stop);
        let mut event = InboundEvent {
            source: gate_source.to_string(),
            event_id: format!(
                "em-{}",
                &sha256_hex(mail.message_id.trim().as_bytes())[..24]
            ),
            kind: if is_opt_out {
                KIND_OPT_OUT
            } else {
                KIND_MESSAGE
            }
            .to_string(),
            // The same person, whichever alias they are on file under; never the address.
            sender: format!("em-{}", short_id(&sha256_hex(from.as_str().as_bytes()), 16)),
            at: mail.received_at,
            body: body.to_string(),
            signature: String::new(),
        };
        event.signature = sign(gate_key, &event);
        Ok(event)
    }
}

/// The customer's own words in a reply: without quoted lines and the old message under
/// "wrote:", whose "reply STOP to stop" footer is ours.
fn own_lines(body: &str) -> String {
    body.lines()
        .map(str::trim)
        .take_while(|l| !l.ends_with("wrote:") && !l.ends_with("menulis:"))
        .filter(|l| !l.starts_with('>'))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Mail programs add the old message, a signature or a footer under the reply, so a STOP on the
/// customer's first own line counts. A START still has to be the whole message.
fn word_in_mail(body: &str) -> Option<Word> {
    word_in(body).or_else(|| {
        let own = body.lines().map(str::trim).find(|line| {
            !line.is_empty()
                && !line.starts_with('>')
                && !line.ends_with("wrote:")
                && !line.ends_with("menulis:")
        })?;
        word_in(own).filter(|word| *word == Word::Stop)
    })
}

fn refuse(e: &AdapterError) -> SendFailure {
    SendFailure::NotDelivered(e.code().to_string())
}

impl<V: SecretVault, T: SmtpTransport> Connector for OwnerEmailConnector<'_, V, T> {
    fn channel(&self) -> &str {
        EMAIL_CHANNEL
    }

    fn same_person(&self, alias: &str) -> Vec<String> {
        let Some(mine) = self.addresses.get(alias) else {
            return Vec::new();
        };
        self.addresses
            .iter()
            .filter(|(other, address)| *other != alias && *address == mine)
            .map(|(other, _)| other.clone())
            .collect()
    }

    /// A direct call has no scope proof, so it refuses and never reaches the transport (BR-031).
    fn send(&mut self, msg: &Outgoing<'_>) -> Result<(), SendFailure> {
        self.log.push(SendEvent {
            idempotency_key: msg.idempotency_key.to_string(),
            outcome: SCOPE_REQUIRED.to_string(),
        });
        Err(SendFailure::NotDelivered(SCOPE_REQUIRED.to_string()))
    }

    /// The only way out. The proof must cover this very message (channel, key, recipient, step).
    fn send_scoped(&mut self, msg: &Outgoing<'_>, proof: &ScopeProof) -> Result<(), SendFailure> {
        if !proof.covers(
            EMAIL_CHANNEL,
            msg.idempotency_key,
            msg.tenant_alias,
            msg.action_class,
        ) {
            self.log.push(SendEvent {
                idempotency_key: msg.idempotency_key.to_string(),
                outcome: SCOPE_MISMATCH.to_string(),
            });
            return Err(SendFailure::NotDelivered(SCOPE_MISMATCH.to_string()));
        }
        let result = self.try_send(msg);
        self.log.push(SendEvent {
            idempotency_key: msg.idempotency_key.to_string(),
            outcome: match &result {
                Ok(()) => "accepted".to_string(),
                Err(SendFailure::NotDelivered(code)) => code.clone(),
                Err(SendFailure::Unknown) => "unknown".to_string(),
            },
        });
        result
    }
}
