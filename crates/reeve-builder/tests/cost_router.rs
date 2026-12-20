use reeve_builder::cost_router::{choose, Decision, Reason, Route};

fn run_fake(decision: &Decision, calls: &mut Vec<String>) {
    if let (Reason::Selected, Some(route)) = (decision.reason, &decision.route) {
        calls.push(route.clone());
    }
}
fn route<'a>(name: &'a str, rate: Option<u64>) -> Route<'a> {
    Route {
        name,
        class: "draft",
        rate,
    }
}

#[test]
fn unknown_missing_budget_and_over_cap_never_call_the_model() {
    let mut calls = vec![];
    for d in [
        choose("draft", 1, Some(3), &[route("a", None)]),
        choose("draft", 1, None, &[route("a", Some(1))]),
        choose("draft", 4, Some(3), &[route("a", Some(1))]),
        choose("draft", 1, Some(0), &[route("a", Some(1))]),
        choose("draft", u64::MAX, Some(u64::MAX), &[route("a", Some(2))]),
    ] {
        assert!(d.hold_text().is_some());
        run_fake(&d, &mut calls);
    }
    assert!(calls.is_empty());
}

#[test]
fn exact_fit_and_ties_choose_stable_cheapest_permitted_route() {
    let routes = [
        route("z", Some(3)),
        route("b", Some(2)),
        route("a", Some(2)),
    ];
    let d = choose("draft", 2, Some(4), &routes);
    assert_eq!(d.reason, Reason::Selected);
    assert_eq!(d.estimate, Some(4));
    assert_eq!(d.remaining_budget, Some(4));
    let mut calls = vec![];
    run_fake(&d, &mut calls);
    assert_eq!(calls, ["a"]);
    assert_eq!(choose("other", 2, Some(4), &routes).reason, Reason::NoRoute);
    assert_eq!(
        choose("draft", 2, Some(3), &routes).reason,
        Reason::OverBudget
    );
}

#[test]
fn free_route_fits_zero_budget_but_unknown_rate_blocks_even_if_another_route_is_free() {
    assert_eq!(
        choose("draft", 1, Some(0), &[route("free", Some(0))]).reason,
        Reason::Selected
    );
    assert_eq!(
        choose(
            "draft",
            1,
            Some(0),
            &[route("free", Some(0)), route("unknown", None)]
        )
        .reason,
        Reason::UnknownRate
    );
}
