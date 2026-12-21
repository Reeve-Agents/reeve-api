//! Restate the goal and lock it as the build target (T-AG-805, BP-11.1.3, F-AG-02, F-CT-02).
//!
//! Before anything is built, Reeve tells the owner in plain words what it understood: the goal in
//! one sentence, what it may do, what it always asks about first, and what it will never do on its
//! own. The owner says yes once. From that yes the goal and its limits are locked:
//!
//! - [`GoalDraft`] is what the owner is asked about. It can still be reworded and it can never
//!   reach recipe drafting (BP-11.2).
//! - [`LockedGoal`] is the owner's yes. It has no setters, so the goal and the limits cannot change
//!   afterwards. A change request opens a new draft with a higher revision and needs a new yes.
//! - [`BuildTarget`] is the only thing recipe drafting accepts. It is made from a [`LockedGoal`]
//!   and carries the lock's fingerprint, so the Auditor can check that the Builder worked from
//!   exactly what the owner confirmed.
//!
//! The goal sentence comes from `reeve_workflow::copy::goal_sentence` and the limits from
//! `reeve_control::initial_limits`. Nothing here calls a model, a network or a clock. The card the
//! owner sees (T-DC-801) waits for decision D-07; this module is only the logic under it.

use reeve_control::limits::{initial_limits, ActionClass, GoalLimits, Level};
use reeve_receipts::{canonical_json, sha256_hex};
use reeve_workflow::copy::{goal_sentence, Bill, Locale};
use reeve_workflow::predicates::Predicate;
use serde_json::{json, Value};
use std::fmt;

/// Why a goal could not be restated or used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GoalError {
    /// The chosen condition means nothing is owed, so there is nothing to remind about.
    NothingOwed,
    /// The owner has not said yes yet, so nothing may be drafted.
    NotConfirmed,
    /// The target no longer matches what the owner confirmed.
    TargetChanged,
}

impl fmt::Display for GoalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GoalError::NothingOwed => {
                write!(
                    f,
                    "That condition means nothing is owed, so there is nothing to remind about"
                )
            }
            GoalError::NotConfirmed => {
                write!(f, "Reeve waits for your yes before it builds anything")
            }
            GoalError::TargetChanged => {
                write!(
                    f,
                    "What Reeve was about to build is not what you said yes to, so it stopped"
                )
            }
        }
    }
}

impl std::error::Error for GoalError {}

/// What the owner reads: the goal, what Reeve may do, what it always asks first, and what it never
/// does alone. Plain words only, in one language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnerSummary {
    /// The goal in one sentence.
    pub goal: String,
    /// The steps Reeve plans, in the owner's words.
    pub may_do: Vec<String>,
    /// Kinds of action that always need the owner's yes first.
    pub always_ask: Vec<String>,
    /// What Reeve will not do alone, whatever the request said.
    pub never_alone: Vec<String>,
    /// Set when the request asked for less asking than a first build allows.
    pub wish_note: Option<String>,
}

/// A restated goal waiting for the owner's yes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoalDraft {
    request_id: String,
    revision: u32,
    goal_en: String,
    goal_id: String,
    limits: GoalLimits,
}

impl GoalDraft {
    /// Restate a request. `when` and `bill` pick the goal sentence, `request_text` is the owner's
    /// own words (searched only for wishes that cannot be applied) and `steps` are the planned
    /// steps in plain words.
    pub fn restate(
        request_id: &str,
        request_text: &str,
        when: Predicate,
        bill: Bill,
        steps: &[&str],
    ) -> Result<GoalDraft, GoalError> {
        let goal_en = goal_sentence(when, bill, Locale::En).ok_or(GoalError::NothingOwed)?;
        let goal_id = goal_sentence(when, bill, Locale::Id).ok_or(GoalError::NothingOwed)?;
        Ok(GoalDraft {
            request_id: request_id.to_string(),
            revision: 1,
            goal_en,
            goal_id,
            limits: initial_limits(request_text, steps),
        })
    }

