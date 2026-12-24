//! T-CT-920 (F-CT-02, SEQ-CT-02, BR-001, BR-002, D-16): a class only gets more freedom on proof.
//!
//! Every action class starts at "ask" (BR-001). It may be offered one level up only when the
//! ledger shows enough **clean runs** of that exact version, counted by this module and never told
//! to it by the caller:
//!
//! - **20 clean runs** for reminders and other messages (and for anything else that only reads
//!   or drafts): [`MESSAGE_CLEAN_RUNS`], the same number as
//!   [`crate::limits::PROMOTE_AFTER_APPROVED_RUNS`] (D-16).
//! - **50 clean runs** for money actions: [`MONEY_CLEAN_RUNS`] (Hans, 2026-12-20).
//! - **Deletions never rise**: they stay at "ask" and have no count.
//!
//! The two numbers are a setting ([`Thresholds`]), but a setting can only make the wait longer:
//! asking for fewer runs than the floor is raised back to the floor, so no setting can promote
//! below 20 (messages) or 50 (money).
//!
//! **What counts.** A clean run is one `auto_run` decision receipt, written by [`record_run`], for
//! one run id of one version and one class, written only while that version still has a passing
//! audit and the owner's yes. The same run id counts once. An `override`, a `complaint` or an `undo`
//! (BR-002) restarts the count for that version and class, and so does every move up a level
//! (the count is for the level the class stands on now).
//!
//! **An edit starts again from zero.** Runs belong to one version, named by its hash. An edited
//! workflow is a new version: it has no runs, no audit and no owner yes yet, so [`standing`] says
//! [`Standing::NotChecked`] or [`Standing::NotApproved`] until it is checked and approved afresh
//! (fresh checking and fresh approval, BR-026, BR-027). Runs of the old version never carry over.
//!
//! **The owner decides.** [`standing`] only says the class *may be offered* a higher level.
//! [`promote`] moves it only with the owner's (or a manager's) passkey, one level at a time (a class
//! cannot skip a level), never above its ceiling, and it re-counts from the ledger first. The
//! ceiling is [`crate::limits::ActionClass::max_level`]. Hans decided it on 2026-12-21 (KEP-21,
//! BR-001): after 50 clean runs a routine money class may rise one level, to "ask if unusual",
//! and no further, so an amount that matches the approved workflow and past clean runs goes through
//! by itself and anything different asks. Refunds, late fees and acceptance decisions such as
//! approving a tenant ([`ActionClass::AlwaysAsk`]) and deletions never rise above "ask". Raising
//! the ceiling again is a business-rule change that only Hans can make;
//! [`Policy::with_money_ceiling`] can only lower it.
//!
//! Receipts carry short codes and hashes only: no names, contacts or amounts. Library only: no
//! network, no clock of its own (time comes in as Unix seconds), no model calls.

use crate::global_pause::{credential_ok, PasskeyRecord};
use crate::limits::{ActionClass, Level, MONEY_CEILING, PROMOTE_AFTER_APPROVED_RUNS};
use crate::p2_defs::{Choice, OnSilence, P2Template, Undo};
use crate::role::Role;
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{
    append_checked, canonical_json, sha256_hex, verify, ApprovalOutcome, Body, DecisionBody, Entry,
    GuardError, Ledger, PiiScanner, Store,
};
use reeve_verify::{decisions_for, verify_version_audit, Lang, OwnerDecision};
use serde_json::json;
use std::collections::BTreeSet;
use std::fmt;

// ---- what is counted, and how many it takes: here and nowhere else ----
//
// The number for messages is `limits::PROMOTE_AFTER_APPROVED_RUNS`; every other name for it points
// there. What counts as one is `proof`, below. The words for it on the screen are `offer::COUNTED` in
// the app.

/// How much the clean outcomes prove, in the unit of [`MESSAGE_CLEAN_RUNS`] and [`MONEY_CLEAN_RUNS`]:
/// one for each run, however many messages it had.
fn proof(clean: &BTreeSet<&str>) -> u32 {
    u32::try_from(clean.len()).unwrap_or(u32::MAX)
}

