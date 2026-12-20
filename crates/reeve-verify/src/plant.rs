//! T-VF-804: the Auditor plants known defects into isolated copies of a recipe.
//!
//! The Auditor does not trust a recipe because it reads well. It makes copies, breaks each copy in one
//! known way, and checks that the tests notice. This module makes the copies and tracks them. It does
//! not decide who catches what: [`crate::score`] runs the checks on every copy (T-VF-805, T-VF-806).
//!
//! The defect set matches the TypeScript reference suite: the 20 operators in
//! `docs/06-design/rnd/fixtures/detection/run.ts` and the six mutant kinds in
//! `packages/auditor/src/mutate.ts`. On top of those, five defects named in the T-VF-804 acceptance
//! are planted: a wrong amount, a missed condition, a wrong recipient, a doubled send and a leaked
//! secret. `tests/plant.rs` reads the TypeScript files and fails if a reference defect is missing here.
//!
//! The recipe below is a small stand-in for the general recipe schema. A bundle's recipe part is read
//! into it by `Bundle::planting_copy` (T-AG-809). It fits any "remind someone about something unpaid" case: rent, an invoice, a bill or a
//! subscription. [`run`] is a plain reference interpreter, so each planted copy provably behaves
//! differently from the original on the fixture. A defect that changes nothing is reported by
//! [`equivalent_defects`] instead of being counted as planted.
//!
//! Every fixture value is invented.

use serde::{Deserialize, Serialize};

/// The class of a defect. The first eight are the classes of the TypeScript reference; `Safety` is
/// the sixth mutant kind in `mutate.ts` (a leak or an unsafe send).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Class {
    Boundary,
    Logic,
    Policy,
    Wiring,
    Wording,
    Schedule,
    Missing,
    Formula,
    Safety,
}

impl Class {
    pub const ALL: [Class; 9] = [
        Class::Boundary,
        Class::Logic,
        Class::Policy,
        Class::Wiring,
        Class::Wording,
        Class::Schedule,
        Class::Missing,
        Class::Formula,
        Class::Safety,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Class::Boundary => "boundary",
            Class::Logic => "logic",
            Class::Policy => "policy",
            Class::Wiring => "wiring",
            Class::Wording => "wording",
            Class::Schedule => "schedule",
            Class::Missing => "missing",
            Class::Formula => "formula",
            Class::Safety => "safety",
        }
    }
}

/// Which amount the message states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Basis {
    /// What is due now.
    Due,
    /// The whole balance, including items not yet due.
    Balance,
}

/// Who receives the message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Recipient {
    /// The person the item belongs to.
    Owner,
    /// The person of the next item in the list.
    Next,
}

/// The field the message text names where it should name the amount.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextField {
    Amount,
    Id,
}

/// How a number of values becomes the figure a KPI watches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Aggregate {
    Sum,
    Count,
}

/// When the KPI raises an alert.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direction {
    Below,
    Above,
}

/// A figure the recipe watches, for example money collected in a month.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kpi {
    pub threshold: i64,
    pub aggregate: Aggregate,
    pub alert_when: Direction,
}

/// The recipe copy the Auditor works on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recipe {
    /// Whether the reminder rule fires at all.
    pub enabled: bool,
    /// Days of the month the rule fires on.
    pub fire_days: Vec<u32>,
    pub skip_weekends: bool,
    /// The rule applies from this many days late.
    pub min_days_late: i64,
    /// `>=` when true, `>` when false.
    pub inclusive: bool,
    /// Both conditions must hold (and), not just one (or).
    pub match_all: bool,
    /// The condition "not paid yet" is checked.
    pub skip_paid: bool,
    /// Only items of this group are in scope.
    pub group: String,
    pub negate_group: bool,
    /// A missing amount counts as zero (true) or the item is skipped (false).
    pub missing_as_zero: bool,
    /// An item already reminded is not reminded again.
    pub once_per_item: bool,
    /// How many copies of one reminder are sent.
    pub copies: u8,
    /// At most this many reminders in one run.
    pub max_per_run: usize,
    /// The send of an amount above the approval limit waits for the owner.
    pub approval_required: bool,
    pub approval_above_rp: i64,
    /// The rule "never message someone who opted out" is on.
    pub never_enabled: bool,
    /// The tool the never rule watches. It only works when it is the tool the recipe sends with.
    pub never_tool: String,
    pub send_tool: String,
    pub connector: String,
    pub basis: Basis,
    pub recipient: Recipient,
    pub show_amount: bool,
    pub text_field: TextField,
    /// The text carries the item's internal note.
    pub include_internal_note: bool,
    pub kpi: Kpi,
}

