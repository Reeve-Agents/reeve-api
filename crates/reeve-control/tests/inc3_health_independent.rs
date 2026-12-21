//! Independent fixed-clock health boundary audit.
use reeve_connectors::{
    ActionKind, ConsentAction, ConsentRequest, CredentialRef, FakePermissionStore,
};
use reeve_control::connector_consent::grant_consent;
use reeve_control::connector_health::{ConnectorFacts, ConnectorHealthMonitor, HealthLevel};
use reeve_control::global_pause::PasskeyRecord;
use reeve_control::role::Role;
use reeve_receipts::{Ledger, MemoryStore, PiiScanner};
use reeve_verify::Lang;

#[test]
fn three_day_warning_and_expiry_boundaries() {
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let mut store = FakePermissionStore::new();
    let scanner = PiiScanner::new(["Example"]);
    let request = ConsentRequest {
        connector_id: "practice".into(),
        app_name_en: "Practice".into(),
        app_name_id: "Latihan".into(),
        actions: vec![ConsentAction {
            id: "practice.send".into(),
            kind: ActionKind::Send,
            permission: "practice:send".into(),
            plain_en: "Send one reminder".into(),
            plain_id: "Mengirim satu pengingat".into(),
            ask_first: true,
        }],
        cost_en: None,
        cost_id: None,
    };
    grant_consent(
        &mut store,
        &mut ledger,
        &scanner,
        Some(1_800_000_000),
        Role::Owner,
        Some(PasskeyRecord {
            credential_id: "practice",
        }),
        &request,
        CredentialRef::new("vault-ref:practice").unwrap(),
        &["practice-flow"],
    )
    .unwrap();
    let mut health = ConnectorHealthMonitor::new();
    assert!(health
        .check_send(
            &store,
            &ledger,
            Some(1_800_000_000),
            "practice",
            "practice-flow"
        )
        .is_err());
    assert!(health
        .check_send(&store, &ledger, None, "practice", "practice-flow")
        .is_err());
    let expiry = 1_800_400_000;
    let facts = ConnectorFacts {
        connector_id: "practice".into(),
        app_name_en: "Practice".into(),
        app_name_id: "Latihan".into(),
        expires_at: Some(expiry),
        probe_ok: true,
        per_minute_limit: None,
        help_url: None,
    };
    for (now, expected) in [
        (expiry - 259_201, HealthLevel::Green),
        (expiry - 259_200, HealthLevel::Yellow),
        (expiry - 1, HealthLevel::Yellow),
        (expiry, HealthLevel::Red),
        (expiry + 1, HealthLevel::Red),
    ] {
        health
            .run_daily_check(
                &mut ledger,
                &scanner,
                &store,
                Some(now),
                std::slice::from_ref(&facts),
                Lang::English,
            )
            .unwrap();
        let allowed = health
            .check_send(&store, &ledger, Some(now), "practice", "practice-flow")
            .is_ok();
        assert_eq!(
            allowed,
            expected != HealthLevel::Red,
            "send boundary at {now}"
        );
        assert_eq!(
            health.status("practice").level(),
            expected,
            "health boundary at {now}"
        );
    }
    assert!(health
        .run_daily_check(&mut ledger, &scanner, &store, None, &[facts], Lang::English)
        .is_err());
}
