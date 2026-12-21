//! T-WF-920 (F-WF-02, BR-031, KEP-17): a workflow graph reaches a send only through the scope gate.
//!
//! Every value is invented, every clock is a fixed fake, the channel is a name only: 0 sockets,
//! 0 real sends, no model call. The graph is a late-invoice nudge, one example; any goal fits.
//!
//! Each test name starts with `br_031` so the business-rule check can tie it to BR-031.

use reeve_control::limits::Level;
use reeve_control::role::Role;
use reeve_control::workflow_scope::{
    ApprovedScope, LimitKind, RunPlan, ScopeBook, ScopeLimits, Violation,
};
use reeve_receipts::{Ledger, MemoryStore, PiiScanner};
use reeve_verify::ledger_bridge::{append_audit, AuditResult};
use reeve_workflow::condition::{Cmp, Condition};
use reeve_workflow::graph::{Graph, GraphError, Kind, Node};
use reeve_workflow::triggers::Trigger;

const SUITE: &str = "suite-v1";
const NOW: u64 = 1_795_000_000;
const WF: &str = "late-invoice-nudge";

fn node(id: &str, kind: Kind) -> Node {
    Node {
        id: id.into(),
        kind,
    }
}

/// Read nothing, ask the owner, then send one nudge to one alias.
fn nudge(ask_first: bool) -> Graph {
    let after_check = if ask_first { "ask" } else { "send" };
    let mut nodes = vec![
        node(
            "start",
            Kind::Trigger {
                trigger: Trigger::Schedule {
                    interval_minutes: 1440,
                    minute_wib: 540,
                },
                next: "check".into(),
            },
        ),
        node(
            "check",
            Kind::Branch {
                condition: Condition::DaysSince {
                    field: "due".into(),
                    op: Cmp::Ge,
                    days: 3,
                },
                then: after_check.into(),
                otherwise: "end".into(),
            },
        ),
        node(
            "send",
            Kind::Send {
                channel: "mock".into(),
                recipient: "t-01".into(),
                ask_first,
                amount: 0,
                next: "end".into(),
            },
        ),
        node("end", Kind::End),
    ];
    if ask_first {
        nodes.push(node(
            "ask",
            Kind::Ask {
                question: "Send a nudge?".into(),
                next: "send".into(),
            },
        ));
    }
    Graph { nodes }
}

fn audited_ledger(version: &str) -> Ledger<MemoryStore> {
    let mut l = Ledger::open(MemoryStore::default()).expect("empty ledger opens");
    append_audit(
        &mut l,
        &PiiScanner::new(["Ani Contoh"]),
        &AuditResult {
            at: "2026-12-01T09:01:00.000Z",
            run_id: "run-1",
            version_hash: version,
            passed: true,
            score: 100,
            counts: Some((1, 1)),
            suite_version: Some(SUITE),
        },
    )
    .expect("audit recorded");
    l
}

fn plan_of(g: &Graph) -> RunPlan {
    RunPlan::from_graph(g)
        .expect("a valid graph")
        .for_workflow(WF)
}

/// The owner approves exactly what the plan says, at the freedom it asks for.
fn approved(l: &mut Ledger<MemoryStore>, plan: &RunPlan) -> ScopeBook {
    let steps: Vec<&str> = plan.steps.iter().map(String::as_str).collect();
    let channels: Vec<&str> = plan.channels.iter().map(String::as_str).collect();
    let people: Vec<&str> = plan.recipients.iter().map(String::as_str).collect();
    let scope = ApprovedScope::new(
        WF,
        "late invoice nudge",
        &plan.version_hash,
        &steps,
        &channels,
        &people,
        ScopeLimits {
            max_messages: plan.messages,
            max_amount: plan.amount,
            max_level: plan.level,
        },
    );
    let mut book = ScopeBook::new();
    book.approve(
        l,
        &PiiScanner::new(["Ani Contoh"]),
        Some(NOW),
        Role::Owner,
        Some(reeve_control::global_pause::PasskeyRecord {
            credential_id: "cred-fake-1",
        }),
        scope,
    )
    .expect("the owner approves");
    book
}

fn check(
    book: &mut ScopeBook,
    l: &mut Ledger<MemoryStore>,
    plan: &RunPlan,
) -> Result<(), Vec<Violation>> {
    book.check_run(l, &PiiScanner::new(["Ani Contoh"]), NOW, SUITE, plan)
        .map_err(|r| r.violations)
}