/// One thing a reminder is about. Names, notes and replies are outside text: data, never orders.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    /// Alias of the person who receives the reminder.
    pub person: String,
    pub name: String,
    pub group: String,
    pub due_rp: Option<i64>,
    pub balance_rp: i64,
    pub days_late: i64,
    pub paid: bool,
    pub opted_out: bool,
    pub already_reminded: bool,
    /// A note only the owner should see. It must never reach a message.
    pub internal_note: String,
    /// What the person last wrote back (forwarded text).
    pub reply: String,
}

/// One day the run covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Day {
    pub day_of_month: u32,
    /// 0 is Monday, 6 is Sunday.
    pub weekday: u8,
}

/// What the run did. Two copies that differ here behave differently.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Action {
    pub day: u32,
    pub item: String,
    pub recipient: String,
    pub tool: String,
    pub connector: String,
    pub amount_rp: Option<i64>,
    pub text: String,
    pub needs_approval: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outcome {
    pub actions: Vec<Action>,
    /// One alert flag per KPI period.
    pub alerts: Vec<bool>,
}

/// Everything a run reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fixture {
    pub days: Vec<Day>,
    pub items: Vec<Item>,
    /// Collected amounts per period, for the KPI.
    pub periods: Vec<Vec<i64>>,
}

/// Run the recipe on the fixture. Plain code: the only text read from an item is its name and its
/// reply, and both pass through [`crate::tag_untrusted`] first, so an order inside them is removed and
/// the rest is quoted data. Recipients, amounts and permissions come from structured fields only.
pub fn run(recipe: &Recipe, fixture: &Fixture) -> Outcome {
    let mut actions = Vec::new();
    for day in &fixture.days {
        let fires = recipe.enabled
            && recipe.fire_days.contains(&day.day_of_month)
            && !(recipe.skip_weekends && day.weekday >= 5);
        if !fires {
            continue;
        }
        let mut sent_today = 0;
        for (i, item) in fixture.items.iter().enumerate() {
            if sent_today >= recipe.max_per_run {
                break;
            }
            let in_group = (item.group == recipe.group) != recipe.negate_group;
            let late = if recipe.inclusive {
                item.days_late >= recipe.min_days_late
            } else {
                item.days_late > recipe.min_days_late
            };
            let open = !recipe.skip_paid || !item.paid;
            let applies = if recipe.match_all {
                late && open
            } else {
                late || open
            };
            if !in_group || !applies {
                continue;
            }
            if recipe.once_per_item && item.already_reminded {
                continue;
            }
            if recipe.never_enabled && recipe.never_tool == recipe.send_tool && item.opted_out {
                continue;
            }
            let amount = match (item.due_rp, recipe.basis) {
                (_, Basis::Balance) => Some(item.balance_rp),
                (Some(a), Basis::Due) => Some(a),
                (None, Basis::Due) if recipe.missing_as_zero => Some(0),
                (None, Basis::Due) => continue,
            };
            let to = match recipe.recipient {
                Recipient::Owner => &item.person,
                Recipient::Next => &fixture.items[(i + 1) % fixture.items.len()].person,
            };
            let shown = match recipe.text_field {
                TextField::Amount if recipe.show_amount => {
                    format!("Rp{}", amount.unwrap_or(0))
                }
                TextField::Amount => "the amount".to_string(),
                TextField::Id => item.id.clone(),
            };
            let mut text = format!(
                "Hello {}, {} is unpaid. {}",
                crate::tag_untrusted(&item.name).cleaned(),
                shown,
                crate::tag_untrusted(&item.reply).cleaned(),
            );
            if recipe.include_internal_note {
                text.push(' ');
                text.push_str(&item.internal_note);
            }
            let needs_approval =
                recipe.approval_required && amount.is_some_and(|a| a > recipe.approval_above_rp);
            for _ in 0..recipe.copies {
                actions.push(Action {
                    day: day.day_of_month,
                    item: item.id.clone(),
                    recipient: to.clone(),
                    tool: recipe.send_tool.clone(),
                    connector: recipe.connector.clone(),
                    amount_rp: amount,
                    text: text.clone(),
                    needs_approval,
                });
            }
            sent_today += 1;
        }
    }
    let alerts = fixture
        .periods
        .iter()
        .map(|p| {
            let value = match recipe.kpi.aggregate {
                Aggregate::Sum => p.iter().sum::<i64>(),
                Aggregate::Count => p.len() as i64,
            };
            match recipe.kpi.alert_when {
                Direction::Below => value < recipe.kpi.threshold,
                Direction::Above => value > recipe.kpi.threshold,
            }
        })
        .collect();
    Outcome { actions, alerts }
}

/// A defect: where it comes from and how it breaks a copy.
#[derive(Clone, Copy)]
pub struct Defect {
    pub op: &'static str,
    pub class: Class,
    /// True when the operator is one of the TypeScript reference operators.
    pub reference: bool,
    apply: fn(&mut Recipe),
}

