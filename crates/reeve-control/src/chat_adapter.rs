//! Mock chat adapters for WhatsApp Cloud API and owner email per KEP-20 (`T-CN-923`, F-CN-02,
//! F-CN-03, SEQ-CN-02).
//!
//! Both adapters implement [`crate::dispatch::Connector`] so every send runs through the BR-031
//! scoped dispatch path ([`crate::dispatch::dispatch_due_in_scope`]) and
//! [`crate::run_start::RunStarter::tick_in_scope`]. Credentials are opaque references only
//! ([`CredentialRef`]); no real account, network socket, or secret value exists here.
//!
//! Enforces:
//! - exact approved channel (`whatsapp` or `email`); wrong channel is rejected;
//! - supported actions only (for example `outbound_message`); unsupported actions are rejected;
//! - approved recipient aliases only, respecting customer opt-out;
//! - approved template for official WhatsApp Cloud API (KEP-20);
//! - active consent (revoked or missing consent refuses to send).

use crate::connector_health::{ConnectorHealthMonitor, HealthBlock};
use crate::contact_stop::{self, Word};
use crate::dispatch::{Connector, Outgoing, SendFailure};
use crate::memory_facts::{ReceiptBook, ReceiptError};
use reeve_connectors::consent_store::FakePermissionStore;
use reeve_connectors::mock_build::looks_secret;
use reeve_connectors::CredentialRef;
use reeve_receipts::{Ledger, PiiScanner, Store};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fmt;

/// Official WhatsApp Cloud API mock channel name (`KEP-20`).
pub const WHATSAPP_CHANNEL: &str = "whatsapp";
/// Owner email mock channel name (`KEP-20`).
pub const EMAIL_CHANNEL: &str = "email";

/// KEP-20 email transport mode: owner's own SMTP mailbox or a free-tier provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmailTransport {
    OwnerSmtp,
    FreeTierProvider,
}

/// KEP-20 adapter kind and mock endpoint shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdapterKind {
    WhatsAppCloud {
        phone_number_id: String,
        template_name: String,
        approved_templates: BTreeSet<String>,
    },
    Email {
        transport: EmailTransport,
        mailbox_ref: String,
        subject_prefix: String,
    },
}

impl AdapterKind {
    pub fn channel(&self) -> &'static str {
        match self {
            AdapterKind::WhatsAppCloud { .. } => WHATSAPP_CHANNEL,
            AdapterKind::Email { .. } => EMAIL_CHANNEL,
        }
    }
}

/// Recorded mock payload matching the KEP-20 WhatsApp Cloud API or owner email shape.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "channel", rename_all = "snake_case")]
pub enum MockDelivery {
    #[serde(rename = "whatsapp")]
    WhatsAppCloud {
        phone_number_id: String,
        template_name: String,
        to_alias: String,
        text: String,
        idempotency_key: String,
        credential_ref: String,
    },
    Email {
        transport: EmailTransport,
        mailbox_ref: String,
        subject_prefix: String,
        to_alias: String,
        text: String,
        idempotency_key: String,
        credential_ref: String,
    },
}

/// Why an adapter rejected a configuration or send call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdapterError {
    WrongChannel { expected: String, got: String },
    UnsupportedAction(String),
    UnapprovedRecipient(String),
    OptedOut(String),
    UnapprovedTemplate(String),
    ConsentInactive,
    SuspectBlocked,
    HealthBlocked(HealthBlock),
    InvalidConfig(&'static str),
    UnsafeInput(&'static str),
}

impl AdapterError {
    pub fn code(&self) -> &'static str {
        match self {
            AdapterError::WrongChannel { .. } => "wrong_channel",
            AdapterError::UnsupportedAction(_) => "unsupported_action",
            AdapterError::UnapprovedRecipient(_) => "unapproved_recipient",
            AdapterError::OptedOut(_) => "opted_out",
            AdapterError::UnapprovedTemplate(_) => "unapproved_template",
            AdapterError::ConsentInactive => "consent_inactive",
            AdapterError::SuspectBlocked => "suspect_blocked",
            AdapterError::HealthBlocked(block) => block.code(),
            AdapterError::InvalidConfig(_) => "invalid_config",
            AdapterError::UnsafeInput(_) => "unsafe_input",
        }
    }
}

