//! T-UX-920 (F-UX-02, BR-031): edit a draft in plain words; an edit makes the approval stale.
//!
//! Every value is invented and every clock is a fixed fake. The example is a boarding house; the
//! same editor serves invoices and bills. No network, no real send, no model call.

use reeve_control::accessible_view::check as accessibility_check;
use reeve_control::clarify::explain_label;
use reeve_control::dispatch::MOCK_CHANNEL;
use reeve_control::draft_editor::{ApprovalState, DraftEditor, Edit, EditorView};
use reeve_control::global_pause::PasskeyRecord;
use reeve_control::recipe_view::{default_wording, EditError, MAX_WORDING_CHARS, TIMING_CHOICES};
use reeve_control::role::Role;
use reeve_control::workflow_scope::{ScopeBook, Violation};
use reeve_receipts::{Ledger, MemoryStore, PiiScanner};
use reeve_verify::ledger_bridge::{append_audit, AuditResult};
use reeve_verify::Lang;
use reeve_workflow::copy::{contains_jargon, Bill, Locale};
use reeve_workflow::predicates::Predicate;

const LANGS: [Lang; 2] = [Lang::English, Lang::Indonesian];
const NOW: u64 = 1_795_000_000;
const SUITE: &str = "suite-v1";
const PASSKEY: PasskeyRecord<'static> = PasskeyRecord {
    credential_id: "cred-fake-1",
};
const PEOPLE: [&str; 2] = ["t-01", "t-02"];

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn ledger() -> Ledger<MemoryStore> {
    Ledger::open(MemoryStore::default()).expect("an empty ledger opens")
}

/// The checker passed this exact version: record it in the ledger and on the editor.
fn check_and_audit(ed: &mut DraftEditor, l: &mut Ledger<MemoryStore>) {
    ed.mark_checked().expect("a draft can be marked");
    append_audit(
        l,
        &scanner(),
        &AuditResult {
            at: "2026-12-01T09:01:00.000Z",
            run_id: "run-1",
            version_hash: &ed.version_hash(),
            passed: true,
            score: 100,
            counts: Some((1, 1)),
            suite_version: Some(SUITE),
        },
    )
    .expect("audit recorded");
}

fn approve(ed: &DraftEditor, book: &mut ScopeBook, l: &mut Ledger<MemoryStore>) {
    let scope = ed.scope_for_approval(MOCK_CHANNEL, &PEOPLE, 2);
    book.approve(l, &scanner(), Some(NOW), Role::Owner, Some(PASSKEY), scope)
        .expect("the owner approves");
}

fn run_gate(
    ed: &DraftEditor,
    book: &mut ScopeBook,
    l: &mut Ledger<MemoryStore>,
) -> Result<(), Vec<Violation>> {
    let plan = ed.run_plan(MOCK_CHANNEL, &PEOPLE);
    book.check_run(l, &scanner(), NOW, SUITE, &plan)
        .map_err(|r| r.violations.clone())
}

fn loc(lang: Lang) -> Locale {
    match lang {
        Lang::English => Locale::En,
        Lang::Indonesian => Locale::Id,
    }
}

fn view(ed: &DraftEditor, book: &ScopeBook, lang: Lang) -> EditorView {
    ed.view(book, lang)
}

#[test]
fn a_new_draft_shows_the_goal_six_lines_and_two_things_to_change_in_both_languages() {
    let ed = DraftEditor::boarding_house();
    let book = ScopeBook::new();
    for lang in LANGS {
        let v = view(&ed, &book, lang);
        assert!(!v.goal.is_empty());
        assert_eq!(v.lines.len(), 6);
        assert_eq!(v.hooks.len(), 2);
        assert_eq!(v.status, ed.recipe().status().label(loc(lang)));
        assert!(!v.banner.is_empty());
    }
    assert_eq!(ed.approval_state(&book), ApprovalState::Draft);
}

#[test]
fn a_timing_edit_changes_the_goal_and_the_version() {
    let mut ed = DraftEditor::boarding_house();
    let book = ScopeBook::new();
    let before = ed.version_hash();
    let out = ed
        .edit(&book, Edit::Timing(Predicate::OneDayLate))
        .expect("a usable timing");
    assert!(out.changed);
    assert!(!out.dropped_check);
    assert!(!out.dropped_approval);
    assert_ne!(ed.version_hash(), before);
    assert_eq!(ed.recipe().when(), Predicate::OneDayLate);
}