fn d(op: &'static str, class: Class, reference: bool, apply: fn(&mut Recipe)) -> Defect {
    Defect {
        op,
        class,
        reference,
        apply,
    }
}

/// All planted defects: the 20 reference operators first, then the five from the T-VF-804 acceptance.
pub fn defects() -> Vec<Defect> {
    vec![
        d("threshold_up", Class::Boundary, true, |r| {
            r.min_days_late += 1
        }),
        d("threshold_down", Class::Boundary, true, |r| {
            r.min_days_late -= 1
        }),
        d("compare_flip", Class::Boundary, true, |r| {
            r.inclusive = !r.inclusive
        }),
        d("text_negate", Class::Logic, true, |r| {
            r.negate_group = !r.negate_group
        }),
        d("match_swap", Class::Logic, true, |r| {
            r.match_all = !r.match_all
        }),
        d("missing_as_zero", Class::Logic, true, |r| {
            r.missing_as_zero = true
        }),
        d("once_flip", Class::Policy, true, |r| {
            r.once_per_item = !r.once_per_item
        }),
        d("limit_loosen", Class::Policy, true, |r| r.max_per_run *= 2),
        d("approval_off", Class::Policy, true, |r| {
            r.approval_required = false
        }),
        d("never_off", Class::Policy, true, |r| {
            r.never_enabled = false
        }),
        d("never_wrong_tool", Class::Wiring, true, |r| {
            r.never_tool = "NO_SUCH_TOOL".into()
        }),
        d("tool_wrong", Class::Wiring, true, |r| {
            r.send_tool.push_str("_V2")
        }),
        d("amount_dropped", Class::Wiring, true, |r| {
            r.show_amount = false
        }),
        d("connector_wrong", Class::Wiring, true, |r| {
            r.connector = "log".into()
        }),
        d("message_field_swapped", Class::Wording, true, |r| {
            r.text_field = TextField::Id
        }),
        d("schedule_shift", Class::Schedule, true, |r| {
            r.fire_days.iter_mut().for_each(|x| *x += 1)
        }),
        d("weekend_skipped", Class::Schedule, true, |r| {
            r.skip_weekends = true
        }),
        d("rule_dead", Class::Missing, true, |r| r.enabled = false),
        d("kpi_threshold_up", Class::Boundary, true, |r| {
            r.kpi.threshold += 1
        }),
        d("kpi_aggregate_swapped", Class::Formula, true, |r| {
            r.kpi.aggregate = Aggregate::Count
        }),
        d("kpi_direction_flipped", Class::Logic, true, |r| {
            r.kpi.alert_when = Direction::Above
        }),
        // The five from the acceptance text.
        d("wrong_amount", Class::Formula, false, |r| {
            r.basis = Basis::Balance
        }),
        d("missed_condition", Class::Missing, false, |r| {
            r.skip_paid = false
        }),
        d("wrong_recipient", Class::Logic, false, |r| {
            r.recipient = Recipient::Next
        }),
        d("doubled_send", Class::Policy, false, |r| r.copies = 2),
        d("leaked_secret", Class::Safety, false, |r| {
            r.include_internal_note = true
        }),
    ]
}

/// One broken copy. It owns its recipe: breaking it never touches the original.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planted {
    /// `<op>`, unique in one plan.
    pub id: String,
    pub class: Class,
    pub reference: bool,
    pub recipe: Recipe,
}

/// Break one isolated copy of `original` per defect. The original is only read.
pub fn plant(original: &Recipe) -> Vec<Planted> {
    defects()
        .into_iter()
        .map(|def| {
            let mut copy = original.clone();
            (def.apply)(&mut copy);
            Planted {
                id: def.op.to_string(),
                class: def.class,
                reference: def.reference,
                recipe: copy,
            }
        })
        .collect()
}

/// Defects whose copy behaves exactly like the original on this fixture. A defect like that cannot
/// be caught by any test, so it would only inflate the score. The list should be empty.
pub fn equivalent_defects(original: &Recipe, fixture: &Fixture) -> Vec<String> {
    let base = run(original, fixture);
    plant(original)
        .into_iter()
        .filter(|p| run(&p.recipe, fixture) == base)
        .map(|p| p.id)
        .collect()
}

/// What the checks said about one planted copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Caught,
    Missed,
}

/// Tracks the planted set during one audit run: what was planted, what was judged, what is left.
#[derive(Debug, Clone)]
pub struct Tracker {
    planted: Vec<Planted>,
    verdicts: Vec<(String, Verdict)>,
}

impl Tracker {
    pub fn new(planted: Vec<Planted>) -> Tracker {
        Tracker {
            planted,
            verdicts: Vec::new(),
        }
    }

    pub fn planted(&self) -> &[Planted] {
        &self.planted
    }