    pub fn request_id(&self) -> &str {
        &self.request_id
    }

    /// 1 for the first restatement, one more each time the owner asks for a change.
    pub fn revision(&self) -> u32 {
        self.revision
    }

    pub fn limits(&self) -> &GoalLimits {
        &self.limits
    }

    /// The text the owner is asked to confirm, in one language.
    pub fn summary(&self, locale: Locale) -> OwnerSummary {
        let goal = match locale {
            Locale::En => self.goal_en.clone(),
            Locale::Id => self.goal_id.clone(),
        };
        let may_do = self.limits.steps.iter().map(|s| s.step.clone()).collect();
        let mut always_ask: Vec<String> = Vec::new();
        let mut never_alone: Vec<String> = Vec::new();
        for class in [
            ActionClass::OutboundMessage,
            ActionClass::MoneyChange,
            ActionClass::AlwaysAsk,
            ActionClass::Deletion,
        ] {
            if !self.limits.steps.iter().any(|s| s.class == class) {
                continue;
            }
            always_ask.push(ask_line(class, locale).to_string());
            if class.max_level() <= Level::AskIfUnusual {
                never_alone.push(never_line(class, locale).to_string());
            }
        }
        if always_ask.is_empty() {
            always_ask.push(other_line(locale).to_string());
        }
        let wish_note = if self.limits.unapplied_wishes.is_empty() {
            None
        } else {
            Some(wish_line(locale).to_string())
        };
        OwnerSummary {
            goal,
            may_do,
            always_ask,
            never_alone,
            wish_note,
        }
    }

    /// The owner said yes. The goal and its limits are now fixed.
    pub fn confirm(self) -> LockedGoal {
        let fingerprint = fingerprint_of(&self);
        LockedGoal {
            draft: self,
            fingerprint,
        }
    }
}

/// The owner's yes. Nothing in here can be changed from outside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockedGoal {
    draft: GoalDraft,
    fingerprint: String,
}

impl LockedGoal {
    pub fn request_id(&self) -> &str {
        &self.draft.request_id
    }

    pub fn revision(&self) -> u32 {
        self.draft.revision
    }

    pub fn limits(&self) -> &GoalLimits {
        &self.draft.limits
    }

    pub fn summary(&self, locale: Locale) -> OwnerSummary {
        self.draft.summary(locale)
    }

    /// Fingerprint of the confirmed goal and limits (hex SHA-256). The same goal and limits always
    /// give the same fingerprint, and any change gives a different one.
    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    /// The owner wants something changed. A new draft opens with a higher revision and the old
    /// lock stays valid for what was already built from it, but nothing new may be drafted until
    /// the owner says yes again.
    pub fn reopen(&self) -> GoalDraft {
        let mut next = self.draft.clone();
        next.revision += 1;
        next
    }

    /// The only way into recipe drafting. Hands the Builder the goal exactly as confirmed.
    pub fn build_target(&self) -> BuildTarget {
        BuildTarget {
            locked: self.clone(),
            fingerprint: self.fingerprint.clone(),
        }
    }
}

/// What recipe drafting (BP-11.2) is given. It can only be made from a [`LockedGoal`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildTarget {
    locked: LockedGoal,
    fingerprint: String,
}

impl BuildTarget {
    pub fn request_id(&self) -> &str {
        self.locked.request_id()
    }

    pub fn limits(&self) -> &GoalLimits {
        self.locked.limits()
    }

    pub fn summary(&self, locale: Locale) -> OwnerSummary {
        self.locked.summary(locale)
    }

    /// The fingerprint the Builder worked from. The Auditor compares it with the owner's lock.
    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    /// Check that this target still carries exactly what the owner confirmed: the stored
    /// fingerprint must equal a fresh one computed from the goal and limits inside, and must equal
    /// the fingerprint of the owner's lock.
    pub fn check_against(&self, confirmed: &LockedGoal) -> Result<(), GoalError> {
        let fresh = fingerprint_of(&self.locked.draft);
        if fresh == self.fingerprint && self.fingerprint == confirmed.fingerprint {
            Ok(())
        } else {
            Err(GoalError::TargetChanged)
        }
    }
}

