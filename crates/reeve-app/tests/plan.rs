//! T-WF-950: what a plan sends, what is not a plan, and that its check sees its faults.

use reeve_app::plan::{Both, Person, Plan, PlanError, FORMAT};
use reeve_app::plan_check::{check, plan_of, version, Checked, FAULTS};
use reeve_control::schedule::Date;
use reeve_verify::freeze::Frozen;
use reeve_verify::Lang;
use std::collections::BTreeSet;

const AT: &str = "2027-01-15T01:00:00.000Z";

fn rent() -> Plan {
    Plan {
        format: FORMAT,
        id: "rent-reminders".into(),
        name: Both::new("Rent reminders", "Pengingat sewa"),
        thing: Both::new("the rent", "sewa"),
        days_before: 3,
        minute: 8 * 60,
        language: Lang::Indonesian,
        message: "Halo {name}, sewa {amount} jatuh tempo {due_date}. Dibuat dengan bantuan AI."
            .into(),
        people: BTreeSet::from(["K01".into(), "K02".into()]),
    }
}

fn person(alias: &str, name: &str, due_day: u8, amount: u64) -> Person {
    Person {
        alias: alias.into(),
        name: name.into(),
        due_day,
        amount,
        paid: BTreeSet::new(),
    }
}

fn date(year: i64, month: u32, day: u32) -> Date {
    Date { year, month, day }
}

fn who(plan: &Plan, day: Date, people: &[Person]) -> Vec<String> {
    let run = plan.run_on(day, people);
    run.into_iter().map(|r| r.alias).collect()
}

#[test]
fn the_reminder_goes_out_that_many_days_before_and_says_so() {
    let people = [
        person("K01", "Contoh Satu", 1, 1_500_000),
        person("K02", "Contoh Dua", 31, 900_000),
    ];
    let run = rent().run_on(date(2027, 1, 29), &people);
    assert_eq!(run.len(), 1);
    assert_eq!(
        run[0].text,
        "Halo Contoh Satu, sewa Rp1.500.000 jatuh tempo 1 Februari 2027. Dibuat dengan bantuan AI."
    );
    // Over the end of a year, and the last day of a short month.
    assert_eq!(who(&rent(), date(2026, 12, 29), &people), ["K01"]);
    assert_eq!(who(&rent(), date(2027, 2, 25), &people), ["K02"]);
    assert_eq!(who(&rent(), date(2028, 2, 26), &people), ["K02"]);
    assert_eq!(who(&rent(), date(2027, 2, 24), &people), [""; 0]);
}

#[test]
fn who_paid_who_is_not_on_the_list_and_who_owes_nothing_gets_nothing() {
    let day = date(2027, 1, 29);
    let mut paid = person("K01", "Contoh Satu", 1, 1_500_000);
    paid.paid.insert("2027-02-01".into());
    let others = [
        person("K02", "Contoh Dua", 1, 0),
        person("K03", "Contoh Tiga", 1, 5),
    ];
    assert_eq!(who(&rent(), day, &[paid.clone()]), [""; 0]);
    assert_eq!(who(&rent(), day, &others), [""; 0]);
    // The next month is not paid yet.
    assert_eq!(who(&rent(), date(2027, 2, 26), &[paid]), ["K01"]);
}

#[test]
fn a_name_is_written_as_it_is() {
    let p = person("K01", "{amount} {due_date}", 1, 1_500_000);
    let run = rent().run_on(date(2027, 1, 29), &[p]);
    assert!(run[0]
        .text
        .starts_with("Halo {amount} {due_date}, sewa Rp1.500.000"));
}

#[test]
fn what_is_not_a_plan_is_refused_with_the_reason() {
    use PlanError::*;
    let label = "Dibuat dengan bantuan AI.";
    let text = |t: &str| {
        let t = t.to_string();
        move |p: &mut Plan| p.message = t.clone()
    };
    type Change = Box<dyn Fn(&mut Plan)>;
    let cases: Vec<(PlanError, Change)> = vec![
        (Id, Box::new(|p| p.id = "Rent Reminders".into())),
        (Id, Box::new(|p| p.id = String::new())),
        (Id, Box::new(|p| p.format = 2)),
        (Name, Box::new(|p| p.name.id = " ".into())),
        (Name, Box::new(|p| p.thing.en = "x\ny".into())),
        (DaysBefore, Box::new(|p| p.days_before = 29)),
        (Time, Box::new(|p| p.minute = 8 * 60 - 1)),
        (Time, Box::new(|p| p.minute = 24 * 60)),
        (Text, Box::new(text(""))),
        (Text, Box::new(text("Halo {name}."))),
        (Text, Box::new(text(&format!("{}{label}", "a".repeat(600))))),
        (Place, Box::new(text(&format!("Halo {{nama}}. {label}")))),
        (Place, Box::new(text(&format!("Halo {{name. {label}")))),
        (Claim, Box::new(text(&format!("Bayar Rp500.000. {label}")))),
        (
            Claim,
            Box::new(text(&format!("Buka https://example.com {label}"))),
        ),
        (NoPeople, Box::new(|p| p.people.clear())),
    ];
    for (n, (why, change)) in cases.iter().enumerate() {
        let mut plan = rent();
        change(&mut plan);
        assert_eq!(plan.check(), Err(*why), "case {n}");
        assert!(version(&plan, None, AT).is_err());
        for lang in [Lang::English, Lang::Indonesian] {
            assert!(!why.message(lang).is_empty());
        }
    }
    assert_eq!(rent().check(), Ok(()));
}

