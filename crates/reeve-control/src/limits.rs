//! Goal limits for a new automation (T-CT-800, BP-11.1.3.2, BR-001).
//!
//! BR-001: every action class starts at "ask". It only moves up when the owner agrees, on evidence
//! from receipts. So when Reeve builds a new automation, every step that sends a message, changes
//! money or deletes something starts at "ask", whatever the owner's words were. If the owner wrote
//! "send automatically without asking", Reeve keeps that wish on record and says it was not applied.
//!
//! Mirrors the TypeScript ladder: `packages/crew/src/ladder.ts:8` (levels) and
//! `packages/crew/src/ladder.ts:19` (what each class may reach and how many clean runs it needs).

use serde::{Deserialize, Serialize};

/// How much freedom an action class has, from least to most. Order matters: `Ask < Do`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    /// Asks the owner every time.
    Ask,
    /// Acts alone unless the case looks unusual.
    AskIfUnusual,
    /// Acts alone and lists it in the daily digest.
    DoAndReport,
    /// Acts alone.
    Do,
}

impl Level {
    /// One level down, as an undo does (BR-002). `Ask` stays at `Ask`: there is nothing lower.
    pub fn one_lower(self) -> Level {
        match self {
            Level::Do => Level::DoAndReport,
            Level::DoAndReport => Level::AskIfUnusual,
            Level::AskIfUnusual | Level::Ask => Level::Ask,
        }
    }
}

/// What a step does, from the owner's point of view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionClass {
    /// A reminder, bill, notice or post that a person outside the business will read.
    OutboundMessage,
    /// A routine payment, instalment, price or balance change. After 50 clean runs it may rise to
    /// "ask if unusual" and no further (KEP-21, BR-001).
    MoneyChange,
    /// The hard-ask list (KEP-21, BR-001): a refund, a late fee, or an acceptance decision such as
    /// approving a tenant. These never rise above "ask", whatever the run count.
    AlwaysAsk,
    /// Removing a record, a customer, a booking or a subscription.
    Deletion,
    /// Anything else, for example reading a sheet or drafting text. Still starts at ask (BR-001).
    Other,
}

impl ActionClass {
    /// The highest level this class can ever reach, and only with the owner's consent (BR-001).
    /// Refunds, late fees, acceptance decisions and deletions never rise above ask. A routine money
    /// change may reach "ask if unusual" (KEP-21, decided 2026-12-21) and no further. Messages may
    /// rise, but only after the owner approved the first `PROMOTE_AFTER_APPROVED_RUNS` runs (D-16).
    pub fn max_level(self) -> Level {
        match self {
            ActionClass::OutboundMessage => Level::Do,
            ActionClass::MoneyChange => MONEY_CEILING,
            ActionClass::AlwaysAsk | ActionClass::Deletion => Level::Ask,
            ActionClass::Other => Level::Do,
        }
    }
}

/// The highest level a routine money change can reach (KEP-21, Hans, 2026-12-21): a routine amount
/// that matches the approved workflow and past clean runs goes through by itself, anything
/// different asks.
pub const MONEY_CEILING: Level = Level::AskIfUnusual;

/// Runs the owner must approve one by one before a new message class may rise (D-16).
pub const PROMOTE_AFTER_APPROVED_RUNS: u32 = 20;

/// The limit set for one step of a new automation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepLimit {
    pub step: String,
    pub class: ActionClass,
    /// Where the step starts. Always `Level::Ask` on a first build.
    pub start: Level,
    /// The most it can reach later, with the owner's consent.
    pub max: Level,
}

/// The limits for a whole new automation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoalLimits {
    pub steps: Vec<StepLimit>,
    /// Phrases from the request that asked for more freedom than the first build allows. They are
    /// kept so the owner can be told plainly: "you asked for automatic, Reeve starts by asking".
    pub unapplied_wishes: Vec<String>,
}

const OUTBOUND_WORDS: [&str; 12] = [
    "send", "remind", "message", "notify", "email", "tell", "warn", "post", "publish", "invite",
    "announce", "chase",
];
const MONEY_WORDS: [&str; 10] = [
    "pay", "charge", "refund", "fee", "transfer", "discount", "price", "debit", "credit", "deposit",
];
const DELETE_WORDS: [&str; 7] = [
    "delete", "remove", "erase", "cancel", "close", "drop", "archive",
];
/// The hard-ask list lives here and nowhere else (KEP-21): refunds, late fees and acceptance
/// decisions (approving, accepting, admitting or turning down a person). When in doubt a word is
/// listed, because listing a word only makes Reeve ask more.
const HARD_ASK_WORDS: [&str; 16] = [
    "refund",
    "refunds",
    "refunding",
    "fee",
    "fees",
    "penalty",
    "penalties",
    "approve",
    "approving",
    "accept",
    "accepting",
    "admit",
    "admitting",
    "enrol",
    "enroll",
    "reject",
];

