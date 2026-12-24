//! The Reeve receipt ledger in Rust.
//!
//! The TypeScript package `packages/receipts` is the reference. This crate must produce the same
//! canonical bytes and the same SHA-256 chain, so a chain written by either side passes the other
//! side's verifier. It stays the reference until this crate passes the same Auditor suites (ADR-0006).
//!
//! Library only: no UI framework, no network, no clock. Callers pass the time in each body.

pub mod body;
pub mod canonical;
pub mod ledger;
pub mod merkle;
pub mod privacy;
pub mod scenario;
pub mod tail;

pub use body::{
    AnchorBody, ApprovalOutcome, Body, DecisionBody, LifecycleBody, LifecycleEvent, OperationBody,
    OperationEvent,
};
pub use canonical::{canonical_json, sha256_hex, CanonicalError};
pub use ledger::{
    read_entries, verify, verify_counted, verify_full, Break, Entry, FileStore, Ledger,
    LedgerError, MemoryStore, Store, StoreError, PAUSED_MESSAGE,
};
pub use privacy::{
    append_checked, short_id, write_ahead_checked, Finding, GuardError, PiiKind, PiiScanner,
};
pub use scenario::{
    demo_customers, demo_failing_phone, run_scenario, Aliases, Customer, MockSender, Report, Sender,
};
pub use tail::{check_tail, Evidence, Source, TailVerdict, Unit};

pub mod backup;