/// Clean runs a reminder or other message class needs before it may be offered a higher level.
pub const MESSAGE_CLEAN_RUNS: u32 = PROMOTE_AFTER_APPROVED_RUNS;
/// Clean runs a money class needs (Hans, 2026-12-20).
pub const MONEY_CLEAN_RUNS: u32 = 50;

/// The agent name on run outcome receipts.
pub const AGENT: &str = "autonomy";
/// The rulebook name on an owner's yes to a move up a level.
pub const RULEBOOK: &str = "autonomy";

const CLEAN: &str = "auto_run";
const OVERRIDE: &str = "override";
const COMPLAINT: &str = "complaint";
const UNDO: &str = "undo";
const ASK_AGAIN: &str = "ask_again";
const OTHER_ANSWER: &str = "other_answer";

/// Whether this outcome starts the count again and takes one level back (BR-002).
fn sets_back(action: &str) -> bool {
    [OVERRIDE, COMPLAINT, UNDO, ASK_AGAIN, OTHER_ANSWER].contains(&action)
}

/// How many clean runs each kind of class needs. Built only through [`Thresholds::new`], which
/// never goes below the floors, so a setting cannot weaken the rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Thresholds {
    messages: u32,
    money: u32,
}

impl Default for Thresholds {
    fn default() -> Thresholds {
        Thresholds {
            messages: MESSAGE_CLEAN_RUNS,
            money: MONEY_CLEAN_RUNS,
        }
    }
}

impl Thresholds {
    /// A setting. A value below the floor (20 for messages, 50 for money) is raised to the floor.
    pub fn new(messages: u32, money: u32) -> Thresholds {
        Thresholds {
            messages: messages.max(MESSAGE_CLEAN_RUNS),
            money: money.max(MONEY_CLEAN_RUNS),
        }
    }

    /// Clean runs needed for this class. `None` for a deletion or a hard-ask step (refund, late
    /// fee, acceptance decision): it never rises, so no count helps.
    pub fn needed(&self, class: ActionClass) -> Option<u32> {
        match class {
            ActionClass::OutboundMessage | ActionClass::Other => Some(self.messages),
            ActionClass::MoneyChange => Some(self.money),
            ActionClass::Deletion | ActionClass::AlwaysAsk => None,
        }
    }
}

/// The run counts and the highest level a class may reach.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Policy {
    pub thresholds: Thresholds,
    money_ceiling: Level,
}

impl Default for Policy {
    fn default() -> Policy {
        Policy {
            thresholds: Thresholds::default(),
            money_ceiling: MONEY_CEILING,
        }
    }
}

impl Policy {
    pub fn with_thresholds(thresholds: Thresholds) -> Policy {
        Policy {
            thresholds,
            ..Policy::default()
        }
    }

    /// Set the money ceiling lower than the default, for example to keep one workspace at "ask".
    /// It can never go above [`MONEY_CEILING`] ("ask if unusual", KEP-21): a higher value is cut
    /// back to it. Only a new rule from Hans can move that limit.
    pub fn with_money_ceiling(mut self, ceiling: Level) -> Policy {
        self.money_ceiling = ceiling.min(MONEY_CEILING);
        self
    }

    /// The highest level the class may reach. Deletions and the hard-ask list (refunds, late fees,
    /// acceptance decisions) always stay at "ask".
    pub fn ceiling(&self, class: ActionClass) -> Level {
        match class {
            ActionClass::MoneyChange => self.money_ceiling,
            ActionClass::Deletion | ActionClass::AlwaysAsk => Level::Ask,
            other => other.max_level(),
        }
    }
}

