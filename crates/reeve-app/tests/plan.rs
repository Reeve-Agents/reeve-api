//! T-WF-950, T-WF-954, T-WF-955: what a plan sends, what is not a plan, and that its check sees its faults.

use reeve_app::parts::{ListId, Misfit, Parts, Rows, Side, Weekday, What, When, Whom, WEEK};
use reeve_app::plan::{Both, Item, Person, Plan, PlanError, Row, World, FORMAT};
use reeve_app::plan_check::{check, plan_of, version, Checked};
use reeve_control::schedule::Date;
use reeve_verify::freeze::Frozen;
use reeve_verify::Lang;
use std::collections::BTreeSet;

const AT: &str = "2027-01-15T01:00:00.000Z";

fn plan(id: &str, when: When, whom: Whom, what: What) -> Plan {
    Plan {
        format: FORMAT,
        id: id.into(),
        language: Lang::Indonesian,
        parts: Parts {
            name: Both::new("A name", "Satu nama"),
            when,
            minute: 8 * 60,
            place: whom.place(),
            whom,
            what,
        },
        by: None,
        figures: Vec::new(),
    }
}

fn text(message: &str) -> What {
    What::Text {
        message: format!("{message} Dibuat dengan bantuan AI."),
    }
}

fn due(days: u8, side: Side) -> When {
    When::Due {
        thing: Both::new("the rent", "sewa"),
        days,
        side,
    }
}

fn people(aliases: &[&str]) -> Whom {
    Whom::People {
        people: aliases.iter().map(|a| a.to_string()).collect(),
    }
}

fn rows(list: ListId, only: &[&str]) -> Rows {
    Rows {
        list,
        only: only.iter().map(|a| a.to_string()).collect(),
    }
}

fn rent() -> Plan {
    let what = text("Halo {name}, sewa {amount} jatuh tempo {due_date}.");
    plan(
        "rent-reminders",
        due(3, Side::Before),
        people(&["K01", "K02"]),
        what,
    )
}

/// The other kinds, each as an owner would have it.
fn others() -> [Plan; 6] {
    let owner = || Whom::Owner;
    [
        plan(
            "late",
            due(3, Side::After),
            people(&["K01", "K02"]),
            text("Halo {name}, {amount} sudah lewat jatuh tempo {due_date}."),
        ),
        plan(
            "who-is-late",
            due(3, Side::After),
            owner(),
            text("Belum bayar sejak {due_date}:\n{rows}\nTotal {total}\n"),
        ),
        plan(
            "post",
            When::Weekly {
                on: [Weekday::Mon].into(),
            },
            Whom::Page,
            text("Promo kue hari ini, {date}."),
        ),
        plan(
            "month-end",
            When::Monthly { on: 31 },
            owner(),
            text("Waktunya tutup buku, {date}."),
        ),
        plan(
            "pay",
            When::Monthly { on: 25 },
            owner(),
            What::Draft {
                message: "Draf gaji {date}\n{rows}\nTotal: {total}\n(Dibuat dengan bantuan AI)"
                    .into(),
                rows: rows(ListId::Pay, &[]),
            },
        ),
        plan(
            "stock",
            When::Low {
                rows: rows(ListId::Stock, &[]),
            },
            owner(),
            text("Hampir habis, {date}:\n{rows}\n"),
        ),
    ]
}

fn say(p: &mut Plan, words: &str) {
    match &mut p.parts.what {
        What::Text { message } | What::Draft { message, .. } => *message = words.into(),
    }
}

fn set_days(p: &mut Plan, new: u8) {
    if let When::Due { days, .. } = &mut p.parts.when {
        *days = new;
    }
}

fn set_people(p: &mut Plan, aliases: &[&str]) {
    p.parts.whom = people(aliases);
}

fn person(alias: &str, name: &str, due_day: u8, amount: u64) -> Person {
    Person {
        phone: None,
        email: None,
        agreed: None,
        was: Default::default(),
        erased: false,
        keys: Default::default(),
        alias: alias.into(),
        name: name.into(),
        due_day,
        amount,
        paid: BTreeSet::new(),
        paid_days: Default::default(),
        paid_kept: Default::default(),
        held: Default::default(),
        since: None,
    }
}

fn row(id: &str, name: &str, number: u64, limit: Option<u64>) -> Row {
    let mut row = Row {
        id: id.into(),
        name: name.into(),
        number: u64::MAX,
        unit: limit.map(|_| "kg".to_string()),
        limit: None,
        shortages: 0,
    };
    row.set(number, limit);
    row
}

/// What a run makes with these lists, told nothing yet.
fn run(plan: &Plan, day: Date, people: &[Person], stock: &[Row], pay: &[Row]) -> Vec<Item> {
    let told = &BTreeSet::new();
    plan.run_on(
        day,
        &World {
            people,
            stock,
            pay,
            told,
        },
    )
}

