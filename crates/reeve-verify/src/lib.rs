//! Verification helpers for INC-1a (W1-S1: T-VF-800, T-VF-802, T-VF-817).
//!
//! Plain code only: no model call, no network, no clock. Each check answers yes or no, so a test can
//! plant a bad input and prove it was caught.
//!
//! - [`sanitize`]: outside text is data, never an order (T-VF-800); the Auditor never sees the
//!   Builder's notes (T-VF-802).
//! - [`validator`]: the fixed draft rules (tone, claims, prices, links, AI label, length, personal
//!   data) as plain code (T-VF-816, BR-012).
//! - [`pseudonym`]: real names, phones and rooms become aliases before a model call, and a canary
//!   blocks any leak on the way out (T-VF-817, BR-014).

pub mod pseudonym;
pub mod sanitize;
pub mod validator;

pub use pseudonym::{Kind, Leak, Pseudonymizer};
pub use sanitize::{
    check_auditor_payload, strip_builder_notes, tag_untrusted, Pattern, PayloadError, Tagged,
};
