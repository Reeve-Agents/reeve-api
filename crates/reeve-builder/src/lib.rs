//! Builder helpers that must never need a model (BR-004).
//!
//! - [`gaps`]: finds what an owner request still leaves open and ranks it by business impact.
//! - [`codegen`]: dates, unpaid filter and rupiah totals in plain Rust, plus optional wording.
//! - [`tests_gen`]: writes a firing and a non-firing test for every rule and blocks packaging when a rule has only one side.

pub mod codegen;
pub mod gaps;
pub mod tests_gen;