/// The short code for a class on a receipt.
pub fn class_code(class: ActionClass) -> &'static str {
    match class {
        ActionClass::OutboundMessage => "message",
        ActionClass::MoneyChange => "money",
        ActionClass::AlwaysAsk => "always_ask",
        ActionClass::Deletion => "deletion",
        ActionClass::Other => "other",
    }
}

/// How a run ended, as far as the next level is concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunOutcome {
    /// The run did what was approved and nobody objected.
    Clean,
    /// The owner changed what Reeve did (BR-002).
    Override,
    /// A person who received something complained (BR-002).
    Complaint,
    /// The owner took a message back inside the undo window (BR-002).
    Undo,
    /// The owner wants to be asked each time again. Nothing went wrong with a message.
    AskAgain,
    /// The owner gave another answer than the one Reeve would have given.
    OtherAnswer,
}

impl RunOutcome {
    fn word(self) -> &'static str {
        match self {
            RunOutcome::Clean => CLEAN,
            RunOutcome::Override => OVERRIDE,
            RunOutcome::Complaint => COMPLAINT,
            RunOutcome::Undo => UNDO,
            RunOutcome::AskAgain => ASK_AGAIN,
            RunOutcome::OtherAnswer => OTHER_ANSWER,
        }
    }
}

/// Where a class stands for one version, from the ledger alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// This exact version has no passing audit (or the ledger cannot be read). Check it first.
    NotChecked,
    /// This exact version has no owner yes (or its latest answer is not a yes). Ask first.
    NotApproved,
    /// The class already stands at its ceiling. There is nothing higher to offer.
    AtCeiling,
    /// Not enough clean runs yet.
    NotYet { have: u32, need: u32 },
    /// Enough clean runs: Reeve may ask the owner to allow this level.
    Ready { have: u32, to: Level },
}

/// Why a run outcome or a move up was refused. Nothing was written.
#[derive(Debug)]
pub enum AutonomyError {
    /// The version has no passing audit for this suite: a run of it counts for nothing.
    NotChecked,
    /// The version has no owner yes: a run of it counts for nothing.
    NotApproved,
    /// Only the owner or a manager may allow a higher level.
    WrongRole,
    /// A move up needs a passkey-approved record.
    NoPasskey,
    /// No clock: nothing is stamped without a time.
    ClockUnavailable,
    /// The class is not ready (the standing says why).
    NotReady(Standing),
    /// The ledger refused the receipt.
    Receipt(GuardError),
    /// A run id or version hash is empty or not in the expected shape.
    BadInput,
}

impl AutonomyError {
    /// Plain words for the owner. No codes.
    pub fn owner_message(&self, lang: Lang) -> &'static str {
        let en = lang == Lang::English;
        match self {
            AutonomyError::NotChecked => {
                if en {
                    "This version has not been checked yet, so nothing was counted."
                } else {
                    "Versi ini belum diperiksa, jadi tidak ada yang dihitung."
                }
            }
            AutonomyError::NotApproved => {
                if en {
                    "This version has no approval from you yet, so nothing was counted."
                } else {
                    "Versi ini belum Anda setujui, jadi tidak ada yang dihitung."
                }
            }
            AutonomyError::WrongRole => crate::role::Role::Viewer.refusal(lang),
            AutonomyError::NoPasskey => {
                if en {
                    "Allowing more freedom needs your passkey. Nothing was changed."
                } else {
                    "Memberi kebebasan lebih perlu passkey Anda. Tidak ada yang diubah."
                }
            }
            AutonomyError::ClockUnavailable => {
                if en {
                    "Reeve has no time to stamp this with, so nothing was changed."
                } else {
                    "Reeve tidak punya waktu untuk mencatat ini, jadi tidak ada yang diubah."
                }
            }
            AutonomyError::NotReady(_) => {
                if en {
                    "It is not ready for more freedom yet. Nothing was changed."
                } else {
                    "Belum waktunya diberi kebebasan lebih. Tidak ada yang diubah."
                }
            }
            AutonomyError::Receipt(_) => {
                if en {
                    "Reeve could not save this, so nothing was changed."
                } else {
                    "Reeve tidak bisa menyimpan ini, jadi tidak ada yang diubah."
                }
            }
            AutonomyError::BadInput => {
                if en {
                    "Reeve could not read which run this is, so nothing was changed."
                } else {
                    "Reeve tidak bisa membaca putaran yang dimaksud, jadi tidak ada yang diubah."
                }
            }
        }
    }
}