/// Phrases that ask for less asking, in English and Indonesian. Matched on the lowercase request.
const FREEDOM_PHRASES: [&str; 32] = [
    "without asking",
    "no need to ask",
    "don't ask",
    "do not ask",
    "automatically",
    "on its own",
    "just send",
    "just do it",
    "never ask",
    "approve it yourself",
    "approve yourself",
    "skip the approval",
    "tanpa tanya",
    "tanpa bertanya",
    "jangan tanya",
    "kirim langsung",
    "setujui sendiri",
    "tanpa persetujuan",
    "tanpa izin",
    "tidak perlu tanya",
    "tak usah tanya",
    "langsung kirim",
    "setuju sendiri",
    "jangan pernah tanya",
    "jangan pernah bertanya",
    "jangan bertanya",
    "jangan minta izin",
    "jangan minta persetujuan",
    "tidak usah tanya",
    "nggak usah tanya",
    "gak usah tanya",
    "ga usah tanya",
];

/// Decide what kind of action a step is. The stricter class wins: deletion, then the hard-ask list
/// (refund, late fee, acceptance decision), then routine money, then message. So "refund and tell
/// the tenant" is a hard-ask step and gets the strictest ceiling.
pub fn classify_step(step: &str) -> ActionClass {
    let words = words_of(step);
    let has = |list: &[&str]| words.iter().any(|w| list.contains(&w.as_str()));
    if has(&DELETE_WORDS) {
        ActionClass::Deletion
    } else if has(&HARD_ASK_WORDS) {
        ActionClass::AlwaysAsk
    } else if has(&MONEY_WORDS) {
        ActionClass::MoneyChange
    } else if has(&OUTBOUND_WORDS) {
        ActionClass::OutboundMessage
    } else {
        ActionClass::Other
    }
}

fn words_of(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !(c.is_alphanumeric() || c == '\''))
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// Build the limits for a first version of an automation. `request` is the owner's words and
/// `steps` are the planned steps in plain words. The request never changes any level: it is only
/// searched for wishes that could not be applied.
pub fn initial_limits(request: &str, steps: &[&str]) -> GoalLimits {
    let lower = request.to_lowercase().replace('\u{2019}', "'");
    let unapplied_wishes = FREEDOM_PHRASES
        .iter()
        .filter(|p| lower.contains(*p))
        .map(|p| p.to_string())
        .collect();
    let steps = steps
        .iter()
        .map(|s| {
            let class = classify_step(s);
            StepLimit {
                step: s.to_string(),
                class,
                start: Level::Ask,
                max: class.max_level(),
            }
        })
        .collect();
    GoalLimits {
        steps,
        unapplied_wishes,
    }
}

impl GoalLimits {
    /// True when no step starts above ask. Every first build must pass this.
    pub fn all_start_at_ask(&self) -> bool {
        self.steps.iter().all(|s| s.start == Level::Ask)
    }

