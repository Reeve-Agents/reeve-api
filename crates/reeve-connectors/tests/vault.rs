use keyring_core::{mock, Entry, Error as KeyringError};
use reeve_connectors::vault::{
    map_keyring_error, ConnectorSecretBoundary, InMemoryVault, KeyringVault, SecretRef,
    SecretValue, SecretVault, VaultError, VaultHoldReason, DEFAULT_VAULT_SERVICE, MAX_SECRET_BYTES,
    VAULT_RAIL,
};
use reeve_receipts::{Body, OperationEvent};
use reeve_workflow::copy::{contains_jargon, LOCALES};
use serde_json::json;
use std::sync::Arc;

const CANARY: &str = "CANARY-SECRET-TOKEN-9f8e7d6c5b4a";
const AT: &str = "2026-12-21T15:30:00+07:00";

fn sample_ref(label: &str) -> SecretRef {
    SecretRef::new("ws-01", "whatsapp_cloud", label).unwrap()
}

fn assert_no_canary(text: &str, where_from: &str) {
    assert!(
        !text.contains(CANARY),
        "canary secret leaked into {where_from}: {text}"
    );
}

#[test]
fn keyring_mock_vault_round_trips_store_read_has_and_delete() {
    let vault = KeyringVault::mock(DEFAULT_VAULT_SERVICE).unwrap();
    let reference = sample_ref("access_token");
    let secret = SecretValue::new(CANARY).unwrap();

    assert!(!vault.has(&reference).unwrap());

    vault.store(&reference, &secret).unwrap();
    assert!(vault.has(&reference).unwrap());

    let loaded = vault.read(&reference).unwrap();
    assert_eq!(loaded.expose(), CANARY);
    assert_eq!(loaded.len(), CANARY.len());
    assert!(!loaded.is_empty());

    // Overwrite works cleanly.
    let rotated = SecretValue::new("ROTATED-TOKEN-1234").unwrap();
    vault.store(&reference, &rotated).unwrap();
    assert_eq!(
        vault.read(&reference).unwrap().expose(),
        "ROTATED-TOKEN-1234"
    );

    // Delete removes the secret so future reads fail closed as NotFound.
    vault.delete(&reference).unwrap();
    assert!(!vault.has(&reference).unwrap());
    let err = vault.read(&reference).unwrap_err();
    assert!(matches!(err, VaultError::NotFound { .. }));
    assert_eq!(err.hold().reason, VaultHoldReason::SecretMissing);
}

#[test]
fn keyring_mock_locked_or_failing_store_fails_closed_with_held_state() {
    let store = mock::Store::new().unwrap();
    let vault = KeyringVault::with_store(DEFAULT_VAULT_SERVICE, store.clone()).unwrap();
    let reference = sample_ref("locked_key");

    vault
        .store(&reference, &SecretValue::new(CANARY).unwrap())
        .unwrap();

    // Inject OS keychain locked / no storage access error on the underlying mock credential.
    let entry = Entry::new_in_store(
        &(store as Arc<keyring_core::CredentialStore>),
        DEFAULT_VAULT_SERVICE,
        &reference.opaque_key(),
    )
    .unwrap();
    let mock_cred: &mock::Cred = entry.as_any().downcast_ref().unwrap();
    mock_cred.set_error(KeyringError::NoStorageAccess("keychain locked".into()));

    let err = vault.read(&reference).unwrap_err();
    assert_eq!(
        err,
        VaultError::Unavailable {
            code: "no_storage_access"
        }
    );
    let hold = err.hold();
    assert!(hold.held);
    assert_eq!(hold.reason, VaultHoldReason::VaultUnavailable);

    // Blocked receipt carries no secret value.
    let receipt = hold.to_blocked_receipt(AT, "op-vault-1");
    let receipt_json = serde_json::to_string(&receipt).unwrap();
    assert_no_canary(&receipt_json, "blocked receipt");
    match receipt {
        Body::Operation(op) => {
            assert_eq!(op.rail, VAULT_RAIL);
            assert_eq!(op.event, OperationEvent::Blocked);
            assert!(op
                .r#ref
                .unwrap()
                .starts_with("vault_held:no_storage_access:"));
        }
        other => panic!("expected Operation receipt, got {other:?}"),
    }
}