impl fmt::Display for AutonomyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AutonomyError::NotChecked => write!(f, "version not checked"),
            AutonomyError::NotApproved => write!(f, "version not approved"),
            AutonomyError::WrongRole => write!(f, "role may not decide"),
            AutonomyError::NoPasskey => write!(f, "no passkey"),
            AutonomyError::ClockUnavailable => write!(f, "no clock"),
            AutonomyError::NotReady(s) => write!(f, "not ready: {s:?}"),
            AutonomyError::Receipt(e) => write!(f, "receipt refused: {e}"),
            AutonomyError::BadInput => write!(f, "bad input"),
        }
    }
}

impl std::error::Error for AutonomyError {}

/// What [`record_run`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recorded {
    /// A new receipt was written.
    Written,
    /// This run was already counted for this version and class. Nothing was written.
    AlreadyCounted,
}

fn is_hash(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn text_of<'a>(e: &'a Entry, key: &str) -> Option<&'a str> {
    e.fields().get(key).and_then(|v| v.as_str())
}

/// The run outcomes in the chain for one version and class: (seq, run id, action).
fn outcomes<'a>(
    entries: &'a [Entry],
    version: &'a str,
    class: &'a str,
) -> impl Iterator<Item = (i64, &'a str, &'a str)> + 'a {
    entries.iter().filter_map(move |e| {
        if text_of(e, "kind")? != "decision"
            || text_of(e, "agent")? != AGENT
            || text_of(e, "conversation_id")? != version
            || text_of(e, "action_class")? != class
        {
            return None;
        }
        Some((e.seq()?, text_of(e, "run_id")?, text_of(e, "action")?))
    })
}

/// The key that names one move up a level for one version and class.
fn level_key(version: &str, class: &str, to: Level) -> String {
    format!("{version}:{class}:{}", level_word(to))
}

fn level_word(level: Level) -> &'static str {
    match level {
        Level::Ask => "ask",
        Level::AskIfUnusual => "ask_if_unusual",
        Level::DoAndReport => "do_and_report",
        Level::Do => "do",
    }
}

fn one_higher(level: Level) -> Level {
    match level {
        Level::Ask => Level::AskIfUnusual,
        Level::AskIfUnusual => Level::DoAndReport,
        Level::DoAndReport | Level::Do => Level::Do,
    }
}

/// The seq of the latest owner yes for `version`, or `None` when the latest answer is not a yes.
fn approved_at(entries: &[Entry], version: &str) -> Option<i64> {
    match decisions_for(entries, version).last() {
        Some((seq, OwnerDecision::Approved)) => Some(*seq),
        _ => None,
    }
}

/// Clean runs counted from the ledger for this version and class: after the owner's yes, after the
/// last override, complaint, undo or move up, each run id once.
pub fn clean_runs(entries: &[Entry], version: &str, class: ActionClass) -> u32 {
    let yes = approved_at(entries, version);
    yes.map_or(0, |yes| counted_after(entries, version, class, yes))
}

/// The clean ones after this place in the ledger, each run id once.
fn counted_after(entries: &[Entry], version: &str, class: ActionClass, from: i64) -> u32 {
    let code = class_code(class);
    let mut start = from;
    for (seq, _, action) in outcomes(entries, version, code) {
        if sets_back(action) {
            start = start.max(seq);
        }
    }
    let prefix = format!("{version}:{code}:");
    for e in entries {
        if text_of(e, "kind") == Some("approval")
            && text_of(e, "rulebook_id") == Some(RULEBOOK)
            && text_of(e, "settlement_key").is_some_and(|k| k.starts_with(&prefix))
        {
            if let Some(seq) = e.seq() {
                start = start.max(seq);
            }
        }
    }
    let runs: BTreeSet<&str> = outcomes(entries, version, code)
        .filter(|(seq, _, action)| *seq > start && *action == CLEAN)
        .map(|(_, run, _)| run)
        .collect();
    proof(&runs)
}