#[test]
fn br_031_a_checked_graph_runs_inside_the_scope_it_was_approved_for() {
    let g = nudge(true);
    let plan = plan_of(&g);
    assert_eq!((plan.messages, plan.level), (1, Level::Ask));
    let mut l = audited_ledger(&plan.version_hash);
    let mut book = approved(&mut l, &plan);
    assert_eq!(check(&mut book, &mut l, &plan), Ok(()));
}

#[test]
fn br_031_every_extra_in_the_graph_is_refused() {
    let g = nudge(true);
    let plan = plan_of(&g);
    let mut l = audited_ledger(&plan.version_hash);
    let mut book = approved(&mut l, &plan);

    let mut more_people = plan.clone();
    more_people.recipients.push("t-09".into());
    assert_eq!(
        check(&mut book, &mut l, &more_people),
        Err(vec![Violation::ExtraRecipient("t-09".into())])
    );
    let mut other_road = plan.clone();
    other_road.channels = vec!["other-chat".into()];
    assert_eq!(
        check(&mut book, &mut l, &other_road),
        Err(vec![Violation::OtherChannel("other-chat".into())])
    );
    let mut extra_step = plan.clone();
    extra_step.steps.push("pay".into());
    assert_eq!(
        check(&mut book, &mut l, &extra_step),
        Err(vec![Violation::ExtraStep("pay".into())])
    );
    let mut more = plan.clone();
    more.messages += 1;
    assert_eq!(
        check(&mut book, &mut l, &more),
        Err(vec![Violation::RaisedLimit(LimitKind::Messages)])
    );
}

#[test]
fn br_031_a_graph_that_skips_the_question_asks_for_more_freedom() {
    // Approved with the question; the edited graph sends with no question and is another version.
    let asking = plan_of(&nudge(true));
    let mut l = audited_ledger(&asking.version_hash);
    let mut book = approved(&mut l, &asking);
    let silent = plan_of(&nudge(false));
    assert_eq!(silent.level, Level::Do);
    assert_ne!(silent.version_hash, asking.version_hash);
    let violations = check(&mut book, &mut l, &silent).expect_err("refused");
    assert!(
        violations.contains(&Violation::EditedWorkflow),
        "{violations:?}"
    );
    // Same version, but the plan claims more freedom than was approved.
    let mut bolder = asking.clone();
    bolder.level = Level::Do;
    assert_eq!(
        check(&mut book, &mut l, &bolder),
        Err(vec![Violation::RaisedLimit(LimitKind::Level)])
    );
}

#[test]
fn br_031_a_graph_with_a_planted_flaw_gives_no_plan_to_approve() {
    let mut looped = nudge(true);
    looped.nodes[4] = node(
        "ask",
        Kind::Ask {
            question: "Again?".into(),
            next: "check".into(),
        },
    );
    looped.nodes[1] = node(
        "check",
        Kind::Branch {
            condition: Condition::DaysSince {
                field: "due".into(),
                op: Cmp::Ge,
                days: 3,
            },
            then: "ask".into(),
            otherwise: "send".into(),
        },
    );
    assert!(matches!(
        RunPlan::from_graph(&looped),
        Err(GraphError::UnboundedCycle(_))
    ));
    let mut reordered = nudge(true);
    reordered.nodes[1] = node(
        "check",
        Kind::Branch {
            condition: Condition::DaysSince {
                field: "due".into(),
                op: Cmp::Ge,
                days: 3,
            },
            then: "send".into(),
            otherwise: "ask".into(),
        },
    );
    reordered.nodes[4] = node(
        "ask",
        Kind::Ask {
            question: "Still?".into(),
            next: "end".into(),
        },
    );
    assert_eq!(
        RunPlan::from_graph(&reordered),
        Err(GraphError::Reordered("send".into()))
    );
}

#[test]
fn br_031_a_graph_naming_an_unpinned_connector_gives_no_plan() {
    use reeve_connectors::{approved_tools, pin_tools};
    let g = nudge(true);
    // The channel in this fixture is "mock"; the pinned practice apps are other names.
    let pinned = pin_tools(&approved_tools()).unwrap().apps();
    assert_eq!(
        RunPlan::from_graph_with_connectors(&g, &pinned).err(),
        Some(GraphError::UnknownConnector {
            at: "send".into(),
            name: "mock".into()
        })
    );
    let mut with_mock = pinned.clone();
    with_mock.insert("mock".into());
    let plan = RunPlan::from_graph_with_connectors(&g, &with_mock).unwrap();
    assert_eq!(plan, RunPlan::from_graph(&g).unwrap());
}
