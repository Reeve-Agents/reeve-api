//! T-UX-904: readable labels and state text for large text and screen readers (F-UX-08).
//!
//! Synthetic data and fixed Unix clocks only. No network, screen or model is used.

use reeve_control::accessible_view::{
    check, controls_from_choices, inc2_screens, missing_states, render, Colour, ControlData, Fault,
    Icon, ScreenData, StateData, StateKind, MAX_DESCRIPTION, MAX_LABEL,
};
use reeve_control::approval_hold::{ApprovalHolds, DEADLINE_SECS};
use reeve_control::cost_card::CostInput;
use reeve_control::daily_view::Owned;
use reeve_control::decision_deadline::deadline_view;
use reeve_control::decision_inbox::{build as build_inbox, AccessScope, InboxHold, InboxInput};
use reeve_control::explain_first::{build, ExplainFirstView, ExplainInput};
use reeve_control::owner_language::{Current, LanguageDesk, Line, Source};
use reeve_control::p2_card::{build as build_card, P2Input};
use reeve_control::role::Role;
use reeve_control::version_summary::summarize;
use reeve_receipts::{Ledger, MemoryStore, PiiScanner};
use reeve_verify::{append_audit, AuditResult, Lang};
use reeve_workflow::copy::Bill;
use reeve_workflow::predicates::Predicate;
use reeve_workflow::recipe::TriggerBlock;
use reeve_workflow::triggers::Trigger;

const T: u64 = 1_800_000_000;
const ME: &str = "owner-1";
const V1: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const LANGS: [Lang; 2] = [Lang::English, Lang::Indonesian];

fn screen(controls: Vec<ControlData>, states: Vec<StateData>) -> ScreenData {
    ScreenData {
        screen: "planted",
        controls,
        states,
    }
}

fn faults(screens: &[ScreenData]) -> Vec<Fault> {
    check(screens).into_iter().map(|f| f.fault).collect()
}

fn explain_view(lang: Lang) -> ExplainFirstView {
    let mut holds = ApprovalHolds::in_memory();
    let hold = holds.hold("invoice-reminders", V1, Some(T)).expect("hold");
    let block = TriggerBlock {
        trigger: Trigger::Schedule {
            interval_minutes: 1440,
            minute_wib: 480,
        },
        all: vec![Predicate::Unpaid, Predicate::ThreeDaysBefore],
    };
    let sum = summarize(V1, &block, Bill::Invoice, lang).expect("summary");
    let mut ledger = Ledger::open(MemoryStore::default()).expect("open");
    append_audit(
        &mut ledger,
        &PiiScanner::new(["K03"]),
        &AuditResult {
            at: "2026-12-21T08:00:00Z",
            run_id: "run-1",
            version_hash: V1,
            passed: true,
            score: 100,
            counts: None,
            suite_version: None,
        },
    )
    .expect("append");
    let card = build_card(P2Input {
        version_hash: V1,
        summary: &sum,
        entries: &ledger.store().stored,
        planted: 6,
        cost: CostInput::free_code(),
        holds: &holds,
        now: Some(T + 60),
        lang,
    })
    .expect("card");
    let items = [Owned::new(
        ME,
        InboxHold::from_card(hold.clone(), &card, AccessScope::OwnerAndManager),
    )];
    let inbox = build_inbox(InboxInput {
        owner: ME,
        role: Role::Owner,
        lang,
        now: Some(T + 60),
        holds: &items,
    })
    .expect("inbox");
    build(ExplainInput {
        inbox: &inbox,
        version_hash: V1,
        card: Some(&card),
        hold: Some(&hold),
    })
    .expect("explain")
}

#[test]
fn every_inc2_screen_is_readable_in_both_languages() {
    let screens = inc2_screens();
    assert!(check(&screens).is_empty(), "{:?}", check(&screens));
    assert!(missing_states(&screens).is_empty());
    for s in &screens {
        for c in &s.controls {
            for lang in LANGS {
                assert!(!c.label.show(lang).text.trim().is_empty(), "{}", c.id);
            }
        }
    }
}

