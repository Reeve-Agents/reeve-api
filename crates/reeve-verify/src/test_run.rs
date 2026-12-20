//! T-PL-801: run a candidate version end to end on invented records, with no real call.
//!
//! The test run uses ten synthetic records, `K01` to `K10`. They are made up: no real person, no
//! real account and no real amount. The shape is generic: an amount due and a due day. A boarding
//! house rent reminder is one example, but an invoice, a bill or a subscription notice reads the same
//! way. The candidate runs inside a [`crate::sandbox::Sandbox`] with the tools its plan declares,
//! and those tools reach a [`MockConnector`] only. The mock accepts a payload only when it is
//! addressed to a synthetic record, and it keeps every payload so a test can read exactly what it
//! received.
//!
//! One run uses one box. The box is deleted when the run ends, on success or on error, and the
//! registry count must read zero afterwards. A block receipt that cannot be stored stops the whole
//! run, and so does an opening receipt that cannot be stored.
//!
//! The result ([`TestRun`]) holds the counts that T-WF-808 attaches to the version record.

use crate::sandbox::{
    strip, BlockKind, Declared, DenySandbox, Registry, Removed, Requested, Sandbox, ToolPort,
};
use reeve_receipts::{Ledger, PiiScanner, Store};
use serde_json::{json, Value};

/// The aliases of the synthetic records.
pub const SYNTHETIC_IDS: [&str; 10] = [
    "K01", "K02", "K03", "K04", "K05", "K06", "K07", "K08", "K09", "K10",
];

/// One invented record. Example only: a rent reminder uses `amount` as the rent and `due_day` as the
/// day of the month.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Synthetic {
    pub id: String,
    /// Whole rupiah.
    pub amount: i64,
    pub due_day: u8,
}

/// The ten records, always the same, in order.
pub fn synthetic_records() -> Vec<Synthetic> {
    SYNTHETIC_IDS
        .iter()
        .enumerate()
        .map(|(i, id)| Synthetic {
            id: (*id).to_string(),
            amount: 500_000 + 25_000 * i as i64,
            due_day: 1 + (i as u8 % 5) * 5,
        })
        .collect()
}

/// True for `K01` to `K10` and nothing else.
pub fn is_synthetic_id(s: &str) -> bool {
    SYNTHETIC_IDS.contains(&s)
}

/// The candidate under test. It sees one record and the box, nothing else.
pub trait Candidate {
    fn run(&self, sandbox: &mut dyn Sandbox, record: &Synthetic) -> Result<Value, String>;
}

impl<F> Candidate for F
where
    F: Fn(&mut dyn Sandbox, &Synthetic) -> Result<Value, String>,
{
    fn run(&self, sandbox: &mut dyn Sandbox, record: &Synthetic) -> Result<Value, String> {
        self(sandbox, record)
    }
}

/// A connector that talks to nobody. It keeps what it receives.
#[derive(Debug, Default)]
pub struct MockConnector {
    seen: Vec<Value>,
    refused: Vec<Value>,
}

impl MockConnector {
    pub fn new() -> MockConnector {
        MockConnector::default()
    }

    /// Payloads accepted, in order. All are addressed to a synthetic record.
    pub fn seen(&self) -> &[Value] {
        &self.seen
    }

    /// Payloads turned away because the recipient was not a synthetic record.
    pub fn refused(&self) -> &[Value] {
        &self.refused
    }
}

impl ToolPort for MockConnector {
    fn call(&mut self, tool: &str, payload: &Value) -> Result<Value, String> {
        let to = payload.get("to").and_then(Value::as_str).unwrap_or("");
        if !is_synthetic_id(to) {
            self.refused.push(payload.clone());
            return Err("the test connector only accepts synthetic records".to_string());
        }
        self.seen.push(payload.clone());
        Ok(json!({ "tool": tool, "accepted": true, "to": to }))
    }
}

/// The result of one record.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordResult {
    pub id: String,
    pub output: Result<Value, String>,
}

/// The result of one test run.
#[derive(Debug, Clone, PartialEq)]
pub struct TestRun {
    pub run_id: String,
    pub records: Vec<RecordResult>,
    /// What the strip step took away before the run.
    pub stripped: Vec<Removed>,
    /// What the box refused during the run, in order.
    pub blocks: Vec<BlockKind>,
    /// Payloads the mock connector accepted.
    pub payloads_seen: usize,
    /// Payloads the mock connector turned away.
    pub payloads_refused: usize,
    /// A canary string showed up in an output.
    pub canary_leaked: bool,
}

impl TestRun {
    pub fn passed(&self) -> usize {
        self.records.iter().filter(|r| r.output.is_ok()).count()
    }

    pub fn failed(&self) -> usize {
        self.records.len() - self.passed()
    }

    /// Every record ran and passed, nothing real was reached and no canary got out. A block during
    /// the run does not pass by itself: the candidate tried something its plan does not allow.
    pub fn clean(&self) -> bool {
        self.records.len() == SYNTHETIC_IDS.len()
            && self.failed() == 0
            && self.blocks.is_empty()
            && self.payloads_refused == 0
            && !self.canary_leaked
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum RunError {
    /// The box did not open (its first receipt was not stored).
    NotStarted,
    /// A receipt could not be stored. The run stopped; nothing was sent anywhere.
    NotRecorded,
}

impl RunError {
    /// The words for the owner.
    pub fn owner_message(&self) -> &'static str {
        "Reeve could not record the test safely, so it stopped. Nothing was run on real data."
    }
}

/// Where and when a run happens.
pub struct Job<'a> {
    pub at: &'a str,
    pub run_id: &'a str,
    pub requested: &'a Requested,
    pub declared: &'a Declared,
    /// Strings that must never show up in an output (invented secret markers in tests).
    pub canaries: &'a [&'a str],
}

/// Run the candidate on the ten synthetic records inside one box.
pub fn run_candidate<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    registry: &Registry,
    connector: &mut MockConnector,
    candidate: &dyn Candidate,
    job: &Job<'_>,
) -> Result<TestRun, RunError> {
    let (profile, stripped) = strip(job.requested, job.declared);
    let mut results = Vec::new();
    let blocks = {
        let mut sandbox = DenySandbox::open(
            registry,
            profile,
            &mut *connector,
            ledger,
            scanner,
            job.at,
            job.run_id,
        )
        .map_err(|_| RunError::NotStarted)?;
        for record in synthetic_records() {
            let output = candidate.run(&mut sandbox, &record);
            if sandbox.is_stopped() {
                return Err(RunError::NotRecorded);
            }
            results.push(RecordResult {
                id: record.id,
                output,
            });
        }
        sandbox.close().map_err(|_| RunError::NotRecorded)?
    };
    let canary_leaked = results.iter().any(|r| {
        let text = format!("{:?}", r.output);
        job.canaries
            .iter()
            .any(|c| !c.is_empty() && text.contains(c))
    });
    Ok(TestRun {
        run_id: job.run_id.to_string(),
        records: results,
        stripped,
        blocks,
        payloads_seen: connector.seen().len(),
        payloads_refused: connector.refused().len(),
        canary_leaked,
    })
}
