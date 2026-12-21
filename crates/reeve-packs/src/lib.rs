//! Seeded packs for INC-1a (W1-S7: T-DP-800, T-DP-801).
//!
//! A pack is the set of nouns, sample records and audit checks for one kind of business. The first
//! pack is the boarding house, because its rent reminder is the INC-1 test case. The rules inside
//! (due date, amount, who is billed, send time, how many sends) are the same for any recurring
//! bill; rent is only the first labelled example.
//!
//! Everything is plain code: no model call, no network and no clock. Each check answers yes or no,
//! so a test can plant a wrong draft and prove it was blocked.
//!
//! [`finance`] models bills, reminders, late fees, refunds and instalments as synthetic data in that
//! format (T-DP-921). Every money action is only a proposal that waits for the owner.
//!
//! [`format`] is the neutral pack format (T-DP-920): it checks the shape of any pack and installs
//! nothing, because Reeve starts empty.
//!
//! The crate has no dependency on other Reeve crates on purpose: the Builder, the Validator and the
//! Auditor can all depend on it without a cycle. All sample data is synthetic.

pub mod boarding_house;
pub mod finance;
pub mod format;