impl fmt::Display for AdapterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AdapterError::WrongChannel { expected, got } => {
                write!(f, "wrong channel: expected {expected}, got {got}")
            }
            AdapterError::UnsupportedAction(a) => write!(f, "unsupported action: {a}"),
            AdapterError::UnapprovedRecipient(r) => write!(f, "unapproved recipient: {r}"),
            AdapterError::OptedOut(r) => write!(f, "recipient opted out: {r}"),
            AdapterError::UnapprovedTemplate(t) => write!(f, "unapproved template: {t}"),
            AdapterError::ConsentInactive => write!(f, "connector consent is not active"),
            AdapterError::SuspectBlocked => write!(f, "connector is blocked as suspect"),
            AdapterError::HealthBlocked(block) => write!(f, "{block}"),
            AdapterError::InvalidConfig(why) => write!(f, "invalid adapter config: {why}"),
            AdapterError::UnsafeInput(why) => write!(f, "unsafe adapter input: {why}"),
        }
    }
}

impl std::error::Error for AdapterError {}

/// Mock chat adapter enforcing approved channel, recipients, actions, and active consent.
#[derive(Debug, Clone)]
pub struct ChatAdapter {
    connector_id: String,
    kind: AdapterKind,
    approved_channel: String,
    credential_ref: CredentialRef,
    approved_recipients: BTreeSet<String>,
    opted_out: BTreeSet<String>,
    supported_actions: BTreeSet<String>,
    /// False until [`Self::sync_consent`] sees an active grant (fail closed).
    consent_active: bool,
    suspect_blocked: bool,
    health_required: bool,
    health_state: Option<Result<(), HealthBlock>>,
    deliveries: Vec<MockDelivery>,
    rejections: Vec<AdapterError>,
}

fn check_clean_field(s: &str, label: &'static str) -> Result<(), AdapterError> {
    if s.trim().is_empty() || looks_secret(s) {
        return Err(AdapterError::InvalidConfig(label));
    }
    Ok(())
}

impl ChatAdapter {
    /// Construct a mock adapter for official WhatsApp Cloud API (`KEP-20`).
    #[allow(clippy::too_many_arguments)]
    pub fn whatsapp_cloud(
        connector_id: &str,
        approved_channel: &str,
        phone_number_id: &str,
        template_name: &str,
        approved_templates: &[&str],
        credential_ref: CredentialRef,
        approved_recipients: &[&str],
        supported_actions: &[&str],
    ) -> Result<Self, AdapterError> {
        if approved_channel != WHATSAPP_CHANNEL {
            return Err(AdapterError::WrongChannel {
                expected: WHATSAPP_CHANNEL.to_string(),
                got: approved_channel.to_string(),
            });
        }
        check_clean_field(connector_id, "connector_id")?;
        check_clean_field(phone_number_id, "phone_number_id")?;
        check_clean_field(template_name, "template_name")?;
        let templates: BTreeSet<String> = approved_templates
            .iter()
            .filter(|t| !t.trim().is_empty())
            .map(|t| (*t).to_string())
            .collect();
        if !templates.contains(template_name) {
            return Err(AdapterError::UnapprovedTemplate(template_name.to_string()));
        }
        Self::build(
            connector_id,
            AdapterKind::WhatsAppCloud {
                phone_number_id: phone_number_id.to_string(),
                template_name: template_name.to_string(),
                approved_templates: templates,
            },
            approved_channel,
            credential_ref,
            approved_recipients,
            supported_actions,
        )
    }

    /// Construct a mock adapter for owner email via SMTP or free-tier provider (`KEP-20`).
    #[allow(clippy::too_many_arguments)]
    pub fn email(
        connector_id: &str,
        approved_channel: &str,
        transport: EmailTransport,
        mailbox_ref: &str,
        subject_prefix: &str,
        credential_ref: CredentialRef,
        approved_recipients: &[&str],
        supported_actions: &[&str],
    ) -> Result<Self, AdapterError> {
        if approved_channel != EMAIL_CHANNEL {
            return Err(AdapterError::WrongChannel {
                expected: EMAIL_CHANNEL.to_string(),
                got: approved_channel.to_string(),
            });
        }
        check_clean_field(connector_id, "connector_id")?;
        check_clean_field(mailbox_ref, "mailbox_ref")?;
        check_clean_field(subject_prefix, "subject_prefix")?;
        Self::build(
            connector_id,
            AdapterKind::Email {
                transport,
                mailbox_ref: mailbox_ref.to_string(),
                subject_prefix: subject_prefix.to_string(),
            },
            approved_channel,
            credential_ref,
            approved_recipients,
            supported_actions,
        )
    }