#[test]
fn a_wording_edit_changes_the_message_in_both_languages_and_the_version() {
    let mut ed = DraftEditor::boarding_house();
    let book = ScopeBook::new();
    let before = ed.version_hash();
    ed.edit(
        &book,
        Edit::Wording("  Hi there,\n  rent is due soon.  ".into()),
    )
    .expect("a short message");
    assert_ne!(ed.version_hash(), before);
    for locale in [Locale::En, Locale::Id] {
        assert_eq!(ed.recipe().wording(locale), "Hi there, rent is due soon.");
    }
}

#[test]
fn the_same_value_is_not_a_change_and_keeps_the_check() {
    let mut ed = DraftEditor::boarding_house();
    let book = ScopeBook::new();
    ed.mark_checked().unwrap();
    let before = ed.version_hash();
    let out = ed
        .edit(&book, Edit::Timing(Predicate::ThreeDaysBefore))
        .unwrap();
    assert!(!out.changed);
    assert!(!out.dropped_check);
    assert_eq!(ed.version_hash(), before);
    assert!(ed.recipe().may_approve());
    assert_eq!(out.announcement.english, "Nothing changed.");
    let again = ed.edit(&book, Edit::ResetWording).unwrap();
    assert!(!again.changed);
}

#[test]
fn resetting_the_words_goes_back_to_the_standard_version() {
    let mut ed = DraftEditor::boarding_house();
    let book = ScopeBook::new();
    let start = ed.version_hash();
    ed.edit(&book, Edit::Wording("Pay soon please.".into()))
        .unwrap();
    assert_ne!(ed.version_hash(), start);
    let out = ed.edit(&book, Edit::ResetWording).unwrap();
    assert!(out.changed);
    assert_eq!(ed.version_hash(), start);
    assert_eq!(
        ed.recipe().wording(Locale::En),
        default_wording(Bill::Rent, Locale::En)
    );
}

#[test]
fn a_refused_edit_changes_nothing_and_says_why_in_both_languages() {
    let mut ed = DraftEditor::boarding_house();
    let book = ScopeBook::new();
    ed.mark_checked().unwrap();
    let before = ed.clone();
    let too_long = "a".repeat(MAX_WORDING_CHARS + 1);
    let cases = [
        (Edit::Timing(Predicate::Paid), EditError::TimingNotUsable),
        (Edit::Wording("   ".into()), EditError::EmptyWording),
        (
            Edit::Wording(too_long),
            EditError::WordingTooLong {
                chars: MAX_WORDING_CHARS + 1,
            },
        ),
    ];
    for (edit, expected) in cases {
        let err = ed.edit(&book, edit).unwrap_err();
        assert_eq!(err, expected);
        assert_eq!(ed, before, "a refused edit leaves the draft as it was");
        for locale in [Locale::En, Locale::Id] {
            let msg = err.owner_message(locale);
            assert!(!msg.is_empty());
            assert!(contains_jargon(&msg).is_none());
        }
    }
}

#[test]
fn every_timing_choice_can_be_picked() {
    let book = ScopeBook::new();
    for p in TIMING_CHOICES {
        let mut ed = DraftEditor::boarding_house();
        ed.edit(&book, Edit::Timing(p)).expect("a listed choice");
        assert_eq!(ed.recipe().when(), p);
    }
}

#[test]
fn an_edit_after_the_check_sends_the_draft_back_to_unchecked() {
    let mut ed = DraftEditor::boarding_house();
    let book = ScopeBook::new();
    ed.mark_checked().unwrap();
    assert_eq!(ed.approval_state(&book), ApprovalState::ReadyToApprove);
    let out = ed.edit(&book, Edit::Timing(Predicate::DueToday)).unwrap();
    assert!(out.dropped_check);
    assert!(!out.dropped_approval);
    assert_eq!(ed.approval_state(&book), ApprovalState::Draft);
    assert!(out.announcement.english.contains("check"));
}

#[test]
fn br_031_an_edit_after_approval_makes_the_approval_stale() {
    let mut l = ledger();
    let mut book = ScopeBook::new();
    let mut ed = DraftEditor::boarding_house();
    check_and_audit(&mut ed, &mut l);
    approve(&ed, &mut book, &mut l);
    assert_eq!(ed.approval_state(&book), ApprovalState::Approved);

    let out = ed
        .edit(&book, Edit::Wording("Rent is due, thank you.".into()))
        .unwrap();
    assert!(out.dropped_approval);
    assert!(out.dropped_check);
    assert_eq!(ed.approval_state(&book), ApprovalState::Stale);
    for lang in LANGS {
        let v = view(&ed, &book, lang);
        let approve_ctl = v.controls.iter().find(|c| c.id == "approve").unwrap();
        assert!(
            !approve_ctl.enabled,
            "a stale draft cannot be approved unchecked"
        );
        assert!(approve_ctl.why_not.is_some());
        assert!(!v.banner.is_empty());
    }
    let banner = view(&ed, &book, Lang::English).banner;
    assert!(banner.contains("no longer counts"));
    assert!(out
        .announcement
        .english
        .contains("approval no longer counts"));
    assert!(out.announcement.indonesian.is_some());
}

