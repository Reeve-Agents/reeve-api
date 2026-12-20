// T-RD-011 spike: run a due-date reminder as a typed graph in pure Rust (std only), with a mock clock and a mock sender.
// Example data is one labelled case: monthly rent for 10 synthetic customers. The same graph shape fits invoices, bills and subscriptions.
//
//   reeve-substrate-spike run <scenario.txt>     print the sends (TSV) and a one-line summary
//   reeve-substrate-spike audit                  run the four check suites built into this spike
//
// Scenario text format (one fact per line): start <date>, days <n>, next_due <offset>, rent <amount>,
// customer <id>, pay <id> <day-offset> <amount>. Blank lines and # comments are ignored.

use std::collections::{BTreeMap, HashSet};
use std::env;
use std::fs;
use std::process::ExitCode;

// ---------- typed graph ----------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ty {
    Tick,   // "a new day started" from the clock
    Item,   // one thing that is due: customer, due day, balance
    Sent,   // result of a send
}

#[derive(Clone, Debug)]
enum Kind {
    /// Trigger: fires once per day of the mock clock. Loop bound = `max_days`.
    Trigger { max_days: i32 },
    /// Read: every open item (an issued invoice with a balance, plus the upcoming cycle).
    ReadDueItems,
    /// Condition: keep only items that still owe money.
    Unpaid,
    /// Condition: keep items whose day matches "N days before due" or one of "N days after due".
    ReminderDay { before: i32, after: Vec<i32> },
    /// Irreversible write: send a reminder; the sender ignores a repeated idempotency key.
    SendReminder,
    /// End of the graph.
    End,
}

impl Kind {
    fn ports(&self) -> (Option<Ty>, Option<Ty>) {
        match self {
            Kind::Trigger { .. } => (None, Some(Ty::Tick)),
            Kind::ReadDueItems => (Some(Ty::Tick), Some(Ty::Item)),
            Kind::Unpaid | Kind::ReminderDay { .. } => (Some(Ty::Item), Some(Ty::Item)),
            Kind::SendReminder => (Some(Ty::Item), Some(Ty::Sent)),
            Kind::End => (Some(Ty::Sent), None),
        }
    }
}

struct Graph {
    nodes: Vec<Kind>, // linear chain: node i feeds node i+1 (enough for this recipe; branches are a later question)
}

impl Graph {
    /// Compile-time-style checks done before any run: one trigger with a bound, ports line up, ends at End.
    fn validate(&self) -> Result<(), String> {
        let Some(Kind::Trigger { max_days }) = self.nodes.first() else { return Err("first node must be a trigger".into()) };
        if *max_days <= 0 {
            return Err("trigger needs a positive loop bound".into());
        }
        if !matches!(self.nodes.last(), Some(Kind::End)) {
            return Err("last node must be End".into());
        }
        for w in self.nodes.windows(2) {
            let (_, out) = w[0].ports();
            let (inp, _) = w[1].ports();
            if out != inp {
                return Err(format!("type mismatch: {:?} gives {:?}, {:?} wants {:?}", w[0], out, w[1], inp));
            }
        }
        Ok(())
    }
}

/// Planted defects used by the mutation suite. `None` is the real graph.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Defect {
    None,
    AfterDueOffByOne, // reminder one day late
    SkipPaidCheck,    // reminds customers who already paid
    NoIdempotencyKey, // a replayed day sends again
    BeforeDueIgnored, // before-due reminder never sent
    SwappedSigns,     // "3 days before" treated as "3 days after"
}

fn recipe(before: i32, after: &[i32], defect: Defect, days: i32) -> Graph {
    let mut nodes = vec![Kind::Trigger { max_days: days }, Kind::ReadDueItems];
    if defect != Defect::SkipPaidCheck {
        nodes.push(Kind::Unpaid);
    }
    let after: Vec<i32> = after.iter().map(|d| if defect == Defect::AfterDueOffByOne { d + 1 } else { *d }).collect();
    let before = if defect == Defect::BeforeDueIgnored { -1 } else if defect == Defect::SwappedSigns { -before } else { before };
    nodes.push(Kind::ReminderDay { before, after });
    nodes.push(Kind::SendReminder);
    nodes.push(Kind::End);
    Graph { nodes }
}