/// The level this version stands on, from the receipts alone. After the owner's yes to the version
/// it is "ask". Each step the owner allowed ([`promote`]) is one up, each override, complaint or undo
/// one down (BR-002). A step that does not follow from the level before it counts for nothing.
pub fn level_now(entries: &[Entry], version: &str, class: ActionClass) -> Level {
    let Some(yes) = approved_at(entries, version) else {
        return Level::Ask;
    };
    let code = class_code(class);
    let mut level = Level::Ask;
    for e in entries.iter().filter(|e| e.seq().is_some_and(|s| s > yes)) {
        match text_of(e, "kind") {
            Some("approval") => {
                let to = one_higher(level);
                let given = e.fields().get("outcome").is_none()
                    && text_of(e, "credential_id").is_some_and(|c| !c.is_empty());
                if given
                    && text_of(e, "rulebook_id") == Some(RULEBOOK)
                    && text_of(e, "settlement_key") == Some(&level_key(version, code, to))
                {
                    level = to;
                }
            }
            Some("decision")
                if text_of(e, "agent") == Some(AGENT)
                    && text_of(e, "conversation_id") == Some(version)
                    && text_of(e, "action_class") == Some(code)
                    && text_of(e, "action").is_some_and(sets_back) =>
            {
                level = after_setback(level);
            }
            _ => {}
        }
    }
    level
}

/// Clean answers of one kind of question (T-CN-955): like [`clean_runs`], for something the owner
/// never approved as a whole, because each answer had their yes. So it does not wait for a yes to
/// the version; the check of the version is still needed to write one down ([`record_answer`]).
pub fn clean_answers(entries: &[Entry], version: &str, class: ActionClass) -> u32 {
    counted_after(entries, version, class, -1)
}

/// Writes one outcome of an answer. A clean one only for a version with a passing audit, and once
/// for each run id. Bad news is always written.
#[allow(clippy::too_many_arguments)]
pub fn record_answer<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    suite_version: &str,
    kind_id: &str,
    version: &str,
    run_id: &str,
    outcome: RunOutcome,
) -> Result<Recorded, AutonomyError> {
    let class = ActionClass::OutboundMessage;
    write_outcome(
        ledger,
        scanner,
        now,
        suite_version,
        kind_id,
        version,
        run_id,
        class,
        outcome,
        false,
    )
}

/// Lets one kind of answer rise one level, on the owner's own passkey. A manager may not: these are
/// words in the owner's name. The owner's yes to the version has to be written first; the count is
/// taken again from the ledger, whatever the caller believed.
#[allow(clippy::too_many_arguments)]
pub fn promote_answers<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    role: Role,
    passkey: Option<PasskeyRecord<'_>>,
    suite_version: &str,
    version: &str,
    policy: &Policy,
) -> Result<Level, AutonomyError> {
    let class = ActionClass::OutboundMessage;
    if role != Role::Owner {
        return Err(AutonomyError::WrongRole);
    }
    let now = now.ok_or(AutonomyError::ClockUnavailable)?;
    let record = passkey
        .filter(|p| credential_ok(p.credential_id))
        .ok_or(AutonomyError::NoPasskey)?;
    let entries = ledger
        .store()
        .entries()
        .map_err(|_| AutonomyError::NotChecked)?;
    if verify(&entries).is_err() || verify_version_audit(&entries, version, suite_version).is_err()
    {
        return Err(AutonomyError::NotChecked);
    }
    if approved_at(&entries, version).is_none() {
        return Err(AutonomyError::NotApproved);
    }
    let need = policy.thresholds.needed(class).unwrap_or(u32::MAX);
    let have = clean_answers(&entries, version, class);
    if level_now(&entries, version, class) != Level::Ask || have < need {
        return Err(AutonomyError::NotReady(Standing::NotYet { have, need }));
    }
    let to = Level::AskIfUnusual;
    let key = level_key(version, class_code(class), to);
    let body = Body::Approval {
        at: wib_timestamp(now as i64),
        rulebook_id: RULEBOOK.to_string(),
        receipt_hash: sha256_hex(key.as_bytes()),
        credential_id: record.credential_id.to_string(),
        settlement_key: Some(key),
        outcome: None,
    };
    append_checked(ledger, scanner, &body).map_err(AutonomyError::Receipt)?;
    Ok(to)
}