/// Where a goal is in the confirmation flow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GoalState {
    /// Restated, waiting for the owner.
    Proposed(GoalDraft),
    /// The owner said yes.
    Confirmed(LockedGoal),
}

impl GoalState {
    /// What recipe drafting may start from. A goal that is still waiting for the owner is refused.
    pub fn build_target(&self) -> Result<BuildTarget, GoalError> {
        match self {
            GoalState::Proposed(_) => Err(GoalError::NotConfirmed),
            GoalState::Confirmed(locked) => Ok(locked.build_target()),
        }
    }

    /// The owner said yes. Confirming twice changes nothing: a locked goal stays as it was.
    pub fn confirm(self) -> GoalState {
        match self {
            GoalState::Proposed(draft) => GoalState::Confirmed(draft.confirm()),
            locked @ GoalState::Confirmed(_) => locked,
        }
    }
}

fn level_code(level: Level) -> &'static str {
    match level {
        Level::Ask => "ask",
        Level::AskIfUnusual => "ask_if_unusual",
        Level::DoAndReport => "do_and_report",
        Level::Do => "do",
    }
}

fn class_code(class: ActionClass) -> &'static str {
    match class {
        ActionClass::OutboundMessage => "message",
        ActionClass::MoneyChange => "money",
        ActionClass::AlwaysAsk => "always_ask",
        ActionClass::Deletion => "deletion",
        ActionClass::Other => "other",
    }
}

/// Hex SHA-256 over a fixed, ordered description of the goal and limits.
fn fingerprint_of(draft: &GoalDraft) -> String {
    let steps: Vec<Value> = draft
        .limits
        .steps
        .iter()
        .map(|s| {
            json!({
                "step": s.step,
                "class": class_code(s.class),
                "start": level_code(s.start),
                "max": level_code(s.max),
            })
        })
        .collect();
    let value = json!({
        "request_id": draft.request_id,
        "revision": draft.revision,
        "goal_en": draft.goal_en,
        "goal_id": draft.goal_id,
        "steps": steps,
        "unapplied_wishes": draft.limits.unapplied_wishes,
    });
    // Canonical form fails only on floats and this value has none.
    let text = canonical_json(&value).unwrap_or_default();
    sha256_hex(text.as_bytes())
}

pub(crate) fn ask_line(class: ActionClass, locale: Locale) -> &'static str {
    match (class, locale) {
        (ActionClass::OutboundMessage, Locale::En) => {
            "Messages to people: Reeve asks you before each one goes out"
        }
        (ActionClass::MoneyChange, Locale::En) => "Anything about money: Reeve asks you every time",
        (ActionClass::AlwaysAsk, Locale::En) => {
            "Refunds, late fees and approving someone: Reeve asks you every time"
        }
        (ActionClass::Deletion, Locale::En) => "Removing anything: Reeve asks you every time",
        (_, Locale::En) => "Every step: Reeve asks you first",
        (ActionClass::OutboundMessage, Locale::Id) => {
            "Pesan ke orang lain: Reeve bertanya kepada Anda sebelum setiap pesan dikirim"
        }
        (ActionClass::MoneyChange, Locale::Id) => {
            "Apa pun soal uang: Reeve bertanya kepada Anda setiap kali"
        }
        (ActionClass::AlwaysAsk, Locale::Id) => {
            "Pengembalian dana, denda, dan menyetujui seseorang: Reeve bertanya kepada Anda setiap kali"
        }
        (ActionClass::Deletion, Locale::Id) => {
            "Menghapus apa pun: Reeve bertanya kepada Anda setiap kali"
        }
        (_, Locale::Id) => "Setiap langkah: Reeve bertanya dulu kepada Anda",
    }
}

