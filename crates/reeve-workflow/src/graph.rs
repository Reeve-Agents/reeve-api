//! T-WF-920 (F-WF-02, KEP-17): a workflow graph for any goal.
//!
//! Reeve starts empty: the graph has no preset business. A graph is plain data: triggers, reads,
//! drafts, questions, writes, sends, branches on typed conditions (T-WF-921), waits, bounded loops
//! and an end. It is checked once, in full, before anyone can approve it (strict in running).
//!
//! **Refused** (see [`GraphError`]): a cycle with no bound, a step that can run before the
//! question that should come first (a reordered step), a write with no undo and no question, an
//! unknown or unreachable step, a loop or wait with no sensible bound, a bad schedule.
//!
//! **No send path lives here.** The graph only says what a run would do ([`Graph::run_shape`]).
//! `reeve-control` turns that into a run plan for the BR-031 scope gate, the only road to a send.
//!
//! **A loop is bounded by a counter, per run.** Entering a loop's `body` costs one visit; when the
//! visits reach `max_iterations` the run goes to `after`. So a cycle is allowed only if it passes
//! through a loop `body` edge. With every `body` edge removed the graph must be acyclic.
use crate::condition::{Condition, ConditionError, FieldKind, Held, Record, Verdict};
use crate::triggers::{self, Trigger};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub const MAX_NODES: usize = 200;
pub const MAX_LOOP: u32 = 100;
/// 90 days.
pub const MAX_WAIT_MINUTES: u32 = 90 * 24 * 60;

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub id: String,
    pub kind: Kind,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Kind {
    Trigger {
        trigger: Trigger,
        next: String,
    },
    Read {
        what: String,
        next: String,
    },
    Draft {
        what: String,
        next: String,
    },
    /// Asks the owner. Steps marked `ask_first` must come after one on every path.
    Ask {
        question: String,
        next: String,
    },
    Write {
        target: String,
        undo: bool,
        ask_first: bool,
        amount: i64,
        next: String,
    },
    Send {
        channel: String,
        recipient: String,
        ask_first: bool,
        amount: i64,
        next: String,
    },
    Branch {
        condition: Condition,
        then: String,
        otherwise: String,
    },
    Wait {
        minutes: u32,
        next: String,
    },
    Loop {
        max_iterations: u32,
        body: String,
        after: String,
    },
    End,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Graph {
    pub nodes: Vec<Node>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GraphError {
    Empty,
    TooManyNodes,
    BadName(String),
    DuplicateId(String),
    UnknownNode {
        from: String,
        to: String,
    },
    NoTrigger,
    TriggerHasIncoming(String),
    BadSchedule(String),
    BadCondition {
        at: String,
        why: ConditionError,
    },
    /// One field used as two kinds in different branches.
    FieldConflict(String),
    BadAmount(String),
    BadLoopBound(String),
    BadWait(String),
    Unreachable(String),
    /// A cycle that does not pass through a loop `body` edge.
    UnboundedCycle(String),
    /// A write with no undo and no question first.
    WriteNeedsUndoOrAsk(String),
    /// A step marked `ask_first` can be reached without a question before it.
    Reordered(String),
    /// A send or write step names an app that is not in the pinned connector list (T-CN-927).
    UnknownConnector {
        at: String,
        name: String,
    },
}

/// What a run of the graph may do at most. Feeds the BR-031 run plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunShape {
    /// Every node id: a node added later is an extra step.
    pub steps: Vec<String>,
    pub channels: Vec<String>,
    pub recipients: Vec<String>,
    /// Upper bound on sends in one run, loops counted at their maximum.
    pub max_messages: u32,
    pub max_amount: i64,
    /// True when every send and write asks first.
    pub asks_first_everywhere: bool,
}

/// Where a run goes next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Move {
    Go(String),
    /// A branch could not decide: no path is taken, nothing is done.
    Held(Held),
    Done,
}

fn slug_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