fn date(year: i64, month: u32, day: u32) -> Date {
    Date { year, month, day }
}

fn who(plan: &Plan, day: Date, people: &[Person]) -> Vec<String> {
    let run = run(plan, day, people, &[], &[]);
    run.into_iter().map(|r| r.to).collect()
}

#[test]
fn the_reminder_goes_out_that_many_days_before_and_says_so() {
    let people = [
        person("K01", "Contoh Satu", 1, 1_500_000),
        person("K02", "Contoh Dua", 31, 900_000),
    ];
    let run = run(&rent(), date(2027, 1, 29), &people, &[], &[]);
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
    let run = run(&rent(), date(2027, 1, 29), &[p], &[], &[]);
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
        move |p: &mut Plan| say(p, &t)
    };
    type Change = Box<dyn Fn(&mut Plan)>;
    let cases: Vec<(PlanError, Change)> = vec![
        (Id, Box::new(|p| p.id = "Rent Reminders".into())),
        (Id, Box::new(|p| p.id = String::new())),
        (Id, Box::new(|p| p.format = 1)),
        (Name, Box::new(|p| p.parts.name.id = " ".into())),
        (Name, Box::new(|p| p.parts.name.en = "x\ny".into())),
        (Parts(Misfit::Days), Box::new(|p| set_days(p, 29))),
        (
            Parts(Misfit::Place),
            Box::new(|p| p.parts.whom = Whom::Owner),
        ),
        (Time, Box::new(|p| p.parts.minute = 8 * 60 - 1)),
        (Time, Box::new(|p| p.parts.minute = 24 * 60)),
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
        (NoPeople, Box::new(|p| set_people(p, &[]))),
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
    for days in [0, 1, 3, 14, 27, 28] {
        for (language, message) in texts {
            for (side, many) in [(Side::Before, 1), (Side::Before, 9), (Side::After, 2)] {
                let aliases: Vec<String> = (1..=many).map(|n| format!("K{n:02}")).collect();
                let aliases: Vec<&str> = aliases.iter().map(String::as_str).collect();
                let days = if side == Side::After {
                    days.max(1)
                } else {
                    days
                };
                let mut plan = rent();
                plan.language = language;
                plan.parts.when = due(days, side);
                plan.parts.minute = 9 * 60 + 30;
                say(&mut plan, message);
                set_people(&mut plan, &aliases);
                all_seen(&plan);
            }
        }
    }
}

/// Nothing is wrong with the plan, and the checker notices every way of breaking it.
fn all_seen(plan: &Plan) -> u32 {
    let c = check(plan).unwrap();
    let what = format!("{plan:#?}");
    assert_eq!(c.findings, [""; 0], "{what}");
    assert_eq!(c.caught, c.planted, "{what}");
    assert!(c.passed() && c.messages > 0, "{what}");
    c.planted
}

/// How many ways of breaking it exist for each kind. A way that goes missing shows here.
#[test]
fn every_kind_passes_and_every_planted_fault_is_seen() {
    let planted: Vec<(String, u32)> = [rent()]
        .into_iter()
        .chain(others())
        .map(|p| (p.id.clone(), all_seen(&p)))
        .collect();
    let planted: Vec<(&str, u32)> = planted.iter().map(|(id, n)| (id.as_str(), *n)).collect();
    assert_eq!(
        planted,
        [
            ("rent-reminders", 13),
            ("late", 14),
            ("who-is-late", 14),
            ("post", 9),
            ("month-end", 10),
            ("pay", 12),
            ("stock", 12),
        ]
    );
}

#[test]
fn the_other_choices_of_a_schedule_and_a_list_pass_too() {
    let [_, late, post, end, pay, stock] = others();
    for on in 1..=31 {
        let mut p = end.clone();
        p.parts.when = When::Monthly { on };
        all_seen(&p);
    }
    for on in [
        vec![Weekday::Sun],
        vec![Weekday::Mon, Weekday::Tue],
        WEEK.to_vec(),
    ] {
        let mut p = post.clone();
        p.parts.when = When::Weekly {
            on: on.into_iter().collect(),
        };
        all_seen(&p);
    }
    let mut p = late.clone();
    p.parts.when = due(0, Side::Before);
    all_seen(&p);
    let mut p = stock.clone();
    p.parts.when = When::Low {
        rows: rows(ListId::Stock, &["stock-3"]),
    };
    all_seen(&p);
    let mut p = pay.clone();
    if let What::Draft { rows: of, .. } = &mut p.parts.what {
        *of = rows(ListId::Pay, &["pay-1", "pay-2"]);
    }
    all_seen(&p);
    // In English, and without the places.
    for mut p in others() {
        p.language = Lang::English;
        say(&mut p, "{rows} Made with AI assistance.");
        if !p.parts.places().contains(&"{rows}") {
            say(&mut p, "A few words. Made with AI assistance.");
        }
        all_seen(&p);
    }
}

