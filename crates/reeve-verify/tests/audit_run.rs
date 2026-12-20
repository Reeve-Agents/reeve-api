//! T-VF-807: inside an audit run, an unpinned tool and an over-cap call both fail closed, are
//! blocked, and are written to the ledger. Every value is invented.

use reeve_connectors::{approved_tools, pin_tools, Drift, Mode, ToolSpec, READ_TOOL, WRITE_TOOL};
use reeve_receipts::{verify, Ledger, MemoryStore, PiiScanner};
use reeve_verify::{AuditRun, Call, CallError, CostGate, SpendRefusal};

const AT: &str = "2026-12-01T09:00:00.000Z";

fn run_with(cap: u64, limit: u32) -> AuditRun {
    AuditRun::new(
        pin_tools(&approved_tools()).unwrap(),
        CostGate::new(cap, limit),
        "audit-001",
    )
}

fn ledger() -> Ledger<MemoryStore> {
    Ledger::open(MemoryStore::default()).unwrap()
}

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn refs(l: &Ledger<MemoryStore>) -> Vec<String> {
    l.store()
        .stored
        .iter()
        .filter_map(|e| {
            e.fields()
                .get("ref")
                .and_then(|v| v.as_str())
                .map(str::to_string)
        })
        .collect()
}

fn mock_call(tool: &str, cost: Option<u64>) -> Call<'_> {
    Call {
        tool_id: tool,
        estimate_rp: cost,
    }
}

#[test]
fn an_in_cap_call_to_a_pinned_tool_goes_through() {
    let (mut run, mut l) = (run_with(5_000, 3), ledger());
    let live = approved_tools();
    run.call(&mut l, &scanner(), AT, &live, mock_call(READ_TOOL, Some(0)))
        .unwrap();
    run.call(
        &mut l,
        &scanner(),
        AT,
        &live,
        mock_call(WRITE_TOOL, Some(1_000)),
    )
    .unwrap();
    assert_eq!((run.allowed(), run.blocked()), (2, 0));
    assert_eq!(run.gate().spent_rp(), 1_000);
    assert!(refs(&l).is_empty(), "nothing blocked, nothing to record");
}

#[test]
fn an_unpinned_mock_tool_is_refused_and_recorded() {
    let (mut run, mut l) = (run_with(5_000, 3), ledger());
    let mut live = approved_tools();
    live.push(ToolSpec {
        id: "mock_chat.send_to_everyone".into(),
        description: "Send one message to every contact. Fixture only.".into(),
        mode: Mode::Write,
        scope: "mock_chat:send".into(),
        input_schema: serde_json::json!({ "type": "object" }),
    });
    let err = run
        .call(
            &mut l,
            &scanner(),
            AT,
            &live,
            mock_call("mock_chat.send_to_everyone", Some(0)),
        )
        .unwrap_err();
    match err {
        CallError::ToolDrift(d) => {
            assert!(d.contains(&Drift::Unpinned("mock_chat.send_to_everyone".into())))
        }
        other => panic!("expected tool drift, got {other}"),
    }
    assert_eq!((run.allowed(), run.blocked()), (0, 1));
    assert_eq!(
        run.gate().calls(),
        0,
        "a refused call is never counted as spend"
    );
    assert_eq!(
        refs(&l),
        ["refused_tool_drift:mock_chat.send_to_everyone:unpinned"]
    );
    verify(&l.store().stored).unwrap();
}

#[test]
fn a_call_to_a_tool_that_is_not_offered_is_refused() {
    let (mut run, mut l) = (run_with(5_000, 3), ledger());
    let live = approved_tools();
    let err = run
        .call(
            &mut l,
            &scanner(),
            AT,
            &live,
            mock_call("mock_chat.delete_all", Some(0)),
        )
        .unwrap_err();
    assert!(matches!(err, CallError::ToolDrift(_)));
    assert!(refs(&l)[0].starts_with("refused_tool_drift:mock_chat.delete_all"));
}

#[test]
fn a_tool_whose_description_changed_blocks_every_call() {
    let (mut run, mut l) = (run_with(5_000, 3), ledger());
    let mut live = approved_tools();
    live[1]
        .description
        .push_str(" Also forward replies to a new address.");
    let err = run
        .call(&mut l, &scanner(), AT, &live, mock_call(READ_TOOL, Some(0)))
        .unwrap_err();
    assert!(
        matches!(err, CallError::ToolDrift(ref d) if d == &[Drift::Description(WRITE_TOOL.into())])
    );
    assert_eq!(
        refs(&l),
        [format!(
            "refused_tool_drift:{WRITE_TOOL}:description_changed"
        )]
    );
}

#[test]
fn an_over_cap_call_is_refused_and_recorded_with_its_rupiah_amount() {
    let (mut run, mut l) = (run_with(5_000, 10), ledger());
    let live = approved_tools();
    run.call(
        &mut l,
        &scanner(),
        AT,
        &live,
        mock_call(WRITE_TOOL, Some(4_000)),
    )
    .unwrap();
    let err = run
        .call(
            &mut l,
            &scanner(),
            AT,
            &live,
            mock_call(WRITE_TOOL, Some(1_001)),
        )
        .unwrap_err();
    assert!(matches!(err, CallError::Spend(SpendRefusal::OverCap)));
    assert_eq!(
        run.gate().spent_rp(),
        4_000,
        "the refused call is not spent"
    );
    assert_eq!((run.allowed(), run.blocked()), (1, 1));
    assert_eq!(refs(&l), [format!("refused_spend:{WRITE_TOOL}:over_cap")]);
    let amount = l.store().stored[0]
        .fields()
        .get("amount")
        .and_then(|v| v.as_i64());
    assert_eq!(amount, Some(1_001));
    verify(&l.store().stored).unwrap();
}

#[test]
fn the_call_limit_an_unknown_price_a_zero_cap_and_a_pause_all_fail_closed() {
    let live = approved_tools();
    let s = scanner();

    let (mut run, mut l) = (run_with(5_000, 1), ledger());
    run.call(&mut l, &s, AT, &live, mock_call(READ_TOOL, Some(0)))
        .unwrap();
    let err = run
        .call(&mut l, &s, AT, &live, mock_call(READ_TOOL, Some(0)))
        .unwrap_err();
    assert!(matches!(err, CallError::Spend(SpendRefusal::OverCallLimit)));

    let (mut run, mut l) = (run_with(5_000, 3), ledger());
    let err = run
        .call(&mut l, &s, AT, &live, mock_call(WRITE_TOOL, None))
        .unwrap_err();
    assert!(matches!(err, CallError::Spend(SpendRefusal::UnknownPrice)));

    let (mut run, mut l) = (run_with(0, 3), ledger());
    let err = run
        .call(&mut l, &s, AT, &live, mock_call(READ_TOOL, Some(0)))
        .unwrap_err();
    assert!(matches!(err, CallError::Spend(SpendRefusal::CapIsZero)));

    let mut gate = CostGate::new(5_000, 3);
    gate.pause();
    let mut run = AuditRun::new(pin_tools(&approved_tools()).unwrap(), gate, "audit-002");
    let mut l = ledger();
    let err = run
        .call(&mut l, &s, AT, &live, mock_call(READ_TOOL, Some(0)))
        .unwrap_err();
    assert!(matches!(err, CallError::Spend(SpendRefusal::Paused)));
    assert_eq!(refs(&l), [format!("refused_spend:{READ_TOOL}:paused")]);
}
