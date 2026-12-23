//! T-CT-903 & T-UX-906 app-start caller of `book_at_start` and synthetic daily view payload tests.
//!
//! No live network calls, no real passkeys, no real messages.

use reeve_control::app_start::{
    build_synthetic_daily_payload, start_and_build_synthetic_day, start_from_file, start_from_text,
    SyntheticDayMode,
};
use reeve_control::daily_view::check_view;
use reeve_control::global_pause::PasskeyRecord;
use reeve_control::limits::Level;
use reeve_control::role::Role;
use reeve_control::web_contract::{check_contract, WebErrorKind, WebView};
use reeve_control::workflow_scope::{ApprovedScope, ScopeBook, ScopeLimits};
use reeve_receipts::{Ledger, MemoryStore, PiiScanner};
use reeve_verify::Lang;
use reeve_workflow::copy::contains_jargon;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const NOW: u64 = 1_800_000_000;
const VERSION: &str = "1111111111111111111111111111111111111111111111111111111111111111";

fn temp_file(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!("reeve-app-start-{name}-{nanos}.json"))
}

fn valid_scope_json() -> String {
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let scanner = PiiScanner::new(["Ani Contoh"]);
    let mut book = ScopeBook::new();
    let scope = ApprovedScope::new(
        "rent-reminders",
        "rent reminders",
        VERSION,
        &["read", "draft", "send"],
        &["whatsapp"],
        &["K01"],
        ScopeLimits {
            max_messages: 5,
            max_amount: 0,
            max_level: Level::Ask,
        },
    );
    book.approve(
        &mut ledger,
        &scanner,
        Some(NOW),
        Role::Owner,
        Some(PasskeyRecord {
            credential_id: "cred-fake-1",
        }),
        scope,
    )
    .unwrap();
    book.saved_text()
}

#[test]
fn app_start_restores_missing_valid_and_corrupt_scope_files_fail_closed() {
    // 1. Missing file (first start): empty book, no warning.
    let missing = temp_file("missing");
    let first = start_from_file(Some(&missing));
    assert!(first.book.is_empty());
    assert!(!first.failed_closed());
    assert_eq!(first.unreadable_notice(Lang::English), None);

    // 2. Valid saved scopes file: restored via book_at_start.
    let valid = temp_file("valid");
    fs::write(&valid, valid_scope_json()).unwrap();
    let restored = start_from_file(Some(&valid));
    assert_eq!(restored.scopes_restored, 1);
    assert!(!restored.failed_closed());
    assert!(restored.book.scope_for("rent-reminders").is_some());
    let _ = fs::remove_file(&valid);

    // 3. Corrupt JSON file: fails closed (empty book + plain EN/ID owner notice).
    let corrupt = temp_file("corrupt");
    fs::write(&corrupt, "{not valid scopes").unwrap();
    let bad = start_from_file(Some(&corrupt));
    assert!(bad.book.is_empty());
    assert!(bad.failed_closed());
    for lang in [Lang::English, Lang::Indonesian] {
        let msg = bad
            .unreadable_notice(lang)
            .expect("corrupt file shows plain owner warning");
        assert!(!msg.is_empty());
        assert_eq!(contains_jargon(msg), None, "{msg}");
    }
    let _ = fs::remove_file(&corrupt);

    // 4. Duplicate scope ids in saved text: fails closed (never partial).
    let one = valid_scope_json();
    let dup_text = format!(
        "[{},{}]",
        one.trim_start_matches('[').trim_end_matches(']'),
        one.trim_start_matches('[').trim_end_matches(']')
    );
    let dup = start_from_text(Some(&dup_text));
    assert!(dup.book.is_empty());
    assert!(dup.failed_closed());
}

