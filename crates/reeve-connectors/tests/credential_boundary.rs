//! T-PL-920: callers hold only fake references; secret values stay inside one closure; a locked
//! or missing vault fails closed; secrets are scrubbed from provider text.

use reeve_connectors::vault::{
    InMemoryVault, SecretRef, SecretValue, SecretVault, VaultHoldReason,
};
use reeve_connectors::{
    scrub_secret, secret_ref_for, ConnectorCredentials, CredentialRef, REDACTED,
};
use std::cell::Cell;

const CANARY: &str = "CANARY-FAKE-7731-credential-boundary";
const WS: &str = "ws-01";
const CONNECTOR: &str = "whatsapp-1";

fn cred() -> CredentialRef {
    CredentialRef::new("vault-ref:wa-1").unwrap()
}

fn connected_vault() -> InMemoryVault {
    let vault = InMemoryVault::new();
    let slot = secret_ref_for(WS, CONNECTOR, &cred()).unwrap();
    vault
        .store(&slot, &SecretValue::new(CANARY).unwrap())
        .unwrap();
    vault
}

#[test]
fn fake_reference_maps_to_one_workspace_and_connector_slot() {
    let slot = secret_ref_for(WS, CONNECTOR, &cred()).unwrap();
    assert_eq!(slot.workspace(), WS);
    assert_eq!(slot.connector(), CONNECTOR);
    assert_eq!(slot.label(), "vault-ref.wa-1");
    assert_eq!(slot.to_string(), "vault://ws-01/whatsapp-1/vault-ref.wa-1");

    // A bad name is an error, never a default slot.
    assert!(secret_ref_for("", CONNECTOR, &cred()).is_err());
    assert!(secret_ref_for(WS, "a/b", &cred()).is_err());
    let odd = CredentialRef::new("vault-ref::x").unwrap();
    assert!(secret_ref_for(WS, CONNECTOR, &odd).is_err());
}

#[test]
fn secret_is_visible_only_inside_the_closure() {
    let vault = connected_vault();
    let creds = ConnectorCredentials::new(&vault, WS, CONNECTOR);

    let seen_len = creds.with_credential(&cred(), |s| s.len()).unwrap();
    assert_eq!(seen_len, CANARY.len());

    // The caller-side values (reference, boundary, hold) never contain the value.
    let reference = format!("{:?} {}", cred(), serde_json::to_string(&cred()).unwrap());
    assert!(!reference.contains(CANARY));
    let value = SecretValue::new(CANARY).unwrap();
    assert!(!format!("{value:?}").contains(CANARY));
    assert!(!format!("{:?}", creds.is_connected(&cred())).contains(CANARY));
}

#[test]
fn locked_vault_holds_and_never_runs_the_connector_call() {
    let vault = connected_vault();
    vault.set_locked(true);
    let creds = ConnectorCredentials::new(&vault, WS, CONNECTOR);
    let ran = Cell::new(false);

    let hold = creds
        .with_credential(&cred(), |_| ran.set(true))
        .unwrap_err();
    assert!(!ran.get(), "the connector call ran with a locked vault");
    assert!(hold.held);
    assert_eq!(hold.reason, VaultHoldReason::VaultUnavailable);

    // A locked vault is a hold, never a quiet "not connected".
    let check = creds.is_connected(&cred()).unwrap_err();
    assert_eq!(check.reason, VaultHoldReason::VaultUnavailable);

    // The serialised hold has no value in it.
    let text = serde_json::to_string(&hold).unwrap();
    assert!(!text.contains(CANARY));
}

#[test]
fn missing_secret_holds_and_reads_as_not_connected() {
    let vault = InMemoryVault::new();
    let creds = ConnectorCredentials::new(&vault, WS, CONNECTOR);
    let hold = creds.with_credential(&cred(), |_| ()).unwrap_err();
    assert_eq!(hold.reason, VaultHoldReason::SecretMissing);
    assert_eq!(creds.is_connected(&cred()), Ok(false));
}

#[test]
fn another_workspace_or_connector_cannot_read_the_slot() {
    let vault = connected_vault();
    let other_ws = ConnectorCredentials::new(&vault, "ws-02", CONNECTOR);
    let other_connector = ConnectorCredentials::new(&vault, WS, "email-1");
    for creds in [other_ws, other_connector] {
        let hold = creds.with_credential(&cred(), |_| ()).unwrap_err();
        assert_eq!(hold.reason, VaultHoldReason::SecretMissing);
    }
    let same = ConnectorCredentials::new(&vault, WS, CONNECTOR);
    assert_eq!(same.is_connected(&cred()), Ok(true));
}

#[test]
fn invalid_binding_holds_as_invalid_reference() {
    let vault = connected_vault();
    let creds = ConnectorCredentials::new(&vault, "bad workspace", CONNECTOR);
    let hold = creds.with_credential(&cred(), |_| ()).unwrap_err();
    assert_eq!(hold.reason, VaultHoldReason::InvalidReference);
}

#[test]
fn scrub_removes_every_copy_of_the_secret_from_provider_text() {
    let secret = SecretValue::new(CANARY).unwrap();
    let echoed = format!("Invalid token {CANARY}; retry with {CANARY} later");
    let clean = scrub_secret(&echoed, &secret);
    assert!(!clean.contains(CANARY));
    assert_eq!(clean.matches(REDACTED).count(), 2);
    // Text without the secret is unchanged.
    assert_eq!(scrub_secret("all good", &secret), "all good");
}

#[test]
fn slot_reference_is_the_same_type_the_vault_uses() {
    let slot: SecretRef = secret_ref_for(WS, CONNECTOR, &cred()).unwrap();
    assert_eq!(slot.opaque_key(), "ws-01/whatsapp-1/vault-ref.wa-1");
}
