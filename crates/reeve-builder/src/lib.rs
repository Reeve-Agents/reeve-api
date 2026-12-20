//! Builder helpers that must never need a model (BR-004).
//!
//! - [`gaps`]: finds what an owner request still leaves open and ranks it by business impact.
//! - [`codegen`]: dates, unpaid filter and rupiah totals in plain Rust, plus optional wording.
//! - [`context`]: attaches the owner's declared pack and mock connectors to a saved request.

pub mod codegen;
pub mod context;
pub mod gaps;
pub mod sources;
