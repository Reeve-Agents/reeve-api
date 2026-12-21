//! Shared test helper for the scoped sweep (T-CT-014, BR-031).
//!
//! Production sends only through `dispatch_due_in_scope`. The sweep tests in this folder are about
//! other rules (the undo window, crashes, unknown answers, the pause), so they need an approved
//! scope that simply covers what they staged. [`sweep_in_covering_scope`] builds that scope from
//! the outbox, has the (fake) owner approve it once in the ledger, and runs the scoped sweep.
//! Every value is invented. The mock passkey is a fake name, never a real credential.
#![allow(dead_code)]

use reeve_control::dispatch::{dispatch_due_in_scope, Connector, DispatchError, DispatchReport};
use reeve_control::global_pause::PasskeyRecord;
use reeve_control::limits::Level;
use reeve_control::outbox::{class_name, Outbox};
use reeve_control::role::Role;
use reeve_control::workflow_scope::{ApprovedScope, ScopeBook, ScopeLimits};
use reeve_receipts::{Ledger, PiiScanner, Store};
use std::collections::BTreeMap;

const FAKE_PASSKEY: PasskeyRecord<'static> = PasskeyRecord {
    credential_id: "cred-fake-1",
};

/// One scope per workflow, wide enough for every message now in the outbox.
pub fn covering_scopes(outbox: &Outbox, channel: &str) -> Vec<ApprovedScope> {
    let mut by_workflow: BTreeMap<String, ApprovedScope> = BTreeMap::new();
    for item in outbox.items() {
        let p = &item.parts;
        let scope = by_workflow.entry(p.workflow_id.clone()).or_insert_with(|| {
            ApprovedScope::new(
                &p.workflow_id,
                "test messages",
                &p.version_hash,
                &[],
                &[channel],
                &[],
                ScopeLimits {
                    max_messages: u32::MAX,
                    max_amount: 0,
                    max_level: Level::Do,
                },
            )
        });
        scope.steps.insert(class_name(p.action_class).to_string());
        scope.recipients.insert(p.tenant_alias.clone());
    }
    by_workflow.into_values().collect()
}

fn approved_in_ledger<S: Store>(ledger: &Ledger<S>, scope: &ApprovedScope) -> bool {
    let hash = scope.hash();
    ledger.store().entries().is_ok_and(|entries| {
        entries.iter().any(|e| {
            let f = e.fields();
            f.get("kind").and_then(|v| v.as_str()) == Some("approval")
                && f.get("receipt_hash").and_then(|v| v.as_str()) == Some(hash.as_str())
        })
    })
}

/// Fill a book with the covering scopes. An approval already in the ledger is only loaded; a new
/// one is written once. If the approval cannot be written, the scope stays out of the book and
/// the sweep holds the item as not approved (fail closed).
pub fn covering_book<S: Store>(
    outbox: &Outbox,
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    channel: &str,
) -> ScopeBook {
    let mut book = ScopeBook::new();
    // With no clock nothing is approved and the sweep itself reports the missing clock.
    if now.is_none() {
        return book;
    }
    for scope in covering_scopes(outbox, channel) {
        if approved_in_ledger(ledger, &scope) {
            book.load(scope);
        } else {
            let _ = book.approve(ledger, scanner, now, Role::Owner, Some(FAKE_PASSKEY), scope);
        }
    }
    book
}

/// The scoped sweep, with an approved scope that covers the whole outbox. The owner's approval is
/// written once per distinct scope. A test that breaks the store on purpose calls
/// [`covering_book`] first, while the store still works.
pub fn sweep_in_covering_scope<S: Store, C: Connector>(
    outbox: &mut Outbox,
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    connector: &mut C,
) -> Result<DispatchReport, DispatchError> {
    let mut book = covering_book(outbox, ledger, scanner, now, connector.channel());
    dispatch_due_in_scope(outbox, ledger, scanner, now, connector, &mut book)
}