#[test]
fn all_nine_states_have_a_name_and_a_description_in_each_language() {
    assert_eq!(StateKind::ALL.len(), 9);
    for kind in StateKind::ALL {
        let s = StateData::standard(kind);
        for lang in LANGS {
            let name = s.name.show(lang);
            let text = s.description.show(lang);
            assert!(!name.fell_back && !text.fell_back, "{kind:?} {lang:?}");
            assert!(!name.text.trim().is_empty() && !text.text.trim().is_empty());
            assert!(text.text.chars().count() <= MAX_DESCRIPTION, "{kind:?}");
        }
        assert_ne!(
            s.name.show(Lang::English).text,
            s.name.show(Lang::Indonesian).text
        );
    }
}

#[test]
fn states_never_rely_on_colour_or_icon_alone() {
    for kind in StateKind::ALL {
        let s = StateData::standard(kind);
        assert!(s.colour.is_some() && s.icon.is_some(), "{kind:?} has hints");
        // Words are always present, so removing every hint changes nothing the owner can read.
        let bare = StateData {
            colour: None,
            icon: None,
            ..s.clone()
        };
        assert_eq!(bare.name, s.name);
        assert!(check(&[screen(vec![], vec![bare])]).is_empty());
    }
}

#[test]
fn a_planted_unlabelled_control_is_caught() {
    let bad = screen(
        vec![
            ControlData::new("ok", Line::new("a", "Approve", Some("Setujui"))),
            ControlData::new("empty", Line::new("a", "  ", Some(""))),
        ],
        vec![],
    );
    let found = check(&[bad]);
    assert_eq!(found.len(), 2, "one per language: {found:?}");
    assert!(found
        .iter()
        .all(|f| f.item == "empty" && f.fault == Fault::Unlabelled));
    assert!(found.iter().any(|f| f.lang == Lang::English));
    assert!(found.iter().any(|f| f.lang == Lang::Indonesian));
}

#[test]
fn an_icon_only_or_colour_only_control_is_caught() {
    let icon_only = ControlData {
        icon: Some(Icon::Cross),
        ..ControlData::new("close", Line::new("a", "", Some("")))
    };
    let colour_only = ControlData {
        colour: Some(Colour::Red),
        ..ControlData::new("stop", Line::new("a", "", None))
    };
    let found = faults(&[screen(vec![icon_only, colour_only], vec![])]);
    assert_eq!(found.len(), 4, "{found:?}");
    assert!(found.iter().all(|f| *f == Fault::VisualOnly));
}

#[test]
fn a_state_with_only_a_colour_is_caught() {
    let mut s = StateData::standard(StateKind::Error);
    s.description = Line::new("d", "", None);
    let found = check(&[screen(vec![], vec![s])]);
    assert_eq!(found.len(), 2);
    assert!(found
        .iter()
        .all(|f| f.item == "Error" && f.fault == Fault::VisualOnly));
}

#[test]
fn jargon_missing_translation_length_and_duplicates_are_caught() {
    let jargon = ControlData::new(
        "a",
        Line::new("a", "Open the JSON payload", Some("Buka payload JSON")),
    );
    let english_only = ControlData::new("b", Line::new("b", "Pay later", None));
    let long = ControlData::new(
        "c",
        Line::new(
            "c",
            &"Please read every detail before you answer this question".repeat(2),
            Some("Baca"),
        ),
    );
    let one = ControlData::new("d", Line::new("d", "Not yet", Some("Belum dulu")));
    let two = ControlData::new("e", Line::new("e", "Not yet", Some("Belum dulu")));
    let found = faults(&[screen(vec![jargon, english_only, long, one, two], vec![])]);
    assert!(found.iter().any(|f| matches!(f, Fault::Jargon(_))));
    assert!(found.contains(&Fault::NotTranslated));
    assert!(found
        .iter()
        .any(|f| matches!(f, Fault::TooLong(n) if *n > MAX_LABEL)));
    assert_eq!(
        found
            .iter()
            .filter(|f| **f == Fault::DuplicateLabel)
            .count(),
        2
    );
}

#[test]
fn a_catalogue_that_skips_a_state_is_reported() {
    let partial = vec![screen(vec![], vec![StateData::standard(StateKind::Held)])];
    let missing = missing_states(&partial);
    assert_eq!(missing.len(), 8);
    assert!(!missing.contains(&StateKind::Held));
    assert!(missing.contains(&StateKind::Offline));
}