/// Where this class stands for this version. Counted from the ledger only. Fails closed: a ledger
/// that cannot be read or verified reads as "not checked".
pub fn standing<S: Store>(
    ledger: &Ledger<S>,
    suite_version: &str,
    version: &str,
    class: ActionClass,
    current: Level,
    policy: &Policy,
) -> Standing {
    let Ok(entries) = ledger.store().entries() else {
        return Standing::NotChecked;
    };
    if verify(&entries).is_err() || verify_version_audit(&entries, version, suite_version).is_err()
    {
        return Standing::NotChecked;
    }
    if approved_at(&entries, version).is_none() {
        return Standing::NotApproved;
    }
    let Some(need) = policy.thresholds.needed(class) else {
        return Standing::AtCeiling;
    };
    if current >= policy.ceiling(class) {
        return Standing::AtCeiling;
    }
    let have = clean_runs(&entries, version, class);
    if have < need {
        return Standing::NotYet { have, need };
    }
    Standing::Ready {
        have,
        to: one_higher(current),
    }
}

/// Write one run outcome. A clean run is written only while the version has a passing audit and
/// the owner's yes, and only once per run id. An override, a complaint or an undo is always written:
/// bad news is never held back. Nothing here changes a level; see [`promote`].
#[allow(clippy::too_many_arguments)]
pub fn record_run<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    suite_version: &str,
    workflow_id: &str,
    version: &str,
    run_id: &str,
    class: ActionClass,
    outcome: RunOutcome,
) -> Result<Recorded, AutonomyError> {
    write_outcome(
        ledger,
        scanner,
        now,
        suite_version,
        workflow_id,
        version,
        run_id,
        class,
        outcome,
        true,
    )
}

#[allow(clippy::too_many_arguments)]
fn write_outcome<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    suite_version: &str,
    workflow_id: &str,
    version: &str,
    run_id: &str,
    class: ActionClass,
    outcome: RunOutcome,
    needs_yes: bool,
) -> Result<Recorded, AutonomyError> {
    let now = now.ok_or(AutonomyError::ClockUnavailable)?;
    if !is_hash(version) || run_id.trim().is_empty() || workflow_id.trim().is_empty() {
        return Err(AutonomyError::BadInput);
    }
    let entries = ledger
        .store()
        .entries()
        .map_err(|_| AutonomyError::NotChecked)?;
    let code = class_code(class);
    if outcome == RunOutcome::Clean {
        if verify(&entries).is_err()
            || verify_version_audit(&entries, version, suite_version).is_err()
        {
            return Err(AutonomyError::NotChecked);
        }
        let yes = approved_at(&entries, version);
        if needs_yes && yes.is_none() {
            return Err(AutonomyError::NotApproved);
        }
        let start = if needs_yes { yes.unwrap_or(0) } else { -1 };
        if outcomes(&entries, version, code)
            .any(|(seq, run, action)| seq > start && run == run_id && action == CLEAN)
        {
            return Ok(Recorded::AlreadyCounted);
        }
    }
    let trace = sha256_hex(
        canonical_json(&json!({
            "version": version,
            "run": run_id,
            "class": code,
            "outcome": outcome.word(),
        }))
        .unwrap_or_default()
        .as_bytes(),
    );
    let body = Body::Decision(DecisionBody {
        at: wib_timestamp(now as i64),
        workspace: workflow_id.to_string(),
        run_id: run_id.to_string(),
        agent: AGENT.to_string(),
        conversation_id: version.to_string(),
        trace_hash: trace,
        action: Some(outcome.word().to_string()),
        action_class: Some(code.to_string()),
        subject: None,
    });
    append_checked(ledger, scanner, &body).map_err(AutonomyError::Receipt)?;
    Ok(Recorded::Written)
}

