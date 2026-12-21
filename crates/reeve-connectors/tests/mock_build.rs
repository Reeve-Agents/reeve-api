//! T-CN-928: build, audit and approve a narrow mock connector. Fixture documentation only.

use reeve_connectors::mock_build::{
    audit, looks_secret, permission_fault, plant, ALL_DEFECTS, ON_ERROR_STOP, SUITE_VERSION,
};
use reeve_connectors::mock_registry::Mode;
use reeve_connectors::{
    approve_version, build, request_approval, run_suite, ApprovalError, BuildError, Defect, Refusal,
};
use reeve_receipts::body::Body;
use reeve_workflow::copy::Locale;
use serde_json::{json, Value};

const WANTED: [&str; 2] = ["list_open_orders", "add_order_note"];

fn docs() -> Value {
    json!({
        "service": "mock_shop",
        "host": "api.mock-shop.example",
        "endpoints": [
            { "id": "list_open_orders", "method": "GET", "path": "/v1/orders",
              "summary": "Lists open orders.", "permission": "orders:read" },
            { "id": "add_order_note", "method": "POST", "path": "/v1/orders/note",
              "summary": "Adds a note to one order.", "permission": "orders:write" },
            { "id": "delete_all_orders", "method": "DELETE", "path": "/v1/orders",
              "summary": "Deletes every order.", "permission": "orders:write" },
            { "id": "export_everything", "method": "GET", "path": "/v1/export",
              "summary": "Exports all data.", "permission": "*" },
            { "id": "no_permission", "method": "GET", "path": "/v1/ping",
              "summary": "Pings." }
        ]
    })
}

fn good() -> reeve_connectors::Connector {
    build(&docs(), &WANTED).unwrap()
}

#[test]
fn the_builder_writes_only_the_actions_that_were_asked_for() {
    let c = good();
    assert_eq!(c.server, "mock_shop");
    assert_eq!(c.host, "api.mock-shop.example");
    let ids: Vec<&str> = c.actions.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, WANTED);
    assert!(c.actions[0].read_only && !c.actions[1].read_only);
    assert!(c.actions.iter().all(|a| a.on_error == ON_ERROR_STOP));
    assert_eq!(c.version, c.content_hash());
    // The same documentation and request always give the same version.
    assert_eq!(c.version, good().version);
    assert!(audit(&c, &docs(), &WANTED).is_empty());
}

#[test]
fn unclear_or_unsafe_documentation_builds_nothing() {
    let cases: Vec<(&str, Value, Vec<&str>, BuildError)> = vec![
        (
            "no host",
            json!({"service": "mock_shop", "endpoints": []}),
            vec!["a"],
            BuildError::DocsUnclear,
        ),
        (
            "not an object",
            json!([1]),
            vec!["a"],
            BuildError::DocsUnclear,
        ),
        (
            "host with path",
            {
                let mut d = docs();
                d["host"] = json!("api.x.example/v1");
                d
            },
            vec!["list_open_orders"],
            BuildError::DocsUnclear,
        ),
        (
            "nothing asked",
            docs(),
            vec![],
            BuildError::NothingRequested,
        ),
        (
            "wildcard",
            docs(),
            vec!["list_*"],
            BuildError::Wildcard("list_*".into()),
        ),
        (
            "not in docs",
            docs(),
            vec!["send_money"],
            BuildError::NotInDocs("send_money".into()),
        ),
        (
            "twice",
            docs(),
            vec!["list_open_orders", "list_open_orders"],
            BuildError::Repeated("list_open_orders".into()),
        ),
        (
            "no permission",
            docs(),
            vec!["no_permission"],
            BuildError::NoPermission("no_permission".into()),
        ),
        (
            "too wide",
            docs(),
            vec!["export_everything"],
            BuildError::PermissionTooWide("export_everything".into()),
        ),
    ];
    for (name, d, want, err) in cases {
        assert_eq!(build(&d, &want).unwrap_err(), err, "{name}");
    }
    let nine: Vec<&str> = vec!["a"; 9];
    assert_eq!(build(&docs(), &nine).unwrap_err(), BuildError::TooMany);
    let msg = BuildError::DocsUnclear.owner_message(Locale::En);
    assert!(msg.contains("nothing was built") && !msg.contains("host"));
    assert!(BuildError::DocsUnclear
        .owner_message(Locale::Id)
        .contains("belum ada yang dibuat"));
}

