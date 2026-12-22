//! Audit of INC-1a rows T-CN-800, T-CN-801 and T-CN-802 (second look by a worker who did not build
//! them). Each test was written after a planted fault in the code was NOT caught by the suite of the
//! row; the fault is named in the comment above the test. All values are invented.

use reeve_connectors::mock_registry::{bind_step, BindError, Mode, READ_TOOL, WRITE_TOOL};
use reeve_connectors::resolver::{resolve_recipe, ActionWish, StepWish, Work};
use reeve_connectors::{check_linked, decide, Availability, Choice, Outcome};
use reeve_workflow::copy::{Locale, LOCALES};

// T-CN-801: planted faults "tool id wildcard check removed" and "scope wildcard check removed".
// The tools were still refused (as "not approved" or "wrong scope"), but the owner was told the
// wrong thing: only a wildcard gets the "access to everything" sentence.
#[test]
fn a_wildcard_is_refused_as_a_wildcard_and_not_as_something_else() {
    for (mode, tool, scopes) in [
        (Mode::Write, "mock_chat.*", &[][..]),
        (Mode::Read, "*", &[][..]),
        (Mode::Read, "mock_records.list_?npaid", &[][..]),
        (Mode::Read, READ_TOOL, &["*"][..]),
        (Mode::Write, WRITE_TOOL, &["mock_chat:*"][..]),
    ] {
        let e = bind_step(mode, &[tool], scopes).unwrap_err();
        assert!(
            matches!(e, BindError::Wildcard(_)),
            "{tool} {scopes:?}: {e:?}"
        );
    }
    let unapproved = bind_step(Mode::Write, &["real_chat.send_message"], &[]).unwrap_err();
    assert_ne!(
        unapproved.owner_message(),
        bind_step(Mode::Write, &["mock_chat.*"], &[])
            .unwrap_err()
            .owner_message()
    );
}

// T-CN-801: planted fault "only the tool list is checked for more than one, a second scope slips in".
#[test]
fn a_second_scope_is_refused_even_when_the_first_one_is_right() {
    let e = bind_step(
        Mode::Write,
        &[WRITE_TOOL],
        &["mock_chat:send", "mock_chat:*"],
    )
    .unwrap_err();
    assert_eq!(e, BindError::TooMany(2));
    let e = bind_step(
        Mode::Read,
        &[READ_TOOL],
        &["mock_records:read", "mock_records:write"],
    )
    .unwrap_err();
    assert_eq!(e, BindError::TooMany(2));
}

// T-CN-800: planted fault "within() is off by one at the cap".
#[test]
fn a_recipe_is_within_its_cap_at_exactly_the_cap_and_not_above_it() {
    let words = StepWish {
        name: "Prepare reminder",
        action: None,
        work: Work::ModelWords { cost_rp: 1_250 },
    };
    let send = StepWish {
        name: "Send reminder",
        action: Some(ActionWish {
            mode: Mode::Write,
            tool_ids: &[WRITE_TOOL],
            scopes: &[],
        }),
        work: Work::Code,
    };
    let m = resolve_recipe(&[words, send]).unwrap();
    assert_eq!(m.estimate_rp, 1_250);
    assert!(m.within(1_250));
    assert!(!m.within(1_249));
    assert!(m.within(u64::MAX));
}

// T-CN-802: planted fault "the Indonesian card recommends the mock chat". The English card was
// tested; the Indonesian one was not.
#[test]
fn the_card_never_recommends_or_defaults_to_the_mock_in_any_language() {
    for locale in LOCALES {
        let Availability::NeedsOwner(card) = check_linked("chat", &[], locale) else {
            panic!("an unlinked app must raise a card");
        };
        assert_eq!(card.recommended, Choice::Pause, "{locale:?}");
        assert_eq!(card.default, Choice::Pause, "{locale:?}");
        assert_eq!(card.wait_minutes, reeve_connectors::fallback::WAIT_MINUTES);
        // What the card says will happen with no answer is what the code does with no answer.
        assert_eq!(decide(None, locale), Outcome::Pause);
        assert_eq!(decide(Some(card.default), locale), Outcome::Pause);
    }
    assert!(matches!(
        check_linked("chat", &["chat"], Locale::Id),
        Availability::Linked
    ));
}
