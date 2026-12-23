//! T-UX-900: the owner's daily view data, for one owner only.
//!
//! Every value is invented. No clock, network or model is used.

use reeve_control::approval_hold::{ApprovalHolds, DEADLINE_SECS};
use reeve_control::cost_card::CostInput;
use reeve_control::daily_view::{
    build, check_view, headings, DailyBlock, DailyInput, DailyView, Money, Owned, Problem,
    ProblemKind, MAX_ACTIVITY,
};
use reeve_control::history::{Counts, Nouns, RunKind, RunRecord};
use reeve_control::p2_card::{build as build_card, P2Card, P2Input};
use reeve_control::version_summary::{summarize, Summary};
use reeve_receipts::{Entry, Ledger, MemoryStore, PiiScanner};
use reeve_verify::{append_audit, AuditResult, Lang};
use reeve_workflow::copy::Bill;
use reeve_workflow::predicates::Predicate;
use reeve_workflow::recipe::TriggerBlock;
use reeve_workflow::triggers::Trigger;

const T: u64 = 1_800_000_000;
const V1: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const V2: &str = "2222222222222222222222222222222222222222222222222222222222222222";
const V3: &str = "3333333333333333333333333333333333333333333333333333333333333333";
const LANGS: [Lang; 2] = [Lang::English, Lang::Indonesian];
const ME: &str = "owner-1";
const OTHER: &str = "owner-2";

fn summary(hash: &str, lang: Lang) -> Summary {
    let block = TriggerBlock {
        trigger: Trigger::Schedule {
            interval_minutes: 1440,
            minute_wib: 480,
        },
        all: vec![Predicate::Unpaid, Predicate::ThreeDaysBefore],
    };
    summarize(hash, &block, Bill::Rent, lang).expect("summary")
}

fn entries(hash: &str) -> Vec<Entry> {
    let mut l = Ledger::open(MemoryStore::default()).expect("open");
    append_audit(
        &mut l,
        &PiiScanner::new(["K03"]),
        &AuditResult {
            at: "2026-12-21T08:00:00Z",
            run_id: "run-1",
            version_hash: hash,
            passed: true,
            score: 100,
            counts: None,
            suite_version: None,
        },
    )
    .expect("append");
    l.store().stored.clone()
}

/// A real held card, held at `at`, so its deadline is `at + 1 day`.
fn card(hash: &str, at: u64, lang: Lang) -> P2Card {
    let mut holds = ApprovalHolds::in_memory();
    holds.hold("rent-reminders", hash, Some(at)).expect("hold");
    build_card(P2Input {
        version_hash: hash,
        summary: &summary(hash, lang),
        entries: &entries(hash),
        planted: 6,
        cost: CostInput::free_code(),
        holds: &holds,
        now: Some(at + 60),
        lang,
    })
    .expect("card")
}

fn run(id: &str, at: &str, kind: RunKind) -> RunRecord {
    RunRecord {
        run_id: id.to_string(),
        at: at.to_string(),
        kind,
        reason: None,
        counts: match kind {
            RunKind::Sent => Some(Counts {
                reminded: 3,
                skipped: 1,
                problems: 0,
            }),
            _ => None,
        },
        receipt_hash: format!("hash-{id}"),
    }
}

fn problem(subject: &str, kind: ProblemKind) -> Problem {
    Problem {
        subject: subject.to_string(),
        kind,
    }
}

fn money(balance: Option<u64>, stale: bool) -> Money {
    Money { balance, stale }
}

struct Day {
    decisions: Vec<Owned<P2Card>>,
    activity: Vec<Owned<RunRecord>>,
    problems: Vec<Owned<Problem>>,
    money: Option<Owned<Money>>,
}

impl Day {
    fn empty() -> Day {
        Day {
            decisions: vec![],
            activity: vec![],
            problems: vec![],
            money: None,
        }
    }