    fn build(
        connector_id: &str,
        kind: AdapterKind,
        approved_channel: &str,
        credential_ref: CredentialRef,
        approved_recipients: &[&str],
        supported_actions: &[&str],
    ) -> Result<Self, AdapterError> {
        let recipients: BTreeSet<String> = approved_recipients
            .iter()
            .filter(|r| !r.trim().is_empty())
            .map(|r| (*r).to_string())
            .collect();
        let actions: BTreeSet<String> = supported_actions
            .iter()
            .filter(|a| !a.trim().is_empty())
            .map(|a| (*a).to_string())
            .collect();
        if actions.is_empty() {
            return Err(AdapterError::InvalidConfig("supported_actions"));
        }
        Ok(Self {
            connector_id: connector_id.to_string(),
            kind,
            approved_channel: approved_channel.to_string(),
            credential_ref,
            approved_recipients: recipients,
            opted_out: BTreeSet::new(),
            supported_actions: actions,
            // Fail closed: nothing is delivered until a consent sync says the grant is active.
            consent_active: false,
            suspect_blocked: false,
            health_required: false,
            health_state: None,
            deliveries: Vec::new(),
            rejections: Vec::new(),
        })
    }

    /// Mark a recipient as opted out (`F-CN-02`) in this process. A customer's own STOP is also
    /// written down, see [`crate::contact_stop`].
    pub fn mark_opted_out(&mut self, recipient_alias: &str) {
        self.opted_out.insert(recipient_alias.to_string());
    }

    /// Handle a contact word from these aliases of one customer: hold first, then write it down.
    /// Fails when it could not be written; the recipient then stays held in this process.
    pub(crate) fn take_word<S: Store>(
        &mut self,
        book: &mut ReceiptBook<'_, S>,
        aliases: &[String],
        word: Word,
        said_at: u64,
    ) -> Result<(), ReceiptError> {
        if word == Word::Stop {
            self.opted_out.extend(aliases.iter().cloned());
        }
        for alias in aliases {
            if contact_stop::record(book, alias, word, said_at)? && word == Word::Start {
                self.opted_out.remove(alias);
            }
        }
        Ok(())
    }

    /// Words that may mean stop (KEP-26): written down, so everything to these aliases waits for
    /// the owner's answer.
    pub(crate) fn take_unsure<S: Store>(
        &mut self,
        book: &mut ReceiptBook<'_, S>,
        aliases: &[String],
        said_at: u64,
    ) -> Result<(), ReceiptError> {
        contact_stop::record_unsure(book, aliases, said_at)
    }

    /// Synchronise this adapter's consent status from [`FakePermissionStore`]. When consent was
    /// revoked, deleted, or blocked as suspect, the adapter fails closed.
    pub fn sync_consent(&mut self, store: &FakePermissionStore, action_id: &str) {
        self.suspect_blocked = store.is_suspect_blocked(&self.connector_id);
        self.consent_active =
            !self.suspect_blocked && store.has_active_action(&self.connector_id, action_id);
    }

    /// Require explicit health verification before any send. Until [`Self::sync_health`] confirms a
    /// healthy or expiring-soon connection, every send fails closed with [`HealthBlock::Unknown`].
    pub fn require_health(&mut self) {
        self.health_required = true;
    }

    /// Synchronise this adapter's health gate from [`ConnectorHealthMonitor`],
    /// [`FakePermissionStore`], and the verified ledger (`T-CN-924`).
    pub fn sync_health<S: Store>(
        &mut self,
        monitor: &mut ConnectorHealthMonitor,
        store: &FakePermissionStore,
        ledger: &Ledger<S>,
        now: Option<u64>,
        workflow_id: &str,
    ) -> Result<(), HealthBlock> {
        self.health_required = true;
        let check = monitor.check_send(store, ledger, now, &self.connector_id, workflow_id);
        self.health_state = Some(check);
        check
    }

    /// Send through this adapter while enforcing live health, consent, and per-minute rate limits.
    #[allow(clippy::too_many_arguments)]
    pub fn send_checked<S: Store>(
        &mut self,
        monitor: &mut ConnectorHealthMonitor,
        store: &FakePermissionStore,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        workflow_id: &str,
        msg: &Outgoing<'_>,
    ) -> Result<MockDelivery, AdapterError> {
        self.health_required = true;
        let check =
            monitor.acquire_rate_slot(store, ledger, scanner, now, &self.connector_id, workflow_id);
        self.health_state = Some(check);
        self.send_on_channel(self.kind.channel(), msg)
    }

    pub fn deliveries(&self) -> &[MockDelivery] {
        &self.deliveries
    }

    pub fn rejections(&self) -> &[AdapterError] {
        &self.rejections
    }

    /// Validate and record one send against an explicit target channel.
    pub fn send_on_channel(
        &mut self,
        requested_channel: &str,
        msg: &Outgoing<'_>,
    ) -> Result<MockDelivery, AdapterError> {
        let result = self.validate_and_build(requested_channel, msg);
        match &result {
            Ok(delivery) => self.deliveries.push(delivery.clone()),
            Err(err) => self.rejections.push(err.clone()),
        }
        result
    }