#[test]
fn a_text_for_the_owner_says_what_it_is_about_and_each_place_has_its_own_tool() {
    for mut p in others() {
        if p.parts.places().contains(&"{rows}") {
            say(&mut p, "Ada kabar. Dibuat dengan bantuan AI.");
            assert_eq!(p.check(), Err(PlanError::Text), "{}", p.id);
        }
    }
    let [_, _, post, _, pay, _] = others();
    let tools = [rent(), post, pay].map(|p| {
        let (frozen, _) = version(&p, None, AT).unwrap();
        let apps = frozen.bundle().tools.apps();
        apps.into_iter().collect::<Vec<_>>().join(" ")
    });
    assert_eq!(tools, ["mock_chat", "mock_page", "owner_inbox"]);
}

#[test]
fn a_reminder_after_the_due_day_is_about_the_date_that_passed() {
    let [late, who_is_late, ..] = others();
    let mut paid = person("K01", "Contoh Satu", 1, 1_500_000);
    let two = person("K02", "Contoh Dua", 1, 900_000);
    let day = date(2027, 2, 4);
    let both = [paid.clone(), two.clone()];
    assert_eq!(who(&late, day, &both), ["K01", "K02"]);
    assert_eq!(who(&late, date(2027, 2, 3), &both), [""; 0]);
    // The 31st of a February is its last day, so three days later is the 3rd of March.
    let end = [person("K01", "Contoh Satu", 31, 5)];
    assert_eq!(who(&late, date(2027, 3, 3), &end), ["K01"]);
    assert_eq!(who(&late, date(2027, 1, 3), &end), ["K01"]);
    // Paid, or not on the list then: nobody asks.
    paid.paid.insert("2027-02-01".into());
    let mut new = two.clone();
    new.since = Some("2027-02-02".into());
    assert_eq!(who(&late, day, &[paid.clone(), new.clone()]), [""; 0]);
    new.since = Some("2027-02-01".into());
    assert_eq!(who(&late, day, &[new]), ["K02"]);
    // The owner gets one text about everyone who still owes something.
    let three = person("K03", "Contoh Tiga", 1, 250_500);
    let told = run(&who_is_late, day, &[paid.clone(), two, three], &[], &[]);
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].to, "owner");
    assert_eq!(
        told[0].text,
        "Belum bayar sejak 1 Februari 2027:\nContoh Dua: Rp900.000\nContoh Tiga: Rp250.500\nTotal Rp1.150.500\n Dibuat dengan bantuan AI."
    );
    assert_eq!(run(&who_is_late, day, &[paid], &[], &[]), []);
}

#[test]
fn a_repeating_text_comes_on_its_days_only() {
    let [_, _, post, end, pay, _] = others();
    let on = |p: &Plan, days: std::ops::RangeInclusive<u32>, month| -> Vec<u32> {
        let staff = [row("pay-1", "Pekerja Satu", 2_500_000, None)];
        days.filter(|d| !run(p, date(2027, month, *d), &[], &[], &staff).is_empty())
            .collect()
    };
    // 1 February 2027 is a Monday.
    assert_eq!(on(&post, 1..=28, 2), [1, 8, 15, 22]);
    assert_eq!(on(&end, 1..=28, 2), [28]);
    assert_eq!(on(&end, 1..=31, 3), [31]);
    assert_eq!(on(&pay, 1..=31, 3), [25]);
    let text = run(&post, date(2027, 2, 1), &[], &[], &[]);
    assert_eq!((text.len(), text[0].to.as_str()), (1, "page"));
    assert_eq!(
        text[0].text,
        "Promo kue hari ini, 1 Februari 2027. Dibuat dengan bantuan AI."
    );
}

#[test]
fn a_draft_adds_up_the_list_and_is_nothing_without_one() {
    let [.., pay, _] = others();
    let staff = [
        row("pay-1", "Pekerja Satu", 2_500_000, None),
        row("pay-2", "Pekerja {total}", 2_200_000, None),
    ];
    let day = date(2027, 2, 25);
    let made = run(&pay, day, &[], &[], &staff);
    assert_eq!(
        made[0].text,
        "Draf gaji 25 Februari 2027\nPekerja Satu: Rp2.500.000\nPekerja {total}: Rp2.200.000\nTotal: Rp4.700.000\n(Dibuat dengan bantuan AI)"
    );
    assert_eq!(made[0].amounts, [2_500_000, 2_200_000, 4_700_000]);
    assert_eq!(run(&pay, day, &[], &[], &[]), []);
}