#[test]
fn br_031_the_run_gate_refuses_a_stale_approval_and_accepts_a_fresh_one() {
    let mut l = ledger();
    let mut book = ScopeBook::new();
    let mut ed = DraftEditor::boarding_house();
    check_and_audit(&mut ed, &mut l);
    approve(&ed, &mut book, &mut l);
    assert_eq!(run_gate(&ed, &mut book, &mut l), Ok(()));

    ed.edit(&book, Edit::Timing(Predicate::ThreeDaysLate))
        .unwrap();
    let violations = run_gate(&ed, &mut book, &mut l).unwrap_err();
    assert!(
        violations.contains(&Violation::EditedWorkflow),
        "{violations:?}"
    );

    // Checked again but not approved again: still refused.
    check_and_audit(&mut ed, &mut l);
    assert_eq!(ed.approval_state(&book), ApprovalState::Stale);
    assert!(run_gate(&ed, &mut book, &mut l).is_err());

    // The owner approves this version: it runs.
    approve(&ed, &mut book, &mut l);
    assert_eq!(ed.approval_state(&book), ApprovalState::Approved);
    assert_eq!(run_gate(&ed, &mut book, &mut l), Ok(()));
}

#[test]
fn br_031_an_unchecked_edit_cannot_run_even_with_an_old_approval() {
    let mut l = ledger();
    let mut book = ScopeBook::new();
    let mut ed = DraftEditor::boarding_house();
    check_and_audit(&mut ed, &mut l);
    approve(&ed, &mut book, &mut l);
    ed.edit(&book, Edit::Wording("Short note.".into())).unwrap();
    // Nobody checked the new words: there is no audit for this version.
    let violations = run_gate(&ed, &mut book, &mut l).unwrap_err();
    assert!(violations.contains(&Violation::EditedWorkflow));
    assert!(violations.contains(&Violation::NotAudited));
}

#[test]
fn an_edit_that_is_changed_back_still_needs_a_new_check() {
    let mut l = ledger();
    let mut book = ScopeBook::new();
    let mut ed = DraftEditor::boarding_house();
    check_and_audit(&mut ed, &mut l);
    approve(&ed, &mut book, &mut l);
    ed.edit(&book, Edit::Timing(Predicate::DueToday)).unwrap();
    ed.edit(&book, Edit::Timing(Predicate::ThreeDaysBefore))
        .unwrap();
    // Same words as the approved version, but the screen asks for a check first.
    assert_eq!(ed.approval_state(&book), ApprovalState::Stale);
}

#[test]
fn the_approve_control_is_off_until_checked_with_a_plain_reason() {
    let ed = DraftEditor::boarding_house();
    let book = ScopeBook::new();
    for lang in LANGS {
        let v = view(&ed, &book, lang);
        let c = v.controls.iter().find(|c| c.id == "approve").unwrap();
        assert!(!c.enabled);
        let why = c.why_not.as_deref().expect("a reason");
        assert!(contains_jargon(why).is_none());
        let ask = v.controls.iter().find(|c| c.id == "ask_for_check").unwrap();
        assert!(ask.enabled);
        assert!(ask.why_not.is_none());
    }
    let mut checked = DraftEditor::boarding_house();
    checked.mark_checked().unwrap();
    let v = view(&checked, &book, Lang::English);
    assert!(
        v.controls
            .iter()
            .find(|c| c.id == "approve")
            .unwrap()
            .enabled
    );
    assert!(
        !v.controls
            .iter()
            .find(|c| c.id == "ask_for_check")
            .unwrap()
            .enabled
    );
}

#[test]
fn reset_words_is_on_only_when_the_words_were_changed() {
    let mut ed = DraftEditor::boarding_house();
    let book = ScopeBook::new();
    let find = |ed: &DraftEditor| {
        view(ed, &book, Lang::English)
            .controls
            .into_iter()
            .find(|c| c.id == "reset_wording")
            .unwrap()
    };
    assert!(!find(&ed).enabled);
    ed.edit(&book, Edit::Wording("My own words.".into()))
        .unwrap();
    assert!(find(&ed).enabled);
}