    /// Run every check for one send without recording it. Real connectors call this before they
    /// build a wire request, so one rule set covers the mock and the real path.
    pub fn check(
        &self,
        requested_channel: &str,
        msg: &Outgoing<'_>,
    ) -> Result<MockDelivery, AdapterError> {
        self.validate_and_build(requested_channel, msg)
    }

    pub fn connector_id(&self) -> &str {
        &self.connector_id
    }

    /// The reference to the secret (never the secret itself).
    pub fn credential_ref(&self) -> &CredentialRef {
        &self.credential_ref
    }

    /// Phone number id and template name when this is a WhatsApp Cloud adapter.
    pub fn whatsapp_target(&self) -> Option<(String, String)> {
        match &self.kind {
            AdapterKind::WhatsAppCloud {
                phone_number_id,
                template_name,
                ..
            } => Some((phone_number_id.clone(), template_name.clone())),
            AdapterKind::Email { .. } => None,
        }
    }

    /// Mail settings when this is an email adapter: transport kind, mailbox reference and subject
    /// prefix.
    pub fn email_target(&self) -> Option<(EmailTransport, String, String)> {
        match &self.kind {
            AdapterKind::Email {
                transport,
                mailbox_ref,
                subject_prefix,
            } => Some((*transport, mailbox_ref.clone(), subject_prefix.clone())),
            AdapterKind::WhatsAppCloud { .. } => None,
        }
    }

    fn validate_and_build(
        &self,
        requested_channel: &str,
        msg: &Outgoing<'_>,
    ) -> Result<MockDelivery, AdapterError> {
        if self.suspect_blocked {
            return Err(AdapterError::SuspectBlocked);
        }
        if !self.consent_active {
            return Err(AdapterError::ConsentInactive);
        }
        if self.health_required {
            match self.health_state {
                Some(Ok(())) => {}
                Some(Err(block)) => return Err(AdapterError::HealthBlocked(block)),
                None => return Err(AdapterError::HealthBlocked(HealthBlock::Unknown)),
            }
        }
        let adapter_channel = self.kind.channel();
        if requested_channel != adapter_channel || self.approved_channel != adapter_channel {
            return Err(AdapterError::WrongChannel {
                expected: self.approved_channel.clone(),
                got: requested_channel.to_string(),
            });
        }
        if !self.supported_actions.contains(msg.action_class) {
            return Err(AdapterError::UnsupportedAction(
                msg.action_class.to_string(),
            ));
        }
        if self.opted_out.contains(msg.tenant_alias) {
            return Err(AdapterError::OptedOut(msg.tenant_alias.to_string()));
        }
        if !self.approved_recipients.contains(msg.tenant_alias) {
            return Err(AdapterError::UnapprovedRecipient(
                msg.tenant_alias.to_string(),
            ));
        }
        if msg.idempotency_key.trim().is_empty() || msg.text.trim().is_empty() {
            return Err(AdapterError::UnsafeInput("empty key or text"));
        }
        if looks_secret(msg.text) {
            return Err(AdapterError::UnsafeInput("secret-like text"));
        }
        match &self.kind {
            AdapterKind::WhatsAppCloud {
                phone_number_id,
                template_name,
                approved_templates,
            } => {
                if !approved_templates.contains(template_name) {
                    return Err(AdapterError::UnapprovedTemplate(template_name.clone()));
                }
                Ok(MockDelivery::WhatsAppCloud {
                    phone_number_id: phone_number_id.clone(),
                    template_name: template_name.clone(),
                    to_alias: msg.tenant_alias.to_string(),
                    text: msg.text.to_string(),
                    idempotency_key: msg.idempotency_key.to_string(),
                    credential_ref: self.credential_ref.as_str().to_string(),
                })
            }
            AdapterKind::Email {
                transport,
                mailbox_ref,
                subject_prefix,
            } => Ok(MockDelivery::Email {
                transport: *transport,
                mailbox_ref: mailbox_ref.clone(),
                subject_prefix: subject_prefix.clone(),
                to_alias: msg.tenant_alias.to_string(),
                text: msg.text.to_string(),
                idempotency_key: msg.idempotency_key.to_string(),
                credential_ref: self.credential_ref.as_str().to_string(),
            }),
        }
    }
}

impl Connector for ChatAdapter {
    fn channel(&self) -> &str {
        self.kind.channel()
    }

    fn send(&mut self, msg: &Outgoing<'_>) -> Result<(), SendFailure> {
        self.send_on_channel(self.kind.channel(), msg)
            .map(|_| ())
            .map_err(|e| SendFailure::NotDelivered(e.code().to_string()))
    }
}