/// Move a class one level up, with the owner's passkey. Re-counts from the ledger first, so a
/// stale "ready" from earlier cannot be used. Returns the new level. The count starts again at
/// the new level.
#[allow(clippy::too_many_arguments)]
pub fn promote<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    role: Role,
    passkey: Option<PasskeyRecord<'_>>,
    suite_version: &str,
    version: &str,
    class: ActionClass,
    current: Level,
    policy: &Policy,
) -> Result<Level, AutonomyError> {
    if !role.may_decide() {
        return Err(AutonomyError::WrongRole);
    }
    let now = now.ok_or(AutonomyError::ClockUnavailable)?;
    let record = passkey
        .filter(|p| credential_ok(p.credential_id))
        .ok_or(AutonomyError::NoPasskey)?;
    let to = match standing(ledger, suite_version, version, class, current, policy) {
        Standing::Ready { to, .. } => to,
        Standing::NotChecked => return Err(AutonomyError::NotChecked),
        Standing::NotApproved => return Err(AutonomyError::NotApproved),
        other => return Err(AutonomyError::NotReady(other)),
    };
    let key = level_key(version, class_code(class), to);
    let body = Body::Approval {
        at: wib_timestamp(now as i64),
        rulebook_id: RULEBOOK.to_string(),
        receipt_hash: sha256_hex(key.as_bytes()),
        credential_id: record.credential_id.to_string(),
        settlement_key: Some(key),
        outcome: None,
    };
    append_checked(ledger, scanner, &body).map_err(AutonomyError::Receipt)?;
    Ok(to)
}

/// Writes down that the owner did not take the offer: the level stays, and the count for the next
/// offer starts again. Asking more is always allowed, so this needs no passkey. `by` says who or what
/// answered.
pub fn keep_asking<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    by: &str,
    version: &str,
    class: ActionClass,
) -> Result<(), AutonomyError> {
    let now = now.ok_or(AutonomyError::ClockUnavailable)?;
    if !is_hash(version) || by.trim().is_empty() {
        return Err(AutonomyError::BadInput);
    }
    let level = level_now(
        &ledger
            .store()
            .entries()
            .map_err(|_| AutonomyError::NotChecked)?,
        version,
        class,
    );
    let key = level_key(version, class_code(class), one_higher(level));
    let body = Body::Approval {
        at: wib_timestamp(now as i64),
        rulebook_id: RULEBOOK.to_string(),
        receipt_hash: sha256_hex(key.as_bytes()),
        credential_id: by.to_string(),
        settlement_key: Some(key),
        outcome: Some(ApprovalOutcome::Declined),
    };
    append_checked(ledger, scanner, &body).map_err(AutonomyError::Receipt)?;
    Ok(())
}

/// The level after an override, a complaint or an undo: one lower at once (BR-002).
pub fn after_setback(current: Level) -> Level {
    current.one_lower()
}