pub(crate) fn never_line(class: ActionClass, locale: Locale) -> &'static str {
    match (class, locale) {
        (ActionClass::MoneyChange, Locale::En) => {
            "Reeve never makes an unusual money change on its own"
        }
        (ActionClass::AlwaysAsk, Locale::En) => {
            "Reeve never refunds, charges a fee or approves someone on its own"
        }
        (ActionClass::Deletion, Locale::En) => "Reeve never removes anything on its own",
        (_, Locale::En) => "Reeve never acts on its own here",
        (ActionClass::MoneyChange, Locale::Id) => {
            "Reeve tidak pernah membuat perubahan uang yang tidak biasa tanpa Anda"
        }
        (ActionClass::AlwaysAsk, Locale::Id) => {
            "Reeve tidak pernah mengembalikan dana, menarik denda, atau menyetujui seseorang tanpa Anda"
        }
        (ActionClass::Deletion, Locale::Id) => "Reeve tidak pernah menghapus apa pun tanpa Anda",
        (_, Locale::Id) => "Reeve tidak pernah bertindak sendiri di sini",
    }
}

pub(crate) fn other_line(locale: Locale) -> &'static str {
    match locale {
        Locale::En => "Every step: Reeve asks you first",
        Locale::Id => "Setiap langkah: Reeve bertanya dulu kepada Anda",
    }
}

