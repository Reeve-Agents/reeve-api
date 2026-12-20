use reeve_workflow::checkpoint::{complete, next, reserve, Checkpoints, Next, State};
use std::collections::HashMap;

#[derive(Default)]
struct Fake(HashMap<(String, String), State>);
impl Checkpoints for Fake {
    type Error = ();
    fn load(&self, run: &str, action: &str) -> Result<State, ()> {
        Ok(*self
            .0
            .get(&(run.into(), action.into()))
            .unwrap_or(&State::Ready))
    }
    fn compare_and_set(
        &mut self,
        run: &str,
        action: &str,
        from: State,
        to: State,
    ) -> Result<bool, ()> {
        if self.load(run, action)? != from {
            return Ok(false);
        }
        self.0.insert((run.into(), action.into()), to);
        Ok(true)
    }
}

#[test]
fn crash_boundaries_do_not_repeat_a_started_or_completed_action() {
    let mut store = Fake::default();
    assert_eq!(next(store.load("run", "invoice").unwrap()), Next::Start);
    assert!(reserve(&mut store, "run", "invoice").unwrap());
    // A fresh reader sees the same saved state after an interrupted action.
    assert_eq!(
        next(store.load("run", "invoice").unwrap()),
        Next::HoldForReview
    );
    assert!(!reserve(&mut store, "run", "invoice").unwrap());
    assert!(complete(&mut store, "run", "invoice").unwrap());
    assert_eq!(next(store.load("run", "invoice").unwrap()), Next::Continue);
    assert!(!reserve(&mut store, "run", "invoice").unwrap());
    assert!(!complete(&mut store, "run", "invoice").unwrap());
}