impl Node {
    /// Every outgoing edge.
    fn edges(&self) -> Vec<&str> {
        match &self.kind {
            Kind::Trigger { next, .. }
            | Kind::Read { next, .. }
            | Kind::Draft { next, .. }
            | Kind::Ask { next, .. }
            | Kind::Write { next, .. }
            | Kind::Send { next, .. }
            | Kind::Wait { next, .. } => vec![next],
            Kind::Branch {
                then, otherwise, ..
            } => vec![then, otherwise],
            Kind::Loop { body, after, .. } => vec![body, after],
            Kind::End => vec![],
        }
    }

    /// Edges that do not enter a loop body.
    fn edges_without_body(&self) -> Vec<&str> {
        match &self.kind {
            Kind::Loop { after, .. } => vec![after],
            _ => self.edges(),
        }
    }
}

impl Graph {
    fn index(&self) -> BTreeMap<&str, &Node> {
        self.nodes.iter().map(|n| (n.id.as_str(), n)).collect()
    }

    /// The full check. A graph that passes can be approved.
    pub fn validate(&self) -> Result<BTreeMap<String, FieldKind>, GraphError> {
        use GraphError::*;
        if self.nodes.is_empty() {
            return Err(Empty);
        }
        if self.nodes.len() > MAX_NODES {
            return Err(TooManyNodes);
        }
        let mut ids = BTreeSet::new();
        for n in &self.nodes {
            if !slug_ok(&n.id) {
                return Err(BadName(n.id.clone()));
            }
            if !ids.insert(n.id.as_str()) {
                return Err(DuplicateId(n.id.clone()));
            }
        }
        let by_id = self.index();
        let mut fields: BTreeMap<String, FieldKind> = BTreeMap::new();
        let mut triggers_found = Vec::new();
        for n in &self.nodes {
            for to in n.edges() {
                match by_id.get(to) {
                    None => {
                        return Err(UnknownNode {
                            from: n.id.clone(),
                            to: to.into(),
                        })
                    }
                    Some(t) if matches!(t.kind, Kind::Trigger { .. }) => {
                        return Err(TriggerHasIncoming(to.into()))
                    }
                    Some(_) => {}
                }
            }
            match &n.kind {
                Kind::Trigger { trigger, .. } => {
                    triggers_found.push(n.id.as_str());
                    if matches!(trigger, Trigger::Schedule { .. })
                        && triggers::validate(trigger).is_err()
                    {
                        return Err(BadSchedule(n.id.clone()));
                    }
                }
                Kind::Write { amount, .. } | Kind::Send { amount, .. } if *amount < 0 => {
                    return Err(BadAmount(n.id.clone()))
                }
                Kind::Send {
                    channel, recipient, ..
                } if !slug_ok(channel) || !slug_ok(recipient) => return Err(BadName(n.id.clone())),
                Kind::Write {
                    undo: false,
                    ask_first: false,
                    ..
                } => return Err(WriteNeedsUndoOrAsk(n.id.clone())),
                Kind::Branch { condition, .. } => {
                    let used = condition.validate().map_err(|why| BadCondition {
                        at: n.id.clone(),
                        why,
                    })?;
                    for (f, k) in used {
                        if fields.insert(f.clone(), k).is_some_and(|old| old != k) {
                            return Err(FieldConflict(f));
                        }
                    }
                }
                Kind::Wait { minutes, .. } if *minutes == 0 || *minutes > MAX_WAIT_MINUTES => {
                    return Err(BadWait(n.id.clone()))
                }
                Kind::Loop { max_iterations, .. }
                    if *max_iterations == 0 || *max_iterations > MAX_LOOP =>
                {
                    return Err(BadLoopBound(n.id.clone()))
                }
                _ => {}
            }
        }
        if triggers_found.is_empty() {
            return Err(NoTrigger);
        }
        // Every node must be reachable from a trigger.
        let reached = self.walk(&triggers_found, |_| false, |n| n.edges());
        if let Some(n) = self.nodes.iter().find(|n| !reached.contains(n.id.as_str())) {
            return Err(Unreachable(n.id.clone()));
        }
        if let Some(id) = self.cycle_without_loop_body(&by_id) {
            return Err(UnboundedCycle(id));
        }
        // Reordered step: reach every `ask_first` step while never passing an Ask.
        let before_ask = self.walk(
            &triggers_found,
            |n| matches!(n.kind, Kind::Ask { .. }),
            |n| n.edges(),
        );
        for n in &self.nodes {
            let guarded = matches!(
                n.kind,
                Kind::Write {
                    ask_first: true,
                    ..
                } | Kind::Send {
                    ask_first: true,
                    ..
                }
            );
            if guarded && before_ask.contains(n.id.as_str()) {
                return Err(Reordered(n.id.clone()));
            }
        }
        Ok(fields)
    }