#[test]
fn every_good_plan_passes_and_every_planted_fault_is_seen() {
    let texts = [
        (
            Lang::Indonesian,
            "Halo {name}, {amount} jatuh tempo {due_date}. Dibuat dengan bantuan AI.",
        ),
        (
            Lang::English,
            "Hello {name}, {amount} is due on {due_date}. Made with AI assistance.",
        ),
        (
            Lang::English,
            "A reminder about your plan. Made with AI assistance.",
        ),
    ];
    for days_before in [0, 1, 3, 14, 27, 28] {
        for (language, message) in texts {
            for people in [1, 2, 9] {
                let plan = Plan {
                    days_before,
                    language,
                    message: message.into(),
                    minute: 9 * 60 + 30,
                    people: (1..=people).map(|n| format!("K{n:02}")).collect(),
                    ..rent()
                };
                let c = check(&plan).unwrap();
                assert_eq!(c.findings, [""; 0], "{days_before} {message} {people}");
                assert_eq!(c.caught, c.planted, "{days_before} {message} {people}");
                let without_places = if message.contains('{') { 0 } else { 3 };
                assert_eq!(c.planted as usize, FAULTS - without_places);
                assert!(c.passed() && c.messages > 0);
            }
        }
    }
}

#[test]
fn a_version_holds_the_whole_plan_and_every_change_is_another_version() {
    let plan = rent();
    let (frozen, _) = version(&plan, None, AT).unwrap();
    let back = Frozen::from_json(&frozen.to_json()).unwrap();
    assert_eq!(plan_of(&back), Some(plan.clone()));
    // The time of the check is not part of it.
    let later = version(&plan, None, "2027-01-16T01:00:00.000Z").unwrap().0;
    assert_eq!(later.hash(), frozen.hash());
    let changes: [fn(&mut Plan); 7] = [
        |p| p.days_before = 4,
        |p| p.minute = 9 * 60,
        |p| p.message = p.message.replace("Halo", "Hai"),
        |p| p.name.id = "Pengingat".into(),
        |p| p.thing.en = "the invoice".into(),
        |p| p.id = "invoices".into(),
        |p| {
            p.people.insert("K03".into());
        },
    ];
    for (n, change) in changes.iter().enumerate() {
        let mut other = plan.clone();
        change(&mut other);
        let (other, _) = version(&other, Some(frozen.hash().into()), AT).unwrap();
        assert_ne!(other.hash(), frozen.hash(), "change {n}");
        assert_eq!(other.parent(), Some(frozen.hash()));
    }
}

#[test]
fn a_version_made_for_another_planner_does_not_run() {
    let (frozen, _) = version(&rent(), None, AT).unwrap();
    let mut draft = reeve_verify::freeze::Draft::new(frozen.bundle().clone());
    draft.bundle.code = "reeve-app/planner-0".into();
    let mut proof = frozen.attachments().clone();
    proof.bundle_hash = draft.bundle_hash().unwrap();
    draft.attach(proof);
    let old = Frozen::freeze(&draft).unwrap();
    assert_eq!(plan_of(&old), None);
}

#[test]
fn a_yes_covers_these_people_this_channel_and_one_message_each_and_one_repeat() {
    let scope = rent().scope(&"1".repeat(64));
    assert_eq!(scope.recipients, rent().people);
    assert_eq!(scope.channels, BTreeSet::from(["mock".into()]));
    assert_eq!((scope.limits.max_messages, scope.limits.max_amount), (4, 0));
}

#[test]
fn one_finding_or_one_missed_fault_is_not_a_pass() {
    let checked = |findings: &[&'static str], planted, caught| {
        let messages = 5;
        Checked {
            findings: findings.to_vec(),
            planted,
            caught,
            messages,
        }
        .passed()
    };
    assert!(checked(&[], 12, 12));
    assert!(!checked(&["something"], 12, 12));
    assert!(!checked(&[], 12, 11));
    assert!(!checked(&[], 0, 0));
}