    fn mixed(lang: Lang) -> Day {
        Day {
            decisions: vec![
                Owned::new(ME, card(V2, T + 7200, lang)),
                Owned::new(ME, card(V1, T, lang)),
            ],
            activity: vec![
                Owned::new(ME, run("r1", "2026-12-20T08:00:00+07:00", RunKind::Sent)),
                Owned::new(ME, run("r2", "2026-12-21T08:00:00+07:00", RunKind::Skipped)),
                Owned::new(ME, run("r3", "2026-12-19T08:00:00+07:00", RunKind::Failed)),
            ],
            problems: vec![
                Owned::new(ME, problem("Rent reminders", ProblemKind::Missed(2))),
                Owned::new(ME, problem("Invoice reminders", ProblemKind::Stopped)),
            ],
            money: Some(Owned::new(ME, money(Some(1_500_000), false))),
        }
    }

    fn view(&self, owner: &str, lang: Lang, now: Option<u64>) -> Result<DailyView, DailyBlock> {
        build(DailyInput {
            owner,
            lang,
            now,
            nouns: &Nouns::default(),
            decisions: &self.decisions,
            activity: &self.activity,
            problems: &self.problems,
            money: self.money.as_ref(),
        })
    }
}

#[test]
fn an_empty_day_says_so_and_asks_nothing() {
    for lang in LANGS {
        let v = Day::empty().view(ME, lang, Some(T)).expect("view");
        assert!(v.decisions.is_empty() && v.activity.is_empty() && v.attention.is_empty());
        assert!(v.prompt.is_none());
        assert!(v.default_line.contains(match lang {
            Lang::English => "nothing is approved or sent",
            Lang::Indonesian => "tidak ada yang disetujui atau dikirim",
        }));
        assert!(v.summary_line.contains(match lang {
            Lang::English => "Nothing needs you today",
            Lang::Indonesian => "tidak ada yang perlu Anda urus",
        }));
        assert!(check_view(&v).is_empty(), "{:?}", check_view(&v));
    }
}

#[test]
fn a_failure_only_day_shows_the_failures_first_and_asks_no_decision() {
    for lang in LANGS {
        let mut d = Day::empty();
        d.problems = vec![
            Owned::new(ME, problem("Rent reminders", ProblemKind::Missed(1))),
            Owned::new(ME, problem("Invoice reminders", ProblemKind::Stopped)),
        ];
        d.activity = vec![Owned::new(
            ME,
            run("r3", "2026-12-19T08:00:00+07:00", RunKind::Failed),
        )];
        let v = d.view(ME, lang, Some(T)).expect("view");
        assert!(v.decisions.is_empty() && v.prompt.is_none());
        assert!(
            v.activity.is_empty(),
            "a failed run is shown once, as a failure"
        );
        assert_eq!(v.attention.len(), 3);
        // stopped, then missed, then the failed run
        assert!(v.attention[0].text.starts_with("Invoice reminders"));
        assert!(v.attention[1].text.starts_with("Rent reminders"));
        assert_eq!(v.attention[0].receipt_link, None);
        assert_eq!(
            v.attention[2].receipt_link.as_deref(),
            Some("/receipts/hash-r3")
        );
        assert!(v.summary_line.contains('3'));
        assert!(check_view(&v).is_empty(), "{:?}", check_view(&v));
    }
}

#[test]
fn a_mixed_day_has_every_part_in_the_owners_language() {
    for lang in LANGS {
        let v = Day::mixed(lang).view(ME, lang, Some(T + 60)).expect("view");
        assert_eq!(v.decisions.len(), 2);
        assert_eq!(v.activity.len(), 2, "the failed run is not activity");
        assert_eq!(v.attention.len(), 3);
        let p = v.prompt.as_ref().expect("prompt");
        assert_eq!(p.options.len(), 3);
        assert_eq!(p.options.iter().filter(|o| o.recommended).count(), 1);
        assert!(p.options[0].recommended);
        assert!(v.money_line.contains(match lang {
            Lang::English => "Rp1,500,000",
            Lang::Indonesian => "Rp1.500.000",
        }));
        assert!(v.decisions.iter().all(|d| d.can_approve));
        assert!(check_view(&v).is_empty(), "{:?}", check_view(&v));
    }
    let en = Day::mixed(Lang::English)
        .view(ME, Lang::English, Some(T))
        .unwrap();
    let id = Day::mixed(Lang::Indonesian)
        .view(ME, Lang::Indonesian, Some(T))
        .unwrap();
    assert_eq!(en.prompt.unwrap().question, "Review today's decisions?");
    assert_eq!(id.prompt.unwrap().question, "Tinjau keputusan hari ini?");
    assert_ne!(en.title, id.title);
    assert_ne!(headings(Lang::English), headings(Lang::Indonesian));
}

