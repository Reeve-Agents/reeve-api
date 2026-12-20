//! Builder helpers that must never need a model (BR-004).
//!
//! - [`gaps`]: finds what an owner request still leaves open and ranks it by business impact.
//! - [`codegen`]: dates, unpaid filter and rupiah totals in plain Rust, plus optional wording.

pub mod codegen;
pub mod gaps;