#[test]
fn a_shortage_is_told_once_and_again_only_after_there_was_enough() {
    let [.., stock] = others();
    let day = date(2027, 2, 2);
    let mut flour = row("stock-1", "Tepung", 8, Some(10));
    let sugar = row("stock-2", "Gula", 25, Some(5));
    let all = |flour: &Row, told: &BTreeSet<String>| {
        let stock_rows = [flour.clone(), sugar.clone()];
        let world = World {
            people: &[],
            stock: &stock_rows,
            pay: &[],
            told,
        };
        stock.run_on(day, &world)
    };
    let mut told = BTreeSet::new();
    let first = all(&flour, &told);
    assert_eq!(
        first[0].text,
        "Hampir habis, 2 Februari 2027:\nTepung: 8 kg (batas 10 kg)\n Dibuat dengan bantuan AI."
    );
    told.extend(first[0].about.clone());
    assert_eq!(all(&flour, &told), []);
    // Even fewer is the same shortage.
    flour.set(3, Some(10));
    assert_eq!(all(&flour, &told), []);
    flour.set(11, Some(10));
    assert_eq!(all(&flour, &told), []);
    // At the limit is too few, and this is a new one.
    flour.set(10, Some(10));
    assert_eq!(all(&flour, &told).len(), 1);
    // Another limit can start a shortage or end it.
    flour.set(10, Some(9));
    assert_eq!(all(&flour, &told), []);
    assert_eq!(flour.shortages, 2);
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
    let changes: [fn(&mut Plan); 8] = [
        |p| *p = p.sent_by("mock-two"),
        |p| set_days(p, 4),
        |p| p.parts.minute = 9 * 60,
        |p| say(p, &p.message().replace("Halo", "Hai")),
        |p| p.parts.name.id = "Pengingat".into(),
        |p| p.parts.when = due(3, Side::After),
        |p| p.id = "invoices".into(),
        |p| set_people(p, &["K01", "K02", "K03"]),
    ];
    for (n, change) in changes.iter().enumerate() {
        let mut other = plan.clone();
        change(&mut other);
        let (other, _) = version(&other, Some(frozen.hash().into()), AT).unwrap();
        assert_ne!(other.hash(), frozen.hash(), "change {n}");
        assert_eq!(other.parent(), Some(frozen.hash()));
    }
}

/// T-WF-961: another way to the customers is another version, and the practice chat is the version it
/// always was.
#[test]
fn the_way_to_the_customers_is_part_of_the_version() {
    let plan = rent();
    let old = serde_json::to_value(&plan).unwrap();
    assert!(old.get("by").is_none(), "{old}");
    let other = plan.sent_by("mock-two");
    assert_eq!(other.channel(), "mock-two");
    assert_eq!(other.sent_by("mock"), plan);
    let scope = other.scope(&"1".repeat(64));
    assert_eq!(scope.channels, BTreeSet::from(["mock-two".into()]));
    let version = |p: &Plan| version(p, None, AT).unwrap().0;
    let tools = |p: &Plan| version(p).bundle().tools.clone();
    assert_ne!(tools(&other), tools(&plan));
    assert_eq!(plan_of(&version(&other)), Some(other));
    // One way has one spelling, and it is not one of the owner's own places.
    for by in ["mock", "mock-page", "owner-inbox", "", "Mock Two"] {
        let wrong = Plan {
            by: Some(by.into()),
            ..plan.clone()
        };
        assert_eq!(wrong.check(), Err(PlanError::Id), "{by}");
    }
    // The page and the inbox have only their own.
    for plan in others() {
        if plan.people().is_empty() {
            assert_eq!(plan.sent_by("mock-two"), plan);
            let wrong = Plan {
                by: Some("mock-two".into()),
                ..plan
            };
            assert_eq!(wrong.check(), Err(PlanError::Id));
        }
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
    assert_eq!(&scope.recipients, rent().people());
    assert_eq!(scope.channels, BTreeSet::from(["mock".into()]));
    assert_eq!((scope.limits.max_messages, scope.limits.max_amount), (4, 0));
    // The page and the owner's inbox are other places, and nobody else is there.
    let [_, _, post, _, pay, _] = others();
    for (plan, step, channel, reader) in [
        (post, "outbound_message", "mock-page", "page"),
        (pay, "other", "owner-inbox", "owner"),
    ] {
        let scope = plan.scope(&"1".repeat(64));
        assert_eq!(scope.steps, BTreeSet::from([step.into()]));
        assert_eq!(scope.channels, BTreeSet::from([channel.into()]));
        assert_eq!(scope.recipients, BTreeSet::from([reader.into()]));
        assert_eq!((scope.limits.max_messages, scope.limits.max_amount), (2, 0));
    }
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