#[test]
fn one_item_of_another_owner_refuses_the_whole_view() {
    let lang = Lang::English;
    let mut cases: Vec<Day> = Vec::new();
    let mut d = Day::mixed(lang);
    d.decisions[0].owner = OTHER.to_string();
    cases.push(d);
    let mut d = Day::mixed(lang);
    d.activity[1].owner = OTHER.to_string();
    cases.push(d);
    let mut d = Day::mixed(lang);
    d.problems[0].owner = OTHER.to_string();
    cases.push(d);
    let mut d = Day::mixed(lang);
    d.money = Some(Owned::new(OTHER, money(Some(9_000_000), false)));
    cases.push(d);
    for d in cases {
        assert_eq!(d.view(ME, lang, Some(T)), Err(DailyBlock::OtherOwner));
    }
    // Asking for the other owner's day with this owner's items is refused too.
    assert_eq!(
        Day::mixed(lang).view(OTHER, lang, Some(T)),
        Err(DailyBlock::OtherOwner)
    );
    for lang in LANGS {
        let msg = DailyBlock::OtherOwner.owner_message(lang);
        assert!(!msg.contains(OTHER) && !msg.contains(ME));
        assert!(msg.to_lowercase().contains(match lang {
            Lang::English => "nothing was approved or sent",
            Lang::Indonesian => "tidak ada yang disetujui atau dikirim",
        }));
    }
}

#[test]
fn an_empty_owner_scope_and_a_card_in_another_language_are_refused() {
    assert_eq!(
        Day::empty().view("  ", Lang::English, None),
        Err(DailyBlock::NoOwner)
    );
    let d = Day::mixed(Lang::Indonesian);
    assert_eq!(
        d.view(ME, Lang::English, Some(T)),
        Err(DailyBlock::WrongLanguage)
    );
}

#[test]
fn the_order_does_not_depend_on_the_input_order() {
    for lang in LANGS {
        let a = Day::mixed(lang);
        let mut b = Day::mixed(lang);
        b.decisions.reverse();
        b.activity.reverse();
        b.problems.reverse();
        let va = a.view(ME, lang, Some(T)).unwrap();
        assert_eq!(va, b.view(ME, lang, Some(T)).unwrap());
        // soonest deadline first, newest activity first
        assert!(va.decisions[0].deadline < va.decisions[1].deadline);
        assert_eq!(va.decisions[0].version_hash, V1);
        assert_eq!(va.activity[0].receipt_link, "/receipts/hash-r2");
    }
}

#[test]
fn equal_times_still_give_one_order() {
    let lang = Lang::English;
    let mut a = Day::empty();
    a.decisions = vec![
        Owned::new(ME, card(V3, T, lang)),
        Owned::new(ME, card(V1, T, lang)),
        Owned::new(ME, card(V2, T, lang)),
    ];
    a.activity = vec![
        Owned::new(ME, run("b", "2026-12-21T08:00:00+07:00", RunKind::Sent)),
        Owned::new(ME, run("a", "2026-12-21T08:00:00+07:00", RunKind::Sent)),
    ];
    let mut b = Day::empty();
    b.decisions = a.decisions.iter().rev().cloned().collect();
    b.activity = a.activity.iter().rev().cloned().collect();
    let va = a.view(ME, lang, None).unwrap();
    assert_eq!(va, b.view(ME, lang, None).unwrap());
    let hashes: Vec<&str> = va
        .decisions
        .iter()
        .map(|d| d.version_hash.as_str())
        .collect();
    assert_eq!(hashes, [V1, V2, V3]);
    assert_eq!(va.activity[0].receipt_link, "/receipts/hash-a");
}