#[test]
fn app_start_builds_valid_bilingual_non_pwa_daily_view_payloads() {
    let valid = temp_file("payload");
    fs::write(&valid, valid_scope_json()).unwrap();

    for lang in [Lang::English, Lang::Indonesian] {
        for mode in [
            SyntheticDayMode::BusyDay,
            SyntheticDayMode::QuietDay,
            SyntheticDayMode::MoneyUnavailable,
        ] {
            let payload = start_and_build_synthetic_day(Some(&valid), lang, mode);
            assert_eq!(payload.scopes_restored, 1);
            assert_eq!(payload.scope_warning, None);
            assert!(check_contract(&payload.view).is_empty());
            match &payload.view {
                WebView::Ready(ready) => {
                    assert!(!ready.installable_pwa);
                    assert!(check_view(&ready.data).is_empty());
                    if mode == SyntheticDayMode::QuietDay {
                        assert!(ready.data.decisions.is_empty());
                        assert!(ready.data.attention.is_empty());
                        assert!(ready.data.activity.is_empty());
                    } else {
                        assert_eq!(ready.data.decisions.len(), 1);
                        assert_eq!(ready.data.attention.len(), 2);
                        assert_eq!(ready.data.activity.len(), 2);
                    }
                    if mode == SyntheticDayMode::MoneyUnavailable {
                        assert!(!ready.data.money_line.contains("Rp0"));
                    }
                }
                other => panic!("expected Ready, got {other:?}"),
            }
        }
    }
    let _ = fs::remove_file(&valid);

    // Cross-owner or no-owner states fail closed through web_contract.
    let start = start_from_text(None);
    let no_owner = build_synthetic_daily_payload(&start, Lang::English, SyntheticDayMode::NoOwner);
    assert!(matches!(
        no_owner.view,
        WebView::Error(ref e) if e.kind == WebErrorKind::SessionExpired && !e.can_approve
    ));
    let other_owner =
        build_synthetic_daily_payload(&start, Lang::Indonesian, SyntheticDayMode::OtherOwner);
    assert!(matches!(
        other_owner.view,
        WebView::Error(ref e) if e.kind == WebErrorKind::OtherOwner && !e.can_approve
    ));
}

/// Every "Proof" link of the view has its facts, and none claims a check the app did not make.
#[test]
fn every_linked_receipt_has_facts_and_a_refused_view_has_none() {
    let start = start_from_text(None);
    for (lang, when, what) in [
        (
            Lang::English,
            "Monday 21 Dec 2026, 08:00 WIB",
            "reminded 3 tenants",
        ),
        (
            Lang::Indonesian,
            "Senin 21 Des 2026, 08:00 WIB",
            "mengingatkan 3 penyewa",
        ),
    ] {
        let day = build_synthetic_daily_payload(&start, lang, SyntheticDayMode::BusyDay);
        let WebView::Ready(ready) = &day.view else {
            panic!("expected Ready, got {:?}", day.view);
        };
        let links: Vec<&str> = ready
            .data
            .activity
            .iter()
            .map(|a| a.receipt_link.as_str())
            .chain(
                ready
                    .data
                    .attention
                    .iter()
                    .filter_map(|a| a.receipt_link.as_deref()),
            )
            .collect();
        assert_eq!(links.len(), 3);
        for link in &links {
            let fact = day.proofs.iter().find(|p| p.receipt_link == *link);
            let fact = fact.unwrap_or_else(|| panic!("no facts for {link}"));
            assert!(!fact.checked, "the synthetic receipts are in no ledger");
            assert!(fact
                .when
                .contains(&fact.short_when[fact.short_when.len() - 5..]));
            assert!(!fact.what.starts_with(&fact.short_when), "{}", fact.what);
        }
        let sent = &day.proofs[0];
        assert_eq!(sent.when, when);
        assert!(sent.what.starts_with(what), "{}", sent.what);
    }
    for mode in [SyntheticDayMode::NoOwner, SyntheticDayMode::OtherOwner] {
        let refused = build_synthetic_daily_payload(&start, Lang::English, mode);
        assert!(refused.proofs.is_empty());
    }
}
