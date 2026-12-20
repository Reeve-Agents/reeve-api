//! T-AG-812 and T-AG-814: what the owner says when declining, and every blocked message, reach the
//! next build.
//!
//! All values are invented. The recipes are rent reminders only as an example; the same code serves
//! an invoice, a bill, a subscription notice or a post.

use reeve_api::requests::RequestStore;
use reeve_builder::context::{attach_saved, BuilderContext, Declaration};
use reeve_builder::lessons::{
    LessonError, LessonSource, LessonStore, MonitorError, RecipeMonitor, MAX_LESSONS_IN_CONTEXT,
    MAX_REASON_CHARS,
};
use reeve_builder::sources::{SeededConnectors, SeededPacks};
use reeve_receipts::{Ledger, MemoryStore, PiiScanner};
use reeve_verify::validator::Facts;
use reeve_verify::{draft_hash, Gate, GateError, SaveError, Saved};
use reeve_workflow::copy::contains_jargon;

const T: i64 = 1_797_814_800;
const VERSION_2: &str = "9f2c0a41d1e5b7c3a8f60d2e4b9a7c15e3d8f0a62b4c9e1d7a5f3b8c0e2d4a61";
const VERSION_3: &str = "3b7e5d9a1c4f8e0b2d6a9c3f7e1b5d8a0c4f2e6b9d3a7c1f5e8b0d4a2c6f9e31";

const GOOD: &str =
    "Halo, sewa kamar K01 sebesar Rp1.250.000 jatuh tempo 2027-01-01. Dibuat dengan bantuan AI.";
const WRONG_PRICE: &str =
    "Halo, sewa kamar K01 sebesar Rp9.999.000 jatuh tempo 2027-01-01. Dibuat dengan bantuan AI.";
const DISCOUNT: &str = "Halo, ada diskon 50% untuk kamar K01. Dibuat dengan bantuan AI.";

fn context() -> BuilderContext {
    let mut s = RequestStore::in_memory();
    s.save("owner-1", "O01", "remind tenants before rent is due", T)
        .unwrap();
    attach_saved(
        &s,
        "REQ-0001",
        &Declaration::seeded(),
        &SeededPacks,
        &SeededConnectors,
    )
    .unwrap()
}

fn facts() -> Facts {
    Facts {
        prices: vec![1_250_000],
        max_length: 300,
        ..Facts::default()
    }
}

fn blocked_codes(facts: &Facts, draft: &str) -> Vec<String> {
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let scanner = PiiScanner::new(["Ani Contoh"]);
    match Gate::new(facts).check(
        &mut ledger,
        &scanner,
        "2026-12-01T09:00:00.000Z",
        "run-1",
        draft,
    ) {
        Err(GateError::Failed(codes)) => codes,
        other => panic!("expected the Gate to block this draft: {other:?}"),
    }
}

// ---- T-AG-812 ----

#[test]
fn a_decline_with_a_reason_is_kept_with_its_source_date_and_version() {
    let mut store = LessonStore::in_memory();
    let lesson = store
        .record_decline(
            "recipe-1",
            VERSION_2,
            Some("  too early, make it 2 days before  "),
            T,
        )
        .unwrap()
        .unwrap()
        .clone();
    assert_eq!(lesson.id, "LES-0001");
    assert_eq!(lesson.reason, "too early, make it 2 days before");
    assert_eq!(lesson.source, LessonSource::OwnerDecline);
    assert_eq!(lesson.declined_version, VERSION_2);
    assert_eq!(lesson.recorded_at, "2026-12-21T08:00:00+07:00");
    assert_eq!(store.all(), [lesson]);
}

#[test]
fn the_lesson_appears_in_the_next_draft_context_and_links_to_the_declined_version() {
    let mut store = LessonStore::in_memory();
    store
        .record_decline(
            "recipe-1",
            VERSION_2,
            Some("too early, make it 2 days before"),
            T,
        )
        .unwrap();
    // Before the lesson is added, the Builder sees none.
    assert!(context().lessons.is_empty());
    let ctx = context().with_lessons(&store, "recipe-1");
    assert_eq!(ctx.lessons.len(), 1);
    assert_eq!(ctx.lessons[0].declined_version, VERSION_2);
    assert_eq!(ctx.lessons[0].reason, "too early, make it 2 days before");
    let json = serde_json::to_string(&ctx).unwrap();
    assert!(json.contains("too early, make it 2 days before"));
    assert!(json.contains(VERSION_2));
    assert!(!json.contains("owner-1"));
}

