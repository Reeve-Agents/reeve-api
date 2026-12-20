//! Builder helpers that must never need a model (BR-004).
//!
//! - [`gaps`]: finds what an owner request still leaves open and ranks it by business impact.
//! - [`codegen`]: dates, unpaid filter and rupiah totals in plain Rust, plus optional wording.
//! - [`tests_gen`]: writes a firing and a non-firing test for every rule and blocks packaging when a rule has only one side.
//! - [`context`]: attaches the owner's declared pack and mock connectors to a saved request.
//! - [`goal`]: restates the goal and limits for the owner and locks them as the build target on the owner's yes (T-AG-805).

pub mod codegen;
pub mod context;
pub mod gaps;
pub mod goal;
pub mod sources;
pub mod tests_gen;