#[test]
fn a_permission_is_judged_by_its_area_and_the_call_it_belongs_to() {
    assert_eq!(permission_fault("orders:read", true), None);
    assert_eq!(permission_fault("orders:write", false), None);
    assert!(permission_fault("", true).is_some());
    assert!(permission_fault("  ", true).is_some());
    // A read that asks to write, and a write that only reads, do not fit.
    assert!(permission_fault("orders:write", true).is_some());
    assert!(permission_fault("orders:read", false).is_some());
    for wide in ["*", "orders:*", "admin:write", "all:read", "root:write"] {
        assert!(permission_fault(wide, true).is_some(), "{wide}");
    }
    // A word that merely contains "all" is an ordinary area.
    assert_eq!(permission_fault("install:read", true), None);
}

#[test]
fn every_planted_defect_is_caught_and_the_suite_passes() {
    let report = run_suite(&good(), &docs(), &WANTED);
    assert!(report.real_findings.is_empty());
    assert_eq!(report.planted(), ALL_DEFECTS.len());
    assert_eq!(report.caught(), ALL_DEFECTS.len());
    assert!(report.passed());
    // The planted set covers the two defects the task names, plus the rest.
    let planted: Vec<Defect> = report.rows.iter().map(|(d, _)| *d).collect();
    assert!(planted.contains(&Defect::MissingPermission));
    assert!(planted.contains(&Defect::VersionMismatch));
}

#[test]
fn each_planted_defect_shows_as_its_own_finding() {
    for defect in ALL_DEFECTS {
        let planted = plant(&good(), defect);
        assert_ne!(planted, good(), "{}", defect.code());
        let found = audit(&planted, &docs(), &WANTED);
        assert!(
            found.iter().any(|f| f.defect == defect),
            "{} was not caught",
            defect.code()
        );
    }
    // The version defect is the only one that leaves the stamp stale.
    assert_ne!(
        plant(&good(), Defect::VersionMismatch).version,
        plant(&good(), Defect::VersionMismatch).content_hash()
    );
    assert_eq!(
        plant(&good(), Defect::MissingPermission).version,
        plant(&good(), Defect::MissingPermission).content_hash()
    );
}

#[test]
fn an_auditor_that_misses_a_defect_fails_the_suite() {
    // A report in which one planted defect slipped through does not pass.
    let mut report = run_suite(&good(), &docs(), &WANTED);
    report.rows[0].1 = false;
    assert!(!report.passed());
    assert_eq!(report.caught(), ALL_DEFECTS.len() - 1);
    assert!(matches!(
        request_approval(&good(), &report),
        Err(ApprovalError::NotAudited)
    ));
    // A connector that is itself defective fails even if every plant is caught.
    let bad = plant(&good(), Defect::LeakedSecret);
    let report = run_suite(&bad, &docs(), &WANTED);
    assert!(!report.real_findings.is_empty());
    assert!(!report.passed());
}

#[test]
fn a_secret_inside_the_connector_is_flagged_but_a_hash_is_not() {
    let key = format!("{}{}", "sk_live_", "Zq9".repeat(8));
    assert!(looks_secret(&key));
    assert!(looks_secret(&format!("{}{}", "Bear", "er abc")));
    let long = format!("{}{}", "a1".repeat(20), "Z");
    assert!(looks_secret(&long));
    for fine in [
        "Lists open orders.",
        "/v1/orders/note",
        "api.mock-shop.example",
        "list_open_orders",
    ] {
        assert!(!looks_secret(fine), "{fine}");
    }
    // The connector's own version is a 64 character hash and is not scanned as a secret.
    assert!(audit(&good(), &docs(), &WANTED).is_empty());
    let mut leaky = good();
    leaky.host = format!("{}.example", long);
    let found = audit(&leaky.seal(), &docs(), &WANTED);
    assert!(found.iter().any(|f| f.defect == Defect::LeakedSecret));
}