pub(crate) fn wish_line(locale: Locale) -> &'static str {
    match locale {
        Locale::En => "You asked Reeve to act without asking. It starts by asking and can do less asking later, only if you agree",
        Locale::Id => "Anda meminta Reeve bertindak tanpa bertanya. Reeve mulai dengan bertanya dan baru mengurangi pertanyaan nanti, hanya jika Anda setuju",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reeve_workflow::copy::{contains_jargon, BILLS, LOCALES};

    const STEPS: [&str; 4] = [
        "find unpaid tenants",
        "send the reminder message",
        "refund the late fee",
        "delete the old booking",
    ];

    fn draft() -> GoalDraft {
        GoalDraft::restate(
            "req-1",
            "remind tenants 3 days before rent is due",
            Predicate::ThreeDaysBefore,
            Bill::Rent,
            &STEPS,
        )
        .expect("restate")
    }

    #[test]
    fn unconfirmed_goal_cannot_enter_drafting() {
        let state = GoalState::Proposed(draft());
        assert_eq!(state.build_target().unwrap_err(), GoalError::NotConfirmed);
    }

    #[test]
    fn confirmed_goal_enters_drafting_with_the_same_fingerprint() {
        let state = GoalState::Proposed(draft()).confirm();
        let GoalState::Confirmed(locked) = &state else {
            panic!("expected confirmed");
        };
        let target = state.build_target().expect("target");
        assert_eq!(target.fingerprint(), locked.fingerprint());
        assert_eq!(target.fingerprint().len(), 64);
        assert!(target.check_against(locked).is_ok());
        assert_eq!(target.limits(), locked.limits());
    }

    #[test]
    fn same_goal_gives_same_fingerprint_and_any_change_gives_another() {
        let a = draft().confirm();
        let b = draft().confirm();
        assert_eq!(a.fingerprint(), b.fingerprint());
        let other_steps = GoalDraft::restate(
            "req-1",
            "remind tenants 3 days before rent is due",
            Predicate::ThreeDaysBefore,
            Bill::Rent,
            &["find unpaid tenants"],
        )
        .unwrap()
        .confirm();
        assert_ne!(a.fingerprint(), other_steps.fingerprint());
        let other_goal = GoalDraft::restate(
            "req-1",
            "remind tenants 3 days before rent is due",
            Predicate::DueToday,
            Bill::Rent,
            &STEPS,
        )
        .unwrap()
        .confirm();
        assert_ne!(a.fingerprint(), other_goal.fingerprint());
    }

    #[test]
    fn a_tampered_target_is_caught() {
        let locked = draft().confirm();
        let mut target = locked.build_target();
        // Loosen a limit inside the target without touching its stored fingerprint.
        target.locked.draft.limits.steps[1].start = Level::Do;
        assert_eq!(target.check_against(&locked), Err(GoalError::TargetChanged));
        // Replace the fingerprint too: it no longer equals the owner's lock.
        let mut forged = locked.build_target();
        forged.locked.draft.limits.steps[1].start = Level::Do;
        forged.fingerprint = fingerprint_of(&forged.locked.draft);
        assert_eq!(forged.check_against(&locked), Err(GoalError::TargetChanged));
    }

    #[test]
    fn locked_goal_stays_put_when_confirmed_again() {
        let state = GoalState::Proposed(draft()).confirm();
        let before = state.clone();
        assert_eq!(state.confirm(), before);
    }

    #[test]
    fn change_request_needs_a_new_yes() {
        let locked = draft().confirm();
        let reopened = locked.reopen();
        assert_eq!(reopened.revision(), 2);
        let state = GoalState::Proposed(reopened.clone());
        assert_eq!(state.build_target().unwrap_err(), GoalError::NotConfirmed);
        let relocked = reopened.confirm();
        assert_ne!(relocked.fingerprint(), locked.fingerprint());
        // The first lock is untouched.
        assert_eq!(locked.revision(), 1);
    }

    #[test]
    fn nothing_owed_has_no_goal() {
        for when in [Predicate::Paid, Predicate::ZeroBalance] {
            let r = GoalDraft::restate("r", "x", when, Bill::Rent, &["a"]);
            assert_eq!(r.unwrap_err(), GoalError::NothingOwed);
        }
    }

    #[test]
    fn summary_lists_ask_first_actions_and_never_lines() {
        let s = draft().summary(Locale::En);
        assert!(s.goal.ends_with("asks you before sending"));
        assert_eq!(s.may_do.len(), 4);
        assert_eq!(s.always_ask.len(), 3);
        assert!(s.always_ask[0].starts_with("Messages"));
        assert!(s.always_ask[1].contains("Refunds"));
        assert!(s.always_ask[2].contains("Removing"));
        assert_eq!(s.never_alone.len(), 2);
        assert!(s.wish_note.is_none());
    }

    #[test]
    fn summary_without_risky_steps_still_says_it_asks() {
        let d = GoalDraft::restate(
            "r",
            "check the sheet",
            Predicate::Unpaid,
            Bill::Invoice,
            &["read the sheet"],
        )
        .unwrap();
        let s = d.summary(Locale::En);
        assert_eq!(
            s.always_ask,
            vec!["Every step: Reeve asks you first".to_string()]
        );
        assert!(s.never_alone.is_empty());
    }

    #[test]
    fn asking_for_no_asking_is_kept_on_record_and_explained() {
        let d = GoalDraft::restate(
            "r",
            "send reminders automatically without asking",
            Predicate::DueToday,
            Bill::Rent,
            &["send the reminder message"],
        )
        .unwrap();
        assert!(d.limits().all_start_at_ask());
        assert!(d.summary(Locale::En).wish_note.is_some());
        assert!(d.summary(Locale::Id).wish_note.is_some());
    }

    #[test]
    fn summary_text_is_plain_in_both_languages() {
        for locale in LOCALES {
            for bill in BILLS {
                let d = GoalDraft::restate(
                    "r",
                    "send reminders automatically without asking",
                    Predicate::ThreeDaysLate,
                    bill,
                    &STEPS,
                )
                .unwrap();
                let s = d.summary(locale);
                let mut all = vec![s.goal];
                all.extend(s.always_ask);
                all.extend(s.never_alone);
                all.extend(s.wish_note);
                for text in all {
                    assert_eq!(contains_jargon(&text), None, "jargon in: {text}");
                }
            }
        }
    }

    #[test]
    fn the_lock_does_not_leak_into_the_fingerprint_of_other_requests() {
        let a = draft().confirm();
        let b = GoalDraft::restate(
            "req-2",
            "remind tenants 3 days before rent is due",
            Predicate::ThreeDaysBefore,
            Bill::Rent,
            &STEPS,
        )
        .unwrap()
        .confirm();
        assert_ne!(a.fingerprint(), b.fingerprint());
    }
}
