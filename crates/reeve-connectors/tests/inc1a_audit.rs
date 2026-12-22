//! Audit of INC-1a rows T-CN-800, T-CN-801 and T-CN-802 (second look by a worker who did not build
//! them). Each test was written after a planted fault in the code was NOT caught by the suite of the
//! row; the fault is named in the comment above the test. All values are invented.

use reeve_connectors::mock_notify::{notice, LinkBook, LinkError, LINK_TTL_SECS};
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

// ---- T-DC-803 ----

const SEED: &[u8; 16] = b"0123456789abcdef";
const T0: u64 = 1_800_000_000;

// Planted fault "a link can be issued for 0 seconds" (it would be dead on arrival).
#[test]
fn a_link_lives_at_least_one_second_and_at_most_a_day() {
    let mut book = LinkBook::default();
    let zero = book.issue(SEED, "v1", "owner-1", Some(T0), 0).unwrap();
    assert_eq!((zero.ttl_secs, zero.expires_at), (1, T0 + 1));
    assert!(book.open(&zero.token, "owner-1", Some(T0)).is_ok());
    assert_eq!(
        book.open(&zero.token, "owner-1", Some(T0 + 1)),
        Err(LinkError::Expired)
    );
    let long = book
        .issue(SEED, "v1", "owner-1", Some(T0), u64::MAX)
        .unwrap();
    assert_eq!(long.ttl_secs, LINK_TTL_SECS);
}

// Planted fault "withdraw stops after the first link of a version".
#[test]
fn withdrawing_a_version_withdraws_every_link_of_it_and_only_those() {
    let mut book = LinkBook::default();
    let a = book.issue(SEED, "v1", "owner-1", Some(T0), 600).unwrap();
    let b = book
        .issue(b"fedcba9876543210", "v1", "owner-1", Some(T0), 600)
        .unwrap();
    let other = book.issue(SEED, "v2", "owner-1", Some(T0), 600).unwrap();
    assert_eq!(book.withdraw("v1"), 2);
    assert_eq!(book.withdraw("v1"), 0);
    for t in [&a.token, &b.token] {
        assert_eq!(
            book.open(t, "owner-1", Some(T0 + 1)),
            Err(LinkError::Withdrawn)
        );
    }
    assert_eq!(book.open(&other.token, "owner-1", Some(T0 + 1)), Ok("v2"));
}

// Planted faults "the notice carries the chat alias in its text" and "every notice has the same
// idempotency key" (a second notice would then be taken for a repeat and dropped).
#[test]
fn the_text_is_only_the_link_and_each_link_has_its_own_send_key() {
    let mut book = LinkBook::default();
    let a = book.issue(SEED, "v1", "owner-1", Some(T0), 600).unwrap();
    let b = book
        .issue(b"fedcba9876543210", "v2", "owner-1", Some(T0), 600)
        .unwrap();
    let alias = "owner-chat-alias";
    let na = notice(&a, alias, Locale::En).unwrap();
    let nb = notice(&b, alias, Locale::En).unwrap();
    assert!(!na.text.contains(alias));
    assert_eq!(na.payload["to_alias"], alias);
    assert_ne!(na.payload["idempotency_key"], nb.payload["idempotency_key"]);
    assert_eq!(
        na.payload["idempotency_key"],
        notice(&a, alias, Locale::Id).unwrap().payload["idempotency_key"]
    );
}

// Planted fault "the time in the text is longer than the link lives" and the grammar of "1 hours".
#[test]
fn the_notice_says_the_time_in_whole_units_and_never_longer_than_it_is() {
    let mut book = LinkBook::default();
    for (ttl, en, id) in [
        (30, "30 seconds", "30 detik"),
        (60, "1 minute", "1 menit"),
        (61, "1 minute", "1 menit"),
        (600, "10 minutes", "10 menit"),
        (3_600, "1 hour", "1 jam"),
        (5_400, "90 minutes", "90 menit"),
        (7_200, "2 hours", "2 jam"),
        (86_400, "24 hours", "24 jam"),
    ] {
        let issued = book.issue(SEED, "v1", "owner-1", Some(T0), ttl).unwrap();
        let t = notice(&issued, "alias", Locale::En).unwrap().text;
        assert!(t.contains(&format!("works for {en} and")), "{ttl}: {t}");
        let t = notice(&issued, "alias", Locale::Id).unwrap().text;
        assert!(t.contains(&format!("berlaku {id} dan")), "{ttl}: {t}");
    }
}