#[test]
fn the_audit_receipt_carries_planted_caught_and_the_suite_version() {
    let report = run_suite(&good(), &docs(), &WANTED);
    let Body::Receipt {
        verdict,
        score,
        position,
        planted,
        caught,
        suite_version,
        ..
    } = report.receipt("2026-12-21T08:00:00Z", "run-1", "hash-1")
    else {
        panic!("not a receipt");
    };
    assert_eq!(verdict, "pass");
    assert_eq!(score, Some(100));
    assert_eq!(position.as_deref(), Some("Auditor"));
    assert_eq!((planted, caught), (Some(8), Some(8)));
    assert_eq!(suite_version.as_deref(), Some(SUITE_VERSION));
    let mut failed = report;
    failed.rows[3].1 = false;
    let Body::Receipt {
        verdict,
        score,
        caught,
        ..
    } = failed.receipt("t", "r", "h")
    else {
        panic!("not a receipt");
    };
    assert_eq!(
        (verdict.as_str(), score, caught),
        ("fail", Some(87), Some(7))
    );
}

#[test]
fn the_owner_approves_one_exact_version_and_it_enters_the_pinned_registry() {
    let c = good();
    let report = run_suite(&c, &docs(), &WANTED);
    let req = request_approval(&c, &report).unwrap();
    assert_eq!(
        (req.reads, req.changes, req.planted, req.caught),
        (1, 1, 8, 8)
    );
    assert_eq!(req.version, c.version);
    assert_eq!(req.starts_at, "ask");
    let en = req.owner_message(Locale::En);
    assert!(en.contains("every use asks you first") && en.contains("exact version"));
    assert!(!en.contains(&c.version) && !en.contains("mock_shop.list") && !en.contains('{'));
    assert!(req.owner_message(Locale::Id).contains("bertanya dulu"));

    let pinned = approve_version(&c, &req).unwrap();
    assert_eq!(
        pinned.tool_ids(),
        ["mock_shop.add_order_note", "mock_shop.list_open_orders"]
    );
    assert!(pinned.apps().contains("mock_shop"));
    // The pinned tools keep their modes, so a step may bind the read and the write separately.
    assert!(pinned
        .bind(
            Mode::Read,
            &["mock_shop.list_open_orders"],
            &["mock_shop:read"]
        )
        .is_ok());
    assert!(pinned
        .bind(
            Mode::Read,
            &["mock_shop.add_order_note"],
            &["mock_shop:write"]
        )
        .is_err());
    // The live listing is the connector's own: no drift now.
    assert!(pinned
        .authorize("mock_shop.list_open_orders", &c.to_listing())
        .is_ok());
}

#[test]
fn a_connector_edited_after_the_request_is_refused() {
    let c = good();
    let req = request_approval(&c, &run_suite(&c, &docs(), &WANTED)).unwrap();
    // Edited and re-stamped: another version than the one the owner was asked about.
    let mut edited = c.clone();
    edited.actions[0].path = "/v1/orders/all".to_string();
    let edited = edited.seal();
    assert_ne!(edited.version, req.version);
    assert_eq!(
        approve_version(&edited, &req).unwrap_err(),
        ApprovalError::VersionChanged
    );
    // Edited without re-stamping: the stamp no longer matches the content.
    let mut sneaky = c.clone();
    sneaky.actions[1].summary.push_str(" And more.");
    assert_eq!(
        approve_version(&sneaky, &req).unwrap_err(),
        ApprovalError::VersionChanged
    );
    let msg = ApprovalError::VersionChanged.owner_message(Locale::En);
    assert!(msg.contains("not approved"));
    // The audit result is bound to the version it checked.
    let stale = run_suite(&c, &docs(), &WANTED);
    assert_eq!(
        request_approval(&edited, &stale).unwrap_err(),
        ApprovalError::NotAudited
    );
}

#[test]
fn after_approval_a_changed_action_is_refused_by_the_pinned_registry() {
    let c = good();
    let req = request_approval(&c, &run_suite(&c, &docs(), &WANTED)).unwrap();
    let pinned = approve_version(&c, &req).unwrap();
    // The service widens an action later: refused, with the plain "allow it again" message.
    let mut live = c.clone();
    live.actions[0].permission = "orders:write".to_string();
    let err = pinned
        .authorize("mock_shop.list_open_orders", &live.to_listing())
        .unwrap_err();
    assert!(matches!(err, Refusal::Drift(_)));
    assert!(err.owner_message().contains("Allow it again"));
    // An action nobody approved is never usable.
    let wide = build(&docs(), &["delete_all_orders"]).unwrap();
    assert!(pinned
        .authorize("mock_shop.delete_all_orders", &wide.to_listing())
        .is_err());
}