#[test]
fn explain_first_options_become_labelled_controls_in_both_languages() {
    let en = explain_view(Lang::English);
    let id = explain_view(Lang::Indonesian);
    let mut controls = controls_from_choices(
        "review",
        &en.review_prompt.options,
        &id.review_prompt.options,
    );
    controls.extend(controls_from_choices(
        "decision",
        &en.decision_options,
        &id.decision_options,
    ));
    assert!(controls.len() >= 4);
    let held = StateData::standard(StateKind::Held);
    // The explain view repeats "Explain first" in both lists, so give each list its own screen.
    let (review, decision): (Vec<_>, Vec<_>) = controls
        .into_iter()
        .partition(|c| c.id.starts_with("review"));
    let screens = [
        ScreenData {
            screen: "explain_review",
            controls: review,
            states: vec![held.clone()],
        },
        ScreenData {
            screen: "explain_decision",
            controls: decision,
            states: vec![held],
        },
    ];
    assert!(check(&screens).is_empty(), "{:?}", check(&screens));
}

#[test]
fn deadline_messages_become_state_text_in_both_languages() {
    let mut holds = ApprovalHolds::in_memory();
    let hold = holds
        .hold("invoices", "a".repeat(64).as_str(), Some(T))
        .expect("hold");
    for now in [T, T + DEADLINE_SECS + 1] {
        let en = deadline_view(&hold, Some(now), Lang::English).expect("en");
        let id = deadline_view(&hold, Some(now), Lang::Indonesian).expect("id");
        let kind = if now == T {
            StateKind::Held
        } else {
            StateKind::Expired
        };
        let data = StateData::with_text(kind, &en.message, &id.message);
        assert_eq!(data.description.show(Lang::English).text, en.message);
        assert_eq!(data.description.show(Lang::Indonesian).text, id.message);
        let screens = [screen(vec![], vec![data])];
        assert!(check(&screens).is_empty(), "{:?}", check(&screens));
    }
}

#[test]
fn the_desk_shows_marked_english_and_records_a_missing_translation() {
    let mut desk = LanguageDesk::new(Current {
        lang: Lang::Indonesian,
        source: Source::Chosen,
    });
    let partial = screen(
        vec![ControlData::new(
            "a",
            Line::new("pay_later", "Pay later", None),
        )],
        vec![StateData::standard(StateKind::Offline)],
    );
    let shown = render(&mut desk, &partial);
    assert_eq!(shown.controls[0].1, "(In English) Pay later");
    assert_eq!(shown.states[0].1, "Tidak ada koneksi");
    assert_eq!(desk.fallbacks(), ["pay_later"]);
    assert!(desk.fallback_notice().is_some());
}

#[test]
fn the_desk_renders_every_screen_without_a_fallback() {
    for lang in LANGS {
        let mut desk = LanguageDesk::new(Current {
            lang,
            source: Source::Chosen,
        });
        for s in inc2_screens() {
            let shown = render(&mut desk, &s);
            assert_eq!(shown.controls.len(), s.controls.len());
            assert_eq!(shown.states.len(), s.states.len());
        }
        assert!(desk.fallbacks().is_empty(), "{lang:?}");
    }
}

#[test]
fn web_contract_states_and_buttons_are_covered_and_clean() {
    let screens = inc2_screens();
    let web: Vec<&ScreenData> = screens
        .iter()
        .filter(|s| s.screen.starts_with("web_"))
        .collect();
    // 8 screens with loading, offline and error, plus 6 more error kinds.
    assert_eq!(web.len(), 9 + 6);
    for s in &web {
        assert!(!s.states.is_empty(), "{} has no state text", s.screen);
    }
    let first = web.iter().find(|s| s.screen == "web_daily_view").unwrap();
    assert_eq!(first.states.len(), 3);
    assert!(first.controls.iter().any(|c| c.id == "cancel"));
    assert!(first.controls.iter().any(|c| c.id == "retry"));
    let web_owned: Vec<ScreenData> = web.into_iter().cloned().collect();
    assert_eq!(check(&web_owned), vec![]);
}
