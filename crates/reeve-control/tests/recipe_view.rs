//! T-UX-801: the boarding-house recipe in plain words, and edits send it back to Draft.

use reeve_control::recipe_view::{
    default_wording, EditError, Edited, RecipeView, Status, MAX_WORDING_CHARS, TIMING_CHOICES,
};
use reeve_workflow::copy::{contains_jargon, Bill, Locale, ORDER};
use reeve_workflow::predicates::Predicate;

const LOCALES: [Locale; 2] = [Locale::En, Locale::Id];
const INTERNAL: [&str; 7] = [
    "audit", "builder", "hash", "ledger", "receipt", "sandbox", "agent",
];

fn checked() -> RecipeView {
    let mut v = RecipeView::boarding_house();
    v.mark_checked("v-abc123").unwrap();
    v
}

#[test]
fn boarding_house_recipe_shows_six_numbered_plain_lines() {
    let v = RecipeView::boarding_house();
    for locale in LOCALES {
        let lines = v.lines(locale);
        assert_eq!(lines.len(), 6);
        for (i, l) in lines.iter().enumerate() {
            assert_eq!(l.number, i + 1);
            assert_eq!(l.label, ORDER[i].label(locale));
            assert!(!l.detail.trim().is_empty());
        }
    }
    let en = v.lines(Locale::En);
    assert_eq!(en[0].detail, "Three days before rent is due");
    assert!(en[1].detail.contains("rent is due"));
}

#[test]
fn the_view_is_text_with_no_graph_and_no_jargon() {
    let v = RecipeView::boarding_house();
    for locale in LOCALES {
        let t = v.text(locale);
        assert!(contains_jargon(&t).is_none(), "jargon in {t}");
        for w in INTERNAL {
            assert!(!t.to_lowercase().contains(w), "{w} in {t}");
        }
        for sym in ["->", "=>", "→", "digraph", "graph"] {
            assert!(!t.contains(sym), "{sym} in {t}");
        }
        assert_eq!(
            t.lines()
                .filter(|l| l.chars().next().is_some_and(|c| c.is_ascii_digit()))
                .count(),
            6
        );
    }
}

#[test]
fn a_new_recipe_is_a_draft_and_cannot_be_approved() {
    let v = RecipeView::boarding_house();
    assert!(v.is_draft() && !v.may_approve());
    assert_eq!(v.status().label(Locale::En), "Draft");
    assert_eq!(v.status().label(Locale::Id), "Draf");
}

#[test]
fn a_checked_version_can_be_approved() {
    let v = checked();
    assert!(v.may_approve() && !v.is_draft());
    assert_eq!(
        *v.status(),
        Status::Checked {
            version_hash: "v-abc123".into()
        }
    );
}

#[test]
fn changing_the_timing_resets_a_checked_version_to_draft() {
    let mut v = checked();
    let r = v.set_timing(Predicate::DueToday).unwrap();
    assert_eq!(r, Edited::Changed { was_checked: true });
    assert!(v.is_draft() && !v.may_approve());
    assert_eq!(v.when(), Predicate::DueToday);
    assert_eq!(v.lines(Locale::En)[0].detail, "On the day rent is due");
}

#[test]
fn changing_the_wording_resets_a_checked_version_to_draft() {
    let mut v = checked();
    let r = v
        .set_wording("  Hi,\n rent   is due\ton the 5th.  ")
        .unwrap();
    assert_eq!(r, Edited::Changed { was_checked: true });
    assert!(v.is_draft());
    assert_eq!(v.wording(Locale::En), "Hi, rent is due on the 5th.");
    assert_eq!(v.lines(Locale::Id)[1].detail, "Hi, rent is due on the 5th.");
}

#[test]
fn editing_a_draft_stays_a_draft_and_says_it_was_not_checked() {
    let mut v = RecipeView::boarding_house();
    let r = v.set_timing(Predicate::OneDayLate).unwrap();
    assert_eq!(r, Edited::Changed { was_checked: false });
    assert!(v.is_draft());
}

#[test]
fn an_edit_that_changes_nothing_keeps_the_checked_status() {
    let mut v = checked();
    assert_eq!(
        v.set_timing(Predicate::ThreeDaysBefore).unwrap(),
        Edited::Unchanged
    );
    assert!(v.may_approve());
    v.set_wording("Please pay today.").unwrap();
    v.mark_checked("v-2").unwrap();
    assert_eq!(
        v.set_wording("Please   pay today.").unwrap(),
        Edited::Unchanged
    );
    assert!(v.may_approve());
    assert_eq!(v.reset_wording(), Edited::Changed { was_checked: true });
    assert!(v.is_draft());
    assert_eq!(v.reset_wording(), Edited::Unchanged);
    assert_eq!(
        v.wording(Locale::En),
        default_wording(Bill::Rent, Locale::En)
    );
}