#[test]
fn a_decline_without_a_reason_makes_no_lesson() {
    let mut store = LessonStore::in_memory();
    assert_eq!(
        store.record_decline("recipe-1", VERSION_2, None, T),
        Ok(None)
    );
    assert_eq!(
        store.record_decline("recipe-1", VERSION_2, Some("   "), T),
        Ok(None)
    );
    assert!(store.all().is_empty());
    assert!(context()
        .with_lessons(&store, "recipe-1")
        .lessons
        .is_empty());
}

#[test]
fn lessons_stay_with_their_own_recipe() {
    let mut store = LessonStore::in_memory();
    store
        .record_decline("recipe-1", VERSION_2, Some("use a friendlier greeting"), T)
        .unwrap();
    store
        .record_decline("recipe-2", VERSION_3, Some("send after 9am"), T)
        .unwrap();
    let ctx = context().with_lessons(&store, "recipe-2");
    assert_eq!(ctx.lessons.len(), 1);
    assert_eq!(ctx.lessons[0].reason, "send after 9am");
}

#[test]
fn the_same_reason_for_the_same_version_is_kept_once() {
    let mut store = LessonStore::in_memory();
    for _ in 0..3 {
        store
            .record_decline("recipe-1", VERSION_2, Some("make it shorter"), T)
            .unwrap();
    }
    assert_eq!(store.all().len(), 1);
}

#[test]
fn only_the_newest_lessons_reach_the_draft() {
    let mut store = LessonStore::in_memory();
    for n in 0..MAX_LESSONS_IN_CONTEXT + 3 {
        store
            .record_decline(
                "recipe-1",
                VERSION_2,
                Some(&format!("change number {n}")),
                T,
            )
            .unwrap();
    }
    let ctx = context().with_lessons(&store, "recipe-1");
    assert_eq!(ctx.lessons.len(), MAX_LESSONS_IN_CONTEXT);
    assert_eq!(ctx.lessons[0].reason, "change number 3");
    assert_eq!(
        ctx.lessons.last().unwrap().reason,
        format!("change number {}", MAX_LESSONS_IN_CONTEXT + 2)
    );
}

#[test]
fn a_phone_number_in_a_reason_is_masked_before_it_is_stored() {
    let mut store = LessonStore::in_memory();
    let lesson = store
        .record_decline(
            "recipe-1",
            VERSION_2,
            Some("do not message 0812 3456 7890 before the 25th"),
            T,
        )
        .unwrap()
        .unwrap();
    assert_eq!(
        lesson.reason,
        "do not message 0000 0000 0000 before the 25th"
    );
}

#[test]
fn a_bad_decline_is_refused_in_plain_words() {
    let mut store = LessonStore::in_memory();
    let no_version = store
        .record_decline("recipe-1", " ", Some("too early"), T)
        .unwrap_err();
    assert_eq!(no_version, LessonError::MissingVersion);
    let long = "x".repeat(MAX_REASON_CHARS + 1);
    let too_long = store
        .record_decline("recipe-1", VERSION_2, Some(&long), T)
        .unwrap_err();
    assert_eq!(
        too_long,
        LessonError::ReasonTooLong {
            chars: MAX_REASON_CHARS + 1
        }
    );
    for e in [
        no_version,
        too_long,
        LessonError::Storage("disk full".into()),
    ] {
        assert_eq!(contains_jargon(&e.to_string()), None, "{e}");
    }
    assert!(store.all().is_empty());
}

