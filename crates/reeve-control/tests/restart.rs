//! The restart helper itself (`common/restart.rs`), and the list of modules that have a restart
//! test (`restart_modules.txt`). The first two users are in `whatsapp_cloud.rs` and
//! `outbox_gate.rs`.

mod common;

use common::restart::{restart_problems, Accepted, RestartWorld};
use std::collections::BTreeSet;
use std::path::Path;

/// A toy shop: it greets a customer once. `saved` survives a restart, `memory` does not.
#[derive(Default)]
struct Toy<const SAVES: bool> {
    saved: BTreeSet<u8>,
    memory: BTreeSet<u8>,
}

impl<const SAVES: bool> RestartWorld for Toy<SAVES> {
    type Step = u8;
    fn new() -> Self {
        Toy::default()
    }
    fn restarted(self) -> Self {
        Toy {
            memory: self.saved.clone(),
            saved: self.saved,
        }
    }
    fn step(&mut self, customer: &u8) -> Vec<String> {
        if SAVES {
            self.saved.insert(*customer);
        }
        match self.memory.insert(*customer) {
            true => vec![format!("hello {customer}")],
            false => vec![],
        }
    }
    fn open(&self) -> Vec<String> {
        vec![]
    }
}

#[test]
fn the_helper_finds_what_a_restart_forgets_and_nothing_else() {
    assert_eq!(restart_problems::<Toy<true>>(&[1, 2, 1], &[]), [""; 0]);
    // Forgets: customer 1 is greeted again, whichever restart comes before the third step.
    let found = restart_problems::<Toy<false>>(&[1, 2, 1], &[]);
    assert_eq!(found.len(), 3, "{found:#?}");
    assert!(found[0].starts_with("restart after step 1 (1): step 3 (1)"));
    assert!(found[0].contains("after restart: saw [hello 1] open []"));
    assert!(found[2].starts_with("restart after every step"));
    // A restart after the last step cannot change an earlier one.
    assert!(!found.iter().any(|f| f.starts_with("restart after step 3")));
}

#[test]
fn an_accepted_difference_needs_a_reason_and_must_really_happen() {
    let again = |because| Accepted {
        normally: "saw [] open []",
        after_restart: "saw [hello 1] open []",
        because,
    };
    let steps = [1, 2, 1];
    assert!(restart_problems::<Toy<false>>(&steps, &[again("a second hello is fine")]).is_empty());
    assert_eq!(
        restart_problems::<Toy<false>>(&steps, &[again(" ")]).len(),
        1
    );
    // Nothing is lost here, so the entry is out of date.
    assert_eq!(
        restart_problems::<Toy<true>>(&steps, &[again("a second hello is fine")]).len(),
        1
    );
}

// ---- the list ----

/// Problems in the list. `read` gives a file of this crate, `None` when it is not there.
fn list_problems(list: &str, read: impl Fn(&str) -> Option<String>) -> Vec<String> {
    let mut problems = Vec::new();
    let mut listed = BTreeSet::new();
    for line in list.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (module, state) = line.split_once(':').unwrap_or((line, ""));
        let state = state.trim();
        if !listed.insert(module) {
            problems.push(format!("{module}: listed twice"));
        }
        if read(&format!("src/{module}.rs")).is_none() {
            problems.push(format!("{module}: no such module"));
        }
        if let Some(reason) = state.strip_prefix("accepted, because ") {
            if reason.trim().is_empty() {
                problems.push(format!("{module}: accepted without a reason"));
            }
        } else if let Some(proof) = state.strip_prefix("covered ") {
            let found = proof.split_once(' ').is_some_and(|(file, name)| {
                read(&format!("tests/{file}"))
                    .is_some_and(|body| body.contains(&format!("#[test]\nfn {}() {{", name.trim())))
            });
            if !found {
                problems.push(format!("{module}: no such test: {proof}"));
            }
        } else {
            problems.push(format!(
                "{module}: neither covered nor accepted with a reason"
            ));
        }
    }
    problems
}

#[test]
fn every_listed_module_has_a_restart_test_or_a_reason_why_not() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let read = |path: &str| std::fs::read_to_string(here.join(path)).ok();
    let list = include_str!("restart_modules.txt");
    assert_eq!(list_problems(list, read), [""; 0]);
    for first in ["chat_adapter: covered ", "outbox_gate: covered "] {
        assert!(list.contains(first), "{first}");
    }
}

#[test]
fn the_list_check_refuses_a_module_with_neither() {
    let read = |path: &str| match path {
        "src/a.rs" => Some(String::new()),
        "tests/a.rs" => Some("#[test]\nfn holds() {\n}\nfn helper() {}".to_string()),
        _ => None,
    };
    for good in [
        "a: covered a.rs holds",
        "a: accepted, because it holds nothing",
        "# a",
        "",
    ] {
        assert_eq!(list_problems(good, read), [""; 0], "{good}");
    }
    for bad in [
        "a",
        "a:",
        "a: later",
        "a: covered",
        "a: covered a.rs",
        "a: covered a.rs gone",
        "a: covered a.rs helper",
        "a: covered b.rs holds",
        "a: accepted",
        "a: accepted, because",
        "b: covered a.rs holds",
        "a: covered a.rs holds\na: covered a.rs holds",
    ] {
        assert_eq!(list_problems(bad, read).len(), 1, "{bad}");
    }
}