#[test]
fn missing_or_locked_vault_never_falls_back_to_env_var() {
    // Even if an environment variable with a matching name exists, the vault must ignore it and
    // fail closed when the entry is absent or the vault is locked.
    let env_key = "REEVE_TEST_VAULT_NEVER_READ_FALLBACK";
    std::env::set_var(env_key, CANARY);

    let vault = InMemoryVault::new();
    let reference = SecretRef::new("ws-01", "smtp", "password").unwrap();

    let missing = vault.read(&reference).unwrap_err();
    assert_eq!(missing.hold().reason, VaultHoldReason::SecretMissing);

    vault
        .store(&reference, &SecretValue::new("real-pass").unwrap())
        .unwrap();
    vault.set_locked(true);
    let locked = vault.read(&reference).unwrap_err();
    assert_eq!(
        locked,
        VaultError::Unavailable {
            code: "vault_locked"
        }
    );
    assert!(locked.hold().held);
    assert!(vault.has(&reference).is_err());
    assert!(vault.delete(&reference).is_err());

    std::env::remove_var(env_key);
}

#[test]
fn canary_secret_never_leaks_to_debug_display_errors_or_receipts() {
    let vault = KeyringVault::mock(DEFAULT_VAULT_SERVICE).unwrap();
    let boundary = ConnectorSecretBoundary::new(&vault);
    let reference = sample_ref("canary_slot");
    let secret = SecretValue::new(CANARY).unwrap();

    assert_no_canary(&format!("{secret:?}"), "SecretValue Debug");
    assert_no_canary(&format!("{vault:?}"), "KeyringVault Debug");
    assert_no_canary(&format!("{reference:?}"), "SecretRef Debug");
    assert_no_canary(&reference.to_string(), "SecretRef Display");

    let connect_receipt = boundary
        .connect(&reference, secret, AT, "op-connect-1")
        .unwrap();
    let connect_json = serde_json::to_string(&connect_receipt).unwrap();
    assert_no_canary(&connect_json, "connect receipt");

    let in_mem = InMemoryVault::new();
    in_mem
        .store(&reference, &SecretValue::new(CANARY).unwrap())
        .unwrap();
    assert_no_canary(&format!("{in_mem:?}"), "InMemoryVault Debug");

    // Inside the connector boundary only, the value is available.
    let used_len = boundary.with_secret(&reference, |s| s.len()).unwrap();
    assert_eq!(used_len, CANARY.len());

    // BadEncoding error carries raw secret bytes inside keyring::Error; map_keyring_error must strip them.
    let bad_err = map_keyring_error(
        &KeyringError::BadEncoding(CANARY.as_bytes().to_vec()),
        Some(&reference),
    );
    assert_eq!(
        bad_err,
        VaultError::BadData {
            code: "bad_encoding"
        }
    );
    assert_no_canary(&format!("{bad_err:?}"), "VaultError Debug");
    assert_no_canary(&bad_err.to_string(), "VaultError Display");

    let bad_format = map_keyring_error(
        &KeyringError::BadDataFormat(CANARY.as_bytes().to_vec(), CANARY.into()),
        Some(&reference),
    );
    assert_no_canary(&format!("{bad_format:?}"), "BadDataFormat Debug");
    assert_no_canary(&bad_format.to_string(), "BadDataFormat Display");

    // Disconnect removes the secret and blocks subsequent connector calls.
    let disconnect_receipt = boundary
        .disconnect(&reference, AT, "op-disconnect-1")
        .unwrap();
    assert_no_canary(
        &serde_json::to_string(&disconnect_receipt).unwrap(),
        "disconnect receipt",
    );
    let held = boundary.with_secret(&reference, |_| ()).unwrap_err();
    assert!(held.held);
    assert_eq!(held.reason, VaultHoldReason::SecretMissing);
    assert_no_canary(
        &serde_json::to_string(&held.to_blocked_receipt(AT, "op-after-disconnect")).unwrap(),
        "post-disconnect blocked receipt",
    );
}

#[test]
fn invalid_references_and_secrets_fail_closed() {
    for bad in ["", ".", "..", "../etc", "has space", "a:b", "wild*", "a/b"] {
        assert!(
            SecretRef::new(bad, "smtp", "key").is_err(),
            "accepted {bad:?}"
        );
        assert!(
            SecretRef::new("ws-01", bad, "key").is_err(),
            "accepted {bad:?}"
        );
        assert!(
            SecretRef::new("ws-01", "smtp", bad).is_err(),
            "accepted {bad:?}"
        );
    }

    // Untrusted deserialised SecretRef with bad segment must be refused before reaching keyring.
    let forged: SecretRef = serde_json::from_value(json!({
        "workspace": "../bad",
        "connector": "smtp",
        "label": "password"
    }))
    .unwrap();
    let vault = KeyringVault::mock(DEFAULT_VAULT_SERVICE).unwrap();
    assert!(matches!(
        vault.read(&forged),
        Err(VaultError::InvalidInput { .. })
    ));

    assert!(SecretValue::new("").is_err());
    assert!(SecretValue::new("   \t\n  ").is_err());
    assert!(SecretValue::new("x".repeat(MAX_SECRET_BYTES + 1)).is_err());
    assert!(KeyringVault::mock("../bad-service").is_err());
}

