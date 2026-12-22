//! One test for "does a restart change anything?".
//!
//! [`check_restarts`] runs a list of steps once without a restart, once with a restart after each
//! step, and once with a restart after every step. It compares what people can observe: messages
//! that leave, cards the owner sees, answers they get. Any difference fails, unless the caller
//! lists it as [`Accepted`] with a reason.
//!
//! A module joins with three small functions: build the world from what is saved (`new` and
//! `restarted`), do one step, and show what is open. See `restart_modules.txt` for who has joined.

use std::fmt::Debug;

/// What a restart test needs from a module.
pub trait RestartWorld: Sized {
    type Step: Debug;
    /// The world before the first step.
    fn new() -> Self;
    /// The same world after the program stopped and started: only what is saved is still there.
    fn restarted(self) -> Self;
    /// Do one step. Returns what people saw because of it. A time comes with the step.
    fn step(&mut self, step: &Self::Step) -> Vec<String>;
    /// What is open and visible now, such as a card that waits for an answer.
    fn open(&self) -> Vec<String>;
}

/// A difference that is fine, and why.
pub struct Accepted {
    /// What people observe at that step without a restart, as the failure message prints it.
    pub normally: &'static str,
    /// What they observe instead after a restart.
    pub after_restart: &'static str,
    pub because: &'static str,
}

/// What people observed at each step: what came out, then what was open right after it (and after
/// the restart, when there was one).
fn observe<W: RestartWorld>(
    steps: &[W::Step],
    restart_after: impl Fn(usize) -> bool,
) -> Vec<String> {
    let mut world = W::new();
    let mut seen = Vec::new();
    for (i, step) in steps.iter().enumerate() {
        let out = world.step(step).join(", ");
        if restart_after(i) {
            world = world.restarted();
        }
        seen.push(format!("saw [{out}] open [{}]", world.open().join(", ")));
    }
    seen
}

/// Every difference a restart makes that is not accepted, and every accepted one that never came
/// up. Empty means a restart changes nothing people can observe.
pub fn restart_problems<W: RestartWorld>(steps: &[W::Step], accepted: &[Accepted]) -> Vec<String> {
    let normal = observe::<W>(steps, |_| false);
    let mut used = vec![false; accepted.len()];
    let mut problems = Vec::new();
    // `None` is a restart after every step.
    for point in (0..steps.len()).map(Some).chain([None]) {
        let seen = observe::<W>(steps, |i| point.is_none_or(|p| p == i));
        let label = match point {
            Some(p) => format!("restart after step {} ({:?})", p + 1, steps[p]),
            None => "restart after every step".to_string(),
        };
        for (i, (want, got)) in normal.iter().zip(&seen).enumerate() {
            if want == got {
                continue;
            }
            let known = accepted
                .iter()
                .position(|a| a.normally == want && a.after_restart == got);
            match known {
                Some(k) => used[k] = true,
                None => problems.push(format!(
                    "{label}: step {} ({:?})\n    normally:      {want}\n    after restart: {got}",
                    i + 1,
                    steps[i]
                )),
            }
        }
    }
    for (a, used) in accepted.iter().zip(used) {
        if !used {
            problems.push(format!("accepted but never seen: {}", a.after_restart));
        }
        if a.because.trim().is_empty() {
            problems.push(format!("accepted without a reason: {}", a.after_restart));
        }
    }
    problems
}

/// Fails when a restart at any point changes what people observe.
pub fn check_restarts<W: RestartWorld>(steps: &[W::Step], accepted: &[Accepted]) {
    let problems = restart_problems::<W>(steps, accepted);
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}