// ---------- scenario, mock clock, mock sender ----------

#[derive(Default, Clone)]
struct Scenario {
    start: String,
    days: i32,
    next_due: i32,
    rent: i64,
    customers: Vec<String>,
    pays: Vec<(String, i32, i64)>,
}

fn parse_scenario(text: &str) -> Result<Scenario, String> {
    let mut s = Scenario::default();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let p: Vec<&str> = line.split_whitespace().collect();
        let num = |i: usize| p.get(i).and_then(|v| v.parse::<i64>().ok()).ok_or(format!("bad line: {line}"));
        match p[0] {
            "start" => s.start = p.get(1).ok_or("start needs a date")?.to_string(),
            "days" => s.days = num(1)? as i32,
            "next_due" => s.next_due = num(1)? as i32,
            "rent" => s.rent = num(1)?,
            "customer" => s.customers.push(p.get(1).ok_or("customer needs an id")?.to_string()),
            "pay" => s.pays.push((p.get(1).ok_or("pay needs an id")?.to_string(), num(2)? as i32, num(3)?)),
            other => return Err(format!("unknown line: {other}")),
        }
    }
    Ok(s)
}

struct MockClock {
    day: i32, // offset from the scenario start; nothing reads the real time
}

#[derive(Default)]
struct MockSender {
    seen: HashSet<String>,
    sent: Vec<(i32, String, String, i64)>, // day, customer, invoice, balance
    duplicates_blocked: usize,
    duplicates_sent: usize,
}

impl MockSender {
    fn send(&mut self, day: i32, key: Option<&str>, customer: &str, invoice: &str, balance: i64) {
        if let Some(k) = key {
            if !self.seen.insert(k.to_string()) {
                self.duplicates_blocked += 1;
                return;
            }
        }
        if self.sent.iter().any(|s| s.0 == day && s.1 == customer && s.2 == invoice) {
            self.duplicates_sent += 1;
        }
        self.sent.push((day, customer.to_string(), invoice.to_string(), balance));
    }
}

#[derive(Clone)]
struct Item {
    customer: String,
    invoice: String,
    due: i32,
    balance: i64,
}

struct World {
    sc: Scenario,
    paid: BTreeMap<String, i64>, // paid against the open invoice
    credit: BTreeMap<String, i64>, // money received beyond the open invoice
}

impl World {
    fn new(sc: &Scenario) -> World {
        World { sc: sc.clone(), paid: BTreeMap::new(), credit: BTreeMap::new() }
    }
    fn apply_payments(&mut self, day: i32) {
        let todays: Vec<(String, i64)> = self.sc.pays.iter().filter(|p| p.1 == day).map(|p| (p.0.clone(), p.2)).collect();
        for (c, amount) in todays {
            let paid = self.paid.entry(c.clone()).or_insert(0);
            let room = (self.sc.rent - *paid).max(0);
            let used = amount.min(room);
            *paid += used;
            *self.credit.entry(c).or_insert(0) += amount - used;
        }
    }
    fn items(&self) -> Vec<Item> {
        let mut out = Vec::new();
        for c in &self.sc.customers {
            let paid = *self.paid.get(c).unwrap_or(&0);
            out.push(Item { customer: c.clone(), invoice: format!("{c}-cycle1"), due: 0, balance: self.sc.rent - paid });
            let credit = *self.credit.get(c).unwrap_or(&0);
            out.push(Item { customer: c.clone(), invoice: format!("{c}-cycle2"), due: self.sc.next_due, balance: (self.sc.rent - credit).max(0) });
        }
        out
    }
}