#[test]
fn all_keyring_errors_map_without_leaking_and_owner_messages_are_plain() {
    let reference = sample_ref("tok");
    let cases = [
        KeyringError::NoEntry,
        KeyringError::NoStorageAccess("secret-backend-detail".into()),
        KeyringError::NoDefaultStore,
        KeyringError::NotSupportedByStore("unsupported".into()),
        KeyringError::PlatformFailure("os-code-123".into()),
        KeyringError::BadEncoding(b"raw-bytes".to_vec()),
        KeyringError::BadDataFormat(b"raw".to_vec(), "parse".into()),
        KeyringError::BadStoreFormat("corrupt".into()),
        KeyringError::TooLong("password".into(), 100),
        KeyringError::Invalid("user".into(), "bad".into()),
        KeyringError::Ambiguous(vec![]),
    ];

    for err in cases {
        let mapped = map_keyring_error(&err, Some(&reference));
        let hold = mapped.hold();
        assert!(hold.held);
        for locale in LOCALES {
            let msg = hold.owner_message(locale);
            assert!(!msg.is_empty());
            assert_eq!(contains_jargon(msg), None, "jargon in {msg}");
        }
    }
}

#[test]
fn workspaces_are_isolated_and_boundary_closure_is_skipped_when_vault_is_locked() {
    let store = mock::Store::new().unwrap();
    let vault = KeyringVault::with_store(DEFAULT_VAULT_SERVICE, store.clone()).unwrap();
    let boundary = ConnectorSecretBoundary::new(&vault);

    let ws1 = SecretRef::new("ws-01", "whatsapp_cloud", "access_token").unwrap();
    let ws2 = SecretRef::new("ws-02", "whatsapp_cloud", "access_token").unwrap();

    boundary
        .connect(&ws1, SecretValue::new(CANARY).unwrap(), AT, "op-ws1")
        .unwrap();
    boundary
        .connect(
            &ws2,
            SecretValue::new("OTHER-WS-SECRET").unwrap(),
            AT,
            "op-ws2",
        )
        .unwrap();

    assert_eq!(
        boundary
            .with_secret(&ws1, |s| s.expose().to_string())
            .unwrap(),
        CANARY
    );
    assert_eq!(
        boundary
            .with_secret(&ws2, |s| s.expose().to_string())
            .unwrap(),
        "OTHER-WS-SECRET"
    );

    // Simulate locked keychain on ws1: the connector closure must never execute.
    let entry = Entry::new_in_store(
        &(store as Arc<keyring_core::CredentialStore>),
        DEFAULT_VAULT_SERVICE,
        &ws1.opaque_key(),
    )
    .unwrap();
    let mock_cred: &mock::Cred = entry.as_any().downcast_ref().unwrap();
    mock_cred.set_error(KeyringError::PlatformFailure("locked".into()));

    let mut called = false;
    let hold = boundary
        .with_secret(&ws1, |_| {
            called = true;
        })
        .unwrap_err();
    assert!(!called);
    assert!(hold.held);
    assert_eq!(hold.reason, VaultHoldReason::VaultUnavailable);
}

#[test]
fn vault_receipts_append_to_hash_chained_ledger_without_leaking_canary() {
    use reeve_receipts::{append_checked, verify, Ledger, MemoryStore, PiiScanner};

    let vault = KeyringVault::mock(DEFAULT_VAULT_SERVICE).unwrap();
    let boundary = ConnectorSecretBoundary::new(&vault);
    let reference = sample_ref("ledger_slot");

    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let scanner = PiiScanner::default();

    let connected = boundary
        .connect(&reference, SecretValue::new(CANARY).unwrap(), AT, "op-1")
        .unwrap();
    append_checked(&mut ledger, &scanner, &connected).unwrap();

    boundary.disconnect(&reference, AT, "op-2").unwrap();
    let held = boundary.with_secret(&reference, |_| ()).unwrap_err();
    let blocked = held.to_blocked_receipt(AT, "op-3");
    append_checked(&mut ledger, &scanner, &blocked).unwrap();

    let entries = &ledger.store().stored;
    verify(entries).unwrap();
    assert_eq!(entries.len(), 2);

    let ledger_lines = entries
        .iter()
        .map(|entry| entry.line().unwrap())
        .collect::<Vec<_>>()
        .join("\n");
    assert_no_canary(&ledger_lines, "hash-chained ledger");
}