    /// [`Graph::validate`] plus the connector check (T-CN-927, BR-028): every send step names a
    /// channel and every write step names a target whose app (the part before the first dot) is
    /// in `pinned`, the app names of the pinned tool list. A step that names an app nobody pinned
    /// gives [`GraphError::UnknownConnector`], so a graph cannot be approved with a connector the
    /// owner never approved. Read and draft steps only describe data in words and are not checked.
    pub fn validate_with_connectors(
        &self,
        pinned: &BTreeSet<String>,
    ) -> Result<BTreeMap<String, FieldKind>, GraphError> {
        let fields = self.validate()?;
        for n in &self.nodes {
            let name = match &n.kind {
                Kind::Send { channel, .. } => channel.as_str(),
                Kind::Write { target, .. } => target.split('.').next().unwrap_or_default(),
                _ => continue,
            };
            if !pinned.contains(name) {
                return Err(GraphError::UnknownConnector {
                    at: n.id.clone(),
                    name: name.to_string(),
                });
            }
        }
        Ok(fields)
    }

    /// Breadth-first from `start`. A node for which `stop` is true is reached but not left.
    fn walk<'a>(
        &'a self,
        start: &[&'a str],
        stop: impl Fn(&Node) -> bool,
        edges: impl Fn(&'a Node) -> Vec<&'a str>,
    ) -> BTreeSet<&'a str> {
        let by_id = self.index();
        let mut seen: BTreeSet<&str> = start.iter().copied().collect();
        let mut queue: VecDeque<&str> = start.iter().copied().collect();
        while let Some(id) = queue.pop_front() {
            let Some(node) = by_id.get(id) else { continue };
            if stop(node) {
                continue;
            }
            for to in edges(node) {
                if seen.insert(to) {
                    queue.push_back(to);
                }
            }
        }
        seen
    }

    /// A node on a cycle once every loop `body` edge is cut, if there is one.
    fn cycle_without_loop_body(&self, by_id: &BTreeMap<&str, &Node>) -> Option<String> {
        // Kahn's algorithm: what cannot be peeled off lies on or behind a cycle.
        let mut indegree: BTreeMap<&str, usize> =
            self.nodes.iter().map(|n| (n.id.as_str(), 0)).collect();
        for n in &self.nodes {
            for to in n.edges_without_body() {
                *indegree.entry(to).or_insert(0) += 1;
            }
        }
        let mut ready: Vec<&str> = indegree
            .iter()
            .filter(|(_, d)| **d == 0)
            .map(|(k, _)| *k)
            .collect();
        let mut peeled = 0;
        while let Some(id) = ready.pop() {
            peeled += 1;
            for to in by_id[id].edges_without_body() {
                let d = indegree.get_mut(to).expect("known node");
                *d -= 1;
                if *d == 0 {
                    ready.push(to);
                }
            }
        }
        if peeled == self.nodes.len() {
            return None;
        }
        indegree
            .into_iter()
            .find(|(_, d)| *d > 0)
            .map(|(k, _)| k.to_string())
    }