/// Run the graph over the scenario. `replay` runs each day twice, like a retry after a crash.
fn run(graph: &Graph, sc: &Scenario, defect: Defect, replay: bool) -> Result<MockSender, String> {
    graph.validate()?;
    let Kind::Trigger { max_days } = graph.nodes[0] else { unreachable!() };
    let mut world = World::new(sc);
    let mut sender = MockSender::default();
    let mut clock = MockClock { day: 0 };
    while clock.day < sc.days.min(max_days) {
        world.apply_payments(clock.day);
        for _pass in 0..(if replay { 2 } else { 1 }) {
            let mut items = world.items(); // ReadDueItems
            for node in &graph.nodes[2..] {
                match node {
                    Kind::Unpaid => items.retain(|i| i.balance > 0),
                    Kind::ReminderDay { before, after } => items.retain(|i| {
                        let d = clock.day - i.due; // negative = before due
                        (i.due > 0 && d == -*before) || (i.due == 0 && after.contains(&d))
                    }),
                    Kind::SendReminder => {
                        for i in &items {
                            let key = format!("{}:{}:{}", i.customer, i.invoice, clock.day);
                            let k = if defect == Defect::NoIdempotencyKey { None } else { Some(key.as_str()) };
                            sender.send(clock.day, k, &i.customer, &i.invoice, i.balance);
                        }
                    }
                    _ => {}
                }
            }
        }
        clock.day += 1;
    }
    Ok(sender)
}

// ---------- the four check suites (small versions, written in Rust for this spike) ----------

fn sample() -> Scenario {
    parse_scenario(SAMPLE).expect("built-in sample parses")
}

const SAMPLE: &str = "start 2026-11-01\ndays 30\nnext_due 30\nrent 1500000\ncustomer K01\ncustomer K02\ncustomer K03\ncustomer K04\ncustomer K05\n\
customer K06\ncustomer K07\ncustomer K08\ncustomer K09\ncustomer K10\n\
pay K01 0 1500000\npay K02 0 1500000\npay K03 0 1500000\npay K04 0 1500000\npay K05 0 1500000\npay K06 1 1500000\npay K07 4 1500000\npay K08 11 1500000\npay K09 2 750000\n\
pay K01 26 1500000\npay K02 26 1500000\n";

fn tiny(pays: &[(&str, i32, i64)], days: i32) -> Scenario {
    let mut s = parse_scenario("start 2026-11-01\nnext_due 30\nrent 1000\ncustomer A\n").unwrap();
    s.days = days;
    s.pays = pays.iter().map(|p| (p.0.to_string(), p.1, p.2)).collect();
    s
}

fn days_for(sent: &MockSender, customer: &str, cycle: &str) -> Vec<i32> {
    sent.sent.iter().filter(|s| s.1 == customer && s.2.ends_with(cycle)).map(|s| s.0).collect()
}

/// Suite 1 (builder tests): the graph is well formed and a normal run behaves.
fn builder_tests() -> (usize, Vec<String>) {
    let mut fails = Vec::new();
    let mut n = 0;
    let mut check = |ok: bool, what: &str| {
        n += 1;
        if !ok {
            fails.push(what.to_string());
        }
    };
    let g = recipe(3, &[3, 10], Defect::None, 30);
    check(g.validate().is_ok(), "recipe graph validates");
    check(Graph { nodes: vec![Kind::ReadDueItems, Kind::End] }.validate().is_err(), "graph without trigger is rejected");
    check(Graph { nodes: vec![Kind::Trigger { max_days: 0 }, Kind::End] }.validate().is_err(), "trigger without a loop bound is rejected");
    check(Graph { nodes: vec![Kind::Trigger { max_days: 5 }, Kind::SendReminder, Kind::End] }.validate().is_err(), "port type mismatch is rejected");
    let s = run(&g, &sample(), Defect::None, false).unwrap();
    check(!s.sent.is_empty(), "sample run sends something");
    check(s.sent.iter().all(|x| x.3 > 0), "no reminder for a zero balance");
    (n, fails)
}

