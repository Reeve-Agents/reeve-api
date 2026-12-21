//! T-AG-924 (F-AG-04, F-CN-01, BP-11.2.3): the monthly model budget also covers build work.
//!
//! Anything the Builder does that could cost model money (wording a draft, repairing a message,
//! writing extra tests) goes through [`run`] or [`start`]. Both reuse the owner's one monthly limit
//! of BR-023 ([`reeve_control::spend_limit`], Rp100,000 until the owner changes it) and the price
//! check of [`crate::spend_gate`]. This module adds the build-work rules on top:
//!
//! - **Warn at 80%.** The step that moves use to 80% or more reports it once ([`Started::warning`]).
//!   Work still runs.
//! - **Stop at 100%.** When the month is fully used, no build step starts, not even one with a zero
//!   estimate. A step that would pass the cap is held too. Exactly the last rupiah is allowed.
//! - **Never start on missing data.** No clock, an unreadable or damaged ledger, an unreadable cap, an
//!   unknown price or no route all hold the step before any work runs.
//! - **Settle or release.** [`run`] reserves first, runs the work only when cleared, then records
//!   the real cost, or gives the room back when the work fails.
//!
//! Library only: the work is a closure the caller supplies (a model later, a counter in tests). No
//! model call, no network and no clock of its own.

use crate::cost_router::Route;
use crate::spend_gate::{route_and_reserve, Cleared};
use reeve_control::spend_limit::{
    budget, hold_card, record_hold, release, settle, status_line, warning_line, Budget, Hold,
    HoldCard, HoldReason,
};
use reeve_receipts::{Ledger, PiiScanner, Store};
use reeve_verify::Lang;

/// The kinds of build work that can cost model money. Each one has its own price class, so a route
/// is only used for the work it was approved for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildWork {
    /// Wording of a draft message.
    Draft,
    /// One rewrite of a message that failed the checks.
    Repair,
    /// Extra test cases beyond the fixed ones.
    Tests,
}

impl BuildWork {
    /// The price class a route must declare to serve this work.
    pub fn class(self) -> &'static str {
        match self {
            BuildWork::Draft => "build_draft",
            BuildWork::Repair => "build_repair",
            BuildWork::Tests => "build_tests",
        }
    }
}

/// One piece of build work to be paid for.
#[derive(Debug, Clone)]
pub struct Step<'a> {
    /// Unique per step and month (letters, digits, `-`, `_`).
    pub call_id: &'a str,
    pub work: BuildWork,
    /// How much work, in the unit the routes are priced in.
    pub units: u64,
    pub routes: &'a [Route<'a>],
}

/// A build step that may start: the route chosen, the room reserved and the month after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Started {
    pub cleared: Cleared,
    /// The month's money after this reservation.
    pub budget_after: Budget,
}

impl Started {
    /// The warning line, only on the step that moved use from below 80% to 80% or more.
    pub fn warning(&self, lang: Lang) -> Option<String> {
        self.cleared
            .reservation
            .crossed_warning
            .then(|| warning_line(&self.budget_after, lang))
    }
}

/// Reserve room for one build step. `Ok` is the only answer that lets the work start.
pub fn start<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    step: &Step<'_>,
) -> Result<Started, Hold> {
    let call_id = step.call_id;
    // At 100% nothing starts, whatever the estimate is.
    if budget(ledger, now).is_some_and(|b| b.remaining() == 0) {
        return Err(record_hold(
            ledger,
            scanner,
            now,
            call_id,
            HoldReason::CapReached,
        ));
    }
    let cleared = route_and_reserve(
        ledger,
        scanner,
        now,
        call_id,
        step.work.class(),
        step.units,
        step.routes,
    )?;
    // The reservation just succeeded, so the month reads. If it does not, stop and give it back.
    let Some(budget_after) = budget(ledger, now) else {
        let _ = release(ledger, scanner, now, call_id);
        return Err(Hold {
            reason: HoldReason::Unreadable,
            remaining: None,
        });
    };
    Ok(Started {
        cleared,
        budget_after,
    })
}

/// What a finished piece of work returns: its result and what it really cost in whole rupiah
/// (`None`: still unknown, so the reserved amount counts, the safe side).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Done<T> {
    pub value: T,
    pub actual: Option<u64>,
}

/// A build step that ran and was settled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ran<T> {
    pub value: T,
    pub started: Started,
}

/// Why a build step did not give a result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stop<E> {
    /// Held before any work ran. Nothing was spent.
    Held(Hold),
    /// The work ran and failed. Its reserved room went back to the month.
    Failed(E),
}

/// Reserve, run the work only when cleared, then settle the real cost or release on failure.
/// The closure gets the name of the chosen route.
pub fn run<S: Store, T, E>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    step: &Step<'_>,
    job: impl FnOnce(&str) -> Result<Done<T>, E>,
) -> Result<Ran<T>, Stop<E>> {
    let started = start(ledger, scanner, now, step).map_err(Stop::Held)?;
    match job(&started.cleared.route) {
        Ok(done) => {
            // If settling fails the reservation stays, which counts the estimate: the safe side.
            let _ = settle(ledger, scanner, now, step.call_id, done.actual);
            Ok(Ran {
                value: done.value,
                started,
            })
        }
        Err(e) => {
            let _ = release(ledger, scanner, now, step.call_id);
            Err(Stop::Failed(e))
        }
    }
}

/// The plain card for a held build step, with this month's figures when they can be read.
pub fn card<S: Store>(
    ledger: &Ledger<S>,
    now: Option<u64>,
    hold: &Hold,
    lang: Lang,
) -> Option<HoldCard> {
    hold_card(hold, budget(ledger, now).as_ref(), lang)
}

/// One plain line about this month's build money, or `None` when it cannot be read.
pub fn status<S: Store>(ledger: &Ledger<S>, now: Option<u64>, lang: Lang) -> Option<String> {
    budget(ledger, now).map(|b| status_line(&b, lang))
}