    /// The next move from `at`. `visits` counts loop entries for this run only.
    pub fn step(
        &self,
        at: &str,
        record: &Record,
        visits: &mut BTreeMap<String, u32>,
    ) -> Result<Move, GraphError> {
        let node = *self
            .index()
            .get(at)
            .ok_or_else(|| GraphError::UnknownNode {
                from: at.into(),
                to: at.into(),
            })?;
        Ok(match &node.kind {
            Kind::End => Move::Done,
            Kind::Branch {
                condition,
                then,
                otherwise,
            } => {
                match condition
                    .evaluate(record)
                    .map_err(|why| GraphError::BadCondition { at: at.into(), why })?
                {
                    Verdict::Yes => Move::Go(then.clone()),
                    Verdict::No => Move::Go(otherwise.clone()),
                    Verdict::Held(held) => Move::Held(held),
                }
            }
            Kind::Loop {
                max_iterations,
                body,
                after,
            } => {
                let n = visits.entry(at.to_string()).or_insert(0);
                if *n < *max_iterations {
                    *n += 1;
                    Move::Go(body.clone())
                } else {
                    Move::Go(after.clone())
                }
            }
            _ => Move::Go(node.edges()[0].to_string()),
        })
    }

    /// The most a run of this graph may do. Call on a validated graph.
    pub fn run_shape(&self) -> RunShape {
        let mut channels = BTreeSet::new();
        let mut recipients = BTreeSet::new();
        let (mut sends, mut loops, mut max_amount, mut asks) = (0u64, 0u64, 0i64, true);
        for n in &self.nodes {
            match &n.kind {
                Kind::Send {
                    channel,
                    recipient,
                    ask_first,
                    amount,
                    ..
                } => {
                    sends += 1;
                    channels.insert(channel.clone());
                    recipients.insert(recipient.clone());
                    max_amount = max_amount.max(*amount);
                    asks &= *ask_first;
                }
                Kind::Write {
                    ask_first, amount, ..
                } => {
                    max_amount = max_amount.max(*amount);
                    asks &= *ask_first;
                }
                Kind::Loop { max_iterations, .. } => loops += u64::from(*max_iterations),
                _ => {}
            }
        }
        // With body edges cut the graph is acyclic: one stretch reaches a node at most once, and
        // there are at most 1 + (sum of loop bounds) stretches in a run.
        let max_messages = u32::try_from(sends.saturating_mul(1 + loops)).unwrap_or(u32::MAX);
        let mut steps: Vec<String> = self.nodes.iter().map(|n| n.id.clone()).collect();
        steps.sort();
        RunShape {
            steps,
            channels: channels.into_iter().collect(),
            recipients: recipients.into_iter().collect(),
            max_messages,
            max_amount,
            asks_first_everywhere: asks,
        }
    }

