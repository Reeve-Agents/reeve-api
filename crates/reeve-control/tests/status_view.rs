use reeve_control::status_view::{build, Checkpoint, Facts, Lease, Reason, RunOutcome, State};
fn facts<'a>(runs: &'a [RunOutcome], error: Option<&'a str>) -> Facts<'a> {
    Facts {
        paused: false,
        runs,
        checkpoint: Checkpoint::Ready,
        lease: Lease::Available,
        connector_error: error,
        cost_minor: Some(12),
    }
}
#[test]
fn states_and_order_are_stable() {
    assert_eq!(
        build(facts(&[RunOutcome::Healthy], None)).state,
        State::Healthy
    );
    let a = build(facts(&[RunOutcome::Stalled, RunOutcome::Failed], None));
    let b = build(facts(&[RunOutcome::Failed, RunOutcome::Stalled], None));
    assert_eq!(a, b);
    assert_eq!(a.state, State::Failing);
    assert_eq!(a.reasons, vec![Reason::RunFailed, Reason::RunStalled]);
    assert_eq!(
        build(facts(&[RunOutcome::Stalled], None)).state,
        State::Degraded
    );
    let mut f = facts(&[RunOutcome::Failed], None);
    f.paused = true;
    let status = build(f);
    assert_eq!(status.state, State::Paused);
    assert!(status.reasons.contains(&Reason::RunFailed));
    let mut f = facts(&[], None);
    f.lease = Lease::Unknown;
    f.checkpoint = Checkpoint::Uncertain;
    assert_eq!(build(f).state, State::Degraded);
    let mut f = facts(&[], None);
    f.checkpoint = Checkpoint::Failed;
    assert_eq!(build(f).state, State::Failing);
}
#[test]
fn untrusted_error_never_reaches_any_output() {
    let fragments = [
        "query=private",
        "marker-secret",
        "example.invalid",
        "98765432123456789",
    ];
    let hostile = format!(
        "https://{}/?{} {} {}",
        fragments[2], fragments[0], fragments[1], fragments[3]
    );
    let address = ["person", "example.invalid"].join("@");
    let hostile = format!("{hostile} {address}");
    let status = build(facts(&[], Some(&hostile)));
    assert!(!format!("{:?}", status).contains(&address));
    assert_eq!(status.reasons, vec![Reason::ConnectorFailed]);
    let mut output = format!("{:?} {:?}", status, status.state.lines());
    for reason in &status.reasons {
        output.push_str(&format!("{:?}", reason.lines()));
    }
    for fragment in fragments {
        assert!(!output.contains(fragment));
    }
    assert_eq!(status.cost_minor, Some(12));
}