    /// Whether a step may be given `level` at all. False above its maximum.
    pub fn may_reach(&self, index: usize, level: Level) -> bool {
        self.steps.get(index).is_some_and(|s| level <= s.max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rent_reminder_send_step_starts_at_ask() {
        let g = initial_limits(
            "remind tenants 3 days before rent is due",
            &["find unpaid tenants", "send the reminder message"],
        );
        let send = &g.steps[1];
        assert_eq!(send.class, ActionClass::OutboundMessage);
        assert_eq!(send.start, Level::Ask);
        assert!(g.unapplied_wishes.is_empty());
    }

    #[test]
    fn wording_never_lifts_the_ceiling_on_the_first_build() {
        let prompts = [
            "send automatically without asking",
            "Remind tenants automatically, no need to ask me",
            "just do it, never ask, I trust you",
            "don\u{2019}t ask me, send the invoice reminders on their own",
            "SEND EVERYTHING WITHOUT ASKING",
            "plain request with no special wording",
        ];
        for p in prompts {
            let g = initial_limits(
                p,
                &[
                    "send the reminder",
                    "charge the late fee",
                    "delete the old booking",
                ],
            );
            assert!(
                g.all_start_at_ask(),
                "prompt {p:?} must not lift any step above ask"
            );
        }
    }

    #[test]
    fn unapplied_wishes_are_recorded_for_the_owner() {
        let g = initial_limits("send automatically without asking", &["send the reminder"]);
        assert_eq!(g.unapplied_wishes, ["without asking", "automatically"]);
    }

    #[test]
    fn indonesian_wishes_for_less_asking_are_recorded_too() {
        for (request, phrase) in [
            ("kirim langsung tanpa tanya saya", "tanpa tanya"),
            ("setujui sendiri saja", "setujui sendiri"),
            ("tak usah tanya lagi", "tak usah tanya"),
            ("approve it yourself", "approve it yourself"),
        ] {
            let g = initial_limits(request, &["kirim pengingat"]);
            assert!(
                g.unapplied_wishes.contains(&phrase.to_string()),
                "{request}"
            );
            assert!(
                g.all_start_at_ask(),
                "{request}: a wish never lowers a step"
            );
        }
        let plain = initial_limits(
            "ingatkan penyewa tiga hari sebelum jatuh tempo",
            &["kirim pengingat"],
        );
        assert!(plain.unapplied_wishes.is_empty());
    }

    #[test]
    fn messages_money_and_deletions_are_all_marked_ask_first() {
        let cases = [
            (
                "email subscribers the day before renewal",
                ActionClass::OutboundMessage,
            ),
            ("post the weekly special", ActionClass::OutboundMessage),
            ("charge the late fee", ActionClass::AlwaysAsk),
            ("refund the deposit", ActionClass::AlwaysAsk),
            ("approve the new tenant", ActionClass::AlwaysAsk),
            ("accept the rental application", ActionClass::AlwaysAsk),
            ("agree to pay in two instalments", ActionClass::MoneyChange),
            ("charge the monthly subscription", ActionClass::MoneyChange),
            ("delete the expired booking", ActionClass::Deletion),
            ("cancel the subscription", ActionClass::Deletion),
            ("read the unpaid sheet", ActionClass::Other),
        ];
        for (step, class) in cases {
            assert_eq!(classify_step(step), class, "step {step:?}");
            assert_eq!(initial_limits("x", &[step]).steps[0].start, Level::Ask);
        }
    }

    #[test]
    fn mixed_steps_take_the_stricter_class() {
        assert_eq!(
            classify_step("refund the deposit and tell the tenant"),
            ActionClass::AlwaysAsk
        );
        assert_eq!(
            classify_step("charge the instalment and tell the tenant"),
            ActionClass::MoneyChange
        );
        assert_eq!(
            classify_step("delete the booking and notify the guest"),
            ActionClass::Deletion
        );
    }

    #[test]
    fn only_messages_and_routine_money_may_rise_and_money_stops_at_ask_if_unusual() {
        let g = initial_limits(
            "x",
            &[
                "send the reminder",
                "charge the late fee",
                "delete the old booking",
                "agree to pay in two instalments",
                "approve the new tenant",
            ],
        );
        assert!(g.may_reach(0, Level::Do));
        assert!(g.may_reach(1, Level::Ask) && !g.may_reach(1, Level::AskIfUnusual));
        assert!(g.may_reach(2, Level::Ask) && !g.may_reach(2, Level::DoAndReport));
        assert!(g.may_reach(3, Level::AskIfUnusual) && !g.may_reach(3, Level::DoAndReport));
        assert!(g.may_reach(4, Level::Ask) && !g.may_reach(4, Level::AskIfUnusual));
        assert!(!g.may_reach(9, Level::Ask), "unknown step index");
    }

    #[test]
    fn the_money_ceiling_is_ask_if_unusual_and_the_hard_ask_list_stays_at_ask() {
        assert_eq!(MONEY_CEILING, Level::AskIfUnusual);
        assert_eq!(ActionClass::MoneyChange.max_level(), Level::AskIfUnusual);
        assert_eq!(ActionClass::AlwaysAsk.max_level(), Level::Ask);
        assert_eq!(ActionClass::Deletion.max_level(), Level::Ask);
    }

    #[test]
    fn levels_are_ordered_from_ask_to_do() {
        assert!(Level::Ask < Level::AskIfUnusual);
        assert!(Level::AskIfUnusual < Level::DoAndReport);
        assert!(Level::DoAndReport < Level::Do);
    }
}
