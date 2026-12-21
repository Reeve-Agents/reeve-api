//! T-UX-903: the owner picks English or Indonesian once, and INC-2 view data follows the choice.
//!
//! Every value is invented and every clock is a fixed fake. No screen, network or model is used.

use reeve_control::approval_hold::{Hold, HoldError, HoldState, DEADLINE_SECS};
use reeve_control::daily_view::{DailyBlock, Owned};
use reeve_control::decision_inbox::{build, AccessScope, InboxBlock, InboxHold, InboxInput};
use reeve_control::global_pause::{PauseBlock, PauseError};
use reeve_control::owner_language::{
    choose, code, current, parse_code, ChoiceError, Current, LanguageDesk, Line, Source, Surface,
};
use reeve_control::p2_card::P2Block;
use reeve_control::role::Role;
use reeve_control::spend_limit::{self, Budget, CapError, HoldReason};
use reeve_control::unknown_answer::AnswerError;
use reeve_control::workflow_scope::{ReceiptState, ScopeError, ScopeRefusal};
use reeve_receipts::{Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::Lang;
use reeve_workflow::copy::contains_jargon;

/// 2026-12-21 08:00 WIB.
const NOW: Option<u64> = Some(1_797_814_800);
const LANGS: [Lang; 2] = [Lang::English, Lang::Indonesian];
const ME: &str = "owner-1";
const V1: &str = "1111111111111111111111111111111111111111111111111111111111111111";

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn ledger() -> Ledger<MemoryStore> {
    Ledger::open(MemoryStore::default()).expect("empty ledger opens")
}

fn desk(lang: Lang) -> LanguageDesk {
    LanguageDesk::new(Current {
        lang,
        source: Source::Chosen,
    })
}

fn entry_count(l: &Ledger<MemoryStore>) -> usize {
    l.store().entries().expect("entries").len()
}

// ---- choosing and reading the language ----

#[test]
fn nothing_chosen_means_english_with_a_marker() {
    let l = ledger();
    let c = current(&l);
    assert_eq!(c.lang, Lang::English);
    assert_eq!(c.source, Source::NotChosenYet);
}

#[test]
fn the_owner_choice_is_kept_and_the_last_choice_wins() {
    let mut l = ledger();
    choose(&mut l, &scanner(), NOW, Role::Owner, Lang::Indonesian).expect("choose id");
    assert_eq!(
        current(&l),
        Current {
            lang: Lang::Indonesian,
            source: Source::Chosen
        }
    );
    choose(&mut l, &scanner(), NOW, Role::Owner, Lang::English).expect("choose en");
    assert_eq!(
        current(&l),
        Current {
            lang: Lang::English,
            source: Source::Chosen
        }
    );
    choose(&mut l, &scanner(), NOW, Role::Owner, Lang::Indonesian).expect("choose id again");
    assert_eq!(current(&l).lang, Lang::Indonesian);
}

#[test]
fn choosing_the_same_language_again_writes_nothing() {
    let mut l = ledger();
    choose(&mut l, &scanner(), NOW, Role::Owner, Lang::Indonesian).expect("first");
    let n = entry_count(&l);
    assert!(n > 0);
    choose(&mut l, &scanner(), NOW, Role::Owner, Lang::Indonesian).expect("again");
    assert_eq!(entry_count(&l), n);
}

#[test]
fn only_the_owner_chooses_and_nothing_changes_otherwise() {
    for role in [Role::Manager, Role::Staff, Role::Viewer] {
        let mut l = ledger();
        assert_eq!(
            choose(&mut l, &scanner(), NOW, role, Lang::Indonesian),
            Err(ChoiceError::WrongRole)
        );
        assert_eq!(entry_count(&l), 0);
        assert_eq!(current(&l).source, Source::NotChosenYet);
    }
}

#[test]
fn no_clock_means_no_choice_is_saved() {
    let mut l = ledger();
    assert_eq!(
        choose(&mut l, &scanner(), None, Role::Owner, Lang::Indonesian),
        Err(ChoiceError::ClockUnavailable)
    );
    assert_eq!(entry_count(&l), 0);
}

#[test]
fn an_unreadable_ledger_shows_english_and_saves_nothing() {
    let mut l = ledger();
    choose(&mut l, &scanner(), NOW, Role::Owner, Lang::Indonesian).expect("choose");
    let mut broken = l.store().stored.clone();
    broken[0]
        .fields_mut()
        .insert("ref".into(), "language:en".into());
    l.store_mut().stored = broken;
    let c = current(&l);
    assert_eq!((c.lang, c.source), (Lang::English, Source::Unreadable));
    assert_eq!(
        choose(&mut l, &scanner(), NOW, Role::Owner, Lang::Indonesian),
        Err(ChoiceError::NotSaved)
    );
}

#[test]
fn a_failed_write_keeps_the_old_language() {
    let mut l = Ledger::open(MemoryStore {
        stored: vec![],
        fail_writes: true,
    })
    .expect("open");
    assert_eq!(
        choose(&mut l, &scanner(), NOW, Role::Owner, Lang::Indonesian),
        Err(ChoiceError::NotSaved)
    );
    assert_eq!(current(&l).source, Source::NotChosenYet);
}

#[test]
fn the_receipt_holds_only_the_language_code() {
    let mut l = ledger();
    choose(&mut l, &scanner(), NOW, Role::Owner, Lang::Indonesian).expect("choose");
    let entries = l.store().entries().expect("entries");
    let text = serde_json::to_string(&entries[0].fields()).expect("json");
    assert!(text.contains("language:id"));
    assert!(!text.contains("Ani Contoh"));
}

#[test]
fn settings_values_parse_in_either_language() {
    assert_eq!(parse_code(" EN "), Some(Lang::English));
    assert_eq!(parse_code("English"), Some(Lang::English));
    assert_eq!(parse_code("inggris"), Some(Lang::English));
    assert_eq!(parse_code("id"), Some(Lang::Indonesian));
    assert_eq!(parse_code("Bahasa Indonesia"), Some(Lang::Indonesian));
    assert_eq!(parse_code("fr"), None);
    assert_eq!(parse_code(""), None);
    assert_eq!(code(Lang::English), "en");
    assert_eq!(code(Lang::Indonesian), "id");
}

// ---- every INC-2 owner line, in both languages ----

fn hold_with(reason: HoldReason, remaining: Option<u64>) -> spend_limit::Hold {
    spend_limit::Hold { reason, remaining }
}

#[test]
fn every_inc2_line_reads_in_the_chosen_language_without_a_fallback() {
    let budget = Budget {
        cap: 100_000,
        settled: 100_000,
        reserved: 0,
    };
    let cap_held = hold_with(HoldReason::CapReached, Some(0));
    let price_held = hold_with(HoldReason::UnknownPrice, None);
    let paused_held = hold_with(HoldReason::Paused, None);
    let past = HoldError::PastDeadline;
    let ledger_err = HoldError::Ledger;
    let wrong_answer = AnswerError::WrongRole;
    let not_waiting = AnswerError::NotWaiting;
    let pause_wrong = PauseError::WrongRole;
    let pause_none = PauseError::NotPaused;
    let inbox = [
        InboxBlock::NoOwner,
        InboxBlock::OtherOwner,
        InboxBlock::WrongLanguage,
    ];
    let day = [
        DailyBlock::NoOwner,
        DailyBlock::OtherOwner,
        DailyBlock::WrongLanguage,
    ];
    let cards = [
        P2Block::NotHeld,
        P2Block::PastDeadline,
        P2Block::NoClock,
        P2Block::Stale,
        P2Block::MixedLanguage,
    ];
    let scope_stop = ScopeRefusal {
        workflow_id: "rent-reminders".into(),
        violations: vec![],
        receipt: ReceiptState::AlreadyOpen,
        card: None,
    };
    let scope_errors = [
        ScopeError::WrongRole,
        ScopeError::ClockUnavailable,
        ScopeError::NoPasskey,
        ScopeError::BadScope,
    ];
    let mut surfaces: Vec<Surface> = vec![
        Surface::ScopeRefused(&scope_stop),
        Surface::ReviewRefused(&past),
        Surface::ReviewRefused(&ledger_err),
        Surface::RoleRefused(Role::Viewer),
        Surface::PauseBlocked(PauseBlock::Paused),
        Surface::PauseBlocked(PauseBlock::Unreadable),
        Surface::PauseRefused(&pause_wrong),
        Surface::PauseRefused(&pause_none),
        Surface::AnswerRefused(&wrong_answer),
        Surface::AnswerRefused(&not_waiting),
        Surface::BudgetHeld(&cap_held, Some(&budget)),
        Surface::BudgetHeld(&price_held, None),
        Surface::BudgetHeld(&paused_held, None),
        Surface::ExplainFirst,
    ];
    surfaces.extend(scope_errors.iter().map(Surface::ScopeApprovalRefused));
    surfaces.extend(inbox.iter().map(Surface::InboxBlocked));
    surfaces.extend(day.iter().map(Surface::DayBlocked));
    surfaces.extend(cards.iter().map(Surface::CardBlocked));
    surfaces.extend(
        [
            CapError::WrongRole,
            CapError::ClockUnavailable,
            CapError::NoPasskey,
            CapError::Receipt,
        ]
        .map(Surface::BudgetRefused),
    );
    surfaces.extend(
        [
            ChoiceError::WrongRole,
            ChoiceError::ClockUnavailable,
            ChoiceError::NotSaved,
        ]
        .map(Surface::LanguageRefused),
    );

    for s in &surfaces {
        let mut en = desk(Lang::English);
        let mut id = desk(Lang::Indonesian);
        let (e, i) = (en.render(s), id.render(s));
        assert!(!e.trim().is_empty() && !i.trim().is_empty(), "{s:?}");
        assert_ne!(e, i, "{s:?} must differ between languages");
        assert!(
            en.fallbacks().is_empty() && id.fallbacks().is_empty(),
            "{s:?}"
        );
        assert!(en.fallback_notice().is_none() && id.fallback_notice().is_none());
        for t in [&e, &i] {
            assert_eq!(contains_jargon(t), None, "{s:?}: {t}");
        }
    }
}

#[test]
fn a_surface_says_the_same_thing_the_existing_helper_says() {
    let mut en = desk(Lang::English);
    let mut id = desk(Lang::Indonesian);
    assert_eq!(
        en.render(&Surface::InboxBlocked(&InboxBlock::OtherOwner)),
        InboxBlock::OtherOwner.owner_message(Lang::English)
    );
    assert_eq!(
        id.render(&Surface::InboxBlocked(&InboxBlock::OtherOwner)),
        InboxBlock::OtherOwner.owner_message(Lang::Indonesian)
    );
    let past = HoldError::PastDeadline;
    assert_eq!(
        en.render(&Surface::ReviewRefused(&past)),
        past.owner_message()
    );
    assert_eq!(
        id.render(&Surface::ReviewRefused(&past)),
        past.owner_message_indonesian()
    );
}

#[test]
fn the_spend_card_question_follows_the_choice() {
    let budget = Budget {
        cap: 50_000,
        settled: 50_000,
        reserved: 0,
    };
    let held = hold_with(HoldReason::CapReached, Some(0));
    for lang in LANGS {
        let expected = spend_limit::hold_card(&held, Some(&budget), lang)
            .expect("card")
            .question;
        assert_eq!(
            desk(lang).render(&Surface::BudgetHeld(&held, Some(&budget))),
            expected
        );
    }
}

// ---- missing translation ----

#[test]
fn a_missing_indonesian_line_shows_marked_english_and_is_recorded_once() {
    let line = Line::new("rent_note", "Your rent reminder is ready.", None);
    let mut d = desk(Lang::Indonesian);
    let first = d.show(&line);
    assert!(first.contains("Your rent reminder is ready."));
    assert!(first.starts_with("(In English)"));
    assert_eq!(d.show(&line), first);
    assert_eq!(d.fallbacks(), ["rent_note"]);
    let notice = d.fallback_notice().expect("notice");
    assert!(notice.contains("belum diterjemahkan"));
}

#[test]
fn a_blank_indonesian_line_counts_as_missing() {
    let line = Line::new("invoice_note", "The invoice nudge is queued.", Some("   "));
    let shown = line.show(Lang::Indonesian);
    assert!(shown.fell_back);
    assert_eq!(shown.lang, Lang::English);
    assert!(shown.text.contains("The invoice nudge is queued."));
}

#[test]
fn english_readers_never_see_a_fallback_for_a_missing_indonesian_line() {
    let line = Line::new("rent_note", "Your rent reminder is ready.", None);
    let mut d = desk(Lang::English);
    assert_eq!(d.show(&line), "Your rent reminder is ready.");
    assert!(d.fallbacks().is_empty());
    assert!(d.fallback_notice().is_none());
}

#[test]
fn a_missing_english_line_shows_marked_indonesian() {
    let line = Line::new("rent_note", "  ", Some("Pengingat sewa sudah siap."));
    let shown = line.show(Lang::English);
    assert!(shown.fell_back);
    assert_eq!(shown.lang, Lang::Indonesian);
    assert!(shown.text.starts_with("(Dalam bahasa Indonesia)"));
    assert!(shown.text.contains("Pengingat sewa sudah siap."));
}

#[test]
fn a_line_with_no_text_shows_a_neutral_sentence_never_blank() {
    let line = Line::new("empty_note", "", None);
    for lang in LANGS {
        let mut d = desk(lang);
        let text = d.show(&line);
        assert!(!text.trim().is_empty());
        assert_eq!(contains_jargon(&text), None);
        assert_eq!(d.fallbacks(), ["empty_note"]);
    }
    let blank_id = Line::new("empty_note", "", Some(""));
    assert!(blank_id.show(Lang::Indonesian).fell_back);
}

#[test]
fn a_found_translation_is_not_marked() {
    let line = Line::new(
        "rent_note",
        "Your rent reminder is ready.",
        Some("Pengingat sewa sudah siap."),
    );
    let shown = line.show(Lang::Indonesian);
    assert!(!shown.fell_back);
    assert_eq!(shown.text, "Pengingat sewa sudah siap.");
    assert_eq!(shown.lang, Lang::Indonesian);
}

#[test]
fn several_fallbacks_are_recorded_in_the_order_met() {
    let mut d = desk(Lang::Indonesian);
    d.show(&Line::new("b_line", "B", None));
    d.show(&Line::new("a_line", "A", None));
    d.show(&Line::new("b_line", "B", None));
    assert_eq!(d.fallbacks(), ["b_line", "a_line"]);
}

// ---- builders follow the choice ----

fn inbox_item(lang: Lang) -> Owned<InboxHold> {
    let (q, s) = match lang {
        Lang::English => ("Approve rent-reminders?", "Remind tenants about rent."),
        Lang::Indonesian => ("Setujui rent-reminders?", "Ingatkan penyewa soal sewa."),
    };
    Owned::new(
        ME,
        InboxHold {
            hold: Hold {
                rulebook_id: "rent-reminders".into(),
                version_hash: V1.into(),
                held_at: 1_797_814_000,
                deadline: 1_797_814_000 + DEADLINE_SECS,
                state: HoldState::Open,
                reminded: false,
            },
            lang,
            question: q.into(),
            summary: s.into(),
            impact: "Tenants receive a monthly note.".into(),
            risk: "A wrong rule could send an unwanted note.".into(),
            cost: "Rp0".into(),
            explain_first: "Reeve checks every rule first.".into(),
            checks_passed: true,
            version_changed: false,
            access: AccessScope::OwnerAndManager,
        },
    )
}

#[test]
fn the_inbox_is_built_in_the_chosen_language_and_switches_with_it() {
    let mut l = ledger();
    for chosen in [Lang::Indonesian, Lang::English] {
        choose(&mut l, &scanner(), NOW, Role::Owner, chosen).expect("choose");
        let lang = current(&l).lang;
        assert_eq!(lang, chosen);
        let holds = [inbox_item(lang)];
        let view = build(InboxInput {
            owner: ME,
            role: Role::Owner,
            lang,
            now: NOW,
            holds: &holds,
        })
        .expect("view in the chosen language");
        let text = view.text();
        match lang {
            Lang::English => assert!(text.contains("Approve rent-reminders?")),
            Lang::Indonesian => assert!(text.contains("Setujui rent-reminders?")),
        }
    }
}

#[test]
fn an_item_in_the_old_language_is_refused_and_the_refusal_follows_the_choice() {
    let mut l = ledger();
    choose(&mut l, &scanner(), NOW, Role::Owner, Lang::Indonesian).expect("choose");
    let lang = current(&l).lang;
    let stale = [inbox_item(Lang::English)];
    let block = build(InboxInput {
        owner: ME,
        role: Role::Owner,
        lang,
        now: NOW,
        holds: &stale,
    })
    .expect_err("an English item in an Indonesian view is refused");
    assert_eq!(block, InboxBlock::WrongLanguage);
    let mut d = LanguageDesk::new(current(&l));
    assert_eq!(
        d.render(&Surface::InboxBlocked(&block)),
        InboxBlock::WrongLanguage.owner_message(Lang::Indonesian)
    );
}

#[test]
fn the_choice_survives_a_reopen_of_the_same_records() {
    let mut l = ledger();
    choose(&mut l, &scanner(), NOW, Role::Owner, Lang::Indonesian).expect("choose");
    let reopened = Ledger::open(MemoryStore {
        stored: l.store().stored.clone(),
        fail_writes: false,
    })
    .expect("reopen");
    assert_eq!(current(&reopened).lang, Lang::Indonesian);
    assert_eq!(current(&reopened).source, Source::Chosen);
}