/// One plain line about where a class stands, in either language. Counts only: no names, no
/// hashes, no codes.
pub fn standing_line(s: &Standing, subject: &str, lang: Lang) -> String {
    let en = lang == Lang::English;
    match s {
        Standing::NotChecked => {
            if en {
                format!(
                    "{subject} has not been checked in its current form, so it keeps asking you."
                )
            } else {
                format!("{subject} belum diperiksa dalam bentuknya sekarang, jadi tetap bertanya kepada Anda.")
            }
        }
        Standing::NotApproved => {
            if en {
                format!("{subject} has no approval from you in its current form, so it keeps asking you.")
            } else {
                format!("{subject} belum Anda setujui dalam bentuknya sekarang, jadi tetap bertanya kepada Anda.")
            }
        }
        Standing::AtCeiling => {
            if en {
                format!("{subject} is already as free as it is allowed to be.")
            } else {
                format!("{subject} sudah sebebas yang diizinkan.")
            }
        }
        Standing::NotYet { have, need } => {
            if en {
                format!("{subject}: {have} of {need} clean runs so far. It keeps asking you.")
            } else {
                format!("{subject}: {have} dari {need} putaran bersih sejauh ini. Tetap bertanya kepada Anda.")
            }
        }
        Standing::Ready { have, .. } => {
            if en {
                format!(
                    "{subject}: {have} clean runs in a row. You may let it act with less asking."
                )
            } else {
                format!("{subject}: {have} putaran bersih berturut-turut. Anda boleh membiarkannya bertindak dengan lebih sedikit bertanya.")
            }
        }
    }
}

fn choice(label: &str, recommended: bool) -> Choice {
    Choice {
        label: label.to_string(),
        recommended,
    }
}

/// The decision card for a class that is ready (P2 shape). Both languages pass
/// [`crate::p2_defs::check`]. "Keep asking me" is the recommendation for money and for anything
/// whose clean runs only just reached the bar is the owner's call; for messages, "Allow it" is
/// recommended. Nothing changes until the owner answers with a passkey ([`promote`]), and silence
/// keeps asking.
pub fn promotion_card(subject: &str, class: ActionClass, have: u32, lang: Lang) -> P2Template {
    let money = class == ActionClass::MoneyChange;
    let en = lang == Lang::English;
    let (allow, keep, explain) = if en {
        ("Allow it", "Keep asking me", "Explain first")
    } else {
        ("Izinkan", "Tetap tanyakan", "Jelaskan dulu")
    };
    let (question, reason, impact, risk, cost, explain_first, silence, name) = if en {
        (
            format!("{subject} ran cleanly {have} times. Let it ask you less?"),
            if money {
                "Money needs the most proof, so keeping the question is the careful choice.".to_string()
            } else {
                "It was right every time and you can take it back at any moment.".to_string()
            },
            format!("{subject} would act without asking first in the usual cases."),
            "One mistake or complaint puts it back one step at once.".to_string(),
            "free".to_string(),
            format!("Reeve counted {have} clean runs of exactly this version. Any edit starts the count again and needs your approval again."),
            "18:00 today".to_string(),
            "autonomy_step_up".to_string(),
        )
    } else {
        (
            format!("{subject} berjalan bersih {have} kali. Kurangi pertanyaannya?"),
            if money {
                "Uang butuh bukti paling banyak, jadi tetap bertanya adalah pilihan yang hati-hati.".to_string()
            } else {
                "Selalu benar dan Anda bisa membatalkannya kapan saja.".to_string()
            },
            format!("{subject} akan bertindak tanpa bertanya dulu pada kasus yang biasa."),
            "Satu kesalahan atau keluhan langsung menurunkannya satu tingkat.".to_string(),
            "gratis".to_string(),
            format!("Reeve menghitung {have} putaran bersih dari versi yang persis ini. Setiap perubahan memulai hitungan dari awal dan perlu persetujuan Anda lagi."),
            "18.00 hari ini".to_string(),
            "autonomy_step_up".to_string(),
        )
    };
    P2Template {
        name,
        question,
        choices: vec![
            choice(allow, !money),
            choice(keep, money),
            choice(explain, false),
        ],
        reason,
        impact,
        risk,
        cost,
        explain_first,
        on_silence: OnSilence::Wait,
        silence_after: silence,
        undo: Undo::Minutes(60),
    }
}