#[test]
fn lessons_survive_a_restart() {
    let dir = std::env::temp_dir().join(format!("reeve-lessons-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("lessons.jsonl");
    let _ = std::fs::remove_file(&path);
    {
        let mut store = LessonStore::open(&path).unwrap();
        store
            .record_decline(
                "recipe-1",
                VERSION_2,
                Some("too early, make it 2 days before"),
                T,
            )
            .unwrap();
    }
    let again = LessonStore::open(&path).unwrap();
    assert_eq!(again.all().len(), 1);
    assert_eq!(again.all()[0].declined_version, VERSION_2);
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- T-AG-814 ----

#[test]
fn a_blocked_draft_adds_one_to_the_count_and_makes_a_runnable_case() {
    let facts = facts();
    let gate = Gate::new(&facts);
    let mut monitor = RecipeMonitor::new("recipe-1");
    assert_eq!(monitor.blocked_total(), 0);
    let codes = blocked_codes(&facts, WRONG_PRICE);
    let record = monitor
        .record_blocked(&gate, VERSION_2, WRONG_PRICE, &codes)
        .unwrap();
    assert_eq!(record.recipe_total, 1);
    assert_eq!(record.version_total, 1);
    assert_eq!(record.case, Ok(Saved::New));
    assert_eq!(monitor.blocked_total(), 1);
    // The case is real: it replays against the current checks and is still refused.
    let case = &monitor.suite().cases()[0];
    assert_eq!(case.id, draft_hash(WRONG_PRICE));
    let replay = monitor.suite().require_all_caught(&gate).unwrap();
    assert_eq!((replay.ran, replay.still_caught), (1, 1));
}

#[test]
fn the_saved_case_catches_a_later_recipe_change_that_lets_it_through() {
    let facts = facts();
    let mut monitor = RecipeMonitor::new("recipe-1");
    monitor
        .record_blocked(
            &Gate::new(&facts),
            VERSION_2,
            WRONG_PRICE,
            &blocked_codes(&facts, WRONG_PRICE),
        )
        .unwrap();
    // A changed recipe that now accepts the wrong price.
    let loose = Facts {
        prices: vec![1_250_000, 9_999_000],
        ..facts
    };
    let err = monitor
        .suite()
        .require_all_caught(&Gate::new(&loose))
        .unwrap_err();
    assert_eq!(err.count, 1);
}

#[test]
fn every_blocked_draft_counts_per_recipe_and_per_version() {
    let facts = facts();
    let gate = Gate::new(&facts);
    let mut monitor = RecipeMonitor::new("recipe-1");
    for (version, draft) in [
        (VERSION_2, WRONG_PRICE),
        (VERSION_2, DISCOUNT),
        (VERSION_3, WRONG_PRICE),
    ] {
        monitor
            .record_blocked(&gate, version, draft, &blocked_codes(&facts, draft))
            .unwrap();
    }
    assert_eq!(monitor.blocked_total(), 3);
    assert_eq!(monitor.blocked_for(VERSION_2), 2);
    assert_eq!(monitor.blocked_for(VERSION_3), 1);
    assert_eq!(monitor.blocked_for("unseen"), 0);
    // Two different texts, one repeat: two cases, three counts.
    assert_eq!(monitor.suite().cases().len(), 2);
}

#[test]
fn the_same_blocked_text_again_counts_but_is_not_saved_twice() {
    let facts = facts();
    let gate = Gate::new(&facts);
    let mut monitor = RecipeMonitor::new("recipe-1");
    let codes = blocked_codes(&facts, WRONG_PRICE);
    monitor
        .record_blocked(&gate, VERSION_2, WRONG_PRICE, &codes)
        .unwrap();
    let second = monitor
        .record_blocked(&gate, VERSION_2, WRONG_PRICE, &codes)
        .unwrap();
    assert_eq!(second.case, Ok(Saved::Known));
    assert_eq!(second.recipe_total, 2);
    assert_eq!(monitor.suite().cases().len(), 1);
}

#[test]
fn a_draft_the_recipe_does_not_block_is_refused_and_not_counted() {
    let facts = facts();
    let gate = Gate::new(&facts);
    let mut monitor = RecipeMonitor::new("recipe-1");
    let err = monitor
        .record_blocked(&gate, VERSION_2, GOOD, &["R10".to_string()])
        .unwrap_err();
    assert_eq!(err, MonitorError::NotBlocked);
    let err = monitor
        .record_blocked(&gate, VERSION_2, WRONG_PRICE, &[])
        .unwrap_err();
    assert_eq!(err, MonitorError::NotBlocked);
    assert_eq!(monitor.blocked_total(), 0);
    assert!(monitor.suite().cases().is_empty());
    assert_eq!(contains_jargon(&err.to_string()), None);
}

#[test]
fn a_case_that_cannot_be_kept_safely_still_counts() {
    let facts = facts();
    let gate = Gate::new(&facts);
    let mut monitor = RecipeMonitor::new("recipe-1");
    // The only reason this draft is blocked is the phone number, so masking it would make the case
    // pass. It cannot be saved, but the block is still counted.
    let draft = "Halo, hubungi 08120000001 untuk kamar K01. Dibuat dengan bantuan AI.";
    let codes = blocked_codes(&facts, draft);
    assert_eq!(codes, ["R24"]);
    let record = monitor
        .record_blocked(&gate, VERSION_2, draft, &codes)
        .unwrap();
    assert_eq!(record.case, Err(SaveError::PersonalData));
    assert_eq!(record.recipe_total, 1);
    assert!(monitor.suite().cases().is_empty());
}

#[test]
fn the_count_and_the_cases_survive_a_restart() {
    let facts = facts();
    let gate = Gate::new(&facts);
    let mut monitor = RecipeMonitor::new("recipe-1");
    monitor
        .record_blocked(&gate, VERSION_2, DISCOUNT, &blocked_codes(&facts, DISCOUNT))
        .unwrap();
    let back = RecipeMonitor::from_json(&monitor.to_json().unwrap()).unwrap();
    assert_eq!(back, monitor);
    assert_eq!(back.blocked_for(VERSION_2), 1);
    assert_eq!(back.recipe_id(), "recipe-1");
    assert!(back.suite().require_all_caught(&gate).is_ok());
}