#[test]
fn the_save_draft_choice_is_the_one_recommendation_and_explain_first_is_there() {
    let ed = DraftEditor::boarding_house();
    let book = ScopeBook::new();
    for lang in LANGS {
        let v = view(&ed, &book, lang);
        let rec: Vec<_> = v.controls.iter().filter(|c| c.recommended).collect();
        assert_eq!(rec.len(), 1);
        assert_eq!(rec[0].id, "save_draft");
        assert!(v.controls.iter().any(|c| c.id == "discard_draft"));
    }
    let data = ed.screen_data();
    let explain = data
        .controls
        .iter()
        .find(|c| c.id == "explain_first")
        .unwrap();
    assert_eq!(explain.label.english, explain_label(Lang::English));
    assert_eq!(
        explain.label.indonesian.as_deref(),
        Some(explain_label(Lang::Indonesian))
    );
}

#[test]
fn accessibility_every_control_has_words_in_both_languages_and_no_finding() {
    let ed = DraftEditor::boarding_house();
    let data = ed.screen_data();
    assert_eq!(data.controls.len(), 8);
    for c in &data.controls {
        assert!(!c.label.english.trim().is_empty(), "{}", c.id);
        assert!(
            c.label
                .indonesian
                .as_deref()
                .is_some_and(|t| !t.trim().is_empty()),
            "{}",
            c.id
        );
        assert!(
            c.icon.is_none() && c.colour.is_none(),
            "words, not only a picture"
        );
    }
    assert_eq!(accessibility_check(&[data]), vec![]);
}

#[test]
fn accessibility_view_text_is_plain_in_every_state_and_language() {
    let mut l = ledger();
    let mut book = ScopeBook::new();
    let mut ed = DraftEditor::boarding_house();
    let mut states = vec![];
    let mut collect = |ed: &DraftEditor, book: &ScopeBook| {
        for lang in LANGS {
            states.push(view(ed, book, lang));
        }
    };
    collect(&ed, &book);
    check_and_audit(&mut ed, &mut l);
    collect(&ed, &book);
    approve(&ed, &mut book, &mut l);
    collect(&ed, &book);
    ed.edit(&book, Edit::Timing(Predicate::OneDayLate)).unwrap();
    collect(&ed, &book);
    for v in states {
        let mut texts = vec![v.goal.clone(), v.banner.clone()];
        for c in &v.controls {
            assert!(c.label.chars().count() <= 40, "{}", c.label);
            texts.extend([c.label.clone(), c.hint.clone()]);
            texts.extend(c.why_not.clone());
        }
        for h in &v.hooks {
            texts.push(h.title.to_string());
            texts.extend(h.choices.clone());
        }
        for t in texts {
            assert!(!t.trim().is_empty());
            assert!(contains_jargon(&t).is_none(), "{t}");
            for word in ["receipt", "ledger", "hash", "audit", "sandbox"] {
                assert!(!t.to_lowercase().contains(word), "{word} in {t}");
            }
        }
    }
}

#[test]
fn announcements_are_translated_and_plain() {
    let mut l = ledger();
    let mut book = ScopeBook::new();
    let mut ed = DraftEditor::boarding_house();
    check_and_audit(&mut ed, &mut l);
    approve(&ed, &mut book, &mut l);
    let dropped = ed.edit(&book, Edit::Timing(Predicate::DueToday)).unwrap();
    let plain = ed
        .edit(&book, Edit::Timing(Predicate::DueTomorrow))
        .unwrap();
    let same = ed
        .edit(&book, Edit::Timing(Predicate::DueTomorrow))
        .unwrap();
    for out in [dropped, plain, same] {
        let id = out.announcement.indonesian.expect("translated");
        assert_ne!(id, out.announcement.english);
        assert!(contains_jargon(&out.announcement.english).is_none());
        assert!(contains_jargon(&id).is_none());
    }
}

#[test]
fn the_same_draft_gives_the_same_version_and_the_same_view() {
    let book = ScopeBook::new();
    let a = DraftEditor::boarding_house();
    let b = DraftEditor::boarding_house();
    assert_eq!(a.version_hash(), b.version_hash());
    assert_eq!(a.version_hash().len(), 64);
    assert_eq!(
        view(&a, &book, Lang::English),
        view(&b, &book, Lang::English)
    );
    let other = DraftEditor::new(
        "invoice-nudges",
        "invoice nudges",
        Bill::Invoice,
        Predicate::DueToday,
    );
    assert_ne!(a.version_hash(), other.version_hash());
}

#[test]
fn the_module_makes_no_network_clock_or_file_calls() {
    let src = include_str!("../src/draft_editor.rs");
    for banned in [
        "SystemTime",
        "Instant",
        "reqwest",
        "std::net",
        "std::fs",
        "std::process",
        "TcpStream",
    ] {
        assert!(!src.contains(banned), "found {banned}");
    }
}
