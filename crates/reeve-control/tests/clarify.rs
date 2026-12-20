//! T-DC-800: one clarifying question at a time, with the seven P2 fields and plain context behind
//! "Explain first". Every value here is invented. Nothing calls a model.

use reeve_control::clarify::{
    build, check_card, explain_label, sample_spec, ClarifySpec, Outcome, Queue, Reply, Text,
    MAX_ANSWERS, MIN_ANSWERS,
};
use reeve_control::p2_defs::{check, OnSilence, Undo};
use reeve_verify::Lang;

const LANGS: [Lang; 2] = [Lang::English, Lang::Indonesian];

fn second() -> ClarifySpec {
    let mut s = sample_spec();
    s.name = "clarify_invoice_day".to_string();
    s.question = Text::new(
        "Which day should invoice reminders go out?",
        "Hari apa pengingat tagihan dikirim?",
    );
    s.answers = vec![Text::new("Monday", "Senin"), Text::new("Friday", "Jumat")];
    s
}

#[test]
fn sample_card_is_valid_in_both_languages() {
    for lang in LANGS {
        let card = build(&sample_spec(), lang);
        assert_eq!(check_card(&card), Vec::<String>::new(), "{lang:?}");
        assert_eq!(check(&card.template), Vec::<String>::new(), "{lang:?}");
    }
}

#[test]
fn question_is_under_20_words_and_buttons_are_3_to_4() {
    for lang in LANGS {
        let t = build(&sample_spec(), lang).template;
        assert!(t.question.split_whitespace().count() < 20);
        assert!(t.question.ends_with('?'));
        assert!((MIN_ANSWERS + 1..=MAX_ANSWERS + 1).contains(&t.choices.len()));
        assert!((2..=4).contains(&t.choices.len()));
    }
}

#[test]
fn all_seven_p2_fields_are_filled() {
    for lang in LANGS {
        let t = build(&sample_spec(), lang).template;
        for (name, v) in [
            ("reason", &t.reason),
            ("impact", &t.impact),
            ("risk", &t.risk),
            ("cost", &t.cost),
            ("explain", &t.explain_first),
            ("silence", &t.silence_after),
        ] {
            assert!(!v.trim().is_empty(), "{name} empty in {lang:?}");
        }
        assert_eq!(t.on_silence, OnSilence::Wait);
        assert_eq!(t.undo, Undo::Minutes(60));
        assert_eq!(t.choices.iter().filter(|c| c.recommended).count(), 1);
    }
}

#[test]
fn explain_first_is_last_and_never_recommended() {
    for lang in LANGS {
        let card = build(&sample_spec(), lang);
        let last = card.template.choices.last().unwrap();
        assert_eq!(last.label, explain_label(lang));
        assert!(!last.recommended);
        assert_eq!(card.answers().len(), 3);
        assert_eq!(card.answers().iter().filter(|c| c.recommended).count(), 1);
        assert!(card.answers()[0].recommended);
    }
}

#[test]
fn explain_first_gives_context_and_changes_nothing() {
    for lang in LANGS {
        let mut q = Queue::new();
        q.ask(sample_spec());
        let before = q.current(lang).unwrap();
        let out = q.reply(Reply::ExplainFirst, lang);
        assert_eq!(
            out,
            Outcome::Explained {
                context: before.explain().to_string()
            }
        );
        assert!(!before.explain().is_empty());
        let after = q.current(lang).unwrap();
        assert_eq!(before, after, "options and recommendation must not move");
        assert_eq!(q.waiting(), 1);
    }
}

#[test]
fn only_one_question_is_shown_at_a_time() {
    let mut q = Queue::new();
    q.ask(sample_spec());
    q.ask(second());
    assert_eq!(q.waiting(), 2);
    assert_eq!(
        q.current(Lang::English).unwrap().template.name,
        "clarify_reminder_days"
    );
    // Explain and silence keep the first question on screen.
    q.reply(Reply::ExplainFirst, Lang::English);
    assert_eq!(q.reply(Reply::Silence, Lang::English), Outcome::AskAgain);
    assert_eq!(
        q.current(Lang::English).unwrap().template.name,
        "clarify_reminder_days"
    );
    // Answering closes it and only then the next one shows.
    let out = q.reply(Reply::Answer(1), Lang::English);
    assert_eq!(
        out,
        Outcome::Answered {
            name: "clarify_reminder_days".to_string(),
            answer: "1 day before".to_string()
        }
    );
    assert_eq!(q.waiting(), 1);
    assert_eq!(
        q.current(Lang::Indonesian).unwrap().template.name,
        "clarify_invoice_day"
    );
}

#[test]
fn answers_are_in_the_owners_language() {
    let mut q = Queue::new();
    q.ask(sample_spec());
    match q.reply(Reply::Answer(2), Lang::Indonesian) {
        Outcome::Answered { answer, .. } => assert_eq!(answer, "7 hari sebelum"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn empty_queue_and_unknown_answer_are_rejected() {
    let mut q = Queue::new();
    assert!(q.current(Lang::English).is_none());
    assert_eq!(q.reply(Reply::Answer(0), Lang::English), Outcome::Rejected);
    q.ask(sample_spec());
    assert_eq!(q.reply(Reply::Answer(3), Lang::English), Outcome::Rejected);
    assert_eq!(q.waiting(), 1, "a bad answer does not close the question");
}

// Planted defects: the checker must catch each one.

fn planted(f: impl Fn(&mut ClarifySpec)) -> Vec<String> {
    let mut spec = sample_spec();
    f(&mut spec);
    check_card(&build(&spec, Lang::English))
}

#[test]
fn planted_long_question_is_caught() {
    let bad = planted(|s| {
        s.question = Text::new(
            "How many days before the rent is due should Reeve send a gentle reminder to every tenant who has not yet paid this month?",
            "x?",
        )
    });
    assert!(!bad.is_empty());
}

#[test]
fn planted_answer_counts_are_caught() {
    assert!(!planted(|s| s.answers = vec![Text::new("Only one", "Satu")]).is_empty());
    assert!(!planted(|s| {
        s.answers = (0..4)
            .map(|i| Text::new(&format!("A{i}"), &format!("B{i}")))
            .collect()
    })
    .is_empty());
}

#[test]
fn planted_missing_fields_are_caught() {
    for f in [
        (|s: &mut ClarifySpec| s.impact = Text::new("", "")) as fn(&mut ClarifySpec),
        |s| s.risk = Text::new("", ""),
        |s| s.cost = Text::new("", ""),
        |s| s.reason = Text::new("", ""),
        |s| s.explain = Text::new("", ""),
        |s| s.silence_after = Text::new("", ""),
    ] {
        assert!(!planted(f).is_empty());
    }
}

#[test]
fn planted_recommendation_defects_are_caught() {
    // The recommendation points past the answers: no answer is recommended.
    assert!(!planted(|s| s.recommended = 9).is_empty());
}

#[test]
fn planted_jargon_is_caught() {
    assert!(!planted(|s| s.risk = Text::new("The webhook may fail.", "x")).is_empty());
    assert!(!planted(|s| s.impact = Text::new("The audit receipt is stored.", "x")).is_empty());
}

#[test]
fn planted_missing_translation_is_caught() {
    let mut spec = sample_spec();
    spec.risk = Text::new("Fine in English.", "");
    assert!(!check_card(&build(&spec, Lang::Indonesian)).is_empty());
    assert!(check_card(&build(&spec, Lang::English)).is_empty());
}