#[test]
fn old_checked_hash_is_gone_after_an_edit() {
    let mut v = checked();
    v.set_timing(Predicate::TenDaysLate).unwrap();
    assert!(!matches!(v.status(), Status::Checked { .. }));
    v.mark_checked("v-new").unwrap();
    assert_eq!(
        *v.status(),
        Status::Checked {
            version_hash: "v-new".into()
        }
    );
}

#[test]
fn timing_that_sends_nothing_is_refused() {
    let mut v = checked();
    for p in [Predicate::Paid, Predicate::ZeroBalance] {
        let e = v.set_timing(p).unwrap_err();
        assert_eq!(e, EditError::TimingNotUsable);
        assert!(v.may_approve(), "a refused edit must not touch the status");
    }
}

#[test]
fn bad_wording_is_refused_without_a_change() {
    let mut v = checked();
    assert_eq!(
        v.set_wording(" \n\t ").unwrap_err(),
        EditError::EmptyWording
    );
    let long = "a".repeat(MAX_WORDING_CHARS + 1);
    assert_eq!(
        v.set_wording(&long).unwrap_err(),
        EditError::WordingTooLong {
            chars: MAX_WORDING_CHARS + 1
        }
    );
    assert!(v.may_approve());
    assert!(v.set_wording(&"a".repeat(MAX_WORDING_CHARS)).is_ok());
}

#[test]
fn only_a_draft_with_a_named_version_can_be_marked_checked() {
    let mut v = RecipeView::boarding_house();
    assert_eq!(v.mark_checked("  ").unwrap_err(), EditError::NotCheckable);
    v.mark_checked("v1").unwrap();
    assert_eq!(v.mark_checked("v2").unwrap_err(), EditError::NotCheckable);
    assert_eq!(
        *v.status(),
        Status::Checked {
            version_hash: "v1".into()
        }
    );
}

#[test]
fn two_edit_hooks_on_the_right_lines() {
    let v = RecipeView::boarding_house();
    for locale in LOCALES {
        let hooks = v.hooks(locale);
        assert_eq!(hooks.len(), 2);
        assert_eq!(hooks[0].number, 1);
        assert_eq!(hooks[0].choices.len(), TIMING_CHOICES.len());
        assert!(hooks[0].choices.contains(&hooks[0].current));
        assert_eq!(hooks[1].number, 2);
        assert!(hooks[1].choices.is_empty());
        assert_eq!(hooks[1].current, v.wording(locale));
        for h in &hooks {
            assert!(contains_jargon(h.title).is_none());
        }
    }
}

#[test]
fn every_timing_choice_is_accepted() {
    for p in TIMING_CHOICES {
        let mut v = RecipeView::boarding_house();
        assert!(v.set_timing(p).is_ok());
        assert!(!v.goal(Locale::En).is_empty());
    }
}

#[test]
fn goal_sentence_follows_the_edits_in_both_languages() {
    let mut v = RecipeView::draft(Bill::Invoice, Predicate::DueToday);
    assert!(v
        .goal(Locale::En)
        .starts_with("On the day the invoice is due"));
    v.set_timing(Predicate::OneDayLate).unwrap();
    assert!(v
        .goal(Locale::Id)
        .starts_with("Satu hari setelah faktur jatuh tempo"));
    assert!(v.goal(Locale::En).contains("asks you before sending"));
}

#[test]
fn owner_error_messages_are_plain_in_both_languages() {
    let errs = [
        EditError::TimingNotUsable,
        EditError::EmptyWording,
        EditError::WordingTooLong { chars: 400 },
        EditError::NotCheckable,
    ];
    for e in &errs {
        for locale in LOCALES {
            let m = e.owner_message(locale);
            assert!(contains_jargon(&m).is_none(), "{m}");
            for w in INTERNAL {
                assert!(!m.to_lowercase().contains(w), "{w} in {m}");
            }
        }
    }
}

#[test]
fn default_wording_is_plain_for_every_bill() {
    for bill in [Bill::Rent, Bill::Invoice, Bill::Bill] {
        for locale in LOCALES {
            let w = default_wording(bill, locale);
            assert!(contains_jargon(w).is_none());
            assert!(w.chars().count() <= MAX_WORDING_CHARS);
        }
    }
}