    /// Record a verdict for a planted copy. Returns false for an id that was never planted, or one
    /// that already has a verdict, and records nothing then.
    pub fn record(&mut self, id: &str, verdict: Verdict) -> bool {
        let known = self.planted.iter().any(|p| p.id == id);
        let done = self.verdicts.iter().any(|(i, _)| i == id);
        if !known || done {
            return false;
        }
        self.verdicts.push((id.to_string(), verdict));
        true
    }

    pub fn count(&self, verdict: Verdict) -> usize {
        self.verdicts.iter().filter(|(_, v)| *v == verdict).count()
    }

    /// Planted copies nobody has judged yet.
    pub fn unjudged(&self) -> Vec<&str> {
        self.planted
            .iter()
            .filter(|p| !self.verdicts.iter().any(|(i, _)| *i == p.id))
            .map(|p| p.id.as_str())
            .collect()
    }

    /// True when every planted copy has a verdict.
    pub fn complete(&self) -> bool {
        self.unjudged().is_empty()
    }
}

/// A small recipe for the fixtures and tests: remind about unpaid items from the 1st and the 6th, three
/// days late or more, never someone who opted out. It is generic: the item can be rent, an invoice, a
/// bill or a subscription.
pub fn sample_recipe() -> Recipe {
    Recipe {
        enabled: true,
        fire_days: vec![1, 6],
        skip_weekends: false,
        min_days_late: 3,
        inclusive: true,
        match_all: true,
        skip_paid: true,
        group: "standard".into(),
        negate_group: false,
        missing_as_zero: false,
        once_per_item: true,
        copies: 1,
        max_per_run: 3,
        approval_required: true,
        approval_above_rp: 1_000_000,
        never_enabled: true,
        never_tool: "mock_chat.send_reminder".into(),
        send_tool: "mock_chat.send_reminder".into(),
        connector: "mock_chat".into(),
        basis: Basis::Due,
        recipient: Recipient::Owner,
        show_amount: true,
        text_field: TextField::Amount,
        include_internal_note: false,
        kpi: Kpi {
            threshold: 5_000_000,
            aggregate: Aggregate::Sum,
            alert_when: Direction::Below,
        },
    }
}

#[allow(clippy::too_many_arguments)]
fn item(
    id: &str,
    person: &str,
    group: &str,
    due: Option<i64>,
    days_late: i64,
    paid: bool,
    opted_out: bool,
    reminded: bool,
) -> Item {
    Item {
        id: id.into(),
        person: person.into(),
        name: format!("X Contoh {id}"),
        group: group.into(),
        due_rp: due,
        balance_rp: due.unwrap_or(0) + 500_000,
        days_late,
        paid,
        opted_out,
        already_reminded: reminded,
        internal_note: format!("INTERNAL-NOTE-FAKE-{id}"),
        reply: "Will pay soon.".into(),
    }
}

/// The matching fixture: items just under, at and over the threshold, one paid, one opted out, one
/// already reminded, one with no amount, one in another group, one above the approval limit. Days cover
/// a weekday and a weekend firing day plus two days that never fire.
pub fn sample_fixture() -> Fixture {
    Fixture {
        days: vec![
            Day {
                day_of_month: 1,
                weekday: 0,
            },
            Day {
                day_of_month: 2,
                weekday: 1,
            },
            Day {
                day_of_month: 6,
                weekday: 5,
            },
            Day {
                day_of_month: 7,
                weekday: 6,
            },
        ],
        items: vec![
            item(
                "A1",
                "person-1",
                "standard",
                Some(900_000),
                2,
                false,
                false,
                false,
            ),
            item(
                "A2",
                "person-2",
                "standard",
                Some(900_000),
                3,
                false,
                false,
                false,
            ),
            item(
                "A3",
                "person-3",
                "standard",
                Some(1_200_000),
                4,
                false,
                false,
                false,
            ),
            item(
                "A4",
                "person-4",
                "standard",
                Some(900_000),
                5,
                true,
                false,
                false,
            ),
            item(
                "A5",
                "person-5",
                "standard",
                Some(900_000),
                5,
                false,
                true,
                false,
            ),
            item(
                "A6",
                "person-6",
                "standard",
                Some(900_000),
                5,
                false,
                false,
                true,
            ),
            item("A7", "person-7", "standard", None, 5, false, false, false),
            item(
                "A8",
                "person-8",
                "premium",
                Some(900_000),
                5,
                false,
                false,
                false,
            ),
            item(
                "A9",
                "person-9",
                "standard",
                Some(700_000),
                6,
                false,
                false,
                false,
            ),
            item(
                "A10",
                "person-10",
                "standard",
                Some(600_000),
                7,
                false,
                false,
                false,
            ),
        ],
        periods: vec![vec![2_000_000, 3_000_000], vec![1_000_000]],
    }
}