#[test]
fn a_closed_question_is_left_out() {
    let lang = Lang::English;
    let d = Day::mixed(lang);
    // V1 closes at T + DEADLINE_SECS, V2 two hours later.
    let v = d.view(ME, lang, Some(T + DEADLINE_SECS)).unwrap();
    assert_eq!(v.decisions.len(), 1);
    assert_eq!(v.decisions[0].version_hash, V2);
    let v = d.view(ME, lang, Some(T + DEADLINE_SECS + 7200)).unwrap();
    assert!(v.decisions.is_empty() && v.prompt.is_none());
    // No clock: nothing is dropped.
    assert_eq!(d.view(ME, lang, None).unwrap().decisions.len(), 2);
}

#[test]
fn a_missing_or_stale_figure_never_reads_as_zero() {
    for lang in LANGS {
        let words = match lang {
            Lang::English => "unavailable",
            Lang::Indonesian => "tidak tersedia",
        };
        let mut d = Day::empty();
        for m in [
            None,
            Some(Owned::new(ME, money(None, false))),
            Some(Owned::new(ME, money(Some(0), true))),
            Some(Owned::new(ME, money(Some(2_000_000), true))),
        ] {
            d.money = m;
            let v = d.view(ME, lang, None).unwrap();
            assert!(v.money_line.contains(words), "{}", v.money_line);
            assert!(!v.money_line.contains("Rp"), "{}", v.money_line);
            assert!(check_view(&v).is_empty());
        }
        // A fresh zero is a real zero.
        d.money = Some(Owned::new(ME, money(Some(0), false)));
        assert!(d.view(ME, lang, None).unwrap().money_line.contains("Rp0"));
    }
}

#[test]
fn a_card_with_a_missing_part_cannot_be_approved_from_the_view() {
    let lang = Lang::English;
    let mut c = card(V1, T, lang);
    c.summary.clear();
    let mut d = Day::empty();
    d.decisions = vec![Owned::new(ME, c)];
    let v = d.view(ME, lang, None).unwrap();
    assert!(!v.decisions[0].can_approve);
}

#[test]
fn activity_is_limited_to_the_newest_few() {
    let lang = Lang::English;
    let mut d = Day::empty();
    d.activity = (10..20)
        .map(|day| {
            Owned::new(
                ME,
                run(
                    &format!("r{day}"),
                    &format!("2026-12-{day}T08:00:00+07:00"),
                    RunKind::Sent,
                ),
            )
        })
        .collect();
    let v = d.view(ME, lang, None).unwrap();
    assert_eq!(v.activity.len(), MAX_ACTIVITY);
    assert_eq!(v.activity[0].receipt_link, "/receipts/hash-r19");
}

#[test]
fn the_view_names_only_this_owner() {
    let v = Day::mixed(Lang::English)
        .view(ME, Lang::English, Some(T))
        .unwrap();
    assert_eq!(v.owner, ME);
    assert!(!v.text().contains(OTHER));
}

#[test]
fn the_checker_catches_a_technical_word_and_a_missing_question() {
    let lang = Lang::English;
    let mut v = Day::mixed(lang).view(ME, lang, None).unwrap();
    v.attention[0].text = "The webhook failed".to_string();
    v.prompt = None;
    let bad = check_view(&v);
    assert!(bad.iter().any(|b| b.contains("webhook")), "{bad:?}");
    assert!(bad.iter().any(|b| b.contains("no question")), "{bad:?}");
}

#[test]
fn a_message_the_customer_stopped_is_on_the_day_in_plain_words() {
    let nouns = Nouns::default();
    for (lang, words) in [
        (
            Lang::English,
            "K01: 2 messages were not sent. The customer asked us to stop",
        ),
        (
            Lang::Indonesian,
            "K01: 2 pesan tidak dikirim. Pelanggan meminta kami berhenti mengirim pesan",
        ),
    ] {
        let view = build(DailyInput {
            owner: ME,
            lang,
            now: Some(T),
            nouns: &nouns,
            decisions: &[],
            activity: &[],
            problems: &[Owned::new(ME, problem("K01", ProblemKind::CustomerStop(2)))],
            money: None,
        })
        .unwrap();
        assert!(view.text().contains(words), "{}", view.text());
        assert!(check_view(&view).is_empty(), "{:?}", check_view(&view));
    }
}
