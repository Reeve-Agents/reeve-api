//! Reeve API domain modules in Rust (ADR-0006).
//!
//! Library only: no network, no clock. Callers pass the time in, so every result is reproducible.

pub mod passkey;
pub mod requests;

pub mod workspace_store;