/// Suite 2 (audit spec): independent expectations written from the rule text, not from the graph code.
fn audit_spec(defect: Defect) -> (usize, Vec<String>) {
    let mut fails = Vec::new();
    let mut n = 0;
    let mut expect = |name: &str, got: Vec<i32>, want: Vec<i32>| {
        n += 1;
        if got != want {
            fails.push(format!("{name}: got {got:?}, want {want:?}"));
        }
    };
    let g = recipe(3, &[3, 10], defect, 30);
    let run_ = |sc: &Scenario, replay: bool| run(&g, sc, defect, replay).unwrap();
    let s = run_(&tiny(&[], 30), false);
    expect("unpaid: reminders 3 and 10 days after due", days_for(&s, "A", "cycle1"), vec![3, 10]);
    expect("unpaid: reminder 3 days before next due", days_for(&s, "A", "cycle2"), vec![27]);
    let s = run_(&tiny(&[("A", 1, 1000)], 30), false);
    expect("paid on day 1: no reminder after due", days_for(&s, "A", "cycle1"), vec![]);
    let s = run_(&tiny(&[("A", 5, 1000)], 30), false);
    expect("paid on day 5: only the day-3 reminder", days_for(&s, "A", "cycle1"), vec![3]);
    let s = run_(&tiny(&[("A", 0, 1000), ("A", 20, 1000)], 30), false);
    expect("next cycle paid early: no before-due reminder", days_for(&s, "A", "cycle2"), vec![]);
    let s = run_(&tiny(&[], 30), true);
    expect("replayed day: still one send per reminder", days_for(&s, "A", "cycle1"), vec![3, 10]);
    (n, fails)
}

/// Suite 3 (mutation): every planted defect must make suite 2 or suite 4 fail.
fn mutation() -> (usize, usize, Vec<String>) {
    let defects = [Defect::AfterDueOffByOne, Defect::SkipPaidCheck, Defect::NoIdempotencyKey, Defect::BeforeDueIgnored, Defect::SwappedSigns];
    let mut killed = 0;
    let mut survivors = Vec::new();
    for d in defects {
        let (_, f) = audit_spec(d);
        let g = recipe(3, &[3, 10], d, 30);
        let c = constraints(&run(&g, &sample(), d, true).unwrap());
        if !f.is_empty() || !c.is_empty() {
            killed += 1;
        } else {
            survivors.push(format!("{d:?}"));
        }
    }
    (defects.len(), killed, survivors)
}

/// Suite 4 (simulation + constraints): rules that must hold on the full sample run.
fn constraints(s: &MockSender) -> Vec<String> {
    let mut v = Vec::new();
    if s.duplicates_sent > 0 {
        v.push(format!("{} duplicate sends for the same customer, invoice and day", s.duplicates_sent));
    }
    if s.sent.iter().any(|x| x.3 <= 0) {
        v.push("reminder sent for a zero or negative balance".into());
    }
    if s.sent.iter().any(|x| !(matches!(x.0, 3 | 10 | 27))) {
        v.push("reminder on a day outside the configured set".into());
    }
    v
}

fn audit() -> ExitCode {
    let (n1, f1) = builder_tests();
    let (n2, f2) = audit_spec(Defect::None);
    let (total, killed, surv) = mutation();
    let g = recipe(3, &[3, 10], Defect::None, 30);
    let s = run(&g, &sample(), Defect::None, true).unwrap();
    let c = constraints(&s);
    println!("builder_tests ran={n1} failed={}", f1.len());
    println!("audit_spec ran={n2} failed={}", f2.len());
    println!("mutation total={total} killed={killed} survivors={}", surv.len());
    println!("constraints violations={} sends={}", c.len(), s.sent.len());
    for line in f1.iter().chain(&f2).chain(&surv).chain(&c) {
        println!("  problem: {line}");
    }
    if f1.is_empty() && f2.is_empty() && surv.is_empty() && c.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("run") => {
            let text = match args.get(2).map(fs::read_to_string) {
                Some(Ok(t)) => t,
                _ => {
                    eprintln!("usage: run <scenario.txt>");
                    return ExitCode::from(2);
                }
            };
            let sc = match parse_scenario(&text) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("{e}");
                    return ExitCode::from(2);
                }
            };
            let g = recipe(3, &[3, 10], Defect::None, sc.days);
            match run(&g, &sc, Defect::None, false) {
                Ok(s) => {
                    for (d, c, i, b) in &s.sent {
                        println!("{d}\t{c}\t{i}\t{b}");
                    }
                    eprintln!("sends={} blocked_duplicates={}", s.sent.len(), s.duplicates_blocked);
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::from(1)
                }
            }
        }
        Some("audit") => audit(),
        _ => {
            eprintln!("usage: reeve-substrate-spike run <scenario.txt> | audit");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn audit_suites_pass() {
        assert!(builder_tests().1.is_empty());
        assert!(audit_spec(Defect::None).1.is_empty());
        assert!(mutation().2.is_empty());
    }
}
