//! Runnable Reeve (INC-4R): one program on one computer.
//!
//! The rules live in the other crates. This one holds what joins them: the workspace folder, the
//! clock, the owner code, the web door and the mock chat. The plan is
//! `docs/06-design/delivery/INC-4R-plan.md`.

pub mod api;
pub mod chat;
pub mod examples;
pub mod owner_code;
pub mod plan;
pub mod plan_check;
pub mod proposer;
pub mod screens;
pub mod web;
pub mod words;
pub mod workspace;
