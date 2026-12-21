//! Builder helpers that must never need a model (BR-004).
//!
//! - [`gaps`]: finds what an owner request still leaves open and ranks it by business impact.
//! - [`codegen`]: dates, unpaid filter and rupiah totals in plain Rust, plus optional wording.
//! - [`candidate`]: compiles the confirmed recipes 1 to 1 into one pure Rust candidate that decides who gets a reminder (T-AG-807), and drafts late fee lines and notices from confirmed fee and notice rules (T-AG-850), with generated test cases and one frozen bundle for all three (T-AG-851).
//! - [`tests_gen`]: writes a firing and a non-firing test for every rule and blocks packaging when a rule has only one side.
//! - [`context`]: attaches the owner's declared pack and mock connectors to a saved request.
//! - [`lessons`]: the owner's reason for declining a version reaches the next draft, and every blocked message becomes a saved test and a count (T-AG-812, T-AG-814).
//! - [`repair`]: a failed message is rewritten once from the broken rules and checked from scratch, then held for the owner as a card (T-AG-813, T-CT-807).
//! - [`build_budget`]: build work shares the owner's monthly model budget: warn at 80%, stop at 100%, never start on missing data (T-AG-924).
//! - [`goal_draft`]: starts empty and proposes a goal and limits from the owner's own words, for many kinds of business, without activating anything (T-AG-920).
//! - [`goal_question`]: asks the owner one plain question, and only when their words fit two or more kinds of job equally (T-AG-921).
//! - [`goal`]: restates the goal and limits for the owner and locks them as the build target on the owner's yes (T-AG-805).

pub mod candidate;
pub mod codegen;
pub mod context;
pub mod gaps;
pub mod goal;
pub mod goal_draft;
pub mod goal_question;
pub mod lessons;
pub mod repair;
pub mod sources;
pub mod tests_gen;

pub mod build_budget;
pub mod cost_router;
pub mod spend_gate;
