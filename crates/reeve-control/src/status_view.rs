//! Safe status data for an owner screen. No connector text is copied into the output.
//! Facts are caller supplied; this module does not monitor services or collect costs.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunOutcome {
    Healthy,
    Failed,
    Stalled,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Checkpoint {
    Ready,
    Uncertain,
    Failed,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lease {
    Available,
    HeldElsewhere,
    Unknown,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Healthy,
    Degraded,
    Paused,
    Failing,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    Paused,
    RunFailed,
    RunStalled,
    CheckpointFailed,
    CheckpointUncertain,
    LeaseHeld,
    LeaseUnknown,
    ConnectorFailed,
}

pub struct Facts<'a> {
    pub paused: bool,
    pub runs: &'a [RunOutcome],
    pub checkpoint: Checkpoint,
    pub lease: Lease,
    /// Untrusted text is accepted only to report that a connector failed, never copied or parsed.
    pub connector_error: Option<&'a str>,
    /// Numeric aggregate from a trusted caller; unknown is not zero.
    pub cost_minor: Option<u64>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    pub state: State,
    pub reasons: Vec<Reason>,
    pub cost_minor: Option<u64>,
}
impl State {
    pub fn lines(self) -> (&'static str, &'static str) {
        match self {
            Self::Healthy => ("Work is running normally.", "Pekerjaan berjalan normal."),
            Self::Degraded => (
                "Some work needs attention.",
                "Sebagian pekerjaan perlu diperiksa.",
            ),
            Self::Paused => ("Work is paused.", "Pekerjaan sedang dijeda."),
            Self::Failing => (
                "Some work could not finish.",
                "Sebagian pekerjaan tidak dapat selesai.",
            ),
        }
    }
}
impl Reason {
    pub fn lines(self) -> (&'static str, &'static str) {
        match self {
            Self::Paused => ("Work was paused.", "Pekerjaan dijeda."),
            Self::RunFailed => (
                "A task could not finish.",
                "Sebuah tugas tidak dapat selesai.",
            ),
            Self::RunStalled => (
                "A task is taking longer than expected.",
                "Sebuah tugas memerlukan waktu lebih lama dari perkiraan.",
            ),
            Self::CheckpointFailed => (
                "Saved progress is unavailable.",
                "Kemajuan yang disimpan tidak tersedia.",
            ),
            Self::CheckpointUncertain => (
                "Saved progress needs review.",
                "Kemajuan yang disimpan perlu diperiksa.",
            ),
            Self::LeaseHeld => (
                "Another worker is handling this work.",
                "Pekerjaan ini sedang ditangani pekerja lain.",
            ),
            Self::LeaseUnknown => (
                "Work availability could not be confirmed.",
                "Ketersediaan pekerjaan belum dapat dipastikan.",
            ),
            Self::ConnectorFailed => (
                "A connected service could not complete a request.",
                "Layanan yang terhubung tidak dapat menyelesaikan permintaan.",
            ),
        }
    }
}
/// Stable reason order is independent of input run order. Pause takes priority in the headline;
/// underlying failures remain visible in the reason list.
pub fn build(f: Facts<'_>) -> Status {
    let mut reasons = std::collections::BTreeSet::new();
    if f.paused {
        reasons.insert(Reason::Paused);
    }
    for run in f.runs {
        match run {
            RunOutcome::Healthy => {}
            RunOutcome::Failed => {
                reasons.insert(Reason::RunFailed);
            }
            RunOutcome::Stalled => {
                reasons.insert(Reason::RunStalled);
            }
        }
    }
    match f.checkpoint {
        Checkpoint::Ready => {}
        Checkpoint::Failed => {
            reasons.insert(Reason::CheckpointFailed);
        }
        Checkpoint::Uncertain => {
            reasons.insert(Reason::CheckpointUncertain);
        }
    }
    match f.lease {
        Lease::Available => {}
        Lease::HeldElsewhere => {
            reasons.insert(Reason::LeaseHeld);
        }
        Lease::Unknown => {
            reasons.insert(Reason::LeaseUnknown);
        }
    }
    if f.connector_error.is_some() {
        reasons.insert(Reason::ConnectorFailed);
    }
    let failing = reasons.contains(&Reason::RunFailed)
        || reasons.contains(&Reason::CheckpointFailed)
        || reasons.contains(&Reason::ConnectorFailed);
    let state = if f.paused {
        State::Paused
    } else if failing {
        State::Failing
    } else if !reasons.is_empty() {
        State::Degraded
    } else {
        State::Healthy
    };
    Status {
        state,
        reasons: reasons.into_iter().collect(),
        cost_minor: f.cost_minor,
    }
}
