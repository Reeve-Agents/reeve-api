//! T-WF-808: test and simulation results kept with a candidate version.
//!
//! Before a version is frozen, the results of running that exact version are attached to it: how
//! many tests ran and how many passed, what the simulation did, and when. [`Attachments::check`]
//! answers one question: may a version with these results be frozen? Missing results, a test or
//! simulation that never ran, any failure, a result for a different bundle, and a missing time all
//! say no.
//!
//! The attachments are stored beside the version hash, not inside the hashed bundle: a result is
//! about the bundle, so it cannot be part of it. Each attachment carries the hash of the bundle it
//! ran against, and a result for another bundle is refused.
//!
//! This module only holds and checks the numbers. Producing them is the test runner's job
//! (T-PL-801); nothing here runs a candidate.

use serde::{Deserialize, Serialize};
use std::fmt;

/// Longest simulation note, in characters. A note is one plain sentence, not a log.
pub const MAX_NOTE: usize = 200;

/// What the tests found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestSummary {
    pub total: u32,
    pub passed: u32,
    pub failed: u32,
}

/// What the simulation found. A simulation is a dry run on synthetic records with nothing sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimulationSummary {
    pub runs: u32,
    pub passed: u32,
    pub failed: u32,
    /// One plain sentence, for example "10 invented records, 0 messages sent".
    pub note: String,
}

/// The results of running one exact version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attachments {
    /// Hash of the bundle these results are about ([`crate::Bundle::hash`]).
    pub bundle_hash: String,
    pub tests: TestSummary,
    pub simulation: SimulationSummary,
    /// When the results were taken, as `YYYY-MM-DDTHH:MM:SS.mmmZ`.
    pub at: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttachmentError {
    /// No results are attached.
    Missing,
    /// No test ran.
    NoTests,
    /// `failed` tests did not pass.
    TestsFailed(u32),
    /// The simulation never ran.
    NoSimulation,
    /// `failed` simulation runs did not pass.
    SimulationFailed(u32),
    /// The counts do not add up.
    Inconsistent,
    /// The time is missing or not in the expected form.
    BadTime,
    /// The note is empty or too long.
    BadNote,
    /// The results are about another bundle.
    WrongBundle,
}

impl AttachmentError {
    /// The words for the owner.
    pub fn owner_message(&self) -> String {
        match self {
            AttachmentError::Missing => {
                "This version has no test results yet. Run the checks first.".to_string()
            }
            AttachmentError::NoTests | AttachmentError::NoSimulation => {
                "The checks did not run for this version. Run them before locking it.".to_string()
            }
            AttachmentError::TestsFailed(n) => {
                format!("{n} check(s) failed for this version. Fix them before locking it.")
            }
            AttachmentError::SimulationFailed(n) => {
                format!("{n} practice run(s) failed for this version. Fix them before locking it.")
            }
            AttachmentError::Inconsistent | AttachmentError::BadTime | AttachmentError::BadNote => {
                "The test results for this version are incomplete. Run the checks again."
                    .to_string()
            }
            AttachmentError::WrongBundle => {
                "These test results belong to an older version. Run the checks again.".to_string()
            }
        }
    }
}

impl fmt::Display for AttachmentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AttachmentError::Missing => write!(f, "no test attachments"),
            AttachmentError::NoTests => write!(f, "no test ran"),
            AttachmentError::TestsFailed(n) => write!(f, "{n} test(s) failed"),
            AttachmentError::NoSimulation => write!(f, "no simulation ran"),
            AttachmentError::SimulationFailed(n) => write!(f, "{n} simulation run(s) failed"),
            AttachmentError::Inconsistent => write!(f, "counts do not add up"),
            AttachmentError::BadTime => write!(f, "timestamp missing or malformed"),
            AttachmentError::BadNote => write!(f, "simulation note empty or too long"),
            AttachmentError::WrongBundle => write!(f, "attachments are for another bundle"),
        }
    }
}

impl std::error::Error for AttachmentError {}

impl Attachments {
    /// Passing results for a bundle, for a caller that has already checked its own numbers.
    pub fn new(
        bundle_hash: &str,
        tests: TestSummary,
        simulation: SimulationSummary,
        at: &str,
    ) -> Attachments {
        Attachments {
            bundle_hash: bundle_hash.to_string(),
            tests,
            simulation,
            at: at.to_string(),
        }
    }

    /// May a version with these results be frozen? `bundle_hash` is the hash of the bundle about to
    /// be frozen. The first problem found is returned.
    pub fn check(&self, bundle_hash: &str) -> Result<(), AttachmentError> {
        if self.bundle_hash != bundle_hash {
            return Err(AttachmentError::WrongBundle);
        }
        let t = &self.tests;
        if t.total == 0 {
            return Err(AttachmentError::NoTests);
        }
        if t.passed.checked_add(t.failed) != Some(t.total) {
            return Err(AttachmentError::Inconsistent);
        }
        if t.failed > 0 {
            return Err(AttachmentError::TestsFailed(t.failed));
        }
        let s = &self.simulation;
        if s.runs == 0 {
            return Err(AttachmentError::NoSimulation);
        }
        if s.passed.checked_add(s.failed) != Some(s.runs) {
            return Err(AttachmentError::Inconsistent);
        }
        if s.failed > 0 {
            return Err(AttachmentError::SimulationFailed(s.failed));
        }
        if s.note.trim().is_empty() || s.note.chars().count() > MAX_NOTE {
            return Err(AttachmentError::BadNote);
        }
        if !is_time(&self.at) {
            return Err(AttachmentError::BadTime);
        }
        Ok(())
    }
}

/// `YYYY-MM-DDTHH:MM:SS.mmmZ`, digits where digits belong. A shape check, not a calendar check.
fn is_time(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 24 {
        return false;
    }
    b.iter().enumerate().all(|(i, c)| match i {
        4 | 7 => *c == b'-',
        10 => *c == b'T',
        13 | 16 => *c == b':',
        19 => *c == b'.',
        23 => *c == b'Z',
        _ => c.is_ascii_digit(),
    })
}
