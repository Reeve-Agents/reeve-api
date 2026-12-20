//! A conservative restart decision for a single action.
//!
//! The caller owns durable, atomic storage and must persist each transition before acting.
//! An interrupted action is held for review, because its external outcome is unknown.

/// Persisted state for one action within a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum State {
    Ready,
    Started,
    Completed,
}

/// The next safe step after loading a checkpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    Start,
    HoldForReview,
    Continue,
}

/// A started action cannot be repeated automatically, even after a restart.
pub fn next(state: State) -> Next {
    match state {
        State::Ready => Next::Start,
        State::Started => Next::HoldForReview,
        State::Completed => Next::Continue,
    }
}

/// A storage adapter must make this compare-and-set durable before returning success.
pub trait Checkpoints {
    type Error;
    fn load(&self, run: &str, action: &str) -> Result<State, Self::Error>;
    fn compare_and_set(
        &mut self,
        run: &str,
        action: &str,
        expected: State,
        replacement: State,
    ) -> Result<bool, Self::Error>;
}

/// Reserve once before an action. An error or a lost race never grants permission.
pub fn reserve<S: Checkpoints>(store: &mut S, run: &str, action: &str) -> Result<bool, S::Error> {
    store.compare_and_set(run, action, State::Ready, State::Started)
}

/// Record a confirmed completion; the caller must stop if this cannot be saved.
pub fn complete<S: Checkpoints>(store: &mut S, run: &str, action: &str) -> Result<bool, S::Error> {
    store.compare_and_set(run, action, State::Started, State::Completed)
}

/// Execute only after a successful reservation; uncertainty is held on restart.
pub fn run_once<S: Checkpoints>(
    store: &mut S,
    run: &str,
    action: &str,
    execute: impl FnOnce() -> bool,
) -> Result<Next, S::Error> {
    let state = store.load(run, action)?;
    if state != State::Ready {
        return Ok(next(state));
    }
    if !reserve(store, run, action)? {
        return store.load(run, action).map(next);
    }
    if execute() && complete(store, run, action)? {
        Ok(Next::Continue)
    } else {
        Ok(Next::HoldForReview)
    }
}