    /// SHA-256 hex of the graph: the version the owner approves (BR-031).
    pub fn content_hash(&self) -> String {
        let bytes = serde_json::to_vec(self).expect("a graph always serializes");
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::condition::{Cmp, Day, Value};

    fn node(id: &str, kind: Kind) -> Node {
        Node {
            id: id.into(),
            kind,
        }
    }
    fn go(s: &str) -> String {
        s.into()
    }
    fn daily() -> Trigger {
        Trigger::Schedule {
            interval_minutes: 1440,
            minute_wib: 540,
        }
    }
    fn send(id: &str, ask_first: bool, next: &str) -> Node {
        node(
            id,
            Kind::Send {
                channel: go("mock"),
                recipient: go("t-01"),
                ask_first,
                amount: 0,
                next: go(next),
            },
        )
    }
    fn late() -> Condition {
        Condition::DaysSince {
            field: go("due"),
            op: Cmp::Ge,
            days: 3,
        }
    }

    /// A late invoice nudge: one example goal, not a preset.
    fn nudge() -> Graph {
        Graph {
            nodes: vec![
                node(
                    "start",
                    Kind::Trigger {
                        trigger: daily(),
                        next: go("check"),
                    },
                ),
                node(
                    "check",
                    Kind::Branch {
                        condition: late(),
                        then: go("ask"),
                        otherwise: go("end"),
                    },
                ),
                node(
                    "ask",
                    Kind::Ask {
                        question: go("Send a nudge?"),
                        next: go("nudge"),
                    },
                ),
                send("nudge", true, "end"),
                node("end", Kind::End),
            ],
        }
    }

    #[test]
    fn a_normal_graph_passes_and_a_json_round_trip_keeps_it() {
        let g = nudge();
        let fields = g.validate().expect("valid");
        assert_eq!(fields.get("due"), Some(&FieldKind::Date));
        let text = serde_json::to_string(&g).unwrap();
        let back: Graph = serde_json::from_str(&text).unwrap();
        assert_eq!(back, g);
        assert_eq!(back.content_hash(), g.content_hash());
        assert!(serde_json::from_str::<Graph>(r#"{"nodes":[],"extra":1}"#).is_err());
    }

    #[test]
    fn any_goal_fits_not_only_rent() {
        // Weekly post: read, draft, ask, write with an undo, end.
        let g = Graph {
            nodes: vec![
                node(
                    "go",
                    Kind::Trigger {
                        trigger: Trigger::Webhook,
                        next: go("read"),
                    },
                ),
                node(
                    "read",
                    Kind::Read {
                        what: go("notes"),
                        next: go("draft"),
                    },
                ),
                node(
                    "draft",
                    Kind::Draft {
                        what: go("post"),
                        next: go("wait"),
                    },
                ),
                node(
                    "wait",
                    Kind::Wait {
                        minutes: 60,
                        next: go("save"),
                    },
                ),
                node(
                    "save",
                    Kind::Write {
                        target: go("page"),
                        undo: true,
                        ask_first: false,
                        amount: 0,
                        next: go("end"),
                    },
                ),
                node("end", Kind::End),
            ],
        };
        assert!(g.validate().is_ok());
        assert_eq!(Graph { nodes: vec![] }.validate(), Err(GraphError::Empty));
    }

    #[test]
    fn planted_loop_with_no_bound_is_refused_and_a_bounded_one_passes() {
        // Planted: a cycle that never passes a loop body.
        let bad = Graph {
            nodes: vec![
                node(
                    "start",
                    Kind::Trigger {
                        trigger: daily(),
                        next: go("check"),
                    },
                ),
                node(
                    "check",
                    Kind::Branch {
                        condition: late(),
                        then: go("ask"),
                        otherwise: go("end"),
                    },
                ),
                node(
                    "ask",
                    Kind::Ask {
                        question: go("Again?"),
                        next: go("check"),
                    },
                ),
                node("end", Kind::End),
            ],
        };
        assert!(matches!(bad.validate(), Err(GraphError::UnboundedCycle(_))));
        // Planted: coming back through the loop's `after` edge is no bound either.
        let after_cycle = Graph {
            nodes: vec![
                node(
                    "start",
                    Kind::Trigger {
                        trigger: daily(),
                        next: go("again"),
                    },
                ),
                node(
                    "again",
                    Kind::Loop {
                        max_iterations: 3,
                        body: go("ask"),
                        after: go("again"),
                    },
                ),
                node(
                    "ask",
                    Kind::Ask {
                        question: go("ok?"),
                        next: go("end"),
                    },
                ),
                node("end", Kind::End),
            ],
        };
        assert!(matches!(
            after_cycle.validate(),
            Err(GraphError::UnboundedCycle(_))
        ));
        // Bounded: the body comes back to the loop.
        let ok = Graph {
            nodes: vec![
                node(
                    "start",
                    Kind::Trigger {
                        trigger: daily(),
                        next: go("each"),
                    },
                ),
                node(
                    "each",
                    Kind::Loop {
                        max_iterations: 3,
                        body: go("ask"),
                        after: go("end"),
                    },
                ),
                node(
                    "ask",
                    Kind::Ask {
                        question: go("ok?"),
                        next: go("each"),
                    },
                ),
                node("end", Kind::End),
            ],
        };
        assert!(ok.validate().is_ok());
        let mut visits = BTreeMap::new();
        let rec = Record::new(None);
        let mut at = go("each");
        let mut entered = 0;
        for _ in 0..20 {
            match ok.step(&at, &rec, &mut visits).unwrap() {
                Move::Go(n) => {
                    entered += u32::from(n == "ask");
                    at = n;
                }
                _ => break,
            }
        }
        assert_eq!((entered, at.as_str()), (3, "end"));
        let zero = Graph {
            nodes: vec![
                node(
                    "t",
                    Kind::Trigger {
                        trigger: daily(),
                        next: go("l"),
                    },
                ),
                node(
                    "l",
                    Kind::Loop {
                        max_iterations: 0,
                        body: go("e"),
                        after: go("e"),
                    },
                ),
                node("e", Kind::End),
            ],
        };
        assert_eq!(zero.validate(), Err(GraphError::BadLoopBound(go("l"))));
    }

    #[test]
    fn planted_reordered_step_is_refused() {
        // Send placed before the question.
        let mut g = nudge();
        g.nodes[1] = node(
            "check",
            Kind::Branch {
                condition: late(),
                then: go("nudge"),
                otherwise: go("ask"),
            },
        );
        g.nodes[2] = node(
            "ask",
            Kind::Ask {
                question: go("Still send?"),
                next: go("end"),
            },
        );
        assert_eq!(g.validate(), Err(GraphError::Reordered(go("nudge"))));
        // The question sits on only one branch: the other branch skips it.
        let mut one = nudge();
        one.nodes[1] = node(
            "check",
            Kind::Branch {
                condition: late(),
                then: go("ask"),
                otherwise: go("nudge"),
            },
        );
        assert_eq!(one.validate(), Err(GraphError::Reordered(go("nudge"))));
        // A write with no undo and no question is refused.
        let w = Graph {
            nodes: vec![
                node(
                    "t",
                    Kind::Trigger {
                        trigger: daily(),
                        next: go("w"),
                    },
                ),
                node(
                    "w",
                    Kind::Write {
                        target: go("sheet"),
                        undo: false,
                        ask_first: false,
                        amount: 5,
                        next: go("e"),
                    },
                ),
                node("e", Kind::End),
            ],
        };
        assert_eq!(w.validate(), Err(GraphError::WriteNeedsUndoOrAsk(go("w"))));
    }

    #[test]
    fn broken_shapes_are_named() {
        let mut g = nudge();
        g.nodes[3] = send("nudge", true, "nowhere");
        assert!(matches!(g.validate(), Err(GraphError::UnknownNode { .. })));
        let mut dup = nudge();
        dup.nodes.push(node("end", Kind::End));
        assert_eq!(dup.validate(), Err(GraphError::DuplicateId(go("end"))));
        let mut orphan = nudge();
        orphan.nodes.push(node("lost", Kind::End));
        assert_eq!(orphan.validate(), Err(GraphError::Unreachable(go("lost"))));
        let mut fast = nudge();
        fast.nodes[0] = node(
            "start",
            Kind::Trigger {
                trigger: Trigger::Schedule {
                    interval_minutes: 10,
                    minute_wib: 540,
                },
                next: go("check"),
            },
        );
        assert_eq!(fast.validate(), Err(GraphError::BadSchedule(go("start"))));
        let mut back = nudge();
        back.nodes[3] = send("nudge", true, "start");
        assert_eq!(
            back.validate(),
            Err(GraphError::TriggerHasIncoming(go("start")))
        );
        let mut name = nudge();
        name.nodes[3] = node(
            "nudge",
            Kind::Send {
                channel: go("Mock Chat"),
                recipient: go("t-01"),
                ask_first: true,
                amount: 0,
                next: go("end"),
            },
        );
        assert_eq!(name.validate(), Err(GraphError::BadName(go("nudge"))));
        let none = Graph {
            nodes: vec![node("e", Kind::End)],
        };
        assert_eq!(none.validate(), Err(GraphError::NoTrigger));
    }

    #[test]
    fn a_branch_that_cannot_decide_takes_no_path() {
        let g = nudge();
        let mut visits = BTreeMap::new();
        let today = Day::ymd(2027, 1, 10);
        let missing = Record::new(today);
        match g.step("check", &missing, &mut visits).unwrap() {
            Move::Held(h) => assert!(h.owner_message().contains("Nothing was done")),
            other => panic!("expected held, got {other:?}"),
        }
        let late_rec = Record::new(today).with("due", Value::Date(Day::ymd(2027, 1, 5).unwrap()));
        assert_eq!(
            g.step("check", &late_rec, &mut visits),
            Ok(Move::Go(go("ask")))
        );
        let early = Record::new(today).with("due", Value::Date(Day::ymd(2027, 1, 8).unwrap()));
        assert_eq!(
            g.step("check", &early, &mut visits),
            Ok(Move::Go(go("end")))
        );
    }

    #[test]
    fn two_branches_may_not_read_one_field_as_two_kinds() {
        let mut g = nudge();
        g.nodes[2] = node(
            "ask",
            Kind::Branch {
                condition: Condition::AmountIs {
                    field: go("due"),
                    op: Cmp::Gt,
                    amount: 1,
                },
                then: go("nudge"),
                otherwise: go("end"),
            },
        );
        assert_eq!(g.validate(), Err(GraphError::FieldConflict(go("due"))));
    }

    #[test]
    fn the_run_shape_counts_loops_at_their_maximum() {
        let g = nudge();
        let s = g.run_shape();
        assert_eq!(
            (s.max_messages, s.channels.clone(), s.recipients.clone()),
            (1, vec![go("mock")], vec![go("t-01")])
        );
        assert!(s.asks_first_everywhere);
        assert_eq!(s.steps.len(), 5);
        let looped = Graph {
            nodes: vec![
                node(
                    "t",
                    Kind::Trigger {
                        trigger: daily(),
                        next: go("each"),
                    },
                ),
                node(
                    "each",
                    Kind::Loop {
                        max_iterations: 4,
                        body: go("ask"),
                        after: go("end"),
                    },
                ),
                node(
                    "ask",
                    Kind::Ask {
                        question: go("ok?"),
                        next: go("nudge"),
                    },
                ),
                node(
                    "nudge",
                    Kind::Send {
                        channel: go("mock"),
                        recipient: go("t-02"),
                        ask_first: false,
                        amount: 90,
                        next: go("each"),
                    },
                ),
                node("end", Kind::End),
            ],
        };
        assert!(looped.validate().is_ok());
        let s = looped.run_shape();
        assert_eq!(
            (s.max_messages, s.max_amount, s.asks_first_everywhere),
            (5, 90, false)
        );
    }

    fn pinned(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn a_send_step_must_name_a_pinned_connector() {
        let g = nudge();
        assert!(g.validate_with_connectors(&pinned(&["mock"])).is_ok());
        assert_eq!(
            g.validate_with_connectors(&pinned(&["other_app"])),
            Err(GraphError::UnknownConnector {
                at: go("nudge"),
                name: go("mock"),
            })
        );
        // Nothing pinned means no step may send or write.
        assert!(g.validate_with_connectors(&BTreeSet::new()).is_err());
    }

    #[test]
    fn a_write_step_is_checked_by_its_app_name_and_a_broken_graph_still_fails_first() {
        let write = |target: &str| Graph {
            nodes: vec![
                node(
                    "go",
                    Kind::Trigger {
                        trigger: Trigger::Webhook,
                        next: go("save"),
                    },
                ),
                node(
                    "save",
                    Kind::Write {
                        target: go(target),
                        undo: true,
                        ask_first: false,
                        amount: 0,
                        next: go("end"),
                    },
                ),
                node("end", Kind::End),
            ],
        };
        let known = pinned(&["sheet_app"]);
        assert!(write("sheet_app.row")
            .validate_with_connectors(&known)
            .is_ok());
        assert!(write("sheet_app").validate_with_connectors(&known).is_ok());
        assert_eq!(
            write("other.row").validate_with_connectors(&known),
            Err(GraphError::UnknownConnector {
                at: go("save"),
                name: go("other"),
            })
        );
        // The ordinary checks come first.
        assert_eq!(
            Graph { nodes: vec![] }.validate_with_connectors(&known),
            Err(GraphError::Empty)
        );
    }
}
